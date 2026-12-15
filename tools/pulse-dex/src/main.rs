// SPDX-License-Identifier: GPL-3.0-only
use smali::{dex::DexFile, types::SmaliClass};
use std::{env, fs, io::Write, path::Path};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().collect();
    if args.len() != 4 {
        return Err("pulse-dex decode FILE.dex DIR | build DIR FILE.dex".into());
    }
    let src = Path::new(&args[2]);
    let dest = Path::new(&args[3]);
    if args[1] == "decode" {
        let input = DexFile::from_file(src)?;
        let classes = input.to_smali()?;
        fs::create_dir(dest)?;
        fs::write(dest.join("dex-version"), input.header.magic)?;
        for (index, class) in classes.iter().enumerate() {
            let name = class.name.as_java_type();
            let label: String = name
                .chars()
                .take(90)
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let mut file = fs::File::create_new(dest.join(format!("{index:06}_{label}.smali")))?;
            file.write_all(class.to_smali().as_bytes())?;
        }
    } else if args[1] == "build" {
        // Keep the original class definition order, including superclass dependencies.
        let mut paths = Vec::new();
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                return Err("Expected a flat Smali folder".into());
            }
            if entry.path().extension().is_some_and(|ext| ext == "smali") {
                paths.push(entry.path());
            }
        }
        paths.sort();
        let classes = paths
            .iter()
            .map(|path| SmaliClass::read_from_file(path))
            .collect::<Result<Vec<_>, _>>()?;
        if classes.is_empty() || dest.try_exists()? {
            return Err("Expected classes and a fresh output".into());
        }
        let magic: [u8; 8] = fs::read(src.join("dex-version"))?
            .try_into()
            .map_err(|_| "Bad DEX version")?;
        if !matches!(
            &magic,
            b"dex\n035\0" | b"dex\n037\0" | b"dex\n038\0" | b"dex\n039\0"
        ) {
            return Err("Unsupported DEX version".into());
        }
        // The assembler caches serialized bytes with version 039. The first
        // eight bytes precede both the checksum and signature coverage.
        let dex = DexFile::from_smali(&classes)?;
        let mut file = fs::File::create_new(dest)?;
        file.write_all(&magic)?;
        file.write_all(&dex.to_bytes()[8..])?;
        drop(file);
        if DexFile::from_file(dest)?.to_smali()?.len() != classes.len() {
            return Err("DEX class count changed".into());
        }
    } else {
        return Err("Unknown action".into());
    }
    Ok(())
}
