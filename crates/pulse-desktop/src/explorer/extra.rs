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
    CopyAt(usize, bool),
    Ratio(f32),
    Export,
    Done(u64, Result<PathBuf, String>),
    Width(f32),
    Map(f32, f32),
    ToggleMap,
    Style(pulse_dex::JavaStyle),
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
    pub(super) fn current_method(&self) -> Option<(usize, usize)> {
        let row = self.matches.get(self.hit).copied()?;
        let (&start, &end) = self.layout.methods.range(..=row).next_back()?;
        (row <= end).then_some((start, end))
    }
    pub(super) fn active_row(&self) -> usize {
        self.editor
            .as_ref()
            .map(|ed| ed.cursor().position.line)
            .or_else(|| self.matches.get(self.hit).copied())
            .unwrap_or_else(|| {
                self.layout
                    .original((self.code.offset.y / self.height()) as usize)
            })
    }
    pub(super) fn method_label(&self) -> Option<String> {
        let (start, _) = self.current_method()?;
        let n = self.method_header(start)?;
        let line = self.source.as_ref()?.line(n);
        line.split('#')
            .next()?
            .split_whitespace()
            .last()
            .map(str::to_owned)
    }
    fn method_header(&self, start: usize) -> Option<usize> {
        let n = if let Some(java) = &self.java {
            java.map.smali_line(start + 1)?.checked_sub(1)?
        } else {
            start
        };
        let src = self.source.as_ref()?;
        (n < src.rows.len() && src.line(n).trim_start().starts_with(".method ")).then_some(n)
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
                generated =
                    browser::Parallel::new(self.render_java(self.java_style)?, false, false)?;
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
            (
                source.as_ref(),
                &smali,
                self.method_header(start).ok_or("No mapped method")?,
            )
        };
        let (&a, &b) = layout
            .methods
            .range(..=n)
            .next_back()
            .filter(|(first, _)| n == **first)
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
        self.render_java(self.java_style)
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
fn crumb_width(label: &str) -> f32 {
    use iced::advanced::text::{self as txt, Paragraph};
    type P = <iced::Renderer as txt::Renderer>::Paragraph;
    P::with_text(txt::Text {
        content: label,
        bounds: iced::Size::INFINITE,
        size: 13.into(),
        font: MEDIUM,
        line_height: Default::default(),
        align_x: txt::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: txt::Shaping::Advanced,
        wrapping: txt::Wrapping::None,
    })
    .min_width()
}

fn fit_crumb(path: &str, width: f32) -> String {
    // The row allocates space for the controls before measuring this label.
    let available = width - 2.;
    let len = path.chars().take(257).count();
    if len <= 256 && crumb_width(path) <= available {
        return path.to_owned();
    }
    if available < crumb_width("…") {
        return String::new();
    }
    let mut best = String::from("…");
    let mut low = 1;
    let mut high = len.saturating_sub(1) / 2;
    while low <= high {
        let mid = (low + high) / 2;
        let candidate = short(path, mid * 2);
        if crumb_width(&candidate) <= available {
            best = candidate;
            low = mid + 1;
        } else {
            high = mid - 1;
        }
    }
    best
}

