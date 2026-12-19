//! Read-only inventory of a single Android APK.
//!
//! ```no_run
//! let report = pulse_inspect::inspect("app.apk")?;
//! for hit in report.detections {
//!     println!("{}: {:?}", hit.technology, hit.evidence);
//! }
//! # Ok::<(), pulse_inspect::Error>(())
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod analysis;
mod api;
pub use api::*;
#[cfg(feature = "native")]
pub mod code;
pub mod deep;
mod detect;
mod explorer;
mod job;
pub use analysis::*;
pub use explorer::Explorer;
pub use job::*;
mod manifest;
mod native;
mod react;
mod version;
pub use detect::{Confidence, Detection, Technology};
pub use manifest::ManifestInfo;
pub use native::{ElfInfo, NativeInspection, NativeLibrary};
pub use version::VersionInfo;

use apkscope::{Apk, Limits};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::Path,
};

/// Failure to obtain an unambiguous inventory.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Inspection stopped on caller request.
    #[error("inspection cancelled")]
    Cancelled,
    /// File access failed.
    #[error("cannot read input: {0}")]
    Io(#[from] io::Error),
    /// Invalid ZIP or a configured parser limit.
    #[error("cannot parse APK: {0}")]
    Archive(#[from] apkscope::Error),
    /// The file exceeds the configured byte budget.
    #[error("APK exceeds the input limit of {0} bytes")]
    TooLarge(u64),
    /// A duplicate or unsafe file name would make the inventory ambiguous.
    #[error("ambiguous or invalid APK entry at index {0}")]
    InvalidEntry(u32),
    /// The reported sizes overflow or the manifest is inconsistent.
    #[error("inconsistent APK data: {0}")]
    Invalid(&'static str),
}

/// A disjoint category of archive entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Category {
    /// Binary AndroidManifest.xml.
    Manifest,
    /// Standard root classes*.dex entries.
    Dex,
    /// Shared libraries under `lib/<abi>/`.
    Native,
    /// resources.arsc and res/.
    Resources,
    /// Files below assets/.
    Assets,
    /// META-INF records.
    Metadata,
    /// Other packaged files.
    Other,
}

/// One file in the ZIP central directory.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Entry {
    /// UTF-8 archive path.
    pub path: String,
    /// File category.
    pub category: Category,
    /// Compressed payload bytes, excluding headers.
    pub packed: u64,
    /// Declared uncompressed payload bytes.
    pub unpacked: u64,
}

/// Aggregate of declared payload sizes.
#[derive(Default, Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Totals {
    /// Number of files.
    pub files: usize,
    /// Compressed payload bytes.
    pub packed: u64,
    /// Uncompressed payload bytes.
    pub unpacked: u64,
}
impl Totals {
    fn add(&mut self, e: &Entry) -> Result<(), Error> {
        self.files += 1;
        self.packed = self
            .packed
            .checked_add(e.packed)
            .ok_or(Error::Invalid("packed size overflow"))?;
        self.unpacked = self
            .unpacked
            .checked_add(e.unpacked)
            .ok_or(Error::Invalid("unpacked size overflow"))?;
        Ok(())
    }
}

/// Owned output, independent of the input buffer. Sizes describe ZIP metadata.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Report {
    /// JSON layout version.
    pub schema_version: u32,
    /// Grouped framework data and SDK hints.
    pub explorer: Explorer,
    /// Non-overlapping size buckets.
    pub sizes: BTreeMap<SizeGroup, Totals>,
    /// Per-ABI native edges.
    pub graph: Vec<Dependency>,
    /// Entire file size including ZIP records and any signing block.
    pub apk_bytes: u64,
    /// Literal metadata from AndroidManifest.xml.
    pub manifest: ManifestInfo,
    /// All non-directory members sorted by path.
    pub entries: Vec<Entry>,
    /// Totals for all non-directory members.
    pub total: Totals,
    /// Size distribution by category.
    pub breakdown: BTreeMap<Category, Totals>,
    /// Native library totals per ABI directory, without assuming ELF validity.
    pub abis: BTreeMap<String, Totals>,
    /// Independent technology hints and the paths behind them.
    pub detections: Vec<Detection>,
    /// One record per native entry including skipped and malformed libraries.
    pub native: Vec<NativeLibrary>,
    /// Component versions with explicit provenance.
    pub components: Vec<VersionInfo>,
    /// Single-value META-INF version labels. Use components for other sources.
    pub versions: BTreeMap<String, String>,
}
impl Report {
    /// Native entries for a single ABI, in lexical path order.
    pub fn libraries<'a>(&'a self, abi: &'a str) -> impl Iterator<Item = &'a NativeLibrary> {
        self.native.iter().filter(move |n| n.abi == abi)
    }
    /// Direct dependents whose DT_NEEDED names the supplied SONAME in this ABI.
    pub fn dependents<'a>(
        &'a self,
        abi: &'a str,
        soname: &'a str,
    ) -> impl Iterator<Item = &'a NativeLibrary> {
        self.libraries(abi).filter(move |n| {
            n.elf()
                .is_some_and(|e| e.needed.iter().any(|s| s == soname))
        })
    }
    /// Enumerate all members of a category in lexical order.
    pub fn files(&self, category: Category) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |e| e.category == category)
    }
    /// Largest compressed payloads first, breaking ties by path.
    pub fn largest(&self, n: usize) -> Vec<&Entry> {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_unstable_by(|a, b| b.packed.cmp(&a.packed).then_with(|| a.path.cmp(&b.path)));
        entries.truncate(n);
        entries
    }
}

