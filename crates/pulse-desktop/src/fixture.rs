use super::*;
use iced::widget::column;
use pulse_platform::device::fixture::{Control, Frame, Session};
use tokio::sync::watch;

pub(super) struct Live {
    controls: mpsc::Sender<Control>,
    pub frames: watch::Receiver<Option<Frame>>,
    target: String,
}

#[derive(Debug, Clone)]
pub(super) enum Event {
    Connect,
    Target(String),
    Send(Control),
}

impl App {
    pub(super) fn fixture_event(&mut self, event: Event) -> Task<Msg> {
        if self.page != Tool(Job::Devices)
            || !self.settings.is_device_tools_enabled
            || !self.settings.frida_fixture_debug
            || !self.devices.contains(&self.serial)
            || self.device.pending.is_some()
            || self.closing
        {
            return Task::none();
        }
        match event {
            Event::Connect if self.running.is_none() => {
                let (tx, controls) = mpsc::channel(1);
                let (frames, rx) = watch::channel(None);
                let (stop, cancel) = oneshot::channel();
                let (log, output) = mpsc::channel(32);
                self.running = Some(Running {
                    stop: Some(stop),
                    log: output,
                });
                self.debug = Some(Live {
                    controls: tx,
                    frames: rx,
                    target: String::new(),
                });
                self.console.clear();
                self.console_filter.clear();
                self.reveal = None;
                self.status = self.tr("FixtureConnecting").into();
                return Task::perform(
                    Session {
                        controls,
                        frames,
                        log,
                        stop: cancel,
                    }
                    .run(self.settings.clone(), self.serial.clone()),
                    |result| Msg::Done(None, result.map(|_| None)),
                );
            }
            Event::Send(control) => {
                if let Some(live) = &self.debug
                    && live.frames.borrow().is_some()
                {
                    let _ = live.controls.try_send(control);
                }
            }
            Event::Target(value) => {
                if let Some(live) = &mut self.debug
                    && value.len() <= 9
                    && value.bytes().all(|b| b.is_ascii_digit())
                {
                    live.target = value;
                }
            }
            _ => (),
        }
        Task::none()
    }

    pub(super) fn fixture_panel(&self, selected: bool) -> Element<'_, Msg> {
        let mut panel = column![text(self.tr("FixtureDebug")).size(16).font(MEDIUM)]
            .spacing(12)
            .width(Fill);
        if let Some(live) = &self.debug {
            if let Some(frame) = *live.frames.borrow() {
                let enabled = self.running.as_ref().is_some_and(|job| job.stop.is_some())
                    && live.controls.capacity() > 0;
                let send = |control| Msg::Fixture(Event::Send(control));
                let target = live.target.parse::<u32>().ok().filter(|n| *n > frame.step);
                let position = format!(
                    "MainActivity.checkpoint   {} → {}",
                    frame.step - 1,
                    frame.step
                );
                panel = panel
                    .push(text(position).font(design::CODE).size(18))
                    .push(
                        text(format!(
                            "Frida 17.9.5   •   PID {}{}",
                            frame.pid,
                            frame
                                .breakpoint
                                .map(|n| format!("   •   {} {n}", self.tr("FixtureBreak")))
                                .unwrap_or_default()
                        ))
                        .size(14),
                    )
                    .push(
                        row![
                            button(self.tr("FixtureStep")).on_press_maybe(
                                (enabled && !frame.playing).then_some(send(Control::Step))
                            ),
                            button(self.tr(if frame.playing {
                                "FixturePause"
                            } else {
                                "FixtureResume"
                            }))
                            .on_press_maybe(enabled.then_some(send(
                                if frame.playing {
                                    Control::Pause
                                } else {
                                    Control::Resume
                                }
                            ))),
                            self.clearable("123", &live.target)
                                .width(105)
                                .padding(7)
                                .style(design::input)
                                .on_input(|s| Msg::Fixture(Event::Target(s))),
                            button(self.tr("FixtureBreak")).on_press_maybe(
                                target
                                    .filter(|_| enabled && !frame.playing)
                                    .map(|n| send(Control::BreakAt(n)))
                            )
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    );
            } else {
                panel = panel.push(text(self.tr("FixtureConnecting")));
            }
        } else {
            panel = panel.push(
                row![
                    button(self.tr("FixtureConnect"))
                        .on_press_maybe(selected.then_some(Msg::Fixture(Event::Connect))),
                    button(self.tr("JavaBreakpoints"))
                        .style(design::secondary)
                        .on_press_maybe(
                            selected.then_some(Msg::Debugger(debugger::Event::Connect))
                        )
                ]
                .spacing(10),
            );
        }
        container(panel).style(design::panel).padding(15).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;
    use tokio::time::{sleep, timeout};

    fn dispatch(app: &mut App, event: Event) {
        let _ = app.update(Msg::Fixture(event));
    }

    #[test]
    fn requires_separate_consent_and_selection() {
        let mut app = App::new();
        app.settings = Settings::default();
        app.page = Tool(Job::Devices);
        app.serial = "test".into();
        app.devices = vec![app.serial.clone()];
        assert!(!app.settings.frida_fixture_debug);
        app.settings.is_device_tools_enabled = true;
        app.settings.frida_diagnostics = true;
        dispatch(&mut app, Event::Connect);
        assert!(app.running.is_none());
        let _ = app.update(Msg::FixtureEnabled(true));
        app.devices.clear();
        dispatch(&mut app, Event::Connect);
        assert!(app.running.is_none());
        app.devices.push(app.serial.clone());
        app.settings.is_device_tools_enabled = false;
        dispatch(&mut app, Event::Connect);
        assert!(app.running.is_none());
    }

    async fn wait_for(app: &mut App, check: impl Fn(Frame) -> bool) -> Frame {
        timeout(Duration::from_secs(22), async {
            loop {
                let _ = app.update(Msg::Tick);
                let _ = app.view();
                let rx = &mut app.debug.as_mut().unwrap().frames;
                if let Some(frame) = *rx.borrow_and_update()
                    && check(frame)
                {
                    println!("{} • checkpoint {}", app.status, frame.step);
                    return frame;
                }
                rx.changed().await.expect("fixture session ended early");
            }
        })
        .await
        .expect("fixture reply timed out")
    }

    fn connect(app: &mut App) -> tokio::task::JoinHandle<Msg> {
        let task = app.update(Msg::Fixture(Event::Connect));
        let mut events = iced_runtime::task::into_stream(task).unwrap();
        tokio::spawn(async move {
            while let Some(action) = events.next().await {
                if let iced_runtime::Action::Output(msg) = action {
                    return msg;
                }
            }
            panic!("no completion")
        })
    }

    async fn disconnect(app: &mut App, task: tokio::task::JoinHandle<Msg>) {
        let _ = app.update(Msg::Cancel);
        let done = timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(done, Msg::Done(None, Ok(None))));
        let _ = app.update(done);
        assert!(app.running.is_none() && app.debug.is_none());
        println!("Disconnected");
    }

