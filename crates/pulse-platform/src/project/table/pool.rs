//! Android ResStringPool chunks, including UTF-16 indexed style spans.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Debug, Hash, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Span {
    tag: String,
    first: u32,
    last: u32,
}

#[derive(Clone, Debug, Hash, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Text {
    Plain(String),
    Styled { text: String, spans: Vec<Span> },
}
impl Text {
    fn plain(&self) -> Result<&str> {
        match self {
            Self::Plain(s) => Ok(s),
            _ => Err("Expected unstyled pool text".into()),
        }
    }
    fn parts(&self) -> (&str, &[Span]) {
        match self {
            Self::Plain(s) => (s, &[]),
            Self::Styled { text, spans } => (text, spans),
        }
    }
    fn validate(&self) -> Result<()> {
        let (text, spans) = self.parts();
        if spans.is_empty() {
            return Ok(());
        }
        let len = text.encode_utf16().count();
        if spans
            .iter()
            .any(|s| // AAPT can emit an empty span with first == last + 1.
            s.first as usize>len || s.first > s.last.saturating_add(1) || s.last as usize >= len || s.tag.is_empty())
        {
            return Err("Style span outside UTF-16 text".into());
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Pool {
    values: Vec<Text>,
    ids: HashMap<Text, u32>,
}
impl Pool {
    pub(super) fn intern(&mut self, s: Text) -> Result<u32> {
        if let Some(id) = self.ids.get(&s) {
            return Ok(*id);
        }
        s.validate()?;
        for span in s.parts().1 {
            self.intern(Text::Plain(span.tag.clone()))?;
        }
        let id = self.values.len().try_into()?;
        self.ids.insert(s.clone(), id);
        self.values.push(s);
        Ok(id)
    }
    pub(super) fn names(names: &[String]) -> Result<Vec<u8>> {
        // The position in the type pool is significant, including duplicate padding names.
        Self {
            values: names.iter().cloned().map(Text::Plain).collect(),
            ..Self::default()
        }
        .write()
    }
    pub(super) fn write(&self) -> Result<Vec<u8>> {
        let n = self.values.len();
        let styles = self
            .values
            .iter()
            .rposition(|t| !t.parts().1.is_empty())
            .map_or(0, |i| i + 1);
        let start = 28 + 4 * (n + styles);
        let utf8 = self.values.iter().all(|v| {
            v.parts().0.len() <= 32767
                && !v
                    .parts()
                    .0
                    .contains(|c: char| c.len_utf16() > 1 || c as u32 == 0)
        });
        let mut out = header(1, 28);
        put(&mut out, 8, n)?;
        put(&mut out, 12, styles)?;
        put(&mut out, 16, if utf8 { 256 } else { 0 })?;
        put(&mut out, 20, start)?;
        out.resize(start, 0xff);
        for (i, t) in self.values.iter().enumerate() {
            let offset = out.len() - start;
            put(&mut out, 28 + i * 4, offset)?;
            let text = t.parts().0;
            let units = text.encode_utf16().count();
            if utf8 {
                for size in [units, text.len()] {
                    if size >= 128 {
                        out.push(128 | (size >> 8) as u8)
                    }
                    out.push(size as u8)
                }
                out.extend(text.as_bytes());
                out.push(0);
            } else {
                if units >= 32768 {
                    half(&mut out, 0x8000 | (units >> 16) as u16)
                }
                half(&mut out, units as u16);
                for v in text.encode_utf16().chain([0]) {
                    half(&mut out, v)
                }
            }
        }
        align(&mut out);
        if styles != 0 {
            let base = out.len();
            put(&mut out, 24, base)?;
            // Android expects a real terminator even for a plain string
            // preceding the last styled string.
            for (i, v) in self.values.iter().take(styles).enumerate() {
                let spans = v.parts().1;
                let off = out.len() - base;
                put(&mut out, 28 + 4 * (n + i), off)?;
                for span in spans {
                    push(
                        &mut out,
                        *self
                            .ids
                            .get(&Text::Plain(span.tag.clone()))
                            .ok_or("Missing style tag")?,
                    );
                    push(&mut out, span.first);
                    push(&mut out, span.last);
                }
                push(&mut out, u32::MAX);
            }
            push(&mut out, u32::MAX);
            push(&mut out, u32::MAX);
        }
        finish(out)
    }
}

fn len(data: &[u8], pos: &mut usize, utf8: bool) -> Result<usize> {
    let mut read = || -> Result<usize> {
        let n = if utf8 {
            usize::from(*data.get(*pos).ok_or("Missing UTF-8 length")?)
        } else {
            usize::from(short(data, *pos)?)
        };
        *pos += if utf8 { 1 } else { 2 };
        Ok(n)
    };
    let high = read()?;
    let mask = if utf8 { 128 } else { 32768 };
    Ok(if high & mask != 0 {
        (high - mask) * mask * 2 + read()?
    } else {
        high
    })
}
pub(super) fn read(data: &[u8], budget: &mut Budget) -> Result<Vec<Text>> {
    let c = chunk(data, 0)?;
    if c.kind != 1 || c.h != 28 {
        return Err("Expected string pool".into());
    }
    let d = c.data;
    let n = num(d, 8)?;
    let styles = num(d, 12)?;
    let utf8 = num(d, 16)? & 256 != 0;
    let start = num(d, 20)?;
    if n == 0 && styles == 0 && start == 0 {
        return Ok(vec![]);
    }
    let end = if styles > 0 { num(d, 24)? } else { d.len() };
    if styles > n || start < 28 + 4 * (n + styles) || start > end || end > d.len() {
        return Err("Invalid string offsets".into());
    }
    budget.take(n * 48)?;
    let mut values = Vec::with_capacity(n);
    let buf = &d[..end];
    for i in 0..n {
        let mut p = start + num(d, 28 + 4 * i)?;
        let units = len(buf, &mut p, utf8)?;
        let text = if utf8 {
            let bytes = len(buf, &mut p, true)?;
            budget.take(bytes)?;
            let s = cesu8::from_java_cesu8(slice(buf, p, bytes)?)?;
            if buf.get(p + bytes) != Some(&0) || s.encode_utf16().count() != units {
                return Err("Bad UTF-8 pool length".into());
            }
            s.into_owned()
        } else {
            budget.take(units * 4)?;
            let text = utf16(slice(buf, p, units * 2)?)?;
            if short(buf, p + units * 2)? != 0 {
                return Err("Missing pool terminator".into());
            }
            text
        };
        values.push(Text::Plain(text));
    }
    for i in 0..styles {
        let off = word(d, 28 + 4 * (n + i))?;
        if off == u32::MAX {
            continue;
        }
        let mut p = end + off as usize;
        let mut spans = vec![];
        while word(d, p)? != u32::MAX {
            let tag = values.get(num(d, p)?).ok_or("Invalid span name")?.parts().0;
            budget.take(tag.len() + 48)?;
            spans.push(Span {
                tag: tag.into(),
                first: word(d, p + 4)?,
                last: word(d, p + 8)?,
            });
            p += 12;
        }
        if !spans.is_empty() {
            let text = values[i].plain()?.to_owned();
            values[i] = Text::Styled { text, spans };
            values[i].validate()?;
        }
    }
    Ok(values)
}
pub(super) fn name(pool: &[Text], id: usize, budget: &mut Budget) -> Result<String> {
    let s = pool.get(id).ok_or("Missing key")?.plain()?;
    budget.take(s.len())?;
    Ok(s.to_owned())
}
pub(super) fn text(pool: &[Text], id: u32, budget: &mut Budget) -> Result<Text> {
    let t = pool.get(id as usize).ok_or("Missing resource text")?;
    let (s, spans) = t.parts();
    budget.take(s.len() + spans.iter().map(|x| x.tag.len() + 48).sum::<usize>())?;
    Ok(t.clone())
}

pub(super) fn styled(node: roxmltree::Node<'_, '_>) -> Result<Text> {
    let mut text = String::new();
    let mut spans = Vec::<Span>::new();
    let mut stack = vec![(node, None::<usize>)];
    let mut units = 0u32;
    while let Some((child, closing)) = stack.pop() {
        if let Some(i) = closing {
            if units == spans[i].first {
                return Err("Empty styled span".into());
            }
            spans[i].last = units - 1;
        } else if child.is_text() {
            let s = child.text().unwrap_or_default();
            units += u32::try_from(s.encode_utf16().count())?;
            text.push_str(s);
        } else if child.is_element() {
            if child != node {
                let tag = child.tag_name().name();
                if !matches!(
                    tag,
                    "b" | "i" | "u" | "tt" | "big" | "small" | "sup" | "sub" | "strike"
                ) || child.attributes().len() != 0
                {
                    return Err(format!("Unsupported styled string element {tag}").into());
                }
                stack.push((child, Some(spans.len())));
                spans.push(Span {
                    tag: tag.into(),
                    first: units,
                    last: units,
                });
            }
            stack.extend(child.children().rev().map(|c| (c, None)));
        }
    }
    Ok(Text::Styled { text, spans })
}
