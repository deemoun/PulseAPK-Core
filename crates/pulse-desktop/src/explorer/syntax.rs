use super::*;
use iced::advanced::text::{Highlighter, highlighter::Format};
use iced::{
    Color, color,
    widget::{rich_text, span},
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Invalid,
    Plain,
    Directive,
    Keyword,
    Opcode,
    Register,
    Label,
    Type,
    Number,
    Literal,
    Comment,
    Method,
    Field,
}
impl Kind {
    fn color(self, t: &Theme) -> Color {
        use Kind::*;
        let (light, dark) = match self {
            Invalid => (color!(0xb02239), color!(0xffacb5)),
            Plain => (t.palette().text, color!(0xdde4ef)),
            Directive => (design::directive(t), color!(0xd0baff)),
            Keyword => (color!(0x88309b), color!(0xecbaff)),
            Opcode => (color!(0x035d9a), color!(0x79dbff)),
            Register => (color!(0x9c3b0c), color!(0xffb688)),
            Label => (color!(0x926307), color!(0xffda85)),
            Type => (color!(0x006c68), color!(0x74dfd2)),
            Number => (color!(0x8843bc), color!(0xdbc1ff)),
            Literal => (color!(0x247338), color!(0xa4df90)),
            Comment => (color!(0x586775), color!(0xbbcadb)),
            Method => (color!(0x244fba), color!(0xa9cdff)),
            Field => (color!(0xa22055), color!(0xffb7d3)),
        };
        if t.extended_palette().is_dark {
            dark
        } else {
            light
        }
    }
}
#[test]
fn syntax_contrast_on_each_editor_surface() {
    use Kind::*;
    let mut failures = Vec::new();
    for name in design::THEMES {
        let theme = design::selected(name);
        let Some(iced::Background::Color(bg)) = design::panel(&theme).background else {
            panic!()
        };
        for kind in [
            Invalid, Plain, Directive, Keyword, Opcode, Register, Label, Type, Number, Literal,
            Comment, Method, Field,
        ] {
            let fg = kind.color(&theme).relative_luminance();
            for surface in [bg, theme.palette().background] {
                let lum = surface.relative_luminance();
                let ratio = (fg.max(lum) + 0.05) / (fg.min(lum) + 0.05);
                if ratio < 4.5 {
                    failures.push(format!("{name} {kind:?} {ratio:.2}"));
                    break;
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
pub(super) type Token = (Range<usize>, Kind);
// Generate a clipboard fragment with inline colors. The plain fallback stays byte-for-byte
// identical to the selection, including tabs, trailing spaces and the final newline.
pub(super) fn html(raw: &str, java: bool, theme: &Theme) -> Option<String> {
    use std::fmt::Write;
    fn rgb(c: Color) -> String {
        let [r, g, b, _] = c.into_rgba8();
        format!("#{r:02x}{g:02x}{b:02x}")
    }
    if raw.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mut result = format!(
        "<pre style=\"font-family:monospace;white-space:pre;color:{};background-color:{}\">",
        rgb(Kind::Plain.color(theme)),
        rgb(theme.palette().background)
    );
    for line in raw.split_inclusive('\n') {
        let code = line.strip_suffix('\n').unwrap_or(line);
        for (range, k) in lex(code, java) {
            let escaped = code[range]
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            if k == Kind::Plain {
                result.push_str(&escaped)
            } else {
                write!(
                    result,
                    "<span style=\"color:{}\">{escaped}</span>",
                    rgb(k.color(theme))
                )
                .ok()?
            }
            if result.len() > 8 * 1024 * 1024 {
                return None;
            }
        }
        if line.ends_with('\n') {
            result.push('\n');
        }
    }
    result.push_str("</pre>");
    Some(result)
}

pub(super) fn copy_highlighted(raw: String, java: bool, theme: &Theme) -> Task<Msg> {
    // On X11 the clipboard owner must remain alive after the write.
    thread_local! { static CLIP:std::cell::RefCell<Option<arboard::Clipboard>>=const{std::cell::RefCell::new(None)}; }
    let ok = html(&raw, java, theme).is_some_and(|fragment| {
        CLIP.with(|cell| {
            let mut clip = cell.borrow_mut();
            if clip.is_none() {
                *clip = arboard::Clipboard::new().ok();
            }
            clip.as_mut()
                .is_some_and(|c| c.set_html(fragment.as_str(), Some(raw.as_str())).is_ok())
        })
    });
    if ok {
        Task::done(Msg::Notice("CopiedText"))
    } else {
        iced::clipboard::write(raw).chain(Task::done(Msg::Notice("PlainFallback")))
    }
}
#[test]
fn rich_copy_preserves_spacing_and_escapes_markup() {
    for java in [true, false] {
        let fragment = html("\treturn \"<a>&\";\n\n", java, &design::theme(false)).unwrap();
        assert!(fragment.contains("<span style="));
        assert!(fragment.contains("&lt;a&gt;&amp;"));
        assert!(fragment.contains('\t') && fragment.ends_with("\n\n</pre>"));
        assert!(!fragment.contains("<a>"));
    }
}
fn lex(line: &str, java: bool) -> Vec<Token> {
    use Kind::*;
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    let first = line.len() - line.trim_start().len();
    let mut member = false;
    let mut descriptor = false;
    while i < line.len() {
        let start = i;
        let rest = &line[i..];
        let ch = rest.chars().next().unwrap();
        i += ch.len_utf8();
        let k = if (!java && ch == '#') || (java && rest.starts_with("//")) {
            i = line.len();
            Comment
        } else if ch == '"' || ch == '\'' {
            let mut escape = false;
            for c in line[i..].chars() {
                i += c.len_utf8();
                if escape {
                    escape = false
                } else if c == '\\' {
                    escape = true
                } else if c == ch {
                    break;
                }
            }
            Literal
        } else if !java && rest.starts_with("->") {
            i += 1;
            member = true;
            Plain
        } else if !java
            && ch == 'L'
            && let Some(end) = rest.find([';', ' ', '\t', '(', ')'])
            && rest.as_bytes()[end] == b';'
        {
            i = start + end + 1;
            Type
        } else if !java && descriptor && "VIZBCDFJS".contains(ch) {
            Type
        } else if ch.is_ascii_digit()
            || ch == '-' && line.as_bytes().get(i).is_some_and(u8::is_ascii_digit)
        {
            while line
                .as_bytes()
                .get(i)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'.')
            {
                i += 1
            }
            Number
        } else if ch.is_alphabetic()
            || matches!(ch, '_' | '$')
            || !java
                && (ch == '.'
                    || ch == ':'
                        && (start == first || line.as_bytes()[start - 1].is_ascii_whitespace())
                    || ch == '<' && rest.starts_with("<init>"))
        {
            if rest.starts_with("<init>") {
                i = start + 6
            } else {
                for c in line[i..].chars() {
                    if !(c.is_alphanumeric()
                        || matches!(c, '_' | '$')
                        || !java && matches!(c, '-' | '/'))
                    {
                        break;
                    }
                    i += c.len_utf8()
                }
            }
            let w = &line[start..i];
            let next = &line[i..];
            let kind = if member {
                if next.starts_with('(') { Method } else { Field }
            } else if ch == '.' {
                Directive
            } else if ch == ':' {
                Label
            } else if !java && start == first {
                Opcode
            } else if (!java || w.starts_with('v'))
                && w.starts_with(['p', 'v'])
                && w.len() > 1
                && w[1..].bytes().all(|b| b.is_ascii_digit())
            {
                Register
            } else if matches!(
                w,
                "class"
                    | "package"
                    | "interface"
                    | "extends"
                    | "implements"
                    | "public"
                    | "private"
                    | "protected"
                    | "static"
                    | "abstract"
                    | "final"
                    | "native"
                    | "synchronized"
                    | "synthetic"
                    | "constructor"
                    | "volatile"
                    | "transient"
                    | "enum"
                    | "bridge"
                    | "varargs"
                    | "new"
                    | "this"
                    | "super"
                    | "throw"
                    | "throws"
                    | "try"
                    | "catch"
                    | "finally"
                    | "if"
                    | "else"
                    | "switch"
                    | "case"
                    | "default"
                    | "return"
                    | "for"
                    | "do"
                    | "while"
                    | "break"
                    | "continue"
                    | "instanceof"
                    | "var"
                    | "true"
                    | "false"
                    | "null"
            ) {
                Keyword
            } else if next.starts_with('(') {
                Method
            } else if ch.is_uppercase()
                || matches!(
                    w,
                    "void"
                        | "boolean"
                        | "byte"
                        | "int"
                        | "short"
                        | "long"
                        | "float"
                        | "double"
                        | "char"
                )
            {
                Type
            } else if !java && next.starts_with(':') {
                Field
            } else {
                Plain
            };
            member = false;
            kind
        } else {
            if !java && matches!(ch, '(' | ')' | ':') {
                descriptor = true
            }
            if ch.is_whitespace() {
                descriptor = false
            }
            Plain
        };
        if k == Plain
            && let Some((range, Plain)) = out.last_mut()
        {
            range.end = i
        } else {
            out.push((start..i, k))
        }
    }
    out
}
pub(super) struct Links<'a> {
    pub prefs: appearance::Prefs,
    pub selection: Option<Range<usize>>,
    pub word: &'a str,
    pub pattern: Option<&'a regex::Regex>,
}
pub(super) fn identifiers(raw: &str, java: bool) -> Vec<Token> {
    let mut out = Vec::new();
    for (r, k) in lex(raw, java) {
        if k != Kind::Plain {
            out.push((r, k));
            continue;
        }
        let mut start = r.start;
        let mut word = false;
        for (n, c) in raw[r.clone()].char_indices() {
            let current = c.is_alphanumeric() || matches!(c, '_' | '$');
            if current != word && n > 0 {
                out.push((start..r.start + n, k));
                start = r.start + n;
            }
            word = current;
        }
        out.push((start..r.end, k));
    }
    out
}
pub(super) fn token_at(line: &str, java: bool, n: usize) -> Option<Range<usize>> {
    identifiers(line, java)
        .into_iter()
        .find(|(r, k)| {
            r.contains(&n)
                && matches!(
                    k,
                    Kind::Method
                        | Kind::Field
                        | Kind::Type
                        | Kind::Register
                        | Kind::Plain
                        | Kind::Label
                )
                && line[r.clone()]
                    .chars()
                    .any(|c| c.is_alphanumeric() || c == '_')
        })
        .map(|(r, _)| r)
}
pub(super) fn line<'a>(
    raw: &'a str,
    tokens: Arc<[Token]>,
    selected: bool,
    folded: bool,
    t: &Theme,
    size: f32,
    links: Links<'_>,
) -> Element<'a, Msg> {
    let mut spans = vec![];
    let hits: Vec<_> = links
        .pattern
        .into_iter()
        .flat_map(|p| p.find_iter(raw))
        .filter(|m| !m.is_empty())
        .map(|m| m.range())
        .collect();
    let mut cuts = Vec::with_capacity(6);
    for (r, k) in tokens.iter() {
        cuts.clear();
        cuts.extend([r.start, r.end]);
        let rest = &hits[hits.partition_point(|m| m.end <= r.start)..];
        for m in rest.iter().take_while(|m| m.start < r.end) {
            cuts.extend([m.start.max(r.start), m.end.min(r.end)]);
        }
        if let Some(sel) = &links.selection {
            for x in [sel.start, sel.end] {
                if r.contains(&x) && raw.is_char_boundary(x) {
                    cuts.push(x);
                }
            }
        }
        let edges = if cuts.len() > 2 {
            cuts.sort_unstable();
            &cuts[..]
        } else {
            &cuts[..2]
        };
        for p in edges.windows(2) {
            let (a, b) = (p[0], p[1]);
            if a == b {
                continue;
            }
            let mut s = span::<(), Font>(&raw[a..b]).color(if selected {
                Color::BLACK
            } else {
                if links.prefs.mono {
                    Kind::Plain.color(t)
                } else {
                    k.color(t)
                }
            });
            if links.selection.as_ref().is_some_and(|sel| sel.contains(&a)) {
                s = s
                    .background(t.palette().primary)
                    .color(t.extended_palette().primary.base.text)
            } else if hits
                .get(hits.partition_point(|m| m.end <= a))
                .is_some_and(|m| m.contains(&a))
            {
                s = s.background(color!(0xffc04d)).color(Color::BLACK)
            } else if !links.word.is_empty() && &raw[r.clone()] == links.word {
                s = s.background(t.palette().primary.scale_alpha(0.34))
            }
            spans.push(s)
        }
    }
    if folded {
        spans.push(span("  …"))
    }
    rich_text(spans)
        .font(links.prefs.font())
        .size(size)
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}
pub(super) struct Editor(usize, Option<usize>, bool);
impl Highlighter for Editor {
    type Settings = (bool, Option<usize>, bool);
    type Highlight = Kind;
    type Iterator<'a> = std::vec::IntoIter<Token>;
    fn new(settings: &Self::Settings) -> Self {
        Self(0, settings.1, settings.2)
    }
    fn update(&mut self, settings: &Self::Settings) {
        self.1 = settings.1;
        self.2 = settings.2;
        self.0 = 0
    }
    fn change_line(&mut self, n: usize) {
        self.0 = self.0.min(n)
    }
    fn current_line(&self) -> usize {
        self.0
    }
    fn highlight_line(&mut self, s: &str) -> Self::Iterator<'_> {
        self.0 += 1;
        if self.1 == Some(self.0 - 1) {
            return vec![(0..s.len(), Kind::Invalid)].into_iter();
        }
        if self.2 {
            return vec![(0..s.len(), Kind::Plain)].into_iter();
        }
        lex(s, false).into_iter()
    }
}
pub(super) fn format(k: &Kind, t: &Theme) -> Format<Font> {
    Format {
        color: Some(k.color(t)),
        font: None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;
    #[test]
    fn escaped_strings_and_comments() {
        let s = r#"  const-string v0, "привет \" # 😀" # end"#;
        let tokens = lex(s, false);
        assert_eq!(
            tokens
                .iter()
                .map(|(r, _)| &s[r.clone()])
                .collect::<String>(),
            s
        );
        let colored: Vec<_> = tokens
            .iter()
            .filter(|t| t.1 != Plain)
            .map(|(r, k)| (&s[r.clone()], *k))
            .collect();
        assert_eq!(
            colored,
            [
                ("const-string", Opcode),
                ("v0", Register),
                (r#""привет \" # 😀""#, Literal),
                ("# end", Comment)
            ]
        );
    }
    #[test]
    fn signatures_and_java() {
        for (s, java, expected) in [
            (
                "invoke-static {p1}, Ldemo/A;->f(I)V",
                false,
                vec![Opcode, Register, Type, Method, Type, Type],
            ),
            (
                "    return call(42, \"//\"); // note",
                true,
                vec![Keyword, Method, Number, Literal, Comment],
            ),
            (
                "    if-eqz v1, :cond_0",
                false,
                vec![Opcode, Register, Label],
            ),
            (
                ".field private a:I",
                false,
                vec![Directive, Keyword, Field, Type],
            ),
        ] {
            assert_eq!(
                lex(s, java)
                    .into_iter()
                    .map(|t| t.1)
                    .filter(|k| *k != Plain)
                    .collect::<Vec<_>>(),
                expected,
                "{s}"
            );
        }
    }
}

// Each immutable source owns its cache. Color, search and selection are
// applied later, so moving the cursor never invalidates lexical work.
#[derive(Default, Debug)]
pub(super) struct Tokens(std::sync::Mutex<TokenWindow>);
#[derive(Debug, Default)]
struct TokenWindow {
    lines: std::collections::BTreeMap<(usize, bool), Arc<[Token]>>,
    order: std::collections::VecDeque<(usize, bool)>,
    size: usize,
}
impl Tokens {
    pub fn get(&self, i: usize, line: &str, java: bool) -> Arc<[Token]> {
        let key = (i, java);
        let mut cache = self.0.lock().unwrap();
        if let Some(hit) = cache.lines.get(&key) {
            return hit.clone();
        }
        let parsed: Arc<[Token]> = identifiers(line, java).into();
        if parsed.len() > 4096 {
            return parsed;
        }
        while cache.lines.len() >= 384 || cache.size + parsed.len() > 32768 {
            let oldest = cache.order.pop_front().unwrap();
            cache.size -= cache.lines.remove(&oldest).unwrap().len();
        }
        cache.size += parsed.len();
        cache.order.push_back(key);
        cache.lines.insert(key, parsed.clone());
        parsed
    }
}

#[test]
fn lexical_cache_reuses_visible_lines_and_evicts_old_rows() {
    let cache = Tokens::default();
    let raw = "    const-string v0, \"é\"";
    let first = cache.get(0, raw, false);
    assert!(Arc::ptr_eq(&first, &cache.get(0, raw, false)));
    assert!(!Arc::ptr_eq(&first, &cache.get(0, raw, true)));
    for i in 1..=400 {
        cache.get(i, raw, false);
    }
    assert!(!Arc::ptr_eq(&first, &cache.get(0, raw, false)));
    let c = cache.0.lock().unwrap();
    assert!(c.lines.len() <= 384 && c.size <= 32768);
}
#[test]
#[ignore = "local measurement of lexical work during repeated repaints"]
fn repaint_lexing() {
    use std::{hint::black_box, time::Instant};
    let rows:Vec<_>=(0..100).map(|i|format!("    invoke-virtual {{v{i}, v2}}, Landroid/widget/TextView;->setText(Ljava/lang/CharSequence;)V")).collect();
    let cache = Tokens::default();
    let start = Instant::now();
    for _ in 0..100 {
        for raw in &rows {
            black_box(identifiers(black_box(raw), false));
        }
    }
    let uncached = start.elapsed();
    let start = Instant::now();
    for _ in 0..100 {
        for (i, raw) in rows.iter().enumerate() {
            black_box(cache.get(i, black_box(raw), false));
        }
    }
    eprintln!(
        "100 repaints x 100 rows, lex only: uncached {uncached:?}, cached {:?}",
        start.elapsed()
    );
}
