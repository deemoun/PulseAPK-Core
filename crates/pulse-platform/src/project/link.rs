// Compile resource-bearing attributes using their declared Android formats.
// Namespaces are matched by URI. Prefixes are local to the XML document.
use super::{File, Read, Result, ZipArchive};
use apk::{
    res::{self, EntryValue, ResourceId, ResourceRef, ResourceTable, Value},
    xml::{ANDROID_NAMESPACE, Document, Element},
};
use std::{collections::BTreeMap, path::Path};

const AUTO: &str = "http://schemas.android.com/apk/res-auto";
const PREFIX: &str = "http://schemas.android.com/apk/res/";
const STRING: u32 = 2;
const INTEGER: u32 = 4;
const BOOLEAN: u32 = 8;
const COLOR: u32 = 16;
const FLOAT: u32 = 32;
const DIMENSION: u32 = 64;
const FRACTION: u32 = 128;
const ENUM: u32 = 1 << 16;
const FLAGS: u32 = 1 << 17;

#[derive(Default)]
struct Definition {
    formats: u32,
    symbols: BTreeMap<String, u32>,
}
impl Definition {
    fn parse(&self, s: &str) -> Result<Value> {
        let v = s.trim();
        if v == "@null" {
            return Ok(Value::Null);
        }
        if v == "@empty" {
            return Ok(Value::Empty);
        }
        if let Some(body) = v.strip_prefix('?') {
            let key = if body.starts_with("0x") || body.contains('/') {
                body.to_owned()
            } else if let Some(key) = body.strip_prefix("android:") {
                format!("android:attr/{key}")
            } else {
                format!("attr/{body}")
            };
            return Ok(Value::Attribute(format!("@{key}").parse()?));
        }
        if v.starts_with('@') {
            return Ok(Value::Reference(v.parse()?));
        }
        let has = |mask| self.formats & mask != 0;
        if has(FLAGS)
            && let Some(bits) = v.split('|').try_fold(0, |bits, n| {
                self.symbols.get(n.trim()).map(|val| bits | val)
            })
        {
            return Ok(Value::Hex(bits));
        }
        if has(ENUM)
            && let Some(n) = self.symbols.get(v)
        {
            return Ok(Value::Int(*n as i32));
        }
        if has(BOOLEAN)
            && let Ok(b) = v.to_ascii_lowercase().parse()
        {
            return Ok(Value::Bool(b));
        }
        if has(COLOR)
            && let Ok(c) = v.parse()
        {
            return Ok(Value::Color(c));
        }
        if has(DIMENSION)
            && let Ok(d) = v.parse()
        {
            return Ok(Value::Dimension(d));
        }
        if has(FRACTION)
            && let Ok(f) = v.parse()
        {
            return Ok(Value::Fraction(f));
        }
        if has(INTEGER | FLAGS | ENUM) {
            if let Some(n) = v
                .strip_prefix("0x")
                .and_then(|x| u32::from_str_radix(x, 16).ok())
            {
                return Ok(Value::Hex(n));
            }
            if let Ok(n) = v.parse() {
                return Ok(if has(FLAGS) {
                    Value::Hex(n as u32)
                } else {
                    Value::Int(n)
                });
            }
        }
        if has(FLOAT)
            && let Ok(f) = v.parse::<f32>()
            && f.is_finite()
        {
            return Ok(Value::Float(f));
        }
        if has(STRING) {
            return Ok(Value::String(s.strip_prefix('\\').unwrap_or(s).into()));
        }
        Err(format!(
            "Invalid attribute value {s:?} for format {:#x}",
            self.formats
        )
        .into())
    }
}

