//! Optional Android values XML overrides. Allocate all IDs before resolving references.
use super::*;
use apk::{
    ApiLevel, PackageName,
    res::{self, ResourceType, Resources},
};
use roxmltree::{Document, Node};

type Symbols = BTreeMap<String, u32>;

// Ask the same native qualifier codec used by rust-apk to normalize qualifiers
// (including implicit SDK levels) and compute the configuration mask.
fn scalar_spec(kind: ResourceType, value: res::Value, config: res::Config) -> Result<Spec> {
    let mut r = Resources::new();
    r.value(kind, "value", res::Config::default(), value.clone())?;
    if !config.is_default() {
        r.value(kind, "value", config, value)?;
    }
    let compiled = r.compile(&PackageName::try_new("org.pulse.values")?, ApiLevel::N)?;
    read::table(&compiled.table)?
        .packages
        .remove(0)
        .types
        .pop()
        .ok_or_else(|| "Missing generated type".into())
}
fn qualifiers(dir: &str) -> Result<(Vec<u8>, u32)> {
    let config = if dir == "values" {
        res::Config::default()
    } else {
        dir.strip_prefix("values-")
            .ok_or("Expected values directory")?
            .parse()?
    };
    let spec = scalar_spec(
        ResourceType::String,
        res::Value::String(String::new()),
        config,
    )?;
    let chosen = spec
        .configurations
        .into_iter()
        .find(|c| c.qualifiers[4..].iter().any(|b| *b != 0) != config.is_default())
        .ok_or("Missing resource configuration")?;
    Ok((chosen.qualifiers, spec.masks[0]))
}
fn normalized(q: &[u8]) -> &[u8] {
    let bytes = q.get(4..).unwrap_or_default();
    &bytes[..bytes.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1)]
}
fn reference(name: &str, symbols: &Symbols) -> Result<u32> {
    if let Some(id) = symbols.get(name) {
        return Ok(*id);
    }
    let r: res::ResourceRef = format!("@{name}").parse()?;
    Ok(res::resolve(&r, &())
        .ok_or_else(|| format!("Undefined resource @{name}"))?
        .0)
}
fn scalar(kind: &str, node: Node<'_, '_>, symbols: &Symbols) -> Result<Value> {
    if node.children().any(|c| c.is_element()) {
        if kind == "string" {
            return pool::styled(node).map(Value::Text);
        }
        return Err("Expected a scalar resource".into());
    }
    let text = node
        .children()
        .filter(|n| n.is_text())
        .filter_map(|c| c.text())
        .collect::<String>();
    let s = text.trim();
    if s == "@null" {
        return Ok(Value::Reference(0));
    }
    if let Some(name) = s.strip_prefix('@') {
        return Ok(Value::Reference(reference(name, symbols)?));
    }
    if let Some(name) = s.strip_prefix('?') {
        return Ok(Value::Attribute(reference(name, symbols)?));
    }
    Ok(match kind {
        "string" => Value::Text(Text::Plain(text)),
        "integer" => {
            if let Some(hex) = s.strip_prefix("0x") {
                Value::Hex(u32::from_str_radix(hex, 16)?)
            } else {
                Value::Integer(s.parse()?)
            }
        }
        "bool" => Value::Boolean(s.parse()?),
        "color" => {
            let color: res::Color = s.parse()?;
            Value::Color {
                format: match color.format {
                    res::ColorFormat::Argb8 => 28,
                    res::ColorFormat::Rgb8 => 29,
                    res::ColorFormat::Argb4 => 30,
                    res::ColorFormat::Rgb4 => 31,
                },
                argb: color.argb,
            }
        }
        "dimen" | "fraction" => {
            let value = if kind == "dimen" {
                res::Value::Dimension(s.parse()?)
            } else {
                res::Value::Fraction(s.parse()?)
            };
            let mut spec = scalar_spec(kind.parse()?, value, res::Config::default())?;
            spec.configurations.remove(0).entries.remove(0).value
        }
        _ => return Err(format!("Unsupported XML value {kind}").into()),
    })
}
// Styles are a complete replacement, with a parent and sorted attribute IDs.
fn style(node: Node<'_, '_>, symbols: &Symbols) -> Result<Value> {
    let name = node.attribute("name").ok_or("Style name required")?;
    let parent = match node
        .attribute("parent")
        .or_else(|| name.rsplit_once('.').map(|(p, _)| p))
    {
        None | Some("") => 0,
        Some(value) if value.starts_with('@') => reference(&value[1..], symbols)?,
        Some(value) => reference(&format!("style/{value}"), symbols)?,
    };
    if symbols.get(&format!("style/{name}")) == Some(&parent) {
        return Err("Style cannot inherit itself".into());
    }
    let mut attributes = BTreeMap::new();
    for child in node.children().filter(|n| n.is_element()) {
        if !child.has_tag_name("item") {
            return Err("Expected style item".into());
        }
        let attr = child.attribute("name").ok_or("Style item name required")?;
        let key = if let Some(android) = attr.strip_prefix("android:") {
            reference(&format!("android:attr/{android}"), symbols)?
        } else {
            reference(&format!("attr/{attr}"), symbols)?
        };
        let text = child.text().unwrap_or("").trim();
        let ty = if text.starts_with(['@', '?']) {
            "reference"
        } else if text.starts_with('#') {
            "color"
        } else if matches!(text, "true" | "false") {
            "bool"
        } else if text.parse::<res::Dimension>().is_ok() {
            "dimen"
        } else if text.parse::<res::Fraction>().is_ok() {
            "fraction"
        } else if text.parse::<i32>().is_ok() || text.starts_with("0x") {
            "integer"
        } else {
            return Err(format!("Use a typed resource reference for style item {attr}").into());
        };
        if attributes
            .insert(key, scalar(ty, child, symbols)?)
            .is_some()
        {
            return Err("Duplicate style attribute".into());
        }
    }
    let items = attributes
        .into_iter()
        .map(|(key, value)| Item { key, value })
        .collect();
    Ok(Value::Bag { parent, items })
}
fn value(node: Node<'_, '_>, symbols: &Symbols) -> Result<Value> {
    let kind = node.tag_name().name();
    let ty = match kind {
        "style" => return style(node, symbols),
        "attr" => return attribute(node, symbols),
        "plurals" | "string-array" => "string",
        "integer-array" => "integer",
        _ => return scalar(kind, node, symbols),
    };
    let mut items = Vec::new();
    let mut keys = BTreeSet::new();
    for child in node.children().filter(|c| c.is_element()) {
        if child.tag_name().name() != "item" {
            return Err("Expected item in array or plural".into());
        }
        let key = if kind == "plurals" {
            match child.attribute("quantity") {
                Some("other") => 0x01000004,
                Some("zero") => 0x01000005,
                Some("one") => 0x01000006,
                Some("two") => 0x01000007,
                Some("few") => 0x01000008,
                Some("many") => 0x01000009,
                _ => return Err("Invalid plural quantity".into()),
            }
        } else {
            0x01000000 + u32::try_from(items.len())?
        };
        if !keys.insert(key) {
            return Err("Duplicate bag key".into());
        }
        items.push(Item {
            key,
            value: scalar(ty, child, symbols)?,
        });
    }
    if kind == "plurals" && !keys.contains(&0x01000004) {
        return Err("Plural needs an other item".into());
    }
    items.sort_by_key(|item| item.key);
    Ok(Value::Bag { parent: 0, items })
}
fn key<'a>(node: Node<'a, '_>) -> Result<(&'a str, &'a str)> {
    let ty = match node.tag_name().name() {
        "string-array" | "integer-array" => "array",
        s @ ("attr" | "string" | "color" | "bool" | "integer" | "fraction" | "dimen"
        | "plurals" | "style") => s,
        tag => return Err(format!("Unsupported resource tag {tag}").into()),
    };
    let name = node.attribute("name").ok_or("Resource name required")?;
    res::ResourceName::try_new(name)?;
    Ok((ty, name))
}
fn allocate(pkg: &mut Package, ty: &str) -> Result<u32> {
    let id = match pkg.type_names.iter().position(|s| s == ty) {
        Some(i) => u8::try_from(i + 1)?,
        None => {
            pkg.type_names.push(ty.into());
            let id = pkg.type_names.len().try_into()?;
            pkg.types.push(Spec {
                id,
                masks: vec![],
                configurations: vec![],
            });
            id
        }
    };
    let spec = pkg
        .types
        .iter_mut()
        .find(|s| s.id == id)
        .ok_or("Missing type spec")?;
    let slot = u16::try_from(spec.masks.len())?;
    spec.masks.push(0);
    Ok(res::ResourceId::new(pkg.id, id, slot).0)
}
fn files(folder: &Path) -> Result<Vec<std::path::PathBuf>> {
    let mut paths = folder
        .read_dir()?
        .map(|e| e.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}
pub(super) fn apply(
    root: &Path,
    table: &mut Table,
    linker: &super::super::link::Linker,
) -> Result<()> {
    let base = root.join("res");
    if !base.try_exists()? {
        return Ok(());
    }
    let mut inputs = vec![];
    let mut budget = Budget(32 * 1024 * 1024);
    for dir in files(&base)? {
        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid values directory")?;
        if name.starts_with('.')
            || (root.join(".pulseapk").is_dir() && name != "values" && !name.starts_with("values-"))
        {
            continue;
        }
        let (q, mask) = qualifiers(name)?;
        for path in files(&dir)? {
            if path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "xml") {
                return Err("Expected values XML".into());
            }
            budget.take(fs::metadata(&path)?.len().try_into()?)?;
            inputs.push((q.clone(), mask, fs::read_to_string(path)?));
        }
    }
    if inputs.is_empty() {
        return Ok(());
    }
    let [pkg] = table.packages.as_mut_slice() else {
        return Err("XML overrides require one package".into());
    };
    if pkg.type_id_offset != 0 {
        return Err("Use resources.json for split resource edits".into());
    }
    let mut symbols = linker.framework_symbols();
    for spec in &pkg.types {
        let ty = pkg
            .type_names
            .get(usize::from(spec.id).wrapping_sub(1))
            .ok_or("Missing type name")?;
        for entry in spec.configurations.iter().flat_map(|c| &c.entries) {
            let id = res::ResourceId::new(pkg.id, spec.id, entry.slot).0;
            let name = format!("{ty}/{}", entry.name);
            if symbols.insert(name, id).is_some_and(|prev| prev != id) {
                return Err("Ambiguous XML resource name".into());
            }
        }
    }
    let mut docs = vec![];
    for (q, mask, src) in &inputs {
        let doc = Document::parse(src)?;
        if !doc.root_element().has_tag_name("resources") {
            return Err("Expected <resources>".into());
        }
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            let (ty, name) = key(node)?;
            if ty == "attr" {
                if !normalized(q).is_empty() {
                    return Err("Declare attributes in default values".into());
                }
                for child in node.children().filter(|n| n.is_element()) {
                    let name = child.attribute("name").ok_or("Missing attribute symbol")?;
                    res::ResourceName::try_new(name)?;
                    if let std::collections::btree_map::Entry::Vacant(e) =
                        symbols.entry(format!("id/{name}"))
                    {
                        let id = res::ResourceId(allocate(pkg, "id")?);
                        e.insert(id.0);
                        let spec = pkg
                            .types
                            .iter_mut()
                            .find(|s| s.id == id.type_id())
                            .ok_or("Missing ID spec")?;
                        let pos = spec
                            .configurations
                            .iter()
                            .position(|c| normalized(&c.qualifiers).is_empty())
                            .unwrap_or_else(|| {
                                spec.configurations.push(Config {
                                    qualifiers: q.clone(),
                                    entries: vec![],
                                });
                                spec.configurations.len() - 1
                            });
                        spec.configurations[pos].entries.push(Entry {
                            slot: id.0 as u16,
                            name: name.into(),
                            flags: 0,
                            value: Value::Boolean(false),
                        });
                    }
                }
            }
            if let std::collections::btree_map::Entry::Vacant(e) =
                symbols.entry(format!("{ty}/{name}"))
            {
                e.insert(allocate(pkg, ty)?);
            }
        }
        docs.push((q, *mask, doc));
    }
    let mut seen = BTreeSet::new();
    for (q, mask, doc) in docs {
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            let (ty, name) = key(node)?;
            let id = res::ResourceId(symbols[&format!("{ty}/{name}")]);
            if !seen.insert((id, normalized(q))) {
                return Err(format!("Duplicate resource {ty}/{name}").into());
            }
            let spec = pkg
                .types
                .iter_mut()
                .find(|s| s.id == id.type_id())
                .ok_or("Unknown resource type")?;
            let slot = id.0 as u16;
            *spec
                .masks
                .get_mut(slot as usize)
                .ok_or("Bad resource slot")? |= mask;
            let pos = match spec
                .configurations
                .iter()
                .position(|c| normalized(&c.qualifiers) == normalized(q))
            {
                Some(i) => i,
                None => {
                    spec.configurations.push(Config {
                        qualifiers: q.clone(),
                        entries: vec![],
                    });
                    spec.configurations.len() - 1
                }
            };
            let entries = &mut spec.configurations[pos].entries;
            let value = value(node, &symbols)?;
            match entries.binary_search_by_key(&slot, |e| e.slot) {
                Ok(i) => entries[i].value = value,
                Err(i) => entries.insert(
                    i,
                    Entry {
                        slot,
                        name: name.into(),
                        flags: 0,
                        value,
                    },
                ),
            }
        }
    }
    Ok(())
}

