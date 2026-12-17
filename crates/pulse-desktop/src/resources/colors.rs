// SPDX-License-Identifier: GPL-3.0-only
//! Adapted from PulseDEX 1.1.0 resources/binary.rs. Only literal colors are writable.
use pulse_dex::resources::{EntryValue, ResourceId, ResourceTable, Value};
type Result<T> = std::result::Result<T, String>;
fn invalid(e: impl std::fmt::Display) -> String {
    e.to_string()
}
use std::ops::Range;
fn word(d: &[u8], p: usize) -> Result<usize> {
    let s = d
        .get(p..p + 4)
        .ok_or_else(|| invalid("Truncated ARSC word"))?;
    Ok(u32::from_le_bytes(s.try_into().unwrap()) as usize)
}
fn short(d: &[u8], p: usize) -> Result<usize> {
    let s = d
        .get(p..p + 2)
        .ok_or_else(|| invalid("Truncated ARSC halfword"))?;
    Ok(u16::from_le_bytes(s.try_into().unwrap()) as usize)
}
fn children(d: &[u8], ty: usize) -> Result<Vec<Range<usize>>> {
    let end = word(d, 4)?;
    let mut pos = short(d, 2)?;
    if end != d.len() || pos < 8 || pos > end {
        return Err(invalid("Invalid ARSC container"));
    }
    let mut result = Vec::new();
    while pos < end {
        let size = word(d, pos + 4)?;
        if size < 8 || size > end - pos {
            return Err(invalid("Invalid ARSC chunk length"));
        }
        if short(d, pos)? == ty {
            result.push(pos..pos + size)
        }
        pos += size;
    }
    Ok(result)
}

// Locate the 32-bit color in a dense, sparse or offset16 type chunk.
fn value_offset(d: &[u8], target: usize) -> Result<usize> {
    let header = short(d, 2)?;
    let flags = short(d, 8)? >> 8;
    let count = word(d, 12)?;
    let start = word(d, 16)?;
    let slot = |i: usize| -> Result<(usize, usize)> {
        if flags & 1 != 0 {
            Ok((short(d, header + i * 4)?, short(d, header + i * 4 + 2)? * 4))
        } else if flags & 2 != 0 {
            let v = short(d, header + i * 2)?;
            Ok((i, if v == 0xffff { usize::MAX } else { v * 4 }))
        } else {
            Ok((i, word(d, header + i * 4)?))
        }
    };
    let mut offset = None;
    for i in 0..count {
        let (index, p) = slot(i)?;
        if index == target {
            offset = Some(p);
            break;
        }
    }
    let offset = offset
        .filter(|&p| p < d.len())
        .ok_or_else(|| invalid("Missing color slot"))?;
    for i in 0..count {
        let (index, p) = slot(i)?;
        if index != target && p == offset {
            return Err(invalid("Shared physical resource entry"));
        }
    }
    let entry = start + offset;
    let flags = short(d, entry + 2)?;
    let data = if flags & 8 != 0 {
        entry + 4
    } else {
        entry + short(d, entry)? + 4
    };
    if flags & 1 != 0 || !matches!(d.get(data - 1), Some(28..=31)) {
        return Err(invalid("Expected a simple color entry"));
    }
    Ok(data)
}

fn locate(d: &[u8], id: ResourceId, mut ordinal: usize) -> Result<usize> {
    for package in children(d, 0x200)? {
        let pkg = &d[package.clone()];
        if word(pkg, 8)? != usize::from(id.package()) {
            continue;
        }
        let base = if short(pkg, 2)? >= 288 {
            word(pkg, 284)?
        } else {
            0
        };
        for ty in children(pkg, 0x201)? {
            if base + (short(&pkg[ty.clone()], 8)? & 0xff) != usize::from(id.type_id()) {
                continue;
            }
            if ordinal == 0 {
                return Ok(package.start
                    + ty.start
                    + value_offset(&pkg[ty], usize::from(id.entry()))?);
            }
            ordinal -= 1;
        }
    }
    Err(invalid("Missing ARSC type chunk"))
}

pub fn replace(data: &mut [u8], id: ResourceId, config: &str, argb: u32) -> Result<()> {
    let table = ResourceTable::parse(data).map_err(invalid)?;
    let ty = table
        .packages()
        .iter()
        .find(|p| p.id() == id.package())
        .and_then(|p| p.types().iter().find(|t| t.id() == id.type_id()))
        .ok_or("Unknown type")?;
    let mut configs = ty.configs().enumerate().filter(|(_, c)| {
        if c.is_default() {
            config == "default"
        } else {
            c.to_string() == config
        }
    });
    let (ordinal, cfg) = configs.next().ok_or("Unknown configuration")?;
    if configs.next().is_some() {
        return Err("Ambiguous configuration".into());
    }
    let Some(EntryValue::Simple(Value::Color(old))) = table.get(id).and_then(|r| r.value(cfg))
    else {
        return Err("Not a literal color".into());
    };
    let pos = locate(data, id, ordinal)?;
    if word(data, pos)? != old.argb as usize {
        return Err("Unexpected color offset".into());
    }
    let cfg = *cfg;
    drop(configs);
    data[pos - 1] = 28;
    data[pos..pos + 4].copy_from_slice(&argb.to_le_bytes());
    if !matches!(ResourceTable::parse(data).map_err(invalid)?.get(id).and_then(|r|r.value(&cfg)),Some(EntryValue::Simple(Value::Color(c))) if c.argb==argb)
    {
        return Err("Color verification failed".into());
    }
    Ok(())
}
