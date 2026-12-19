use pulse_core::{Job, Settings};
use pulse_workflows::run;
use std::path::PathBuf;
use tokio::sync::{mpsc, oneshot};

async fn invoke(
    prefs: Settings,
    job: Job,
    input: PathBuf,
    out: &std::path::Path,
) -> Result<Option<PathBuf>, String> {
    let (tx, mut rx) = mpsc::channel(128);
    let (_stop, cancel) = oneshot::channel();
    let result = run(prefs, job, input, out.into(), tx, cancel).await;
    while let Some(line) = rx.recv().await {
        print!("{line}")
    }
    result
}

#[tokio::test]
#[ignore = "requires an owned fixture and local Android tools"]
async fn roundtrip() {
    let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
    let tools = tempfile::tempdir().unwrap();
    let mut prefs = if std::env::var_os("PULSE_TEST_FRESH_TOOLS").is_some() {
        // Optionally seed the isolated test cache. install() still checks both hashes.
        if let Some(cache) = std::env::var_os("PULSE_TEST_JAR_DIR") {
            let source = PathBuf::from(cache);
            let dest = tools.path().join("rust/tools");
            std::fs::create_dir_all(&dest).unwrap();
            for (name, pinned) in [
                ("apktool.jar", "apktool-3.0.2.jar"),
                ("ubersigner.jar", "uber-apk-signer-1.3.0.jar"),
            ] {
                std::fs::copy(source.join(name), dest.join(pinned)).unwrap();
            }
        }
        let (tx, _rx) = mpsc::channel(8);
        let (apktool, signer) = pulse_platform::tools::install(tools.path(), tx)
            .await
            .unwrap();
        Settings {
            apktool_path: apktool.display().to_string(),
            ubersign_path: signer.display().to_string(),
            ..Settings::default()
        }
    } else {
        let root = pulse_platform::profile::root().unwrap();
        pulse_platform::profile::load(&root, None).unwrap().0
    };
    prefs.use_apktool = true;
    prefs.use_uber_signer = false;
    prefs.extract_to_apk_folder = false;
    prefs.decode_resources = true;
    prefs.decode_sources = true;
    let folder = tempfile::Builder::new()
        .prefix("Pulse test 中文 ")
        .tempdir()
        .unwrap();
    let out = folder.path();
    invoke(prefs.clone(), Job::Check, PathBuf::new(), out)
        .await
        .unwrap();
    let project = invoke(prefs.clone(), Job::Decode, apk, out)
        .await
        .unwrap()
        .unwrap();
    let report = pulse_workflows::reports::Report::project(&project, true, || false).unwrap();
    assert!(!report.details.unwrap().package.is_empty());
    let mut settings = prefs.clone();
    settings.sign_apk = true;
    let named = |s: Settings, name: &str| {
        let (tx, _rx) = mpsc::channel(16);
        let (stop, cancel) = oneshot::channel();
        let owned = project.clone();
        let name = name.to_owned();
        async move {
            let _sender = stop;
            pulse_workflows::build::build(s, owned, out.into(), name, tx, cancel).await
        }
    };
    let built = named(settings.clone(), "Test 中文").await.unwrap();
    assert_eq!(built.unsigned, out.join("Test 中文.apk"));
    let signed = built.signed.unwrap().unwrap();
    assert_eq!(signed, out.join("Test 中文_signed.apk"));
    assert!(signed.is_file());
    assert!(named(settings.clone(), "Test 中文").await.is_err());
    settings.use_uber_signer = true;
    settings.ubersign_path = out.join("missing-signer").display().to_string();
    let partial = named(settings.clone(), "partial").await.unwrap();
    assert!(partial.signed.is_err() && partial.unsigned.is_file());
    settings.sign_apk = false;
    let unsigned = named(settings, "unsigned").await.unwrap();
    assert!(unsigned.signed.unwrap().is_none() && unsigned.unsigned.is_file());
    let rebuilt = invoke(prefs.clone(), Job::Build, project, out)
        .await
        .unwrap()
        .unwrap();
    let signed = invoke(prefs, Job::Sign, rebuilt, out)
        .await
        .unwrap()
        .unwrap();
    assert!(signed.is_dir());
}

