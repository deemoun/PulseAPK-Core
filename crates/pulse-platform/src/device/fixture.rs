// Cooperative checkpoint debugging. No configurable package, command or script.
use super::{Settings, base};
use pulse_core::CommandSpec;
use std::{
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::{mpsc, oneshot, watch},
    time::{sleep, timeout},
};

pub mod debugger;

const PACKAGE: &str = "org.pulse.fixture";
const FAILED: &str = "FixtureUnavailable";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Step,
    Resume,
    Pause,
    BreakAt(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub pid: u32,
    pub step: u32,
    pub playing: bool,
    pub breakpoint: Option<u32>,
}

fn parse(line: &str, id: &str) -> Option<(u32, u32)> {
    let line = line
        .trim()
        .strip_prefix(id)?
        .strip_prefix(" Frida 17.9.5 | pid ")?;
    let (pid, step) = line.split_once(" | step ")?;
    let pid = pid.parse::<u32>().ok()?;
    let step = step.parse::<u32>().ok()?;
    (pid > 0 && (1..1_000_000_000).contains(&step)).then_some((pid, step))
}

struct Bridge(CommandSpec);
impl Bridge {
    async fn launch(&self) -> Result<(), String> {
        let launch = self.adb(
            &[
                "shell",
                "am",
                "start",
                "-W",
                "-n",
                "org.pulse.fixture/.MainActivity",
            ],
            None,
        );
        let result = timeout(Duration::from_secs(15), launch)
            .await
            .map_err(|_| "Timeout")??;
        if !result.contains("Status: ok") {
            return Err(FAILED.into());
        }
        Ok(())
    }
    async fn request(&self, advance: bool) -> Result<String, String> {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| FAILED)?
            .as_nanos()
            .to_string();
        let op = if advance { "step" } else { "inspect" };
        let request = format!("{id} {op}\n");
        self.adb(
            &["shell", "-T", "run-as", PACKAGE, "tee", "files/request"],
            Some(&request),
        )
        .await?;
        Ok(id)
    }

    async fn adb(&self, args: &[&str], input: Option<&str>) -> Result<String, String> {
        let mut child = Command::new(&self.0.program)
            .args(&self.0.args)
            .args(args)
            .kill_on_drop(true)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "DeviceFailed")?;
        if let Some(data) = input {
            let mut stdin = child.stdin.take().ok_or(FAILED)?;
            stdin.write_all(data.as_bytes()).await.map_err(|_| FAILED)?;
        }
        let mut buf = Vec::new();
        child
            .stdout
            .take()
            .ok_or(FAILED)?
            .take(4097)
            .read_to_end(&mut buf)
            .await
            .map_err(|_| FAILED)?;
        if buf.len() > 4096 || !child.wait().await.is_ok_and(|s| s.success()) {
            return Err(FAILED.into());
        }
        String::from_utf8(buf).map_err(|_| FAILED.into())
    }

    async fn exchange(&self, advance: bool, expected: Option<Frame>) -> Result<(u32, u32), String> {
        let pid = self.adb(&["shell", "pidof", PACKAGE], None).await?;
        let pid = pid.trim().parse::<u32>().map_err(|_| FAILED)?;
        if expected.is_some_and(|f| f.pid != pid) {
            return Err(FAILED.into());
        }
        let id = self.request(advance).await?;
        for _ in 0..14 {
            sleep(Duration::from_millis(95)).await;
            if let Ok(line) = self
                .adb(&["shell", "run-as", PACKAGE, "cat", "files/snapshot"], None)
                .await
                && let Some((actual, step)) = parse(&line, &id)
            {
                if actual != pid
                    || expected.is_some_and(|f| step < f.step || (advance && step == f.step))
                {
                    return Err(FAILED.into());
                }
                return Ok((pid, step));
            }
        }
        Err(FAILED.into())
    }
}

pub struct Session {
    pub controls: mpsc::Receiver<Control>,
    pub frames: watch::Sender<Option<Frame>>,
    pub log: mpsc::Sender<String>,
    pub stop: oneshot::Receiver<()>,
}
impl Session {
    pub async fn run(mut self, settings: Settings, serial: String) -> Result<(), String> {
        if !settings.frida_fixture_debug {
            return Err(FAILED.into());
        }
        let bridge = Bridge(base(&settings, &serial)?);
        let work = async {
            bridge.launch().await?;
            let mut last = None;
            let mut playing = false;
            let mut breakpoint = None;
            let mut advance = false;
            loop {
                let (pid, step) = timeout(Duration::from_secs(5), bridge.exchange(advance, last))
                    .await
                    .map_err(|_| "Timeout")??;
                if breakpoint.is_some_and(|b| step >= b) {
                    playing = false;
                    breakpoint = None;
                }
                let frame = Frame {
                    pid,
                    step,
                    playing,
                    breakpoint,
                };
                if last != Some(frame) {
                    let _ = self.log.try_send(format!(
                        "Frida 17.9.5 • PID {pid} • MainActivity.checkpoint → {step}\n"
                    ));
                    self.frames.send_replace(Some(frame));
                    last = Some(frame);
                }
                let delay = if playing { 400 } else { 1200 };
                let command = tokio::select! {
                    biased;
                    input = self.controls.recv() => input,
                    _ = sleep(Duration::from_millis(delay)) => {
                        advance = playing;
                        continue;
                    }
                };
                match command {
                    Some(Control::Resume) => {
                        playing = true;
                        breakpoint = None;
                        advance = true;
                    }
                    Some(Control::BreakAt(n)) if n > step => {
                        playing = true;
                        breakpoint = Some(n);
                        advance = true;
                    }
                    Some(control) => {
                        playing = false;
                        breakpoint = None;
                        advance = control == Control::Step;
                    }
                    None => return Ok(()),
                }
            }
        };
        tokio::select! {
            biased;
            _ = &mut self.stop => Ok(()),
            result = work => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_correlated_live_frames() {
        let line = "120 Frida 17.9.5 | pid 512 | step 6";
        assert_eq!(parse(line, "120"), Some((512, 6)));
        assert!(parse(line, "12").is_none());
        for bad in ["0", "-1", "one", "1000000000", "1\n2"] {
            assert!(parse(&line.replace("step 6", &format!("step {bad}")), "120").is_none());
        }
        assert!(parse(&line.replace("512", "0"), "120").is_none());
        assert!(parse(&line.replace("17.9", "16.9"), "120").is_none());
    }
}
