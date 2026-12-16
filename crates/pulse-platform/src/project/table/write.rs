use super::*;

pub(super) fn table(model: &Table) -> Result<Vec<u8>> {
    let mut strings = Pool::default();
    let mut packages = vec![];
    let mut budget = Budget(256 * 1024 * 1024);
    for pkg in &model.packages {
        packages.extend(package(pkg, &mut strings, &mut budget)?);
    }
    let mut out = header(2, 12);
    put(&mut out, 8, model.packages.len())?;
    out.extend(strings.write()?);
    out.extend(packages);
    finish(out)
}
fn package(pkg: &Package, strings: &mut Pool, budget: &mut Budget) -> Result<Vec<u8>> {
    if pkg.name.encode_utf16().count() > 127
        || pkg.name.contains('\0')
        || pkg.type_names.len() > 255
    {
        return Err("Invalid package name or type count".into());
    }
    let mut keys = Pool::default();
    let mut body = vec![];
    let mut ids = BTreeSet::new();
    for spec in &pkg.types {
        if spec.id == 0
            || spec.id as usize > pkg.type_names.len()
            || spec.id.checked_add(pkg.type_id_offset).is_none()
            || !ids.insert(spec.id)
            || spec.masks.len() > 65536
        {
            return Err("Invalid resource type ID or size".into());
        }
        let mut chunk = header(0x202, 16);
        chunk[8] = spec.id;
        put(&mut chunk, 12, spec.masks.len())?;
        for mask in &spec.masks {
            push(&mut chunk, *mask)
        }
        body.extend(finish(chunk)?);
        let mut names = BTreeMap::new();
        let mut configs = BTreeSet::new();
        for config in &spec.configurations {
            if !configs.insert(&config.qualifiers) {
                return Err("Duplicate resource configuration".into());
            }
            for entry in &config.entries {
                if names
                    .insert(entry.slot, &entry.name)
                    .is_some_and(|old| old != &entry.name)
                {
                    return Err(
                        format!("Conflicting names for resource slot {}", entry.slot).into(),
                    );
                }
            }
            budget
                .take(4 * spec.masks.len() + config.qualifiers.len() + config.entries.len() * 16)?;
            body.extend(variant(spec, config, &mut keys, strings)?);
        }
    }
    for meta in &pkg.metadata {
        let c = chunk(meta, 0)?;
        if !matches!(c.kind, 0x203..=0x206) || c.data.len() != meta.len() {
            return Err("Invalid package metadata".into());
        }
        body.extend(meta);
    }
    let mut out = header(0x200, 288);
    put(&mut out, 8, pkg.id as usize)?;
    for (i, ch) in pkg.name.encode_utf16().enumerate() {
        out[12 + 2 * i..14 + 2 * i].copy_from_slice(&ch.to_le_bytes());
    }
    put(&mut out, 268, 288)?;
    put(&mut out, 272, pkg.last_public_type as usize)?;
    put(&mut out, 280, pkg.last_public_key as usize)?;
    put(&mut out, 284, pkg.type_id_offset as usize)?;
    out.extend(Pool::names(&pkg.type_names)?);
    let keys_start = out.len();
    put(&mut out, 276, keys_start)?;
    out.extend(keys.write()?);
    out.extend(body);
    finish(out)
}
fn variant(spec: &Spec, config: &Config, keys: &mut Pool, strings: &mut Pool) -> Result<Vec<u8>> {
    let q = &config.qualifiers;
    if q.len() < 28 || !q.len().is_multiple_of(4) || num(q, 0)? != q.len() {
        return Err("Invalid ResTable_config length".into());
    }
    let h = 20 + q.len();
    let start = h + spec.masks.len() * 4;
    let mut out = header(0x201, h.try_into()?);
    out[8] = spec.id;
    put(&mut out, 12, spec.masks.len())?;
    put(&mut out, 16, start)?;
    out[20..].copy_from_slice(q);
    out.resize(start, 0xff);
    let mut prev = None;
    for entry in &config.entries {
        let index = usize::from(entry.slot);
        if index >= spec.masks.len() || prev.is_some_and(|p| p >= index) || entry.flags & !0xf6 != 0
        {
            return Err(format!("Invalid or unordered slot {} in type {}", index, spec.id).into());
        }
        prev = Some(index);
        let offset = out.len() - start;
        put(&mut out, h + index * 4, offset)?;
        if matches!(entry.value, Value::XmlString) {
            return Err(format!("Missing string {} in res/values XML", entry.name).into());
        }
        let key = keys.intern(Text::Plain(entry.name.clone()))?;
        if let Value::Bag { parent, items } = &entry.value {
            half(&mut out, 16);
            half(&mut out, entry.flags | 1);
            push(&mut out, key);
            push(&mut out, *parent);
            push(&mut out, items.len().try_into()?);
            for item in items {
                push(&mut out, item.key);
                value(&mut out, &item.value, strings)?;
            }
        } else {
            half(&mut out, 8);
            half(&mut out, entry.flags);
            push(&mut out, key);
            value(&mut out, &entry.value, strings)?;
        }
    }
    finish(out)
}
fn value(out: &mut Vec<u8>, v: &Value, strings: &mut Pool) -> Result<()> {
    let (kind, data) = match *v {
        Value::Text(ref s) => (3, strings.intern(s.clone())?),
        Value::Integer(n) => (16, n as u32),
        Value::Boolean(b) => (18, if b { u32::MAX } else { 0 }),
        Value::Hex(n) => (17, n),
        Value::Dimension(n) => (5, n),
        Value::Fraction(n) => (6, n),
        Value::FloatBits(n) => (4, n),
        Value::Reference(id) => (1, id),
        Value::Attribute(id) => (2, id),
        Value::Color {
            format: kind,
            argb: data,
        } if (28..=31).contains(&kind) => (kind, data),
        Value::Raw { kind, data } if !matches!(kind,1..=6|16..=18|28..=31) => (kind, data),
        _ => return Err("Invalid scalar or nested bag".into()),
    };
    out.extend([8, 0, 0, kind]);
    push(out, data);
    Ok(())
}
