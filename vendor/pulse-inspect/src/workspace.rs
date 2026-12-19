//! Incremental, read-only archive operations for desktop clients.
use crate::{
    InspectError, InspectResult, PulseInspect, Stage,
    desktop::{Key, Matches, Node},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

/// Versioned JSON payload. The kind identifies the payload contract.
#[derive(Debug, Serialize, Deserialize)]
pub struct Report<T> {
    /// Envelope version.
    pub schema: u32,
    /// Report family.
    pub kind: String,
    /// Version of the producer.
    pub producer: String,
    /// Typed result.
    pub data: T,
}
impl<T> Report<T> {
    /// Wrap a report without changing legacy JSON.
    pub fn new(kind: impl Into<String>, data: T) -> Self {
        Self {
            schema: 1,
            kind: kind.into(),
            producer: env!("CARGO_PKG_VERSION").into(),
            data,
        }
    }
}
/// Envelope schema. The existing Index schema applies separately to index payloads.
pub const REPORT_SCHEMA: &str = include_str!("report.schema.json");

/// Stored and expanded sizes grouped by category.
#[derive(Debug, Default, Serialize)]
pub struct Usage {
    /// Member count.
    pub files: usize,
    /// ZIP payload bytes.
    pub packed: u64,
    /// Expanded payload bytes.
    pub unpacked: u64,
}
/// Capability inferred from archive markers and compiled features.
#[derive(Debug, Serialize)]
pub struct Capability {
    /// Decoder compiled into this build.
    pub enabled: bool,
    /// Matching archive members. Presence does not guarantee successful decoding.
    pub candidates: usize,
    /// Explanation for clients.
    pub reason: &'static str,
}
/// Bookmark scoped to the exact expanded member across archive repacks.
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Bookmark {
    /// Original navigation key.
    pub key: Key,
    /// Content fingerprint.
    pub digest: String,
    /// Decoder version for ordinal records.
    pub parser: String,
}
impl Key {
    /// Path segments from the archive root to this item.
    pub fn breadcrumbs(&self) -> Vec<Self> {
        let path = match self {
            Self::Folder { path } | Self::File { path } | Self::Record { path, .. } => path,
        };
        let mut out = vec![Self::Folder {
            path: String::new(),
        }];
        for (i, _) in path.match_indices('/') {
            out.push(Self::Folder {
                path: path[..=i].into(),
            });
        }
        if !matches!(self, Self::Folder { .. }) {
            out.push(Self::File { path: path.clone() });
        }
        if matches!(self, Self::Record { .. }) {
            out.push(self.clone())
        }
        out
    }
}
impl InspectError {
    /// Stable failure category independent of human-readable messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::Zip(_) => "zip",
            Self::Missing(_) => "missing",
            Self::Invalid(_) => "invalid",
            Self::Limit => "limit",
            Self::Cancelled => "cancelled",
            Self::Worker => "worker",
        }
    }
}
impl PulseInspect {
    /// Directory summary without reading member payloads.
    pub fn summary(&self) -> Report<BTreeMap<String, Usage>> {
        let mut out = BTreeMap::<String, Usage>::new();
        for e in self.entries() {
            let item = out.entry(format!("{:?}", e.category)).or_default();
            item.files += 1;
            item.packed = item.packed.saturating_add(e.packed);
            item.unpacked = item.unpacked.saturating_add(e.unpacked);
        }
        Report::new("summary", out)
    }
    /// List native libraries without parsing ELF.
    pub fn native_libraries(&self) -> impl Iterator<Item = &crate::Entry> {
        self.entries()
            .iter()
            .filter(|e| matches!(e.category, crate::Category::Native))
    }
    /// Per-feature evidence, including absent and disabled decoders.
    pub fn capabilities(&self) -> BTreeMap<&'static str, Capability> {
        let mut result = BTreeMap::new();
        for (name, enabled) in [
            ("flutter", cfg!(feature = "flutter")),
            ("kernel", cfg!(feature = "flutter")),
            ("unity", cfg!(feature = "unity")),
            ("native", cfg!(feature = "native")),
            ("react", cfg!(feature = "react")),
            ("media", cfg!(feature = "media")),
        ] {
            let candidates = self
                .entries()
                .iter()
                .filter(|e| {
                    let p = &e.path;
                    match name {
                        "flutter" => {
                            p.starts_with("assets/flutter_assets/") || p.ends_with("/libflutter.so")
                        }
                        "kernel" => p.ends_with("/kernel_blob.bin"),
                        "unity" => p.starts_with("assets/bin/Data/") || p.ends_with("/libunity.so"),
                        "native" => p.ends_with(".so"),
                        "react" => p.ends_with(".bundle") || p.ends_with(".hbc"),
                        _ => [".png", ".jpg", ".wav", ".ogg", ".svg", ".webp"]
                            .iter()
                            .any(|ext| p.ends_with(ext)),
                    }
                })
                .count();
            result.insert(
                name,
                Capability {
                    enabled,
                    candidates,
                    reason: if !enabled {
                        "feature disabled"
                    } else if candidates == 0 {
                        "no matching members"
                    } else {
                        "candidate present, inspect to confirm"
                    },
                },
            );
        }
        result
    }
    /// Reject folders and stale record identities.
    pub fn bookmark(&mut self, key: Key) -> InspectResult<Bookmark> {
        let path = match &key {
            Key::Folder { .. } => {
                return Err(InspectError::Invalid("select a file or record".into()));
            }
            Key::File { path } | Key::Record { path, .. } => path,
        };
        if matches!(key, Key::Record { .. }) {
            self.expand(&key, 0, 0)?;
        }
        let digest = Sha256::digest(self.read(path)?)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(Bookmark {
            key,
            digest,
            parser: env!("CARGO_PKG_VERSION").into(),
        })
    }
    /// Resolve only when content and record semantics still match.
    pub fn restore(&mut self, saved: &Bookmark) -> InspectResult<Option<Key>> {
        let current = self.bookmark(saved.key.clone())?;
        Ok((saved.digest == current.digest
            && (matches!(saved.key, Key::File { .. }) || saved.parser == current.parser))
            .then_some(current.key))
    }
    /// Stream a document or an individual error per input. Returning false cancels.
    pub fn stream_documents(
        &mut self,
        paths: &[&str],
        mut visit: impl FnMut(usize, &str, InspectResult<std::sync::Arc<crate::deep::Document>>) -> bool,
    ) -> InspectResult<()> {
        for (i, path) in paths.iter().enumerate() {
            self.config.emit(Stage::Batch(i, paths.len()))?;
            let doc = self.document(path);
            if matches!(doc, Err(InspectError::Cancelled)) || !visit(i, path, doc) {
                return Err(InspectError::Cancelled);
            }
        }
        self.config.emit(Stage::Batch(paths.len(), paths.len()))
    }
    /// Search names in the whole APK plus supported resource documents.
    pub fn global_search(&mut self, query: &str, limit: usize) -> InspectResult<Matches> {
        if query.is_empty() || query.len() > 4096 || limit == 0 {
            return Err(InspectError::Invalid("expected query and limit".into()));
        }
        let limit = limit.min(4096);
        let q = query.to_lowercase();
        let mut result = Matches::default();
        for i in 0..self.entries().len() {
            self.config.emit(Stage::Batch(i, self.entries().len()))?;
            let p = self.entries()[i].path.clone();
            if p.to_lowercase().contains(&q) {
                result.hits.push(Node {
                    key: Key::File { path: p.clone() },
                    label: p.clone(),
                    bytes: Some(self.entries()[i].unpacked),
                })
            }
            if result.hits.len() < limit && (p.starts_with("assets/") || p.starts_with("res/")) {
                let chunk = self.search_documents(&[&p], query, limit - result.hits.len() + 1)?;
                result.hits.extend(
                    chunk
                        .hits
                        .into_iter()
                        .filter(|n| matches!(n.key, Key::Record { .. }))
                        .take(limit - result.hits.len()),
                );
                result.issues.extend(
                    chunk
                        .issues
                        .into_iter()
                        .take(1024usize.saturating_sub(result.issues.len())),
                );
                result.limited |= chunk.limited;
            }
            if result.hits.len() >= limit {
                result.limited = true;
                break;
            }
        }
        Ok(result)
    }
    /// Export raw members to numbered files without trusting archive names or overwriting.
    /// Completed files remain if the operation is interrupted.
    pub fn export_queue(&mut self, paths: &[&str], dir: &Path) -> InspectResult<()> {
        std::fs::create_dir_all(dir)?;
        // tempfile persists via Win32 APIs. Use a verbatim path for both ends of the rename.
        #[cfg(windows)]
        let dir = &dir.canonicalize()?;
        for (i, path) in paths.iter().enumerate() {
            self.config.emit(Stage::Batch(i, paths.len()))?;
            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
            self.config.emit(Stage::Exporting(i, paths.len()))?;
            self.copy_member(path, &mut temp, 512 << 20)?;
            temp.persist_noclobber(dir.join(format!("{i:06}.bin")))
                .map_err(|e| e.error)?;
        }
        self.config.emit(Stage::Batch(paths.len(), paths.len()))
    }
}

impl crate::Builder {
    /// Reserve half the caller's available MiB for other work and adapt worker count.
    /// These are input and retained-data budgets, not a hard process memory cap.
    pub fn available_memory_mb(self, available: usize) -> Self {
        let budget = available / 2;
        self.memory_limit_mb(budget).parallelism(budget / 64)
    }
}
impl PulseInspect {
    /// Send streamed document results on a blocking Tokio worker with caller-defined backpressure.
    /// A false return from the sink cancels the job. Use the builder control to interrupt reads.
    #[cfg(feature = "async")]
    pub async fn stream_async(
        self,
        paths: Vec<String>,
        sink: impl FnMut(usize, &str, InspectResult<std::sync::Arc<crate::deep::Document>>) -> bool
        + Send
        + 'static,
    ) -> InspectResult<Self> {
        let (app, ()) = self
            .run_async(move |app| {
                let refs = paths.iter().map(String::as_str).collect::<Vec<_>>();
                app.stream_documents(&refs, sink)
            })
            .await?;
        Ok(app)
    }
}
