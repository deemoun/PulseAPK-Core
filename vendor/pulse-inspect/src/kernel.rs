//! Dart Kernel 54/60/69/74/75/77/82 component index, canonical names and library dependencies.
//! Layout reference <https://github.com/dart-lang/sdk/blob/2.13.0/pkg/kernel/binary.md>
use crate::{InspectError, InspectResult};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
fn bad() -> InspectError {
    InspectError::Invalid("malformed Kernel 54/60/69/74/75/77/82 index".into())
}
fn be(b: &[u8], i: usize) -> InspectResult<usize> {
    Ok(u32::from_be_bytes(
        b.get(i..i.checked_add(4).ok_or_else(bad)?)
            .ok_or_else(bad)?
            .try_into()
            .unwrap(),
    ) as usize)
}
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn uint(&mut self) -> InspectResult<usize> {
        let x = *self.0.first().ok_or_else(bad)? as usize;
        let (value, n) = match x {
            0..128 => (x, 1),
            128..192 => (
                ((x & 63) << 8) | *self.0.get(1).ok_or_else(bad)? as usize,
                2,
            ),
            _ => (be(self.0, 0)? & 0x3fff_ffff, 4),
        };
        self.0 = &self.0[n..];
        Ok(value)
    }
    fn count(&mut self) -> InspectResult<usize> {
        let n = self.uint()?;
        if n > 500000 || n > self.0.len() {
            return Err(InspectError::Limit);
        }
        Ok(n)
    }
}
/// A named declaration with byte offset when present in a fixed-width index.
#[derive(Debug, Serialize)]
pub struct Declaration {
    /// Owning library URI.
    pub library: String,
    /// Class name, when known.
    pub class: Option<String>,
    /// Declaration name.
    pub name: String,
    /// Class, method, getter, setter, constructor or factory.
    pub kind: String,
    /// Offset within the kernel member.
    pub offset: Option<usize>,
}
/// Names are serialized canonical names. Synthetic accessors can also describe properties.
#[derive(Default, Debug, Serialize)]
pub struct Kernel {
    /// Library URI to file offset.
    pub libraries: BTreeMap<String, usize>,
    /// Imports and exports between libraries.
    pub dependencies: BTreeMap<String, BTreeSet<String>>,
    /// Libraries with annotation or combinator data that prevented complete import decoding.
    pub partial: BTreeSet<String>,
    /// Canonical declarations.
    pub declarations: Vec<Declaration>,
}
fn offsets(b: &[u8], end: usize, start: usize) -> InspectResult<(usize, Vec<usize>)> {
    let count = be(b, end.checked_sub(4).ok_or_else(bad)?)?;
    if count > 250000 {
        return Err(InspectError::Limit);
    }
    let p = end
        .checked_sub((count + 2) * 4)
        .filter(|&v| v >= start)
        .ok_or_else(bad)?;
    let list = (0..count)
        .map(|j| be(b, p + j * 4))
        .collect::<InspectResult<Vec<_>>>()?;
    if list.iter().any(|&v| v < start || v >= p) || list.windows(2).any(|w| w[0] >= w[1]) {
        return Err(bad());
    }
    Ok((p, list))
}
impl Kernel {
    /// Parse a 54/60/69/74/75/77/82 component. Other revisions retain the legacy library span viewer.
    pub fn parse(b: &[u8]) -> InspectResult<Self> {
        Ok(Self::analyze(b)?.kernel)
    }
    /// Decode import modifiers and supported superclass types.
    pub fn analyze(b: &[u8]) -> InspectResult<Analysis> {
        Self::analyze_inner(b, None)
    }
    /// Decode supported v60 class headers. Unsupported expressions are counted as skipped.
    pub fn types(b: &[u8]) -> InspectResult<TypeIndex> {
        if be(b, 4)? != 60 {
            return Err(InspectError::Invalid(
                "type headers require Kernel 60".into(),
            ));
        }
        let mut index = TypeIndex::default();
        Self::analyze_inner(b, Some(&mut index))?;
        Ok(index)
    }
    fn analyze_inner(b: &[u8], mut types: Option<&mut TypeIndex>) -> InspectResult<Analysis> {
        let version = be(b, 4)?;
        let mut links = Vec::new();
        let mut parents = BTreeMap::new();
        let mut unresolved = 0;
        if b.len() < 56
            || be(b, 0)? != 0x90abcdef
            || !matches!(version, 54 | 60 | 69 | 74 | 75 | 77 | 82)
            || be(b, b.len() - 4)? != b.len()
        {
            return Err(InspectError::Invalid(
                "expected single Dart Kernel 54/60/69/74/75/77/82 component".into(),
            ));
        }
        let (index, libs) = offsets(b, b.len() - 4, 18)?;
        let base = index
            .checked_sub(if version >= 69 { 40 } else { 32 })
            .ok_or_else(bad)?;
        let canonical = be(b, base + if version >= 69 { 12 } else { 4 })?;
        let strings = be(b, base + if version >= 69 { 24 } else { 16 })?;
        let mut reader = Reader(b.get(strings..base).ok_or_else(bad)?);
        let mut ends = vec![0];
        for _ in 0..reader.count()? {
            ends.push(reader.uint()?)
        }
        let string = |id: usize| -> InspectResult<&str> {
            let s = reader
                .0
                .get(*ends.get(id).ok_or_else(bad)?..*ends.get(id + 1).ok_or_else(bad)?)
                .ok_or_else(bad)?;
            if s.len() > 4096 {
                return Err(InspectError::Limit);
            }
            std::str::from_utf8(s).map_err(|_| bad())
        };
        let mut data = Reader(b.get(canonical..strings).ok_or_else(bad)?);
        let mut names = vec![(0, "")];
        for _ in 0..data.count()? {
            let parent = data.uint()?;
            if parent >= names.len() {
                return Err(bad());
            }
            names.push((parent, string(data.uint()?)?));
        }
        let get = |i: usize| names.get(i).map(|v| v.1).ok_or_else(bad);
        let mut out = Self::default();
        let mut positions = BTreeMap::new();
        let mut limit = 32usize << 20;
        for (j, &p) in libs.iter().enumerate() {
            let next = be(b, index + (j + 1) * 4)?;
            if next > canonical {
                return Err(bad());
            }
            let mut r = Reader(b.get(p + 1..next).ok_or_else(bad)?);
            r.uint()?;
            r.uint()?;
            let uri = get(r.uint()?)?;
            limit = limit
                .checked_sub(uri.len() + 96)
                .ok_or(InspectError::Limit)?;
            out.libraries.insert(uri.into(), p);
            r.uint()?;
            r.uint()?;
            let imports = out.dependencies.entry(uri.into()).or_default();
            if r.uint()? != 0 || r.uint()? != 0 {
                out.partial.insert(uri.into());
            } else {
                for _ in 0..r.count()? {
                    r.uint()?;
                    let flags = r.uint()?;
                    if flags > 3 {
                        return Err(bad());
                    }
                    if r.uint()? != 0 {
                        out.partial.insert(uri.into());
                        break;
                    }
                    let target = get(r.uint()?)?;
                    limit = limit
                        .checked_sub(target.len() + 64)
                        .ok_or(InspectError::Limit)?;
                    imports.insert(target.into());
                    let prefix = string(r.uint()?)?;
                    limit = limit
                        .checked_sub(uri.len() + target.len() + prefix.len() + 96)
                        .ok_or(InspectError::Limit)?;
                    links.push(LibraryLink {
                        from: uri.into(),
                        to: target.into(),
                        export: flags & 1 != 0,
                        deferred: flags & 2 != 0,
                        prefix: prefix.into(),
                    });
                    for _ in 0..r.count()? {
                        r.uint()?;
                        for _ in 0..r.count()? {
                            r.uint()?;
                        }
                    }
                }
            }
            let (proc_idx, mut methods) = offsets(b, next, p)?;
            let (classes_idx, classes) = offsets(b, proc_idx, p)?;
            for (k, &at) in classes.iter().enumerate() {
                if b.get(at) != Some(&2) {
                    return Err(bad());
                }
                let mut class = Reader(&b[at + 1..]);
                let id = class.uint()?;
                positions.insert(id, at);
                let qualified = |id: usize| -> InspectResult<String> {
                    let &(owner, name) = names.get(id).ok_or_else(bad)?;
                    Ok(format!("{}#{name}", get(owner)?))
                };
                if let Some(out) = types.as_deref_mut() {
                    let end = be(b, classes_idx + (k + 1) * 4)?;
                    let mut header = Reader(b.get(at + 1..end).ok_or_else(bad)?);
                    header.uint()?;
                    match header.type_header() {
                        Ok((params, base, mixin, interfaces)) => {
                            let key = qualified(id)?;
                            let mut charge = |s: String| -> InspectResult<String> {
                                limit =
                                    limit.checked_sub(s.len() + 64).ok_or(InspectError::Limit)?;
                                Ok(s)
                            };
                            let key = charge(key)?;
                            let parameters = params
                                .into_iter()
                                .map(|i| charge(string(i)?.into()))
                                .collect::<InspectResult<_>>()?;
                            let mut resolve = |i| charge(qualified(i)?);
                            let superclass = base.map(&mut resolve).transpose()?;
                            let mixin = mixin.map(&mut resolve).transpose()?;
                            let interfaces = interfaces
                                .into_iter()
                                .map(resolve)
                                .collect::<InspectResult<_>>()?;
                            out.classes.insert(
                                key,
                                ClassHeader {
                                    parameters,
                                    superclass,
                                    mixin,
                                    interfaces,
                                },
                            );
                        }
                        Err(_) => out.skipped += 1,
                    }
                }
                if let Ok(Some(parent)) = class.parent() {
                    let key = qualified(id)?;
                    let base = qualified(parent)?;
                    limit = limit
                        .checked_sub(key.len() + base.len() + 80)
                        .ok_or(InspectError::Limit)?;
                    parents.insert(key, base);
                } else {
                    unresolved += 1;
                }
                let end = be(b, classes_idx + (k + 1) * 4)?;
                if end > classes_idx {
                    return Err(bad());
                }
                methods.extend(offsets(b, end, at)?.1);
            }
            for at in methods {
                positions.insert(Reader(&b[at + 1..]).uint()?, at);
            }
        }
        for (id, &(parent, name)) in names.iter().enumerate().skip(1) {
            if parent == 0 || name.starts_with('@') || name.contains(':') {
                continue;
            }
            let mut chain = Vec::new();
            let mut at = parent;
            while at > 0 {
                if chain.len() >= 12 {
                    return Err(bad());
                }
                chain.push(names[at].1);
                at = names[at].0;
            }
            let library = chain.pop().ok_or_else(bad)?;
            let tag = chain.iter().find(|v| v.starts_with('@')).copied();
            let kind = match tag {
                None if positions.contains_key(&id) => "class",
                Some("@methods") => "method",
                Some("@getters") if !positions.contains_key(&id) => "field candidate",
                Some("@getters") => "getter",
                Some("@setters") => "setter",
                Some("@constructors") => "constructor",
                Some("@factories") => "factory",
                _ => continue,
            };
            let class = chain.last().filter(|s| !s.starts_with('@')).copied();
            limit = limit
                .checked_sub(160 + library.len() + class.unwrap_or("").len() + name.len())
                .ok_or(InspectError::Limit)?;
            out.declarations.push(Declaration {
                library: library.into(),
                class: class.map(str::to_owned),
                name: name.into(),
                kind: kind.into(),
                offset: positions.get(&id).copied(),
            });
        }
        Ok(Analysis {
            kernel: out,
            version,
            links,
            parents,
            unresolved,
        })
    }
}
impl Kernel {
    /// Group package URIs by published package. SDK and file URIs are excluded.
    pub fn packages(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut out = BTreeMap::<_, Vec<_>>::new();
        for uri in self.libraries.keys() {
            if let Some((package, path)) =
                uri.strip_prefix("package:").and_then(|u| u.split_once('/'))
            {
                out.entry(package).or_default().push(path)
            }
        }
        out
    }
}
impl Reader<'_> {
    fn parent(&mut self) -> InspectResult<Option<usize>> {
        for _ in 0..6 {
            self.uint()?;
        }
        if self.uint()? != 0 || self.uint()? != 0 || self.uint()? != 1 {
            return Ok(None);
        }
        if !matches!(self.uint()?, 93 | 96) {
            return Ok(None);
        }
        self.uint()?;
        Ok(Some(self.uint()?))
    }
}
/// A library dependency edge.
#[derive(Debug, Serialize)]
pub struct LibraryLink {
    /// Containing URI.
    pub from: String,
    /// Referenced URI.
    pub to: String,
    /// Export directive.
    pub export: bool,
    /// Deferred import.
    pub deferred: bool,
    /// Import alias.
    pub prefix: String,
}
/// Additional information from a debug component.
#[derive(Debug, Serialize)]
pub struct Analysis {
    /// Declarations and offsets.
    #[serde(flatten)]
    pub kernel: Kernel,
    /// Binary format revision.
    pub version: usize,
    /// Imports and exports.
    pub links: Vec<LibraryLink>,
    /// Qualified child and parent names keyed by URI#Class.
    pub parents: BTreeMap<String, String>,
    /// Classes with no resolved superclass including Object.
    pub unresolved: usize,
}
impl Analysis {
    /// Widget descendants confirmed through resolved superclass edges.
    pub fn widgets(&self) -> Vec<&str> {
        self.parents
            .keys()
            .filter(|key| {
                let mut at = key.as_str();
                for _ in 0..128 {
                    let Some(base) = self.parents.get(at) else {
                        return false;
                    };
                    if base == "package:flutter/src/widgets/framework.dart#Widget" {
                        return true;
                    }
                    at = base;
                }
                false
            })
            .map(String::as_str)
            .collect()
    }
    /// Class methods and canonical properties.
    pub fn members<'a>(&'a self, uri: &str, name: &str) -> Vec<&'a Declaration> {
        self.kernel
            .declarations
            .iter()
            .filter(|d| d.library == uri && d.class.as_deref() == Some(name))
            .collect()
    }
}