#[tokio::test]
async fn failure_removes_only_job_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("keep.apk");
    std::fs::write(&input, b"original").unwrap();
    let prefs = Settings {
        use_apktool: true,
        apktool_path: dir.path().join("absent").display().to_string(),
        ..Settings::default()
    };
    assert!(
        invoke(prefs, Job::Decode, input.clone(), dir.path())
            .await
            .unwrap_err()
            .contains("Could not start")
    );
    assert_eq!(std::fs::read(&input).unwrap(), b"original");
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn external_tools_are_opt_in() {
    let prefs = Settings::default();
    assert!(!prefs.use_apktool && !prefs.use_uber_signer && !prefs.is_device_tools_enabled);
    let path = std::path::Path::new("");
    assert!(pulse_workflows::plan(&prefs, Job::Devices, path, path).is_err());
    // Source decoding checks the separately packaged Rust helper.
    let prefs = Settings {
        decode_sources: false,
        ..prefs
    };
    assert!(
        pulse_workflows::plan(&prefs, Job::Check, path, path)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn old_projects_cannot_silently_launch_java() {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("legacy");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("apktool.yml"), "").unwrap();
    let settings = Settings {
        apktool_path: "apktool.jar".into(),
        ..Settings::default()
    };
    let (tx, _rx) = mpsc::channel(4);
    let (_keep, cancel) = oneshot::channel();
    let error = pulse_workflows::build::build(
        settings,
        project,
        root.path().into(),
        "test.apk".into(),
        tx,
        cancel,
    )
    .await
    .unwrap_err();
    assert_eq!(error, "ApktoolDisabled");
    assert!(!root.path().join("test.apk").exists());
}

#[test]
fn jar_and_paths_are_separate_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let apk = dir.path().join("a & b 中文.apk");
    std::fs::write(&apk, []).unwrap();
    let prefs = Settings {
        use_apktool: true,
        apktool_path: "my tools/apktool.jar".into(),
        ..Settings::default()
    };
    let steps = pulse_workflows::plan(&prefs, Job::Decode, &apk, dir.path()).unwrap();
    let cmd = &steps[0].command;
    assert_eq!(cmd.program, PathBuf::from("java"));
    assert_eq!(cmd.args[0], "-jar");
    assert_eq!(cmd.args[1], "my tools/apktool.jar");
    assert_eq!(cmd.args[3], apk);
}

#[tokio::test]
async fn build_rejects_nested_output() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path();
    std::fs::write(project.join("apktool.yml"), []).unwrap();
    assert!(
        invoke(Settings::default(), Job::Build, project.into(), project)
            .await
            .unwrap_err()
            .contains("outside")
    );
}

#[test]
fn device_details_require_an_explicit_serial() {
    let prefs = Settings {
        is_device_tools_enabled: true,
        ..Default::default()
    };
    let empty = std::path::Path::new("");
    let plan = |serial: &str| {
        pulse_workflows::plan(&prefs, Job::DeviceInfo, std::path::Path::new(serial), empty)
    };
    assert!(plan("").is_err());
    assert!(plan("two devices").is_err());
    let steps = plan("emulator-5554").unwrap();
    assert_eq!(steps.len(), 4);
    for step in steps {
        assert_eq!(step.command.args[0], "-s");
        assert_eq!(step.command.args[1], "emulator-5554");
        assert_eq!(step.command.args[3], "getprop");
    }
}

#[test]
fn decode_flags_are_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.apk");
    std::fs::write(&path, []).unwrap();
    let prefs = Settings {
        use_apktool: true,
        decode_resources: false,
        decode_sources: false,
        ..Default::default()
    };
    let plan = pulse_workflows::plan(&prefs, Job::Decode, &path, dir.path()).unwrap();
    for flag in ["-s", "-r"] {
        assert!(plan[0].command.args.iter().any(|arg| arg == flag))
    }
}

#[test]
fn only_online_devices_are_selectable() {
    let output = "List of devices attached\r\nabc device model:test\r\noff offline\nunknown unauthorized\nabc device\nemulator-5554\tdevice";
    assert_eq!(
        pulse_workflows::online_serials(output),
        ["abc", "emulator-5554"]
    );
}

#[tokio::test]
#[ignore = "requires Preview 3 small fixture"]
async fn native_signed_roundtrip() {
    let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
    let folder = tempfile::tempdir().unwrap();
    let out = folder.path();
    let native = Settings {
        java_path: "missing-java".into(),
        apktool_path: "missing.jar".into(),
        ..Settings::default()
    };
    let project = invoke(native.clone(), Job::Decode, apk, out)
        .await
        .unwrap()
        .unwrap();
    let report = pulse_workflows::reports::Report::project(&project, true, || false).unwrap();
    assert!(!report.details.unwrap().package.is_empty());
    let strings = project.join("res/values/strings.xml");
    std::fs::write(
        &strings,
        std::fs::read_to_string(&strings)
            .unwrap()
            .replace("Entry 0 for small", "Native fixture"),
    )
    .unwrap();
    let (tx, _rx) = mpsc::channel(16);
    let (_stop, cancel) = oneshot::channel();
    let built = pulse_workflows::build::build(
        native.clone(),
        project,
        out.into(),
        "native".into(),
        tx,
        cancel,
    )
    .await
    .unwrap();
    let signed = built.signed.unwrap().unwrap();
    let decoded = invoke(native, Job::Decode, signed, out)
        .await
        .unwrap()
        .unwrap();
    assert!(
        std::fs::read_to_string(decoded.join("res/values/strings.xml"))
            .unwrap()
            .contains("Native fixture")
    );
}

