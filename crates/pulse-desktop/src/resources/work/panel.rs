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
        if matches!(
            m,
            Manifest
                | Locales
                | Unused
                | AssetTree
                | FlutterDelta
                | Compatibility
                | TranslateTable
                | Gallery
                | Families
        ) && s
            .library()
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
        if m == OpenWith {
            panel = panel.push(text(self.tr("SnapshotHint")).size(13))
        }
        if m == Optimize {
            let quality = w.find.parse::<u16>().unwrap_or(88);
            panel = panel.push(text(self.tr("RcLoss")).size(12)).push(
                row![
                    iced::widget::slider(1..=100, quality, |v| send(Cmd::Find(v.to_string()))),
                    text(format!("{quality}%")),
                    button(self.tr("ResourcePreview")).on_press(send(Cmd::Run))
                ]
                .spacing(5),
            )
        }
        if m == Inventory {
            panel = panel.push(text(format!("≡ {}", self.tr("RcSavings"))).size(13))
        }
        if m == FlutterDelta {
            for card in &report.cards {
                panel = panel.push(text(card).font(BOLD))
            }
        }
        if m == Review {
            let ready = self.resource_build_ready() && w.excluded.len() < report.rows.len();
            panel =
                panel.push(self.build_controls(ready, send(Cmd::Reviewed(self.settings.sign_apk))))
        }
        if m == Compatibility {
            for (v, k) in
                report
                    .cards
                    .iter()
                    .zip(["AssetEditable", "AssetReplace", "AssetReadOnly"])
            {
                panel = panel.push(text(format!("{} · {v}", self.tr(k))))
            }
        }
        if matches!(m, Content | ByteSearch) {
            panel = panel.push(
                row![
                    iced::widget::text_input(
                        if m == Content {
                            self.tr("ResContent")
                        } else {
                            "DE AD BE EF"
                        },
                        &w.find
                    )
                    .on_input(|v| send(Cmd::Find(v)))
                    .on_submit(send(Cmd::Run)),
                    button(self.tr("CodeSearch")).on_press(send(Cmd::Run))
                ]
                .spacing(5),
            )
        }
        if matches!(m, Transform | Font | Families | TranslateTable) {
            if m == Transform {
                let mut ops = row![].spacing(5);
                for op in ["90", "180", "270", "↔", "↕"] {
                    ops = ops.push(
                        button(op)
                            .style(design::secondary)
                            .on_press(send(Cmd::Find(format!("{} {op}", w.find)))),
                    )
                }
                panel = panel.push(
                    ops.push(
                        button(self.tr("ResBefore"))
                            .style(design::secondary)
                            .on_press(show(Transform)),
                    )
                    .wrap(),
                )
            }
            let (a, b) = match m {
                Transform => ("640x480 90 ↔", "x,y,w,h"),
                Font | Families => ("Aa", "px"),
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
            panel = panel.push(
                row![
                    chrome::label(
                        if w.collapsed & 8 == 0 { "▾" } else { "▸" },
                        send(Cmd::Fold(8)),
                        false
                    ),
                    text(self.tr("ResourceInfo")).size(13).width(Fill),
                    design::tool(
                        design::SWAP,
                        self.tr("RcFlutterDelta"),
                        Some(show(FlutterDelta))
                    )
                ]
                .spacing(5)
                .align_y(iced::Center),
            );
        }
        if m == Flutter && w.collapsed & 8 == 0 {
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
            if w.section == 0 {
                for (key, n) in ["AssetEditable", "AssetReplace", "AssetReadOnly"]
                    .iter()
                    .zip(report.access)
                {
                    cards = cards.push(
                        container(text(format!("{} · {n}", self.tr(key))).size(13))
                            .padding(7)
                            .style(design::popup),
                    );
                }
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
            if w.collapsed & 8 == 0
                && (w.section == 0
                    || report
                        .sections
                        .get(w.section)
                        .is_some_and(|v| v.0 == "FlutterAssets"))
            {
                panel = panel.push(
                    row![
                        button(text(self.tr("RcAssetTree")).size(13))
                            .style(design::secondary)
                            .on_press(show(AssetTree)),
                        button(text(self.tr("FamilySamples")).size(13))
                            .style(design::secondary)
                            .on_press(show(Families)),
                        button(text(self.tr("FlutterSupport")).size(13))
                            .style(design::secondary)
                            .on_press(show(Compatibility)),
                        button(text(self.tr("FlutterGallery")).size(13))
                            .style(design::secondary)
                            .on_press(show(Gallery)),
                        button(text(self.tr("FlutterManifest")).size(13))
                            .style(design::secondary)
                            .on_press(show(Manifest)),
                        button(text(self.tr("LocaleTable")).size(13))
                            .style(design::secondary)
                            .on_press(show(TranslateTable)),
                        button(text(self.tr("ResValidate")).size(13))
                            .style(design::secondary)
                            .on_press(lab::send(lab::Action::Menu(7)))
                    ]
                    .spacing(6)
                    .wrap(),
                );
            }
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
                    iced::widget::checkbox(w.pattern)
                        .label(".*")
                        .on_toggle(|on| send(Cmd::Pattern(on))),
                );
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
        if m == Manifest {
            panel = panel.push(chrome::label(
                self.tr("ProjectTree"),
                msg(Event::Folder(ROOT.to_owned())),
                false,
            ))
        }
        if m == Export {
            let choices = GROUPS[1..=7]
                .iter()
                .map(|&k| {
                    if matches!(k, "XML" | "JSON" | "ELF") {
                        k
                    } else {
                        self.tr(k)
                    }
                })
                .collect::<Vec<_>>();
            let current = choices[w.bulk.clamp(1, 7) - 1];
            panel = panel.push(
                row![
                    pick_list(choices.clone(), Some(current), move |v| send(Cmd::Bulk(
                        1 + choices.iter().position(|&x| x == v).unwrap_or(0)
                    )))
                    .text_size(13),
                    iced::widget::text_input("ext:png size:>50kb path:assets/", &w.find)
                        .on_input(|s| send(Cmd::Find(s)))
                        .on_submit(send(Cmd::MatchFiles)),
                    button(self.tr("Filter")).on_press(send(Cmd::MatchFiles))
                ]
                .spacing(4)
                .wrap(),
            );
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
        if matches!(m, Compare | Dropped | Optimize) && report.images.len() == 2 {
            let scale = w.scale.clamp(25, 500);
            panel = panel.push(
                row![
                    button("−").on_press(send(Cmd::Scale(scale - 25))),
                    iced::widget::slider(25..=500, scale, |v| send(Cmd::Scale(v))).width(Fill),
                    button("+").on_press(send(Cmd::Scale(scale + 25))),
                    button(text(format!("{scale}%"))).on_press(send(Cmd::Scale(100)))
                ]
                .spacing(6)
                .align_y(iced::Center),
            );
            if report.dims.0 > 1 {
                return panel
                    .push(
                        row![
                            text(format!("{} · {}", self.tr("ResAfter"), report.rows[1].1))
                                .width(Fill),
                            text(format!("{} · {}", self.tr("ResBefore"), report.rows[0].1))
                        ]
                        .spacing(6),
                    )
                    .push(finish::picture(w))
                    .height(Fill)
                    .into();
            }
            let mut pair = row![].spacing(8);
            for (i, h) in report.images.iter().enumerate() {
                pair = pair.push(
                    column![
                        text(self.tr(if i == 0 { "ResBefore" } else { "ResAfter" })),
                        text(&report.rows[i].1).size(13),
                        finish::zoom_image(h.clone(), scale)
                    ]
                    .width(Fill)
                    .height(Fill),
                );
            }
            return panel.push(pair.height(Fill)).height(Fill).into();
        }
        if m == Transform && report.dims.0 > 0 && !report.images.is_empty() {
            return panel
                .push(
                    text(format!(
                        "{} × {} · {}",
                        report.dims.0,
                        report.dims.1,
                        self.tr("DragCrop")
                    ))
                    .size(13),
                )
                .push(finish::picture(w))
                .height(Fill)
                .into();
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
        let query = w.matrix_query.to_lowercase();
        let visible = report
            .table
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, row)| {
                w.matrix_query.is_empty() || row.iter().any(|s| s.to_lowercase().contains(&query))
            })
            .filter(|(i, _)| {
                !w.missing_only
                    || report
                        .gaps
                        .range((*i, 0)..=(*i, usize::MAX))
                        .next()
                        .is_some()
            })
            .collect::<Vec<_>>();
        if m == TranslateTable && !report.table.is_empty() {
            panel = panel.push(
                iced::widget::text_input(self.tr("ResourceFilter"), &w.matrix_query)
                    .on_input(|v| send(Cmd::MatrixQuery(v))),
            );
            panel = panel.push(
                iced::widget::checkbox(w.missing_only)
                    .label(self.tr("translation_fallback"))
                    .on_toggle(|_| send(Cmd::Missing)),
            );
            if let Some((i, j, v)) = &w.filling
                && report.table.get(*i).is_some_and(|row| *j < row.len())
            {
                panel = panel
                    .push(
                        text(format!("{} · {}", report.table[0][*j], report.table[*i][0])).size(13),
                    )
                    .push(
                        row![
                            iced::widget::text_input("", v)
                                .on_input(|v| send(Cmd::Input(v)))
                                .on_submit(send(Cmd::CommitCell)),
                            button(self.tr("ApplyChanges")).on_press_maybe(
                                (!v.trim().is_empty()).then(|| send(Cmd::CommitCell))
                            )
                        ]
                        .spacing(5),
                    );
            }
            let head = &report.table[0];
            let mut matrix = column![].spacing(4);
            for (i, cells) in
                std::iter::once((0, head)).chain(visible.iter().skip(w.offset).take(PAGE).copied())
            {
                let mut line = row![].spacing(4);
                for (j, v) in cells.iter().enumerate() {
                    let gap = report.gaps.contains(&(i, j));
                    let label = if i == 0 && j > 0 {
                        let (done, total) = report.coverage[j - 1];
                        format!(
                            "{}\n{done}/{total} · {}%",
                            v.trim_start_matches(ROOT),
                            done * 100 / total.max(1)
                        )
                    } else if gap {
                        "＋  —".into()
                    } else {
                        short(v, 160)
                    };
                    let mut cell = button(
                        text(label)
                            .size(13)
                            .wrapping(iced::widget::text::Wrapping::Glyph),
                    )
                    .width(194)
                    .style(design::secondary);
                    if i > 0 && j > 0 {
                        cell = cell.on_press(if v.contains(['\n', '\r']) || v.len() > 2048 {
                            send(Cmd::Translate(head[j].clone(), cells[0].clone()))
                        } else {
                            send(Cmd::Fill(i, j))
                        });
                    } else if i == 0 && j > 0 {
                        cell = cell.on_press(msg(Event::Open(head[j].clone(), None)))
                    }
                    line = line.push(cell)
                }
                matrix = matrix.push(line)
            }
            list = list.push(
                scrollable(matrix.padding(iced::Padding::default().bottom(14)))
                    .direction(iced::widget::scrollable::Direction::Horizontal(
                        Default::default(),
                    ))
                    .width(Fill),
            );
        }
        if let Some(path) = &w.usage
            && let Some(links) = report.uses.get(path)
        {
            let mut usage = column![
                row![
                    text(self.tr("AssetUsage")).width(Fill),
                    design::tool(
                        design::CLOSE,
                        self.tr("CloseTab"),
                        Some(send(Cmd::Usage(String::new())))
                    )
                ],
                text(path).size(13)
            ]
            .spacing(4);
            for link in links.iter().take(PAGE) {
                usage = usage.push(text(format!("↳ {link}")).size(12))
            }
            panel = panel.push(scrollable(usage).height(100));
        }
        let base = if m == Flutter {
            report.sections.get(w.section).map_or(0, |v| v.1)
        } else {
            0
        };
        let indices = report.visible(base, rows.len(), &w.expanded);
        let len = if m == TranslateTable {
            visible.len()
        } else if m == Export {
            w.selected.len()
        } else {
            indices.len()
        };
        if m == Content && (w.offset > 0 || report.more) {
            panel = panel.push(
                row![
                    button("‹").on_press_maybe(
                        (w.offset > 0).then(|| send(Cmd::Page(w.offset.saturating_sub(PAGE))))
                    ),
                    text(format!(
                        "{}–{}{}",
                        w.offset + 1,
                        w.offset + len,
                        if report.more { " +" } else { "" }
                    )),
                    button("›")
                        .on_press_maybe(report.more.then(|| send(Cmd::Page(w.offset + PAGE))))
                ]
                .spacing(6),
            );
        }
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
            if matches!(m, ByteSearch | Replace) {
                list = list.push(
                    text(if m == ByteSearch {
                        "50 4B 03 04"
                    } else {
                        "abc → xyz"
                    })
                    .size(13)
                    .style(design::muted),
                )
            } else {
                let hint = if matches!(m, Locales | TranslateTable)
                    && report.table.is_empty()
                    && s.library()
                        .is_some_and(|l| l.files.iter().any(|f| f.path.ends_with("/libapp.so")))
                {
                    "AssetLocaleHint"
                } else {
                    "CodeEmpty"
                };
                list = list.push(text(self.tr(hint)).size(13));
                if matches!(m, Locales | Families | Gallery | TranslateTable) {
                    list = list.push(
                        button(self.tr("ProjectTree"))
                            .on_press(msg(Event::Folder(ROOT.to_owned()))),
                    )
                }
            }
        }
        let mut gallery = row![].spacing(6);
        let zoom = if w.zoom == 0 { 120 } else { w.zoom };
        if m == Gallery {
            panel = panel.push(
                row![
                    text("−"),
                    iced::widget::slider(56..=176, zoom, |v| send(Cmd::Zoom(v))).width(175),
                    text("+")
                ]
                .spacing(6)
                .align_y(iced::Center),
            );
        }
        for &i in indices
            .iter()
            .skip(if m == Content { 0 } else { w.offset })
            .take(PAGE)
        {
            let (p, label) = &rows[i];
            let id = base + i;
            let branch = report.branches.contains_key(&id);
            if branch || m == Manifest {
                let mut line = row![].spacing(4).align_y(iced::Center);
                if branch {
                    line = line.push(chrome::label(
                        if w.expanded.contains(&id) {
                            "▾"
                        } else {
                            "▸"
                        },
                        send(Cmd::Branch(id)),
                        false,
                    ));
                }
                let action = if p.ends_with('/') {
                    Some(msg(Event::Folder(p.clone())))
                } else if !p.is_empty() {
                    Some(msg(Event::Open(p.clone(), None)))
                } else {
                    branch.then(|| send(Cmd::Branch(id)))
                };
                if let Some(a) = action {
                    line = line.push(
                        button(text(label).size(13))
                            .style(design::secondary)
                            .width(Fill)
                            .on_press(a),
                    );
                } else {
                    line = line.push(text(label).size(13).width(Fill));
                }
                if let Some(share) = report.shares.get(&id) {
                    list = list.push(
                        button(
                            column![
                                text(format!(
                                    "{} {label}",
                                    if w.expanded.contains(&id) {
                                        "▾"
                                    } else {
                                        "▸"
                                    }
                                ))
                                .size(13),
                                iced::widget::progress_bar(0.0..=1.0, *share).girth(7)
                            ]
                            .spacing(4),
                        )
                        .style(design::secondary)
                        .width(Fill)
                        .on_press(send(Cmd::Branch(id))),
                    );
                    continue;
                }
                if report.uses.contains_key(p) {
                    line = line.push(design::tool(
                        design::SEARCH,
                        self.tr("AssetUsage"),
                        Some(send(Cmd::Usage(p.clone()))),
                    ));
                }
                list = list.push(line);
                continue;
            }
            if m == Review
                || matches!(
                    m,
                    Replace | TranslationsIn | Variants | FolderReplace | FillMissing
                ) && report.changes.is_some()
            {
                let path = p.clone();
                if let Some(previews) = report.previews.get(p) {
                    let open = w.expanded.contains(&id);
                    let offset = w.preview_page.get(&id).copied().unwrap_or(0);
                    let mut header = row![
                        iced::widget::checkbox(!w.excluded.contains(p))
                            .on_toggle(move |_| send(Cmd::Exclude(path.clone()))),
                        button(
                            text(format!(
                                "{} {}",
                                if open { "▾" } else { "▸" },
                                short(label, 85)
                            ))
                            .size(13)
                        )
                        .style(design::secondary)
                        .on_press(send(Cmd::Branch(id)))
                    ]
                    .align_y(iced::Center)
                    .spacing(4);
                    if open && previews.len() > PAGE {
                        header =
                            header
                                .push(button("‹").on_press_maybe((offset > 0).then(|| {
                                    send(Cmd::PreviewPage(id, offset.saturating_sub(PAGE)))
                                })))
                                .push(text(format!("{} / {}", offset + 1, previews.len())).size(12))
                                .push(
                                    button("›").on_press_maybe(
                                        (offset + PAGE < previews.len())
                                            .then(|| send(Cmd::PreviewPage(id, offset + PAGE))),
                                    ),
                                );
                    }
                    list = list.push(header.wrap());
                    if open {
                        let mut changes = column![].spacing(2);
                        for v in previews.iter().skip(offset).take(PAGE) {
                            changes = changes.push(text(v).size(12).font(design::CODE))
                        }
                        list = list.push(scrollable(changes).height(142));
                    }
                    continue;
                }
                list = list.push(
                    iced::widget::checkbox(!w.excluded.contains(p))
                        .label(label.as_str())
                        .on_toggle(move |_| send(Cmd::Exclude(path.clone()))),
                );
                continue;
            }
            if m == Gallery {
                let name = p.rsplit('/').next().unwrap_or(p);
                let mut tile = column![].spacing(5).align_x(iced::Center);
                if let Some(img) = report.thumbs.get(p) {
                    tile = tile.push(
                        iced::widget::image(img.clone())
                            .width(Fill)
                            .height(zoom as f32),
                    );
                } else {
                    tile = tile.push(container(text("—")).center_x(Fill).height(zoom as f32));
                }
                let marker = if s.studio.changes.contains_key(p) {
                    "● "
                } else {
                    ""
                };
                let tile =
                    tile.push(text(format!("{marker}{}", short(name, zoom as usize / 8))).size(12));
                gallery = gallery.push(iced::widget::tooltip(
                    button(tile)
                        .width(zoom as f32 + 28.)
                        .style(design::secondary)
                        .on_press(msg(Event::Open(p.clone(), None))),
                    container(text(label).size(12))
                        .padding(5)
                        .style(design::popup),
                    iced::widget::tooltip::Position::FollowCursor,
                ));
                continue;
            }
            if m == Densities
                && let Some(img) = report.thumbs.get(p)
            {
                gallery = gallery.push(
                    button(
                        column![
                            iced::widget::image(img.clone()).width(128).height(128),
                            text(label).size(12)
                        ]
                        .spacing(3),
                    )
                    .style(design::secondary)
                    .on_press(msg(Event::Open(p.clone(), None))),
                );
                continue;
            }
            if m == Families
                && let Some(img) = report.thumbs.get(p)
            {
                list = list.push(
                    button(
                        row![
                            iced::widget::image(img.clone()).width(245).height(72),
                            text(label).size(13)
                        ]
                        .align_y(iced::Center)
                        .spacing(8)
                        .wrap(),
                    )
                    .width(Fill)
                    .style(design::secondary)
                    .on_press(msg(Event::Open(p.clone(), None))),
                );
                continue;
            }
            if matches!(m, Diff | AssetDiff | TranslationDiff | FlutterDelta)
                && label.starts_with('Δ')
                && !(m == Diff && image_file(p))
            {
                let title = text(label).size(13).style(iced::widget::text::primary);
                if p.is_empty() {
                    list = list.push(title)
                } else {
                    list = list.push(
                        button(title)
                            .style(design::secondary)
                            .width(Fill)
                            .on_press(msg(Event::Open(p.clone(), None))),
                    )
                }
                continue;
            }
            if m == Diff && label.starts_with('Δ') && image_file(p) {
                list = list.push(
                    button(text(format!("◫  {label}")).size(13))
                        .style(design::secondary)
                        .width(Fill)
                        .on_press(send(Cmd::DiffImage(p.clone()))),
                );
                continue;
            }
            if matches!(
                m,
                Diff | Dropped | AssetDiff | TranslationDiff | FlutterDelta
            ) && (label.starts_with('+') || label.starts_with('-'))
            {
                list = list.push(text(label).font(design::CODE).size(13).style(
                    if label.starts_with('+') {
                        iced::widget::text::success
                    } else {
                        iced::widget::text::danger
                    },
                ));
                continue;
            }
            let action = if m == Flutter && p.ends_with('/') {
                Some(msg(Event::Folder(p.clone())))
            } else if m == Flutter && label.starts_with("Plugin   ") {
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
            } else if m == Content {
                report
                    .hits
                    .get(&i)
                    .map(|n| lab::send(lab::Action::Jump(p.clone(), *n)))
            } else if matches!(m, History | Timeline) {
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
        if matches!(m, Gallery | Densities) {
            list = list.push(gallery.wrap())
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
