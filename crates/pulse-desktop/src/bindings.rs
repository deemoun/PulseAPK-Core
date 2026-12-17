use super::*;
use iced::widget::{column, pick_list, row};
const KEYS: [&str; 17] = [
    "O", "P", "S", "F", "W", "G", "H", "B", "E", "I", "J", "K", "L", "M", "R", "T", "U",
];
const COMMANDS: [&str; 7] = [
    "OpenApk",
    "QuickOpen",
    "Save",
    "FindCode",
    "CloseTab",
    "GoLine",
    "ReplaceText",
];
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Keys([usize; 7]);
impl Default for Keys {
    fn default() -> Self {
        Self(std::array::from_fn(|i| i))
    }
}
impl Keys {
    pub fn validated(self) -> Self {
        if self
            .0
            .iter()
            .enumerate()
            .all(|(i, k)| *k < KEYS.len() && !self.0[..i].contains(k))
        {
            self
        } else {
            Self::default()
        }
    }
    pub fn label<'a>(&self, key: &'a str) -> &'a str {
        KEYS[..COMMANDS.len()]
            .iter()
            .position(|s| *s == key)
            .map_or(key, |i| KEYS[self.0[i]])
    }
    pub fn chord(&self, key: &str) -> String {
        let prefix = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        format!("{prefix}{}", self.label(key))
    }
    fn assign(&mut self, i: usize, key: &str) {
        let Some(k) = KEYS.iter().position(|v| *v == key) else {
            return;
        };
        if i >= COMMANDS.len() {
            return;
        }
        if let Some(j) = self.0.iter().position(|v| *v == k) {
            self.0.swap(i, j)
        } else {
            self.0[i] = k
        }
    }
}
pub(super) fn shortcut(
    key: iced::keyboard::Key<&str>,
    mods: iced::keyboard::Modifiers,
) -> Option<Msg> {
    if mods.command()
        && !mods.shift()
        && !mods.alt()
        && let iced::keyboard::Key::Character(s) = key
        && let Some(i) = KEYS.iter().position(|v| v.eq_ignore_ascii_case(s))
    {
        return Some(Msg::Bound(i));
    }
    navigation::shortcut(key, mods)
}
impl App {
    pub fn command_hint(&self, key: &'static str) -> String {
        let Some(i) = COMMANDS.iter().position(|k| *k == key) else {
            return self.tr(key).into();
        };
        format!("{}   {}", self.tr(key), self.keys.chord(KEYS[i]))
    }
    pub fn bindings(&self) -> Column<'_, Msg> {
        let prefix = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl +"
        };
        let mut body = column![].spacing(6);
        for (i, key) in COMMANDS.iter().enumerate() {
            body = body.push(
                row![
                    text(self.tr(key)).width(Fill),
                    text(prefix),
                    pick_list(KEYS.as_slice(), Some(KEYS[self.keys.0[i]]), move |v| {
                        Msg::Remap(i, v)
                    })
                    .menu_style(crate::design::dropdown)
                ]
                .align_y(iced::Center)
                .spacing(8),
            )
        }
        body.push(
            row![
                button(self.tr("DeviceToolsClear")).on_press(Msg::Remap(0, "")),
                button(self.tr("Shortcuts")).on_press(palette::open(palette::Mode::Shortcuts))
            ]
            .spacing(8),
        )
    }
    pub fn remap(&mut self, i: usize, key: &str) {
        if key.is_empty() {
            self.keys = Keys::default()
        } else {
            self.keys.assign(i, key)
        }
        if let Err(e) = self.checkpoint() {
            self.status = e.to_string()
        }
    }
    pub fn bound(&mut self, k: usize) -> Task<Msg> {
        use explorer::work::{self, Action as W};
        use navigation::Action::*;
        let explore = self.page == Explore && !self.overview.visible;
        let m = match self.keys.0.iter().position(|key| *key == k) {
            Some(0) => Msg::Shortcut(Open),
            Some(1) if explore => palette::open(palette::Mode::Quick),
            Some(2) => Msg::Shortcut(SaveEdit),
            Some(3) if explore && self.explorer.in_archive() => {
                return self.archive_find();
            }
            Some(3) => Msg::Shortcut(Code),
            Some(4) if explore && self.explorer.in_archive() => return self.close_archive(),
            Some(4) if explore => work::msg(W::CloseCurrent),
            Some(5) if explore && !self.explorer.in_archive() => work::msg(W::Go),
            Some(6) if explore && !self.explorer.in_archive() => work::msg(W::Replace),
            _ => return Task::none(),
        };
        self.handle(m)
    }
}
#[test]
fn persisted_shortcuts() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = App::new();
    app.session = Some(tmp.path().into());
    app.remap(1, "K");
    let mut next = App::new();
    let _ = next.restore(tmp.path().into());
    assert_eq!(next.keys.label("P"), "K");
    assert!(next.command_hint("QuickOpen").ends_with("K"));
    next.page = Explore;
    let _ = next.bound(KEYS.iter().position(|k| *k == "P").unwrap());
    assert!(next.palette.is_none());
    let _ = next.bound(KEYS.iter().position(|k| *k == "K").unwrap());
    assert!(next.palette.is_some())
}
#[test]
fn swaps_and_validates() {
    let mut keys = Keys::default();
    keys.assign(0, "P");
    assert_eq!(keys.label("O"), "P");
    assert_eq!(keys.label("P"), "O");
    assert_eq!(Keys([50; 7]).validated(), Keys::default())
}
