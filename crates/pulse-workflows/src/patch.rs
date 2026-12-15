// Only change the root Android version code. Never touch DEX or invoke Apktool.
use crate::build::{self, BuildResult};
use pulse_core::Settings;
use std::{fs, path::PathBuf};
use tokio::sync::{mpsc, oneshot};

fn increment(mut xml: String) -> Result<(String, u32), String> {
    let doc = roxmltree::Document::parse(&xml).map_err(|_| "PatchVersionError")?;
    let root = doc.root_element();
    if !root.has_tag_name("manifest") {
        return Err("PatchVersionError".into());
    }
    let attr = root
        .attribute_node(("http://schemas.android.com/apk/res/android", "versionCode"))
        .ok_or("PatchVersionError")?;
    let code = attr
        .value()
        .parse::<u32>()
        .ok()
        .filter(|n| (1..2_100_000_000).contains(n))
        .ok_or("PatchVersionError")?
        + 1;
    let range = attr.range_value();
    xml.replace_range(range, &code.to_string());
    Ok((xml, code))
}

pub async fn patch(
    settings: Settings,
    input: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    mut cancel: oneshot::Receiver<()>,
) -> Result<BuildResult, String> {
    if !input.is_absolute()
        || !input.is_file()
        || !input
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
    {
        return Err("InvalidApk".into());
    }
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Choose an existing output folder.".into());
    }
    let tmp = tempfile::Builder::new()
        .prefix(".pulse-patch-")
        .tempdir_in(&folder)
        .map_err(|e| e.to_string())?;
    let project = tmp.path().join("project");
    pulse_platform::project::run(
        input,
        project.clone(),
        Some((true, false)),
        &log,
        &mut cancel,
    )
    .await?;
    let path = project.join("files/AndroidManifest.xml");
    let (xml, code) = increment(fs::read_to_string(&path).map_err(|e| e.to_string())?)?;
    fs::write(path, xml).map_err(|e| e.to_string())?;
    let _ = log.try_send(format!("android:versionCode {} → {code}\n", code - 1));
    build::build(settings, project, folder, name, log, cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_root_code_changes() {
        let xml = r#"<manifest xmlns:a="http://schemas.android.com/apk/res/android" a:versionCode="9"><x a:versionCode="9"/></manifest>"#;
        assert_eq!(
            increment(xml.into()).unwrap(),
            (xml.replacen("\"9\"", "\"10\"", 1), 10)
        );
        for value in ["0", "2100000000", "4294967295", "abc"] {
            assert!(increment(xml.replace('9', value)).is_err());
        }
        assert!(increment("<manifest versionCode='5'/>".into()).is_err());
    }
}