/// A debug component with its archive-member-relative position.
#[derive(Debug, Serialize)]
pub struct Component {
    /// First byte of the component.
    pub offset: usize,
    /// Component byte count.
    pub size: usize,
    /// Exact revision from the header.
    pub version: usize,
    /// Detailed analysis for recognized layouts only.
    pub analysis: Option<Analysis>,
}
impl Kernel {
    /// Walk concatenated components in source order. Unknown revisions retain their bounds.
    pub fn components(bytes: &[u8]) -> InspectResult<Vec<Component>> {
        let mut end = bytes.len();
        let mut parts = Vec::new();
        if end == 0 {
            return Err(InspectError::Invalid("empty Kernel".into()));
        }
        while end != 0 {
            if parts.len() >= 128 {
                return Err(InspectError::Limit);
            }
            let size = be(
                bytes,
                end.checked_sub(4)
                    .ok_or_else(|| InspectError::Invalid("Kernel footer".into()))?,
            )?;
            let offset = end
                .checked_sub(size)
                .filter(|_| size >= 12)
                .ok_or_else(|| InspectError::Invalid("Kernel size".into()))?;
            let part = &bytes[offset..end];
            if be(part, 0)? != 0x90abcdef {
                return Err(InspectError::Invalid("Kernel magic".into()));
            }
            let version = be(part, 4)?;
            let analysis = if matches!(version, 54 | 60 | 69 | 74 | 75 | 77 | 82) {
                Some(Self::analyze(part)?)
            } else {
                None
            };
            parts.push(Component {
                offset,
                size,
                version,
                analysis,
            });
            end = offset;
        }
        parts.reverse();
        Ok(parts)
    }
}
impl Analysis {
    /// Direct derived types grouped by superclass, preserving qualified names.
    pub fn subclasses(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut out = BTreeMap::<&str, Vec<&str>>::new();
        for (child, parent) in &self.parents {
            out.entry(parent).or_default().push(child)
        }
        out
    }
    /// Resolved Widget descendants grouped by direct parent.
    pub fn widget_tree(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut out = BTreeMap::<&str, Vec<&str>>::new();
        for child in self.widgets() {
            out.entry(&self.parents[child]).or_default().push(child)
        }
        out
    }
    /// Deduplicated direct import/export edges between distinct packages.
    pub fn package_edges(&self) -> BTreeMap<&str, BTreeSet<&str>> {
        fn package(uri: &str) -> Option<&str> {
            Some(uri.strip_prefix("package:")?.split_once('/')?.0)
        }
        let mut out = BTreeMap::<&str, BTreeSet<&str>>::new();
        for edge in &self.links {
            if let (Some(a), Some(b)) = (package(&edge.from), package(&edge.to))
                && a != b
            {
                out.entry(a).or_default().insert(b);
            }
        }
        out
    }
}

