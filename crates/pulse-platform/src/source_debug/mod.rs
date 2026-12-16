//! Opt-in Android source builds. The Android project owns its debug runtime.
use pulse_core::{CommandSpec, Settings};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tokio::sync::{mpsc, oneshot};

pub const SETUP: &str = include_str!("assets.gradle.kts");
pub const HELLO: &str = include_str!("hello.js");
const ASSET: &str = "pulse-debug/script.js";

#[derive(Clone, Debug)]
pub struct Output {
    pub apk: PathBuf,
    pub package: String,
    pub abis: Vec<String>,
}

fn script(path: Option<&Path>) -> Result<Vec<u8>, String> {
    let Some(path) = path else {
        return Ok(HELLO.as_bytes().to_vec());
    };
    if !path.is_absolute()
        || !path.is_file()
        || !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("js"))
    {
        return Err("ScriptInvalid".into());
    }
    let mut js = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(262145).read_to_string(&mut js))
        .map_err(|_| "ScriptInvalid")?;
    if js.trim().is_empty() || js.len() > 262144 || js.contains('\0') {
        return Err("ScriptInvalid".into());
    }
    Ok(js.into_bytes())
}

fn inspect(path: &Path, expected: &[u8]) -> Result<Output, String> {
    let manifest = apk::Apk::open(path)
        .and_then(|mut a| a.manifest())
        .map_err(|e| e.to_string())?;
    if !manifest.debuggable() {
        return Err("DebugOnly".into());
    }
    let package = manifest
        .package()
        .filter(|s| crate::device::valid_package(s))
        .ok_or("InvalidApk")?
        .to_owned();
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut bytes = vec![];
    zip.by_name(&format!("assets/{ASSET}"))
        .map_err(|_| "DebugAsset")?
        .take(262145)
        .read_to_end(&mut bytes)
        .map_err(|_| "DebugAsset")?;
    if bytes != expected {
        return Err("DebugAsset".into());
    }
    let abis = zip
        .file_names()
        .filter_map(|s| {
            s.ok()?
                .strip_prefix("lib/")?
                .strip_suffix(".so")?
                .split_once('/')
                .map(|v| v.0.to_string())
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    Ok(Output {
        apk: path.into(),
        package,
        abis,
    })
}

pub async fn build(
    root: PathBuf,
    custom: Option<PathBuf>,
    settings: Settings,
    log: mpsc::Sender<String>,
    mut cancel: oneshot::Receiver<()>,
) -> Result<Output, String> {
    let wrapper = root.join("gradle/wrapper/gradle-wrapper.jar");
    let module = root.join("app");
    if !root.is_absolute()
        || !wrapper.is_file()
        || !["build.gradle.kts", "build.gradle"].iter().any(|name| {
            fs::read_to_string(module.join(name)).is_ok_and(|s| s.contains("pulseDebugAssets"))
        })
    {
        return Err("DebugProject".into());
    }
    let js = script(custom.as_deref())?;
    let outputs = module.join("build/outputs/pulse-debug");
    fs::create_dir_all(&outputs).map_err(|e| e.to_string())?;
    let temp = tempfile::tempdir_in(&outputs).map_err(|e| e.to_string())?;
    let assets = temp.path().join("assets");
    fs::create_dir_all(assets.join("pulse-debug"))
        .and_then(|_| fs::write(assets.join(ASSET), &js))
        .map_err(|e| e.to_string())?;
    let mut arg = std::ffi::OsString::from("-PpulseDebugAssets=");
    arg.push(&assets);
    let spec = CommandSpec {
        program: if settings.java_path.is_empty() {
            "java".into()
        } else {
            settings.java_path.into()
        },
        args: vec![
            "-classpath".into(),
            wrapper.into(),
            "org.gradle.wrapper.GradleWrapperMain".into(),
            "--project-dir".into(),
            root.into(),
            "--console=plain".into(),
            arg,
            ":app:assembleDebug".into(),
        ],
    };
    crate::execute(&spec, &log, &mut cancel).await?;
    tokio::task::spawn_blocking(move || {
        let path = temp.path().join("build/outputs/apk/debug/app-debug.apk");
        if !path.is_file() {
            return Err("DebugProject".into());
        }
        let mut result = inspect(&path, &js)?;
        let mut dest = tempfile::Builder::new()
            .prefix("app-debug-")
            .suffix(".apk")
            .tempfile_in(&outputs)
            .map_err(|e| e.to_string())?;
        let mut input = fs::File::open(&path).map_err(|e| e.to_string())?;
        std::io::copy(&mut input, &mut dest).map_err(|e| e.to_string())?;
        result.apk = dest.keep().map_err(|e| e.to_string())?.1;
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.js");
        for data in [vec![], vec![0], vec![255], vec![b'a'; 262145]] {
            fs::write(&file, data).unwrap();
            assert!(script(Some(&file)).is_err());
        }
        assert!(script(Some(Path::new("test.js"))).is_err());
    }
    #[tokio::test]
    #[ignore = "requires an opted-in, trusted Android Gradle project"]
    async fn debug_gradle() {
        let root = PathBuf::from(std::env::var_os("PULSE_SOURCE_TEST").unwrap());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("custom script.js");
        fs::write(&file, "console.log('custom QA');").unwrap();
        for script in [None, Some(file)] {
            let (tx, mut rx) = mpsc::channel(128);
            let (_stop, cancel) = oneshot::channel();
            let result = build(root.clone(), script, Settings::default(), tx, cancel).await;
            while let Some(line) = rx.recv().await {
                print!("{line}");
            }
            let output = result.unwrap();
            assert!(output.apk.is_file());
            assert_eq!(inspect(&output.apk, b"wrong").unwrap_err(), "DebugAsset");
        }
    }
}
