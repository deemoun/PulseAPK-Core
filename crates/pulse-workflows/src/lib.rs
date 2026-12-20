pub mod patch;
use pulse_core::{CommandSpec, Job, Settings, Step};
use std::path::{Path, PathBuf};

fn executable(value: &str, default: &str) -> PathBuf {
    if value.trim().is_empty() {
        default.into()
    } else {
        value.into()
    }
}

pub fn plan(s: &Settings, job: Job, input: &Path, workspace: &Path) -> Result<Vec<Step>, String> {
    if job == Job::Patch {
        return Err("Use Patch APK.".into());
    }
    let java = executable(&s.java_path, "java");
    let adb = executable(&s.adb_path, "adb");
    let apktool = executable(&s.apktool_path, "apktool");
    let signer = executable(&s.ubersign_path, "uber-apk-signer");
    let step = |name, tool: &Path, args: &[&std::ffi::OsStr], expected| {
        let mut command = CommandSpec {
            program: tool.into(),
            args: vec![],
        };
        if tool
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jar"))
        {
            command.program = java.clone();
            command.args.extend(["-jar".into(), tool.into()]);
        }
        command.args.extend(args.iter().map(|a| a.to_os_string()));
        Step {
            name,
            command,
            expected,
        }
    };
    if job == Job::Check {
        let mut checks = vec![];
        if s.use_apktool || s.use_uber_signer {
            checks.push(step("Java", &java, &["-version".as_ref()], None));
        }
        if s.use_apktool {
            checks.push(step("Apktool", &apktool, &["--version".as_ref()], None));
        }
        if s.use_uber_signer {
            checks.push(step(
                "Uber APK Signer",
                &signer,
                &["--version".as_ref()],
                None,
            ))
        }
        if s.use_uber_debug_key && !s.use_uber_signer {
            pulse_platform::signing::check_compatibility(&s.ubersign_path)?;
        }
        if s.is_device_tools_enabled {
            checks.push(step("ADB", &adb, &["version".as_ref()], None));
        }
        return Ok(checks);
    }
    if matches!(job, Job::Devices | Job::DeviceInfo) {
        if !s.is_device_tools_enabled {
            return Err("Enable Device Tools in Settings first.".into());
        }
        if job == Job::DeviceInfo {
            let serial = input.to_str().unwrap_or("").trim();
            if serial.is_empty()
                || serial.starts_with('-')
                || serial.chars().any(char::is_whitespace)
            {
                return Err("Enter a device serial from the device list.".into());
            }
            return Ok([
                ("Model", "ro.product.model"),
                ("Android", "ro.build.version.release"),
                ("SDK", "ro.build.version.sdk"),
                ("CPU ABI", "ro.product.cpu.abi"),
            ]
            .into_iter()
            .map(|(name, property)| {
                step(
                    name,
                    &adb,
                    &[
                        "-s".as_ref(),
                        serial.as_ref(),
                        "shell".as_ref(),
                        "getprop".as_ref(),
                        property.as_ref(),
                    ],
                    None,
                )
            })
            .collect());
        }
        return Ok(vec![step(
            "ADB",
            &adb,
            &["devices".as_ref(), "-l".as_ref()],
            None,
        )]);
    }
    // This function constructs external commands only. Never fall back
    // to a Java program based on a project file or an imported path.
    if matches!(job, Job::Decode | Job::Build) && !s.use_apktool {
        return Err("ApktoolDisabled".into());
    }
    if job == Job::Sign && (s.custom_keystore.is_some() || !s.use_uber_signer) {
        return Err("SignerDisabled".into());
    }
    if !input.is_absolute() {
        return Err("Choose an absolute input path.".into());
    }
    let output = workspace.join(match job {
        Job::Decode => "decoded",
        Job::Build => "rebuilt.apk",
        _ => "signed",
    });
    let dest = output.as_os_str();
    let src = input.as_os_str();
    let mut action = match job {
        Job::Build => {
            if !input.join("apktool.yml").is_file() {
                return Err("Choose a project containing apktool.yml.".into());
            }
            step(
                "Build · Apktool",
                &apktool,
                &["b".as_ref(), src, "-o".as_ref(), dest],
                Some(output.clone()),
            )
        }
        Job::Decode | Job::Sign => {
            if !input.is_file()
                || !input
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
            {
                return Err("Choose an existing APK file.".into());
            }
            if job == Job::Decode {
                step(
                    "Decompile",
                    &apktool,
                    &["d".as_ref(), src, "-o".as_ref(), dest],
                    Some(output.clone()),
                )
            } else {
                step(
                    "Sign",
                    &signer,
                    &["-a".as_ref(), src, "-o".as_ref(), dest],
                    Some(output.clone()),
                )
            }
        }
        _ => unreachable!(),
    };
    if job == Job::Decode {
        if !s.decode_sources {
            action.command.args.push("-s".into())
        }
        if !s.decode_resources {
            action.command.args.push("-r".into())
        }
    }
    Ok(vec![action])
}

use tokio::sync::{mpsc, oneshot};