/// Inspection budgets. Native entries are read one at a time. Set the total native budget to zero to skip ELF inspection.
#[derive(Debug, Clone, Copy)]
pub struct Inspector {
    /// File or slice limit, default 512 MiB.
    pub max_bytes: u64,
    /// Central directory record limit, default 200,000.
    pub max_entries: u32,
    /// Uncompressed manifest limit, default 8 MiB.
    pub max_manifest_bytes: u64,
    /// Maximum individual ELF payload, default 64 MiB.
    pub max_library_bytes: u64,
    /// Total native payload budget, default 256 MiB.
    pub max_native_bytes: u64,
    /// Approximate symbol storage budget. One library may consume up to one eighth.
    pub max_symbols_bytes: usize,
    /// UTF-8 JavaScript bytes to retain per bundle. Set to zero to omit source text.
    pub js_preview_bytes: usize,
}
impl Default for Inspector {
    fn default() -> Self {
        Self {
            max_bytes: 512 << 20,
            max_entries: 200_000,
            max_manifest_bytes: 8 << 20,
            max_library_bytes: 64 << 20,
            max_native_bytes: 256 << 20,
            max_symbols_bytes: 32 << 20,
            js_preview_bytes: 4096,
        }
    }
}
/// Inspect one local APK with default budgets.
pub fn inspect(path: impl AsRef<Path>) -> Result<Report, Error> {
    Inspector::default().inspect(path)
}
/// Inspect an in-memory APK without copying the input.
pub fn inspect_bytes(bytes: &[u8]) -> Result<Report, Error> {
    Inspector::default().inspect_bytes(bytes)
}
impl Inspector {
    /// Read a local APK into a bounded buffer, then inspect it.
    pub fn inspect(&self, path: impl AsRef<Path>) -> Result<Report, Error> {
        self.inspect_with(path, |_| true)
    }
    /// Return false from the callback to stop inspection at this checkpoint.
    pub fn inspect_with(
        &self,
        path: impl AsRef<Path>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Report, Error> {
        if !progress(Progress::Reading(0, 0)) {
            return Err(Error::Cancelled);
        }
        let file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(Error::Invalid("expected a regular file"));
        }
        if meta.len() > self.max_bytes {
            return Err(Error::TooLarge(self.max_bytes));
        }
        let mut bytes = Vec::new();
        let mut reader = file.take(self.max_bytes.saturating_add(1));
        let mut chunk = vec![0; 256 * 1024];
        loop {
            let n = reader.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..n]);
            if !progress(Progress::Reading(bytes.len() as u64, meta.len())) {
                return Err(Error::Cancelled);
            }
        }
        self.parse(&bytes, &mut progress)
    }
    /// Parse a complete APK slice. Reject ambiguous paths before matching rules.
    pub fn inspect_bytes(&self, bytes: &[u8]) -> Result<Report, Error> {
        self.parse(bytes, &mut |_| true)
    }
    fn parse(
        &self,
        bytes: &[u8],
        progress: &mut impl FnMut(Progress) -> bool,
    ) -> Result<Report, Error> {
        let Inventory {
            apk,
            limits,
            entries,
            manifest,
            abis,
            breakdown,
            total,
        } = self.inventory(bytes, progress)?;
        let apk_bytes = bytes.len() as u64;
        let mut detections = detect::detect(&entries);
        let mut components = version::scan(&apk, limits);
        let explorer = explorer::scan(
            &apk,
            limits,
            &entries,
            &mut detections,
            &mut components,
            self.js_preview_bytes,
            progress,
        )?;
        let native = native::scan(&apk, &entries, limits, self, progress, &mut components)?;
        if !progress(Progress::Summarizing) {
            return Err(Error::Cancelled);
        }
        let graph = analysis::graph(&native);
        let sizes = analysis::sizes(&entries, &explorer)?;
        if !progress(Progress::Complete) {
            return Err(Error::Cancelled);
        }
        components.sort_by(|a, b| (&a.component, &a.source).cmp(&(&b.component, &b.source)));
        let versions = components
            .iter()
            .filter(|c| c.source.ends_with(".version"))
            .map(|c| (c.source.clone(), c.version.clone()))
            .collect();
        Ok(Report {
            schema_version: 3,
            explorer,
            sizes,
            graph,
            apk_bytes,
            manifest,
            entries,
            total,
            breakdown,
            abis,
            detections,
            versions,
            components,
            native,
        })
    }
}
fn library(path: &str) -> Option<(&str, &str)> {
    let (abi, name) = path.strip_prefix("lib/")?.split_once('/')?;
    (name.ends_with(".so") && !name.contains('/')).then_some((abi, name))
}
fn category(path: &str) -> Category {
    if path == "AndroidManifest.xml" {
        return Category::Manifest;
    }
    if let Some(index) = path
        .strip_prefix("classes")
        .and_then(|s| s.strip_suffix(".dex"))
        && (index.is_empty()
            || (!index.starts_with('0')
                && index.parse::<u32>().is_ok_and(|n| n >= 2)
                && index.bytes().all(|b| b.is_ascii_digit())))
    {
        return Category::Dex;
    }
    if library(path).is_some() {
        Category::Native
    } else if path.starts_with("assets/") {
        Category::Assets
    } else if path.starts_with("res/") || path == "resources.arsc" {
        Category::Resources
    } else if path.starts_with("META-INF/") {
        Category::Metadata
    } else {
        Category::Other
    }
}

