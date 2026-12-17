use super::*;
use pulse_dex::{JavaStyle, JavaView};

// Keep the report positions with their view so scrolling never scans all methods.
pub(super) fn issues(view: &JavaView) -> Vec<usize> {
    view.method_reports()
        .iter()
        .enumerate()
        .filter_map(|(i, m)| (m.unsupported > 0 || m.jumps > 0).then_some(i))
        .collect()
}
impl Explorer {
    pub(super) fn issue_indices(&self) -> &[usize] {
        self.java
            .as_ref()
            .map(|j| j.issues.as_slice())
            .or_else(|| self.browser.other.as_ref().map(|j| j.issues.as_slice()))
            .unwrap_or_default()
    }

    pub(super) fn java_map(&self) -> Option<&JavaView> {
        self.java
            .as_ref()
            .map(|j| &j.map)
            .or_else(|| self.browser.other.as_ref().map(|o| &o.map))
    }
    pub(super) fn change_style(&mut self, style: JavaStyle) -> Task<Msg> {
        if self.editor.is_some() {
            return Task::none();
        }
        if self.java_map().is_none() {
            self.java_style = style;
            return Task::none();
        }
        let anchor = self.smali_row(self.active_row());
        let rendered = self
            .render_java(style)
            .and_then(|v| browser::Parallel::new(v, self.layout.formatted, self.prefs.collapse));
        let next = match rendered {
            Ok(next) => next,
            Err(err) => {
                self.tools.message = Some(err);
                return Task::none();
            }
        };
        self.java_style = style;
        self.selection.clear();
        self.occurrence.clear();
        self.token_column = None;
        if self.java.is_none() {
            self.browser.other = Some(next);
            return self.sync_java(anchor);
        }
        let at = browser::mapped_line(&next.map, next.src.rows.len(), anchor);
        self.java = Some(tools::Java {
            issues: next.issues,
            map: next.map,
            source: next.src,
            anchor: (at, anchor),
        });
        self.relayout(true);
        if self.find.is_empty() {
            return self.focus_line(at);
        }
        self.search();
        self.hit = self
            .matches
            .iter()
            .enumerate()
            .min_by_key(|(_, n)| n.abs_diff(at))
            .map_or(0, |(i, _)| i);
        self.scroll_primary(at)
    }
}
impl App {
    pub(super) fn java_bar(&self) -> Element<'_, Msg> {
        let e = &self.explorer;
        let style_button = |label, style| {
            let active = e.java_style == style;
            button(text(self.tr(label)).size(12))
                .padding([4, 8])
                .style(if active {
                    button::primary
                } else {
                    design::secondary
                })
                .on_press(extra::msg(extra::Action::Style(style)))
        };
        let reports = e.java_map().unwrap().method_reports();
        let mut bar = row![
            text(self.tr("CodeJava")).size(12),
            style_button("JavaReadable", JavaStyle::Readable),
            style_button("JavaConservative", JavaStyle::Conservative)
        ]
        .align_y(iced::Center)
        .spacing(5);
        if !reports.is_empty() {
            bar = bar.push(
                button(text(format!("{} ({})", self.tr("JavaReports"), reports.len())).size(12))
                    .padding([4, 8])
                    .style(design::secondary)
                    .on_press(browser::msg(browser::Action::Reports)),
            );
            let mut counts = [0usize; 3];
            for m in reports {
                counts[browser::quality(m) as usize] += 1
            }
            for (q, key) in [
                (0, "CodeStructured"),
                (1, "JavaJumps"),
                (2, "CodeWithSmali"),
            ] {
                let count = counts[q as usize];
                bar = bar.push(
                    button(
                        text(format!("● {} {count}", self.tr(key)))
                            .size(12)
                            .style(move |t| browser::quality_style(t, q)),
                    )
                    .padding([4, 6])
                    .style(design::secondary)
                    .on_press(browser::msg(browser::Action::Quality(q))),
                )
            }
            let row = e.active_row();
            let line = e.smali_row(row) + 1;
            if e.layout
                .methods
                .range(..=row)
                .next_back()
                .is_some_and(|(_, end)| row <= *end)
                && let Some(report) = reports
                    .partition_point(|r| r.smali_line <= line)
                    .checked_sub(1)
                    .map(|i| &reports[i])
            {
                bar = bar.push(
                    text(format!(
                        "L{} · {} {} · Smali {}",
                        report.smali_line,
                        self.tr("JavaJumps"),
                        report.jumps,
                        report.unsupported
                    ))
                    .size(12),
                );
            }
        }
        bar.wrap().into()
    }
}
