// One explicit capture to a new local file. No file is written on the device.
use pulse_core::Settings;
use std::{
    io::{Cursor, Write},
    path::PathBuf,
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command, sync::oneshot};

const LIMIT: usize = 64 * 1024 * 1024;
fn save(bytes: Vec<u8>, path: PathBuf) -> Result<PathBuf, String> {
    if bytes.len() > LIMIT || !bytes.ends_with(b"\x00\x00\x00\x00IEND\xaeB\x60\x82") {
        return Err("Incomplete or oversized screenshot.".into());
    }
    let decoder = png::Decoder::new(Cursor::new(&bytes));
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader
        .output_buffer_size()
        .filter(|n| *n <= LIMIT)
        .ok_or("Screenshot exceeds the image size limit.")?;
    reader
        .next_frame(&mut vec![0; size])
        .map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Choose a destination.")?)
        .map_err(|e| e.to_string())?;
    tmp.write_all(&bytes).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist_noclobber(&path)
        .map_err(|e| format!("Choose a new PNG file. {e}"))?;
    Ok(path)
}

pub async fn capture(
    settings: Settings,
    serial: String,
    path: PathBuf,
    mut cancel: oneshot::Receiver<()>,
) -> Result<PathBuf, String> {
    if !settings.is_device_tools_enabled
        || serial.is_empty()
        || serial.starts_with('-')
        || serial.chars().any(char::is_whitespace)
    {
        return Err("Select an online device.".into());
    }
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        || path.exists()
    {
        return Err("Choose a new PNG file.".into());
    }
    if !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
        return Err("Cancelled".into());
    }
    let mut command = Command::new(if settings.adb_path.is_empty() {
        "adb"
    } else {
        &settings.adb_path
    });
    command
        .args(["-s", &serial, "exec-out", "screencap", "-p"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().unwrap().take(LIMIT as u64 + 1);
    let mut data = Vec::new();
    tokio::select! {
        biased;
        _=&mut cancel=>{let _=child.kill().await;return Err("Cancelled".into())}
        _=tokio::time::sleep(Duration::from_secs(30))=>{let _=child.kill().await;return Err("Screenshot timed out.".into())}
        result=async{
            stdout.read_to_end(&mut data).await?;
            drop(stdout);
            child.wait().await
        }=>{
            if !result.map_err(|e|e.to_string())?.success(){return Err("ADB screenshot failed. Refresh the device list.".into())}
        }
    }
    tokio::task::spawn_blocking(move || save(data, path))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_images_and_refuses_existing_files() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("test.png");
        let mut bytes = Vec::new();
        png::Encoder::new(&mut bytes, 1, 1)
            .write_header()
            .unwrap()
            .write_image_data(&[123])
            .unwrap();
        assert!(save(bytes[..12].into(), path.clone()).is_err());
        assert!(!path.exists());
        save(bytes.clone(), path.clone()).unwrap();
        assert!(save(bytes.clone(), path.clone()).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn fake_device_uses_selected_serial() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let adb = root.path().join("test adb");
        let png = root.path().join("fixture.png");
        let mut bytes = Vec::new();
        png::Encoder::new(&mut bytes, 1, 1)
            .write_header()
            .unwrap()
            .write_image_data(&[127])
            .unwrap();
        std::fs::write(&png, &bytes).unwrap();
        std::fs::write(
            &adb,
            r#"#!/bin/sh
[ "$*" = "-s test-42 exec-out screencap -p" ] || exit 1
cat "$(dirname "$0")/fixture.png"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o700)).unwrap();
        let settings = Settings {
            is_device_tools_enabled: true,
            adb_path: adb.display().to_string(),
            ..Settings::default()
        };
        let (_stop, cancel) = oneshot::channel();
        let path = capture(
            settings,
            "test-42".into(),
            root.path().join("out.png"),
            cancel,
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