    #[tokio::test]
    #[ignore = "requires a disposable PulseTest AVD running the Pulse debug fixture"]
    async fn live() {
        let mut app = App::new();
        let serial = std::env::var("PULSE_DEBUG_SERIAL").unwrap();
        let adb = std::env::var("PULSE_DEBUG_ADB").unwrap();
        assert!(serial.starts_with("emulator-"));
        let avd = std::process::Command::new(&adb)
            .args(["-s", &serial, "emu", "avd", "name"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&avd.stdout).lines().next(),
            Some("PulseTest")
        );
        app.settings = Settings {
            adb_path: adb,
            ..Default::default()
        };
        let _ = app.update(Msg::Devices(true));
        let _ = app.update(Msg::FixtureEnabled(true));
        let _ = app.update(Msg::Page(Tool(Job::Devices)));
        app.devices = vec![serial.clone()];
        let _ = app.update(Msg::Serial(serial));
        let task = connect(&mut app);
        let start = wait_for(&mut app, |_| true).await;
        assert!(!start.playing);
        dispatch(&mut app, Event::Send(Control::Step));
        let single = wait_for(&mut app, |f| f.step > start.step).await;
        assert_eq!(single.step, start.step + 1);
        assert!(!single.playing);
        let target = single.step + 3;
        dispatch(&mut app, Event::Target(target.to_string()));
        dispatch(&mut app, Event::Send(Control::BreakAt(target)));
        wait_for(&mut app, |f| f.playing && f.breakpoint == Some(target)).await;
        let hit = wait_for(&mut app, |f| !f.playing).await;
        assert_eq!(hit.step, target);
        dispatch(&mut app, Event::Send(Control::Resume));
        wait_for(&mut app, |f| f.playing && f.step >= target + 2).await;
        dispatch(&mut app, Event::Send(Control::Pause));
        let paused = wait_for(&mut app, |f| !f.playing).await;
        assert_eq!(paused.pid, start.pid);
        sleep(Duration::from_millis(1600)).await;
        assert_eq!(*app.debug.as_ref().unwrap().frames.borrow(), Some(paused));
        disconnect(&mut app, task).await;
        let task = connect(&mut app);
        assert_eq!(wait_for(&mut app, |_| true).await, paused);
        disconnect(&mut app, task).await;
    }
}
