use super::{App, MEDIUM, Msg, design};
use iced::{
    Element, Fill,
    widget::{button, column, container, row, text},
};
use pulse_workflows::reports::scanner::Signal;

impl App {
    pub(super) fn scan_details<'a>(&self, signal: &'a Signal) -> Element<'a, Msg> {
        let hint = match signal.category.as_str() {
            "root_check" => "DetailRoot",
            "emulator_check" => "DetailEmu",
            "hardcoded_creds" => "DetailCred",
            "sql_query" => "DetailSql",
            "http_url" => "DetailWeb",
            _ => "ScanHint",
        };
        let mut details = column![
            text(self.tr(hint)).font(MEDIUM),
            text(format!("smali_analysis_rules.json  ›  {}", signal.category))
                .size(13)
                .style(design::muted)
        ]
        .spacing(7);
        if signal.lines == 0 {
            details = details.push(text(self.tr("DetailEmpty")));
        } else if signal.breakdown.is_empty() {
            details = details.push(text(self.tr("DetailRescan")));
        } else {
            let linked = self
                .report
                .as_ref()
                .and_then(|r| r.details.as_ref())
                .is_some_and(|i| i.apk_digest.is_some())
                && !self.apk.is_empty();
            for (dex, m) in &signal.breakdown {
                let summary = text(format!(
                    "{dex}   ·   {} {}   ·   {} {}",
                    self.tr("ScanFiles"),
                    m.files,
                    self.tr("ScanLines"),
                    m.lines
                ))
                .size(14)
                .width(Fill);
                details = if linked {
                    details.push(
                        row![
                            summary,
                            button(self.tr("ExploreSmali"))
                                .style(design::secondary)
                                .on_press(Msg::ExploreDex(dex.clone()))
                        ]
                        .spacing(10)
                        .align_y(iced::Center),
                    )
                } else {
                    details.push(summary)
                };
            }
            if !linked {
                details = details.push(text(self.tr("DexScanFirst")).size(14));
            }
            if !signal.has_line_details() {
                details = details.push(text(self.tr("DetailDex")).size(14));
            } else {
                details = details.push(
                    text(format!(
                        "{}  ({}/{})",
                        self.tr("DetailPath"),
                        signal.locations.len(),
                        signal.lines
                    ))
                    .size(14),
                );
                const PAGE: usize = 6;
                let total = signal.locations.len();
                let start = self.table.signal_offset.min(total);
                let end = (start + PAGE).min(total);
                if total > PAGE {
                    details = details.push(
                        row![
                            button("‹").on_press_maybe(
                                (start > 0)
                                    .then_some(Msg::SignalOffset(start.saturating_sub(PAGE)))
                            ),
                            text(format!("{}–{} / {}", start + 1, end, total)),
                            button("›")
                                .on_press_maybe((end < total).then_some(Msg::SignalOffset(end)))
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    );
                }
                for loc in &signal.locations[start..end] {
                    let label = format!("{}:{}", loc.path, loc.line);
                    details = details.push(
                        row![
                            text(label.clone()).size(14).width(Fill),
                            linked.then(|| button(self.tr("ExploreSmali"))
                                .on_press(Msg::ExploreLine(loc.clone()))),
                            button(self.tr("Copy"))
                                .style(design::secondary)
                                .on_press(Msg::CopyLocation(label))
                        ]
                        .spacing(6)
                        .align_y(iced::Center),
                    );
                }
            }
        }
        container(details).padding([6, 14]).width(Fill).into()
    }
}