/// Qualified class relationships from supported Dart v60 headers.
#[derive(Debug, Serialize, Default)]
pub struct TypeIndex {
    /// URI and class name, joined by a hash.
    pub classes: BTreeMap<String, ClassHeader>,
    /// Headers with unsupported or malformed encodings.
    pub skipped: usize,
}
/// Type parameters and direct edges. Generic argument lists are consumed but not inferred.
#[derive(Debug, Serialize)]
pub struct ClassHeader {
    /// Names in declaration order.
    pub parameters: Vec<String>,
    /// Direct superclass.
    pub superclass: Option<String>,
    /// Mixed-in type if present.
    pub mixin: Option<String>,
    /// Direct implemented classes.
    pub interfaces: Vec<String>,
}
type HeaderIds = (Vec<usize>, Option<usize>, Option<usize>, Vec<usize>);
impl Reader<'_> {
    fn byte(&mut self) -> InspectResult<u8> {
        let (&v, rest) = self.0.split_first().ok_or_else(bad)?;
        self.0 = rest;
        Ok(v)
    }
    fn optional_type(&mut self, depth: u8, budget: &mut usize) -> InspectResult<Option<usize>> {
        match self.byte()? {
            0 => Ok(None),
            1 => self.type_ref(depth, budget),
            _ => Err(bad()),
        }
    }
    fn type_ref(&mut self, depth: u8, budget: &mut usize) -> InspectResult<Option<usize>> {
        if depth > 32 || *budget == 0 {
            return Err(InspectError::Limit);
        }
        *budget -= 1;
        let tag = self.byte()?;
        match tag {
            90..=92 => Ok(None),
            95 => {
                self.byte()?;
                self.uint()?;
                self.optional_type(depth + 1, budget)?;
                Ok(None)
            }
            87 | 93 | 96 => {
                self.byte()?;
                let id = self.uint()?;
                if tag != 96 {
                    for _ in 0..self.count()? {
                        self.type_ref(depth + 1, budget)?;
                    }
                }
                Ok(Some(id))
            }
            _ => Err(bad()),
        }
    }
    fn type_header(&mut self) -> InspectResult<HeaderIds> {
        for _ in 0..4 {
            self.uint()?;
        }
        self.byte()?;
        self.uint()?;
        if self.uint()? != 0 {
            return Err(bad());
        }
        let mut budget = 2048;
        let mut params = vec![];
        for _ in 0..self.count()? {
            self.byte()?;
            if self.uint()? != 0 {
                return Err(bad());
            }
            self.byte()?;
            params.push(self.uint()?);
            self.type_ref(0, &mut budget)?;
            self.optional_type(0, &mut budget)?;
        }
        let base = self.optional_type(0, &mut budget)?;
        let mixin = self.optional_type(0, &mut budget)?;
        let mut interfaces = vec![];
        for _ in 0..self.count()? {
            interfaces.push(self.type_ref(0, &mut budget)?.ok_or_else(bad)?);
        }
        Ok((params, base, mixin, interfaces))
    }
}
#[cfg(test)]
mod header_tests {
    use super::*;
    #[test]
    fn generic_header() {
        let bytes = [
            0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 7, 91, 0, 1, 93, 0, 3, 1, 95, 0, 0, 0, 0, 1, 96, 0, 9,
        ];
        assert_eq!(
            Reader(&bytes).type_header().unwrap(),
            (vec![7], Some(3), None, vec![9])
        );
        for n in 0..bytes.len() {
            assert!(Reader(&bytes[..n]).type_header().is_err());
        }
    }
}
