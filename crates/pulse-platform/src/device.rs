// Fixed operations against one explicitly selected Android device.
use pulse_core::{CommandSpec, Settings};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};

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
                spec.args
                    .extend(["install".into(), self.apk.as_os_str().to_owned()]);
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

// Read package metadata locally using the Android SDK if available.
pub async fn detect(apk: &Path) -> Result<String, String> {
    if !apk.is_absolute()
        || !apk.is_file()
        || !apk
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
    {
        return Err("InvalidApk".into());
    }
    let mut paths = Vec::new();
    let sdk = std::env::var_os("ANDROID_HOME")
        .or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(windows) {
                dirs::data_local_dir().map(|p| p.join("Android/Sdk"))
            } else {
                dirs::home_dir().map(|p| {
                    p.join(if cfg!(target_os = "macos") {
                        "Library/Android/sdk"
                    } else {
                        "Android/Sdk"
                    })
                })
            }
        });
    if let Some(sdk) = sdk
        && let Ok(versions) = sdk.join("build-tools").read_dir()
    {
        paths.extend(
            versions
                .flatten()
                .map(|entry| {
                    entry
                        .path()
                        .join(if cfg!(windows) { "aapt2.exe" } else { "aapt2" })
                })
                .filter(|p| p.is_file()),
        );
        paths.sort();
        paths.reverse();
    }
    paths.push("aapt2".into());
    for program in paths {
        let mut cmd = tokio::process::Command::new(program);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        cmd.args(["dump", "packagename"])
            .arg(apk)
            .kill_on_drop(true);
        let result = tokio::time::timeout(Duration::from_secs(10), cmd.output())
            .await
            .map_err(|_| "Timeout")?;
        if let Ok(out) = result
            && out.status.success()
        {
            let name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if valid_package(&name) {
                return Ok(name);
            }
        }
    }
    Err("DetectFailed".into())
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(cmd.args.len(), 4);
        assert_eq!(cmd.args[3], req.apk);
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
