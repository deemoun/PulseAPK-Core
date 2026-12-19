//! Bounded, incremental search and serializable per-APK workspace.
use super::*;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    sync::atomic::{AtomicBool, Ordering},
};
/// A portable position in a document or byte view.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Ord, PartialOrd)]
pub struct Target {
    /// Virtual member path.
    pub path: String,
    /// Document row or byte offset.
    pub position: usize,
    /// True for a byte position.
    pub binary: bool,
}
/// Session state keyed to the exact APK contents.
#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Workspace {
    /// Tab order and individual cursors.
    pub tabs: Vec<Target>,
    /// Current tab.
    pub active: usize,
    /// Saved locations.
    pub bookmarks: BTreeSet<Target>,
}
/// One searchable record. The target is independent of display labels.
#[derive(Debug, Serialize, Deserialize)]
pub struct Record {
    /// Type or source.
    pub kind: String,
    /// Searchable string.
    pub text: String,
    /// Destination.
    pub target: Target,
}
/// Serializable search results and navigation for one APK.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Catalog {
    /// Entries in caller-supplied member order.
    pub records: Vec<Record>,
    /// Incomplete or unsupported files.
    pub warnings: Vec<String>,
    /// Client state.
    pub workspace: Workspace,
}
impl Catalog {
    /// Case-insensitive query over paths, labels and text, with bounded output.
    pub fn search(&self, q: &str, limit: usize) -> Vec<&Record> {
        let q = q.to_lowercase();
        self.records
            .iter()
            .filter(|r| {
                r.text.to_lowercase().contains(&q) || r.target.path.to_lowercase().contains(&q)
            })
            .take(limit.min(4096))
            .collect()
    }
    /// Atomically save derived data to a trusted local location. May contain application text.
    pub fn save(&self, path: &Path, apk: &[u8]) -> Result<()> {
        #[cfg(windows)]
        let path = &path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(path.file_name().ok_or("missing catalog filename")?);
        let mut f = tempfile::NamedTempFile::new_in(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )
        .map_err(|e| e.to_string())?;
        let mut writer = std::io::BufWriter::new(f.as_file_mut());
        serde_json::to_writer(&mut writer, &(env!("CARGO_PKG_VERSION"), digest(apk), self))
            .map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        drop(writer);
        f.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Reject mismatched APKs, cache versions and oversized cache files.
    pub fn restore(path: &Path, apk: &[u8], limit: usize) -> Result<Self> {
        let mut buf = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(limit.saturating_add(1) as u64).read_to_end(&mut buf))
            .map_err(|e| e.to_string())?;
        if buf.len() > limit {
            return Err("cache limit".into());
        }
        let (version, id, cache): (String, String, Self) =
            serde_json::from_slice(&buf).map_err(|e| e.to_string())?;
        if version != env!("CARGO_PKG_VERSION") || id != digest(apk) {
            return Err("cache does not match APK".into());
        }
        Ok(cache)
    }
}
fn digest(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(b)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
/// Shared cancellation source for a group of operations.
#[derive(Default, Clone)]
pub struct Control(Arc<AtomicBool>);
impl Control {
    /// Request cancellation across worker threads.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release)
    }
    /// Poll at a work boundary, including from native progress callbacks.
    pub fn running(&self) -> bool {
        !self.0.load(Ordering::Acquire)
    }
    pub(super) fn check(&self) -> Result<()> {
        self.running()
            .then_some(())
            .ok_or_else(|| "cancelled".into())
    }
}
/// Completed work within one batch.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Step {
    /// Completed members.
    pub completed: usize,
    /// Total scheduled members.
    pub total: usize,
}
fn indexed(
    session: &Session<'_>,
    path: &str,
    budget: usize,
    c: &Control,
) -> Result<(Vec<Record>, bool)> {
    c.check()?;
    let mut remaining = budget;
    let mut out = Vec::new();
    let mut full = false;
    let mut push = |kind: &str, text: &str, position, binary| {
        let cost = 160 + path.len() + kind.len() + text.len();
        if cost > remaining {
            full = true;
            return false;
        }
        remaining -= cost;
        out.push(Record {
            kind: kind.into(),
            text: text.into(),
            target: Target {
                path: path.into(),
                position,
                binary,
            },
        });
        true
    };
    if !push("file", path, 0, true) {
        return Ok((out, true));
    }
    if path.ends_with(".so") {
        let b = session.payload(path)?;
        let elf = goblin::elf::Elf::parse(&b).map_err(|e| e.to_string())?;
        for (table, strings) in [(&elf.dynsyms, &elf.dynstrtab), (&elf.syms, &elf.strtab)] {
            for s in table.iter() {
                c.check()?;
                let Some(name) = strings
                    .get_at(s.st_name)
                    .filter(|n| !n.is_empty() && n.len() <= 4096)
                else {
                    continue;
                };
                let addr = if elf.header.e_machine == 40 && s.is_function() {
                    s.st_value & !1
                } else {
                    s.st_value
                };
                if let Some(off) = elf
                    .program_headers
                    .iter()
                    .filter(|h| h.p_type == 1)
                    .find_map(|h| {
                        h.p_offset
                            .checked_add(addr.checked_sub(h.p_vaddr).filter(|v| *v < h.p_filesz)?)
                    })
                    && off < b.len() as u64
                    && !push("symbol", name, off as usize, true)
                {
                    break;
                }
            }
        }
    } else {
        let doc = session.open(path)?;
        for (i, item) in doc.items.iter().enumerate() {
            c.check()?;
            if !push(item.kind, &item.name, i, false) {
                break;
            }
            if matches!(
                item.kind,
                "text" | "json" | "source" | "javascript" | "metro" | "class" | "asset"
            ) {
                let text = item.fields.to_string();
                if !push(item.kind, &text, i, false) {
                    break;
                }
            }
        }
    }
    Ok((out, full))
}
impl Session<'_> {
    /// Index selected members on up to four threads. The callback receives each new batch in input order.
    pub fn index(
        &self,
        paths: &[&str],
        workers: usize,
        bytes: usize,
        c: &Control,
        mut visit: impl FnMut(Step, &[Record]),
    ) -> Result<Catalog> {
        c.check()?;
        let mut catalog = Catalog::default();
        let mut remaining = bytes;
        let mut done = 0;
        for batch in paths.chunks(workers.clamp(1, 4)) {
            c.check()?;
            if remaining < 160 {
                catalog.warnings.push(format!(
                    "{} unindexed members due to budget",
                    paths.len() - done
                ));
                break;
            }
            let share = remaining / batch.len();
            let results = std::thread::scope(|scope| {
                let handles = batch
                    .iter()
                    .map(|p| scope.spawn(move || indexed(self, p, share, c)))
                    .collect::<Vec<_>>();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or_else(|_| Err("worker failed".into())))
                    .collect::<Vec<_>>()
            });
            for (p, res) in batch.iter().zip(results) {
                c.check()?;
                let begin = catalog.records.len();
                match res {
                    Ok((rows, cut)) => {
                        for row in rows {
                            remaining -=
                                160 + row.target.path.len() + row.kind.len() + row.text.len();
                            catalog.records.push(row)
                        }
                        if cut {
                            catalog.warnings.push(format!("{p} index truncated"))
                        }
                    }
                    Err(e) => catalog.warnings.push(format!("{p} {e}")),
                }
                done += 1;
                visit(
                    Step {
                        completed: done,
                        total: paths.len(),
                    },
                    &catalog.records[begin..],
                );
                c.check()?;
            }
        }
        Ok(catalog)
    }
    /// Follow a local object/class/string reference or another member.
    pub fn follow(&self, doc: &Document, link: &str) -> Result<Target> {
        if let Some(item) = doc.resolve(link) {
            let position = doc
                .items
                .iter()
                .position(|v| std::ptr::eq(v, item))
                .ok_or("missing row")?;
            return Ok(Target {
                path: doc.path.clone(),
                position,
                binary: false,
            });
        }
        if !self.entries().iter().any(|e| e.path == link) {
            self.payload(link)?;
        }
        Ok(Target {
            path: link.into(),
            position: 0,
            binary: false,
        })
    }
    /// Group virtual paths by technology without parsing payloads.
    pub fn tree(&self) -> BTreeMap<&'static str, Vec<&str>> {
        let mut tree = BTreeMap::<_, Vec<_>>::new();
        for e in self.entries() {
            let p = e.path.as_str();
            let key = if p.starts_with("assets/flutter_assets/")
                || p.ends_with("/libapp.so")
                || p.ends_with("/libflutter.so")
            {
                "Flutter"
            } else if p.starts_with("assets/bin/Data/")
                || p.ends_with("/libunity.so")
                || p.ends_with("/libil2cpp.so")
            {
                "Unity"
            } else if p.ends_with(".bundle")
                || p.ends_with(".jsbundle")
                || p.ends_with("/libhermes.so")
                || p.ends_with("/libreactnative.so")
            {
                "React Native"
            } else if p.ends_with(".so") {
                "Native"
            } else if p.ends_with(".dex") {
                "DEX"
            } else {
                "Resources"
            };
            tree.entry(key).or_default().push(p)
        }
        tree
    }
    /// Return contiguous differing ranges, including trailing bytes of the longer file.
    pub fn changes(&self, a: &str, b: &str) -> Result<Vec<std::ops::Range<usize>>> {
        let (a, b) = (self.payload(a)?, self.payload(b)?);
        let mut out = vec![];
        let mut start = None;
        let end = a.len().max(b.len());
        for i in 0..end {
            if a.get(i) != b.get(i) {
                start.get_or_insert(i);
            } else if let Some(p) = start.take() {
                out.push(p..i);
                if out.len() > 65536 {
                    return Err("too many changes".into());
                }
            }
        }
        if let Some(p) = start {
            out.push(p..end)
        }
        Ok(out)
    }
    /// Export selected virtual members under generated flat names in a fresh directory.
    pub fn export_selected(
        &self,
        paths: &[&str],
        dir: &Path,
        c: &Control,
        mut visit: impl FnMut(Step),
    ) -> Result<Vec<std::path::PathBuf>> {
        c.check()?;
        std::fs::create_dir(dir).map_err(|e| e.to_string())?;
        let mut files = vec![];
        for (i, path) in paths.iter().enumerate() {
            c.check()?;
            let name = path
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .chars()
                .map(|v| {
                    if v.is_ascii_alphanumeric() || v == '.' {
                        v
                    } else {
                        '_'
                    }
                })
                .take(150)
                .collect::<String>();
            let dest = dir.join(format!("{i:05}-{name}"));
            self.export(path, &dest)?;
            files.push(dest);
            visit(Step {
                completed: i + 1,
                total: paths.len(),
            })
        }
        Ok(files)
    }
}

