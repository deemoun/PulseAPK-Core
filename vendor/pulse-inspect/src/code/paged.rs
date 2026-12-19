//! File-backed ELF pages for memory-constrained clients.
use super::*;
use object::{Object, ObjectSection, ObjectSymbol, read::ReadCache};
use std::{
    fs::File,
    io::{Seek, SeekFrom},
};
/// One section in a seekable ELF.
#[derive(Serialize, Debug)]
pub struct Section {
    /// Name in the section table.
    pub name: String,
    /// File offset.
    pub offset: u64,
    /// Virtual address.
    pub address: u64,
    /// Number of stored bytes.
    pub bytes: u64,
    /// Executable section.
    pub executable: bool,
}
trait Source: Read + Seek + Send + Sync + std::panic::UnwindSafe + std::panic::RefUnwindSafe {}
impl<T: Read + Seek + Send + Sync + std::panic::UnwindSafe + std::panic::RefUnwindSafe> Source
    for T
{
}
struct Window {
    file: File,
    start: u64,
    len: u64,
    pos: u64,
}
impl Read for Window {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = b.len().min((self.len - self.pos) as usize);
        let got = self.file.read(&mut b[..n])?;
        self.pos += got as u64;
        Ok(got)
    }
}
impl Seek for Window {
    fn seek(&mut self, s: SeekFrom) -> std::io::Result<u64> {
        let p = match s {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .filter(|&x| x <= self.len)
        .ok_or(std::io::ErrorKind::InvalidInput)?;
        self.file.seek(SeekFrom::Start(
            self.start
                .checked_add(p)
                .ok_or(std::io::ErrorKind::InvalidInput)?,
        ))?;
        self.pos = p;
        Ok(p)
    }
}
/// ELF backing strategy for a single session.
#[derive(Default, Clone, Debug)]
#[non_exhaustive]
pub enum Backing {
    /// Stored ZIP entries use a bounded read window. Compressed entries use private scratch.
    #[default]
    Auto,
    /// Reuse validated expanded members in an application-private directory.
    Cache(std::path::PathBuf),
    /// Expand into an anonymous writable mapping, capped at the supplied member limit.
    #[cfg(feature = "mmap")]
    Mapped,
    /// Experimental seekable Deflate with temporary checkpoints.
    #[cfg(feature = "indexed")]
    Indexed,
    /// Persist Deflate checkpoints under a private cache root. Revalidate compressed input on reuse.
    #[cfg(feature = "indexed")]
    Persistent(std::path::PathBuf),
}
/// Timings and reuse for this reader.
#[derive(Default, Debug, Serialize)]
pub struct Metrics {
    /// Time until section metadata is available.
    pub open_us: u128,
    /// Actual strategy selected.
    pub source: &'static str,
    /// Decoded page cache hits.
    pub hits: usize,
    /// Pages decoded.
    pub misses: usize,
    /// Cumulative page decoder time.
    pub decode_us: u128,
}
type Cached = (u64, Option<Isa>, usize, Arc<Page>);
fn io<T>(r: std::io::Result<T>) -> Result<T> {
    r.map_err(|_| Diagnostic::Io)
}
fn backing(
    path: &Path,
    name: &str,
    max: u64,
    strategy: Backing,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<(Box<dyn Source>, u64, &'static str)> {
    let src = io(File::open(path))?;
    let window = io(src.try_clone())?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::with_capacity(262144, src))
        .map_err(|_| Diagnostic::Invalid)?;
    if zip.has_duplicate_names() {
        return Err(Diagnostic::Invalid);
    }
    let mut entry = zip.by_name(name).map_err(|_| Diagnostic::Member)?;
    let size = entry.size();
    let crc = entry.crc32();
    if size == 0 || size > max.min(512 << 20) {
        return Err(Diagnostic::Limit);
    }
    if !progress(0, size) {
        return Err(Diagnostic::Cancelled);
    }
    let start = entry.data_start().ok_or(Diagnostic::Invalid)?;
    let len = entry.compressed_size();
    if start.checked_add(len).ok_or(Diagnostic::Invalid)? > io(window.metadata())?.len() {
        return Err(Diagnostic::Invalid);
    }
    if entry.compression() == zip::CompressionMethod::Stored {
        if size != len {
            return Err(Diagnostic::Invalid);
        }
        let mut w = Window {
            file: window,
            start,
            len,
            pos: 0,
        };
        io(w.rewind())?;
        if !progress(size, size) {
            return Err(Diagnostic::Cancelled);
        }
        return Ok((Box::new(w), size, "direct"));
    }
    let mut buf = vec![0; 262144];
    #[cfg(feature = "indexed")]
    if matches!(strategy, Backing::Indexed | Backing::Persistent(_))
        && entry.compression() == zip::CompressionMethod::Deflated
    {
        use indexed_deflate::{DeflateDecoder, DeflateIndexBuilder};
        let mut w = Window {
            file: window,
            start,
            len,
            pos: 0,
        };
        io(w.rewind())?;
        let target = if let Backing::Persistent(dir) = &strategy {
            use sha2::{Digest, Sha256};
            let dir = dir.join("pulse-index-v1");
            io(std::fs::create_dir_all(&dir))?;
            #[cfg(windows)]
            let dir = io(dir.canonicalize())?;
            let mut hash = Sha256::new();
            hash.update(size.to_le_bytes());
            hash.update(crc.to_le_bytes());
            while w.pos < len {
                let n = io(w.read(&mut buf))?;
                if n == 0 {
                    return Err(Diagnostic::Invalid);
                }
                hash.update(&buf[..n]);
                if !progress(0, size) {
                    return Err(Diagnostic::Cancelled);
                }
            }
            io(w.rewind())?;
            let key = hash
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            let target = dir.join(format!("{key}.idx"));
            if let Ok(mut file) = File::open(&target) {
                let bytes = io(file.metadata())?.len();
                if bytes > 32 && bytes <= (128 << 20) {
                    let mut expected = [0; 32];
                    io(file.read_exact(&mut expected))?;
                    let mut hash = Sha256::new();
                    hash.update(key.as_bytes());
                    loop {
                        let n = io(file.read(&mut buf))?;
                        if n == 0 {
                            break;
                        }
                        hash.update(&buf[..n]);
                    }
                    if hash.finalize()[..] == expected {
                        let mut ix = Window {
                            file,
                            start: 32,
                            len: bytes - 32,
                            pos: 0,
                        };
                        io(ix.rewind())?;
                        let decoder =
                            DeflateDecoder::new(w, ix).map_err(|_| Diagnostic::Invalid)?;
                        if !progress(size, size) {
                            return Err(Diagnostic::Cancelled);
                        }
                        return Ok((Box::new(decoder), size, "indexed-cache"));
                    }
                }
            }
            Some((dir, target, key))
        } else {
            None
        };
        let mut index = io(tempfile::tempfile())?;
        let mut builder = DeflateIndexBuilder::new(&mut w, &mut index, Default::default())
            .map_err(|_| Diagnostic::Invalid)?;
        let mut hash = crc32fast::Hasher::new();
        let mut pos = 0;
        loop {
            let n = io(builder.read(&mut buf))?;
            if n == 0 {
                break;
            }
            pos += n as u64;
            if pos > size {
                return Err(Diagnostic::Invalid);
            }
            hash.update(&buf[..n]);
            if !progress(pos, size) {
                return Err(Diagnostic::Cancelled);
            }
        }
        if pos != size || hash.finalize() != crc {
            return Err(Diagnostic::Invalid);
        }
        builder.finish().map_err(|_| Diagnostic::Invalid)?;
        io(w.rewind())?;
        io(index.rewind())?;
        if let Some((dir, target, key)) = target
            && io(index.metadata())?.len() <= (128 << 20) - 32
        {
            use sha2::{Digest, Sha256};
            let mut out = io(tempfile::NamedTempFile::new_in(&dir))?;
            io(out.write_all(&[0; 32]))?;
            let mut hash = Sha256::new();
            hash.update(key.as_bytes());
            loop {
                let n = io(index.read(&mut buf))?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
                io(out.write_all(&buf[..n]))?;
            }
            io(out.rewind())?;
            io(out.write_all(&hash.finalize()))?;
            out.persist(&target).map_err(|_| Diagnostic::Io)?;
            io(index.rewind())?;
            let mut files = io(std::fs::read_dir(dir))?
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    let stem = p.file_stem()?.to_str()?;
                    if p.extension()? != "idx"
                        || stem.len() != 64
                        || !stem.bytes().all(|b| b.is_ascii_hexdigit())
                        || !e.file_type().ok()?.is_file()
                    {
                        return None;
                    }
                    let m = e.metadata().ok()?;
                    Some((m.modified().ok()?, m.len(), p))
                })
                .collect::<Vec<_>>();
            files.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
            let mut used = 0u64;
            for (_, n, p) in files {
                used = used.saturating_add(n);
                if used > 256 << 20 && p != target {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let decoder = DeflateDecoder::new(w, index).map_err(|_| Diagnostic::Invalid)?;
        return Ok((Box::new(decoder), size, "indexed"));
    }
    #[cfg(feature = "mmap")]
    if matches!(strategy, Backing::Mapped) {
        let mut map = io(memmap2::MmapMut::map_anon(size as usize))?;
        for (i, chunk) in map.chunks_mut(buf.len()).enumerate() {
            io(entry.read_exact(chunk))?;
            if !progress(((i + 1) * buf.len()).min(size as usize) as u64, size) {
                return Err(Diagnostic::Cancelled);
            }
        }
        if io(entry.read(&mut buf))? != 0 || crc32fast::hash(&map) != crc {
            return Err(Diagnostic::Invalid);
        }
        return Ok((
            Box::new(std::io::Cursor::new(io(map.make_read_only())?)),
            size,
            "mapped",
        ));
    }
    let cache = if let Backing::Cache(dir) = strategy {
        use sha2::{Digest, Sha256};
        io(std::fs::create_dir_all(&dir))?;
        #[cfg(windows)]
        let dir = io(dir.canonicalize())?;
        let mut digest = Sha256::new();
        digest.update(path.as_os_str().as_encoded_bytes());
        digest.update([0]);
        digest.update(name);
        digest.update(format!("{:?}", io(window.metadata())?.modified().ok()));
        let target = dir.join(format!(
            "v1-{}-{size}-{crc:08x}",
            digest
                .finalize()
                .iter()
                .map(|v| format!("{v:02x}"))
                .collect::<String>()
        ));
        if let Ok(mut file) = File::open(&target)
            && io(file.metadata())?.len() == size
        {
            let mut hash = crc32fast::Hasher::new();
            let mut pos = 0;
            while pos < size {
                let n = io(file.read(&mut buf))?;
                if n == 0 {
                    break;
                }
                pos += n as u64;
                hash.update(&buf[..n]);
                if !progress(pos, size) {
                    return Err(Diagnostic::Cancelled);
                }
            }
            if pos == size && hash.finalize() == crc {
                io(file.rewind())?;
                return Ok((Box::new(file), size, "cache"));
            }
        }
        Some((io(tempfile::NamedTempFile::new_in(dir))?, target))
    } else {
        None
    };
    let mut file = match &cache {
        Some((f, _)) => io(f.reopen())?,
        None => io(tempfile::tempfile())?,
    };
    // A larger compressed read window avoids the ZIP decoder's small refill loop.
    let mut direct = if entry.compression() == zip::CompressionMethod::Deflated {
        let mut input = Window {
            file: window,
            start,
            len,
            pos: 0,
        };
        io(input.rewind())?;
        Some(flate2::bufread::DeflateDecoder::new(
            std::io::BufReader::with_capacity(256 << 10, input),
        ))
    } else {
        None
    };
    let mut hash = crc32fast::Hasher::new();
    let mut pos = 0;
    loop {
        let n = match &mut direct {
            Some(d) => d.read(&mut buf),
            None => entry.read(&mut buf),
        }
        .map_err(|_| Diagnostic::Invalid)?;
        if n == 0 {
            break;
        }
        pos += n as u64;
        if pos > size {
            return Err(Diagnostic::Invalid);
        }
        hash.update(&buf[..n]);
        io(file.write_all(&buf[..n]))?;
        if !progress(pos, size) {
            return Err(Diagnostic::Cancelled);
        }
    }
    if pos != size || hash.finalize() != crc || direct.is_some_and(|d| d.total_in() != len) {
        return Err(Diagnostic::Invalid);
    }
    if let Some((temp, target)) = cache {
        drop(file);
        file = temp.persist(target).map_err(|_| Diagnostic::Io)?;
    }
    io(file.rewind())?;
    Ok((Box::new(file), size, "scratch"))
}
/// Seekable ELF with bounded page caching.
pub struct PagedElf {
    file: Box<dyn Source>,
    cache: VecDeque<Cached>,
    rows: usize,
    /// Per-reader counters.
    pub metrics: Metrics,
    markers: Vec<(u64, Option<Isa>)>,
    /// Machine default. For stripped ARM32, pass Thumb explicitly where appropriate.
    pub isa: Isa,
    /// File-backed sections only.
    pub sections: Vec<Section>,
}
impl PagedElf {
    /// Stream a single ZIP member to scratch space, polling the callback every 256 KiB.
    pub fn open(
        path: impl AsRef<Path>,
        name: &str,
        max: u64,
        progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Self> {
        Self::open_with(path, name, max, Backing::Auto, progress)
    }
    /// Open with an explicit strategy.
    pub fn open_with(
        path: impl AsRef<Path>,
        name: &str,
        max: u64,
        strategy: Backing,
        progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Self> {
        let now = std::time::Instant::now();
        let (mut file, size, source) = backing(path.as_ref(), name, max, strategy, progress)?;
        let reader = ReadCache::new(&mut file);
        let obj = object::File::parse(&reader).map_err(|_| Diagnostic::Invalid)?;
        if !obj.is_little_endian() {
            return Err(Diagnostic::Architecture);
        }
        let isa = match obj.architecture() {
            object::Architecture::Aarch64 => Isa::Arm64,
            object::Architecture::Arm => Isa::Arm,
            object::Architecture::I386 => Isa::X86,
            object::Architecture::X86_64 => Isa::X64,
            object::Architecture::Riscv32 => Isa::RiscV32,
            object::Architecture::Riscv64 => Isa::RiscV64,
            _ => return Err(Diagnostic::Architecture),
        };
        let mut sections = Vec::new();
        let mut budget = 4 << 20usize;
        for s in obj.sections() {
            let Some((offset, bytes)) = s.file_range() else {
                continue;
            };
            let name = s.name().unwrap_or("");
            if name.len() > 4096 || name.len() + 96 > budget {
                return Err(Diagnostic::Limit);
            }
            budget -= name.len() + 96;
            if offset > size || bytes > size - offset || s.address().checked_add(bytes).is_none() {
                return Err(Diagnostic::Invalid);
            }
            sections.push(Section {
                name: name.into(),
                offset,
                address: s.address(),
                bytes,
                executable: s.kind() == object::SectionKind::Text,
            });
        }
        let mut markers = Vec::new();
        if isa == Isa::Arm {
            for s in obj
                .dynamic_symbols()
                .chain(obj.symbols())
                .filter(|s| !s.is_undefined())
            {
                let addr = s.address();
                let mode = match s.name().unwrap_or("").split('.').next().unwrap_or("") {
                    "$a" => Some(Isa::Arm),
                    "$t" => Some(Isa::Thumb),
                    "$d" => None,
                    _ if s.kind() == object::SymbolKind::Text => {
                        Some(if addr & 1 != 0 { Isa::Thumb } else { Isa::Arm })
                    }
                    _ => continue,
                };
                if markers.len() >= 1_000_000 {
                    return Err(Diagnostic::Limit);
                }
                markers.push((addr & !1, mode));
            }
            markers.sort_by_key(|r| r.0)
        }
        Ok(Self {
            cache: VecDeque::new(),
            rows: 8192,
            metrics: Metrics {
                open_us: now.elapsed().as_micros(),
                source,
                ..Default::default()
            },
            markers,
            file,
            isa,
            sections,
        })
    }
    /// Change the decoded-row budget. Zero disables caching.
    pub fn set_row_budget(&mut self, n: usize) {
        self.rows = n.min(32768);
        self.cache.clear()
    }
    /// Reuse pages and evict least recently used entries by decoded row count.
    pub fn cached_page(
        &mut self,
        offset: u64,
        mode: Option<Isa>,
        count: usize,
    ) -> Result<Arc<Page>> {
        if let Some(i) = self
            .cache
            .iter()
            .position(|x| (x.0, x.1, x.2) == (offset, mode, count))
        {
            self.metrics.hits += 1;
            let item = self.cache.remove(i).unwrap();
            let page = item.3.clone();
            self.cache.push_front(item);
            return Ok(page);
        }
        let now = std::time::Instant::now();
        let page = Arc::new(self.page(offset, mode, count)?);
        self.metrics.misses += 1;
        self.metrics.decode_us += now.elapsed().as_micros();
        if self.rows > 0 && page.rows.len() <= self.rows {
            while self.cache.len() >= 32
                || self.cache.iter().map(|x| x.3.rows.len()).sum::<usize>() + page.rows.len()
                    > self.rows
            {
                self.cache.pop_back();
            }
            self.cache.push_front((offset, mode, count, page.clone()));
        }
        Ok(page)
    }
    /// Warm the next page without blocking the UI thread.
    pub fn prefetch(
        reader: Arc<Mutex<Self>>,
        offset: u64,
        mode: Option<Isa>,
        count: usize,
    ) -> std::thread::JoinHandle<Result<()>> {
        std::thread::spawn(move || {
            reader
                .lock()
                .map_err(|_| Diagnostic::Io)?
                .cached_page(offset, mode, count)
                .map(drop)
        })
    }
    /// Decode a window. Select an explicit ARM state in a mixed section.
    pub fn page(&mut self, offset: u64, mode: Option<Isa>, count: usize) -> Result<Page> {
        if !(1..=4096).contains(&count) {
            return Err(Diagnostic::Limit);
        }
        let s = self
            .sections
            .iter()
            .find(|s| s.executable && offset >= s.offset && offset - s.offset < s.bytes)
            .ok_or(Diagnostic::Range)?;
        let isa = mode.unwrap_or(self.isa);
        if isa != self.isa && !(isa == Isa::Thumb && self.isa == Isa::Arm) {
            return Err(Diagnostic::Architecture);
        }
        let end = s.offset + s.bytes;
        let mut buf = vec![0; (end - offset).min(count as u64 * 16) as usize];
        self.file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| self.file.read_exact(&mut buf))
            .map_err(|_| Diagnostic::Io)?;
        let addr = s.address + (offset - s.offset);
        let rows = if isa == Isa::Arm && mode.is_none() {
            let i = self.markers.partition_point(|r| r.0 <= addr);
            let active = self.markers[..i].last().map_or(Some(isa), |r| r.1);
            let changes = self.markers[i..]
                .iter()
                .take_while(|r| r.0 - addr < buf.len() as u64)
                .map(|r| ((r.0 - addr) as usize, r.1));
            mixed_arm(&buf, addr, offset, count, None, active, changes)?
        } else {
            decode(&buf, isa, addr, offset, count)?
        };
        let next = rows
            .last()
            .map(|r| r.offset + r.bytes.len() as u64)
            .filter(|p| *p < end);
        Ok(Page { rows, next })
    }
    /// Filter by raw symbol before demangling only visible results.
    pub fn functions(
        &mut self,
        query: &str,
        skip: usize,
        limit: usize,
    ) -> Result<Vec<(String, u64, u64)>> {
        let cache = ReadCache::new(&mut self.file);
        let obj = object::File::parse(&cache).map_err(|_| Diagnostic::Invalid)?;
        Ok(obj
            .symbols()
            .chain(obj.dynamic_symbols())
            .filter(|s| s.kind() == object::SymbolKind::Text && !s.is_undefined())
            .filter_map(|s| Some((s.name().ok()?, s.address(), s.size())))
            .filter(|(n, _, _)| n.len() <= 4096 && n.contains(query))
            .skip(skip)
            .take(limit.min(1024))
            .map(|(n, a, b)| (demangle(n).unwrap_or_else(|| n.to_owned()), a, b))
            .collect())
    }
}
/// Grouped function index. Values reference the original table and retain sizes.
impl Native {
    /// Group functions by their demangled namespace or class.
    pub fn groups(&self) -> std::collections::BTreeMap<&str, Vec<usize>> {
        let mut out = std::collections::BTreeMap::<_, Vec<_>>::new();
        for (i, s) in self
            .symbols
            .iter()
            .enumerate()
            .filter(|(_, s)| s.function && s.origin != Origin::Import)
        {
            let label = s.display.as_deref().unwrap_or(&s.name);
            let key = label
                .split('(')
                .next()
                .unwrap_or("")
                .rsplit_once("::")
                .map_or("", |v| v.0);
            out.entry(key).or_default().push(i);
        }
        out
    }
    /// Align a hex selection to an instruction on a previously decoded page.
    pub fn row_at<'a>(&self, page: &'a Page, offset: u64) -> Option<&'a Instruction> {
        let i = page
            .rows
            .partition_point(|r| r.offset <= offset)
            .checked_sub(1)?;
        let row = &page.rows[i];
        (offset - row.offset < row.bytes.len() as u64).then_some(row)
    }
    /// Look up a virtual address in DWARF line programs. Source paths are labels only.
    pub fn source_line(&self, address: u64) -> Result<Option<(String, u64)>> {
        use gimli::{Dwarf, EndianSlice, LittleEndian};
        let d = Dwarf::load(|id: gimli::SectionId| -> Result<_> {
            let bytes = match self.sections.iter().find(|s| s.name == id.name()) {
                Some(s) if s.flags & 0x800 != 0 => return Err(Diagnostic::DebugInfo),
                Some(s) => range(&self.data, s.offset, s.bytes)?,
                None => &[],
            };
            Ok(EndianSlice::new(bytes, LittleEndian))
        })?;
        let err = |_| Diagnostic::DebugInfo;
        let mut units = d.units();
        let mut remaining = 2_000_000;
        while let Some(h) = units.next().map_err(err)? {
            let unit = d.unit(h).map_err(err)?;
            let Some(program) = unit.line_program.clone() else {
                continue;
            };
            let mut rows = program.rows();
            let mut prev = None;
            while let Some((header, r)) = rows.next_row().map_err(err)? {
                if remaining == 0 {
                    return Err(Diagnostic::Limit);
                }
                remaining -= 1;
                if r.address() > address && prev.is_some() {
                    return Ok(prev);
                }
                if r.end_sequence() {
                    prev = None;
                    continue;
                }
                if r.address() <= address {
                    prev = None;
                    if let (Some(file), Some(line)) = (r.file(header), r.line()) {
                        let s = d.attr_string(&unit, file.path_name()).map_err(err)?;
                        prev = Some((String::from_utf8_lossy(s.slice()).into_owned(), line.get()));
                    }
                }
            }
        }
        Ok(None)
    }
}
/// Short offline descriptions for common library symbols.
pub fn symbol_help(name: &str) -> Option<&'static str> {
    Some(match name.split('@').next()? {
        "malloc" => "Allocate a block of memory",
        "calloc" => "Allocate zero-filled elements",
        "realloc" => "Resize an allocation",
        "free" => "Release an allocation",
        "memcpy" => "Copy non-overlapping bytes",
        "memmove" => "Copy possibly overlapping bytes",
        "memset" => "Fill a memory range",
        "strlen" => "Count bytes before the terminating zero",
        "strcmp" => "Compare two C strings",
        "open" => "Open a file descriptor",
        "close" => "Release a file descriptor",
        "read" => "Read bytes from a file descriptor",
        "write" => "Write bytes to a file descriptor",
        "pthread_create" => "Start a thread",
        "pthread_join" => "Wait for a thread",
        "JNI_OnLoad" => "JNI initialization callback",
        "__android_log_print" => "Write a formatted Android log message",
        _ => return None,
    })
}
impl Instruction {
    /// Short description based on instruction family.
    pub fn help(&self) -> &'static str {
        match self.category {
            "branch" => "Transfer control to a target",
            "call" => "Call a subroutine",
            "return" => "Return to the caller",
            "load" => "Read from memory",
            "store" => "Write to memory",
            "transfer" => "Move data or form an address",
            "compare" => "Compare operands",
            "arithmetic" => "Perform arithmetic",
            "nop" => "No operation",
            "data" | "unknown" => "Raw bytes",
            _ => "No description available",
        }
    }
}

