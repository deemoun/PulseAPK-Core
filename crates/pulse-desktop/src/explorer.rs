use super::*;
use iced::widget::{
    column, operation, row,
    scrollable::{AbsoluteOffset, Direction},
};
use pulse_platform::project::explore::Index;
use std::ops::Range;

const FILES: &str = "explore-files";
const SOURCE: &str = "explore-source";
const CLASS_HEIGHT: f32 = 51.;
const LINE: f32 = 21.;

#[derive(Debug)]
pub(super) struct Source {
    text: String,
    rows: Vec<Range<usize>>,
    width: f32,
}
impl Source {
    fn new(text: String) -> Result<Self, String> {
        let mut rows = Vec::new();
        let mut width = 0;
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            if rows.len() >= 500_000 {
                return Err("Smali line count size limit".into());
            }
            let n = line.trim_end_matches(['\r', '\n']).len();
            rows.push(start..start + n);
            start += line.len();
            width = width.max(n);
        }
        Ok(Self {
            text,
            rows,
            width: width as f32 * 9. + 96.,
        })
    }
    fn line(&self, i: usize) -> &str {
        &self.text[self.rows[i].clone()]
    }
}
#[derive(Clone, Debug)]
pub(super) enum Event {
    Reload,
    Indexed(u64, Result<Arc<Index>, String>),
    Select(usize),
    Loaded(u64, usize, Result<Arc<Source>, String>),
    Filter(String),
    Find(String),
    Next(bool),
    Copy,
    Scroll(&'static str, AbsoluteOffset, f32),
}

#[derive(Default)]
struct Position {
    offset: AbsoluteOffset,
    height: f32,
}
impl Position {
    fn visible(&self, total: usize, h: f32) -> Range<usize> {
        let start = ((self.offset.y / h) as usize).saturating_sub(4).min(total);
        start..(start + (self.height.max(1200.) / h) as usize + 10).min(total)
    }
}

#[derive(Default)]
pub(super) struct Explorer {
    epoch: u64,
    index: Option<Arc<Index>>,
    indexing: bool,
    error: Option<String>,
    filter: String,
    filtered: Vec<usize>,
    files: Position,
    selected: Option<usize>,
    source: Option<Arc<Source>>,
    code: Position,
    find: String,
    matches: Vec<usize>,
    hit: usize,
}
pub(super) fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.into();
    }
    let tail = s.char_indices().rev().nth(n / 2 - 1).unwrap().0;
    format!(
        "{}…{}",
        &s[..s.char_indices().nth(n / 2 - 1).unwrap().0],
        &s[tail..]
    )
}
impl Explorer {
    pub fn reset(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            ..Default::default()
        };
    }
    fn filter(&mut self) {
        if let Some(index) = &self.index {
            let typed = self.filter.trim();
            let q = typed
                .strip_prefix('L')
                .and_then(|s| s.strip_suffix(';'))
                .unwrap_or(typed)
                .replace('/', ".")
                .to_lowercase();
            self.filtered = index
                .classes
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    (q.is_empty() || c.name.to_lowercase().contains(&q)).then_some(i)
                })
                .collect();
            self.files.offset = AbsoluteOffset::default();
        }
    }
    fn search(&mut self) {
        self.matches.clear();
        self.hit = 0;
        if !self.find.is_empty()
            && let Some(code) = &self.source
        {
            let q = self.find.to_lowercase();
            self.matches = (0..code.rows.len())
                .filter(|i| code.line(*i).to_lowercase().contains(&q))
                .collect();
        }
    }
    fn jump(&mut self) -> Task<Msg> {
        if let Some(n) = self.matches.get(self.hit) {
            self.code.offset = AbsoluteOffset {
                x: 0.,
                y: n.saturating_sub(4) as f32 * LINE,
            };
            return operation::scroll_to(SOURCE, self.code.offset);
        }
        Task::none()
    }
}

