//! Framework-independent tree navigation and search. IDs are scoped to an APK.
use crate::{Index, InspectError, InspectResult, PulseInspect, Stage};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
/// Serialized cache descriptor for JSON clients.
pub const INDEX_SCHEMA: &str = include_str!("index.schema.json");
/// Object key. Paths are always virtual APK paths.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Ord, PartialOrd)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Key {
    /// Empty path is the root.
    Folder {
        /// Prefix ending with slash.
        path: String,
    },
    /// Root archive member.
    File {
        /// Member name.
        path: String,
    },
    /// Document record.
    Record {
        /// Source file.
        path: String,
        /// Record family.
        kind: String,
        /// Unity object ID, managed class index or ordinal.
        id: i64,
    },
}
/// One tree item.
#[derive(Debug, Serialize)]
pub struct Node {
    /// Navigation identity.
    pub key: Key,
    /// Display text.
    pub label: String,
    /// Member size where known.
    pub bytes: Option<u64>,
}
/// One unresolved document or warning.
#[derive(Debug, Serialize)]
pub struct Issue {
    /// Origin.
    pub path: String,
    /// Stable failure family.
    pub code: &'static str,
    /// Human-readable explanation.
    pub message: String,
}
/// Search results for explicitly selected documents.
#[derive(Debug, Default, Serialize)]
pub struct Matches {
    /// File and record matches.
    pub hits: Vec<Node>,
    /// Skipped documents and decoder warnings.
    pub issues: Vec<Issue>,
    /// More matches may exist.
    pub limited: bool,
}
fn key(path: &str, i: usize, row: &crate::deep::Item) -> Key {
    let id = row.fields["id"]
        .as_i64()
        .or_else(|| row.fields["index"].as_i64())
        .unwrap_or(i as i64);
    Key::Record {
        path: path.into(),
        kind: row.kind.into(),
        id,
    }
}
impl PulseInspect {
    /// Expand one directory or one document, with at most 4096 children per request.
    pub fn expand(&mut self, parent: &Key, skip: usize, limit: usize) -> InspectResult<Vec<Node>> {
        let n = limit.min(4096);
        match parent {
            Key::Folder { path } => {
                let mut items = BTreeMap::new();
                for e in self.entries() {
                    if let Some(tail) = e.path.strip_prefix(path) {
                        if let Some((dir, _)) = tail.split_once('/') {
                            let label = format!("{dir}/");
                            items.entry(label.clone()).or_insert_with(|| Node {
                                key: Key::Folder {
                                    path: format!("{path}{label}"),
                                },
                                label,
                                bytes: None,
                            });
                        } else {
                            items.insert(
                                tail.into(),
                                Node {
                                    key: Key::File {
                                        path: e.path.clone(),
                                    },
                                    label: tail.into(),
                                    bytes: Some(e.unpacked),
                                },
                            );
                        }
                    }
                }
                Ok(items.into_values().skip(skip).take(n).collect())
            }
            Key::File { path } => Ok(self
                .document(path)?
                .items
                .iter()
                .enumerate()
                .skip(skip)
                .take(n)
                .map(|(i, r)| Node {
                    key: key(path, i, r),
                    label: r.name.clone(),
                    bytes: None,
                })
                .collect()),
            Key::Record { path, .. } => {
                let d = self.document(path)?;
                let row = d
                    .items
                    .iter()
                    .enumerate()
                    .find(|(i, r)| key(path, *i, r) == *parent)
                    .ok_or_else(|| InspectError::Missing(path.clone()))?
                    .1;
                let mut out = vec![];
                for link in row.links.iter().skip(skip).take(n) {
                    if let Some(r) = d.resolve(link) {
                        if let Some(i) = d.items.iter().position(|a| std::ptr::eq(a, r)) {
                            out.push(Node {
                                key: key(path, i, r),
                                label: r.name.clone(),
                                bytes: None,
                            })
                        }
                    } else if self
                        .entries()
                        .binary_search_by(|e| e.path.as_str().cmp(link))
                        .is_ok()
                    {
                        out.push(Node {
                            key: Key::File { path: link.clone() },
                            label: link.clone(),
                            bytes: None,
                        })
                    }
                }
                Ok(out)
            }
        }
    }
    /// Search across frameworks. Invalid resources are reported separately.
    pub fn search_documents(
        &mut self,
        paths: &[&str],
        query: &str,
        max: usize,
    ) -> InspectResult<Matches> {
        if query.is_empty() || query.len() > 4096 || max == 0 {
            return Err(InspectError::Invalid("expected query and limit".into()));
        }
        let mut out = Matches::default();
        let query = query.to_lowercase();
        for &path in paths {
            let d = match self.document(path) {
                Ok(d) => d,
                Err(InspectError::Cancelled) => return Err(InspectError::Cancelled),
                Err(e) => {
                    if out.issues.len() >= 1024 {
                        out.limited = true;
                        break;
                    }
                    out.issues.push(Issue {
                        path: path.into(),
                        code: "unavailable",
                        message: e.to_string(),
                    });
                    continue;
                }
            };
            for s in d
                .diagnostics
                .iter()
                .take(1024usize.saturating_sub(out.issues.len()))
            {
                out.issues.push(Issue {
                    path: path.into(),
                    code: "partial",
                    message: s.clone(),
                })
            }
            if path.to_lowercase().contains(&query) {
                out.hits.push(Node {
                    key: Key::File { path: path.into() },
                    label: path.into(),
                    bytes: None,
                })
            }
            for (i, r) in d.items.iter().enumerate() {
                if i % 1024 == 0 {
                    self.config.emit(Stage::Parsing)?
                }
                if out.hits.len() >= max.min(4096) {
                    out.limited = true;
                    return Ok(out);
                }
                if r.name.to_lowercase().contains(&query)
                    || r.kind.to_lowercase().contains(&query)
                    || r.fields
                        .as_str()
                        .is_some_and(|s| s.len() <= 2 << 20 && s.to_lowercase().contains(&query))
                {
                    out.hits.push(Node {
                        key: key(path, i, r),
                        label: r.name.clone(),
                        bytes: None,
                    })
                }
            }
            if out.hits.len() >= max.min(4096) {
                out.limited = true;
                break;
            }
        }
        Ok(out)
    }
    /// Rebuild incompatible summaries from their source members. Unknown schemas are rejected.
    pub fn refresh_index(&mut self, json: &[u8]) -> InspectResult<Index> {
        if json.len() > 16 << 20 {
            return Err(InspectError::Limit);
        }
        let old: Index =
            serde_json::from_slice(json).map_err(|e| InspectError::Invalid(e.to_string()))?;
        if old.schema != crate::SCHEMA || old.parser == "zip-crc32" {
            return Err(InspectError::Invalid("unsupported cache".into()));
        }
        let paths = old
            .members
            .keys()
            .filter(|p| self.entries().binary_search_by(|e| e.path.cmp(p)).is_ok())
            .map(String::as_str)
            .collect::<Vec<_>>();
        self.index(&paths, Some(&old))
    }
}
/// Unified result for preview panels.
#[cfg(feature = "media")]
#[derive(Debug, Serialize)]
pub enum Preview {
    /// Media, text or a hex window.
    Media(crate::deep::Preview),
    /// A decoded document.
    Records(Vec<Node>),
}
#[cfg(feature = "media")]
impl PulseInspect {
    /// Preview up to 128 document records, falling back to the bounded media viewer.
    pub fn preview(&mut self, path: &str) -> InspectResult<Preview> {
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
                | "svg"
                | "xml"
                | "wav"
                | "flac"
                | "mp3"
                | "ogg"
                | "arb"
                | "json"
                | "ttf"
                | "otf"
                | "txt"
        ) {
            return crate::deep::media::preview_member(path, self.read(path)?)
                .map(Preview::Media)
                .map_err(InspectError::Invalid);
        }
        match self.expand(
            &Key::File {
                path: path.to_owned(),
            },
            0,
            128,
        ) {
            Ok(v) if !v.is_empty() => return Ok(Preview::Records(v)),
            Err(InspectError::Cancelled) => return Err(InspectError::Cancelled),
            _ => {}
        }
        let b = self.read(path)?;
        crate::deep::media::preview_member(path, b)
            .map(Preview::Media)
            .map_err(InspectError::Invalid)
    }
}
