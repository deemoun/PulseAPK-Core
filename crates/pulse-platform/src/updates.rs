//! A startup check for published releases. Never follow a URL from release metadata.
use semver::Version;
use serde::Deserialize;
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::Duration,
};

const LATEST: &str = "https://api.github.com/repos/deemoun/PulseAPK-Core/releases/latest";
const DISMISSED: &str = "dismissed-release";
const LIMIT: usize = 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Update(Version);

fn version(tag: &str) -> Option<Version> {
    let tag = tag.trim();
    let tag = tag
        .strip_prefix("v.")
        .or_else(|| tag.strip_prefix('v'))
        .unwrap_or(tag);
    if tag.len() > 80 {
        return None;
    }
    // Accept two-component release tags as well as Cargo's major.minor.patch.
    let mut v = if tag.matches('.').count() == 1 {
        Version::parse(&format!("{tag}.0")).ok()?
    } else {
        Version::parse(tag).ok()?
    };
    if !v.pre.is_empty() {
        return None;
    }
    v.build = semver::BuildMetadata::EMPTY;
    Some(v)
}

impl Update {
    pub fn from_response(data: &[u8], current: &str, dir: Option<&Path>) -> Option<Self> {
        let release: Release = serde_json::from_slice(data).ok()?;
        if release.draft || release.prerelease {
            return None;
        }
        let latest = version(&release.tag_name)?;
        if latest <= Version::parse(current).ok()? {
            return None;
        }
        let skipped = dir
            .and_then(|d| fs::read_to_string(d.join(DISMISSED)).ok())
            .and_then(|s| version(&s));
        if skipped.is_some_and(|v| latest <= v) {
            return None;
        }
        Some(Self(latest))
    }

    pub fn number(&self) -> String {
        self.0.to_string()
    }

    pub fn dismiss(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        writeln!(file, "{}", self.0)?;
        file.as_file().sync_all()?;
        file.persist(dir.join(DISMISSED))?;
        Ok(())
    }
}

async fn fetch() -> Option<Vec<u8>> {
    let client = reqwest::Client::builder()
        .user_agent("PulseAPK Desktop")
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let mut response = client
        .get(LATEST)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > LIMIT - data.len() {
            return None;
        }
        data.extend_from_slice(&chunk);
    }
    Some(data)
}

pub async fn check(current: &str, dir: Option<&Path>) -> Option<Update> {
    let data = fetch().await?;
    Update::from_response(&data, current, dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(tag: &str, dir: Option<&Path>) -> Option<Update> {
        let data = serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false,"html_url":"https://example.invalid/"});
        Update::from_response(data.to_string().as_bytes(), "3.9.0", dir)
    }

    #[test]
    fn only_newer_stable_versions() {
        for tag in ["v3.10.0", "3.10", "v.3.10.0", "3.10.0+ci"] {
            assert_eq!(candidate(tag, None).unwrap().number(), "3.10.0");
        }
        for tag in [
            "3.9.0",
            "v3.9.0+build",
            "2.99.99",
            "v4.0.0-beta.1",
            "nightly",
            "v.1.2.6(b)",
            "",
        ] {
            assert!(candidate(tag, None).is_none(), "{tag}");
        }
        for data in [
            r#"{"tag_name":"v4.0.0","draft":true,"prerelease":false}"#,
            r#"{"tag_name":"v4.0.0","draft":false,"prerelease":true}"#,
            "{}",
            "not JSON",
        ] {
            assert!(Update::from_response(data.as_bytes(), "3.0.0", None).is_none())
        }
    }

    #[test]
    fn decline_survives_restart_and_newer_versions_reappear() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("profile");
        let check = |tag| candidate(tag, Some(&dir));
        check("v3.10.0").unwrap().dismiss(&dir).unwrap();
        assert!(check("3.10").is_none());
        assert!(check("v3.9.1").is_none());
        check("v3.10.1").unwrap().dismiss(&dir).unwrap();
        assert!(check("v3.10.1").is_none());
        assert!(check("v4.0.0").is_some());
        assert!(candidate("v3.10.1", None).is_some());
        assert!(!dir.join("settings.json").exists());
    }

    #[tokio::test]
    #[ignore = "requires live GitHub API access"]
    async fn github_release_metadata() {
        let data = fetch().await.expect("GitHub release metadata");
        let release: Release = serde_json::from_slice(&data).unwrap();
        assert!(!release.draft && !release.prerelease);
        assert!(version(&release.tag_name).is_some());
        println!("Published release {}", release.tag_name);
    }
}