#[test]
fn breadcrumb_fits_remaining_toolbar_width() {
    let path = "android.support.v4.app › INotificationSideChannel$Stub$Proxy";
    for label in [
        path,
        "例子 › ОченьДлинныйКласс › метод()",
        "WWWWWWWWWWWW",
        "A",
    ] {
        for width in [0., 8., 36., 96., 220., 324., 580.] {
            let fitted = fit_crumb(label, width);
            assert!(
                fitted.is_empty() || crumb_width(&fitted) <= width,
                "{fitted} at {width}"
            );
        }
        assert_eq!(fit_crumb(label, 900.), label);
    }
    let compact = fit_crumb(path, 324.);
    assert!(compact.contains('…') && compact.ends_with("$Proxy"));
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
            Style(style) => return e.change_style(style),
            ToggleMap => e.no_map = !e.no_map,
            Map(ratio, viewport) => {
                e.code.height = viewport;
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
                } else {
                    self.toast = Some(crate::feedback::Toast::new(
                        if e.library.marks.contains(&(id, line)) {
                            "BookmarkAdded"
                        } else {
                            "BookmarkRemoved"
                        },
                    ));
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
            CopyAt(n, java) => {
                e.matches = vec![n];
                e.hit = 0;
                e.find.clear();
                e.selection.clear();
                if let Some(other) = &mut e.browser.other {
                    other.highlight = other.map.java_line(n + 1).and_then(|i| i.checked_sub(1));
                }
                return self.extra_event(CopyMethod(java));
            }
            CopyMethod(java) => {
                if let (Some(name), Ok(s)) = (e.method_label(), e.copy_as(java)) {
                    let lang = if java { "Java" } else { "Smali" };
                    let label = self
                        .tr("MethodCopied")
                        .replace("{0}", &short(&name, 38))
                        .replace("{1}", lang);
                    return iced::clipboard::write(s).chain(Task::done(Msg::CopyNotice(label)));
                }
                self.explorer.tools.message = Some(self.tr("NoMethodHere").into())
            }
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
            container(
                iced::widget::responsive(move |size| {
                    text(fit_crumb(&path, size.width))
                        .size(13)
                        .font(MEDIUM)
                        .shaping(iced::advanced::text::Shaping::Advanced)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into()
                })
                .height(18),
            )
            .width(Fill)
            .clip(true),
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
            text(
                e.method_label()
                    .map(|s| short(&s, 28))
                    .unwrap_or_else(|| self.tr("NoMethodHere").into())
            )
            .font(design::CODE)
            .size(12),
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
            b("JavaAll").on_press_maybe(
                (!e.working() && self.running.is_none())
                    .then_some(tools::msg(tools::Action::ExportAll))
            ),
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

#[cfg(test)]
#[tokio::test]
async fn clipboard_writes_only_selected_method_in_all_views() {
    use iced::futures::StreamExt;
    let code = ".class public abstract Ldemo/A;\n.super Ljava/lang/Object;\n.method public static f()I\n    .locals 1\n    const/4 v0, 0x1\n    return v0\n.end method\n.method public static f(I)I\n    .locals 0\n    return p0\n.end method\n.method public abstract g()V\n.end method\n.method public native h()I\n.end method\n.method static constructor <clinit>()V\n    .locals 0\n    return-void\n.end method\n.method public constructor <init>()V\n    .locals 0\n    invoke-direct {p0}, Ljava/lang/Object;-><init>()V\n    return-void\n.end method\n";
    let mut app = App::new();
    app.explorer.source = Some(Arc::new(Source::new(code.into()).unwrap()));
    app.explorer.relayout(true);
    for phase in 0..3 {
        if phase == 1 {
            app.explorer.browser.split = true;
            app.explorer.rebuild_split();
        }
        if phase == 2 {
            let _ = app.explorer_event(Event::SwitchView);
        }
        let src = app.explorer.visible_source().unwrap();
        let lines: Vec<_> = (0..src.rows.len())
            .filter(|&i| {
                let s = src.line(i).trim();
                if phase == 2 {
                    s.starts_with("public ") || s == "static {"
                } else {
                    s.starts_with(".method ")
                }
            })
            .collect();
        let expected_java = [
            "    public static int f() {\n        return 0x1;\n    }",
            "    public static int f(int arg0) {\n        return arg0;\n    }",
            "    public abstract void g();",
            "    public native int h();",
            "    static {\n        return;\n    }",
            "    public A() {\n        super();\n        return;\n    }",
        ];
        let lines: Vec<_> = lines
            .into_iter()
            .filter(|&i| !src.line(i).contains("class A"))
            .collect();
        assert_eq!(lines.len(), expected_java.len());
        for (idx, i) in lines.into_iter().enumerate() {
            app.explorer.matches = vec![i];
            app.explorer.hit = 0;
            app.explorer.code.height = 140.;
            app.explorer.code.offset.y = 9999.;
            let name = app
                .explorer
                .visible_source()
                .unwrap()
                .line(i)
                .trim()
                .to_string();
            for java in [false, true] {
                let task = app.update(msg(Action::CopyMethod(java)));
                let mut data = None;
                if let Some(mut stream) = iced_runtime::task::into_stream(task) {
                    while let Some(ev) = stream.next().await {
                        if let iced_runtime::Action::Clipboard(
                            iced_runtime::clipboard::Action::Write { contents, .. },
                        ) = ev
                        {
                            data = Some(contents);
                        }
                    }
                }
                let expected_smali = format!(
                    ".method {}",
                    code.split(".method ").nth(idx + 1).unwrap().trim_end()
                );
                assert_eq!(
                    data.as_deref(),
                    Some(if java {
                        expected_java[idx]
                    } else {
                        &expected_smali
                    }),
                    "{phase} {name} java={java}"
                );
            }
        }
    }
}
