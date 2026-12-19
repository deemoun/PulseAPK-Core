pub mod profile;
pub mod updates;

use pulse_core::CommandSpec;
use std::process::Stdio;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::Command,
    sync::{mpsc, oneshot},
};

async fn drain(
    mut stream: impl AsyncRead + Unpin,
    log: &mpsc::Sender<String>,
) -> std::io::Result<()> {
    // Carry the incomplete suffix of a UTF-8 sequence across pipe reads.
    let mut buf = [0; 4096];
    let mut carried = 0;
    let mut skipped = false;
    loop {
        let read = stream.read(&mut buf[carried..]).await?;
        let n = carried + read;
        if n == 0 {
            return Ok(());
        }
        let mut end = n;
        if read != 0 {
            let mut start = 0;
            while let Err(err) = std::str::from_utf8(&buf[start..n]) {
                start += err.valid_up_to();
                if let Some(len) = err.error_len() {
                    start += len
                } else {
                    end = start;
                    break;
                }
            }
        }
        if end > 0 {
            let mut chunk = String::from_utf8_lossy(&buf[..end]).into_owned();
            if skipped {
                chunk.insert_str(0, "\n[console output skipped]\n")
            }
            skipped = log.try_send(chunk).is_err();
        }
        buf.copy_within(end..n, 0);
        carried = n - end;
        if read == 0 {
            return Ok(());
        }
    }
}

async fn stop(child: &mut tokio::process::Child) {
    if let Some(pid) = child.id() {
        #[cfg(unix)]
        {
            use nix::{
                sys::signal::{Signal, killpg},
                unistd::Pid,
            };
            // This tool has its own process group, never the desktop's group.
            let _ = killpg(Pid::from_raw(pid as i32), Signal::SIGKILL);
        }
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            let mut taskkill =
                Command::new(std::path::PathBuf::from(root).join("System32/taskkill.exe"));
            taskkill
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(0x08000000)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            let _ =
                tokio::time::timeout(std::time::Duration::from_secs(3), taskkill.status()).await;
        }
    }
    let _ = child.kill().await;
}

// The Windows Java launcher can replace non-ANSI command-line characters
// with '?'. Use an existing short alias only for absolute JAR tool paths.
// A new output doesn't have an alias yet, so resolve its parent instead.
#[cfg(windows)]
fn java_path_arg(arg: &std::ffi::OsStr) -> std::ffi::OsString {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    fn alias(path: &Path) -> Option<PathBuf> {
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut buf = vec![0u16; wide.len().max(260)];
        // SAFETY: wide is NUL-terminated and buf holds the supplied number
        // of UTF-16 units. A larger required size means no usable result.
        let n = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) }
            as usize;
        (n > 0 && n < buf.len()).then(|| PathBuf::from(OsString::from_wide(&buf[..n])))
    }

    let path = Path::new(arg);
    if !path.is_absolute()
        || arg.as_encoded_bytes().is_ascii()
        || arg.as_encoded_bytes().contains(&0)
    {
        return arg.to_owned();
    }
    let shortened = match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if name.as_encoded_bytes().is_ascii() => {
            alias(parent).map(|dir| dir.join(name))
        }
        _ => alias(path),
    };
    shortened
        .filter(|p| p.as_os_str().as_encoded_bytes().is_ascii())
        .map(PathBuf::into_os_string)
        .unwrap_or_else(|| arg.to_owned())
}

