use super::*;
fn cstr(b: &[u8], p: usize) -> Result<&str> {
    let rest = b.get(p..).ok_or("string out of range")?;
    let n = rest
        .iter()
        .take(8192)
        .position(|x| *x == 0)
        .ok_or("unterminated string")?;
    utf(&rest[..n])
}
fn table(b: &[u8], i: usize, stride: usize) -> Result<&[u8]> {
    let n = word(b, i + 4)?;
    if n % stride != 0 || n / stride > MAX {
        return Err(format!("unsupported metadata layout at {i}"));
    }
    slice(b, word(b, i)?, n)
}
pub(super) fn il2cpp(b: &[u8], d: &mut Document) -> Result<()> {
    metadata(b, d, |d, name, class, params| {
        d.add("method", name, json!({"class":class,"params":params}))?
            .links
            .push(format!("#class:{class}"));
        Ok(())
    })
}
pub(super) fn metadata<'a>(
    b: &'a [u8],
    d: &mut Document,
    mut record: impl FnMut(&mut Document, &'a str, usize, usize) -> Result<()>,
) -> Result<()> {
    if word(b, 0)? != 0xfab11baf {
        return Err("invalid IL2CPP signature".into());
    }
    let version = word(b, 4)?;
    if !matches!(version, 24 | 27 | 29 | 31 | 108) {
        return Err(format!("unsupported IL2CPP metadata v{version}"));
    }
    // v108 uses variable-width indices. Accept only layouts whose section
    // byte lengths, element counts and index widths agree with this reader.
    // Legacy v24.1 has the extra RGCTX section before images, two extra
    // RGCTX words per type and five extra words per method.
    let legacy = version == 24 && word(b, 8)? == 272;
    let compact = version == 108;
    let stride = if compact { 12 } else { 8 };
    let section = |i: usize, width: usize| -> Result<&[u8]> {
        let p = 8 + i * stride;
        let bytes = table(b, p, width)?;
        if compact && bytes.len() / width != word(b, p + 8)? {
            return Err(format!("unsupported v108 record width in section {i}"));
        }
        Ok(bytes)
    };
    let p = 8 + 2 * stride;
    let strings = slice(b, word(b, p)?, word(b, p + 4)?)?;
    let type_stride = match version {
        108 => 72,
        24 if legacy => 100,
        24 => 92,
        _ => 88,
    };
    let image_stride = if compact { 54 } else { 40 };
    let types = section(19, type_stride)?;
    let method_stride = if legacy {
        52
    } else if version == 31 {
        36
    } else {
        32
    };
    let methods = section(5, method_stride)?;
    let images = section(if compact || legacy { 21 } else { 20 }, image_stride)?;
    let num_types = types.len() / type_stride;
    if num_types == 0 || images.is_empty() {
        return Err("empty IL2CPP type or image table".into());
    }
    d.add("il2cpp", "IL2CPP", json!({"version":version}))?;
    for image in images.chunks_exact(image_stride) {
        let start = idx(image, 8, if compact { 2 } else { 4 })?;
        let count = word(image, if compact { 10 } else { 12 })?;
        if start + count > num_types {
            return Err("invalid image type range".into());
        }
        d.add(
            "assembly",
            cstr(strings, word(image, 0)?)?,
            json!({"type_start":start,"types":count}),
        )?;
    }
    for (i, t) in types.chunks_exact(type_stride).enumerate() {
        let ns = cstr(strings, word(t, 4)?)?;
        d.add(
            "class",
            cstr(strings, word(t, 0)?)?,
            json!({"namespace":ns,"index":i}),
        )?;
    }
    for m in methods.chunks_exact(method_stride) {
        let class = idx(m, 4, if compact { 2 } else { 4 })?;
        if class >= num_types {
            return Err("invalid method owner".into());
        }
        record(
            d,
            cstr(strings, word(m, 0)?)?,
            class,
            short(m, method_stride - 2)?,
        )?;
    }
    Ok(())
}
fn rva(b: &[u8], s: usize, n: usize, addr: usize) -> Result<usize> {
    for i in 0..n {
        let p = s + 40 * i;
        if let Some(delta) = addr.checked_sub(word(b, p + 12)?)
            && delta < word(b, p + 16)?
        {
            return Ok(word(b, p + 20)? + delta);
        }
    }
    Err("RVA outside PE sections".into())
}
fn idx(b: &[u8], i: usize, size: usize) -> Result<usize> {
    if size == 2 { short(b, i) } else { word(b, i) }
}
pub(super) fn mono(b: &[u8], d: &mut Document) -> Result<()> {
    let pe = word(b, 60)?;
    if slice(b, pe, 4)? != b"PE\0\0" {
        return Err("bad PE".into());
    }
    let opt = pe + 24;
    let sections = opt + short(b, pe + 20)?;
    let offset = |addr| rva(b, sections, short(b, pe + 6)?, addr);
    let directories = match short(b, opt)? {
        267 => 96,
        523 => 112,
        _ => return Err("unknown PE format".into()),
    };
    let cli = offset(word(b, opt + directories + 14 * 8)?)?;
    let root = offset(word(b, cli + 8)?)?;
    let b = slice(b, root, word(b, cli + 12)?)?;
    if slice(b, 0, 4)? != b"BSJB" {
        return Err("missing CLI metadata".into());
    }
    let mut pos = (16 + word(b, 12)?).next_multiple_of(4);
    let n = short(b, pos + 2)?;
    pos += 4;
    let mut streams = BTreeMap::new();
    for _ in 0..n {
        let name = cstr(b, pos + 8)?;
        streams.insert(name, slice(b, word(b, pos)?, word(b, pos + 4)?)?);
        pos = (pos + 9 + name.len()).next_multiple_of(4);
    }
    let strings = *streams.get("#Strings").ok_or("missing strings")?;
    let t = *streams
        .get("#~")
        .ok_or("expected compressed metadata tables")?;
    let mask = u64::from_le_bytes(slice(t, 8, 8)?.try_into().unwrap());
    let mut counts = [0; 64];
    let mut p = 24;
    for (i, count) in counts.iter_mut().enumerate() {
        if mask & (1 << i) != 0 {
            *count = word(t, p)?;
            p += 4;
            if *count > MAX {
                return Err("table too large".into());
            }
        }
    }
    let heap = |bit: u8| if t[6] & bit == 0 { 2 } else { 4 };
    let s = heap(1);
    let blob = heap(4);
    let width = |ids: &[usize], bits| {
        if ids.iter().any(|&i| counts[i] >= (65536usize >> bits)) {
            4
        } else {
            2
        }
    };
    let name = |i| cstr(strings, idx(t, i, s)?);
    if counts[0] > 0 {
        d.add(
            "module",
            name(p + 2)?,
            json!({"classes":counts[2],"methods":counts[6]}),
        )?;
    }
    p += counts[0] * (2 + s + 3 * heap(2)) + counts[1] * (2 * s + width(&[0, 26, 35, 1], 2));
    let stride = 4 + 2 * s + width(&[2, 1, 27], 2) + width(&[4], 0) + width(&[6], 0);
    let mut starts = vec![];
    let mut fields = vec![];
    for i in 1..=counts[2] {
        let first = idx(t, p + stride - width(&[6], 0), width(&[6], 0))?;
        if first == 0 || first > counts[6] + 1 || starts.last().is_some_and(|v| *v > first) {
            return Err("invalid MethodList".into());
        }
        let field = idx(
            t,
            p + stride - width(&[6], 0) - width(&[4], 0),
            width(&[4], 0),
        )?;
        if field == 0 || field > counts[4] + 1 || fields.last().is_some_and(|v| *v > field) {
            return Err("invalid FieldList".into());
        }
        fields.push(field);
        starts.push(first);
        d.add(
            "class",
            name(p + 4)?,
            json!({"namespace":name(p+4+s)?,"index":i}),
        )?;
        p += stride;
    }
    p += counts[3] * width(&[4], 0);
    for i in 1..=counts[4] {
        let owner = fields.partition_point(|v| *v <= i);
        d.add("field", name(p + 2)?, json!({"class":owner,"index":i}))?
            .links
            .push(format!("#class:{owner}"));
        p += 2 + s + blob;
    }
    p += counts[5] * width(&[6], 0);
    for i in 1..=counts[6] {
        let owner = starts.partition_point(|v| *v <= i);
        d.add("method", name(p + 8)?, json!({"index":i,"class":owner}))?
            .links
            .push(format!("#class:{owner}"));
        p += 8 + s + blob + width(&[8], 0);
    }
    Ok(())
}

