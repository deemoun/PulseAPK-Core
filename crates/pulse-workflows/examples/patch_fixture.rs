// Smoke test the same version edit and signing path as the desktop.
use std::{env, path::PathBuf};
use tokio::sync::{mpsc, oneshot};
#[tokio::main]
async fn main() -> Result<(), String> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let folder = args.next().ok_or("Missing output")?;
    for (i, apk) in args.enumerate() {
        let (tx, mut rx) = mpsc::channel(128);
        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                eprint!("{line}");
            }
        });
        let (_stop, cancel) = oneshot::channel();
        let result = pulse_workflows::patch::patch(
            Default::default(),
            apk,
            folder.clone(),
            format!("patch-{i}.apk"),
            tx,
            cancel,
        )
        .await?;
        println!("{}", result.signed?.ok_or("No signed APK")?.display());
    }
    Ok(())
}
