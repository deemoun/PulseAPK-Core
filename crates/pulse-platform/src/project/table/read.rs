use super::*;

pub(super) fn table(data: &[u8]) -> Result<Table> {
    let c = chunk(data, 0)?;
    if c.kind != 2 || c.h != 12 || c.data.len() != data.len() {
        return Err("Invalid resource table".into());
    }
    let mut budget = Budget(192 * 1024 * 1024);
    let strings = pool::read(&data[c.h..], &mut budget)?;
    let mut p = c.h + chunk(data, c.h)?.data.len();
    let mut packages = vec![];
    while p < data.len() {
        let pkg = chunk(data, p)?;
        p += pkg.data.len();
        packages.push(package(pkg, &strings, &mut budget)?);
    }
    if packages.len() != num(data, 8)? {
        return Err("Resource package count mismatch".into());
    }
    Ok(Table { packages })
}

fn package(c: Chunk<'_>, strings: &[Text], budget: &mut Budget) -> Result<Package> {
    if c.kind != 0x200 || !matches!(c.h, 284 | 288) {
        return Err("Unsupported package header".into());
    }
    let d = c.data;
    let mut name = utf16(slice(d, 12, 256)?)?;
    if let Some(i) = name.find('\0') {
        name.truncate(i)
    }
    let type_pos = num(d, 268)?;
    let key_pos = num(d, 276)?;
    let types = pool::read(d.get(type_pos..).ok_or("Bad type pool")?, budget)?;
    let keys = pool::read(d.get(key_pos..).ok_or("Bad key pool")?, budget)?;
    let mut pkg = Package {
        id: word(d, 8)?.try_into()?,
        name,
        type_id_offset: if c.h == 288 {
            word(d, 284)?.try_into()?
        } else {
            0
        },
        last_public_type: word(d, 272)?,
        last_public_key: word(d, 280)?,
        type_names: (0..types.len())
            .map(|i| pool::name(&types, i, budget))
            .collect::<Result<_>>()?,
        types: vec![],
        metadata: vec![],
    };
    let mut p = c.h;
    let mut ids = BTreeMap::new();
    while p < d.len() {
        let ch = chunk(d, p)?;
        let b = ch.data;
        match ch.kind {
            1 if p == type_pos || p == key_pos => (),
            0x202 if ch.h == 16 => {
                let id = b[8];
                let count = num(b, 12)?;
                if id == 0
                    || id as usize > types.len()
                    || count > 65536
                    || b.len() != 16 + 4 * count
                    || ids.insert(id, pkg.types.len()).is_some()
                {
                    return Err("Invalid type spec".into());
                }
                budget.take(4 * count + 80)?;
                let masks = (0..count)
                    .map(|i| word(b, 16 + 4 * i))
                    .collect::<Result<_>>()?;
                pkg.types.push(Spec {
                    id,
                    masks,
                    configurations: vec![],
                });
            }
            0x201 if ch.h >= 24 => {
                let index = *ids.get(&b[8]).ok_or("Resource type missing spec")?;
                let spec = &mut pkg.types[index];
                spec.configurations
                    .push(config(&ch, spec.masks.len(), &keys, strings, budget)?);
            }
            0x203..=0x206 => {
                budget.take(b.len())?;
                pkg.metadata.push(b.to_vec())
            }
            _ => return Err(format!("Unsupported package chunk {:#x}", ch.kind).into()),
        }
        p += b.len();
    }
    Ok(pkg)
}

fn config(
    c: &Chunk<'_>,
    slots: usize,
    keys: &[Text],
    strings: &[Text],
    budget: &mut Budget,
) -> Result<Config> {
    let d = c.data;
    let flags = d[9];
    let n = num(d, 12)?;
    let base = num(d, 16)?;
    let sparse = flags & 1 != 0;
    let narrow = flags & 2 != 0;
    if flags > 2
        || n > slots
        || base < c.h + n * if narrow { 2 } else { 4 }
        || base > d.len()
        || num(d, 20)? + 20 != c.h
    {
        return Err("Invalid resource offsets or configuration".into());
    }
    budget.take(c.h + 64)?;
    let mut entries = vec![];
    for i in 0..n {
        let (slot, off) = if sparse {
            (
                short(d, c.h + 4 * i)? as usize,
                4 * short(d, c.h + 4 * i + 2)? as usize,
            )
        } else if narrow {
            let v = short(d, c.h + 2 * i)?;
            if v == u16::MAX {
                continue;
            }
            (i, 4 * v as usize)
        } else {
            let v = word(d, c.h + 4 * i)?;
            if v == u32::MAX {
                continue;
            }
            (i, v as usize)
        };
        if slot >= slots || off % 4 != 0 {
            return Err("Invalid entry offset".into());
        }
        budget.take(128)?;
        let entry = d.get(base + off..).ok_or("Invalid entry")?;
        let size = short(entry, 0)? as usize;
        let flags = short(entry, 2)?;
        let key = num(entry, 4)?;
        let (key, value) = if flags & 8 != 0 {
            (
                size,
                scalar((flags >> 8) as u8, key as u32, strings, budget)?,
            )
        } else if flags & 1 != 0 {
            if size != 16 {
                return Err("Bad bag header".into());
            }
            let parent = word(entry, 8)?;
            let count = num(entry, 12)?;
            budget.take(96 * count)?;
            let mut items = vec![];
            for j in 0..count {
                let p = size + 12 * j;
                items.push(Item {
                    key: word(entry, p)?,
                    value: typed(entry, p + 4, strings, budget)?,
                });
            }
            (key, Value::Bag { parent, items })
        } else {
            if size != 8 {
                return Err("Bad entry size".into());
            }
            (key, typed(entry, size, strings, budget)?)
        };
        entries.push(Entry {
            slot: slot as u16,
            name: pool::name(keys, key, budget)?,
            flags: flags & 0xf6,
            value,
        });
    }
    Ok(Config {
        qualifiers: d[20..c.h].to_vec(),
        entries,
    })
}
fn typed(d: &[u8], pos: usize, strings: &[Text], budget: &mut Budget) -> Result<Value> {
    if short(d, pos)? != 8 {
        return Err("Invalid typed resource value".into());
    }
    let data = word(d, pos + 4)?;
    scalar(d[pos + 3], data, strings, budget)
}
fn scalar(kind: u8, data: u32, strings: &[Text], budget: &mut Budget) -> Result<Value> {
    Ok(match kind {
        1 => Value::Reference(data),
        2 => Value::Attribute(data),
        3 => Value::Text(pool::text(strings, data, budget)?),
        4 => Value::FloatBits(data),
        5 => Value::Dimension(data),
        6 => Value::Fraction(data),
        16 => Value::Integer(data as i32),
        17 => Value::Hex(data),
        18 => Value::Boolean(data != 0),
        28..=31 => Value::Color {
            format: kind,
            argb: data,
        },
        _ => Value::Raw { kind, data },
    })
}
