use super::*;
use iced::widget::column;
use pulse_platform::device::fixture::debugger::{Command, Point, Session, State};
use tokio::sync::watch;

pub(super) struct Live {
    commands: mpsc::Sender<Command>,
    states: watch::Receiver<Option<State>>,
    selection: Option<(u32, usize)>,
}

#[derive(Debug, Clone)]
pub(super) enum Event {
    Connect,
    Command(Command),
    Select(u32, usize),
}

impl App {
    pub(super) fn debugger_event(&mut self, event: Event) -> Task<Msg> {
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
                let (commands, controls) = mpsc::channel(4);
                let (states, rx) = watch::channel(None);
                let (stop, cancel) = oneshot::channel();
                let (log, output) = mpsc::channel(32);
                self.running = Some(Running {
                    stop: Some(stop),
                    log: output,
                });
                self.inspector = Some(Live {
                    commands,
                    states: rx,
                    selection: None,
                });
                self.console.clear();
                self.console_filter.clear();
                self.reveal = None;
                self.status.clear();
                let session = Session {
                    controls,
                    states,
                    log,
                    stop: cancel,
                };
                return Task::perform(
                    session.run(self.settings.clone(), self.serial.clone()),
                    |r| Msg::Done(None, r.map(|_| None)),
                );
            }
            Event::Command(cmd) => {
                if let Some(live) = &self.inspector
                    && live.states.borrow().is_some()
                {
                    let _ = live.commands.try_send(cmd);
                }
            }
            Event::Select(hit, index) => {
                if let Some(live) = &mut self.inspector {
                    live.selection = Some((hit, index));
                }
            }
            _ => (),
        }
        Task::none()
    }

    pub(super) fn debugger_panel(&self, live: &Live) -> Column<'_, Msg> {
        let mut view = column![
            row![
                text(self.tr("JavaBreakpoints")).font(BOLD).size(18),
                space().width(Fill),
                text("org.pulse.fixture  •  JDWP")
                    .size(14)
                    .style(design::muted)
            ]
            .align_y(iced::Center)
        ]
        .spacing(12);
        let Some(state) = live.states.borrow().clone() else {
            return view.push(text(self.tr("FixtureConnecting")));
        };
        let active =
            self.running.as_ref().is_some_and(|r| r.stop.is_some()) && live.commands.capacity() > 0;
        let send = |cmd| Msg::Debugger(Event::Command(cmd));
        let mut points = row![text("MainActivity.java").font(MEDIUM).size(14)]
            .spacing(19)
            .align_y(iced::Center);
        for p in Point::ALL {
            points = points.push(
                checkbox(state.enabled.contains(&p))
                    .style(design::checkbox)
                    .label(format!("{} : {}", p.name(), p.line()))
                    .on_toggle_maybe(
                        active
                            .then_some(move |_| Msg::Debugger(Event::Command(Command::Toggle(p)))),
                    ),
            );
        }
        view = view.push(
            container(points)
                .style(design::panel)
                .padding(13)
                .width(Fill),
        );
        let pid = format!("{}  •  PID {}", self.serial, state.pid);
        let Some(stop) = state.stopped else {
            return view
                .push(text(format!("{pid}  •  {}", self.tr("DebugReady"))).size(14))
                .push(text(self.tr("WaitingBreakpoint")).size(15))
                .push(button(self.tr("TriggerFixture")).on_press_maybe(
                    (active && !state.enabled.is_empty()).then_some(send(Command::Trigger)),
                ));
        };
        let selection = live
            .selection
            .filter(|(hits, index)| *hits == state.hits && *index < stop.stack.len())
            .map_or(0, |(_, i)| i);
        let current = &stop.stack[selection];
        let location = format!(
            "{}  •  {}  •  {}:{}  •  #{}",
            self.tr("FixturePaused"),
            stop.thread,
            stop.hit.name(),
            stop.hit.line(),
            state.hits
        );
        view = view.push(
            row![
                button(self.tr("FixtureResume"))
                    .on_press_maybe(active.then_some(send(Command::Continue))),
                text(location).size(15).font(MEDIUM),
                space().width(Fill),
                text(pid).size(13).style(design::muted)
            ]
            .spacing(12)
            .align_y(iced::Center),
        );
        let mut values = column![text(self.tr("Locals")).font(BOLD).size(15)].spacing(9);
        if current.locals.is_empty() {
            values = values.push(text(self.tr("NoLocals")).size(14).style(design::muted));
        }
        for value in &current.locals {
            values = values.push(text(value.clone()).font(Font::MONOSPACE).size(14));
        }
        values = values
            .push(space().height(4))
            .push(text(self.tr("InstanceFields")).font(BOLD).size(15));
        for field in &stop.fields {
            values = values.push(text(field.clone()).font(Font::MONOSPACE).size(14));
        }
        let mut stack = column![].spacing(3);
        for (index, item) in stop.stack.iter().enumerate() {
            let mut entry = button(
                text(format!("{index:02}  {}", item.label))
                    .size(13)
                    .font(Font::MONOSPACE),
            )
            .width(Fill)
            .padding([6, 8])
            .on_press(Msg::Debugger(Event::Select(state.hits, index)));
            if index != selection {
                entry = entry.style(button::text);
            }
            stack = stack.push(entry);
        }
        let frames = column![
            text(self.tr("StackFrames")).font(BOLD).size(15),
            scrollable(stack).height(209)
        ]
        .spacing(8);
        view.push(
            row![
                container(values)
                    .padding(14)
                    .style(design::panel)
                    .width(iced::Length::FillPortion(4))
                    .height(270),
                container(frames)
                    .padding(14)
                    .style(design::panel)
                    .width(iced::Length::FillPortion(6))
                    .height(270)
            ]
            .spacing(12),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;
    use tokio::time::timeout;
    fn send(app: &mut App, command: Command) {
        let _ = app.update(Msg::Debugger(Event::Command(command)));
    }
    #[test]
    fn consent_and_selected_device_required() {
        let mut app = App::new();
        app.settings = Settings {
            is_device_tools_enabled: true,
            ..Default::default()
        };
        app.page = Tool(Job::Devices);
        app.serial = "test".into();
        app.devices = vec![app.serial.clone()];
        let _ = app.update(Msg::Debugger(Event::Connect));
        assert!(app.running.is_none());
        app.settings.frida_fixture_debug = true;
        app.devices.clear();
        let _ = app.update(Msg::Debugger(Event::Connect));
        assert!(app.running.is_none());
    }

    async fn wait(app: &mut App, check: impl Fn(&State) -> bool) -> State {
        timeout(Duration::from_secs(18), async {
            loop {
                let _ = app.update(Msg::Tick);
                let _ = app.view();
                let rx = &mut app.inspector.as_mut().unwrap().states;
                let state = rx.borrow_and_update().clone();
                if let Some(state) = state
                    && check(&state)
                {
                    return state;
                }
                rx.changed().await.expect("debugger disconnected");
            }
        })
        .await
        .unwrap()
    }

    fn connect(app: &mut App) -> tokio::task::JoinHandle<Msg> {
        let task = app.update(Msg::Debugger(Event::Connect));
        let mut events = iced_runtime::task::into_stream(task).unwrap();
        tokio::spawn(async move {
            while let Some(action) = events.next().await {
                if let iced_runtime::Action::Output(msg) = action {
                    return msg;
                }
            }
            panic!("missing completion")
        })
    }
    async fn disconnect(app: &mut App, task: tokio::task::JoinHandle<Msg>) {
        let _ = app.update(Msg::Cancel);
        let done = timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(done, Msg::Done(None, Ok(None))), "{done:?}");
        let _ = app.update(done);
        assert!(app.running.is_none() && app.inspector.is_none());
    }
    #[tokio::test]
    #[ignore = "requires PulseTest emulator with the Pulse debug fixture"]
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
        let start = wait(&mut app, |_| true).await;
        assert_eq!(start.enabled, [Point::Checkpoint]);
        for point in [Point::Advance, Point::Reply] {
            send(&mut app, Command::Toggle(point));
            wait(&mut app, |s| s.enabled.contains(&point)).await;
        }
        send(&mut app, Command::Trigger);
        let mut previous = 0;
        for (index, point) in Point::ALL.into_iter().enumerate() {
            let state = wait(&mut app, |s| {
                s.stopped.is_some() && s.hits == index as u32 + 1
            })
            .await;
            let stop = state.stopped.unwrap();
            assert_eq!(state.pid, start.pid);
            assert_eq!(stop.hit, point);
            assert_eq!(stop.thread, "main");
            assert!(
                stop.stack[0]
                    .label
                    .ends_with(&format!("{}:{}", point.name(), point.line()))
            );
            println!(
                "PID {} • {} • {:?}",
                state.pid, stop.stack[0].label, stop.fields
            );
            for row in &stop.stack {
                println!("  {} {:?}", row.label, row.locals);
            }
            let count = stop
                .fields
                .iter()
                .find_map(|s| s.strip_prefix("this.count = "))
                .unwrap()
                .parse::<u32>()
                .unwrap();
            match point {
                Point::Advance => previous = count,
                Point::Checkpoint => {
                    assert_eq!(count, previous);
                    assert_eq!(stop.stack[0].locals, [format!("previous = {previous}")]);
                    assert_eq!(stop.stack[1].label, "MainActivity.advance:53");
                    assert_eq!(stop.stack[2].label, "MainActivity.pollGate:44");
                    assert!(
                        stop.stack[2]
                            .locals
                            .iter()
                            .any(|s| s.starts_with("line = "))
                    );
                    let _ = app.update(Msg::Debugger(Event::Select(state.hits, 2)));
                    let _ = app.view();
                    assert_eq!(
                        app.inspector.as_ref().unwrap().selection,
                        Some((state.hits, 2))
                    );
                }
                Point::Reply => {
                    assert_eq!(count, previous + 1);
                    assert!(
                        stop.stack[0].locals[0]
                            .contains(&format!("pid {} | step {count}", state.pid))
                    );
                }
            }
            send(&mut app, Command::Toggle(point));
            wait(&mut app, |s| !s.enabled.contains(&point)).await;
            send(&mut app, Command::Continue);
        }
        wait(&mut app, |s| s.stopped.is_none() && s.enabled.is_empty()).await;
        send(&mut app, Command::Toggle(Point::Checkpoint));
        wait(&mut app, |s| s.enabled.contains(&Point::Checkpoint)).await;
        send(&mut app, Command::Trigger);
        let again = wait(&mut app, |s| s.stopped.is_some()).await;
        assert_eq!(
            again.stopped.unwrap().stack[0].locals,
            [format!("previous = {}", previous + 1)]
        );
        disconnect(&mut app, task).await;
        let task = connect(&mut app);
        let resumed = wait(&mut app, |_| true).await;
        assert_eq!(resumed.pid, start.pid);
        send(&mut app, Command::Trigger);
        let state = wait(&mut app, |s| s.stopped.is_some()).await;
        assert_eq!(
            state.stopped.unwrap().stack[0].locals,
            [format!("previous = {}", previous + 2)]
        );
        disconnect(&mut app, task).await;
        println!("Disconnect while stopped and reconnect passed");
    }
}
