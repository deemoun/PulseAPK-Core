pub mod profile;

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
    let mut buf = [0; 4096];
    loop {
        let len = stream.read(&mut buf).await?;
        if len == 0 {
            return Ok(());
        }
        let _ = log.try_send(String::from_utf8_lossy(&buf[..len]).into_owned());
    }
}

pub async fn execute(
    spec: &CommandSpec,
    log: &mpsc::Sender<String>,
    cancel: &mut oneshot::Receiver<()>,
) -> Result<(), String> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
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
            let _=child.kill().await;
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
