// The menu lives on the window thread. Only labels and stable command keys
// cross the Iced runtime boundary, never native handles or stale Msg values.
use super::*;
use iced::window;
use muda::{Menu, MenuEvent, MenuItem, Submenu};
use std::cell::RefCell;

thread_local! {static INSTALLED:RefCell<Option<Menu>>=const{RefCell::new(None)};}
type Model = Vec<(
    &'static str,
    Vec<(&'static str, &'static str, String, bool)>,
)>;
#[derive(Default)]
pub(super) struct State {
    pub window: Option<window::Id>,
    pub ready: bool,
    last: Option<MenuContext>,
}
#[derive(PartialEq)]
struct MenuContext {
    keys: bindings::Keys,
    archive: bool,
    page: Page,
    lang: usize,
    blocked: bool,
    overview: bool,
    devices: bool,
    console: bool,
    apk: bool,
    editing: bool,
    changed: bool,
    can_run: bool,
}
fn build(model: Model) -> muda::Result<Menu> {
    let root = Menu::new();
    #[cfg(target_os = "macos")]
    {
        let app = Submenu::new("PulseAPK", true);
        app.append(&muda::PredefinedMenuItem::services(None))?;
        app.append(&muda::PredefinedMenuItem::hide(None))?;
        app.append(&muda::PredefinedMenuItem::hide_others(None))?;
        app.append(&muda::PredefinedMenuItem::separator())?;
        if let Some((key, label, _, enabled)) = model[0].1.iter().find(|i| i.0 == "BarQuit") {
            app.append(&MenuItem::with_id(
                format!("0/{key}"),
                *label,
                *enabled,
                None,
            ))?;
        }
        root.append(&app)?;
    }
    for (index, (label, items)) in model.into_iter().enumerate() {
        let group = Submenu::new(label, true);
        for (key, label, shortcut, enabled) in items {
            if cfg!(target_os = "macos") && key == "BarQuit" {
                continue;
            }
            let name = if shortcut.is_empty() {
                label.to_owned()
            } else {
                format!("{label}    {shortcut}")
            };
            group.append(&MenuItem::with_id(
                format!("{index}/{key}"),
                name,
                enabled,
                None,
            ))?;
        }
        root.append(&group)?;
    }
    Ok(root)
}
fn install(_window: &dyn window::Window, model: Model) -> bool {
    let Ok(menu) = build(model) else { return false };
    INSTALLED.with(|slot| {
        #[cfg(windows)]
        {
            use window::raw_window_handle::RawWindowHandle;
            let Ok(handle) = _window.window_handle() else {
                return false;
            };
            let RawWindowHandle::Win32(raw) = handle.as_raw() else {
                return false;
            };
            // SAFETY: window::run supplies this live window on its owner thread.
            // Detach the previous subclass before replacing its retained menu.
            unsafe {
                if let Some(previous) = slot.take() {
                    let _ = previous.remove_for_hwnd(raw.hwnd.get());
                }
                if menu.init_for_hwnd(raw.hwnd.get()).is_err() {
                    return false;
                }
            }
        }
        #[cfg(target_os = "macos")]
        menu.init_for_nsapp();
        slot.replace(Some(menu));
        true
    })
}
pub(super) fn events() -> impl iced::futures::Stream<Item = Msg> {
    let (tx, rx) = iced::futures::channel::mpsc::unbounded();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let _ = tx.unbounded_send(Msg::NativeCommand(event.id.0));
    }));
    rx
}
impl App {
    fn native_allowed(&self) -> bool {
        self.running.is_none()
            && !self.work_prompt()
            && !self.show_prompt()
            && self.palette.is_none()
    }
    pub(super) fn native_command(&self, key: &str) -> Option<Msg> {
        if !self.native_allowed() {
            return None;
        }
        let (menu, key) = key.split_once('/')?;
        let index = menu
            .parse::<usize>()
            .ok()
            .filter(|i| *i < menubar::HEADINGS.len())?;
        self.commands(index)
            .into_iter()
            .find_map(|(k, _, a)| if k == key { a } else { None })
    }
    pub(super) fn sync_native(&mut self) -> Task<Msg> {
        let Some(id) = self.native.window else {
            return Task::none();
        };
        let enabled = self.native_allowed();
        let context = MenuContext {
            keys: self.keys.clone(),
            archive: self.explorer.in_archive(),
            page: self.page,
            lang: self.lang(),
            blocked: !enabled,
            overview: self.overview.visible,
            devices: self.settings.is_device_tools_enabled,
            console: !self.console.is_empty(),
            apk: !self.apk.is_empty(),
            editing: self.explorer.is_editing(),
            changed: self.explorer.has_changes(),
            can_run: self.run_action().is_some(),
        };
        if self.native.last.as_ref() == Some(&context) {
            return Task::none();
        }
        self.native.last = Some(context);
        let model: Model = menubar::HEADINGS
            .iter()
            .enumerate()
            .map(|(i, title)| {
                (
                    self.tr(title),
                    self.commands(i)
                        .into_iter()
                        .map(|(k, s, a)| (k, self.tr(k), s, enabled && a.is_some()))
                        .collect(),
                )
            })
            .collect();
        window::run(id, move |window| Msg::NativeReady(install(window, model)))
    }
}

#[test]
fn native_actions_follow_current_menu_and_enabled_state() {
    let mut app = App::new();
    app.page = Explore;
    assert!(matches!(
        app.native_command("2/MenuBuild"),
        Some(Msg::Page(Tool(Job::Build)))
    ));
    assert!(app.native_command("3/MenuBuild").is_none());
    assert!(app.native_command("0/OverviewApk").is_none());
    app.apk = "Demo.apk".into();
    assert!(matches!(
        app.native_command("0/OverviewApk"),
        Some(Msg::Overview)
    ));
    assert!(app.native_command("4/BarQuit").is_none());
}
