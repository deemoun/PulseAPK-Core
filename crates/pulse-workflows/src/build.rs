// Build and signing have separate publication points. A failed signer must never
// take the successfully built unsigned APK with it.
use crate::plan;
use pulse_core::{Job, Settings};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone)]
pub struct BuildResult {
    pub stats: pulse_platform::project::audit::Stats,
    pub unsigned: PathBuf,
    pub signed: Result<Option<PathBuf>, String>,
}

async fn verify_output(
    path: &Path,
    signed: bool,
) -> Result<pulse_platform::project::audit::Stats, String> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        pulse_platform::project::audit::verify(&path, signed).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn suggested_name(folder: &Path) -> String {
    folder
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| file_name(s).ok())
        .unwrap_or_else(|| "rebuilt.apk".into())
}
pub fn default_destination(folder: &Path) -> PathBuf {
    let parent = folder.parent().unwrap_or(folder);
    parent.join(
        if folder
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("build"))
        {
            "output"
        } else {
            "build"
        },
    )
}

pub fn file_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    let stem = if name.to_ascii_lowercase().ends_with(".apk") {
        &name[..name.len() - 4]
    } else {
        name
    };
    let base = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "NUL" | "AUX" | "PRN")
        || (base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit());
    if reserved
        || stem.is_empty()
        || stem.starts_with('.')
        || stem.ends_with(['.', ' '])
        || stem.len() > 220
        || stem
            .chars()
            .any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c))
    {
        return Err("Choose a valid APK filename without a directory.".into());
    }
    Ok(format!("{stem}.apk"))
}

fn available(path: &Path) -> Result<(), String> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
        Ok(_) => Err(format!(
            "{} already exists. Choose a different name.",
            path.display()
        )),
    }
}

fn publish(src: &Path, dest: &Path) -> Result<(), String> {
    let info = src.symlink_metadata().map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() == 0 {
        return Err("Missing or empty APK output.".into());
    }
    // The workspace lives on the destination volume. persist_noclobber also
    // protects a file created after the preflight check.
    tempfile::TempPath::try_from_path(src.to_path_buf())
        .map_err(|e| e.to_string())?
        .persist_noclobber(dest)
        .map_err(|e| format!("Cannot save {}: {e}", dest.display()))
}

pub async fn build(
    s: Settings,
    project: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    mut cancel: oneshot::Receiver<()>,
) -> Result<BuildResult, String> {
    build_inner(s, project, folder, name, log, &mut cancel, false).await
}

/// Publish an already verified temporary repack through the same no-clobber and signing pipeline.
pub async fn publish_repack(
    s: Settings,
    input: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<BuildResult, String> {
    build_inner(s, input, folder, name, log, cancel, true).await
}
async fn build_inner(
    s: Settings,
    project: PathBuf,
    folder: PathBuf,
    name: String,
    log: mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
    prepared: bool,
) -> Result<BuildResult, String> {
    let name = if name.trim().is_empty() {
        suggested_name(&project)
    } else {
        file_name(&name)?
    };
    let folder = if folder.as_os_str().is_empty() && project.is_absolute() && project.is_dir() {
        let dest = default_destination(&project);
        match fs::create_dir(&dest) {
            Ok(()) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && dest.symlink_metadata().is_ok_and(|m| m.is_dir()) => {}
            Err(e) => return Err(e.to_string()),
        }
        dest
    } else {
        folder
    };
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Choose an existing output folder.".into());
    }
    if folder
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(project.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("Choose an output folder outside the project.".into());
    }
    let unsigned = folder.join(&name);
    let signed = folder.join(format!("{}_signed.apk", name.strip_suffix(".apk").unwrap()));
    available(&unsigned)?;
    if s.sign_apk {
        available(&signed)?
    }
    let staging = tempfile::Builder::new()
        .prefix(".pulse-build-")
        .tempdir_in(&folder)
        .map_err(|e| e.to_string())?;
    let dir = staging.path();
    let apk = if prepared {
        let _ = log.try_send("• Build · In-App\n".into());
        let out = dir.join("repacked.apk");
        tokio::fs::copy(&project, &out)
            .await
            .map_err(|e| e.to_string())?;
        if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
            return Err("Cancelled".into());
        }
        out
    } else if !s.use_apktool
        && !pulse_platform::project::native(&project)
        && project.join("apktool.yml").is_file()
        && !project.join("AndroidManifest.xml").is_file()
    {
        return Err("ApktoolDisabled".into());
    } else if pulse_platform::project::build_engine(&project, s.use_apktool)
        .is_some_and(|e| e != pulse_platform::project::BuildEngine::Apktool)
    {
        let out = dir.join("rebuilt.apk");
        pulse_platform::project::run_with_mode(
            project,
            out.clone(),
            None,
            s.dex_mode,
            &log,
            cancel,
        )
        .await?;
        out
    } else {
        let build = plan(&s, Job::Build, &project, dir)?.remove(0);
        let _ = log.try_send("• Build · Apktool\n".into());
        pulse_platform::execute(&build.command, &log, cancel)
            .await
            .map_err(|e| format!("Build: {e}"))?;
        build.expected.ok_or("No build output configured.")?
    };
    let _ = log.try_send("• Verify APK\n".into());
    let stats = verify_output(&apk, false).await?;
    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    publish(&apk, &unsigned)?;
    let _ = log.try_send(format!("\nSaved {}\n", unsigned.display()));
    let result = async {
        if !s.sign_apk {
            return Ok(None);
        }
        if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
            return Err("Cancelled".into());
        }
        if s.custom_keystore.is_some() || !s.use_uber_signer {
            let staged = dir.join("debug-signed.apk");
            pulse_platform::signing::sign(&s, unsigned.clone(), staged.clone(), &log, cancel)
                .await?;
            verify_output(&staged, true).await?;
            if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
                return Err("Cancelled".into());
            }
            publish(&staged, &signed)?;
            return Ok(Some(signed));
        }
        let sign = plan(&s, Job::Sign, &unsigned, dir)?.remove(0);
        let _ = log.try_send("• Sign\n".into());
        pulse_platform::execute(&sign.command, &log, cancel).await?;
        let output = sign.expected.ok_or("No signer output configured.")?;
        let entries = fs::read_dir(output).map_err(|e| e.to_string())?;
        let mut apks = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("apk"))
            });
        let file = apks.next().ok_or("Signer produced no APK.")?;
        if apks.next().is_some() {
            return Err("Signer produced multiple APKs.".into());
        }
        verify_output(&file, true).await?;
        if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
            return Err("Cancelled".into());
        }
        publish(&file, &signed)?;
        Ok(Some(signed))
    }
    .await;
    Ok(BuildResult {
        stats,
        unsigned,
        signed: result,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_filenames() {
        for invalid in [
            "../apk", r"..\x", "x:y", "*.apk", "CON.apk", "lpt1", "", ".apk", "Nul.txt",
        ] {
            assert!(file_name(invalid).is_err(), "{invalid}");
        }
        assert_eq!(file_name("Test 中文.APK").unwrap(), "Test 中文.apk");
    }
    #[test]
    fn concurrent_writer_keeps_its_file() {
        let tmp = tempfile::tempdir().unwrap();
        let output = tmp.path().join("output.apk");
        let source = tmp.path().join("stage.apk");
        available(&output).unwrap();
        fs::write(&source, "built").unwrap();
        fs::write(&output, "other").unwrap();
        assert!(publish(&source, &output).is_err());
        assert_eq!(fs::read(output).unwrap(), b"other");
    }
}
