// Read-only Java state for the bundled debug fixture. Only registered source
// locations may suspend its event thread. There is no expression evaluator.
mod inspect;
mod wire;
use super::{Bridge, Settings, base};
use inspect::Inspector;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Duration, timeout},
};
use wire::{Wire, put};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point {
    Advance,
    Checkpoint,
    Reply,
}
impl Point {
    pub const ALL: [Self; 3] = [Self::Advance, Self::Checkpoint, Self::Reply];
    pub fn name(self) -> &'static str {
        match self {
            Self::Advance => "advance",
            Self::Checkpoint => "checkpoint",
            Self::Reply => "checkReply",
        }
    }
    pub fn line(self) -> u32 {
        match self {
            Self::Advance => 53,
            Self::Checkpoint => 16,
            Self::Reply => 63,
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub enum Command {
    Toggle(Point),
    Trigger,
    Continue,
}
#[derive(Debug, Clone)]
pub struct StackEntry {
    pub label: String,
    pub locals: Vec<String>,
}
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub hit: Point,
    pub thread: String,
    pub fields: Vec<String>,
    pub stack: Vec<StackEntry>,
}
#[derive(Debug, Clone)]
pub struct State {
    pub pid: u32,
    pub enabled: Vec<Point>,
    pub stopped: Option<Snapshot>,
    pub hits: u32,
}

pub struct Session {
    pub controls: mpsc::Receiver<Command>,
    pub states: watch::Sender<Option<State>>,
    pub log: mpsc::Sender<String>,
    pub stop: oneshot::Receiver<()>,
}
impl Session {
    pub async fn run(mut self, settings: Settings, serial: String) -> Result<(), String> {
        if !settings.frida_fixture_debug {
            return Err(super::FAILED.into());
        }
        let bridge = Bridge(base(&settings, &serial)?);
        let pid = tokio::select! {
            _=&mut self.stop=>return Ok(()),
            p=async{
                bridge.launch().await?;
                let (pid,_)=timeout(Duration::from_secs(5),bridge.exchange(false,None)).await.map_err(|_|"Timeout")??;
                Ok::<_,String>(pid)
            }=>p?,
        };
        let forward = async {
            bridge
                .adb(&["forward", "tcp:0", &format!("jdwp:{pid}")], None)
                .await
        };
        let port = timeout(Duration::from_secs(5), forward)
            .await
            .map_err(|_| "Timeout")??;
        let port = port.trim().parse::<u16>().map_err(|_| "DeviceFailed")?;
        let result = self.connected(&bridge, port, pid).await;
        let endpoint = format!("tcp:{port}");
        let cleanup = async { bridge.adb(&["forward", "--remove", &endpoint], None).await };
        if !matches!(timeout(Duration::from_secs(2), cleanup).await, Ok(Ok(_))) {
            let _ = self
                .log
                .try_send(format!("ADB • {endpoint} • cleanup failed\n"));
            return Err("DeviceFailed".into());
        }
        result
    }

    async fn connected(&mut self, bridge: &Bridge, port: u16, pid: u32) -> Result<(), String> {
        let mut w = tokio::select! {
            _=&mut self.stop=>return Ok(()),
            result=timeout(Duration::from_secs(6),Wire::open(port))=>result.map_err(|_|"Timeout")?.map_err(|e|e.to_string())?,
        };
        let work = async {
            let mut inspector = Inspector::new(&mut w)
                .await
                .map_err(|e| format!("MainActivity.java • {e}"))?;
            inspector
                .toggle(&mut w, Point::Checkpoint)
                .await
                .map_err(|e| e.to_string())?;
            let mut state = State {
                pid,
                enabled: inspector.enabled(),
                stopped: None,
                hits: 0,
            };
            let mut thread = None;
            let _ = self
                .log
                .try_send(format!("JDWP • org.pulse.fixture • PID {pid}\n"));
            loop {
                self.states.send_replace(Some(state.clone()));
                let command = tokio::select! {
                    biased;
                    ready=w.ready()=>{
                        ready.map_err(|_|super::FAILED)?;
                        let (id,snapshot)=timeout(Duration::from_secs(10),inspector.stopped(&mut w)).await.map_err(|_|"Timeout")?.map_err(|e|format!("JDWP • {e}"))?;
                        thread=Some(id);
                        state.hits+=1;
                        let _=self.log.try_send(format!("#{} • {} • {}\n",state.hits,snapshot.thread,snapshot.stack[0].label));
                        state.stopped=Some(snapshot);
                        continue;
                    }
                    command=self.controls.recv()=>command,
                };
                match command {
                    Some(Command::Toggle(point)) => {
                        inspector
                            .toggle(&mut w, point)
                            .await
                            .map_err(|e| e.to_string())?;
                        state.enabled = inspector.enabled();
                    }
                    Some(Command::Continue) if thread.is_some() => {
                        let mut args = vec![];
                        put(&mut args, thread.take().unwrap(), w.sizes.object);
                        w.call(11, 3, &args).await.map_err(|e| e.to_string())?;
                        state.stopped = None;
                    }
                    Some(Command::Trigger) if thread.is_none() => {
                        timeout(Duration::from_secs(3), bridge.request(true))
                            .await
                            .map_err(|_| "Timeout")??;
                    }
                    Some(_) => (),
                    None => return Ok(()),
                }
            }
        };
        let result = tokio::select! {biased; _=&mut self.stop=>Ok(()),r=work=>r};
        // Dispose releases all breakpoint requests and suspended threads.
        // Closing the socket also releases the session after a transport error.
        let _ = timeout(Duration::from_millis(500), w.call(1, 6, &[])).await;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixture_sources_match_breakpoints() {
        let src = include_str!("../../../../../tests/tools/PulseDebugFixture/MainActivity.java");
        for (point, code) in [
            (Point::Advance, "count = checkpoint(count)"),
            (Point::Checkpoint, "return previous + 1"),
            (Point::Reply, "if (reply.equals"),
        ] {
            assert!(
                src.lines()
                    .nth(point.line() as usize - 1)
                    .unwrap()
                    .contains(code)
            );
        }
    }
}
