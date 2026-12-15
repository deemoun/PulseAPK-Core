// Keep resource IDs, package chunks and configurations stable. Only rewrite
// unstyled, unshared string values in the global string pool.
use super::{Path, Result, fs};
use apk::res::{EntryValue, ResourceTable, Value};
use std::collections::BTreeMap;
type Strings = BTreeMap<String, String>;
fn entries(data: &[u8]) -> Result<Strings> {
    let table = ResourceTable::parse(data)?;
    let mut strings = Strings::new();
    for r in table.resources() {
        if r.type_name() == "string"
            && let Some(EntryValue::Simple(Value::String(text))) = r.default_value()
            && strings.insert(r.name().to_string(), text).is_some()
        {
            return Err("Ambiguous resource package".into());
        }
    }
    Ok(strings)
}
pub(super) fn decode(data: &[u8], root: &Path) -> Result<()> {
    fs::write(
        root.join("strings.json"),
        serde_json::to_vec_pretty(&entries(data)?)?,
    )?;
    Ok(())
}
fn word(d: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        d.get(i..i + 4)
            .ok_or("Incomplete resource table")?
            .try_into()?,
    ) as usize)
}
fn put(data: &mut [u8], i: usize, n: usize) -> Result<()> {
    data.get_mut(i..i + 4)
        .ok_or("Bad pool header")?
        .copy_from_slice(&u32::try_from(n)?.to_le_bytes());
    Ok(())
}
fn encoded(text: &str, utf8: bool) -> Result<Vec<u8>> {
    let mut out = vec![];
    let units = text.encode_utf16().count();
    if text.len() > 32767 || text.contains('\0') {
        return Err("Unsupported string length or NUL".into());
    }
    if utf8 {
        for len in [units, text.len()] {
            if len >= 128 {
                out.push(128 | (len >> 8) as u8)
            }
            out.push(len as u8)
        }
        out.extend(text.as_bytes());
        out.push(0);
    } else {
        out.extend((units as u16).to_le_bytes());
        for unit in text.encode_utf16().chain([0]) {
            out.extend(unit.to_le_bytes())
        }
    }
    Ok(out)
}
pub(super) fn build(mut data: Vec<u8>, root: &Path) -> Result<Vec<u8>> {
    let old = entries(&data)?;
    let new: Strings = serde_json::from_slice(&fs::read(root.join("strings.json"))?)?;
    if !old.keys().eq(new.keys()) {
        return Err("Use Apktool to add or remove resources".into());
    }
    if new == old {
        return Ok(data);
    }
    let pool = 12;
    let end = pool + word(&data, pool + 4)?;
    let count = word(&data, pool + 8)?;
    let flags = word(&data, pool + 16)?;
    let start = pool + word(&data, pool + 20)?;
    if word(&data, pool)? != 0x001c0001
        || word(&data, pool + 12)? != 0
        || flags & 1 != 0
        || start < pool + 28 + count * 4
        || start > end
        || end > data.len()
    {
        return Err("Unsupported resource pool. Use Apktool.".into());
    }
    let utf8 = flags & 256 != 0;
    let mut offsets = BTreeMap::new();
    for i in 0..count {
        let pos = pool + 28 + i * 4;
        let offset = start + word(&data, pos)?;
        if offset >= end {
            return Err("Bad string offset".into());
        }
        offsets.insert(offset, pos);
    }
    let mut extra = vec![];
    let table = ResourceTable::parse(&data)?;
    let mut uses = BTreeMap::new();
    for r in table.resources() {
        for (_, v) in r.values() {
            match v {
                EntryValue::Simple(Value::String(s)) => *uses.entry(s).or_insert(0usize) += 1,
                EntryValue::Bag(_) => {
                    return Err("Use Apktool to edit strings in tables with complex entries".into());
                }
                _ => (),
            }
        }
    }
    let mut updates = vec![];
    for (name, text) in &new {
        let prev = &old[name];
        if text == prev {
            continue;
        }
        if uses.get(prev) != Some(&1) {
            return Err(format!("Shared resource string {name}").into());
        }
        let bytes = encoded(prev, utf8)?;
        let mut matches = offsets
            .iter()
            .filter(|(off, _)| data[**off..end].starts_with(&bytes));
        let pos = *matches.next().ok_or("String pool entry missing")?.1;
        if matches.next().is_some() {
            return Err("Ambiguous string pool entry".into());
        }
        updates.push((pos, end - start + extra.len()));
        extra.extend(encoded(text, utf8)?);
    }
    for (pos, offset) in updates {
        put(&mut data, pos, offset)?
    }
    while extra.len() % 4 != 0 {
        extra.push(0)
    }
    let size = data.len() + extra.len();
    put(&mut data, 4, size)?;
    put(&mut data, pool + 4, end - pool + extra.len())?;
    data.splice(end..end, extra);
    if entries(&data)? != new {
        return Err("Resource verification failed".into());
    }
    Ok(data)
}