/// A resumable executable window from a previously inspected APK.
/// Keep these coordinates with the corresponding APK identity.
#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize)]
pub struct WindowHint {
    /// ELF offset within the expanded member.
    pub offset: u64,
    /// Address of the first instruction.
    pub address: u64,
    /// Exclusive end of executable region.
    pub end: u64,
    /// Instruction set at the selected location.
    pub isa: Isa,
}
impl PagedElf {
    /// Save the first executable text location for the next session.
    pub fn first_window(&self, mode: Option<Isa>) -> Result<WindowHint> {
        let section = self
            .sections
            .iter()
            .find(|s| s.name == ".text" && s.executable)
            .ok_or(Diagnostic::Range)?;
        let isa = mode.unwrap_or(self.isa);
        if isa != self.isa && !(self.isa == Isa::Arm && isa == Isa::Thumb) {
            return Err(Diagnostic::Architecture);
        }
        Ok(WindowHint {
            offset: section.offset,
            address: section.address,
            end: section.offset + section.bytes,
            isa,
        })
    }
    /// Preview a known window before metadata indexing. A prefix read cannot
    /// certify a whole member CRC. The caller must verify the saved APK identity.
    pub fn preview_window(
        path: impl AsRef<Path>,
        member: &str,
        hint: WindowHint,
        count: usize,
        mut progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Page> {
        if !(1..=4096).contains(&count) {
            return Err(Diagnostic::Limit);
        }
        let mut zip = zip::ZipArchive::new(std::io::BufReader::with_capacity(
            262144,
            io(File::open(path))?,
        ))
        .map_err(|_| Diagnostic::Invalid)?;
        if zip.has_duplicate_names() {
            return Err(Diagnostic::Member);
        }
        let mut file = zip.by_name(member).map_err(|_| Diagnostic::Member)?;
        if hint.end > file.size() || hint.offset >= hint.end || hint.end > 512 << 20 {
            return Err(Diagnostic::Range);
        }
        let len = (hint.end - hint.offset).min(count as u64 * 16);
        hint.address.checked_add(len).ok_or(Diagnostic::Range)?;
        let mut buf = vec![0u8; 262144];
        let mut at = 0;
        while at < hint.offset {
            if !progress(at, hint.offset + len) {
                return Err(Diagnostic::Cancelled);
            }
            let n = (hint.offset - at).min(buf.len() as u64) as usize;
            io(file.read_exact(&mut buf[..n]))?;
            at += n as u64;
        }
        buf.truncate(len as usize);
        io(file.read_exact(&mut buf))?;
        if !progress(at + len, at + len) {
            return Err(Diagnostic::Cancelled);
        }
        let rows = decode(&buf, hint.isa, hint.address, hint.offset, count)?;
        let next = rows
            .last()
            .map(|r| r.offset + r.bytes.len() as u64)
            .filter(|&v| v < hint.end);
        Ok(Page { rows, next })
    }
    /// Open independent members with up to two workers in selection order.
    pub fn open_pair(path: &Path, names: [&str; 2], max_total: u64) -> Result<[Self; 2]> {
        std::thread::scope(|s| {
            let open = |name| Self::open(path, name, max_total / 2, |_, _| true);
            let a = s.spawn(move || open(names[0]));
            let b = open(names[1]);
            Ok([a.join().map_err(|_| Diagnostic::Io)??, b?])
        })
    }
}