#[test]
fn tool_checks_follow_enabled_engines() {
    use std::path::Path;
    for (native_apk, native_signing, expected) in [
        (true, true, vec![]),
        (true, false, vec!["Java", "Uber APK Signer"]),
        (false, true, vec!["Java", "Apktool"]),
        (false, false, vec!["Java", "Apktool", "Uber APK Signer"]),
    ] {
        let settings = Settings {
            use_apktool: !native_apk,
            use_uber_signer: !native_signing,
            decode_sources: false,
            ..Default::default()
        };
        let checks =
            pulse_workflows::plan(&settings, Job::Check, Path::new(""), Path::new("")).unwrap();
        assert_eq!(checks.iter().map(|s| s.name).collect::<Vec<_>>(), expected);
    }
}

#[tokio::test]
#[ignore = "requires an isolated user profile, unsigned APK and pinned signer JAR"]
async fn standalone_shared_debug_key() {
    let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
    let out = tempfile::tempdir().unwrap();
    let mut settings = Settings {
        use_uber_debug_key: true,
        ubersign_path: std::env::var("PULSE_TEST_UBER_DEBUG").unwrap(),
        java_path: "missing-java".into(),
        decode_sources: false,
        ..Default::default()
    };
    invoke(settings.clone(), Job::Check, apk.clone(), out.path())
        .await
        .unwrap();
    settings.ubersign_path = "absent.jar".into();
    let result = invoke(settings, Job::Sign, apk, out.path())
        .await
        .unwrap()
        .unwrap();
    std::fs::copy(
        result.join("debug-signed.apk"),
        std::env::var_os("PULSE_TEST_SIGNED").unwrap(),
    )
    .unwrap();
}

#[tokio::test]
#[ignore = "requires PULSE_TEST_APK and the native helper"]
async fn decoded_folder_build() {
    let apk = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let input = root.join("Example app.v2.apk");
    std::fs::copy(apk, &input).unwrap();
    let prefs = Settings {
        sign_apk: false,
        ..Default::default()
    };
    let decoded = invoke(prefs.clone(), Job::Decode, input.clone(), root)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(decoded, root.join("Example app.v2"));
    assert!(decoded.join("AndroidManifest.xml").is_file());
    assert!(decoded.join("smali").is_dir());
    for extra in ["project", "files", "pulse-project.json", "resources.json"] {
        assert!(!decoded.join(extra).exists())
    }
    let report = pulse_workflows::reports::Report::project(&decoded, true, || false).unwrap();
    assert!(!report.details.unwrap().package.is_empty());
    let (tx, _rx) = mpsc::channel(16);
    let (_stop, cancel) = oneshot::channel();
    let built = pulse_workflows::build::build(
        prefs.clone(),
        decoded.clone(),
        PathBuf::new(),
        String::new(),
        tx,
        cancel,
    )
    .await
    .unwrap();
    assert_eq!(built.unsigned, root.join("build/Example app.v2.apk"));
    assert!(built.unsigned.is_file());
    std::fs::write(decoded.join("keep"), "local edits").unwrap();
    let again = invoke(prefs, Job::Decode, input, root)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again, root.join("Example app.v2 (2)"));
    assert_eq!(std::fs::read(decoded.join("keep")).unwrap(), b"local edits");
}