#[derive(Default)]
pub(super) struct Linker {
    ids: BTreeMap<String, ResourceId>,
    definitions: BTreeMap<ResourceId, Definition>,
    packages: BTreeMap<String, u8>,
}
impl Linker {
    pub(super) fn new() -> Result<Self> {
        let mut this = Self::default();

        if let Some(path) = std::env::var_os("PULSE_FRAMEWORK_APK") {
            this.framework(Path::new(&path))?;
        }
        Ok(this)
    }
    pub(super) fn app(&mut self, table: &ResourceTable<'_>) -> Result<()> {
        self.add(table, false)
    }
    pub(super) fn framework_symbols(&self) -> BTreeMap<String, u32> {
        self.ids
            .iter()
            .filter(|(_, id)| id.package() == 1)
            .map(|(key, id)| (key.clone(), id.0))
            .collect()
    }
    fn framework(&mut self, path: &Path) -> Result<()> {
        let mut zip = ZipArchive::new(File::open(path)?)?;
        let mut bytes = vec![];
        let limit = 128 * 1024 * 1024;
        zip.by_name("resources.arsc")?
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err("Framework table exceeds size limit".into());
        }
        self.add(&ResourceTable::parse(&bytes)?, true)
    }
    fn add(&mut self, t: &ResourceTable<'_>, framework: bool) -> Result<()> {
        if framework
            && !t
                .packages()
                .iter()
                .any(|p| p.id() == 1 && p.name() == "android")
        {
            return Err("Expected Android framework package 0x01".into());
        }
        for package in t.packages() {
            if (package.id() == 1) == framework {
                self.packages.insert(package.name().into(), package.id());
            }
        }
        for r in t.resources() {
            let id = r.id();
            if (id.package() == 1) != framework {
                continue;
            }
            let prefix = if framework { "android:" } else { "" };
            let ty = r.type_name();
            let name = r.name();
            self.ids.insert(format!("{prefix}{ty}/{name}"), id);
            if framework && ty == "^attr-private" {
                self.ids.entry(format!("android:attr/{name}")).or_insert(id);
            }
            if ty != "attr" && ty != "^attr-private" {
                continue;
            }
            let Some(EntryValue::Bag(bag)) = r.default_value() else {
                continue;
            };
            let mut def = Definition::default();
            for (k, v) in bag.items() {
                let Some(n) = v.as_int() else { continue };
                if k.0 == 0x01000000 {
                    def.formats = n as u32
                } else if let Some(symbol) = t.get(k) {
                    def.symbols.insert(symbol.name().into_owned(), n as u32);
                }
            }
            self.definitions.insert(id, def);
        }
        Ok(())
    }
    fn resolve(&self, r: &ResourceRef) -> Result<ResourceId> {
        if let ResourceRef::Id(id) = r {
            return Ok(*id);
        }
        let key = r.to_string();
        self.ids
            .get(&key[1..])
            .copied()
            .or_else(|| res::resolve(r, &()))
            .ok_or_else(|| format!("Unresolved reference {key}").into())
    }
    fn bind(&self, root: &mut Element) -> Result<()> {
        let mut pending = vec![root];
        while let Some(el) = pending.pop() {
            for a in &mut el.attributes {
                if a.name.namespace.is_none()
                    && let Value::String(text) = &a.value
                {
                    if a.name.name == "layout" && text.starts_with(['@', '?']) {
                        a.value = Definition::default().parse(text)?;
                    } else if el.name == "manifest"
                        && matches!(
                            a.name.name.as_str(),
                            "platformBuildVersionCode" | "platformBuildVersionName"
                        )
                        && let Ok(n) = text.parse::<i32>()
                    {
                        a.value = Value::Int(n);
                    }
                }
                let ns = a.name.namespace.as_deref().unwrap_or("");
                if ns == AUTO || ns.starts_with(PREFIX) && ns != ANDROID_NAMESPACE {
                    let package = ns.strip_prefix(PREFIX);
                    let key = format!("attr/{}", a.name.name);
                    let id = self
                        .ids
                        .get(&key)
                        .copied()
                        .filter(|id| {
                            package.is_none_or(|pkg| self.packages.get(pkg) == Some(&id.package()))
                        })
                        .ok_or_else(|| format!("Unresolved attribute {} in {ns}", a.name.name))?;
                    let def = self
                        .definitions
                        .get(&id)
                        .ok_or_else(|| format!("Missing definition for {key}"))?;
                    a.name.id = Some(id);
                    if let Value::String(text) = &a.value {
                        a.value = def.parse(text).map_err(|e| format!("{key}: {e}"))?;
                    }
                }
                if let Value::Reference(r) | Value::Attribute(r) = &mut a.value {
                    *r = ResourceRef::Id(self.resolve(r)?);
                }
            }
            pending.extend(el.elements_mut());
        }
        Ok(())
    }
    // The built-in XML reader rejects private or newer framework attributes.
    // Temporarily give only those names an unqualified placeholder, then restore
    // their URI, numeric resource ID and typed value from the supplied framework.
    fn parse_extended(&self, source: &str) -> Result<Document> {
        let xml = roxmltree::Document::parse(source)?;
        let mut replacements = Vec::new();
        let mut names = BTreeMap::new();
        for a in xml.descendants().flat_map(|n| n.attributes()) {
            if a.namespace() != Some(ANDROID_NAMESPACE)
                || apk::android::find_attr(a.name()).is_some()
            {
                continue;
            }
            let id = *self
                .ids
                .get(&format!("android:attr/{}", a.name()))
                .ok_or_else(|| format!("Unknown android:{} in the selected framework", a.name()))?;
            let placeholder = format!("_pulse_android_{}", names.len());
            if source.contains(&placeholder) {
                return Err("Reserved placeholder in XML".into());
            }
            names.insert(placeholder.clone(), (a.name(), id));
            replacements.push((a.range_qname(), placeholder));
        }
        let mut rewritten = source.to_owned();
        for (range, key) in replacements.into_iter().rev() {
            rewritten.replace_range(range, &key)
        }
        let mut doc = Document::parse(&rewritten)?;
        let mut pending = vec![&mut doc.root];
        while let Some(el) = pending.pop() {
            for attr in &mut el.attributes {
                if let Some(&(name, id)) = names.get(&attr.name.name) {
                    let def = self
                        .definitions
                        .get(&id)
                        .ok_or("Missing framework format")?;
                    attr.name.name = name.into();
                    attr.name.namespace = Some(ANDROID_NAMESPACE.into());
                    attr.name.id = Some(id);
                    attr.value =
                        def.parse(attr.value.as_str().ok_or("Expected framework value")?)?;
                }
            }
            pending.extend(el.elements_mut());
        }
        Ok(doc)
    }
    pub(super) fn compile(&self, source: &str) -> Result<Vec<u8>> {
        let mut doc = match Document::parse(source) {
            Ok(doc) => doc,
            Err(apk::xml::XmlError::UnknownAttribute { .. }) => self.parse_extended(source)?,
            Err(e) => return Err(e.into()),
        };
        self.bind(&mut doc.root)?;
        Ok(doc.encode(&())?)
    }
}

