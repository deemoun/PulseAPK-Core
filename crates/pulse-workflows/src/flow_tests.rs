use super::*;
use std::fs;
use tokio::sync::{mpsc, oneshot};

fn settings() -> Settings {
    Settings {
        decode_sources: false,
        decode_resources: true,
        extract_to_apk_folder: false,
        sign_apk: false,
        use_apktool: false,
        ..Default::default()
    }
}

fn source(root: &Path) -> PathBuf {
    let dir = root.join("Demo app");
    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::write(dir.join("AndroidManifest.xml"), r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.pulse.demo" android:versionCode="7" android:versionName="1.0"><uses-sdk android:minSdkVersion="23"/><application android:label="Demo"/></manifest>"#).unwrap();
    fs::write(dir.join("assets/message.txt"), "original").unwrap();
    // Keep both real DEX payloads intact through signing and verification.
    fs::write(
        dir.join("classes.dex"),
        include_bytes!("../../pulse-platform/tests/fixtures/Ordinary.dex").as_slice(),
    )
    .unwrap();
    fs::write(
        dir.join("classes2.dex"),
        include_bytes!("../../pulse-platform/tests/fixtures/Meadow.dex").as_slice(),
    )
    .unwrap();
    dir
}

async fn build_folder(s: Settings, dir: &Path, name: &str) -> Result<build::BuildResult, String> {
    let (log, _rx) = mpsc::channel(32);
    let (_stop, cancel) = oneshot::channel();
    build::build(s, dir.into(), PathBuf::new(), name.into(), log, cancel).await
}

async fn decode(apk: &Path, dest: &Path) -> PathBuf {
    let (log, _rx) = mpsc::channel(32);
    let (_stop, cancel) = oneshot::channel();
    run(
        settings(),
        Job::Decode,
        apk.into(),
        dest.into(),
        log,
        cancel,
    )
    .await
    .unwrap()
    .unwrap()
}

#[tokio::test]
async fn plain_folder_decode_edit_rebuild_preserves_original() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = source(root);
    let first = build_folder(settings(), &dir, "").await.unwrap();
    assert_eq!(first.signed, Ok(None));
    assert_eq!(first.unsigned, root.join("build/Demo app.apk"));
    let original = fs::read(&first.unsigned).unwrap();
    assert!(build_folder(settings(), &dir, "").await.is_err());
    let edited = decode(&first.unsigned, root).await;
    assert_eq!(edited, root.join("Demo app (2)"));
    fs::write(edited.join("assets/message.txt"), "changed").unwrap();
    let second = build_folder(settings(), &edited, "Release.APK")
        .await
        .unwrap();
    assert_eq!(second.unsigned, root.join("build/Release.apk"));
    let decoded = decode(&second.unsigned, root).await;
    assert_eq!(
        fs::read(decoded.join("assets/message.txt")).unwrap(),
        b"changed"
    );
    assert_eq!(
        fs::read(dir.join("assets/message.txt")).unwrap(),
        b"original"
    );
    assert_eq!(fs::read(first.unsigned).unwrap(), original);
}

#[tokio::test]
async fn patch_updates_manifest_and_keeps_both_dex_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let apk = build_folder(settings(), &source(root), "")
        .await
        .unwrap()
        .unsigned;
    let (log, _rx) = mpsc::channel(32);
    let (_stop, cancel) = oneshot::channel();
    let options = patch::Options {
        version: "2.1".into(),
        label: "QA & Test".into(),
        ..Default::default()
    };
    let patched = patch::patch_with_options(
        settings(),
        options,
        apk,
        root.into(),
        String::new(),
        log,
        cancel,
    )
    .await
    .unwrap();
    assert_eq!(patched.unsigned, root.join("patched.apk"));
    let dir = decode(&patched.unsigned, root).await;
    let xml = fs::read_to_string(dir.join("AndroidManifest.xml")).unwrap();
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let manifest = doc.root_element();
    let ns = "http://schemas.android.com/apk/res/android";
    assert_eq!(manifest.attribute((ns, "versionCode")), Some("8"));
    assert_eq!(manifest.attribute((ns, "versionName")), Some("2.1"));
    let app = manifest
        .children()
        .find(|n| n.has_tag_name("application"))
        .unwrap();
    assert_eq!(app.attribute((ns, "label")), Some("QA & Test"));
    assert_eq!(
        fs::read(dir.join("classes.dex")).unwrap(),
        include_bytes!("../../pulse-platform/tests/fixtures/Ordinary.dex").as_slice()
    );
    assert_eq!(
        fs::read(dir.join("classes2.dex")).unwrap(),
        include_bytes!("../../pulse-platform/tests/fixtures/Meadow.dex").as_slice()
    );
}

#[tokio::test]
async fn signing_failure_keeps_unsigned_apk_and_cleans_staging() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let s = Settings {
        sign_apk: true,
        custom_keystore: Some(pulse_core::CustomKeystore {
            path: root.join("missing.jks").display().to_string(),
            ..Default::default()
        }),
        ..settings()
    };
    let result = build_folder(s, &source(root), "demo").await.unwrap();
    assert!(result.signed.is_err());
    assert_eq!(fs::read_dir(root.join("build")).unwrap().count(), 1);
    assert!(
        decode(&result.unsigned, root)
            .await
            .join("AndroidManifest.xml")
            .is_file()
    );
}

#[tokio::test]
async fn cancelled_build_publishes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = source(tmp.path());
    let (log, _rx) = mpsc::channel(32);
    let (stop, cancel) = oneshot::channel();
    stop.send(()).unwrap();
    let result = build::build(
        settings(),
        dir,
        tmp.path().into(),
        "test".into(),
        log,
        cancel,
    )
    .await;
    assert_eq!(result.unwrap_err(), "Cancelled");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn cancel_during_build_removes_staging() {
    let temp = tempfile::tempdir().unwrap();
    let dir = source(temp.path());
    let out = temp.path().join("results");
    fs::create_dir(&out).unwrap();
    let (log, mut rx) = mpsc::channel(32);
    let (stop, cancel) = oneshot::channel();
    let task = tokio::spawn(build::build(
        settings(),
        dir,
        out.clone(),
        "test".into(),
        log,
        cancel,
    ));
    assert!(rx.recv().await.unwrap().contains("Build"));
    stop.send(()).unwrap();
    assert_eq!(task.await.unwrap().unwrap_err(), "Cancelled");
    assert_eq!(out.read_dir().unwrap().count(), 0);
}