#[tokio::test]
#[ignore = "requires the four local APKs and a fresh output directory"]
async fn folder_emulator_builds() {
    let inputs = PathBuf::from(std::env::var_os("PULSE_REAL_APKS").unwrap());
    let root = PathBuf::from(std::env::var_os("PULSE_FOLDER_OUT").unwrap());
    std::fs::create_dir(&root).unwrap();
    let fixture = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
    for (apk, code) in [
        (fixture, 1),
        (inputs.join("rkr.simplekeyboard.inputmethod_150.apk"), 150),
        (inputs.join("org.fossify.math_10.apk"), 10),
        (inputs.join("net.gsantner.markor_164.apk"), 164),
    ] {
        let prefs = Settings::default();
        let folder = invoke(prefs.clone(), Job::Decode, apk.clone(), &root)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(folder, root.join(apk.file_stem().unwrap()));
        let path = folder.join("AndroidManifest.xml");
        let manifest = std::fs::read_to_string(&path).unwrap();
        let before = format!("android:versionCode=\"{code}\"");
        assert_eq!(manifest.matches(&before).count(), 1);
        std::fs::write(
            path,
            manifest.replace(&before, &format!("android:versionCode=\"{}\"", code + 1)),
        )
        .unwrap();
        if code == 1 {
            let activity = std::fs::read_dir(folder.join("smali"))
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| p.to_string_lossy().ends_with("_MainActivity.smali"))
                .unwrap();
            let src = std::fs::read_to_string(&activity).unwrap();
            assert!(src.contains("Pulse debug fixture") && src.contains("add-int/lit8 v0, p1, 1"));
            std::fs::write(
                activity,
                src.replace("Pulse debug fixture", "Pulse editor test")
                    .replace("add-int/lit8 v0, p1, 1", "add-int/lit8 v0, p1, 3"),
            )
            .unwrap();
        }
        let (tx, _rx) = mpsc::channel(32);
        let (_stop, cancel) = oneshot::channel();
        let result =
            pulse_workflows::build::build(prefs, folder, PathBuf::new(), String::new(), tx, cancel)
                .await
                .unwrap();
        assert_eq!(
            result.unsigned,
            root.join("build").join(apk.file_name().unwrap())
        );
        let signed = result.signed.unwrap().unwrap();
        assert!(signed.is_file());
        println!("{} -> {} {}", code, code + 1, signed.display());
    }
}

#[tokio::test]
#[ignore = "requires the two-DEX Android fixture from test-rust-package.py"]
async fn patch_folder_modes() {
    use pulse_workflows::patch::{self, Options};
    let input = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
    let out = PathBuf::from(std::env::var_os("PULSE_PATCH_TEST_OUT").unwrap());
    for (name, resources, sources, preserve_secondary) in [
        ("manifest", false, false, false),
        ("primary", false, true, true),
        ("full", true, true, false),
    ] {
        let (tx, _rx) = mpsc::channel(16);
        let (_stop, cancel) = oneshot::channel();
        let settings = Settings {
            sign_apk: false,
            ..Default::default()
        };
        let options = Options {
            resources,
            sources,
            preserve_secondary,
            label: "Pulse QA & Test".into(),
            version: "1.5".into(),
            code: "15".into(),
            ..Default::default()
        };
        let result = patch::patch_with_options(
            settings,
            options,
            input.clone(),
            out.clone(),
            name.into(),
            tx,
            cancel,
        )
        .await
        .unwrap();
        assert_eq!(result.unsigned, out.join(format!("{name}.apk")));
        assert!(result.signed.unwrap().is_none());
    }
}

#[tokio::test]
#[ignore = "requires PULSE_APKTOOL_FOLDER and an Android SDK for decoded resources"]
async fn imported_apktool_folder() {
    let root = PathBuf::from(std::env::var_os("PULSE_APKTOOL_FOLDER").unwrap());
    use pulse_core::DexMode;
    let mut baseline = None;
    for mode in [DexMode::Balanced, DexMode::Fast, DexMode::LowMemory] {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, mut rx) = mpsc::channel(128);
        let (_keep, cancel) = oneshot::channel();
        let settings = Settings {
            use_apktool: false,
            dex_mode: mode,
            apktool_path: "missing.jar".into(),
            sign_apk: false,
            ..Default::default()
        };
        let result = pulse_workflows::build::build(
            settings,
            root.clone(),
            tmp.path().to_owned(),
            String::new(),
            tx,
            cancel,
        )
        .await;
        let mut log = String::new();
        while let Some(s) = rx.recv().await {
            log.push_str(&s)
        }
        assert!(log.contains("Build · In-App"), "{log}");
        assert!(log.contains(&format!("PulseDEX {mode:?}")), "{log}");
        let apk = result.unwrap().unsigned;
        let index = pulse_platform::project::explore::Index::open(&apk).unwrap();
        let classes: Vec<_> = index
            .classes
            .iter()
            .map(|class| class.name.clone())
            .collect();
        assert!(!classes.is_empty());
        assert_eq!(&classes, baseline.get_or_insert_with(|| classes.clone()));
    }
}
