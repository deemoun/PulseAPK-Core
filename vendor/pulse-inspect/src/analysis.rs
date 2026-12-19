use crate::{Category, Entry, Error, Explorer, NativeLibrary, Report, Totals};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Disjoint payload groups. Engine attribution is based on conventional file names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeGroup {
    /// Recognized runtime libraries.
    Engine,
    /// DEX, Dart payloads, managed assemblies and recognized bundles.
    Code,
    /// Other shared objects.
    Native,
    /// Android resources.
    Resources,
    /// Remaining asset files.
    Assets,
    /// Manifest, metadata and other entries.
    Other,
}
pub(crate) fn sizes(entries: &[Entry], x: &Explorer) -> Result<BTreeMap<SizeGroup, Totals>, Error> {
    let mut totals = BTreeMap::<SizeGroup, Totals>::new();
    for e in entries {
        let group = match e.category {
            Category::Dex => SizeGroup::Code,
            _ if x.dart_payloads.contains_key(&e.path)
                || x.assemblies.binary_search(&e.path).is_ok()
                || x.bundles.get(&e.path).is_some_and(|s| s != "Unknown") =>
            {
                SizeGroup::Code
            }
            Category::Native => match e.path.rsplit('/').next().unwrap_or_default() {
                "libflutter.so"
                | "libunity.so"
                | "libil2cpp.so"
                | "libhermes.so"
                | "libreactnative.so"
                | "libreactnativejni.so"
                | "libUE4.so"
                | "libUnreal.so"
                | "libgodot_android.so"
                | "libgodot.so"
                | "libmonobdwgc-2.0.so"
                | "libmonosgen-2.0.so"
                | "libmono.so"
                | "libcocos2dcpp.so"
                | "libNativeScript.so" => SizeGroup::Engine,
                _ => SizeGroup::Native,
            },
            Category::Resources => SizeGroup::Resources,
            Category::Assets => SizeGroup::Assets,
            _ => SizeGroup::Other,
        };
        totals.entry(group).or_default().add(e)?;
    }
    Ok(totals)
}

/// One DT_NEEDED edge, with indices into Report.native.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dependency {
    /// Requesting library index.
    pub from: usize,
    /// Requested file or SONAME.
    pub needed: String,
    /// Unique same-ABI candidate, if present.
    pub to: Option<usize>,
    /// Multiple candidates in this ABI.
    pub ambiguous: bool,
}
pub(crate) fn graph(libs: &[NativeLibrary]) -> Vec<Dependency> {
    let mut index = BTreeMap::new();
    for (i, n) in libs.iter().enumerate() {
        for name in
            std::iter::once(n.name.as_str()).chain(n.elf().and_then(|v| v.soname.as_deref()))
        {
            index
                .entry((n.abi.as_str(), name))
                .and_modify(|v| {
                    if *v != Some(i) {
                        *v = None
                    }
                })
                .or_insert(Some(i));
        }
    }
    let mut edges = vec![];
    for (from, n) in libs.iter().enumerate() {
        if let Some(elf) = n.elf() {
            for needed in &elf.needed {
                let target = index.get(&(n.abi.as_str(), needed.as_str()));
                edges.push(Dependency {
                    from,
                    needed: needed.clone(),
                    to: target.copied().flatten(),
                    ambiguous: matches!(target, Some(None)),
                });
            }
        }
    }
    edges
}

/// Differences in framework, version, SDK and native inventories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comparison {
    /// Old package.
    pub before: String,
    /// New package.
    pub after: String,
    /// Signed whole-file byte difference.
    pub byte_delta: i128,
    /// Labels unique to the second report.
    pub added: BTreeSet<String>,
    /// Labels unique to the first report.
    pub removed: BTreeSet<String>,
    /// Same path but different ELF SHA-256.
    pub changed_libraries: Vec<String>,
    /// Same path but no comparable ELF hash.
    pub unverified_libraries: Vec<String>,
}
impl Report {
    fn labels(&self) -> BTreeSet<String> {
        self.detections
            .iter()
            .map(|d| format!("Framework: {}", d.technology))
            .chain(self.explorer.sdks.keys().map(|n| format!("SDK: {n}")))
            .chain(
                self.components
                    .iter()
                    .map(|v| format!("Version: {} {}", v.component, v.version)),
            )
            .chain(self.native.iter().map(|n| format!("Library: {}", n.path)))
            .collect()
    }
    /// Compare this report against a newer one. No package equality requirement.
    pub fn compare(&self, new: &Self) -> Comparison {
        let a = self.labels();
        let b = new.labels();
        let mut changed_libraries = vec![];
        let mut unverified_libraries = vec![];
        for n in &new.native {
            if let Ok(i) = self.native.binary_search_by(|v| v.path.cmp(&n.path)) {
                match (self.native[i].elf(), n.elf()) {
                    (Some(x), Some(y)) => {
                        if x.sha256 != y.sha256 {
                            changed_libraries.push(n.path.clone());
                        }
                    }
                    _ => unverified_libraries.push(n.path.clone()),
                }
            }
        }
        Comparison {
            before: self.manifest.package.clone(),
            after: new.manifest.package.clone(),
            byte_delta: i128::from(new.apk_bytes) - i128::from(self.apk_bytes),
            added: b.difference(&a).cloned().collect(),
            removed: a.difference(&b).cloned().collect(),
            changed_libraries,
            unverified_libraries,
        }
    }
}

/// Comparison of two packaged variants of the same library.
#[derive(Debug, Serialize)]
pub struct AbiDelta<'a> {
    /// Right minus left, uncompressed.
    pub byte_delta: i64,
    /// Unique to the left ABI.
    pub left_only: Vec<&'a str>,
    /// Unique to the right ABI.
    pub right_only: Vec<&'a str>,
    /// True if a symbol budget truncated either side.
    pub partial: bool,
}
impl Report {
    /// Compare dynamic exports across two ABI directories. Requires parsed libraries.
    pub fn compare_abi(&self, name: &str, left: &str, right: &str) -> Option<AbiDelta<'_>> {
        let find = |abi: &str| self.native.iter().find(|n| n.abi == abi && n.name == name);
        let (a, b) = (find(left)?, find(right)?);
        let (x, y) = (a.elf()?, b.elf()?);
        Some(AbiDelta {
            byte_delta: b.unpacked as i64 - a.unpacked as i64,
            left_only: x
                .exports
                .difference(&y.exports)
                .map(String::as_str)
                .collect(),
            right_only: y
                .exports
                .difference(&x.exports)
                .map(String::as_str)
                .collect(),
            partial: x.symbols_truncated || y.symbols_truncated,
        })
    }
    /// Graphviz DOT for one ABI. Unresolved dependencies appear as dashed boxes.
    pub fn native_dot(&self, abi: &str) -> String {
        use std::fmt::Write;
        let mut out = String::from("digraph libraries {\n");
        for (i, lib) in self.native.iter().enumerate().filter(|(_, v)| v.abi == abi) {
            writeln!(out, "  n{i} [label={}];", serde_json::json!(lib.name)).unwrap();
        }
        for (i, edge) in self
            .graph
            .iter()
            .enumerate()
            .filter(|(_, e)| self.native.get(e.from).is_some_and(|n| n.abi == abi))
        {
            if let Some(to) = edge.to {
                writeln!(out, "  n{} -> n{to};", edge.from).unwrap();
            } else {
                writeln!(
                    out,
                    "  x{i} [label={},shape=box,style=dashed];\n  n{} -> x{i};",
                    serde_json::json!(edge.needed),
                    edge.from
                )
                .unwrap();
            }
        }
        out.push_str("}\n");
        out
    }
}
