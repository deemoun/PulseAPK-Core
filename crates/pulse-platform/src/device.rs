// Fixed operations against one explicitly selected Android device.
use pulse_core::{CommandSpec, Settings};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};

pub mod fixture;
pub mod recording;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Launch,
    Activity,
    Settings,
    Stop,
    Clear,
    Uninstall,
    Reboot,
    Packages,
    ThirdParty,
    Path,
}

impl Action {
    pub fn key(self) -> &'static str {
        match self {
            Self::Install => "InstallApp",
            Self::Launch => "Launch",
            Self::Activity => "StartActivity",
            Self::Settings => "AppSettings",
            Self::Stop => "ForceStop",
            Self::Clear => "ClearData",
            Self::Uninstall => "Uninstall",
            Self::Reboot => "Reboot",
            Self::Packages => "AllApps",
            Self::ThirdParty => "UserApps",
            Self::Path => "AppPath",
        }
    }
    pub fn confirm(self) -> bool {
        matches!(
            self,
            Self::Install | Self::Clear | Self::Uninstall | Self::Reboot | Self::Stop
        )
    }
    pub fn package_required(self) -> bool {
        !matches!(
            self,
            Self::Install | Self::Reboot | Self::Packages | Self::ThirdParty
        )
    }
}

pub fn valid_package(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
}

fn base(settings: &Settings, serial: &str) -> Result<CommandSpec, String> {
    if !settings.is_device_tools_enabled
        || serial.is_empty()
        || serial.starts_with('-')
        || serial.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("NoDevice".into());
    }
    Ok(CommandSpec {
        program: if settings.adb_path.is_empty() {
            "adb".into()
        } else {
            settings.adb_path.clone().into()
        },
        args: vec!["-s".into(), serial.into()],
    })
}

async fn adb_output(
    settings: &Settings,
    serial: &str,
    args: &[&str],
    files: &[PathBuf],
) -> Result<String, String> {
    let spec = base(settings, serial)?;
    let mut cmd = tokio::process::Command::new(spec.program);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let out = tokio::time::timeout(
        Duration::from_secs(180),
        cmd.args(spec.args)
            .args(args)
            .args(files)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "Timeout")?
    .map_err(|_| "DeviceFailed")?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success() || text.contains("Failure") {
        return Err("DeviceFailed".into());
    }
    Ok(text)
}

pub async fn split_profile(
    settings: &Settings,
    serial: &str,
) -> Result<(String, String, u32), String> {
    let prop =
        |key| async move { adb_output(settings, serial, &["shell", "getprop", key], &[]).await };
    let abis = prop("ro.product.cpu.abilist").await?;
    let mut locale = prop("persist.sys.locale").await?;
    if locale.is_empty() {
        locale = prop("ro.product.locale").await?;
    }
    let dpi = adb_output(settings, serial, &["shell", "wm", "density"], &[])
        .await?
        .split_whitespace()
        .next_back()
        .and_then(|s| s.parse().ok())
        .ok_or("DeviceFailed")?;
    Ok((abis, locale, dpi))
}
pub async fn device_sdk(settings: &Settings, serial: &str) -> Result<u32, String> {
    adb_output(
        settings,
        serial,
        &["shell", "getprop", "ro.build.version.sdk"],
        &[],
    )
    .await?
    .parse()
    .map_err(|_| "DeviceFailed".to_owned())
}

pub fn obb_name(package: &str, name: &str) -> bool {
    valid_package(package)
        && name
            .strip_suffix(&format!(".{package}.obb"))
            .and_then(|s| s.split_once('.'))
            .is_some_and(|(kind, v)| {
                matches!(kind, "main" | "patch")
                    && !v.is_empty()
                    && v.bytes().all(|b| b.is_ascii_digit())
                    && v.parse::<u32>().is_ok()
            })
}

