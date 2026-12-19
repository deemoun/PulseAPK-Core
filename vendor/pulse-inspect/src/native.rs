//! Read-only ELF inspection of APK native libraries.
use crate::{Category, Entry, library};
use apkscope::{Apk, Limits};
use goblin::elf::{Elf, header::*, note::NT_GNU_BUILD_ID, program_header::PT_LOAD};
use serde::Serialize;
use std::collections::BTreeSet;

/// Per-library report. A failure is isolated to this archive member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NativeLibrary {
    /// Full APK entry name.
    pub path: String,
    /// Directory name under lib/.
    pub abi: String,
    /// File name, independent of the optional ELF SONAME.
    pub name: String,
    /// Compressed bytes in the archive.
    pub packed: u64,
    /// Declared uncompressed size.
    pub unpacked: u64,
    /// ELF metadata or a reason why it could not be read.
    pub inspection: NativeInspection,
}
/// Outcome of reading one native entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
#[non_exhaustive]
pub enum NativeInspection {
    /// Parsed ELF dynamic object.
    Parsed(ElfInfo),
    /// Input failed validation.
    Invalid {
        /// Human-readable reason.
        reason: String,
    },
    /// Entry was left unread because a budget was reached.
    Skipped {
        /// Budget that prevented inspection.
        reason: String,
    },
}
/// Metadata derived from ELF bytes, independent of directory naming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ElfInfo {
    /// Raw ELF e_machine.
    pub machine: u16,
    /// Readable machine name.
    pub architecture: String,
    /// ELF class (32 or 64).
    pub bits: u8,
    /// ELF data encoding.
    pub little_endian: bool,
    /// None for an unrecognized ABI directory.
    pub abi_matches: Option<bool>,
    /// DT_SONAME, when present.
    pub soname: Option<String>,
    /// Distinct direct DT_NEEDED entries in lexical order.
    pub needed: Vec<String>,
    /// GNU build ID, if supplied by a program note.
    pub build_id: Option<String>,
    /// Smallest PT_LOAD p_align. Does not establish installability.
    pub min_load_alignment: u64,
    /// Named undefined dynamic symbols.
    pub imports: BTreeSet<String>,
    /// Defined global or weak externally visible dynamic symbols.
    pub exports: BTreeSet<String>,
    /// Some symbol names exceeded the report budget.
    pub symbols_truncated: bool,
    /// Hash of the uncompressed ELF.
    pub sha256: String,
    /// Dart VM / isolate snapshot symbol names and declared byte sizes.
    pub dart_snapshots: std::collections::BTreeMap<String, u64>,
}
impl NativeLibrary {
    /// Borrow the metadata for successfully parsed objects.
    pub fn elf(&self) -> Option<&ElfInfo> {
        match &self.inspection {
            NativeInspection::Parsed(info) => Some(info),
            _ => None,
        }
    }
}