/// Common progress stream for a GUI worker. Each event uses the units of its operation.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum Event {
    /// APK inventory, native analysis and summaries.
    Inspection(crate::Progress),
    /// Selected ELF bytes expanded and expected.
    Library(u64, u64),
    /// Indexed members.
    Index(Step),
    /// Exported members.
    Export(Step),
    /// Completed preview or document.
    Document(Step),
}
/// A single progress sink with shared cooperative cancellation.
pub struct Operations<F> {
    /// Clone this handle before sending the worker to another thread.
    pub control: Control,
    emit: F,
}
impl<F: FnMut(Event)> Operations<F> {
    /// Bind a progress sink to a cancellation group.
    pub fn new(control: Control, emit: F) -> Self {
        Self { control, emit }
    }
    /// Inspect an APK, polling between read blocks and processing stages.
    pub fn inspect(
        &mut self,
        inspector: &Inspector,
        path: &Path,
    ) -> std::result::Result<crate::Report, crate::Error> {
        inspector.inspect_with(path, |p| {
            (self.emit)(Event::Inspection(p));
            self.control.running()
        })
    }
    /// Open the low-memory ELF view.
    #[cfg(feature = "native")]
    pub fn library(
        &mut self,
        path: &Path,
        member: &str,
        limit: u64,
    ) -> crate::code::Result<crate::code::PagedElf> {
        self.control
            .check()
            .map_err(|_| crate::code::Diagnostic::Cancelled)?;
        crate::code::PagedElf::open(path, member, limit, |n, m| {
            (self.emit)(Event::Library(n, m));
            self.control.running()
        })
    }
    /// Schedule a document or preview with cancellation at decoder boundaries.
    pub fn document<T>(&mut self, decode: impl FnOnce() -> Result<T>) -> Result<T> {
        (self.emit)(Event::Document(Step {
            completed: 0,
            total: 1,
        }));
        self.control.check()?;
        let value = decode()?;
        (self.emit)(Event::Document(Step {
            completed: 1,
            total: 1,
        }));
        self.control.check()?;
        Ok(value)
    }
    /// Stream new rows while indexing selected members.
    pub fn index(
        &mut self,
        session: &Session<'_>,
        paths: &[&str],
        workers: usize,
        budget: usize,
        mut rows: impl FnMut(&[Record]),
    ) -> Result<Catalog> {
        session.index(paths, workers, budget, &self.control, |step, new| {
            rows(new);
            (self.emit)(Event::Index(step))
        })
    }
    /// Export to a newly created directory, reporting individual files.
    pub fn export(
        &mut self,
        session: &Session<'_>,
        paths: &[&str],
        dir: &Path,
    ) -> Result<Vec<std::path::PathBuf>> {
        session.export_selected(paths, dir, &self.control, |step| {
            (self.emit)(Event::Export(step))
        })
    }
}