pub async fn push_obb(
    settings: &Settings,
    serial: &str,
    package: &str,
    name: &str,
    file: &Path,
) -> Result<(), String> {
    if !obb_name(package, name) || !file.is_file() {
        return Err("InvalidApk".into());
    }
    let folder = format!("/sdcard/Android/obb/{package}");
    adb_output(settings, serial, &["shell", "mkdir", "-p", &folder], &[]).await?;
    let dest = format!("{folder}/{name}");
    adb_output(settings, serial, &["shell", "test", "!", "-e", &dest], &[]).await?;
    let size = file.metadata().map_err(|_| "InvalidApk")?.len();
    // Stage next to the destination so an interrupted transfer never leaves a
    // partial expansion file under the name Android will load.
    let prefix = format!("{folder}/.pulse-");
    let stage = adb_output(
        settings,
        serial,
        &["shell", "mktemp", &format!("{prefix}XXXXXXXX")],
        &[],
    )
    .await?;
    if !stage
        .strip_prefix(&prefix)
        .is_some_and(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err("DeviceFailed".into());
    }
    let transfer = async {
        adb_output(
            settings,
            serial,
            &["push", file.to_str().ok_or("InvalidApk")?, &stage],
            &[],
        )
        .await?;
        let bytes = adb_output(
            settings,
            serial,
            &["shell", "stat", "-c", "%s", &stage],
            &[],
        )
        .await?;
        if bytes.parse::<u64>().ok() != Some(size) {
            return Err("DeviceFailed".into());
        }
        adb_output(settings, serial, &["shell", "mv", "-n", &stage, &dest], &[]).await?;
        adb_output(settings, serial, &["shell", "test", "!", "-e", &stage], &[]).await?;
        Ok(())
    }
    .await;
    if transfer.is_err() {
        let _ = adb_output(settings, serial, &["shell", "rm", "-f", &stage], &[]).await;
    }
    transfer
}
pub async fn install_set(
    settings: &Settings,
    serial: &str,
    paths: Vec<PathBuf>,
) -> Result<(), String> {
    if paths.is_empty()
        || paths.len() > 128
        || paths.iter().any(|p| {
            !p.is_absolute()
                || !p.is_file()
                || !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("apk"))
        })
    {
        return Err("InvalidApk".into());
    }
    base(settings, serial)?;
    let files = tokio::task::spawn_blocking(move || {
        crate::project::splits::validated(&paths, false).map_err(|_| "SplitInvalid")
    })
    .await
    .map_err(|_| "DeviceFailed")??;
    let sdk = device_sdk(settings, serial).await?;
    let (abis, _, _) = split_profile(settings, serial).await?;
    for file in &files {
        let id = crate::project::splits::identity(file).map_err(|_| "SplitInvalid")?;
        if id.min_sdk > sdk
            || (!id.abis.is_empty() && !abis.split(',').any(|abi| id.abis.contains(abi)))
        {
            return Err("IncompatibleDevice".into());
        }
    }
    check_installed(settings, serial, &files[0], true).await?;
    let action = if files.len() == 1 {
        "install"
    } else {
        "install-multiple"
    };
    let result = adb_output(settings, serial, &[action, "-r"], &files).await?;
    if !result.lines().any(|line| line.trim() == "Success") {
        return Err("DeviceFailed".into());
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Request {
    pub serial: String,
    pub action: Action,
    pub package: String,
    pub activity: String,
    pub apk: PathBuf,
}
impl Request {
    pub fn command(&self, settings: &Settings) -> Result<CommandSpec, String> {
        let mut spec = base(settings, &self.serial)?;
        let package = self.package.as_str();
        if self.action.package_required() && !valid_package(package) {
            return Err("InvalidPackage".into());
        }
        let component;
        let uri;
        let args: &[&str] = match self.action {
            Action::Install => {
                if !self.apk.is_absolute()
                    || !self.apk.is_file()
                    || !self
                        .apk
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
                {
                    return Err("InvalidApk".into());
                }
                spec.args.extend([
                    "install".into(),
                    "-r".into(),
                    self.apk.as_os_str().to_owned(),
                ]);
                return Ok(spec);
            }
            Action::Launch => &[
                "shell",
                "am",
                "start",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
                "-p",
                package,
            ],
            Action::Activity => {
                let class = self.activity.strip_prefix('.').unwrap_or(&self.activity);
                if !valid_package(class) {
                    return Err("InvalidActivity".into());
                }
                component = format!("{package}/{}", self.activity);
                &["shell", "am", "start", "-n", &component]
            }
            Action::Settings => {
                uri = format!("package:{package}");
                &[
                    "shell",
                    "am",
                    "start",
                    "-a",
                    "android.settings.APPLICATION_DETAILS_SETTINGS",
                    "-d",
                    &uri,
                ]
            }
            Action::Stop => &["shell", "am", "force-stop", package],
            Action::Clear => &["shell", "pm", "clear", package],
            Action::Uninstall => &["uninstall", package],
            Action::Reboot => &["reboot"],
            Action::Packages => &["shell", "pm", "list", "packages"],
            Action::ThirdParty => &["shell", "pm", "list", "packages", "-3"],
            Action::Path => &["shell", "pm", "path", package],
        };
        spec.args.extend(args.iter().map(Into::into));
        Ok(spec)
    }

    pub async fn run(
        self,
        settings: Settings,
        log: mpsc::Sender<String>,
        mut cancel: oneshot::Receiver<()>,
    ) -> Result<Vec<String>, String> {
        let spec = self.command(&settings)?;
        let (tx, mut rx) = mpsc::channel(64);
        let mut output = String::new();
        let read = async {
            while let Some(chunk) = rx.recv().await {
                let chunk: String = chunk;
                if output.len() < 2 * 1024 * 1024 {
                    output.push_str(&chunk);
                }
                let _ = log.try_send(chunk);
            }
        };
        let exec = async {
            let result = crate::execute(&spec, &tx, &mut cancel).await;
            drop(tx);
            result
        };
        let (status, _) =
            tokio::time::timeout(Duration::from_secs(120), async { tokio::join!(exec, read) })
                .await
                .map_err(|_| "Timeout")?;
        if self.action == Action::Install && output.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE") {
            return Err("UpdateKeyMismatch".into());
        }
        status?;
        if output.lines().any(|line| {
            line.starts_with("Error:")
                || line.starts_with("Failure")
                || line.starts_with("Failed")
                || line.starts_with("Error type")
        }) {
            return Err("DeviceFailed".into());
        }
        let mut packages: Vec<String> = output
            .lines()
            .filter_map(|s| s.trim().strip_prefix("package:"))
            .filter(|p| valid_package(p))
            .map(str::to_owned)
            .collect();
        packages.sort();
        packages.dedup();
        Ok(packages)
    }
}