impl App {
    pub(super) fn explore(&mut self) -> Task<Msg> {
        let e = &mut self.explorer;
        if self.apk.is_empty() || e.indexing {
            return Task::none();
        }
        if e.index.is_some() {
            return Task::batch([
                operation::scroll_to(FILES, e.files.offset),
                operation::scroll_to(SOURCE, e.code.offset),
            ]);
        }
        let path = PathBuf::from(&self.apk);
        e.indexing = true;
        e.error = None;
        let epoch = e.epoch;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    Index::open(&path).map(Arc::new).map_err(|e| e.to_string())
                })
                .await
                .map_err(|e| e.to_string())?
            },
            move |r| Msg::Explorer(Event::Indexed(epoch, r)),
        )
    }

    pub(super) fn explorer_event(&mut self, event: Event) -> Task<Msg> {
        let e = &mut self.explorer;
        match event {
            Event::Reload if self.page == Explore => {
                e.reset();
                return self.explore();
            }
            Event::Indexed(epoch, result) if epoch == e.epoch => {
                e.indexing = false;
                match result {
                    Err(err) => e.error = Some(err),
                    Ok(index) => {
                        let first = index
                            .classes
                            .iter()
                            .position(|c| c.name.ends_with(".MainActivity"))
                            .unwrap_or(0);
                        e.index = Some(index);
                        e.filter();
                        if !e.filtered.is_empty() {
                            e.files.offset.y = first.saturating_sub(2) as f32 * CLASS_HEIGHT;
                            let task = self.explorer_event(Event::Select(first));
                            return Task::batch([
                                task,
                                operation::scroll_to(FILES, self.explorer.files.offset),
                            ]);
                        }
                    }
                }
            }
            Event::Select(id) => {
                let Some(index) = e.index.clone() else {
                    return Task::none();
                };
                if id >= index.classes.len() || (e.selected == Some(id) && e.error.is_none()) {
                    return Task::none();
                }
                e.error = None;
                e.selected = Some(id);
                e.source = None;
                e.code.offset = AbsoluteOffset::default();
                e.matches.clear();
                let epoch = e.epoch;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            index
                                .source(id)
                                .map_err(|e| e.to_string())
                                .and_then(Source::new)
                                .map(Arc::new)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    move |r| Msg::Explorer(Event::Loaded(epoch, id, r)),
                );
            }
            Event::Loaded(epoch, id, result) if epoch == e.epoch && e.selected == Some(id) => {
                match result {
                    Ok(code) => {
                        e.source = Some(code);
                        e.search();
                        if self.page == Explore {
                            return if e.matches.is_empty() {
                                operation::scroll_to(SOURCE, e.code.offset)
                            } else {
                                e.jump()
                            };
                        }
                    }
                    Err(err) => e.error = Some(err),
                }
            }
            Event::Scroll(id, offset, height) => {
                let pos = if id == FILES {
                    &mut e.files
                } else {
                    &mut e.code
                };
                pos.offset = offset;
                pos.height = height;
            }
            Event::Filter(s) => {
                e.filter = s;
                e.filter();
                return operation::scroll_to(FILES, e.files.offset);
            }
            Event::Find(s) => {
                e.find = s;
                e.search();
                return e.jump();
            }
            Event::Next(back) if !e.matches.is_empty() => {
                let size = e.matches.len();
                e.hit = (e.hit + if back { size - 1 } else { 1 }) % size;
                return e.jump();
            }
            Event::Copy if let Some(src) = &e.source => {
                return iced::clipboard::write(src.text.clone());
            }
            _ => (),
        }
        Task::none()
    }

    pub(super) fn explorer_view(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let action = Msg::Explorer;
        let error = || text(e.error.as_deref().unwrap_or(self.tr("Reading"))).size(14);
        let Some(index) = &e.index else {
            if self.apk.is_empty() {
                return text(self.tr("DropApk")).into();
            }
            let mut body = column![error()].spacing(12);
            if !e.indexing {
                body = body.push(button(self.tr("Rescan")).on_press(action(Event::Reload)));
            }
            return body.into();
        };
        if index.classes.is_empty() {
            return text(self.tr("NoDex")).into();
        }
        let range = e.files.visible(e.filtered.len(), CLASS_HEIGHT);
        let mut files = column![space().height(range.start as f32 * CLASS_HEIGHT)].width(Fill);
        for i in range.clone() {
            let id = e.filtered[i];
            let class = &index.classes[id];
            let (pkg, name) = class
                .name
                .rsplit_once('.')
                .unwrap_or(("", class.name.as_str()));
            let label = format!("{}  ·  {}", index.dex_names[class.dex], pkg);
            let active = e.selected == Some(id);
            let entry = button(
                column![
                    text(short(name, 25))
                        .size(14)
                        .font(MEDIUM)
                        .wrapping(iced::widget::text::Wrapping::None),
                    text(short(&label, 37))
                        .size(11)
                        .style(design::muted)
                        .wrapping(iced::widget::text::Wrapping::None)
                ]
                .spacing(3),
            )
            .height(CLASS_HEIGHT)
            .width(Fill)
            .padding([6, 9])
            .style(move |t, status| {
                if active {
                    design::nav(t, status, true)
                } else {
                    button::text(t, status)
                }
            })
            .on_press(action(Event::Select(id)));
            files = files.push(
                iced::widget::tooltip(
                    entry,
                    container(text(&class.name).size(13))
                        .padding(8)
                        .style(design::panel),
                    iced::widget::tooltip::Position::Right,
                )
                .delay(Duration::from_millis(550)),
            );
        }
        files = files.push(space().height((e.filtered.len() - range.end) as f32 * CLASS_HEIGHT));
        let left = column![
            row![
                text(format!(
                    "{} / {}  •  {} DEX",
                    e.filtered.len(),
                    index.classes.len(),
                    index.dex_names.len()
                ))
                .size(13)
                .width(Fill),
                button("↻")
                    .style(button::text)
                    .on_press(action(Event::Reload))
            ]
            .align_y(iced::Center),
            text_input(self.tr("ClassFilter"), &e.filter)
                .id("classes-filter")
                .style(design::input)
                .padding(8)
                .on_input(|s| Msg::Explorer(Event::Filter(s)))
                .on_submit_maybe(e.filtered.first().map(|i| action(Event::Select(*i)))),
            scrollable(files)
                .id(FILES)
                .height(Fill)
                .on_scroll(|v| Msg::Explorer(Event::Scroll(
                    FILES,
                    v.absolute_offset(),
                    v.bounds().height
                )))
        ]
        .spacing(10)
        .width(iced::Length::FillPortion(3));
        let mut right = column![].spacing(10).width(iced::Length::FillPortion(7));
        if let Some(n) = e.selected {
            let c = &index.classes[n];
            right = right.push(
                row![
                    text(format!("{} • {}", index.dex_names[c.dex], c.name))
                        .size(14)
                        .font(MEDIUM)
                        .width(Fill),
                    button(self.tr("Copy"))
                        .style(design::secondary)
                        .on_press_maybe(e.source.is_some().then_some(action(Event::Copy)))
                ]
                .align_y(iced::Center)
                .spacing(8),
            );
        }
        if let Some(code) = &e.source {
            let hit = e.matches.get(e.hit);
            right = right.push(
                row![
                    text_input(self.tr("FindCode"), &e.find)
                        .id("source-filter")
                        .padding(8)
                        .style(design::input)
                        .on_input(|s| Msg::Explorer(Event::Find(s)))
                        .on_submit(action(Event::Next(false))),
                    text(if e.find.is_empty() {
                        format!("{} L", code.rows.len())
                    } else {
                        format!(
                            "{}/{}",
                            if hit.is_some() { e.hit + 1 } else { 0 },
                            e.matches.len()
                        )
                    })
                    .size(13),
                    button("↑")
                        .style(design::secondary)
                        .on_press_maybe(hit.map(|_| action(Event::Next(true)))),
                    button("↓")
                        .style(design::secondary)
                        .on_press_maybe(hit.map(|_| action(Event::Next(false))))
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
            let range = e.code.visible(code.rows.len(), LINE);
            let mut lines =
                column![space().height(range.start as f32 * LINE)].width(code.width.max(600.));
            for i in range.clone() {
                let raw = code.line(i);
                let line = raw.trim_start();
                let mut token = text(raw)
                    .font(Font::MONOSPACE)
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::None);
                if hit == Some(&i) {
                    token = token.color(iced::Color::BLACK);
                } else if line.starts_with('.') {
                    token = token.style(|t| iced::widget::text::Style {
                        color: Some(design::highlight(t)),
                    });
                } else if line.starts_with('#') {
                    token = token.style(design::muted);
                } else if line.starts_with("invoke-") {
                    token = token.style(|t: &Theme| iced::widget::text::Style {
                        color: Some(t.palette().primary),
                    });
                }
                let row = row![
                    text((i + 1).to_string())
                        .size(12)
                        .font(Font::MONOSPACE)
                        .style(design::muted)
                        .width(55),
                    token
                ]
                .height(LINE)
                .width(Fill);
                let mut bar = container(row);
                if hit == Some(&i) {
                    bar = bar.style(|_: &Theme| {
                        container::Style::default().background(iced::color!(0xffda76))
                    });
                }
                lines = lines.push(bar);
            }
            lines = lines.push(space().height((code.rows.len() - range.end) as f32 * LINE));
            right = right.push(
                container(
                    scrollable(lines)
                        .direction(Direction::Both {
                            vertical: Default::default(),
                            horizontal: Default::default(),
                        })
                        .id(SOURCE)
                        .height(Fill)
                        .width(Fill)
                        .on_scroll(|v| {
                            Msg::Explorer(Event::Scroll(
                                SOURCE,
                                v.absolute_offset(),
                                v.bounds().height,
                            ))
                        }),
                )
                .style(design::panel)
                .padding(12),
            );
        } else {
            right = right.push(error());
        }
        row![left, right].spacing(16).height(Fill).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;
    async fn finish(app: &mut App, task: Task<Msg>) {
        let mut queue = vec![task];
        while let Some(task) = queue.pop() {
            if let Some(mut events) = iced_runtime::task::into_stream(task) {
                while let Some(action) = events.next().await {
                    if let iced_runtime::Action::Output(msg) = action {
                        queue.push(app.update(msg));
                    }
                }
            }
        }
    }
    #[test]
    fn search_lines_wrap_and_reset() {
        let mut app = App::new();
        let code = Source::new("í\r\n.method\n  return-void\n.end method\n".into()).unwrap();
        assert_eq!(code.line(0), "í");
        app.explorer.source = Some(Arc::new(code));
        let _ = app.explorer_event(Event::Find("METHOD".into()));
        assert_eq!(app.explorer.matches, [1, 3]);
        let _ = app.explorer_event(Event::Next(true));
        assert_eq!(app.explorer.hit, 1);
        let _ = app.explorer_event(Event::Next(false));
        assert_eq!(app.explorer.hit, 0);
        app.explorer.reset();
        assert!(app.explorer.source.is_none());
    }
    #[tokio::test]
    #[ignore = "requires Markor and the release helper"]
    async fn real() {
        let mut app = App::new();
        let path = PathBuf::from(std::env::var_os("PULSE_TEST_APK").unwrap());
        let _ = app.update(Msg::Dropped(path));
        let task = app.update(Msg::Page(Explore));
        let _ = app.update(Msg::Page(About));
        finish(&mut app, task).await;
        assert_eq!(app.page, About);
        let _ = app.update(Msg::Page(Explore));
        let index = app.explorer.index.clone().unwrap();
        assert_eq!(index.dex_names.len(), 2);
        assert!(
            app.explorer
                .source
                .as_ref()
                .unwrap()
                .text
                .contains("MainActivity;")
        );
        let _ = app.explorer_event(Event::Filter("net/gsantner/markor".into()));
        let _ = app.explorer_event(Event::Find("onCreate".into()));
        assert!(!app.explorer.matches.is_empty());
        let selected = app.explorer.selected;
        let pos = app.explorer.code.offset.y;
        assert!(pos > 0.);
        for (page, _, _) in navigation::PAGES {
            let _ = app.update(Msg::Page(page));
            let _ = app.view();
        }
        let _ = app.update(Msg::Page(Explore));
        assert_eq!(app.explorer.selected, selected);
        assert_eq!(app.explorer.code.offset.y, pos);
        assert_eq!(app.explorer.filter, "net/gsantner/markor");
        assert_eq!(app.explorer.find, "onCreate");
        let other = index.classes.iter().position(|c| c.dex == 1).unwrap();
        let task = app.explorer_event(Event::Select(other));
        finish(&mut app, task).await;
        assert!(
            app.explorer
                .source
                .as_ref()
                .unwrap()
                .text
                .contains(".class")
        );
        let old = app.explorer_event(Event::Select(selected.unwrap()));
        let _ = app.update(Msg::Dropped("changed.apk".into()));
        finish(&mut app, old).await;
        assert!(app.explorer.source.is_none() && app.explorer.index.is_none());
    }
}
