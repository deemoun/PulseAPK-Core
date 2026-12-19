//! Embedded little-endian player TypeTrees, formats 17 through 22.
use super::*;
fn label(pool: &[u8], offset: usize) -> Result<String> {
    if offset & 0x80000000 != 0 {
        let id = offset & 0x7fffffff;
        return Ok(match id {
            55 => "Base",
            81 => "char",
            86 => "ColorRGBA",
            155 => "first",
            172 => "GameObject",
            241 => "map",
            263 => "MonoBehaviour",
            543 => "pair",
            778 => "second",
            981 => "vector",
            988 => "Vector2f",
            997 => "Vector3f",
            1006 => "Vector4f",
            117 => "double",
            789 => "short",
            800 => "SInt16",
            814 => "SInt64",
            821 => "SInt8",
            907 => "UInt16",
            921 => "UInt64",
            49 => "Array",
            76 => "bool",
            106 => "data",
            161 => "float",
            222 => "int",
            349 => "m_Enabled",
            374 => "m_GameObject",
            427 => "m_Name",
            490 => "m_Script",
            795 => "size",
            807 => "SInt32",
            840 => "string",
            914 => "UInt32",
            928 => "UInt8",
            _ => return Ok(format!("common_{id}")),
        }
        .into());
    }
    let bytes = pool.get(offset..).ok_or("string pool")?;
    let n = bytes
        .iter()
        .take(1024)
        .position(|v| *v == 0)
        .ok_or("unterminated tree string")?;
    Ok(utf(&bytes[..n])?.into())
}
/// Serialized schema node in depth-first order.
#[derive(Debug, Serialize)]
pub struct Node {
    /// Type identifier.
    pub ty: String,
    /// Field name.
    pub name: String,
    /// Depth in the tree.
    pub level: u8,
    /// Fixed field bytes or -1 for variable.
    pub size: i32,
    /// Align after field.
    pub align: bool,
}
/// Read an embedded schema for a specific object ID.
pub fn tree(b: &[u8], id: i64) -> Result<Vec<Node>> {
    let v = u32::from_be_bytes(slice(b, 8, 4)?.try_into().unwrap());
    if !(17..=22).contains(&v) || slice(b, 16, 1)?[0] != 0 {
        return Err("expected little-endian format 17–22".into());
    }
    let mut p = if v == 22 { 48 } else { 20 };
    p += slice(b, p, b.len().saturating_sub(p))?
        .iter()
        .take(128)
        .position(|&c| c == 0)
        .ok_or("version")?
        + 5;
    if slice(b, p, 1)?[0] != 1 {
        return Err("no embedded TypeTree".into());
    }
    let count = word(b, p + 1)?;
    p += 5;
    if count > 65536 {
        return Err("type limit".into());
    }
    let mut types = vec![];
    let stride = if v >= 19 { 32 } else { 24 };
    for _ in 0..count {
        p += if word(b, p)? == 114 { 39 } else { 23 };
        let n = word(b, p)?;
        let len = word(b, p + 4)?;
        p += 8;
        if n > 65536 || len > 8 << 20 {
            return Err("schema limit".into());
        }
        let data = slice(b, p, n * stride)?;
        p += n * stride;
        types.push((data, slice(b, p, len)?));
        p += len;
        if v >= 21 {
            let deps = word(b, p)?;
            if deps > 65536 {
                return Err("dependency limit".into());
            }
            p += 4 + 4 * deps
        }
    }
    let objects = word(b, p)?;
    p += 4;
    if objects > MAX {
        return Err("object limit".into());
    }
    for _ in 0..objects {
        p = p.next_multiple_of(4);
        let row = slice(b, p, if v == 22 { 24 } else { 20 })?;
        p += row.len();
        if i64::from_le_bytes(row[..8].try_into().unwrap()) != id {
            continue;
        }
        let (nodes, pool) = types.get(word(row, row.len() - 4)?).ok_or("invalid type")?;
        let mut budget = 8usize << 20;
        return nodes
            .chunks_exact(stride)
            .map(|r| {
                let ty = label(pool, word(r, 4)?)?;
                let name = label(pool, word(r, 8)?)?;
                budget = budget
                    .checked_sub(ty.len() + name.len() + 64)
                    .ok_or("tree budget")?;
                Ok(Node {
                    level: r[2],
                    ty,
                    name,
                    size: word(r, 12)? as i32,
                    align: word(r, 20)? & 0x4000 != 0,
                })
            })
            .collect();
    }
    Err("unknown object".into())
}
fn decode(
    nodes: &[Node],
    b: &[u8],
    p: &mut usize,
    refs: &mut Vec<String>,
    budget: &mut usize,
) -> Result<Value> {
    let n = nodes.first().ok_or("missing field")?;
    if n.level > 48 {
        return Err("tree depth".into());
    }
    *budget = budget
        .checked_sub(128 + n.name.len())
        .ok_or("value limit")?;
    let value = match n.ty.as_str() {
        "string" => {
            let len = word(b, *p)?;
            *budget = budget.checked_sub(len).ok_or("string limit")?;
            let s = utf(slice(b, *p + 4, len)?)?;
            *p = (*p + 4 + len).next_multiple_of(4);
            json!(s)
        }
        "Array" => {
            let count = word(b, *p)?;
            *p += 4;
            if count > 65536 || nodes.len() < 3 {
                return Err("array layout".into());
            }
            let mut items = vec![];
            for _ in 0..count {
                items.push(decode(&nodes[2..], b, p, refs, budget)?)
            }
            Value::Array(items)
        }
        _ if nodes.len() > 1 => {
            let mut fields = serde_json::Map::new();
            let mut i = 1;
            while i < nodes.len() {
                let child = &nodes[i];
                if child.level != n.level + 1 {
                    return Err("invalid depth".into());
                }
                let mut j = i + 1;
                while j < nodes.len() && nodes[j].level > child.level {
                    j += 1
                }
                let val = decode(&nodes[i..j], b, p, refs, budget)?;
                if fields.insert(child.name.clone(), val).is_some() {
                    return Err("duplicate field".into());
                }
                i = j;
            }
            if let (Some(file), Some(obj)) = (fields.get("m_FileID"), fields.get("m_PathID"))
                && obj.as_i64().is_some_and(|x| x != 0)
            {
                refs.push(format!("{file}#object:{obj}"))
            }
            Value::Object(fields)
        }
        _ => {
            let len = usize::try_from(n.size).map_err(|_| "variable field")?;
            let bytes = slice(b, *p, len)?;
            *p += len;
            match (n.ty.as_str(), len) {
                ("double", 8) => json!(f64::from_le_bytes(bytes.try_into().unwrap())),
                ("UInt64", 8) => json!(u64::from_le_bytes(bytes.try_into().unwrap())),
                ("SInt8", 1) => json!(bytes[0] as i8),
                ("short" | "SInt16", 2) => json!(short(bytes, 0)? as i16),
                ("bool", 1) => json!(bytes[0] != 0),
                ("float", 4) => json!(f32::from_le_bytes(bytes.try_into().unwrap())),
                ("UInt32", 4) => json!(word(bytes, 0)?),
                (_, 1) => json!(bytes[0]),
                (_, 2) => json!(short(bytes, 0)?),
                (_, 4) => json!(word(bytes, 0)? as i32),
                (_, 8) => json!(i64::from_le_bytes(bytes.try_into().unwrap())),
                _ => json!({"raw_bytes":len}),
            }
        }
    };
    if n.align {
        *p = p.next_multiple_of(4)
    }
    if *p > b.len() {
        return Err("alignment past end".into());
    }
    Ok(value)
}
impl Session<'_> {
    /// Read fields and PPtr links using the object's embedded type information.
    pub fn typed_object(&self, path: &str, id: i64) -> Result<(Value, Vec<String>)> {
        let nodes = tree(&self.read(path)?, id)?;
        let f = self.serialized_file(path)?;
        let b = f
            .bytes(f.object(id).ok_or("missing object")?)
            .ok_or("missing bytes")?;
        let mut refs = vec![];
        let mut p = 0;
        let value = decode(&nodes, b, &mut p, &mut refs, &mut (16 << 20))?;
        if p != b.len() {
            return Err("schema did not consume object".into());
        }
        Ok((value, refs))
    }
    /// Compare serialized object bytes by local object ID.
    pub fn object_diff(
        &self,
        path: &str,
        other: &Session<'_>,
        target: &str,
    ) -> Result<crate::Delta> {
        let a = self.serialized_file(path)?;
        let b = other.serialized_file(target)?;
        let mut delta = crate::Delta::default();
        for o in a.objects() {
            delta.bytes -= o.size() as i128;
            match b.object(o.path_id()) {
                None => delta.removed.push(o.path_id().to_string()),
                Some(new) if new.class_id() != o.class_id() || b.bytes(new) != a.bytes(o) => {
                    delta.changed.push(o.path_id().to_string())
                }
                _ => {}
            }
        }
        for o in b.objects() {
            delta.bytes += o.size() as i128;
            if a.object(o.path_id()).is_none() {
                delta.added.push(o.path_id().to_string())
            }
        }
        Ok(delta)
    }
}
