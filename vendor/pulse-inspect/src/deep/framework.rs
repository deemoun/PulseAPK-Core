//! Framework-specific views implemented on top of navigable documents.
use super::*;
use std::collections::BTreeMap;
/// Files grouped by Flutter package and locale.
#[derive(Default, Serialize)]
pub struct FlutterTree {
    /// Package to relative asset paths.
    pub packages: BTreeMap<String, Vec<String>>,
    /// Loose assets grouped by extension.
    pub assets: BTreeMap<String, Vec<String>>,
    /// Locale labels mapped to discoverable ARB/JSON paths.
    pub locales: BTreeMap<String, Vec<String>>,
}
impl Session<'_> {
    /// Discover loose assets and localization files, without assuming compiled translations are recoverable.
    pub fn flutter_tree(&self) -> FlutterTree {
        let mut tree = FlutterTree::default();
        for e in self.entries() {
            let Some(tail) = e.path.strip_prefix("assets/flutter_assets/") else {
                continue;
            };
            if let Some((pkg, _)) = tail
                .strip_prefix("packages/")
                .and_then(|s| s.split_once('/'))
            {
                tree.packages
                    .entry(pkg.into())
                    .or_default()
                    .push(e.path.clone());
            }
            let (name, ext) = tail
                .rsplit('/')
                .next()
                .unwrap_or("")
                .rsplit_once('.')
                .unwrap_or(("", "other"));
            tree.assets
                .entry(ext.into())
                .or_default()
                .push(e.path.clone());
            if ext == "arb"
                || ext == "json"
                    && tail
                        .split('/')
                        .any(|k| matches!(k, "translations" | "i18n" | "l10n" | "locales" | "lang"))
            {
                tree.locales
                    .entry(name.strip_prefix("app_").unwrap_or(name).into())
                    .or_default()
                    .push(e.path.clone());
            }
        }
        tree
    }
    /// Read a flat translation table, dropping ARB metadata.
    pub fn translations(&self, path: &str) -> Result<BTreeMap<String, String>> {
        let b = self.payload(path)?;
        let data: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
        Ok(data
            .as_object()
            .ok_or("expected translation map")?
            .iter()
            .filter(|(k, _)| !k.starts_with('@'))
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.into())))
            .collect())
    }
    /// Read the byte range of a Kernel library or Metro module at a document row.
    pub fn unit_bytes(&self, path: &str, row: usize) -> Result<Vec<u8>> {
        let d = self.open(path)?;
        let r = d
            .items
            .get(row)
            .filter(|i| matches!(i.kind, "kernel_library" | "metro" | "function"))
            .ok_or("not a code unit")?;
        let pos = |k: &str| {
            r.fields[k]
                .as_u64()
                .ok_or("missing range")
                .map(|v| v as usize)
        };
        Ok(slice(&self.payload(path)?, pos("offset")?, pos("bytes")?)?.to_vec())
    }
    /// Resolve a Metro module ID to its code and optional source-map position.
    pub fn module(
        &self,
        path: &str,
        id: &str,
        map: Option<&str>,
    ) -> Result<(String, Option<SourcePosition>)> {
        let doc = self.open(path)?;
        let i = doc
            .items
            .iter()
            .position(|r| r.kind == "metro" && r.name == id)
            .ok_or("missing module")?;
        let code = String::from_utf8(self.unit_bytes(path, i)?).map_err(|e| e.to_string())?;
        let location = if let Some(map) = map {
            let b = self.payload(path)?;
            let prefix = utf(slice(
                &b,
                0,
                doc.items[i].fields["offset"].as_u64().ok_or("offset")? as usize,
            )?)?;
            let line = prefix.bytes().filter(|b| *b == 10).count();
            let column = prefix
                .rsplit('\n')
                .next()
                .unwrap_or("")
                .encode_utf16()
                .count();
            self.source_position(map, line as u32, column as u32)?
        } else {
            None
        };
        Ok((code, location))
    }
    /// Resolve common Hermes operations to register-level pseudocode, retaining unhandled opcodes.
    #[cfg(feature = "react")]
    pub fn readable(&self, path: &str, function: usize) -> Result<Document> {
        js::readable(&self.payload(path)?, path, function)
    }
}
impl Document {
    /// Namespaces to class rows and associated method/field rows.
    pub fn namespaces(&self) -> BTreeMap<&str, BTreeMap<usize, Vec<usize>>> {
        let mut classes = BTreeMap::new();
        let mut groups = BTreeMap::<_, BTreeMap<usize, Vec<usize>>>::new();
        for (i, r) in self.items.iter().enumerate() {
            if r.kind == "class"
                && let Some(id) = r.fields["index"].as_u64()
            {
                let ns = r.fields["namespace"].as_str().unwrap_or("");
                classes.insert(id, (ns, i));
                groups.entry(ns).or_default().entry(i).or_default();
            }
        }
        for (i, r) in self.items.iter().enumerate() {
            if matches!(r.kind, "field" | "method")
                && let Some((ns, owner)) =
                    r.fields["class"].as_u64().and_then(|id| classes.get(&id))
            {
                groups
                    .entry(ns)
                    .or_default()
                    .entry(*owner)
                    .or_default()
                    .push(i)
            }
        }
        groups
    }
}
