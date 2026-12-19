use crate::Error;
use apkscope::{
    Apk, Axml, Limits, Manifest,
    manifest::value::{NoTable, Read, Text, Typed},
};
use serde::Serialize;

/// Metadata read from the binary Android manifest without resource resolution.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ManifestInfo {
    /// Android application identifier.
    pub package: String,
    /// Optional split name.
    pub split: Option<String>,
    /// Literal versionName; resource references are omitted.
    pub version_name: Option<String>,
    /// Combined major and low version code when present.
    pub version_code: Option<u64>,
    /// Declared minimum SDK, when readable.
    pub min_sdk: Option<i32>,
    /// Declared target SDK, when readable.
    pub target_sdk: Option<i32>,
}
fn literal(value: Text<'_>) -> Option<String> {
    if !matches!(value, Text::Pool(_)) {
        return None;
    }
    let mut s = String::new();
    value.write(&mut s).ok()?;
    Some(s)
}
pub(super) fn read(apk: &Apk<'_>, limits: &Limits) -> Result<ManifestInfo, Error> {
    let entry = apk
        .manifest_entry()
        .ok_or(Error::Invalid("missing AndroidManifest.xml"))?;
    if entry.uncompressed_size().max(entry.compressed_size()) > limits.inflate_bytes {
        return Err(Error::Invalid("manifest exceeds budget"));
    }
    let mut buf = Vec::new();
    let read = apk.zip().read(&entry, &mut buf, limits)?;
    if !read.crc_matches || read.data.len() as u64 != entry.uncompressed_size() {
        return Err(Error::Invalid("manifest CRC or length mismatch"));
    }
    let doc = Axml::parse(&read.data, limits)?;
    let m = Manifest::new(&doc)?;
    let text = |a: apkscope::axml::Attribute<'_>| literal(Typed::stored(&a).get_string());
    let number = |a: apkscope::axml::Attribute<'_>| match Typed::stored(&a).get_int() {
        Read::Value(v) => Some(u64::from(v as u32)),
        _ => None,
    };
    let package = m
        .package()
        .and_then(text)
        .filter(|s| !s.is_empty())
        .ok_or(Error::Invalid("missing package name"))?;
    let major = m.version_code_major().and_then(number).unwrap_or(0);
    Ok(ManifestInfo {
        package,
        split: m.split().and_then(text),
        version_name: m.version_name().and_then(text),
        version_code: m
            .version_code()
            .and_then(number)
            .map(|low| (major << 32) | low),
        min_sdk: m.min_sdk(&NoTable)?,
        target_sdk: m.target_sdk(&NoTable)?,
    })
}
