use super::*;
use iced::{
    Color,
    advanced::text::{Highlighter, highlighter::Format},
    widget::{rich_text, span},
};
use std::ops::Range;
use std::sync::OnceLock;
pub struct Editor(usize);
fn tokens(line: &str) -> impl Iterator<Item = (Range<usize>, usize)> + '_ {
    static RULE: OnceLock<regex::Regex> = OnceLock::new();
    let re=RULE.get_or_init(||regex::Regex::new(r##"(<!--.*?-->|/\*.*?\*/|//[^\n]*)|("[^"\\]*(?:\\.[^"\\]*)*"|'[^']*')|([a-zA-Z_][\w:-]*\s*=|</?[\w.:-]+|[\w-]+\s*:)|(@[\w./:]+|#[\da-fA-F]+|\b(?:true|false|null)\b|-?\b[0-9]+(?:\.[0-9]+)?(?:dp|px|sp|%)?)"##).unwrap());
    re.captures_iter(line).filter_map(|caps| {
        for i in 1..=4 {
            if let Some(m) = caps.get(i) {
                let key = i == 2 && line[m.end()..].trim_start().starts_with(':');
                return Some((m.range(), if key { 3 } else { i }));
            }
        }
        None
    })
}
impl Highlighter for Editor {
    type Settings = bool;
    type Highlight = usize;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, usize)>;
    fn new(_: &bool) -> Self {
        Self(0)
    }
    fn update(&mut self, _: &bool) {
        self.0 = 0
    }
    fn change_line(&mut self, n: usize) {
        self.0 = self.0.min(n)
    }
    fn current_line(&self) -> usize {
        self.0
    }
    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.0 += 1;
        tokens(line).collect::<Vec<_>>().into_iter()
    }
}
pub fn color(k: usize, light: bool) -> Color {
    let rgb = if light {
        [0x36465c, 0x526270, 0x146534, 0x1151ac, 0x91357d]
    } else {
        [0xdbe4f0, 0x97a5ba, 0x9fe68c, 0x71ccff, 0xe7adff]
    };
    let n = rgb[k];
    Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub fn format(k: &usize, t: &Theme) -> Format<Font> {
    Format {
        color: Some(color(*k, !t.extended_palette().is_dark)),
        font: None,
    }
}
pub fn view(s: String, light: bool) -> Element<'static, Msg> {
    static ID: OnceLock<regex::Regex> = OnceLock::new();
    let re = ID.get_or_init(|| regex::Regex::new(r"(?i)\b0x[0-9a-f]{8}\b").unwrap());
    let mut spans: Vec<iced::widget::text::Span<'_, String>> = vec![];
    let mut pos = 0;
    for part in re.find_iter(&s).take(500).map(Some).chain([None]) {
        let end = part.as_ref().map_or(s.len(), |m| m.start());
        let line = &s[pos..end];
        let mut start = 0;
        for (r, k) in tokens(line).take(4000) {
            if r.start > start {
                spans.push(span(line[start..r.start].to_string()))
            }
            start = r.end;
            spans.push(span(line[r].to_string()).color(color(k, light)))
        }
        spans.push(span(line[start..].to_string()));
        if let Some(id) = part {
            spans.push(
                span(id.as_str().to_owned())
                    .link(id.as_str().to_owned())
                    .underline(true)
                    .color(color(4, light)),
            );
            pos = id.end()
        }
    }
    rich_text(spans)
        .on_link_click(|v| lab::send(lab::Action::Resolve(v)))
        .font(design::CODE)
        .size(13)
        .wrapping(iced::widget::text::Wrapping::Glyph)
        .into()
}

#[test]
fn tokens_keep_utf8_boundaries_and_multiline_comments() {
    let text = "// note\n<view title=\"Привет\"/>\n{\"test\":true}\nbody { color: #fff }";
    let spans = tokens(text).map(|(r, k)| (&text[r], k)).collect::<Vec<_>>();
    for pair in [
        ("// note", 1),
        ("\"Привет\"", 2),
        ("\"test\"", 3),
        ("true", 4),
        ("#fff", 4),
    ] {
        assert!(spans.contains(&pair), "{spans:?}")
    }
}