pub(super) fn decode(data: &[u8]) -> Result<String> {
    let mut doc = Document::decode(data)?;
    let mut pending = vec![&mut doc.root];
    while let Some(el) = pending.pop() {
        for a in &mut el.attributes {
            let ns = a.name.namespace.as_deref().unwrap_or("");
            if (ns == AUTO || ns.starts_with(PREFIX) && ns != ANDROID_NAMESPACE)
                && let Value::String(s) = &mut a.value
                && s.trim_start().starts_with(['@', '?', '\\'])
            {
                s.insert(0, '\\');
            }
        }
        pending.extend(el.elements_mut());
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_framework_attribute() -> Result<()> {
        let mut l = Linker::default();
        let id = ResourceId(0x0101fffe);
        l.ids.insert("android:attr/pulseTestPrivate".into(), id);
        l.definitions.insert(
            id,
            Definition {
                formats: BOOLEAN,
                ..Default::default()
            },
        );
        let xml = r#"<View xmlns:x="http://schemas.android.com/apk/res/android" x:pulseTestPrivate="true" />"#;
        let output = Document::decode(&l.compile(xml)?)?;
        assert_eq!(output.root.attributes[0].name.id, Some(id));
        assert_eq!(output.root.attributes[0].value, Value::Bool(true));
        assert!(Linker::default().compile(xml).is_err());
        Ok(())
    }
    #[test]
    fn literal_and_typed_values() -> Result<()> {
        let d = Definition {
            formats: STRING | BOOLEAN | INTEGER,
            ..Default::default()
        };
        assert_eq!(d.parse("\\@")?, Value::String("@".into()));
        assert_eq!(d.parse("false")?, Value::Bool(false));
        assert_eq!(d.parse("-34")?, Value::Int(-34));
        assert!(matches!(
            d.parse("?android:textColorPrimary")?,
            Value::Attribute(_)
        ));
        Ok(())
    }
}
