use super::*;
pub(super) const BLOCK: usize = PAGE * 16 * 512;
#[derive(Debug, Clone)]
pub(crate) struct Resource {
    pub name: String,
    pub id: u32,
    pub variants: Vec<(String, String, Option<String>)>,
}
impl Resource {
    pub fn needles(&self) -> Vec<String> {
        let mut v = vec![
            format!("@{}", self.name),
            format!("{:#010x}", self.id),
            self.id.to_string(),
        ];
        if let Some((ty, name)) = self.name.split_once('/') {
            v.push(format!("R${ty};->{name}:"));
            v.push(format!("R.{ty}.{name}"))
        }
        v
    }
}
pub(super) fn inspect(zip: &mut Archive, key: &str) -> Result<Resource> {
    use pulse_dex::resources::{EntryValue, ResourceTable, Value};
    let bytes = read(zip, "resources.arsc", MAX)?;
    let table = ResourceTable::parse(&bytes).map_err(err)?;
    let id = key
        .strip_prefix("0x")
        .and_then(|v| u32::from_str_radix(v, 16).ok());
    let named = key.split_once('/');
    for r in table.resources() {
        if Some(r.id().0) != id
            && !named.is_some_and(|(ty, name)| r.type_name() == ty && r.name() == name)
        {
            continue;
        }
        let mut variants = vec![];
        for (config, value) in r.values() {
            let file = match &value {
                EntryValue::Simple(Value::String(v))
                    if r.type_name() != "string" && zip.by_name(v).is_ok() =>
                {
                    Some(v.clone())
                }
                _ => None,
            };
            let text = match value {
                EntryValue::Simple(Value::String(s)) => s,
                v => v.to_string(),
            };
            variants.push((
                if config.is_default() {
                    "default".into()
                } else {
                    config.to_string()
                },
                text,
                file,
            ));
        }
        return Ok(Resource {
            name: format!("{}/{}", r.type_name(), r.name()),
            id: r.id().0,
            variants,
        });
    }
    Err("ResourceMissing".into())
}
pub(super) fn block(
    zip: &mut Archive,
    name: &str,
    part: usize,
    token: CancellationToken,
) -> Result<Data> {
    let mut entry = zip.by_name(name).map_err(err)?;
    let total = entry.size();
    let start = (part as u64)
        .checked_mul(BLOCK as u64)
        .filter(|&s| s < total)
        .ok_or("EOF")?;
    let mut bytes = vec![0; (total - start).min(BLOCK as u64) as usize];
    if entry.compression() == zip::CompressionMethod::Stored {
        drop(entry);
        use std::io::{Seek, SeekFrom};
        let mut file = zip.by_name_seek(name).map_err(err)?;
        file.seek(SeekFrom::Start(start)).map_err(err)?;
        file.read_exact(&mut bytes).map_err(err)?;
        return Ok(Data::Block { bytes, part, total });
    }
    let mut left = start;
    while left > 0 {
        if token.is_cancelled() {
            return Err("Cancelled".into());
        }
        let n = std::io::copy(
            &mut (&mut entry).take(left.min(1 << 20)),
            &mut std::io::sink(),
        )
        .map_err(err)?;
        if n == 0 {
            return Err("EOF".into());
        }
        left -= n;
    }
    entry.read_exact(&mut bytes).map_err(err)?;
    Ok(Data::Block { bytes, part, total })
}
#[derive(Debug, Default)]
pub(super) struct Xml {
    pub lines: Vec<String>,
    pub folds: std::collections::BTreeMap<usize, usize>,
    pub collapsed: BTreeSet<usize>,
    pub visible: Vec<usize>,
}
impl Xml {
    pub fn parse(raw: &str) -> Result<Self> {
        let doc = roxmltree::Document::parse(raw).map_err(err)?;
        let mut out = Self::default();
        let root = doc.root_element();
        out.lines
            .extend(raw[..root.range().start].trim().lines().map(str::to_string));
        out.emit(root, 0, raw)?;
        out.lines
            .extend(raw[root.range().end..].trim().lines().map(str::to_string));
        out.refresh();
        Ok(out)
    }
    fn emit(&mut self, node: roxmltree::Node<'_, '_>, depth: usize, raw: &str) -> Result<()> {
        if depth > 128 || self.lines.len() > 500_000 {
            return Err("XML depth / size".into());
        }
        let pad = "  ".repeat(depth);
        let range = node.range();
        if !node.children().any(|n| n.is_element())
            || node
                .children()
                .any(|n| n.is_text() && !n.text().unwrap_or("").trim().is_empty())
            || node.attribute(("http://www.w3.org/XML/1998/namespace", "space")) == Some("preserve")
        {
            self.lines
                .extend(raw[range].lines().map(|l| format!("{pad}{l}")));
            return Ok(());
        }
        let first = node.first_child().unwrap().range().start;
        let end = node.last_child().unwrap().range().end;
        let start = self.lines.len();
        self.lines.extend(
            raw[range.start..first]
                .trim_end()
                .lines()
                .enumerate()
                .map(|(i, l)| format!("{pad}{}{}", if i == 0 { "" } else { "  " }, l.trim_start())),
        );
        for child in node.children().filter(|n| !n.is_text()) {
            self.emit(child, depth + 1, raw)?
        }
        self.folds.insert(start, self.lines.len());
        self.lines.extend(
            raw[end..range.end]
                .trim()
                .lines()
                .map(|l| format!("{pad}{}", l.trim_start())),
        );
        Ok(())
    }
    pub fn refresh(&mut self) {
        self.visible.clear();
        let mut i = 0;
        while i < self.lines.len() {
            self.visible.push(i);
            if self.collapsed.contains(&i) {
                i = *self.folds.get(&i).unwrap_or(&i)
            }
            i += 1;
        }
    }
}
pub(super) fn code_references(
    path: &std::path::Path,
    terms: &[String],
    out: &mut Vec<Hit>,
    token: &CancellationToken,
) -> Result<bool> {
    use rayon::prelude::*;
    let mut zip = Archive::new(std::fs::File::open(path).map_err(err)?).map_err(err)?;
    let mut partial = false;
    let mut remaining = 512 << 20;
    let mut names = Vec::new();
    for name in zip.file_names() {
        let name = name.map_err(err)?;
        if name.ends_with(".dex") {
            names.push(name.into_owned())
        }
    }
    // Share one parsed DEX across workers. A bounded batch keeps results ordered
    // and limits the memory held by large classes and high-frequency matches.
    for name in names {
        if token.is_cancelled() {
            return Err("Cancelled".into());
        }
        let Ok(data) = read_checked(&mut zip, &name, remaining.min(256 << 20), Some(token)) else {
            if token.is_cancelled() {
                return Err("Cancelled".into());
            }
            partial = true;
            continue;
        };
        remaining -= data.len();
        let Ok(dex) = pulse_dex::DexFile::from_vec(data) else {
            partial = true;
            continue;
        };
        for base in (0..dex.classes().len()).step_by(64) {
            if token.is_cancelled() {
                return Err("Cancelled".into());
            }
            let batch: Vec<_> = (base..(base + 64).min(dex.classes().len()))
                .into_par_iter()
                .map(|i| {
                    if token.is_cancelled() {
                        return None;
                    }
                    let text = dex.smali_at(i).ok()?;
                    let matches = text
                        .lines()
                        .enumerate()
                        .filter(|(_, line)| terms.iter().any(|v| line.contains(v)))
                        .take(LIMIT / 4 + 1)
                        .map(|(n, line)| (n + 1, short(line.trim(), 100)))
                        .collect::<Vec<_>>();
                    Some((i, matches))
                })
                .collect();
            for group in batch {
                let Some((i, matches)) = group else {
                    partial = true;
                    continue;
                };
                let class = &dex.classes()[i];
                for (line, detail) in matches {
                    if out.len() >= LIMIT / 4 {
                        return Ok(true);
                    }
                    out.push(Hit {
                        file: class.clone(),
                        line,
                        detail,
                        code: Some((name.clone(), class.clone())),
                    })
                }
            }
        }
    }
    if token.is_cancelled() {
        return Err("Cancelled".into());
    }
    Ok(partial)
}