struct Inventory<'a> {
    apk: Apk<'a>,
    limits: Limits,
    entries: Vec<Entry>,
    manifest: ManifestInfo,
    abis: BTreeMap<String, Totals>,
    breakdown: BTreeMap<Category, Totals>,
    total: Totals,
}
impl Inspector {
    fn inventory<'a>(
        &self,
        bytes: &'a [u8],
        progress: &mut impl FnMut(Progress) -> bool,
    ) -> Result<Inventory<'a>, Error> {
        let apk_bytes = bytes.len() as u64;
        if apk_bytes > self.max_bytes {
            return Err(Error::TooLarge(self.max_bytes));
        }
        let limits = Limits::NONE
            .with_zip_entries(self.max_entries)
            .with_inflate_bytes(self.max_manifest_bytes)
            .with_inflate_ratio(500)
            .with_xml_depth(128)
            .with_xml_nodes(200_000)
            .with_notes(32)
            .with_string_bytes(1 << 20)
            .with_table_items(200_000)
            .with_metadata_bytes(16 << 20);
        let apk = Apk::parse(bytes, &limits)?;
        let notes = apk.zip().notes();
        if notes.contains(apkscope::NoteKind::DirectoryCountDiffers)
            || notes.contains(apkscope::NoteKind::DirectorySizeDiffers)
        {
            return Err(Error::Invalid("incomplete central directory"));
        }
        let directory = apk.zip().directory();
        let mut ranges = Vec::with_capacity(apk.zip().len());
        let mut entries = Vec::with_capacity(apk.zip().len());
        let mut breakdown = BTreeMap::<Category, Totals>::new();
        let mut abis = BTreeMap::<String, Totals>::new();
        let mut total = Totals::default();
        for member in apk.zip().entries() {
            if member.ordinal() % 512 == 0
                && !progress(Progress::Inventory(
                    member.ordinal() as usize,
                    apk.zip().len(),
                ))
            {
                return Err(Error::Cancelled);
            }
            let invalid = || Error::InvalidEntry(member.ordinal());
            let path = std::str::from_utf8(member.name()).map_err(|_| invalid())?;
            if member.duplicate_rank() != 0
                || path.len() > 4096
                || path.contains('\\')
                || invalid_colon(path)
                || path.chars().any(char::is_control)
                || path
                    .strip_suffix('/')
                    .unwrap_or(path)
                    .split('/')
                    .any(|p| matches!(p, "" | "." | ".."))
            {
                return Err(invalid());
            }
            if member.is_dir() {
                continue;
            }
            if member.local_name() != Some(member.name()) {
                return Err(invalid());
            }
            let end = member.data_range()?.end;
            if end > directory.start {
                return Err(invalid());
            }
            ranges.push((member.local_offset(), end as u64));
            let entry = Entry {
                path: path.into(),
                category: category(path),
                packed: member.compressed_size(),
                unpacked: member.uncompressed_size(),
            };
            total.add(&entry)?;
            breakdown.entry(entry.category).or_default().add(&entry)?;
            if let Some((abi, _)) = library(path) {
                abis.entry(abi.into()).or_default().add(&entry)?;
            }
            entries.push(entry);
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(Error::Invalid("overlapping file entries"));
        }
        if total.packed > apk_bytes {
            return Err(Error::Invalid("payload exceeds archive size"));
        }
        let manifest = manifest::read(&apk, &limits)?;
        entries.sort_unstable_by(|a, b| a.path.cmp(&b.path));

        Ok(Inventory {
            apk,
            limits,
            entries,
            manifest,
            abis,
            breakdown,
            total,
        })
    }
}

/// Flutter debug components.
#[cfg(feature = "flutter")]
pub mod kernel;

#[cfg(any(feature = "unity", feature = "flutter"))]
pub mod frameworks;

pub mod desktop;

/// Desktop orchestration, streaming, bookmarks and report envelopes.
pub mod workspace;

// Kotlin module names may include Gradle separators. These are ZIP keys only.
fn invalid_colon(name: &str) -> bool {
    name.contains(':')
        && !name
            .strip_prefix("META-INF/")
            .and_then(|s| s.strip_suffix(".kotlin_module"))
            .is_some_and(|s| !s.contains('/') && !s.starts_with(':') && !s.ends_with(':'))
}