impl Session<'_> {
    /// Read one IL2CPP type's field names. Field lists stay out of the large method inventory.
    pub fn il2cpp_fields(&self, path: &str, class: usize) -> Result<Vec<String>> {
        let data = self.payload(path)?;
        let b = &data[..];
        if word(b, 0)? != 0xfab11baf {
            return Err("invalid metadata signature".into());
        }
        let (stride, record, first, count) = match word(b, 4)? {
            108 => (12, 72, 26, 52),
            27 | 29 | 31 => (8, 88, 32, 68),
            24 if word(b, 8)? == 272 => (8, 100, 44, 80),
            24 => (8, 92, 36, 72),
            _ => return Err("unsupported field layout".into()),
        };
        let section = |i: usize, size: usize| -> Result<&[u8]> {
            let pos = 8 + i * stride;
            let data = table(b, pos, size)?;
            if stride == 12 && word(b, pos + 8)? != data.len() / size {
                return Err("record width mismatch".into());
            }
            Ok(data)
        };
        let types = section(19, record)?;
        let t = slice(
            types,
            class.checked_mul(record).ok_or("class index")?,
            record,
        )?;
        let n = short(t, count)?;
        if n == 0 {
            return Ok(vec![]);
        }
        let fields = section(11, 12)?;
        let p = 8 + 2 * stride;
        let strings = slice(b, word(b, p)?, word(b, p + 4)?)?;
        let start = word(t, first)?;
        if start + n > fields.len() / 12 {
            return Err("invalid field range".into());
        }
        (start..start + n)
            .map(|i| Ok(cstr(strings, word(fields, i * 12)?)?.into()))
            .collect()
    }
}

impl Document {
    /// Group class row indices by Mono module or IL2CPP assembly row.
    /// The result uses row IDs, retaining separate assemblies with the same display name.
    pub fn assemblies(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut classes = Vec::new();
        let mut groups = BTreeMap::new();
        for (i, item) in self.items.iter().enumerate() {
            if item.kind == "class" {
                classes.push(i)
            }
        }
        let mut remaining = classes.len();
        for (i, item) in self.items.iter().enumerate() {
            match item.kind {
                "module" => {
                    groups.insert(i, classes);
                    break;
                }
                "assembly" => {
                    let Some((start, n)) = item.fields["type_start"]
                        .as_u64()
                        .zip(item.fields["types"].as_u64())
                    else {
                        continue;
                    };
                    let n = n as usize;
                    if n > remaining {
                        continue;
                    }
                    if let Some(rows) =
                        classes.get(start as usize..(start as usize).saturating_add(n))
                    {
                        groups.insert(i, rows.to_vec());
                        remaining -= n;
                    }
                }
                _ => {}
            }
        }
        groups
    }
}
