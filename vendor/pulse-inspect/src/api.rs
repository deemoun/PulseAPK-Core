//! Streaming, single-APK facade for desktop and command-line clients.
use crate::{
    Entry, Technology,
    deep::{Budget, Control, Document},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::Arc,
};
/// Schema of member summaries and content-addressed cache files.
pub const SCHEMA: u32 = 1;
/// Public failure categories. Match the variant rather than the display text.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum InspectError {
    /// Filesystem failure.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// Malformed ZIP.
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    /// Requested member not present.
    #[error("member not found: {0}")]
    Missing(String),
    /// Invalid or unsupported data.
    #[error("invalid data: {0}")]
    Invalid(String),
    /// Configured budget exceeded.
    #[error("inspection budget exceeded")]
    Limit,
    /// Stop requested.
    #[error("cancelled")]
    Cancelled,
    /// A blocking worker could not be joined.
    #[error("background task failed")]
    Worker,
}
/// Result of a facade operation.
pub type InspectResult<T> = Result<T, InspectError>;
/// Cooperative progress, with independent byte ranges for each member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Stage {
    /// Completed members and total batch size.
    Batch(usize, usize),
    /// Current export and total queue size.
    Exporting(usize, usize),
    /// ZIP directory entries read.
    Directory(usize, usize),
    /// Member bytes expanded.
    Reading(u64, u64),
    /// Framework decoder started.
    Parsing,
    /// Result ready.
    Ready,
}
/// Builder for a single read-only inspection.
#[derive(Clone)]
pub struct Builder {
    limit: usize,
    workers: usize,
    cache: bool,
    stop: Control,
    callback: Arc<dyn Fn(Stage) + Send + Sync>,
}
impl Default for Builder {
    fn default() -> Self {
        Self {
            limit: 256 << 20,
            workers: 2,
            cache: true,
            stop: Control::default(),
            callback: Arc::new(|_| {}),
        }
    }
}
impl Builder {
    /// Bound member inputs and cache shares, in MiB. This is not a process RSS cap.
    pub fn memory_limit_mb(mut self, n: usize) -> Self {
        self.limit = n.saturating_mul(1 << 20);
        self
    }
    /// Maximum concurrent summary workers, clamped to 1–4.
    pub fn parallelism(mut self, n: usize) -> Self {
        self.workers = n.clamp(1, 4);
        self
    }
    /// Reuse recently decoded expensive members.
    pub fn cache(mut self, b: bool) -> Self {
        self.cache = b;
        self
    }
    /// Supply a shared cancellation group.
    pub fn cancellation(mut self, c: Control) -> Self {
        self.stop = c;
        self
    }
    /// Set the callback. It can be invoked on worker threads.
    pub fn progress(mut self, cb: impl Fn(Stage) + Send + Sync + 'static) -> Self {
        self.callback = Arc::new(cb);
        self
    }
    pub(crate) fn emit(&self, event: Stage) -> InspectResult<()> {
        if !self.stop.running() {
            return Err(InspectError::Cancelled);
        }
        (self.callback)(event);
        if self.stop.running() {
            Ok(())
        } else {
            Err(InspectError::Cancelled)
        }
    }
    /// Read directory metadata and validate the binary manifest. Framework bodies remain unopened.
    pub fn open(self, path: impl AsRef<Path>) -> InspectResult<PulseInspect> {
        self.emit(Stage::Directory(0, 0))?;
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        if !file.metadata()?.is_file() || self.limit < 1 << 20 {
            return Err(InspectError::Limit);
        }
        let mut zip = zip::ZipArchive::new(BufReader::with_capacity(4096, file))?;
        if zip.len() > 200000 {
            return Err(InspectError::Limit);
        }
        if zip.has_duplicate_names() || zip.has_overlapping_entries()? {
            return Err(InspectError::Invalid(
                "duplicate or overlapping ZIP members".into(),
            ));
        }
        let mut entries = Vec::new();
        let mut names = BTreeSet::new();
        let mut remaining = self.limit / 4;
        for i in 0..zip.len() {
            if i % 128 == 0 {
                self.emit(Stage::Directory(i, zip.len()))?
            }
            let f = zip.by_index_data(i)?;
            if f.is_dir() {
                continue;
            }
            let p = f.name()?.into_owned();
            if p.as_bytes() != f.name_raw() || p.chars().any(char::is_control) {
                return Err(InspectError::Invalid("invalid ZIP name".into()));
            }
            remaining = remaining
                .checked_sub(2 * p.len() + 192)
                .ok_or(InspectError::Limit)?;
            if p.len() > 4096
                || p.contains(['\\', '\0'])
                || crate::invalid_colon(&p)
                || p.split('/').any(|s| matches!(s, "" | "." | ".."))
                || !names.insert(p.clone())
            {
                return Err(InspectError::Invalid("ambiguous member".into()));
            }
            entries.push(Entry {
                category: crate::category(&p),
                path: p,
                packed: f.compressed_size(),
                unpacked: f.size(),
            });
        }
        self.emit(Stage::Directory(zip.len(), zip.len()))?;
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let mut view = PulseInspect {
            zip,
            path,
            config: self,
            entries,
            cache: VecDeque::new(),
        };
        let manifest = view.read_limit("AndroidManifest.xml", 8 << 20)?;
        let limits = apkscope::Limits::NONE
            .with_xml_depth(128)
            .with_xml_nodes(200000)
            .with_string_bytes(1 << 20)
            .with_notes(32);
        let xml = apkscope::Axml::parse(&manifest, &limits)
            .map_err(|e| InspectError::Invalid(e.to_string()))?;
        apkscope::Manifest::new(&xml).map_err(|e| InspectError::Invalid(e.to_string()))?;
        view.config.emit(Stage::Ready)?;
        Ok(view)
    }
    /// Open on the Tokio blocking pool.
    #[cfg(feature = "async")]
    pub async fn open_async(self, path: impl Into<PathBuf>) -> InspectResult<PulseInspect> {
        let path = path.into();
        tokio::task::spawn_blocking(move || self.open(path))
            .await
            .map_err(|_| InspectError::Worker)?
    }
}
/// An open archive with lazy member decoding.
pub struct PulseInspect {
    zip: zip::ZipArchive<BufReader<File>>,
    path: PathBuf,
    pub(crate) config: Builder,
    entries: Vec<Entry>,
    cache: VecDeque<Arc<Document>>,
}
/// Per-member stable index, keyed by virtual path and uncompressed SHA-256.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct Summary {
    /// Content digest.
    pub digest: String,
    /// Number of bytes.
    pub bytes: u64,
    /// Counts indexed by record kind.
    pub kinds: BTreeMap<String, usize>,
}
/// A serializable index that can be reused across versions of an APK.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Index {
    /// Schema version.
    pub schema: u32,
    /// Parser revision, including the build's optional reader selection.
    pub parser: String,
    /// Selected summaries.
    pub members: BTreeMap<String, Summary>,
    /// Number of unchanged entries reused in this run.
    pub reused: usize,
}
/// Changed file sizes and content between two indexes.
#[derive(Debug, Default, Serialize)]
pub struct Delta {
    /// Added paths.
    pub added: Vec<String>,
    /// Removed paths.
    pub removed: Vec<String>,
    /// Same path with different bytes.
    pub changed: Vec<String>,
    /// Signed uncompressed size delta.
    pub bytes: i128,
}
impl Index {
    /// Compare by content even when a file's size did not change.
    pub fn diff(&self, new: &Self) -> Delta {
        let mut d = Delta::default();
        for (k, v) in &self.members {
            d.bytes -= i128::from(v.bytes);
            match new.members.get(k) {
                None => d.removed.push(k.clone()),
                Some(w) if w.digest != v.digest => d.changed.push(k.clone()),
                _ => {}
            }
        }
        for (k, v) in &new.members {
            d.bytes += i128::from(v.bytes);
            if !self.members.contains_key(k) {
                d.added.push(k.clone())
            }
        }
        d
    }
}
impl PulseInspect {
    /// Start with conservative defaults.
    pub fn builder() -> Builder {
        Builder::default()
    }
    /// Open one APK without reading all its payloads.
    pub fn open(path: impl AsRef<Path>) -> InspectResult<Self> {
        Self::builder().open(path)
    }
    /// Path used to open this archive.
    pub fn path(&self) -> &Path {
        &self.path
    }
    /// Directory in lexical order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    /// Fast path-based hints. Use the full Inspector for content corroboration.
    pub fn technologies(&self) -> Vec<Technology> {
        crate::detect::detect(&self.entries)
            .into_iter()
            .map(|d| d.technology)
            .collect()
    }
    /// Names and sizes of packaged shared objects.
    #[cfg(feature = "native")]
    pub fn native(&self) -> impl Iterator<Item = &Entry> {
        self.entries
            .iter()
            .filter(|e| matches!(e.category, crate::Category::Native))
    }
    fn read_limit(&mut self, path: &str, cap: usize) -> InspectResult<Vec<u8>> {
        let mut f = self.zip.by_name(path).map_err(|e| match e {
            zip::result::ZipError::FileNotFound => InspectError::Missing(path.into()),
            _ => e.into(),
        })?;
        let size = f.size();
        if size > cap.min(self.config.limit / 2) as u64 {
            return Err(InspectError::Limit);
        }
        let mut b = Vec::with_capacity(size as usize + 1);
        let mut block = [0u8; 65536];
        loop {
            self.config.emit(Stage::Reading(b.len() as u64, size))?;
            let n = f.read(&mut block)?;
            if n == 0 {
                break;
            }
            if b.len() + n > size as usize {
                return Err(InspectError::Invalid("member length".into()));
            }
            b.extend_from_slice(&block[..n]);
        }
        if b.len() != size as usize {
            return Err(InspectError::Invalid("short member".into()));
        }
        Ok(b)
    }
    /// Document count and estimated retained bytes in the local cache.
    pub fn cache_usage(&self) -> (usize, usize) {
        (self.cache.len(), self.cache.iter().map(|d| d.cost).sum())
    }
    /// Release cached documents. Clones held by callers stay valid.
    pub fn clear_cache(&mut self) {
        self.cache.clear()
    }
    /// Fetch only the named root member.
    pub fn read(&mut self, path: &str) -> InspectResult<Vec<u8>> {
        self.read_limit(path, 512 << 20)
    }
    pub(crate) fn budget(&self) -> Budget {
        Budget {
            member: self.config.limit / 2,
            unity: self.config.limit / 2,
            cache: self.config.limit / 4,
        }
    }
    /// Open a document. Small, inexpensive documents bypass the in-memory cache.
    pub fn document(&mut self, path: &str) -> InspectResult<Arc<Document>> {
        self.config.emit(Stage::Parsing)?;
        if let Some(i) = self.cache.iter().position(|d| d.path == path) {
            let hit = self.cache.remove(i).unwrap();
            self.cache.push_front(hit.clone());
            self.config.emit(Stage::Ready)?;
            return Ok(hit);
        }
        let b = self.read(path)?;
        let start = std::time::Instant::now();
        let doc = Arc::new(
            crate::deep::parse_member(path, b.into(), self.budget())
                .map_err(InspectError::Invalid)?,
        );
        self.config.emit(Stage::Ready)?;
        let cap = self.budget().cache;
        if self.config.cache
            && doc.cost <= cap
            && (doc.cost > 16384 || start.elapsed().as_micros() > 500)
        {
            while self.cache.len() >= 128
                || self.cache.iter().map(|d| d.cost).sum::<usize>() + doc.cost > cap
            {
                self.cache.pop_back();
            }
            self.cache.push_front(doc.clone());
        }
        Ok(doc)
    }
    /// Parse changed documents only. Each input is still hashed to prevent stale results.
    pub fn index(&mut self, paths: &[&str], previous: Option<&Index>) -> InspectResult<Index> {
        let mut result = Index {
            schema: SCHEMA,
            parser: format!(
                "{}-{}-{}",
                env!("CARGO_PKG_VERSION"),
                cfg!(feature = "unity"),
                cfg!(feature = "react")
            ),
            members: BTreeMap::new(),
            reused: 0,
        };
        let old = previous
            .filter(|v| self.config.cache && v.schema == SCHEMA && v.parser == result.parser);
        let workers = self.config.workers;
        for part in paths.chunks(workers) {
            let mut jobs = Vec::new();
            for &path in part {
                let data = self.read_limit(path, self.config.limit / 2 / part.len())?;
                let digest: String = Sha256::digest(&data)
                    .iter()
                    .map(|x| format!("{x:02x}"))
                    .collect();
                if let Some(hit) = old
                    .and_then(|i| i.members.get(path))
                    .filter(|h| h.digest == digest && h.bytes == data.len() as u64)
                {
                    result.reused += 1;
                    result.members.insert(path.into(), hit.clone());
                    continue;
                }
                jobs.push((path, data, digest));
            }
            let budget = self.budget();
            let config = &self.config;
            let pending = std::thread::scope(|scope| {
                let tasks = jobs
                    .into_iter()
                    .map(|(path, data, digest)| {
                        scope.spawn(move || {
                            config.emit(Stage::Parsing)?;
                            let bytes = data.len() as u64;
                            let doc = crate::deep::parse_member(path, data.into(), budget)
                                .map_err(InspectError::Invalid)?;
                            let mut kinds = BTreeMap::new();
                            for r in doc.items {
                                *kinds.entry(r.kind.to_string()).or_default() += 1
                            }
                            Ok((
                                path.to_owned(),
                                Summary {
                                    digest,
                                    bytes,
                                    kinds,
                                },
                            ))
                        })
                    })
                    .collect::<Vec<_>>();
                tasks
                    .into_iter()
                    .map(|t| t.join().map_err(|_| InspectError::Worker)?)
                    .collect::<InspectResult<Vec<_>>>()
            })?;
            result.members.extend(pending);
        }
        self.config.emit(Stage::Ready)?;
        Ok(result)
    }
    /// Move an inspection operation onto Tokio's blocking pool, returning the handle for reuse.
    #[cfg(feature = "async")]
    pub async fn run_async<T: Send + 'static>(
        mut self,
        op: impl FnOnce(&mut Self) -> InspectResult<T> + Send + 'static,
    ) -> InspectResult<(Self, T)> {
        tokio::task::spawn_blocking(move || {
            let value = op(&mut self)?;
            Ok((self, value))
        })
        .await
        .map_err(|_| InspectError::Worker)?
    }
}
#[cfg(any(feature = "unity", feature = "flutter"))]
impl PulseInspect {
    pub(crate) fn directory_len(&self) -> usize {
        self.zip.len()
    }
    pub(crate) fn member_info(&self, i: usize) -> InspectResult<(String, u64, u32)> {
        self.config.emit(Stage::Directory(i, self.zip.len()))?;
        let f = self.zip.by_index_data(i)?;
        Ok((
            if f.is_dir() {
                String::new()
            } else {
                f.name()?.into_owned()
            },
            f.size(),
            f.crc32(),
        ))
    }
    #[cfg(feature = "unity")]
    pub(crate) fn prefix(&mut self, i: usize) -> InspectResult<Vec<u8>> {
        let mut b = vec![];
        self.zip.by_index(i)?.take(160).read_to_end(&mut b)?;
        Ok(b)
    }
}

impl PulseInspect {
    /// Stream an expanded archive member to a writer in 64 KiB chunks.
    /// A failed or cancelled operation can leave partial bytes in the writer.
    /// Use export_queue for atomic, non-overwriting file exports.
    pub fn copy_member(
        &mut self,
        path: &str,
        mut writer: impl std::io::Write,
        max_bytes: u64,
    ) -> InspectResult<u64> {
        let mut f = self.zip.by_name(path).map_err(|e| match e {
            zip::result::ZipError::FileNotFound => InspectError::Missing(path.into()),
            other => other.into(),
        })?;
        let size = f.size();
        if size > max_bytes {
            return Err(InspectError::Limit);
        }
        let mut block = [0; 65536];
        let mut done = 0u64;
        loop {
            self.config.emit(Stage::Reading(done, size))?;
            let n = f.read(&mut block)?;
            if n == 0 {
                break;
            }
            done = done
                .checked_add(n as u64)
                .filter(|v| *v <= size)
                .ok_or_else(|| InspectError::Invalid("member length".into()))?;
            writer.write_all(&block[..n])?;
        }
        if done != size {
            return Err(InspectError::Invalid("short member".into()));
        }
        self.config.emit(Stage::Ready)?;
        Ok(done)
    }
}