// Move plain default strings to XML. Keep a slot marker so missing declarations
// cannot silently change IDs, turn into empty strings, or delete translations.
pub(super) fn export(root: &Path, model: &mut Table) -> Result<()> {
    let [pkg] = model.packages.as_mut_slice() else {
        return Ok(());
    };
    if pkg.type_id_offset != 0 {
        return Ok(());
    }
    for spec in &pkg.types {
        let mut names = BTreeMap::new();
        for e in spec.configurations.iter().flat_map(|c| &c.entries) {
            if names
                .insert(&e.name, e.slot)
                .is_some_and(|prev| prev != e.slot)
            {
                return Ok(());
            }
        }
    }
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n");
    let mut count = 0;
    for spec in &mut pkg.types {
        if pkg.type_names[spec.id as usize - 1] != "string" {
            continue;
        }
        for config in &mut spec.configurations {
            if !normalized(&config.qualifiers).is_empty() {
                continue;
            }
            for entry in &mut config.entries {
                let Value::Text(Text::Plain(text)) = &entry.value else {
                    continue;
                };
                if text.trim_start().starts_with(['@', '?'])
                    || text.contains(|c: char| {
                        c.is_control() && !matches!(c, '\n' | '\t')
                            || matches!(c, '\u{fffe}' | '\u{ffff}')
                    })
                    || res::ResourceName::try_new(entry.name.as_str()).is_err()
                {
                    continue;
                }
                let escaped = text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                xml.push_str(&format!(
                    "    <string name=\"{}\">{escaped}</string>\n",
                    entry.name
                ));
                entry.value = Value::XmlString;
                count += 1;
            }
        }
    }
    if count > 0 {
        xml.push_str("</resources>\n");
        let folder = root.join("res/values");
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("strings.xml"), xml)?;
    }
    Ok(())
}

