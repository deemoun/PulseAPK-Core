//! Shared geometry and path compaction for APK, class and resource trees.
//! Keys retain their original paths so compact nodes can be restored and revealed.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub const HEIGHT: f32 = 26.;
#[derive(Default)]
pub struct Branches {
    pub folders: BTreeSet<String>,
    // A directory can be folded into its only child only if it contains no files.
    joined: BTreeSet<String>,
}
impl Branches {
    pub fn index<'a>(paths: impl Iterator<Item = &'a str>, root: &str) -> Self {
        let mut children = BTreeMap::<&str, Option<&str>>::new();
        for path in paths {
            let mut parent = root;
            let Some(tail) = path.strip_prefix(root) else {
                continue;
            };
            // Keep pathological paths bounded. The remaining suffix stays in the leaf label.
            for (i, _) in tail.match_indices('/').take(128) {
                let folder = &path[..root.len() + i + 1];
                if parent != root {
                    children
                        .entry(parent)
                        .and_modify(|x| {
                            if *x != Some(folder) {
                                *x = None
                            }
                        })
                        .or_insert(Some(folder));
                }
                parent = folder;
            }
            if parent != root {
                children.insert(parent, None);
            }
        }
        let mut built = Self::default();
        for (folder, only) in children {
            if only.is_some()
                && folder[root.len()..].matches('/').count() > 1
                && !(folder.starts_with('\0') && folder.matches('/').count() == 2)
            {
                built.joined.insert(folder.into());
            } else {
                built.folders.insert(folder.into());
            }
        }
        built
    }
    pub fn joined(&self, p: &str) -> bool {
        self.joined.contains(p)
    }
    pub fn ancestors<'a>(&'a self, p: &'a str) -> impl Iterator<Item = &'a str> {
        p.match_indices('/')
            .map(|(i, _)| &p[..=i])
            .filter(move |x| *x != p && self.folders.contains(*x))
    }
    pub fn label<'a>(&self, p: &'a str, root: &str) -> &'a str {
        let start = self.ancestors(p).last().map_or(root.len(), str::len);
        p.get(start..).unwrap_or(p).trim_end_matches('/')
    }
}
pub fn guides(depth: usize) -> Element<'static, Msg> {
    let mut g = iced::widget::Row::new();
    for _ in 0..depth.min(10) {
        g = g
            .push(
                container(space().width(1).height(HEIGHT))
                    .style(|t: &Theme| container::Style {
                        background: Some(t.palette().text.scale_alpha(0.17).into()),
                        ..Default::default()
                    })
                    .padding([0, 0]),
            )
            .push(space().width(11));
    }
    g.height(HEIGHT).into()
}
pub fn style(t: &Theme, status: button::Status, active: bool) -> button::Style {
    let mut s = button::text(t, status);
    if active || matches!(status, button::Status::Hovered) {
        s.background = Some(
            t.palette()
                .primary
                .scale_alpha(if active { 0.19 } else { 0.09 })
                .into(),
        );
    }
    s.text_color = t.palette().text;
    s.border = iced::Border::default().rounded(4);
    s
}
pub fn class_glyph(c: &pulse_platform::project::explore::Class) -> &'static str {
    if c.is_interface {
        "M12 2a10 10 0 1 0 .01 0 M9 7h6m-3 0v10m-3 0h6"
    } else if c.is_enum {
        "M12 2a10 10 0 1 0 .01 0 M15 7H9v10h6M9 12h5"
    } else if c.is_abstract {
        "M12 2a10 10 0 1 0 .01 0 M8 17l4-10 4 10M10 14h4"
    } else {
        "M12 2a10 10 0 1 0 .01 0 M16 8a5 5 0 1 0 0 8"
    }
}
pub fn controls(app: &App, flat: bool, mode: Msg, open: Msg, close: Msg) -> Element<'_, Msg> {
    iced::widget::row![
        design::tool(
            if flat {
                "M5 4v14h5M5 9h5M11 6h9v6h-9zM11 15h9v6h-9z"
            } else {
                "M4 6h16M4 12h16M4 18h16"
            },
            app.tr(if flat { "AssetTree" } else { "ResList" }),
            Some(mode)
        ),
        design::tool(
            "M12 4v16M4 12h16",
            app.tr("NavExpand"),
            (!flat).then_some(open)
        ),
        design::tool("M4 12h16", app.tr("NavCollapse"), (!flat).then_some(close))
    ]
    .align_y(iced::Center)
    .into()
}
