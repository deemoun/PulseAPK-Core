use super::*;
use iced::widget::column;
use iced::widget::{opaque, stack};

pub(super) enum Dialog {
    Quit,
    Close(usize),
    Group(usize, bool),
    Replace {
        count: usize,
        samples: Vec<(usize, String, String)>,
    },
}

fn snippet(line: &str, query: &str, with: &str) -> (String, String) {
    let offset = line.find(query).unwrap();
    let start = line[..offset]
        .char_indices()
        .rev()
        .nth(25)
        .map_or(0, |p| p.0);
    let tail = &line[offset + query.len()..];
    let prefix = &line[start..offset];
    let suffix = tail.chars().take(42).collect::<String>();
    let render = |value: &str| {
        format!(
            "{}{}{}{}{}",
            if start > 0 { "…" } else { "" },
            prefix,
            short(value, 80),
            suffix,
            if suffix.len() < tail.len() { "…" } else { "" }
        )
    };
    (render(query), render(with))
}

impl Workspace {
    pub(super) fn preview(&mut self, text: &str, count: usize) {
        let samples = text
            .lines()
            .enumerate()
            .filter(|(_, line)| line.contains(&self.query))
            .take(8)
            .map(|(i, line)| {
                let (old, new) = snippet(line, &self.query, &self.with);
                (i + 1, old, new)
            })
            .collect();
        self.dialog = Some(Dialog::Replace { count, samples });
    }
}
impl App {
    pub(crate) fn confirm_quit(&mut self) -> bool {
        if !self.explorer.dirty {
            return false;
        }
        self.explorer.work.dialog = Some(Dialog::Quit);
        true
    }
    pub(crate) fn work_prompt(&self) -> bool {
        self.explorer.work.dialog.is_some()
    }
    pub(crate) fn work_dialog<'a>(&'a self, base: Element<'a, Msg>) -> Element<'a, Msg> {
        let Some(dialog) = &self.explorer.work.dialog else {
            return base;
        };
        let mut buttons = iced::widget::row![
            space().width(Fill),
            button(self.tr("Cancel"))
                .style(design::secondary)
                .on_press(msg(Action::Escape))
        ]
        .spacing(10);
        let mut body = column![].spacing(12);
        match dialog {
            Dialog::Quit | Dialog::Close(_) | Dialog::Group(..) => {
                body = body.push(text(self.tr("SaveBeforeClose")).font(BOLD).size(20));
                if let Some(class) = self
                    .explorer
                    .index
                    .as_ref()
                    .and_then(|i| i.classes.get(self.explorer.selected?))
                {
                    body = body.push(text(&class.name).size(14));
                }
                if let Some(error) = &self.explorer.work.save_error {
                    body = body.push(text(error).size(13));
                }
                buttons = buttons
                    .push(
                        button(self.tr("DiscardEdit"))
                            .style(design::secondary)
                            .on_press(msg(Action::Resolve(false))),
                    )
                    .push(button(self.tr("Save")).on_press(msg(Action::Resolve(true))));
            }
            Dialog::Replace { count, samples } => {
                body = body
                    .push(
                        text(format!("{} · {}", self.tr("ReplaceAll"), count))
                            .font(BOLD)
                            .size(20),
                    )
                    .push(text(self.tr("ReplacePreview")).size(14));
                let mut list = column![].spacing(8);
                for (n, before, after) in samples {
                    list = list.push(
                        container(column![
                            text(format!("{n}  −  {before}"))
                                .font(design::CODE)
                                .size(14)
                                .style(design::muted),
                            text(format!("{n}  +  {after}")).font(design::CODE).size(14)
                        ])
                        .padding(6)
                        .width(Fill)
                        .style(design::panel),
                    );
                }
                body = body.push(scrollable(list).height(iced::Length::FillPortion(1)));
                buttons = buttons
                    .push(button(self.tr("ReplaceAll")).on_press(msg(Action::Resolve(true))));
            }
        }
        let panel = container(body.push(buttons))
            .width(680)
            .max_height(440)
            .padding(20)
            .style(design::panel);
        let overlay = container(panel).center(Fill).style(|_| container::Style {
            background: Some(iced::Color::from_rgba(0., 0., 0., 0.54).into()),
            ..Default::default()
        });
        stack![base.map(|_| Msg::Blocked), opaque(overlay)].into()
    }
}
