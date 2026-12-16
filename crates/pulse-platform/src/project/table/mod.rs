//! Editable resources.arsc model. IDs are package/type/slot, never pool indices.
use super::{Deserialize, Path, Result, Serialize, fs};
use pool::{Pool, Text};
use std::collections::{BTreeMap, BTreeSet};
mod pool;
mod read;
mod values;
mod write;

const FILE: &str = "resources.json";
struct Budget(usize);
impl Budget {
    fn take(&mut self, n: usize) -> Result<()> {
        self.0 = self
            .0
            .checked_sub(n)
            .ok_or("Expanded resource table exceeds limit")?;
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Table {
    packages: Vec<Package>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Package {
    id: u8,
    name: String,
    type_id_offset: u8,
    last_public_type: u32,
    last_public_key: u32,
    type_names: Vec<String>,
    types: Vec<Spec>,
    // Library mappings, overlay policies and staged aliases contain no pool indices.
    metadata: Vec<Vec<u8>>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Spec {
    id: u8,
    masks: Vec<u32>,
    configurations: Vec<Config>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Config {
    // Preserve the entire ResTable_config, including qualifiers introduced in new SDKs.
    qualifiers: Vec<u8>,
    entries: Vec<Entry>,
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Entry {
    slot: u16,
    name: String,
    #[serde(default, skip_serializing_if = "zero")]
    flags: u16,
    value: Value,
}
fn zero(n: &u16) -> bool {
    *n == 0
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
enum Value {
    XmlString,
    Text(Text),
    Reference(u32),
    Attribute(u32),
    Integer(i32),
    Hex(u32),
    Boolean(bool),
    Color { format: u8, argb: u32 },
    Dimension(u32),
    Fraction(u32),
    FloatBits(u32),
    Raw { kind: u8, data: u32 },
    Bag { parent: u32, items: Vec<Item> },
}
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Item {
    key: u32,
    value: Value,
}

fn slice(data: &[u8], at: usize, n: usize) -> Result<&[u8]> {
    Ok(data
        .get(at..at.checked_add(n).ok_or("Offset overflow")?)
        .ok_or("Truncated resource chunk")?)
}
fn short(d: &[u8], p: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(slice(d, p, 2)?.try_into()?))
}
fn word(d: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(slice(d, p, 4)?.try_into()?))
}
fn num(d: &[u8], p: usize) -> Result<usize> {
    Ok(word(d, p)? as usize)
}
fn utf16(d: &[u8]) -> Result<String> {
    Ok(char::decode_utf16(
        d.as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]])),
    )
    .collect::<std::result::Result<String, _>>()?)
}
struct Chunk<'a> {
    kind: u16,
    h: usize,
    data: &'a [u8],
}
fn chunk(d: &[u8], p: usize) -> Result<Chunk<'_>> {
    let kind = short(d, p)?;
    let h = short(d, p + 2)? as usize;
    let size = num(d, p + 4)?;
    if h < 8 || h > size || !size.is_multiple_of(4) {
        return Err("Invalid resource chunk size".into());
    }
    Ok(Chunk {
        kind,
        h,
        data: slice(d, p, size)?,
    })
}
fn header(kind: u16, len: u16) -> Vec<u8> {
    let mut out = vec![];
    half(&mut out, kind);
    half(&mut out, len);
    out.resize(len as usize, 0);
    out
}
fn put(d: &mut [u8], p: usize, n: usize) -> Result<()> {
    d.get_mut(p..p + 4)
        .ok_or("Invalid resource header")?
        .copy_from_slice(&u32::try_from(n)?.to_le_bytes());
    Ok(())
}
fn half(out: &mut Vec<u8>, v: u16) {
    out.extend(v.to_le_bytes())
}
fn push(out: &mut Vec<u8>, v: u32) {
    out.extend(v.to_le_bytes())
}
fn align(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0)
    }
}
fn finish(mut out: Vec<u8>) -> Result<Vec<u8>> {
    let n = out.len();
    put(&mut out, 4, n)?;
    Ok(out)
}
fn metadata_path(root: &Path) -> std::path::PathBuf {
    if root.join(".pulseapk").is_dir() {
        root.join(".pulseapk").join(FILE)
    } else {
        root.join(FILE)
    }
}
pub(super) fn decode(data: &[u8], root: &Path) -> Result<()> {
    let mut table = read::table(data)?;
    values::export(root, &mut table)?;
    let json = serde_json::to_vec_pretty(&table)?;
    if json.len() > 256 * 1024 * 1024 {
        return Err("Resource project too large".into());
    }
    fs::write(metadata_path(root), json)?;
    Ok(())
}
pub(super) fn build(root: &Path, linker: &super::link::Linker) -> Result<Vec<u8>> {
    let file = metadata_path(root);
    if fs::metadata(&file)?.len() > 256 * 1024 * 1024 {
        return Err("Resource project too large".into());
    }
    let mut table: Table = serde_json::from_slice(&fs::read(file)?)?;
    values::apply(root, &mut table, linker)?;
    let bytes = write::table(&table)?;
    // Re-read the serialized chunks before allowing publication.
    if read::table(&bytes)? != table {
        return Err("Resource table failed round-trip verification".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
