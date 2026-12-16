// SPDX-License-Identifier: GPL-3.0-only
use rayon::prelude::*;
use smali::{
    dex::{DexFile, builder::build_dex_file_bytes},
    types::SmaliClass,
};
use std::{env, fs, io::Write, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut last = std::time::Instant::now();
    let mut report = |phase: &str| {
        if env::var_os("PULSE_DEX_PROFILE").is_some() {
            eprintln!("{phase} {:.2} ms", last.elapsed().as_secs_f64() * 1000.0);
        }
        last = std::time::Instant::now();
    };
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 4 {
        return Err("pulse-dex decode FILE.dex DIR | build DIR FILE.dex".into());
    }
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build_global()?;
    let src = Path::new(&args[2]);
    let dest = Path::new(&args[3]);
    if args[1] == "index" {
        let input = DexFile::from_file(src)?;
        let mut out = std::io::BufWriter::new(fs::File::create_new(dest)?);
        for def in &input.class_defs {
            let index = *input.types.get(def.class_idx).ok_or("Missing class type")?;
            let desc = input
                .strings
                .get(index)
                .ok_or("Missing class name")?
                .to_string()?;
            if desc.is_empty() || desc.chars().any(char::is_control) {
                return Err("Invalid class descriptor".into());
            }
            writeln!(out, "{desc}")?;
        }
        out.flush()?;
    } else if let Some(number) = args[1].to_str().and_then(|s| s.strip_prefix("show:")) {
        let input = DexFile::from_file(src)?;
        let class = input.smali_at(number.parse()?)?;
        fs::File::create_new(dest)?.write_all(class.to_smali().as_bytes())?;
    } else if args[1] == "decode" {
        let input = DexFile::from_file(src)?;
        report("Read DEX");
        let classes = input.to_smali()?;
        report("Disassemble");
        fs::create_dir(dest)?;
        fs::write(dest.join("dex-version"), input.header.magic)?;
        drop(input);
        classes.into_par_iter().enumerate().try_for_each(
            |(index, class)| -> std::io::Result<()> {
                let name = class.name.as_java_type();
                let label: String = name
                    .chars()
                    .take(90)
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                let mut file =
                    fs::File::create_new(dest.join(format!("{index:06}_{label}.smali")))?;
                file.write_all(class.to_smali().as_bytes())
            },
        )?;
        report("Render and write");
    } else if args[1] == "build" {
        // Keep the original class definition order, including superclass dependencies.
        let mut paths = Vec::new();
        let mut dirs = vec![(src.to_owned(), 0)];
        while let Some((dir, depth)) = dirs.pop() {
            if depth > 96 {
                return Err("Smali package nesting too deep".into());
            }
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let ty = entry.file_type()?;
                if ty.is_dir() {
                    dirs.push((entry.path(), depth + 1))
                } else if !ty.is_file() {
                    return Err("Links and special files are unsupported in Smali folders".into());
                } else if entry.path().extension().is_some_and(|ext| ext == "smali") {
                    paths.push(entry.path())
                }
            }
        }
        paths.sort();
        report("Index");
        let classes = paths
            .par_iter()
            .map(|path| SmaliClass::read_from_file(path))
            .collect::<Result<Vec<_>, _>>()?;
        report("Read and parse");
        if classes.is_empty() || dest.try_exists()? {
            return Err("Expected classes and a fresh output".into());
        }
        let magic: [u8; 8] = match fs::read(src.join("dex-version")) {
            Ok(bytes) => bytes.try_into().map_err(|_| "Bad DEX version")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => *b"dex\n035\0",
            Err(e) => return Err(e.into()),
        };
        if !matches!(
            &magic,
            b"dex\n035\0" | b"dex\n037\0" | b"dex\n038\0" | b"dex\n039\0"
        ) {
            return Err("Unsupported DEX version".into());
        }
        // Build the bytes directly. DexFile::from_smali parses an extra copy
        // before our independent read-back. Magic precedes checksum coverage.
        let mut dex = build_dex_file_bytes(&classes)?;
        dex.get_mut(..8)
            .ok_or("Truncated DEX header")?
            .copy_from_slice(&magic);
        report("Assemble");
        fs::File::create_new(dest)?.write_all(&dex)?;
        report("Write DEX");
        // Reparse the serialized DEX, then compare descriptors directly without
        // allocating another full Smali instruction tree.
        drop(dex);
        let output = DexFile::from_file(dest)?;
        if output.header.magic != magic || output.class_defs.len() != classes.len() {
            return Err("DEX version or class count changed".into());
        }
        // The assembler can move superclasses ahead of their subclasses.
        let mut expected = classes
            .iter()
            .map(|c| c.name.as_jni_type())
            .collect::<std::collections::HashSet<_>>();
        if expected.len() != classes.len() {
            return Err("Duplicate Smali class".into());
        }
        drop(classes);
        for def in &output.class_defs {
            let index = *output.types.get(def.class_idx).ok_or("Missing DEX type")?;
            let descriptor = output
                .strings
                .get(index)
                .ok_or("Missing type descriptor")?
                .to_string()?;
            if !expected.remove(&descriptor) {
                return Err("Unexpected DEX class".into());
            }
        }
        if env::var_os("PULSE_DEX_STRICT").is_some() {
            output.to_smali()?;
        }
        report("Verify");
    } else {
        return Err("Unknown action".into());
    }
    Ok(())
}
