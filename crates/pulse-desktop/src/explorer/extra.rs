use super::*;
use iced::widget::column;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Library {
    pub marks: BTreeSet<(usize, usize)>,
    pub recent: Vec<usize>,
}
impl Library {
    pub fn opened(&mut self, id: usize) {
        self.recent.retain(|&n| n != id);
        self.recent.insert(0, id);
        self.recent.truncate(24);
    }
    pub fn path(dir: &Path, index: &Index) -> PathBuf {
        dir.join("explorer").join(format!("{}.json", index.digest))
    }
}
#[derive(Debug, Clone)]
pub(crate) enum Action {
    Mark(usize, usize),
    Go(usize, usize),
    CopyMethod(bool),
    Ratio(f32),
    Export,
    Done(u64, Result<PathBuf, String>),
    Width(f32),
    Map(f32),
    ToggleMap,
}
pub(super) fn msg(a: Action) -> Msg {
    Msg::Explorer(Event::Extra(a))
}
impl Explorer {
    pub(super) fn panel_width(&self) -> f32 {
        if self.panel == 0. {
            236.
        } else {
            self.panel.clamp(164., 460.)
        }
    }
    pub(super) fn side_width(&self) -> iced::Length {
        iced::Length::Fixed(self.panel_width())
    }
    fn current_method(&self) -> Option<(usize, usize)> {
        let n = self.active_row();
        let (&start, &end) = self.layout.methods.range(..=n).next_back()?;
        (n <= end).then_some((start, end))
    }
    pub(super) fn active_row(&self) -> usize {
        let top = (self.code.offset.y / self.height()) as usize;
        self.editor
            .as_ref()
            .map(|c| c.cursor().position.line)
            .or_else(|| {
                self.matches.get(self.hit).copied().filter(|&n| {
                    let pos = self.layout.position(n);
                    pos >= top
                        && pos
                            <= top
                                + (self.code.height.max(self.height()) / self.height()).max(10.)
                                    as usize
                })
            })
            .unwrap_or_else(|| self.layout.original(top))
    }
    pub(super) fn method_text(&self) -> Option<String> {
        let (first, last) = self.current_method()?;
        let src = self.visible_source()?;
        Some(src.text[src.rows[first].start..src.rows[last].end].to_owned())
    }
    pub(super) fn copy_as(&self, java: bool) -> Result<String, String> {
        if java == self.java.is_some() {
            return self.method_text().ok_or_else(|| "No method".into());
        }
        let source = self.source.as_ref().ok_or("No class")?;
        let (start, _) = self.current_method().ok_or("No method")?;
        let generated;
        let mut smali = layout::Layout::default();
        let (src, layout, n) = if java {
            let view = if let Some(other) = &self.browser.other {
                other
            } else {
                generated = browser::Parallel::new(source, false)?;
                &generated
            };
            let at = view
                .map
                .java_line(start + 1)
                .ok_or("No mapped method")?
                .saturating_sub(1);
            (&view.src, &view.layout, at)
        } else {
            smali.index(source, false);
            (source.as_ref(), &smali, self.smali_row(start))
        };
        let (&a, &b) = layout
            .methods
            .range(..=n)
            .next_back()
            .filter(|(_, last)| n <= **last)
            .ok_or("No mapped method")?;
        Ok(src.text[src.rows[a].start..src.rows[b].end].to_owned())
    }
    pub(super) fn java_text(&self) -> Result<String, String> {
        if let Some(j) = &self.java {
            return Ok(j.source.text.clone());
        }
        if let Some(j) = &self.browser.other {
            return Ok(j.src.text.clone());
        }
        pulse_dex::java_view(&self.source.as_ref().ok_or("No class")?.text)
            .map(|v| v.text)
            .map_err(|e| e.to_string())
    }
    pub(super) fn crumb(&self, id: usize) -> String {
        let Some(index) = &self.index else {
            return String::new();
        };
        let c = &index.classes[id];
        let mut label = match c.name.rsplit_once('.') {
            Some((pkg, name)) => format!("{pkg} › {name}"),
            None => c.name.clone(),
        };
        if let Some((start, _)) = self.current_method() {
            let n = self
                .java
                .as_ref()
                .and_then(|j| j.map.smali_line(start + 1))
                .map_or(start, |n| n.saturating_sub(1));
            if let Some((_, name)) = self.browser.outline.iter().find(|(i, _)| *i == n) {
                label.push_str(" › ");
                label.push_str(name);
            } else if let Some(src) = self.visible_source() {
                label.push_str(" › ");
                label.push_str(src.line(start).trim());
            }
        }
        label
    }
}
pub(super) async fn write_java(file: rfd::FileHandle, contents: &str) -> Result<PathBuf, String> {
    let path = file.path().to_path_buf();
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("java"))
    {
        return Err("Expected a .java file".into());
    }
    file.write(contents.as_bytes())
        .await
        .map_err(|err| err.to_string())?;
    Ok(path)
}
pub(super) fn file_name(name: &str) -> String {
    let base = name.rsplit('.').next().unwrap_or_default();
    let safe: String = base
        .chars()
        .take(64)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '$' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{}.java", if safe.is_empty() { "Class" } else { &safe })
}