// Publish only complete decodes. Repeated runs leave previous edits untouched.
fn publish_decode(input: &Path, folder: &Path, decoded: &Path) -> Result<PathBuf, String> {
    let name = input
        .file_stem()
        .and_then(|n| n.to_str())
        .filter(|n| !matches!(*n, "" | "." | ".."))
        .unwrap_or("decoded");
    for counter in 1..=10000 {
        let dest = if counter == 1 {
            folder.join(name)
        } else {
            folder.join(format!("{name} ({counter})"))
        };
        match dest.symlink_metadata() {
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        std::fs::rename(decoded, &dest).map_err(|e| e.to_string())?;
        return Ok(dest);
    }
    Err("Choose a different output folder.".into())
}

pub async fn run(
    settings: Settings,
    job: Job,
    input: PathBuf,
    folder: PathBuf,
    log: mpsc::Sender<String>,
    mut cancel: oneshot::Receiver<()>,
) -> Result<Option<PathBuf>, String> {
    let folder = if job == Job::Decode && settings.extract_to_apk_folder {
        input.parent().ok_or("Select an APK file.")?.to_path_buf()
    } else {
        folder
    };
    let staging = if matches!(job, Job::Check | Job::Devices | Job::DeviceInfo) {
        None
    } else {
        if !folder.is_absolute() || !folder.is_dir() {
            return Err("Choose an existing output folder.".into());
        }
        if job == Job::Build
            && folder
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(input.canonicalize().map_err(|e| e.to_string())?)
        {
            return Err("Choose an output folder outside the project.".into());
        }
        Some(
            tempfile::Builder::new()
                .prefix("PulseAPK-")
                .tempdir_in(&folder)
                .map_err(|e| e.to_string())?,
        )
    };
    let workspace = staging.as_ref().map(|d| d.path()).unwrap_or(Path::new(""));
    if (job == Job::Decode && !settings.use_apktool)
        || (job == Job::Build
            && pulse_platform::project::build_engine(&input, settings.use_apktool)
                .is_some_and(|e| e != pulse_platform::project::BuildEngine::Apktool))
    {
        if !input.is_absolute()
            || (job == Job::Decode
                && (!input.is_file()
                    || !input
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("apk"))))
        {
            return Err("InvalidApk".into());
        }
        let output = workspace.join(if job == Job::Decode {
            "decoded"
        } else {
            "rebuilt.apk"
        });
        let options =
            (job == Job::Decode).then_some((settings.decode_resources, settings.decode_sources));
        pulse_platform::project::run_with_mode(
            input.clone(),
            output.clone(),
            options,
            settings.dex_mode,
            &log,
            &mut cancel,
        )
        .await?;
        if job == Job::Decode {
            return publish_decode(&input, &folder, &output).map(Some);
        }
        let _ = staging.unwrap().keep();
        return Ok(Some(output));
    }
    if job == Job::Sign && (settings.custom_keystore.is_some() || !settings.use_uber_signer) {
        if !input.is_absolute()
            || !input.is_file()
            || !input
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("apk"))
        {
            return Err("InvalidApk".into());
        }
        let dir = workspace.join("signed");
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        pulse_platform::signing::sign(
            &settings,
            input,
            dir.join(if settings.custom_keystore.is_some() {
                "signed.apk"
            } else {
                "debug-signed.apk"
            }),
            &log,
            &mut cancel,
        )
        .await?;
        let _ = staging.unwrap().keep();
        return Ok(Some(dir));
    }
    let mut output = None;
    if job == Job::Check
        && let Some(config) = settings.custom_keystore.clone()
    {
        let digest =
            tokio::task::spawn_blocking(move || pulse_platform::signing::check_keystore(&config))
                .await
                .map_err(|e| e.to_string())??;
        let _ = log.try_send(format!("• SHA-256 {digest}\n"));
    }
    let mut failures = vec![];
    for step in plan(&settings, job, &input, workspace)? {
        let _ = log.try_send(format!("\n• {}\n", step.name));
        if let Err(err) = pulse_platform::execute(&step.command, &log, &mut cancel).await {
            if err == "Cancelled" {
                return Err(err);
            }
            let message = format!("{}: {err}", step.name);
            if job != Job::Check {
                return Err(message);
            }
            let _ = log.try_send(format!("{message}\n"));
            failures.push(step.name);
        }
        if let Some(path) = step.expected {
            let valid = match job {
                Job::Decode => path.join("apktool.yml").is_file(),
                Job::Build => path.is_file() && path.metadata().is_ok_and(|m| m.len() > 0),
                Job::Sign => path.read_dir().is_ok_and(|entries| {
                    entries.flatten().any(|e| {
                        e.path().is_file() && e.path().extension().is_some_and(|x| x == "apk")
                    })
                }),
                _ => false,
            };
            if !valid {
                return Err(format!(
                    "{} finished without the expected output.",
                    step.name
                ));
            }
            output = Some(path);
        }
    }
    if !failures.is_empty() {
        return Err(format!("Check tool paths for {}", failures.join(", ")));
    }
    if job == Job::Decode {
        return publish_decode(&input, &folder, &output.ok_or("No decoded output")?).map(Some);
    }
    if let Some(dir) = staging {
        let _ = dir.keep();
    }
    Ok(output)
}
pub mod build;
pub mod reports;

/// An offline or unauthorized device stays visible in the log but cannot be selected.
pub fn online_serials(output: &str) -> Vec<String> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let mut fields = line.split_whitespace();
        if let (Some(serial), Some("device")) = (fields.next(), fields.next())
            && !serial.starts_with('-')
            && !devices.iter().any(|s| s == serial)
        {
            devices.push(serial.to_owned());
        }
    }
    devices
}

#[cfg(test)]
mod flow_tests;
