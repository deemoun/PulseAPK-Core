use super::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone, Copy)]
pub(crate) enum Change {
    Format(bool),
    Hide(bool),
    Fold(usize),
    All(bool),
}
#[derive(Default)]
pub(super) struct Layout {
    pub formatted: bool,
    pub collapse: bool,
    pub hide: bool,
    pub blocks: BTreeMap<usize, usize>,
    pub methods: BTreeMap<usize, usize>,
    pub folded: BTreeSet<usize>,
    // Source index and whether this row is display-only space before that line.
    pub rows: Vec<(usize, bool)>,
}
fn directive(s: &str) -> bool {
    s.split_whitespace().next() == Some(".line")
}
impl Layout {
    pub(super) fn index(&mut self, src: &Source, java: bool) {
        self.blocks.clear();
        let mut nested = vec![];
        self.methods.clear();
        self.folded.clear();
        let mut start = None;
        for i in 0..src.rows.len() {
            let line = src.line(i);
            let s = line.trim();
            if java {
                if (s.starts_with('}') || s == "};")
                    && let Some(first) = nested.pop()
                    && i > first + 1
                {
                    self.blocks.insert(first, i);
                }
                if s.ends_with('{') && !s.starts_with("//") {
                    nested.push(i)
                }
            } else {
                let mut parts = s.split_whitespace();
                match parts.next() {
                    Some(".annotation" | ".array-data" | ".packed-switch" | ".sparse-switch") => {
                        nested.push(i)
                    }
                    Some(".end")
                        if matches!(
                            parts.next(),
                            Some("annotation" | "array-data" | "packed-switch" | "sparse-switch")
                        ) =>
                    {
                        if let Some(first) = nested.pop() {
                            self.blocks.insert(first, i);
                        }
                    }
                    _ => (),
                }
            }
            // PulseDEX emits Java member declarations at indentation depth one.
            // PulseDEX emits bodyless declarations and static initializers as well.
            let member = java
                && line.starts_with("    ")
                && !line.starts_with("     ")
                && !s.starts_with("//");
            if member && s.ends_with(");") && s.contains('(') && !s.contains('=') {
                self.methods.insert(i, i);
                continue;
            }
            let open = if java {
                member && (s == "static {" || (s.ends_with('{') && s.contains('(')))
            } else {
                s.starts_with(".method ")
            };
            if open {
                start = Some(i)
            } else if (if java {
                line == "    }"
            } else {
                s == ".end method"
            }) && let Some(n) = start.take()
            {
                self.methods.insert(n, i);
            }
        }
        self.blocks.extend(&self.methods);
    }
    pub(super) fn build(&mut self, src: &Source, java: bool) {
        self.rows.clear();
        let mut i = 0;
        let mut prev = "";
        while i < src.rows.len() {
            let s = src.line(i).trim();
            if java
                && self.collapse
                && s.starts_with("import ")
                && i > 0
                && src.line(i - 1).starts_with("import ")
            {
                i += 1;
                continue;
            }
            if !java && self.hide && directive(s) {
                i += 1;
                continue;
            }
            let blank = self.formatted
                && !prev.is_empty()
                && !s.is_empty()
                && (self.methods.contains_key(&i)
                    || if java {
                        prev.ends_with(';') && s != "}" && !s.starts_with("else")
                    } else {
                        s.starts_with(':')
                            || directive(s)
                            || (!s.starts_with('.')
                                && !s.starts_with('#')
                                && !s.starts_with("move-result")
                                && !prev.starts_with(':')
                                && !prev.starts_with('#')
                                && (!prev.starts_with('.')
                                    || prev.starts_with(".locals ")
                                    || prev.starts_with(".registers ")))
                    });
            if blank {
                self.rows.push((i, true))
            }
            self.rows.push((i, false));
            prev = s;
            i = if self.folded.contains(&i) {
                self.blocks[&i] + 1
            } else {
                i + 1
            };
        }
    }
    pub fn position(&self, line: usize) -> usize {
        self.rows
            .partition_point(|&(n, space)| n < line || (n == line && space))
            .min(self.rows.len().saturating_sub(1))
    }
    pub fn original(&self, row: usize) -> usize {
        self.rows
            .get(row)
            .or_else(|| self.rows.last())
            .map_or(0, |r| r.0)
    }
}
impl Explorer {
    pub(super) fn relayout(&mut self, reindex: bool) {
        if let Some(src) = self
            .java
            .as_ref()
            .map(|j| &j.source)
            .or(self.source.as_deref())
        {
            if reindex {
                self.layout.index(src, self.java.is_some())
            }
            self.layout.collapse = self.prefs.collapse;
            self.layout.build(src, self.java.is_some());
        }
    }
    pub(super) fn reveal(&mut self, line: usize) {
        let mut changed = false;
        let before = self.layout.folded.len();
        self.layout.folded.retain(|start| {
            *start >= line || self.layout.blocks.get(start).is_some_and(|end| *end < line)
        });
        changed |= before != self.layout.folded.len();
        if self.prefs.collapse
            && self.java.as_ref().is_some_and(|j| {
                line < j.source.rows.len() && j.source.line(line).starts_with("import ")
            })
        {
            self.prefs.collapse = false;
            changed = true
        }
        if self.layout.hide
            && self.java.is_none()
            && self
                .source
                .as_ref()
                .is_some_and(|s| line < s.rows.len() && directive(s.line(line)))
        {
            self.layout.hide = false;
            changed = true;
        }
        if changed {
            self.relayout(false)
        }
    }
    pub(super) fn layout_event(&mut self, c: Change) -> Task<Msg> {
        let first = self
            .layout
            .original((self.code.offset.y / self.height()) as usize);
        let l = &mut self.layout;
        match c {
            Change::Format(v) => l.formatted = v,
            Change::Hide(v) => l.hide = v,
            Change::Fold(i) if l.blocks.get(&i).is_some_and(|end| *end > i) => {
                if !l.folded.remove(&i) {
                    l.folded.insert(i);
                }
            }
            Change::All(true) => {
                l.folded = l
                    .blocks
                    .iter()
                    .filter_map(|(&i, &end)| (i < end).then_some(i))
                    .collect()
            }
            Change::All(false) => l.folded.clear(),
            _ => return Task::none(),
        }
        self.relayout(false);
        if let Some(other) = &mut self.browser.other
            && other.layout.formatted != self.layout.formatted
        {
            other.layout.formatted = self.layout.formatted;
            other.layout.build(&other.src, true);
        }
        let anchor = self
            .layout
            .folded
            .range(..first)
            .copied()
            .find(|n| self.layout.blocks[n] >= first)
            .unwrap_or(first);
        self.code.offset.y = self.layout.position(anchor) as f32 * self.height();
        operation::scroll_to(SOURCE, self.code.offset)
    }
}
pub(super) fn msg(change: Change) -> Msg {
    Msg::Explorer(Event::Layout(change))
}
impl App {
    pub(super) fn layout_bar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let l = &e.layout;
        let mode = |key, on| {
            let b = button(text(self.tr(key)).size(13))
                .padding([4, 8])
                .on_press(msg(Change::Format(on)));
            if l.formatted == on {
                b
            } else {
                b.style(design::secondary)
            }
        };
        let mut bar = iced::widget::row![mode("CodeCompact", false), mode("CodeFormatted", true)]
            .spacing(6)
            .align_y(iced::Center);
        if e.java.is_none() {
            bar = bar.push(
                checkbox(l.hide)
                    .label(self.tr("HideLine"))
                    .text_size(13)
                    .on_toggle(|v| msg(Change::Hide(v))),
            );
        }
        let fold = l
            .blocks
            .iter()
            .any(|(s, end)| s < end && !l.folded.contains(s));
        bar.push(
            button(text(self.tr(if fold { "FoldMethods" } else { "ExpandMethods" })).size(13))
                .style(design::secondary)
                .on_press_maybe((!l.blocks.is_empty()).then_some(msg(Change::All(fold)))),
        )
        .wrap()
        .into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapped_rows_keep_source_and_reveal_hits() {
        let raw = ".method public f()V\n    .locals 1\n    .line 10\n    invoke-static {}, Ldemo/A;->f()I\n    move-result v0\n    return-void\n.end method\n";
        let mut e = Explorer {
            source: Some(Arc::new(Source::new(raw.into()).unwrap())),
            ..Default::default()
        };
        e.relayout(true);
        let _ = e.layout_event(Change::Format(true));
        assert!(e.layout.rows.len() > 7);
        assert_eq!(e.layout.position(4), e.layout.position(3) + 1);
        let _ = e.layout_event(Change::Hide(true));
        assert!(!e.layout.rows.iter().any(|r| r.0 == 2));
        let _ = e.layout_event(Change::Fold(0));
        assert_eq!(e.layout.rows, [(0, false)]);
        e.matches = vec![2];
        let _ = e.jump();
        assert_eq!(e.layout.original(e.layout.position(2)), 2);
        assert!(e.layout.folded.is_empty());
        assert_eq!(e.source.unwrap().text.as_bytes(), raw.as_bytes());
    }
    #[test]
    fn nested_folding_reveals_selected_member() {
        let mut e=Explorer{source:Some(Arc::new(Source::new(".method public run()V\n.annotation runtime Ldemo/A;\nvalue = 4\n.end annotation\nreturn-void\n.end method".into()).unwrap())),..Default::default()};
        e.relayout(true);
        let _ = e.layout_event(Change::All(true));
        assert_eq!(e.layout.folded.len(), 2);
        e.reveal(2);
        assert!(e.layout.folded.is_empty());
    }
    #[test]
    fn java_folds_outer_method_only() {
        let src=Source::new("class A {\n    void run() {\n        if (true) {\n        }\n    }\n    void stop() {\n    }\n}".into()).unwrap();
        let mut l = Layout::default();
        l.index(&src, true);
        assert_eq!(l.methods, BTreeMap::from([(1, 4), (5, 6)]));
        l.folded.insert(1);
        l.build(&src, true);
        assert_eq!(l.original(2), 5);
        assert_eq!(l.original(4), 7);
    }
}
