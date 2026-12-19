//! Terminal frontend for pulse-inspect.
#![forbid(unsafe_code)]
use clap::{Arg, ArgAction, Command, value_parser};
use pulse_inspect::{Category, Report};
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

fn print_report(out: &mut impl Write, r: &Report, top: usize) -> io::Result<()> {
    let m = &r.manifest;
    writeln!(out, "Package: {}", m.package.escape_debug())?;
    if let Some(s) = &m.split {
        writeln!(out, "Split: {}", s.escape_debug())?
    }
    let num = |n: Option<i64>| n.map_or_else(|| "-".into(), |n| n.to_string());
    writeln!(
        out,
        "Version: {} (code {})",
        m.version_name.as_deref().unwrap_or("-").escape_debug(),
        m.version_code.map_or_else(|| "-".into(), |v| v.to_string())
    )?;
    writeln!(
        out,
        "SDK: min {} / target {}",
        num(m.min_sdk.map(i64::from)),
        num(m.target_sdk.map(i64::from))
    )?;
    writeln!(
        out,
        "APK: {} bytes, {} files, {} DEX",
        r.apk_bytes,
        r.total.files,
        r.files(Category::Dex).count()
    )?;
    writeln!(out, "\nTechnology hints")?;
    if r.detections.is_empty() {
        writeln!(out, "  No matching markers")?;
    }
    for d in &r.detections {
        writeln!(out, "  {} ({:?})", d.technology, d.confidence)?;
        for (signal, s) in d.signals.iter().zip(&d.evidence) {
            writeln!(out, "    {signal}: {}", s.escape_debug())?;
        }
    }
    for (sdk, paths) in &r.explorer.sdks {
        writeln!(out, "SDK: {sdk} {paths:?}")?;
    }
    if !r.explorer.incomplete.is_empty() {
        writeln!(out, "Incomplete probes: {}", r.explorer.incomplete.len())?;
    }
    if !r.components.is_empty() {
        writeln!(out, "\nComponent versions")?;
        for c in &r.components {
            writeln!(
                out,
                "  {} {}  [{}]",
                c.component,
                c.version,
                c.source.escape_debug()
            )?;
        }
    }
    let missing = r.native.iter().filter(|n| n.elf().is_none()).count();
    if missing > 0 {
        writeln!(
            out,
            "Native entries skipped or invalid: {missing} (see --native)"
        )?;
    }
    writeln!(
        out,
        "\n{:<16}{:>8}{:>15}{:>15}",
        "Category", "Files", "Packed (B)", "Unpacked (B)"
    )?;
    for (kind, t) in &r.breakdown {
        writeln!(
            out,
            "{:<16}{:>8}{:>15}{:>15}",
            format!("{kind:?}"),
            t.files,
            t.packed,
            t.unpacked
        )?;
    }
    for (abi, t) in &r.abis {
        writeln!(
            out,
            "  {}: {} native libraries, {} packed bytes",
            abi.escape_debug(),
            t.files,
            t.packed
        )?;
    }
    if top != 0 {
        writeln!(out, "\nLargest files by packed bytes")?;
        for f in r.largest(top) {
            writeln!(out, "{:>12}  {}", f.packed, f.path.escape_debug())?;
        }
    }
    Ok(())
}
fn print_native(
    out: &mut impl Write,
    libs: &[&pulse_inspect::NativeLibrary],
    symbols: bool,
) -> io::Result<()> {
    use pulse_inspect::NativeInspection::*;
    writeln!(out, "Native libraries: {}", libs.len())?;
    for n in libs {
        writeln!(
            out,
            "\n{} ({} packed / {} bytes)",
            n.path.escape_debug(),
            n.packed,
            n.unpacked
        )?;
        match &n.inspection {
            Parsed(info) => {
                writeln!(
                    out,
                    "  ELF{} {} {} · ABI {} · min PT_LOAD alignment {} B",
                    info.bits,
                    info.architecture,
                    if info.little_endian { "LE" } else { "BE" },
                    match info.abi_matches {
                        Some(true) => "matches",
                        Some(false) => "MISMATCH",
                        None => "unknown",
                    },
                    info.min_load_alignment
                )?;
                if let Some(name) = &info.soname {
                    writeln!(out, "  SONAME: {}", name.escape_debug())?;
                }
                if let Some(id) = &info.build_id {
                    writeln!(out, "  Build ID: {id}")?;
                }
                if symbols {
                    for s in &info.imports {
                        writeln!(out, "  Import: {}", s.escape_debug())?;
                    }
                    for s in &info.exports {
                        writeln!(out, "  Export: {}", s.escape_debug())?;
                    }
                    if info.symbols_truncated {
                        writeln!(out, "  Symbol list truncated")?;
                    }
                }
                for dep in &info.needed {
                    writeln!(out, "  Needs: {}", dep.escape_debug())?;
                }
            }
            Invalid { reason } => writeln!(out, "  Invalid: {reason}")?,
            Skipped { reason } => writeln!(out, "  Skipped: {reason}")?,
            _ => writeln!(out, "  Unknown inspection status")?,
        }
    }
    Ok(())
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = Command::new("pulse-inspect")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Inspect one local APK offline without running its code")
        .arg(
            Arg::new("apk")
                .value_name("APK")
                .required(true)
                .value_parser(value_parser!(PathBuf)),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .help("Emit the complete versioned JSON report")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("top")
                .long("top")
                .value_name("N")
                .help("List N largest files in text mode (default 10)")
                .value_parser(value_parser!(usize))
                .conflicts_with("json"),
        )
        .arg(
            Arg::new("native")
                .long("native")
                .help("Show ELF metadata and direct dependencies; JSON returns a library array")
                .action(ArgAction::SetTrue)
                .conflicts_with("top"),
        )
        .arg(
            Arg::new("abi")
                .long("abi")
                .value_name("ABI")
                .help("Select an ABI directory")
                .requires("native"),
        )
        .arg(
            Arg::new("library")
                .long("library")
                .value_name("NAME")
                .help("Match an exact library file name")
                .requires("native"),
        )
        .arg(
            Arg::new("needs")
                .long("needs")
                .value_name("SONAME")
                .help("Select libraries directly depending on SONAME")
                .requires("native"),
        )
        .arg(
            Arg::new("symbols")
                .long("symbols")
                .requires("native")
                .action(ArgAction::SetTrue)
                .help("Print dynamic imports and exports in text mode"),
        )
        .arg(
            Arg::new("compare")
                .long("compare")
                .value_parser(value_parser!(PathBuf))
                .value_name("NEW_APK")
                .help("Compare with a newer APK"),
        )
        .arg(
            Arg::new("explore")
                .long("explore")
                .action(ArgAction::SetTrue)
                .help("List framework files, bundles and SDKs"),
        )
        .arg(
            Arg::new("graph")
                .long("graph")
                .action(ArgAction::SetTrue)
                .help("List per-ABI dependency edges"),
        )
        .arg(
            Arg::new("sizes")
                .long("sizes")
                .action(ArgAction::SetTrue)
                .help("Show disjoint size groups"),
        )
        .arg(
            Arg::new("progress")
                .long("progress")
                .action(ArgAction::SetTrue)
                .help("Show progress on stderr"),
        )
        .arg(
            Arg::new("tree")
                .long("tree")
                .action(ArgAction::SetTrue)
                .help("Technology groups and Flutter asset tree"),
        )
        .arg(
            Arg::new("catalog")
                .long("catalog")
                .help("Search indexed text, classes and ELF symbols"),
        )
        .arg(
            Arg::new("dot")
                .long("dot")
                .help("Print native dependencies for one ABI as DOT"),
        )
        .arg(
            Arg::new("abi-diff")
                .long("abi-diff")
                .num_args(3)
                .value_names(["LIB", "LEFT", "RIGHT"]),
        )
        .arg(
            Arg::new("paged")
                .long("paged")
                .requires("elf")
                .action(ArgAction::SetTrue)
                .help("Use a temporary file for ELF sections and pages"),
        )
        .arg(
            Arg::new("readable")
                .long("readable")
                .requires("function")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("scene")
                .long("scene")
                .requires("open")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("resource")
                .long("resource")
                .requires("open")
                .action(ArgAction::SetTrue)
                .help("Preview a resource as typed JSON"),
        )
        .arg(
            Arg::new("mesh")
                .long("mesh")
                .requires("open")
                .value_parser(value_parser!(i64)),
        )
        .arg(
            Arg::new("material")
                .long("material")
                .requires("open")
                .value_parser(value_parser!(i64)),
        )
        .arg(Arg::new("diff-file").long("diff-file").requires("open"))
        .arg(
            Arg::new("framework")
                .long("framework")
                .value_parser([
                    "flutter",
                    "unity",
                    "kernel",
                    "types",
                    "components",
                    "capabilities",
                    "summary",
                ])
                .help("Show framework metadata, Kernel components or archive capabilities"),
        )
        .group(clap::ArgGroup::new("view").args([
            "tree",
            "catalog",
            "dot",
            "abi-diff",
            "native",
            "compare",
            "explore",
            "graph",
            "sizes",
            "top",
            "open",
            "search",
            "elf",
            "framework",
        ]))
        .arg(
            Arg::new("large-native")
                .long("large-native")
                .action(ArgAction::SetTrue)
                .help("Allow 192 MiB per ELF and 768 MiB total for large engines"),
        )
        .arg(
            Arg::new("full-js")
                .long("full-js")
                .requires("explore")
                .action(ArgAction::SetTrue)
                .help("Include recognized JS text up to the bundle input limits"),
        )
        .arg(
            Arg::new("open")
                .long("open")
                .value_name("MEMBER")
                .help("Read a framework document as JSON. Use outer!/inner for UnityFS"),
        )
        .arg(
            Arg::new("function")
                .long("function")
                .requires("open")
                .value_parser(value_parser!(usize))
                .help("Decode one Hermes function"),
        )
        .arg(
            Arg::new("export")
                .long("export")
                .requires("open")
                .conflicts_with("function")
                .value_parser(value_parser!(PathBuf))
                .help("Write raw member to a new file"),
        )
        .arg(
            Arg::new("search")
                .long("search")
                .help("Search framework documents, returning zero-based record indices"),
        )
        .arg(
            Arg::new("member")
                .long("member")
                .requires("search")
                .action(ArgAction::Append)
                .help("Limit search to these paths"),
        )
        .arg(
            Arg::new("thumbnail")
                .long("thumbnail")
                .requires("open")
                .conflicts_with_all(["export", "function"])
                .value_parser(value_parser!(PathBuf))
                .help("Write a PNG preview to a new file"),
        )
        .arg(
            Arg::new("elf")
                .long("elf")
                .value_name("MEMBER")
                .help("Stream one ELF and emit its native overview"),
        )
        .arg(
            Arg::new("offset")
                .long("offset")
                .requires("elf")
                .value_parser(value_parser!(u64))
                .help("Decode at a decimal file offset"),
        )
        .arg(
            Arg::new("va")
                .long("va")
                .requires("elf")
                .value_parser(value_parser!(u64))
                .help("Decode at a decimal virtual address"),
        )
        .arg(
            Arg::new("isa")
                .long("isa")
                .requires("elf")
                .value_parser(["arm", "thumb"])
                .help("Override ARM32 instruction state"),
        )
        .arg(
            Arg::new("count")
                .long("count")
                .requires("elf")
                .value_parser(value_parser!(usize))
                .help("Maximum page size, default 100"),
        )
        .arg(
            Arg::new("symbols")
                .id("symbol-query")
                .long("symbol-query")
                .requires("elf")
                .help("Find symbols by raw or demangled name"),
        )
        .arg(
            Arg::new("hex")
                .long("hex")
                .requires("elf")
                .value_parser(value_parser!(u64))
                .help("Show raw bytes at a file offset"),
        )
        .group(clap::ArgGroup::new("elf-mode").args(["va", "offset", "symbol-query", "hex"]))
        .arg(
            Arg::new("position")
                .long("position")
                .requires("open")
                .value_name("LINE:COLUMN")
                .help("Resolve zero-based generated coordinates"),
        )
        .arg(
            Arg::new("texture")
                .long("texture")
                .requires("preview")
                .value_parser(value_parser!(i64))
                .help("Preview Unity Texture2D by path ID"),
        )
        .arg(
            Arg::new("audio")
                .long("audio")
                .requires("preview")
                .value_parser(value_parser!(i64))
                .help("Preview Unity AudioClip by path ID"),
        )
        .group(clap::ArgGroup::new("media").args(["texture", "audio"]))
        .arg(
            Arg::new("preview")
                .long("preview")
                .requires_all(["open", "media"])
                .value_parser(value_parser!(PathBuf))
                .help("New PNG, Ogg or WAV file"),
        )
        .group(clap::ArgGroup::new("detail").args([
            "resource",
            "scene",
            "mesh",
            "material",
            "diff-file",
            "position",
            "preview",
            "function",
            "export",
            "thumbnail",
        ]))
        .get_matches();
    if let Some(mode) = args.get_one::<String>("framework") {
        let mut apk = pulse_inspect::PulseInspect::open(args.get_one::<PathBuf>("apk").unwrap())?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        match mode.as_str() {
            "types" => serde_json::to_writer(
                &mut out,
                &pulse_inspect::kernel::Kernel::types(
                    &apk.read("assets/flutter_assets/kernel_blob.bin")?,
                )?,
            )?,
            "components" => serde_json::to_writer(
                &mut out,
                &apk.dart_components("assets/flutter_assets/kernel_blob.bin")?,
            )?,
            "summary" => serde_json::to_writer(&mut out, &apk.summary())?,
            "capabilities" => serde_json::to_writer(
                &mut out,
                &pulse_inspect::workspace::Report::new("capabilities", apk.capabilities()),
            )?,
            "kernel" => serde_json::to_writer(
                &mut out,
                &pulse_inspect::kernel::Kernel::analyze(
                    &apk.read("assets/flutter_assets/kernel_blob.bin")?,
                )?,
            )?,
            "flutter" => serde_json::to_writer(&mut out, &apk.flutter(true)?)?,
            _ => serde_json::to_writer(&mut out, &apk.unity()?)?,
        }
        out.flush()?;
        return Ok(());
    }
    if let Some(path) = args.get_one::<String>("elf") {
        use pulse_inspect::code::{Isa, Native, Origin};
        if args.get_flag("paged") {
            let mut view = pulse_inspect::code::PagedElf::open(
                args.get_one::<PathBuf>("apk").unwrap(),
                path,
                if args.get_flag("large-native") {
                    192 << 20
                } else {
                    64 << 20
                },
                |_, _| true,
            )?;
            let count = args.get_one::<usize>("count").copied().unwrap_or(100);
            let mode = args
                .get_one::<String>("isa")
                .map(|v| if v == "thumb" { Isa::Thumb } else { Isa::Arm });
            let mut out = io::BufWriter::new(io::stdout().lock());
            if let Some(offset) = args.get_one::<u64>("offset") {
                serde_json::to_writer(&mut out, &view.page(*offset, mode, count)?)?;
            } else if let Some(query) = args.get_one::<String>("symbol-query") {
                serde_json::to_writer(&mut out, &view.functions(query, 0, count)?)?;
            } else if args.contains_id("va") || args.contains_id("hex") {
                return Err("paged mode accepts file offsets or symbol queries".into());
            } else {
                serde_json::to_writer(&mut out, &view.sections)?;
            }
            writeln!(out)?;
            out.flush()?;
            return Ok(());
        }
        let lib = Native::from_apk(
            args.get_one::<PathBuf>("apk").unwrap(),
            path,
            if args.get_flag("large-native") {
                192 << 20
            } else {
                64 << 20
            },
        )?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        let count = args.get_one::<usize>("count").copied().unwrap_or(100);
        let mode = args
            .get_one::<String>("isa")
            .map(|v| if v == "thumb" { Isa::Thumb } else { Isa::Arm });
        if let Some(off) = args.get_one::<u64>("hex") {
            serde_json::to_writer(&mut out, lib.hex(*off, count)?)?;
        } else if let Some(q) = args.get_one::<String>("symbol-query") {
            serde_json::to_writer(&mut out, &lib.find(q, false, 0, count))?;
        } else if args.contains_id("va") || args.contains_id("offset") {
            let offset = if let Some(va) = args.get_one::<u64>("va") {
                lib.offset(*va).ok_or("unmapped address")?
            } else {
                *args.get_one::<u64>("offset").unwrap()
            };
            serde_json::to_writer(&mut out, lib.page(offset, mode, count)?.as_ref())?;
        } else {
            let dwarf = lib.dwarf(count);
            serde_json::to_writer(
                &mut out,
                &serde_json::json!({"header":lib.header,"framework":lib.framework(path),"segments":lib.segments,"sections":lib.sections,"functions":lib.symbols.iter().filter(|s|s.function&&s.origin!=Origin::Import).count(),"symbols":lib.symbols.len(),"imports":lib.symbols.iter().filter(|s|s.origin==Origin::Import).count(),"exports":lib.symbols.iter().filter(|s|s.origin==Origin::Export).count(),"dwarf":dwarf}),
            )?;
        }
        writeln!(out)?;
        out.flush()?;
        return Ok(());
    }
    if args.contains_id("dot") || args.contains_id("abi-diff") {
        let mut inspector = pulse_inspect::Inspector::default();
        if args.get_flag("large-native") {
            inspector.max_library_bytes = 192 << 20;
            inspector.max_symbols_bytes = 128 << 20;
            inspector.max_native_bytes = 768 << 20;
        }
        let report = inspector.inspect(args.get_one::<PathBuf>("apk").unwrap())?;
        if let Some(abi) = args.get_one::<String>("dot") {
            write!(io::stdout().lock(), "{}", report.native_dot(abi))?;
        } else {
            let a = args
                .get_many::<String>("abi-diff")
                .unwrap()
                .collect::<Vec<_>>();
            serde_json::to_writer(
                io::stdout().lock(),
                &report
                    .compare_abi(a[0], a[1], a[2])
                    .ok_or("missing ABI or library")?,
            )?;
        }
        return Ok(());
    }
    if let Some(p) = args.get_one::<String>("open")
        && !p.contains("!/")
        && !args.contains_id("detail")
    {
        let mut apk = pulse_inspect::PulseInspect::open(args.get_one::<PathBuf>("apk").unwrap())?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        apk.export_json(p, &mut out)?;
        writeln!(out)?;
        out.flush()?;
        return Ok(());
    }
    if args.contains_id("open")
        || args.contains_id("search")
        || args.get_flag("tree")
        || args.contains_id("catalog")
    {
        use std::io::Read;
        let file = std::fs::File::open(args.get_one::<PathBuf>("apk").unwrap())?;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > 512 << 20 {
            return Err("expected a regular APK up to 512 MiB".into());
        }
        let mut b = Vec::with_capacity(metadata.len() as usize + 1);
        file.take((512 << 20) + 1).read_to_end(&mut b)?;
        let session = pulse_inspect::deep::Session::new(&b, Default::default())?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        if args.get_flag("tree") {
            serde_json::to_writer(
                &mut out,
                &serde_json::json!({"groups":session.tree(),"flutter":session.flutter_tree()}),
            )?;
            out.flush()?;
            return Ok(());
        }
        if let Some(q) = args.get_one::<String>("catalog") {
            let paths = session
                .entries()
                .iter()
                .filter(|e| {
                    e.unpacked <= 64 << 20
                        && (e.path.ends_with(".so")
                            || e.path.ends_with(".dll")
                            || e.path.ends_with(".dat")
                            || e.path.ends_with(".bundle")
                            || e.path.ends_with(".map")
                            || e.path.ends_with(".json")
                            || e.path.ends_with(".arb")
                            || e.path.ends_with(".xml")
                            || e.path.ends_with(".txt")
                            || e.path.ends_with(".js"))
                })
                .map(|e| e.path.as_str())
                .collect::<Vec<_>>();
            let cat = session.index(&paths, 2, 32 << 20, &Default::default(), |s, _| {
                if args.get_flag("progress") {
                    eprintln!("{}/{}", s.completed, s.total)
                }
            })?;
            serde_json::to_writer(
                &mut out,
                &serde_json::json!({"matches":cat.search(q,500),"warnings":cat.warnings}),
            )?;
            out.flush()?;
            return Ok(());
        }
        if let Some(p) = args.get_one::<String>("open") {
            if let Some(id) = args.get_one::<i64>("mesh") {
                serde_json::to_writer(&mut out, &session.geometry(p, *id)?)?;
            } else if let Some(id) = args.get_one::<i64>("material") {
                serde_json::to_writer(&mut out, &session.material(p, *id)?)?;
            } else if let Some(b) = args.get_one::<String>("diff-file") {
                serde_json::to_writer(&mut out, &session.changes(p, b)?)?;
            } else if args.get_flag("scene") {
                serde_json::to_writer(&mut out, &session.scene(p)?)?;
            } else if args.get_flag("resource") {
                serde_json::to_writer(&mut out, &session.preview(p)?)?;
            }
            if ["mesh", "material", "diff-file"]
                .iter()
                .any(|a| args.contains_id(a))
                || args.get_flag("scene")
                || args.get_flag("resource")
            {
                out.flush()?;
                return Ok(());
            }

            if let Some(pos) = args.get_one::<String>("position") {
                let (line, col) = pos.split_once(':').ok_or("expected LINE:COLUMN")?;
                serde_json::to_writer(
                    &mut out,
                    &session.source_position(p, line.parse()?, col.parse()?)?,
                )?;
                writeln!(out)?;
                out.flush()?;
                return Ok(());
            }
            if let Some(dest) = args.get_one::<PathBuf>("preview") {
                let bytes = if let Some(id) = args.get_one::<i64>("texture") {
                    session.texture(p, *id)?
                } else {
                    session.audio(p, *args.get_one::<i64>("audio").unwrap())?
                };
                std::fs::File::create_new(dest)?.write_all(&bytes)?;
                return Ok(());
            }
            if let Some(dest) = args.get_one::<PathBuf>("thumbnail") {
                let png = session.thumbnail(p)?;
                std::fs::File::create_new(dest)?.write_all(&png)?;
                return Ok(());
            }
            if let Some(dest) = args.get_one::<PathBuf>("export") {
                session.export(p, dest)?;
                return Ok(());
            }
            if let Some(i) = args.get_one::<usize>("function") {
                if args.get_flag("readable") {
                    session.readable(p, *i)?
                } else {
                    session.disassemble(p, *i)?
                }
                .export(&mut out)?;
            } else {
                session.open(p)?.export(&mut out)?;
            }
        } else if let Some(q) = args.get_one::<String>("search") {
            let hits = if let Some(ps) = args.get_many::<String>("member") {
                session.search(&ps.map(String::as_str).collect::<Vec<_>>(), q, 500)
            } else {
                session.search_all(q, 500)
            };
            serde_json::to_writer(&mut out, &hits)?;
        }
        writeln!(out)?;
        out.flush()?;
        return Ok(());
    }
    let mut inspector = pulse_inspect::Inspector::default();
    if args.get_flag("full-js") {
        inspector.js_preview_bytes = 48 << 20;
    }
    if args.get_flag("large-native") {
        inspector.max_library_bytes = 192 << 20;
        inspector.max_native_bytes = 768 << 20;
        inspector.max_symbols_bytes = 128 << 20;
    }
    let read = |path: &PathBuf| {
        inspector.inspect_with(path, |p| {
            if args.get_flag("progress") {
                let _ = writeln!(io::stderr(), "{p:?}");
            }
            true
        })
    };
    let r = read(args.get_one::<PathBuf>("apk").expect("required argument"))?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    let json = args.get_flag("json");
    if let Some(path) = args.get_one::<PathBuf>("compare") {
        let diff = r.compare(&read(path)?);
        if json {
            serde_json::to_writer_pretty(&mut out, &diff)?;
            writeln!(out)?;
        } else {
            writeln!(out, "{diff:#?}")?;
        }
    } else if args.get_flag("explore") {
        if json {
            serde_json::to_writer_pretty(&mut out, &r.explorer)?;
            writeln!(out)?;
        } else {
            writeln!(out, "{:#?}", r.explorer)?;
        }
    } else if args.get_flag("sizes") {
        if json {
            serde_json::to_writer_pretty(&mut out, &r.sizes)?;
            writeln!(out)?;
        } else {
            for (group, s) in &r.sizes {
                writeln!(
                    out,
                    "{group:?}: {} files, {} packed / {} bytes",
                    s.files, s.packed, s.unpacked
                )?;
            }
        }
    } else if args.get_flag("graph") {
        if json {
            serde_json::to_writer_pretty(
                &mut out,
                &serde_json::json!({"nodes":r.native.iter().map(|n|&n.path).collect::<Vec<_>>(),"edges":r.graph}),
            )?;
            writeln!(out)?;
        } else {
            for edge in &r.graph {
                let target =
                    edge.to
                        .map(|i| r.native[i].path.as_str())
                        .unwrap_or(if edge.ambiguous {
                            "ambiguous"
                        } else {
                            "external or unresolved"
                        });
                writeln!(
                    out,
                    "{} -> {} ({})",
                    r.native[edge.from].path.escape_debug(),
                    edge.needed.escape_debug(),
                    target.escape_debug()
                )?;
            }
        }
    } else if args.get_flag("native") {
        let libs: Vec<_> = r
            .native
            .iter()
            .filter(|n| {
                args.get_one::<String>("abi").is_none_or(|v| v == &n.abi)
                    && args
                        .get_one::<String>("library")
                        .is_none_or(|v| v == &n.name)
                    && args
                        .get_one::<String>("needs")
                        .is_none_or(|v| n.elf().is_some_and(|i| i.needed.contains(v)))
            })
            .collect();
        if args.get_flag("json") {
            serde_json::to_writer_pretty(&mut out, &libs)?;
            writeln!(out)?;
        } else {
            print_native(&mut out, &libs, args.get_flag("symbols"))?;
        }
    } else if args.get_flag("json") {
        serde_json::to_writer_pretty(&mut out, &r)?;
        writeln!(out)?;
    } else {
        print_report(&mut out, &r, args.get_one("top").copied().unwrap_or(10))?;
    }
    out.flush()?;
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
                || e.downcast_ref::<serde_json::Error>()
                    .is_some_and(|e| e.io_error_kind() == Some(io::ErrorKind::BrokenPipe)) =>
        {
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("pulse-inspect: {e}");
            ExitCode::FAILURE
        }
    }
}
