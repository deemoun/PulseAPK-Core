use super::*;
struct Codec<'a> {
    b: &'a [u8],
    p: usize,
    n: usize,
}
impl<'a> Codec<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = slice(self.b, self.p, n)?;
        self.p += n;
        Ok(s)
    }
    fn size(&mut self) -> Result<usize> {
        match self.take(1)?[0] {
            254 => short(self.take(2)?, 0),
            255 => word(self.take(4)?, 0),
            x => Ok(x as usize),
        }
    }
    fn value(&mut self, depth: usize) -> Result<Value> {
        self.n += 1;
        if self.n > 500000 || depth > 32 {
            return Err("codec nesting or record limit".into());
        }
        Ok(match self.take(1)?[0] {
            0 => Value::Null,
            1 => json!(true),
            2 => json!(false),
            3 => json!(i32::from_le_bytes(self.take(4)?.try_into().unwrap())),
            4 => json!(i64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            6 => {
                self.p = self.p.next_multiple_of(8);
                json!(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
            }
            7 => {
                let n = self.size()?;
                json!(utf(self.take(n)?)?)
            }
            12 => {
                let mut a = vec![];
                for _ in 0..self.size()? {
                    a.push(self.value(depth + 1)?)
                }
                Value::Array(a)
            }
            13 => {
                let mut m = serde_json::Map::new();
                for _ in 0..self.size()? {
                    let Value::String(k) = self.value(depth + 1)? else {
                        return Err("expected string key".into());
                    };
                    if m.insert(k, self.value(depth + 1)?).is_some() {
                        return Err("duplicate key".into());
                    }
                }
                Value::Object(m)
            }
            tag => return Err(format!("unsupported StandardMessageCodec tag {tag}")),
        })
    }
}
fn snapshot(name: &str, b: &[u8], d: &mut Document) -> Result<()> {
    if word(b, 0)? != 0xdcdcf5f5 {
        return Err("unrecognized Dart snapshot".into());
    }
    let length = u64::from_le_bytes(slice(b, 4, 8)?.try_into().unwrap());
    let kind = u64::from_le_bytes(slice(b, 12, 8)?.try_into().unwrap());
    let hash = utf(slice(b, 20, 32)?)?;
    if !hash.bytes().all(|c| c.is_ascii_hexdigit()) || length > b.len() as u64 || length < 48 {
        return Err("invalid snapshot header".into());
    }
    let raw_flags = &b[52..];
    let end = raw_flags
        .iter()
        .take(4096)
        .position(|x| *x == 0)
        .ok_or("missing snapshot flags terminator")?;
    let flags = utf(&raw_flags[..end])?;
    let mode = if flags.split_whitespace().any(|s| s == "product") {
        "release candidate"
    } else if kind == 3 {
        "profile candidate"
    } else {
        "unknown"
    };
    d.add(
        "dart_snapshot",
        name,
        json!({"bytes":length,"kind":kind,"hash":hash,"flags":flags,"mode":mode,"architecture":flags.split_whitespace().find(|x|matches!(*x,"arm64"|"arm"|"x64"|"ia32"|"riscv64")),"compressed_pointers":flags.split_whitespace().any(|s|s=="compressed-pointers"),"pointer_compression_flag":flags.split_whitespace().find(|x|matches!(*x,"compressed-pointers"|"no-compressed-pointers")),"os":flags.split_whitespace().find(|x|matches!(*x,"android"|"linux"|"ios"|"macos"|"windows")),"features":flags.split_whitespace().collect::<Vec<_>>()}),
    )?;
    Ok(())
}
fn kernel(b: &[u8], d: &mut Document) -> Result<()> {
    let be = |i| -> Result<usize> {
        Ok(u32::from_be_bytes(slice(b, i, 4)?.try_into().unwrap()) as usize)
    };
    let mut end = b.len();
    while end > 0 {
        if end < 18 {
            return Err("truncated kernel".into());
        }
        let n = be(end - 4)?;
        let count = be(end - 8)?;
        if n > end || n < 22 || count > MAX || count * 4 + 12 > n {
            return Err("bad component size".into());
        }
        let start = end - n;
        if be(start)? != 0x90abcdef {
            return Err("bad kernel magic".into());
        }
        d.add("dart_kernel",format!("component@{start}"),json!({"format":be(start+4)?,"sdk":utf(slice(b,start+8,10)?)?,"libraries":count,"mode":"debug candidate"}))?;
        let index = end - 12 - count * 4;
        for i in 0..count {
            let a = be(index + i * 4)?;
            let z = be(index + i * 4 + 4)?;
            if z < a || z > index - start {
                return Err("invalid kernel library index".into());
            }
            d.add(
                "kernel_library",
                format!("library {i}"),
                json!({"offset":start+a,"bytes":z-a}),
            )?;
        }
        end = start;
    }
    if b.is_empty() {
        return Err("empty kernel".into());
    }
    Ok(())
}
pub(super) fn asset(name: &str, b: &[u8], d: &mut Document) -> Result<()> {
    match name {
        "AssetManifest.bin" | "AssetManifest.json" => {
            let value = if name.ends_with(".bin") {
                let mut c = Codec { b, p: 0, n: 0 };
                let v = c.value(0)?;
                if c.p != b.len() {
                    return Err("trailing manifest data".into());
                }
                v
            } else {
                serde_json::from_slice(b).map_err(|e| e.to_string())?
            };
            for (k, v) in value.as_object().ok_or("expected asset map")? {
                let row = d.add("asset", k, v.clone())?;
                for variant in v.as_array().ok_or("invalid asset variants")? {
                    if let Some(p) = variant.as_str().or_else(|| variant["asset"].as_str()) {
                        row.links.push(format!("assets/flutter_assets/{p}"));
                    }
                }
            }
        }
        "FontManifest.json" => {
            let fonts: Vec<Value> = serde_json::from_slice(b).map_err(|e| e.to_string())?;
            for f in fonts {
                let row = d.add(
                    "font",
                    f["family"].as_str().ok_or("missing family")?,
                    f["fonts"].clone(),
                )?;
                for v in f["fonts"].as_array().ok_or("missing fonts")? {
                    if let Some(p) = v["asset"].as_str() {
                        row.links.push(format!("assets/flutter_assets/{p}"));
                    }
                }
            }
        }
        "NOTICES.Z" | "NOTICES" => {
            let mut raw = vec![];
            if name.ends_with(".Z") {
                flate2::read::GzDecoder::new(b)
                    .take((16 << 20) + 1)
                    .read_to_end(&mut raw)
                    .map_err(|e| e.to_string())?;
            } else {
                raw.extend_from_slice(b)
            }
            if raw.len() > 16 << 20 {
                return Err("license data too large".into());
            }
            let sep = format!("\n{}\n", "-".repeat(80));
            for part in utf(&raw)?.split(&sep) {
                let (names, license) = part
                    .split_once("\n\n")
                    .filter(|(h, _)| h.lines().all(|s| !s.contains(' ')))
                    .unwrap_or(("unattributed", part));
                d.add("license", names, json!(license))?;
            }
        }
        "kernel_blob.bin" => kernel(b, d)?,
        "libapp.so" => {
            let elf = goblin::elf::Elf::parse(b).map_err(|e| e.to_string())?;
            for sym in elf.dynsyms.iter() {
                if let Some(n @ ("_kDartIsolateSnapshotData" | "_kDartVmSnapshotData")) =
                    elf.dynstrtab.get_at(sym.st_name)
                {
                    for p in &elf.program_headers {
                        if p.p_type != 1 {
                            continue;
                        }
                        if let Some(delta) = sym
                            .st_value
                            .checked_sub(p.p_vaddr)
                            .filter(|v| *v < p.p_filesz)
                        {
                            let off = p
                                .p_offset
                                .checked_add(delta)
                                .ok_or("snapshot offset overflow")?;
                            snapshot(
                                n,
                                slice(
                                    b,
                                    usize::try_from(off).map_err(|_| "offset")?,
                                    usize::try_from(sym.st_size).map_err(|_| "size")?,
                                )?,
                                d,
                            )?;
                            if let Some(item) = d.items.last_mut() {
                                item.fields["symbol"] = json!(n);
                                item.fields["file_offset"] = json!(off);
                                item.fields["virtual_address"] = json!(sym.st_value);
                                item.fields["symbol_bytes"] = json!(sym.st_size);
                            }
                            break;
                        }
                    }
                }
            }
            if d.items.is_empty() {
                d.diagnostics.push("No exported Dart snapshots".into())
            }
        }
        "isolate_snapshot_data" | "vm_snapshot_data" => snapshot(name, b, d)?,
        _ if name.ends_with(".json") || name.ends_with(".arb") => {
            let value: Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
            d.add("json", name, value)?;
        }
        _ if b.starts_with(b"\x89PNG\r\n\x1a\n")
            || b.starts_with(&[255, 216, 255])
            || b.starts_with(b"GIF8")
            || b.get(8..12) == Some(b"WEBP") =>
        {
            d.add(
                "image",
                name,
                json!({"bytes":b.len(),"preview":"read original image with Session::read"}),
            )?;
        }
        _ => {
            if let Ok(text) = utf(b)
                && !text.contains('\0')
            {
                d.add("text", name, json!(text))?;
            } else {
                d.diagnostics
                    .push(format!("Unsupported binary ({})", b.len()))
            }
        }
    }
    Ok(())
}