pub async fn execute(
    spec: &CommandSpec,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<(), String> {
    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    let mut command = Command::new(&spec.program);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    if spec.args.first().is_some_and(|a| a == "-jar") {
        command.args(spec.args.iter().map(|arg| java_path_arg(arg)));
    } else {
        command.args(&spec.args);
    }
    #[cfg(not(windows))]
    command.args(&spec.args);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start {}: {e}", spec.program.display()))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    tokio::select! {
        biased;
        _=cancel=>{
            stop(&mut child).await;
            Err("Cancelled".into())
        }
        result=async{tokio::try_join!(child.wait(),drain(stdout,log),drain(stderr,log))}=>{
            let (status,_,_)=result.map_err(|e|e.to_string())?;
            if status.success(){Ok(())}else{Err(status.to_string())}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "subprocess helper invoked by cancellation test"]
    fn slow_helper() {
        eprintln!("ready");
        std::thread::sleep(std::time::Duration::from_secs(15));
    }

    #[test]
    #[ignore = "child process for the output drain test"]
    fn pipe_writer() {
        use std::io::Write;
        let content = "界".repeat(32768);
        for (mut pipe, end) in [
            (Box::new(std::io::stdout()) as Box<dyn Write>, "last output"),
            (
                Box::new(std::io::stderr()) as Box<dyn Write>,
                "last diagnostic",
            ),
        ] {
            write!(pipe, "{content}{end}").unwrap();
            pipe.flush().unwrap();
        }
    }

    #[tokio::test]
    async fn drains_both_child_pipes_before_returning() {
        let spec = CommandSpec {
            program: std::env::current_exe().unwrap(),
            args: ["--ignored", "--exact", "tests::pipe_writer", "--nocapture"]
                .map(Into::into)
                .into(),
        };
        let (tx, mut rx) = mpsc::channel(1024);
        let (_stop, mut cancel) = oneshot::channel();
        tokio::time::timeout(
            std::time::Duration::from_secs(15),
            execute(&spec, &tx, &mut cancel),
        )
        .await
        .unwrap()
        .unwrap();
        drop(tx);
        let mut output = String::new();
        while let Some(chunk) = rx.recv().await {
            output.push_str(&chunk);
        }
        assert_eq!(output.matches('界').count(), 65536);
        assert!(output.contains("last output") && output.contains("last diagnostic"));
    }

    #[tokio::test]
    async fn utf8_split_by_pipe_boundary() {
        let input = format!("{}界 ✓", "a".repeat(4095));
        let (tx, mut rx) = mpsc::channel(4);
        drain(input.as_bytes(), &tx).await.unwrap();
        drop(tx);
        let mut text = String::new();
        while let Some(chunk) = rx.recv().await {
            text.push_str(&chunk)
        }
        assert_eq!(text, input);
    }

    #[tokio::test]
    async fn cancelled_before_launch() {
        let (stop, mut cancel) = oneshot::channel();
        let (tx, _rx) = mpsc::channel(1);
        stop.send(()).unwrap();
        let spec = CommandSpec {
            program: "does-not-exist".into(),
            args: vec![],
        };
        assert_eq!(
            execute(&spec, &tx, &mut cancel).await.unwrap_err(),
            "Cancelled"
        );
    }

    #[tokio::test]
    async fn cancels_running_process() {
        let command = CommandSpec {
            program: std::env::current_exe().unwrap(),
            args: ["--ignored", "--exact", "tests::slow_helper", "--nocapture"]
                .map(Into::into)
                .into(),
        };
        let (tx, mut rx) = mpsc::channel(32);
        let (stop, mut cancel) = oneshot::channel();
        let task = tokio::spawn(async move { execute(&command, &tx, &mut cancel).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            let mut text = String::new();
            while !text.contains("ready") {
                text.push_str(&rx.recv().await.unwrap())
            }
            stop.send(()).unwrap();
            assert_eq!(task.await.unwrap().unwrap_err(), "Cancelled");
        })
        .await
        .unwrap();
    }
}
pub mod tools;

pub fn show_source(file: &std::path::Path) -> std::io::Result<()> {
    if !file.is_absolute()
        || !file.is_file()
        || !matches!(
            file.extension().and_then(|e| e.to_str()),
            Some("xml" | "smali" | "yml" | "json")
        )
    {
        return Err(std::io::Error::other("Unsupported source file"));
    }
    open_target(file.as_os_str())
}
pub fn show_folder(dir: &std::path::Path) -> std::io::Result<()> {
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(std::io::Error::other(
            "Output folder is no longer available.",
        ));
    }
    open_target(dir.as_os_str())
}

fn license_document(root: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;
    const TEXT: &str = concat!(
        include_str!("../../../LICENSE.md"),
        "\n\nNOTICE\n\n",
        include_str!("../../../NOTICE"),
        "\n\n",
        include_str!("../../../LICENSE-APACHE")
    );
    std::fs::create_dir_all(root)?;
    let path = root.join("PulseAPK License.txt");
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(TEXT.as_bytes())?;
    file.persist(&path)?;
    Ok(path)
}

pub fn open_license() -> std::io::Result<()> {
    let path = license_document(&profile::root()?.join("rust/legal"))?;
    open_target(path.as_os_str())
}

#[test]
fn offline_license_includes_notice() {
    let dir = tempfile::tempdir().unwrap();
    let path = license_document(dir.path()).unwrap();
    assert_eq!(path, license_document(dir.path()).unwrap());
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(text.contains(include_str!("../../../LICENSE-APACHE")));
    assert!(text.contains(include_str!("../../../LICENSE.md")));
    assert!(text.contains(include_str!("../../../NOTICE")));
}

#[derive(Debug, Clone, Copy)]
pub enum Website {
    Releases,
    Project,
    Developer,
    Support,
    Java,
    PlatformTools,
    FridaReleases,
}
impl Website {
    pub fn open(self) -> std::io::Result<()> {
        let url = match self {
            Self::Java => "https://adoptium.net/temurin/releases/",
            Self::FridaReleases => "https://github.com/frida/frida/releases",
            Self::PlatformTools => "https://developer.android.com/tools/releases/platform-tools",
            Self::Releases => "https://github.com/deemoun/PulseAPK-Core/releases",
            Self::Project => "https://github.com/deemoun/PulseAPK-Core",
            Self::Developer => "https://yarygintech.com/",
            Self::Support => "https://yarygintech.com/support-work/",
        };
        open_target(std::ffi::OsStr::new(url))
    }
}

fn open_target(target: &std::ffi::OsStr) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(target).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
pub mod device;
pub mod project;
pub mod screenshot;
pub mod signing;
pub mod source_debug;