/// Compare the actual installed base APK with the proposed update. Never uninstall.
pub async fn check_update(settings: &Settings, serial: &str, path: &Path) -> Result<(), String> {
    check_installed(settings, serial, path, false).await
}
async fn check_installed(
    settings: &Settings,
    serial: &str,
    path: &Path,
    split: bool,
) -> Result<(), String> {
    let spec = base(settings, serial)?;
    let package = detect(path).await?;
    let adb = || {
        let mut cmd = tokio::process::Command::new(&spec.program);
        cmd.args(&spec.args).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        cmd
    };
    let result = adb()
        .args(["shell", "pm", "path", &package])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    let Some(remote) = stdout
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .next()
    else {
        if stdout.trim().is_empty() && result.stderr.is_empty() {
            return Ok(());
        }
        return Err("DeviceFailed".into());
    };
    if !result.status.success()
        || !remote.starts_with('/')
        || !remote.ends_with(".apk")
        || remote.contains("..")
    {
        return Err("DeviceFailed".into());
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let installed = tmp.path().join("installed.apk");
    let pull = adb()
        .arg("pull")
        .arg(remote)
        .arg(&installed)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !pull.status.success() {
        return Err("DeviceFailed".into());
    }
    let target = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let _keep = tmp;
        let verify = if split {
            crate::project::splits::same_signer
        } else {
            crate::project::repack::compatible
        };
        match verify(&installed, &target) {
            Ok(true) => Ok(()),
            Ok(false) => Err("UpdateKeyMismatch".into()),
            Err(e) => Err(e.to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

// Read package metadata without invoking Android build tools.
pub async fn detect(apk: &Path) -> Result<String, String> {
    if !apk.is_absolute()
        || !apk.is_file()
        || !apk
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
    {
        return Err("InvalidApk".into());
    }
    let path = apk.to_owned();
    tokio::task::spawn_blocking(move || {
        let manifest = apk::Apk::open(&path)
            .and_then(|mut apk| apk.manifest())
            .map_err(|_| "DetectFailed".to_owned())?;
        manifest
            .package()
            .filter(|name| valid_package(name))
            .map(str::to_owned)
            .ok_or_else(|| "DetectFailed".to_owned())
    })
    .await
    .map_err(|_| "DetectFailed".to_owned())?
}

/// Follow the selected debug build's main process, never the entire device log.
pub async fn debug_log(
    settings: Settings,
    serial: String,
    package: String,
    log: mpsc::Sender<String>,
    mut cancel: oneshot::Receiver<()>,
) -> Result<(), String> {
    if !valid_package(&package) {
        return Err("InvalidPackage".into());
    }
    let command = |args: &[&str]| -> Result<CommandSpec, String> {
        let mut spec = base(&settings, &serial)?;
        spec.args.extend(args.iter().map(Into::into));
        Ok(spec)
    };
    let (tx, mut rx) = mpsc::channel(4);
    let pidof = command(&["shell", "pidof", "-s", &package])?;
    if let Err(e) = tokio::time::timeout(
        Duration::from_secs(10),
        crate::execute(&pidof, &tx, &mut cancel),
    )
    .await
    .map_err(|_| "Timeout")?
    {
        return Err(if e == "Cancelled" {
            e
        } else {
            "DebugLaunch".into()
        });
    }
    drop(tx);
    let mut value = String::new();
    while let Some(chunk) = rx.recv().await {
        value.push_str(&chunk);
    }
    let pid = value
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|p| *p > 0)
        .ok_or("DebugLaunch")?;
    let _ = log.try_send(format!("{serial} · {package} · PID {pid}\n"));
    let spec = command(&["logcat", "-T", "1", "-v", "brief", &format!("--pid={pid}")])?;
    crate::execute(&spec, &log, &mut cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires a disposable emulator and the org.pulse.contract debug activity"]
    async fn live_debug_log() {
        let serial = std::env::var("PULSE_LOG_TEST_SERIAL").unwrap();
        assert!(serial.starts_with("emulator-"));
        let settings = Settings {
            adb_path: std::env::var("PULSE_LOG_TEST_ADB").unwrap(),
            is_device_tools_enabled: true,
            ..Settings::default()
        };
        let (tx, mut rx) = mpsc::channel(128);
        let (stop, cancel) = oneshot::channel();
        let job = tokio::spawn(debug_log(
            settings,
            serial,
            "org.pulse.contract".into(),
            tx,
            cancel,
        ));
        let found = tokio::time::timeout(Duration::from_secs(20), async {
            let mut text = String::new();
            while let Some(line) = rx.recv().await {
                text.push_str(&line);
                if text.contains("Desktop log check") {
                    return true;
                }
            }
            false
        })
        .await;
        let _ = stop.send(());
        assert_eq!(job.await.unwrap().unwrap_err(), "Cancelled");
        assert!(found.unwrap());
    }

    fn request(action: Action) -> Request {
        Request {
            serial: "emulator-5554".into(),
            action,
            package: "org.example.demo".into(),
            activity: ".MainActivity".into(),
            apk: PathBuf::new(),
        }
    }
    fn prefs() -> Settings {
        Settings {
            is_device_tools_enabled: true,
            ..Default::default()
        }
    }
    #[test]
    fn device_and_arguments_are_scoped() {
        for action in [
            Action::Launch,
            Action::Activity,
            Action::Settings,
            Action::Stop,
            Action::Clear,
            Action::Uninstall,
            Action::Reboot,
            Action::Packages,
            Action::ThirdParty,
            Action::Path,
        ] {
            let req = request(action);
            assert!(req.command(&Settings::default()).is_err());
            let spec = req.command(&prefs()).unwrap();
            assert_eq!(spec.args[0], "-s");
            assert_eq!(spec.args[1], req.serial.as_str());
            if action.package_required() {
                assert!(
                    spec.args
                        .iter()
                        .any(|a| a.to_string_lossy().contains(&req.package))
                )
            }
        }
    }
    #[test]
    fn rejects_invalid_identifiers() {
        for value in ["", "-x", "a;id", "x y", "org..app", "a/b", "a\nb", "a$HOME"] {
            let mut req = request(Action::Activity);
            req.package = value.into();
            assert!(req.command(&prefs()).is_err());
            req.package = "org.sample".into();
            req.activity = value.into();
            assert!(req.command(&prefs()).is_err());
        }
    }
    #[test]
    fn install_uses_single_path_argument() {
        let root = tempfile::tempdir().unwrap();
        let mut req = request(Action::Install);
        req.apk = root.path().join("开发 test.apk");
        std::fs::write(&req.apk, b"fixture").unwrap();
        let cmd = req.command(&prefs()).unwrap();
        assert_eq!(cmd.args.len(), 5);
        assert_eq!(cmd.args[2], "install");
        assert_eq!(cmd.args[3], "-r");
        assert_eq!(cmd.args[4], req.apk);
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn mismatched_key_is_reported_without_retry() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let adb = root.path().join("adb");
        std::fs::write(
            &adb,
            "#!/bin/sh\necho 'Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut s = prefs();
        s.adb_path = adb.display().to_string();
        let mut req = request(Action::Install);
        req.apk = root.path().join("update.apk");
        std::fs::write(&req.apk, []).unwrap();
        let (tx, _rx) = mpsc::channel(4);
        let (_keep, cancel) = oneshot::channel();
        assert_eq!(
            req.run(s, tx, cancel).await.unwrap_err(),
            "UpdateKeyMismatch"
        );
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn package_list_and_device_errors() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let adb = root.path().join("adb");
        std::fs::write(&adb,r#"#!/bin/sh
case "$*" in
"-s emulator-5554 shell pm list packages -3") printf 'package:org.two\npackage:org.one\npackage:org.two\n';;
*) echo "Error: no activity";;
esac
"#).unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut s = prefs();
        s.adb_path = adb.display().to_string();
        let (tx, _rx) = mpsc::channel(8);
        let (_stop, cancel) = oneshot::channel();
        assert_eq!(
            request(Action::ThirdParty)
                .run(s.clone(), tx.clone(), cancel)
                .await
                .unwrap(),
            ["org.one", "org.two"]
        );
        let (_stop, cancel) = oneshot::channel();
        assert!(request(Action::Launch).run(s, tx, cancel).await.is_err());
    }
    #[tokio::test]
    #[ignore = "requires Android build-tools and a generated test APK"]
    async fn fixture_package() {
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        assert_eq!(detect(&path).await.unwrap(), "org.pulse.fixture");
    }
}
