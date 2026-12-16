// One user-initiated, bounded screen recording. The only remote filenames are
// generated here. Nothing entered in the UI is interpolated into a shell command.
use super::base;
use pulse_core::{CommandSpec, Settings};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::AsyncWriteExt,
    process::Command,
    sync::{mpsc, oneshot},
    time::timeout,
};

pub const SECONDS: u64 = 180;

fn adb(spec: &CommandSpec) -> Command {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
}

async fn checked(
    command: &mut Command,
    seconds: u64,
    log: &mpsc::Sender<String>,
) -> Result<(), String> {
    let output = timeout(Duration::from_secs(seconds), command.output())
        .await
        .map_err(|_| "Timeout")?
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let _ = log.try_send(String::from_utf8_lossy(&output.stderr).into_owned());
        return Err("RecordingFailed".into());
    }
    Ok(())
}

fn valid_video(path: &Path) -> std::io::Result<bool> {
    let mut input = File::open(path)?;
    let len = input.metadata()?.len();
    let (mut offset, mut filetype, mut movie, mut data) = (0, false, false, false);
    while len - offset >= 8 {
        input.seek(SeekFrom::Start(offset))?;
        let mut hdr = [0; 8];
        input.read_exact(&mut hdr)?;
        let (size, header) = match u32::from_be_bytes(hdr[..4].try_into().unwrap()) {
            0 => (len - offset, 8),
            1 => {
                let mut ext = [0; 8];
                input.read_exact(&mut ext)?;
                (u64::from_be_bytes(ext), 16)
            }
            n => (u64::from(n), 8),
        };
        if size < header || size > len - offset {
            return Ok(false);
        }
        if size > header {
            match &hdr[4..] {
                b"ftyp" => filetype = true,
                b"moov" => movie = true,
                b"mdat" => data = true,
                _ => (),
            }
        }
        offset += size;
    }
    Ok(offset == len && filetype && movie && data)
}

async fn record_to(
    spec: &CommandSpec,
    remote: &str,
    local: &Path,
    stop: oneshot::Receiver<()>,
    log: &mpsc::Sender<String>,
) -> Result<(), String> {
    // Ctrl-C on this dedicated PTY lets screenrecord finalize its own MP4.
    let mut child = adb(spec)
        .args([
            "shell",
            "-tt",
            "screenrecord",
            "--time-limit",
            &SECONDS.to_string(),
            remote,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().unwrap();
    let mut wait = Box::pin(child.wait_with_output());
    let done=tokio::select!{
        result=&mut wait=>result,
        _=async{tokio::select!{_=stop=>(),_=tokio::time::sleep(Duration::from_secs(SECONDS))=>()}}=>{
            let _=stdin.write_all(&[3]).await;
            drop(stdin);
            timeout(Duration::from_secs(15),wait).await.map_err(|_|"Timeout")?
        }
    }.map_err(|e|e.to_string())?;
    if !done.status.success() && done.status.code() != Some(130) {
        let _ = log.try_send(String::from_utf8_lossy(&done.stdout).into_owned());
        let _ = log.try_send(String::from_utf8_lossy(&done.stderr).into_owned());
        return Err("RecordingFailed".into());
    }
    checked(adb(spec).args(["pull", remote]).arg(local), 120, log).await?;
    if !valid_video(local).unwrap_or(false) {
        return Err("InvalidVideo".into());
    }
    Ok(())
}

pub async fn capture(
    settings: Settings,
    serial: String,
    path: PathBuf,
    mut stop: oneshot::Receiver<()>,
    log: mpsc::Sender<String>,
) -> Result<PathBuf, String> {
    let spec = base(&settings, &serial)?;
    if !path.is_absolute()
        || path.exists()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
    {
        return Err("NewVideo".into());
    }
    if !matches!(stop.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    let scratch = tempfile::Builder::new()
        .prefix("pulse-")
        .rand_bytes(16)
        .tempdir_in(path.parent().ok_or("NewVideo")?)
        .map_err(|e| e.to_string())?;
    let id = scratch.path().file_name().unwrap().to_string_lossy();
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("RecordingFailed".into());
    }
    let dir = format!("/data/local/tmp/{id}");
    let remote = format!("{dir}/screen.mp4");
    let local = scratch.path().join("screen.mp4");
    checked(
        adb(&spec).args(["shell", "mkdir", "-m", "700", &dir]),
        10,
        &log,
    )
    .await?;
    let result = if matches!(stop.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        record_to(&spec, &remote, &local, stop, &log).await
    } else {
        Err("Cancelled".into())
    };
    let cleanup = checked(adb(&spec).args(["shell", "rm", "-f", &remote]), 10, &log).await;
    let remove = checked(adb(&spec).args(["shell", "rmdir", &dir]), 10, &log).await;
    if cleanup.is_err() || remove.is_err() {
        let _ = log.try_send(format!("Cleanup failed: {remote}\n"));
    }
    result?;
    tempfile::TempPath::try_from_path(local)
        .map_err(|e| e.to_string())?
        .persist_noclobber(&path)
        .map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_truncated_mp4() {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), b"\0\0\0\x10ftyp1234").unwrap();
        assert!(!valid_video(file.path()).unwrap());
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn simulated_recording_stop_pull_cleanup() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let adb = tmp.path().join("test adb");
        std::fs::write(
            &adb,
            r#"#!/bin/sh
dir=$(dirname "$0")
echo "$*" >> "$dir/actions"
[ "$1" = "-s" ] && [ "$2" = "emulator-5554" ] || exit 2
case "$3 $4" in
"shell mkdir"|"shell rm"|"shell rmdir") exit 0;;
"shell -tt")
    echo ready > "$dir/ready"
    [ "$(od -An -tu1 -N1 | tr -d ' ')" = 3 ] || exit 4
    ;;
"pull "*)
    printf '\000\000\000\014ftypisom\000\000\000\014mdat1234\000\000\000\014moov1234' > "$5";;
*) exit 3;;
esac
"#,
        )
        .unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o700)).unwrap();
        let prefs = Settings {
            is_device_tools_enabled: true,
            adb_path: adb.display().to_string(),
            ..Settings::default()
        };
        let (tx, _rx) = mpsc::channel(16);
        let (stop, cancel) = oneshot::channel();
        let path = tmp.path().join("movie 1.mp4");
        let task = tokio::spawn(capture(
            prefs.clone(),
            "emulator-5554".into(),
            path.clone(),
            cancel,
            tx.clone(),
        ));
        timeout(Duration::from_secs(5), async {
            while !tmp.path().join("ready").exists() {
                tokio::time::sleep(Duration::from_millis(15)).await
            }
        })
        .await
        .unwrap();
        stop.send(()).unwrap();
        assert_eq!(task.await.unwrap().unwrap(), path);
        let actions = std::fs::read_to_string(tmp.path().join("actions")).unwrap();
        assert!(actions.contains("screenrecord --time-limit 180"));
        assert!(actions.contains("shell rm -f") && actions.contains("shell rmdir"));
        let (_stop, cancel) = oneshot::channel();
        assert!(
            capture(prefs, "emulator-5554".into(), path, cancel, tx)
                .await
                .is_err()
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("actions")).unwrap(),
            actions
        );
    }
}