impl App {
    pub(super) fn extra_event(&mut self, action: Action) -> Task<Msg> {
        use Action::*;
        if matches!(action, Go(..) | Export) && !self.save_editor() {
            return Task::none();
        }
        let e = &mut self.explorer;
        match action {
            Ratio(v) => e.ratio = v.clamp(0.18, 0.82),
            Width(w) => e.panel = w.clamp(164., 460.),
            ToggleMap => e.no_map = !e.no_map,
            Map(ratio) => {
                let count = e.layout.rows.len();
                if count != 0 {
                    let target = e
                        .layout
                        .original(((ratio * count as f32) as usize).min(count - 1));
                    e.find.clear();
                    return e.focus_line(target);
                }
            }
            Mark(id, line) => {
                if !e.library.marks.remove(&(id, line)) {
                    e.library.marks.insert((id, line));
                }
                if let (Some(dir), Some(index)) = (&self.session, &e.index)
                    && let Err(error) = session::save(&Library::path(dir, index), &e.library)
                {
                    e.library_dirty = true;
                    e.tools.message = Some(error.to_string())
                }
            }
            Go(id, line) => {
                if e.index.as_ref().is_none_or(|idx| id >= idx.classes.len()) {
                    return Task::none();
                }
                e.remember();
                let p = browser::Place {
                    id,
                    line,
                    java: e.java.is_some(),
                    split: e.browser.split,
                };
                if Some(id) == e.selected && e.source.is_some() {
                    return e.visit(p);
                }
                e.browser.pending = Some(p);
                return self.explorer_event(Event::Select(id));
            }
            CopyMethod(java) => match e.copy_as(java) {
                Ok(s) => return crate::feedback::copy(s),
                Err(err) => e.tools.message = Some(err),
            },
            Export => {
                let (Some(index), Some(id)) = (&e.index, e.selected) else {
                    return Task::none();
                };
                let name = file_name(&index.classes[id].name);
                let epoch = e.epoch;
                let contents = match e.java_text() {
                    Ok(s) => s,
                    Err(err) => {
                        e.tools.message = Some(err);
                        return Task::none();
                    }
                };
                return Task::perform(
                    async move {
                        let file = rfd::AsyncFileDialog::new()
                            .set_file_name(name)
                            .add_filter("Java", &["java"])
                            .save_file()
                            .await?;
                        Some(write_java(file, &contents).await)
                    },
                    move |v| v.map_or(Msg::Blocked, |r| msg(Done(epoch, r))),
                );
            }
            Done(epoch, result) if epoch == e.epoch => {
                e.tools.message = Some(match result {
                    Ok(path) => {
                        self.toast = Some(crate::feedback::Toast::new("JavaExported"));
                        format!("✓ {}", path.display())
                    }
                    Err(err) => err,
                })
            }
            _ => (),
        }
        Task::none()
    }
    pub(super) fn breadcrumb(&self, id: usize) -> Element<'_, Msg> {
        let e = &self.explorer;
        let path = e.crumb(id);
        let index = e.index.as_ref().unwrap();
        let full = format!("{}  •  {}", index.dex_names[index.classes[id].dex], path);
        iced::widget::tooltip(
            text(short(&path, 58))
                .size(13)
                .width(Fill)
                .font(MEDIUM)
                .wrapping(iced::widget::text::Wrapping::None),
            container(text(full).size(13))
                .padding(6)
                .style(design::panel),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    }
    pub(super) fn extra_bar(&self, id: usize) -> Element<'_, Msg> {
        let e = &self.explorer;
        let n = e.smali_row(e.active_row());
        let marked = e.library.marks.contains(&(id, n));
        let b = |key| {
            button(text(self.tr(key)).size(12))
                .style(design::secondary)
                .padding([4, 7])
        };
        iced::widget::row![
            b(if marked { "UnmarkCode" } else { "MarkCode" }).on_press(msg(Action::Mark(id, n))),
            text(self.tr("CopyAs")).size(12),
            button(text("Smali").size(12))
                .style(design::secondary)
                .on_press_maybe(
                    e.current_method()
                        .is_some()
                        .then_some(msg(Action::CopyMethod(false)))
                ),
            button(text("Java").size(12))
                .style(design::secondary)
                .on_press_maybe(
                    e.current_method()
                        .is_some()
                        .then_some(msg(Action::CopyMethod(true)))
                ),
            b("ExportJava").on_press(msg(Action::Export)),
            space().width(Fill),
            checkbox(!e.no_map)
                .label(self.tr("CodeMap"))
                .text_size(12)
                .on_toggle(|_| msg(Action::ToggleMap))
        ]
        .align_y(iced::Center)
        .spacing(5)
        .wrap()
        .into()
    }
    pub(super) fn library_view(&self, marks: bool) -> Element<'_, Msg> {
        let e = &self.explorer;
        let idx = e.index.as_ref().unwrap();
        let mut list = column![].spacing(4).width(Fill);
        let rows: Vec<_> = if marks {
            e.library.marks.iter().copied().collect()
        } else {
            e.library.recent.iter().map(|&id| (id, 0)).collect()
        };
        for (id, line) in rows {
            if let Some(c) = idx.classes.get(id) {
                let label = if marks {
                    format!("L{}  {}", line + 1, short(&c.name, 40))
                } else {
                    short(&c.name, 48)
                };
                let mut entry = iced::widget::row![
                    button(text(label).size(13))
                        .style(design::secondary)
                        .width(Fill)
                        .on_press(msg(Action::Go(id, line)))
                ]
                .align_y(iced::Center);
                if marks {
                    entry = entry.push(
                        button("×")
                            .style(button::text)
                            .on_press(msg(Action::Mark(id, line))),
                    )
                }
                list = list.push(entry);
            }
        }
        if marks && e.library.marks.is_empty() {
            list = list.push(text(self.tr("NoMarks")).size(13))
        }
        scrollable(list)
            .id("explore-library")
            .width(e.side_width())
            .height(Fill)
            .into()
    }
}