fn parse(
    data: &[u8],
    abi: &str,
    budget: &mut usize,
    mut local: usize,
) -> Result<ElfInfo, &'static str> {
    let elf = Elf::parse(data).map_err(|_| "invalid ELF")?;
    if elf.header.e_type != ET_DYN {
        return Err("expected ET_DYN");
    }
    let mut alignment = None;
    for p in elf.program_headers.iter().filter(|p| p.p_type == PT_LOAD) {
        if p.p_filesz > p.p_memsz
            || p.p_offset
                .checked_add(p.p_filesz)
                .is_none_or(|end| end > data.len() as u64)
        {
            return Err("invalid load segment");
        }
        alignment = Some(alignment.map_or(p.p_align, |a: u64| a.min(p.p_align)));
    }
    let machine = elf.header.e_machine;
    let bits = if elf.is_64 { 64 } else { 32 };
    let expected = match abi {
        "arm64-v8a" => Some((EM_AARCH64, 64)),
        "armeabi-v7a" | "armeabi" => Some((EM_ARM, 32)),
        "x86" => Some((EM_386, 32)),
        "x86_64" => Some((EM_X86_64, 64)),
        "riscv64" => Some((EM_RISCV, 64)),
        _ => None,
    };
    if elf.libraries.len() > 1024
        || elf.libraries.iter().any(|s| s.len() > 512)
        || elf.soname.is_some_and(|s| s.len() > 512)
    {
        return Err("oversized dynamic metadata");
    }
    let build_id = elf
        .iter_note_headers(data)
        .into_iter()
        .flatten()
        .take(256)
        .filter_map(Result::ok)
        .find(|n| {
            n.n_type == NT_GNU_BUILD_ID && n.name == "GNU" && (1..=64).contains(&n.desc.len())
        })
        .map(|n| n.desc.iter().map(|b| format!("{b:02x}")).collect());
    let needed = elf
        .libraries
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect();
    use sha2::{Digest, Sha256};
    let mut dart_snapshots = std::collections::BTreeMap::new();
    let mut imports = BTreeSet::new();
    let mut exports = BTreeSet::new();
    let mut symbols_truncated = false;

    for sym in elf.dynsyms.iter() {
        if !matches!(sym.st_bind(), 1 | 2 | 10) {
            continue;
        }
        let set = if sym.st_shndx == 0 {
            &mut imports
        } else if matches!(sym.st_visibility(), 0 | 3) {
            &mut exports
        } else {
            continue;
        };
        let Some(name) = elf.dynstrtab.get_at(sym.st_name) else {
            continue;
        };
        if name.is_empty() || set.contains(name) {
            continue;
        }
        if sym.st_shndx != 0
            && matches!(
                name,
                "_kDartIsolateSnapshotData"
                    | "_kDartIsolateSnapshotInstructions"
                    | "_kDartVmSnapshotData"
                    | "_kDartVmSnapshotInstructions"
            )
        {
            dart_snapshots.insert(name.to_string(), sym.st_size);
        }
        let cost = name.len() + 64;
        if cost > local || cost > *budget || name.len() > 4096 {
            symbols_truncated = true;
            continue;
        }
        local -= cost;
        *budget -= cost;
        set.insert(name.to_owned());
    }
    Ok(ElfInfo {
        dart_snapshots,
        sha256: Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        imports,
        exports,
        symbols_truncated,
        machine,
        architecture: match machine {
            EM_AARCH64 => "AArch64",
            EM_ARM => "ARM",
            EM_386 => "x86",
            EM_X86_64 => "x86_64",
            EM_RISCV => "RISC-V",
            _ => "unknown",
        }
        .into(),
        bits,
        little_endian: elf.little_endian,
        abi_matches: expected.map(|e| elf.little_endian && e == (machine, bits)),
        soname: elf.soname.map(str::to_owned),
        needed,
        build_id,
        min_load_alignment: alignment.ok_or("missing load segment")?,
    })
}

pub(crate) fn scan(
    apk: &Apk<'_>,
    entries: &[Entry],
    limits: Limits,
    inspector: &crate::Inspector,
    progress: &mut impl FnMut(crate::Progress) -> bool,
    versions: &mut Vec<crate::VersionInfo>,
) -> Result<Vec<NativeLibrary>, crate::Error> {
    let per_file = inspector.max_library_bytes;
    let mut remaining = inspector.max_native_bytes;
    let mut budget = inspector.max_symbols_bytes;
    let total = entries
        .iter()
        .filter(|e| e.category == Category::Native)
        .count();
    let mut buf = Vec::new();
    entries
        .iter()
        .filter(|e| e.category == Category::Native)
        .enumerate()
        .map(|(i, e)| {
            if !progress(crate::Progress::Native(i, total)) {
                return Err(crate::Error::Cancelled);
            }
            let (abi, name) = library(&e.path).expect("classified library");
            let cost = e.packed.max(e.unpacked);
            let inspection = if cost > per_file || cost > remaining {
                NativeInspection::Skipped {
                    reason: if cost > per_file {
                        "per-library limit"
                    } else {
                        "total native limit"
                    }
                    .into(),
                }
            } else {
                remaining -= cost;
                let outcome = crate::version::payload(apk, &e.path, limits, cost, &mut buf)
                    .ok_or("unreadable payload, size or CRC mismatch")
                    .and_then(|data| {
                        let info = parse(&data, abi, &mut budget, inspector.max_symbols_bytes / 8)?;
                        if name == "libflutter.so" {
                            crate::version::flutter(&data, &e.path, versions);
                        }
                        Ok(info)
                    });
                match outcome {
                    Ok(info) => NativeInspection::Parsed(info),
                    Err(reason) => NativeInspection::Invalid {
                        reason: reason.into(),
                    },
                }
            };
            Ok(NativeLibrary {
                path: e.path.clone(),
                name: name.into(),
                abi: abi.into(),
                packed: e.packed,
                unpacked: e.unpacked,
                inspection,
            })
        })
        .collect()
}
