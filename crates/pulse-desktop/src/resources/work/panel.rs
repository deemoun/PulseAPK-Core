use super::*;
use iced::widget::column;
impl App {
    pub(in crate::resources) fn work_panel(&self, m: Mode) -> Element<'_, Msg> {
        let s = &self.resources;
        let w = &s.work;
        let report = &w.report;
        let busy = s.pending.is_some();
        let mut head = row![
            text(if m == Flutter {
                "Flutter"
            } else {
                self.tr(m.title())
            })
            .size(20)
            .font(BOLD)
            .width(Fill),
            design::tool(design::CLOSE, self.tr("CloseTab"), Some(send(Cmd::Close)))
        ]
        .align_y(iced::Center);
        if matches!(m, Manifest | Locales | Unused)
            && s.library()
                .is_some_and(|l| l.frameworks.contains(&"flutter"))
        {
            head = head.push(design::tool(
                design::OPEN_FILE,
                self.tr("FlutterDashboard"),
                Some(show(Flutter)),
            ))
        }
        let mut panel = column![head].spacing(7).padding(8);
        if busy {
            panel = panel.push(
                button(self.tr("Cancel"))
                    .style(design::secondary)
                    .on_press(send(Cmd::Close)),
            );
            let n = w.progress.load(Ordering::Relaxed);
            let total = if m == Export {
                s.library().map_or(0, |lib| {
                    lib.files
                        .iter()
                        .filter(|e| w.selected.contains(&e.path))
                        .map(|e| {
                            s.studio
                                .changes
                                .get(&e.path)
                                .map_or(e.unpacked as usize, |b| b.len())
                        })
                        .fold(0usize, usize::saturating_add)
                })
            } else {
                s.library().map_or(0, |l| l.files.len())
            };
            if n > 0 {
                panel = panel.push(
                    if matches!(
                        m,
                        Replace | Locales | Export | TranslateTable | TranslationsOut
                    ) {
                        row![
                            iced::widget::progress_bar(0.0..=total.max(1) as f32, n as f32),
                            text(if m == Export {
                                format!("{} / {}", size(n), size(total as u64))
                            } else {
                                format!("{n} / {total}")
                            })
                        ]
                        .spacing(6)
                    } else {
                        row![text(format!("× {n}"))]
                    },
                )
            }
            return panel.push(crate::explorer::skeleton()).height(Fill).into();
        }
        if matches!(
            m,
            Locales | TranslateTable | TranslationsIn | TranslationsOut
        ) {
            let mut tools = row![].spacing(4);
            for op in [Locales, TranslateTable, TranslationsIn, TranslationsOut] {
                tools = tools.push(chrome::label(self.tr(op.title()), show(op), m == op))
            }
            panel = panel.push(tools.wrap())
        }
        if matches!(m, Transform | Font | TranslateTable) {
            if m == Transform {
                let mut ops = row![].spacing(5);
                for op in ["90", "180", "270", "↔", "↕"] {
                    ops = ops.push(
                        button(op)
                            .style(design::secondary)
                            .on_press(send(Cmd::Find(format!("{} {op}", w.find)))),
                    )
                }
                panel = panel.push(ops.wrap())
            }
            let (a, b) = match m {
                Transform => ("640x480 90 ↔", "x,y,w,h"),
                Font => ("Aa", "px"),
                _ => ("en.json", "ru.json"),
            };
            panel = panel.push(
                row![
                    iced::widget::text_input(a, &w.find)
                        .on_input(|v| send(Cmd::Find(v)))
                        .on_submit(send(Cmd::Run)),
                    iced::widget::text_input(b, &w.replacement)
                        .on_input(|v| send(Cmd::Value(v)))
                        .on_submit(send(Cmd::Run)),
                    button(self.tr("ResourcePreview")).on_press(send(Cmd::Run))
                ]
                .spacing(5),
            );
        }
        if m == Flutter {
            let mut cards = row![].spacing(5);
            for card in &report.cards {
                cards = cards.push(
                    container(
                        text(card.replacen(
                            "pkg ·",
                            &format!("{} ·", self.tr("FlutterPackages")),
                            1,
                        ))
                        .size(13)
                        .font(BOLD),
                    )
                    .padding(7)
                    .style(design::popup),
                )
            }
            panel = panel.push(cards.wrap())
        }
        let mut rows = report.rows.as_slice();
        if m == Flutter {
            let mut tabs = row![].spacing(5);
            for (i, (key, start)) in report.sections.iter().enumerate() {
                let end = report.sections.get(i + 1).map_or(rows.len(), |v| v.1);
                if end > *start {
                    tabs = tabs.push(chrome::label(
                        self.tr(key),
                        send(Cmd::Section(i)),
                        w.section == i,
                    ));
                }
            }
            if let Some((_, start)) = report.sections.get(w.section) {
                let end = report
                    .sections
                    .get(w.section + 1)
                    .map_or(rows.len(), |v| v.1);
                rows = &rows[*start..end];
            }
            panel = panel.push(tabs.wrap());
            panel = panel.push(
                row![
                    button(text(self.tr("FlutterGallery")).size(13))
                        .style(design::secondary)
                        .on_press(show(Gallery)),
                    button(text(self.tr("FlutterManifest")).size(13))
                        .style(design::secondary)
                        .on_press(show(Manifest)),
                    button(text(self.tr("FlutterLocales")).size(13))
                        .style(design::secondary)
                        .on_press(show(Locales)),
                    button(text(self.tr("ResValidate")).size(13))
                        .style(design::secondary)
                        .on_press(lab::send(lab::Action::Menu(7)))
                ]
                .spacing(6)
                .wrap(),
            );
        }
        if m == Unused {
            panel = panel.push(text(self.tr("StaticOnly")).size(13))
        }
        if matches!(m, Replace | Locales) {
            let mut bar = row![
                iced::widget::text_input(self.tr("ResourceFilter"), &w.find)
                    .on_input(|v| send(Cmd::Find(v)))
                    .on_submit(send(Cmd::Run))
            ]
            .spacing(6);
            if m == Replace {
                bar = bar.push(
                    iced::widget::text_input(self.tr("ReplaceText"), &w.replacement)
                        .on_input(|v| send(Cmd::Value(v)))
                        .on_submit(send(Cmd::Run)),
                )
            }
            panel = panel.push(bar.push(button(self.tr("ResourcePreview")).on_press_maybe(
                (!busy && (m == Locales || !w.find.is_empty())).then(|| send(Cmd::Run)),
            )));
        }
        if m == External && report.external.is_some() {
            panel = panel.push(
                button(self.tr("ReadEditor")).on_press_maybe((!busy).then(|| send(Cmd::Run))),
            );
        }
        if m == Export {
            panel = panel.push(
                row![
                    button(self.tr("ToggleSelection")).on_press(send(Cmd::SelectVisible)),
                    button(text(format!("ZIP ({})", w.selected.len())))
                        .on_press_maybe((!busy && !w.selected.is_empty()).then(|| send(Cmd::Run)))
                ]
                .spacing(5)
                .wrap(),
            )
        }
        if report.partial {
            panel = panel.push(text(self.tr("ArchivePartial")).size(13))
        }
        if !busy && report.changes.is_some() {
            panel =
                panel.push(button(self.tr("ApplyChanges")).on_press_maybe(
                    (w.excluded.len() < report.rows.len()).then(|| send(Cmd::Apply)),
                ))
        }
        if m == Compare && report.images.len() == 2 {
            let mut pair = row![].spacing(8);
            for (i, h) in report.images.iter().enumerate() {
                pair = pair.push(
                    column![
                        text(self.tr(if i == 0 { "ResBefore" } else { "ResAfter" })),
                        text(&report.rows[i].1).size(13),
                        iced::widget::image(h.clone()).width(Fill).height(Fill)
                    ]
                    .width(Fill)
                    .height(Fill),
                );
            }
            return panel.push(pair.height(Fill)).height(Fill).into();
        }
        let mut list = column![].spacing(4);
        if matches!(m, Transform | Font)
            && let Some(img) = report.images.first()
        {
            list = list.push(
                iced::widget::image(img.clone())
                    .width(Fill)
                    .height(if m == Font { 160. } else { 300. }),
            )
        }
        if m == TranslateTable && !report.table.is_empty() {
            let head = &report.table[0];
            for (i, cells) in report
                .table
                .iter()
                .enumerate()
                .filter(|(i, _)| *i == 0 || *i > w.offset && *i <= w.offset + PAGE)
            {
                let mut line = row![].spacing(4);
                for (j, v) in cells.iter().enumerate() {
                    let mut cell = button(
                        text(v)
                            .size(13)
                            .wrapping(iced::widget::text::Wrapping::Glyph),
                    )
                    .width(Fill)
                    .style(design::secondary);
                    if i > 0 && j > 0 && v != "⚠ —" {
                        cell =
                            cell.on_press(send(Cmd::Translate(head[j].clone(), cells[0].clone())))
                    }
                    line = line.push(cell)
                }
                list = list.push(line)
            }
        }
        let len = if m == TranslateTable {
            report.table.len().saturating_sub(1)
        } else if m == Export {
            w.selected.len()
        } else {
            rows.len()
        };
        if len > PAGE {
            panel = panel.push(
                row![
                    button("‹").on_press_maybe(
                        (w.offset > 0).then(|| send(Cmd::Page(w.offset.saturating_sub(PAGE))))
                    ),
                    text(format!("{} / {len}", w.offset + 1)),
                    button("›").on_press_maybe(
                        (w.offset + PAGE < len).then(|| send(Cmd::Page(w.offset + PAGE)))
                    )
                ]
                .spacing(6),
            )
        }
        if m == Export {
            for p in w.selected.iter().skip(w.offset).take(PAGE) {
                list = list.push(
                    button(text(format!("×  {p}")).size(13))
                        .on_press(send(Cmd::Select(p.clone())))
                        .style(design::secondary),
                )
            }
        }
        if report.images.is_empty() && len == 0 && !busy && report.external.is_none() && m != Export
        {
            list = list.push(text(self.tr("CodeEmpty")).size(13))
        }
        for (i, (p, label)) in rows.iter().enumerate().skip(w.offset).take(PAGE) {
            if matches!(m, Replace | TranslationsIn | Variants) && report.changes.is_some() {
                let path = p.clone();
                list = list.push(
                    iced::widget::checkbox(!w.excluded.contains(p))
                        .label(label.as_str())
                        .on_toggle(move |_| send(Cmd::Exclude(path.clone()))),
                );
                continue;
            }
            if m == Gallery
                && let Some(img) = report.thumbs.get(p)
            {
                list = list.push(
                    button(
                        row![
                            iced::widget::image(img.clone()).width(96).height(72),
                            text(label).size(13)
                        ]
                        .align_y(iced::Center)
                        .spacing(8),
                    )
                    .width(Fill)
                    .style(design::secondary)
                    .on_press(msg(Event::Open(p.clone(), None))),
                );
                continue;
            }
            if m == Diff && (label.starts_with('+') || label.starts_with('-')) {
                list = list.push(text(label).font(design::CODE).size(13).style(
                    if label.starts_with('+') {
                        iced::widget::text::success
                    } else {
                        iced::widget::text::danger
                    },
                ));
                continue;
            }
            let action = if m == Flutter && label.starts_with("Plugin   ") {
                label.split_whitespace().nth(1).map(|plugin| {
                    studio::act(Action::Lookup(format!(
                        "Error registering plugin {plugin},"
                    )))
                })
            } else if m == Locales {
                report
                    .keys
                    .get(&(p.clone(), label.clone()))
                    .map(|k| send(Cmd::Translate(p.clone(), k.clone())))
            } else if m == History {
                Some(send(Cmd::Restore(i)))
            } else if !p.is_empty() && report.changes.is_none() && m != External {
                Some(msg(Event::Open(p.clone(), None)))
            } else {
                None
            };
            if let Some(action) = action {
                list = list.push(
                    button(
                        text(label)
                            .size(14)
                            .wrapping(iced::widget::text::Wrapping::Glyph),
                    )
                    .width(Fill)
                    .style(design::secondary)
                    .on_press(action),
                )
            } else {
                list = list.push(
                    text(label)
                        .size(14)
                        .wrapping(iced::widget::text::Wrapping::Glyph),
                );
                if w.section == 0
                    && let Some(share) = report.shares.get(&i)
                {
                    list = list
                        .push(iced::widget::progress_bar(0.0..=1.0, *share).girth(6))
                        .push(space().height(6))
                }
            }
        }
        panel
            .push(
                scrollable(
                    container(list)
                        .padding(iced::Padding::default().right(14))
                        .width(Fill),
                )
                .height(Fill),
            )
            .height(Fill)
            .into()
    }
}
