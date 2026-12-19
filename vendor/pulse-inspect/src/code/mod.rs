//! Bounded, read-only ELF navigation. File offsets and virtual addresses are distinct.
mod decode;
mod navigation;
mod paged;
pub use decode::{Instruction, Token, TokenKind, decode};
use goblin::elf::{Elf, header::*, program_header::PT_LOAD, section_header::SHT_NOBITS, sym::*};
pub use navigation::{Location, Navigation, PageJob};
pub use paged::{Backing, Metrics, PagedElf, Section, WindowHint, symbol_help};
use serde::Serialize;
use std::{
    collections::VecDeque,
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex},
};
/// Localizable diagnostic code. Details from input files are never executed.
#[derive(Debug, Clone, Copy, thiserror::Error, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Diagnostic {
    /// Input unavailable.
    #[error("could not read file")]
    Io,
    /// Missing or duplicate member.
    #[error("missing or ambiguous APK member")]
    Member,
    /// Invalid binary.
    #[error("invalid ELF or damaged APK member")]
    Invalid,
    /// Unrecognized instruction set.
    #[error("unsupported architecture or byte order")]
    Architecture,
    /// Invalid position.
    #[error("unmapped or unaligned address")]
    Range,
    /// Too much work requested.
    #[error("inspection limit exceeded")]
    Limit,
    /// Interrupted worker.
    #[error("inspection cancelled")]
    Cancelled,
    /// Invalid DWARF.
    #[error("invalid or unsupported DWARF")]
    DebugInfo,
}
/// Result of a native view operation.
pub type Result<T> = std::result::Result<T, Diagnostic>;
/// Instruction set including the two ARM32 execution states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
pub enum Isa {
    /// AArch64.
    Arm64,
    /// A32.
    Arm,
    /// T32.
    Thumb,
    /// IA32.
    X86,
    /// AMD64.
    X64,
    /// RV32 including compressed instructions.
    RiscV32,
    /// RV64 including compressed instructions.
    RiscV64,
}
/// ELF file header summary.
#[derive(Debug, Serialize)]
pub struct Header {
    /// Instruction set.
    pub isa: Isa,
    /// ELF class.
    pub bits: u8,
    /// ELF machine.
    pub machine: u16,
    /// Object type.
    pub kind: u16,
    /// Entry virtual address.
    pub entry: u64,
    /// Architecture flags.
    pub flags: u32,
    /// ELF OS ABI.
    pub os_abi: u8,
    /// Library name if present.
    pub soname: Option<String>,
    /// Dynamic dependencies.
    pub needed: Vec<String>,
}
/// ELF section or program segment.
#[derive(Debug, Serialize)]
pub struct Region {
    /// Section name or segment label.
    pub name: String,
    /// Section or program type.
    pub kind: u32,
    /// File offset.
    pub offset: u64,
    /// Virtual address.
    pub address: u64,
    /// Stored bytes, zero for NOBITS.
    pub bytes: u64,
    /// Size in memory.
    pub memory: u64,
    /// Raw flags.
    pub flags: u64,
    /// Alignment in bytes.
    pub alignment: u64,
}
/// ELF symbol origin.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum Origin {
    /// Undefined dynamic symbol.
    Import,
    /// Visible dynamic definition.
    Export,
    /// Local or static table.
    Internal,
}
/// A symbol with file coordinates if defined.
#[derive(Debug, Serialize)]
pub struct Symbol {
    /// Exact ELF name.
    pub name: String,
    /// Demangled name, if recognized.
    pub display: Option<String>,
    /// Dynamic role.
    pub origin: Origin,
    /// Function symbol.
    pub function: bool,
    /// ELF binding.
    pub binding: u8,
    /// ELF visibility.
    pub visibility: u8,
    /// Virtual address with ARM Thumb bit normalized.
    pub address: u64,
    /// Size from symbol table, sometimes zero.
    pub size: u64,
    /// Instruction set at the definition.
    pub isa: Isa,
}
/// Decode Rust and Itanium C++ names. Ambiguous legacy Rust names require a Rust hash.
pub fn demangle(name: &str) -> Option<String> {
    if name.len() > 4096 {
        return None;
    }
    if let Ok(v) = rustc_demangle::try_demangle(name)
        && (name.starts_with("_R") || name.rsplit_once("17h").is_some_and(|(_, s)| s.len() == 17))
    {
        return Some(format!("{v:#}"));
    }
    cpp_demangle::Symbol::new(name).ok()?.demangle().ok()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key(u64, Isa, usize, bool);
type Cache = VecDeque<(Key, Arc<Page>)>;
/// Instructions with an exact continuation cursor in file coordinates.
#[derive(Debug, Serialize)]
pub struct Page {
    /// Rendered rows.
    pub rows: Vec<Instruction>,
    /// Next file offset, absent at end of region.
    pub next: Option<u64>,
}
/// One library and a small LRU of decoded pages.
pub struct Native {
    data: Vec<u8>,
    /// Header fields.
    pub header: Header,
    /// ELF section headers.
    pub sections: Vec<Region>,
    /// Program headers.
    pub segments: Vec<Region>,
    /// Symbol table entries sorted by address.
    pub symbols: Vec<Symbol>,
    cache: Mutex<Cache>,
}
fn range(b: &[u8], p: u64, n: u64) -> Result<&[u8]> {
    let z = p
        .checked_add(n)
        .filter(|z| *z <= b.len() as u64)
        .ok_or(Diagnostic::Range)?;
    Ok(&b[p as usize..z as usize])
}
impl Native {
    /// Read one selected member from a seekable APK, leaving other payloads compressed.
    pub fn from_apk(path: impl AsRef<Path>, member: &str, max: usize) -> Result<Self> {
        let file = std::fs::File::open(path).map_err(|_| Diagnostic::Io)?;
        let mut zip = zip::ZipArchive::new(std::io::BufReader::with_capacity(128 << 10, file))
            .map_err(|_| Diagnostic::Invalid)?;
        let mut src = zip.by_name(member).map_err(|_| Diagnostic::Member)?;
        let n = src.size();
        if n > max as u64 || n > 512 << 20 {
            return Err(Diagnostic::Limit);
        }
        let mut bytes = Vec::with_capacity(n as usize + 1);
        (&mut src)
            .take(n + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| Diagnostic::Invalid)?;
        if bytes.len() as u64 != n {
            return Err(Diagnostic::Invalid);
        }
        Self::parse(bytes)
    }
    /// Parse an owned little-endian ELF. No memory mapping or library loading.
    pub fn parse(data: Vec<u8>) -> Result<Self> {
        if data.len() > 512 << 20 {
            return Err(Diagnostic::Limit);
        }
        let elf = Elf::parse(&data).map_err(|_| Diagnostic::Invalid)?;
        if !elf.little_endian {
            return Err(Diagnostic::Architecture);
        }
        let h = &elf.header;
        let isa = match (h.e_machine, elf.is_64) {
            (EM_ARM, false) => Isa::Arm,
            (EM_AARCH64, true) => Isa::Arm64,
            (EM_386, false) => Isa::X86,
            (EM_X86_64, true) => Isa::X64,
            (EM_RISCV, true) => Isa::RiscV64,
            (EM_RISCV, false) => Isa::RiscV32,
            _ => return Err(Diagnostic::Architecture),
        };
        if elf.libraries.len() > 4096
            || elf.libraries.iter().any(|s| s.len() > 4096)
            || elf.syms.len() + elf.dynsyms.len() > 1_000_000
        {
            return Err(Diagnostic::Limit);
        }
        let header = Header {
            isa,
            bits: if elf.is_64 { 64 } else { 32 },
            machine: h.e_machine,
            kind: h.e_type,
            entry: h.e_entry,
            flags: h.e_flags,
            os_abi: h.e_ident[EI_OSABI],
            soname: elf.soname.map(str::to_owned),
            needed: elf.libraries.iter().map(|s| s.to_string()).collect(),
        };
        let mut sections = Vec::new();
        let mut budget = 64usize << 20;
        for s in &elf.section_headers {
            let bytes = if s.sh_type == SHT_NOBITS || s.sh_type == 0 {
                0
            } else {
                s.sh_size
            };
            if bytes > 0 {
                range(&data, s.sh_offset, bytes)?;
            }
            let name = elf.shdr_strtab.get_at(s.sh_name).unwrap_or_default();
            if name.len() > 4096 {
                return Err(Diagnostic::Limit);
            }
            budget = budget.checked_sub(name.len()).ok_or(Diagnostic::Limit)?;
            sections.push(Region {
                name: name.into(),
                kind: s.sh_type,
                offset: s.sh_offset,
                address: s.sh_addr,
                bytes,
                memory: s.sh_size,
                flags: s.sh_flags,
                alignment: s.sh_addralign,
            });
        }
        let mut segments = vec![];
        for p in &elf.program_headers {
            if p.p_type == PT_LOAD && p.p_filesz > p.p_memsz {
                return Err(Diagnostic::Invalid);
            }
            if p.p_filesz > 0 {
                range(&data, p.p_offset, p.p_filesz)?;
            }
            segments.push(Region {
                name: goblin::elf::program_header::pt_to_str(p.p_type).into(),
                kind: p.p_type,
                offset: p.p_offset,
                address: p.p_vaddr,
                bytes: p.p_filesz,
                memory: p.p_memsz,
                flags: p.p_flags as u64,
                alignment: p.p_align,
            });
        }
        let mut symbols = vec![];
        for (table, strings, dynamic) in [
            (&elf.dynsyms, &elf.dynstrtab, true),
            (&elf.syms, &elf.strtab, false),
        ] {
            for s in table.iter() {
                let Some(name) = strings.get_at(s.st_name).filter(|s| !s.is_empty()) else {
                    continue;
                };
                if name.len() > 4096 {
                    continue;
                }
                let origin = if !dynamic {
                    Origin::Internal
                } else if s.st_shndx == 0 {
                    Origin::Import
                } else if matches!(s.st_visibility(), 0 | 3) && s.st_bind() != STB_LOCAL {
                    Origin::Export
                } else {
                    Origin::Internal
                };
                let function = matches!(s.st_type(), STT_FUNC | STT_GNU_IFUNC);
                let thumb = isa == Isa::Arm && function && s.st_value & 1 == 1;
                let display = demangle(name);
                budget = budget
                    .checked_sub(96 + name.len() + display.as_ref().map_or(0, String::len))
                    .ok_or(Diagnostic::Limit)?;
                symbols.push(Symbol {
                    name: name.into(),
                    display,
                    origin,
                    function,
                    binding: s.st_bind(),
                    visibility: s.st_visibility(),
                    address: s.st_value - u64::from(thumb),
                    size: s.st_size,
                    isa: if thumb { Isa::Thumb } else { isa },
                });
            }
        }
        symbols.sort_by_key(|s| s.address);
        Ok(Self {
            data,
            header,
            sections,
            segments,
            symbols,
            cache: Mutex::default(),
        })
    }
    /// Map file-backed bytes only. BSS has no file offsets.
    pub fn offset(&self, address: u64) -> Option<u64> {
        self.segments
            .iter()
            .filter(|s| s.kind == PT_LOAD)
            .find_map(|s| {
                s.offset
                    .checked_add(address.checked_sub(s.address).filter(|d| *d < s.bytes)?)
            })
    }
    /// Map a file offset to a virtual address.
    pub fn address(&self, offset: u64) -> Option<u64> {
        self.segments
            .iter()
            .filter(|s| s.kind == PT_LOAD)
            .find_map(|s| {
                s.address
                    .checked_add(offset.checked_sub(s.offset).filter(|d| *d < s.bytes)?)
            })
    }
    /// Raw bytes for a synchronized hex view.
    pub fn hex(&self, offset: u64, n: usize) -> Result<&[u8]> {
        if n > 65536 {
            return Err(Diagnostic::Limit);
        }
        range(&self.data, offset, n as u64)
    }
    /// Filter and paginate raw or demangled names.
    pub fn find(&self, query: &str, functions: bool, start: usize, count: usize) -> Vec<&Symbol> {
        self.symbols
            .iter()
            .filter(|s| {
                (!functions || s.function)
                    && (s.name.contains(query)
                        || s.display.as_ref().is_some_and(|d| d.contains(query)))
            })
            .skip(start)
            .take(count.min(4096))
            .collect()
    }
    /// Read a page starting at a symbol or continuation offset. An explicit ARM mode overrides symbol inference.
    pub fn page(&self, offset: u64, mode: Option<Isa>, count: usize) -> Result<Arc<Page>> {
        self.page_inner(offset, mode, count, None)
    }
    fn page_inner(
        &self,
        offset: u64,
        mode: Option<Isa>,
        count: usize,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Arc<Page>> {
        if !(1..=4096).contains(&count) {
            return Err(Diagnostic::Limit);
        }
        let addr = self.address(offset).ok_or(Diagnostic::Range)?;
        let default = self.header.isa;
        let isa = if default == Isa::Arm {
            let i = self.symbols.partition_point(|s| s.address <= addr);
            mode.unwrap_or_else(|| {
                self.symbols[..i]
                    .iter()
                    .rev()
                    .find(|s| {
                        s.function
                            && s.origin != Origin::Import
                            && (s.address == addr || addr - s.address < s.size)
                    })
                    .map_or(default, |s| s.isa)
            })
        } else {
            mode.unwrap_or(default)
        };
        if isa != default && !(default == Isa::Arm && isa == Isa::Thumb) {
            return Err(Diagnostic::Architecture);
        }
        let key = Key(offset, isa, count, mode.is_none());
        {
            let mut cache = self.cache.lock().unwrap();
            if let Some(i) = cache.iter().position(|(k, _)| *k == key) {
                let hit = cache.remove(i).unwrap();
                let page = hit.1.clone();
                cache.push_front(hit);
                return Ok(page);
            }
        }
        let seg = self
            .segments
            .iter()
            .find(|s| {
                s.kind == PT_LOAD
                    && s.flags & 1 != 0
                    && offset >= s.offset
                    && offset - s.offset < s.bytes
            })
            .ok_or(Diagnostic::Range)?;
        let end = self
            .sections
            .iter()
            .find(|s| s.flags & 4 != 0 && offset >= s.offset && offset - s.offset < s.bytes)
            .map_or(seg.offset + seg.bytes, |s| {
                (s.offset + s.bytes).min(seg.offset + seg.bytes)
            });
        let bytes = range(&self.data, offset, (end - offset).min(16 * count as u64))?;
        let rows = if default == Isa::Arm && mode.is_none() {
            let marker = |s: &Symbol| match s.name.split('.').next()? {
                "$a" => Some(Some(Isa::Arm)),
                "$t" => Some(Some(Isa::Thumb)),
                "$d" => Some(None),
                _ if s.function && s.origin != Origin::Import => Some(Some(s.isa)),
                _ => None,
            };
            let i = self.symbols.partition_point(|s| s.address <= addr);
            let active = self.symbols[..i]
                .iter()
                .rev()
                .find_map(marker)
                .unwrap_or(Some(isa));
            let changes = self.symbols[i..]
                .iter()
                .take_while(|s| s.address - addr < bytes.len() as u64)
                .filter_map(|s| Some(((s.address - addr) as usize, marker(s)?)));
            mixed_arm(bytes, addr, offset, count, cancel, active, changes)?
        } else {
            decode::checked(bytes, isa, addr, offset, count, cancel)?
        };
        let next = rows
            .last()
            .map(|r| r.offset + r.bytes.len() as u64)
            .filter(|n| *n < end);
        let result = Arc::new(Page { rows, next });
        let mut cache = self.cache.lock().unwrap();
        cache.push_front((key, result.clone()));
        while cache.len() > 16 || cache.iter().map(|(_, p)| p.rows.len()).sum::<usize>() > 8192 {
            cache.pop_back();
        }
        Ok(result)
    }
    /// Read DWARF compilation-unit names and header versions, leaving compressed sections untouched.
    pub fn dwarf(&self, limit: usize) -> Result<Vec<(u16, String)>> {
        use gimli::{Dwarf, EndianSlice, LittleEndian};
        let d = Dwarf::load(|id: gimli::SectionId| -> Result<_> {
            let bytes = if let Some(s) = self.sections.iter().find(|s| s.name == id.name()) {
                if s.flags & 0x800 != 0 {
                    return Err(Diagnostic::DebugInfo);
                }
                range(&self.data, s.offset, s.bytes)?
            } else {
                &[]
            };
            Ok(EndianSlice::new(bytes, LittleEndian))
        })?;
        let mut units = d.units();
        let mut out = vec![];
        while out.len() < limit.min(4096) {
            let Some(h) = units.next().map_err(|_| Diagnostic::DebugInfo)? else {
                break;
            };
            let version = h.version();
            let u = d.unit(h).map_err(|_| Diagnostic::DebugInfo)?;
            let name = u
                .name
                .map(|n| {
                    String::from_utf8_lossy(&n.slice()[..n.slice().len().min(4096)]).into_owned()
                })
                .unwrap_or_default();
            out.push((version, name));
        }
        Ok(out)
    }
    /// Incrementally write a section to a caller-provided sink.
    pub fn stream(&self, section: usize, mut writer: impl Write) -> Result<()> {
        let s = self.sections.get(section).ok_or(Diagnostic::Range)?;
        for chunk in range(&self.data, s.offset, s.bytes)?.chunks(65536) {
            writer.write_all(chunk).map_err(|_| Diagnostic::Io)?;
        }
        Ok(())
    }
}

/// Framework context and associated paths for a selected ELF.
#[derive(Debug, Serialize)]
pub struct Framework {
    /// Library role inferred from the filename.
    pub role: &'static str,
    /// Other entries to open when present.
    pub related: Vec<String>,
    /// Embedded Flutter SDK and engine hints.
    pub versions: Vec<crate::VersionInfo>,
    /// Dart snapshot names, virtual addresses and sizes.
    pub snapshots: Vec<(String, u64, u64)>,
    /// Build identifier if available.
    pub build_id: Option<String>,
}
impl Native {
    /// Summarize the role of a library. Related paths are suggestions for a GUI.
    pub fn framework(&self, path: &str) -> Framework {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut versions = Vec::new();
        let (role, related) = match name {
            "libapp.so"
                if self
                    .symbols
                    .iter()
                    .any(|s| s.name.contains("DartIsolateSnapshot")) =>
            {
                (
                    "Flutter AOT",
                    vec![
                        format!("{dir}/libflutter.so"),
                        "assets/flutter_assets/AssetManifest.bin".into(),
                    ],
                )
            }
            "libflutter.so" => {
                crate::version::flutter(&self.data, path, &mut versions);
                (
                    "Flutter engine",
                    vec![
                        format!("{dir}/libapp.so"),
                        "assets/flutter_assets/kernel_blob.bin".into(),
                    ],
                )
            }
            "libil2cpp.so" => (
                "Unity IL2CPP",
                vec![
                    format!("{dir}/libunity.so"),
                    "assets/bin/Data/Managed/Metadata/global-metadata.dat".into(),
                ],
            ),
            "libunity.so" => (
                "Unity player",
                vec![
                    format!("{dir}/libil2cpp.so"),
                    "assets/bin/Data/globalgamemanagers".into(),
                    "assets/bin/Data/data.unity3d".into(),
                ],
            ),
            _ => ("native library", vec![]),
        };
        let snapshots = self
            .symbols
            .iter()
            .filter(|s| s.name.starts_with("_kDart") && s.name.contains("Snapshot"))
            .map(|s| (s.name.clone(), s.address, s.size))
            .collect();
        let build_id = self
            .sections
            .iter()
            .find(|s| s.name == ".note.gnu.build-id")
            .and_then(|s| range(&self.data, s.offset, s.bytes).ok())
            .and_then(|b| {
                if b.len() < 16 || b[12..16] != *b"GNU\0" || b[8..12] != 3u32.to_le_bytes() {
                    return None;
                }
                let n = u32::from_le_bytes(b[4..8].try_into().ok()?) as usize;
                (n <= 64)
                    .then(|| b.get(16..16 + n))
                    .flatten()
                    .map(|v| v.iter().map(|b| format!("{b:02x}")).collect())
            });
        Framework {
            role,
            related,
            versions,
            snapshots,
            build_id,
        }
    }
}

fn mixed_arm(
    bytes: &[u8],
    addr: u64,
    offset: u64,
    count: usize,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    mut active: Option<Isa>,
    changes: impl Iterator<Item = (usize, Option<Isa>)>,
) -> Result<Vec<Instruction>> {
    let mut start = 0;
    let mut out = Vec::new();
    for (end, next) in changes.chain([(bytes.len(), None)]) {
        if end > start {
            let raw = &bytes[start..end];
            let pos = start as u64;
            if let Some(state) = active {
                out.extend(decode::checked(
                    raw,
                    state,
                    addr + pos,
                    offset + pos,
                    count - out.len(),
                    cancel,
                )?);
            } else {
                for (j, b) in raw.chunks(4).take(count - out.len()).enumerate() {
                    let at = pos + (j * 4) as u64;
                    out.push(decode::data(b, addr + at, offset + at));
                }
            }
            if out.len() == count {
                break;
            }
        }
        active = next;
        start = end;
    }
    Ok(out)
}