// An attr is an Android map with a format mask followed by symbol ID/value pairs.
fn attribute(node: Node<'_, '_>, symbols: &Symbols) -> Result<Value> {
    let mut mask = 0u32;
    if let Some(formats) = node.attribute("format") {
        for format in formats.split('|') {
            mask |= match format.trim() {
                "reference" => 1,
                "string" => 2,
                "integer" => 4,
                "boolean" => 8,
                "color" => 16,
                "float" => 32,
                "dimension" => 64,
                "fraction" => 128,
                "enum" => 65536,
                "flags" => 131072,
                _ => return Err(format!("Unknown attribute format {format}").into()),
            };
        }
    }
    let mut members = BTreeMap::new();
    for child in node.children().filter(|n| n.is_element()) {
        mask |= match child.tag_name().name() {
            "enum" => 65536,
            "flag" => 131072,
            _ => return Err("Expected enum or flag".into()),
        };
        let key = reference(
            &format!(
                "id/{}",
                child.attribute("name").ok_or("Missing attribute symbol")?
            ),
            symbols,
        )?;
        let s = child.attribute("value").ok_or("Missing symbol value")?;
        let value = if let Some(hex) = s.strip_prefix("0x") {
            Value::Hex(u32::from_str_radix(hex, 16)?)
        } else {
            Value::Integer(s.parse()?)
        };
        if members.insert(key, value).is_some() {
            return Err("Duplicate attribute symbol".into());
        }
    }
    if mask == 0 || mask & 0x30000 == 0x30000 {
        return Err("Invalid attribute format".into());
    }
    let mut items = vec![Item {
        key: 0x01000000,
        value: Value::Integer(mask as i32),
    }];
    items.extend(members.into_iter().map(|(key, value)| Item { key, value }));
    Ok(Value::Bag { parent: 0, items })
}
