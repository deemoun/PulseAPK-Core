//! Offline previews and generated-to-original source navigation.
use super::*;
#[cfg(feature = "unity")]
use std::io::Cursor;
#[cfg(feature = "unity")]
use unity_bundle_assets::{SerializedFile, Texture2D};
/// A position in a source map. Line and column numbers are zero-based.
#[derive(Debug, Serialize)]
pub struct SourcePosition {
    /// Original source path as embedded in the map.
    pub source: String,
    /// Optional source root.
    pub root: Option<String>,
    /// Original line.
    pub line: u32,
    /// Original column.
    pub column: u32,
    /// Optional original symbol.
    pub name: Option<String>,
}
/// Resolve one generated position in a plain or indexed source map.
pub fn lookup(map: &[u8], line: u32, col: u32) -> Result<Option<SourcePosition>> {
    let v: Value = serde_json::from_slice(map).map_err(|e| e.to_string())?;
    if v["version"] != 3 {
        return Err("expected source map v3".into());
    }
    let (map, l, c) = if let Some(parts) = v["sections"].as_array() {
        let coord = |value: &Value| {
            value
                .as_u64()
                .and_then(|x| u32::try_from(x).ok())
                .ok_or("invalid section offset")
        };
        let mut found = None;
        for part in parts {
            let a = coord(&part["offset"]["line"])?;
            let b = coord(&part["offset"]["column"])?;
            if (a, b) > (line, col) {
                break;
            }
            found = Some((
                &part["map"],
                line - a,
                if a == line { col - b } else { col },
            ));
        }
        let Some(x) = found else { return Ok(None) };
        x
    } else {
        (&v, line, col)
    };
    let sm =
        oxc_sourcemap::SourceMap::from_json_string(&map.to_string()).map_err(|e| e.to_string())?;
    let table = sm.generate_lookup_table();
    let Some(token) = sm
        .lookup_source_view_token(&table, l, c)
        .filter(|t| t.get_dst_line() == l)
    else {
        return Ok(None);
    };
    let (source, line, column, name) = token.to_tuple();
    Ok(source.map(|s| SourcePosition {
        source: s.to_owned(),
        root: sm.get_source_root().map(str::to_owned),
        line,
        column,
        name: name.map(str::to_owned),
    }))
}
#[cfg(feature = "unity")]
pub(super) fn sibling(path: &str, stream: &str) -> Result<String> {
    let filename = stream
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && *s != ".." && *s != ".")
        .ok_or("invalid stream")?;
    Ok(format!(
        "{}{filename}",
        &path[..path.rfind('/').map_or(0, |n| n + 1)]
    ))
}
impl Session<'_> {
    /// Translate a JS bundle coordinate through an embedded map.
    pub fn source_position(
        &self,
        path: &str,
        line: u32,
        col: u32,
    ) -> Result<Option<SourcePosition>> {
        lookup(&self.payload(path)?, line, col)
    }
    #[cfg(feature = "unity")]
    pub(super) fn serialized_file(&self, path: &str) -> Result<SerializedFile> {
        SerializedFile::parse_with(self.read(path)?, unity::limits(self.budget))
            .map_err(|e| e.to_string())
    }
    /// Decode a Unity texture directly from the APK or its sibling resource. Returns PNG.
    #[cfg(feature = "unity")]
    pub fn texture(&self, path: &str, id: i64) -> Result<Vec<u8>> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 28)
            .ok_or("missing Texture2D")?;
        let stream;
        let (width, height, format, bytes) = match Texture2D::read(&f, o) {
            Ok(t) => {
                let bytes = if let Some(info) = t.stream.as_ref().filter(|v| v.size > 0) {
                    stream = self.payload(&sibling(path, &info.path)?)?;
                    slice(
                        &stream,
                        info.offset.try_into().map_err(|_| "stream offset")?,
                        info.size as usize,
                    )?
                } else {
                    t.image_data
                };
                (t.width, t.height, t.format, bytes)
            }
            // Unity 2021.3 Android player with compact streaming flags.
            Err(_) if f.unity_version().starts_with("2021.3.") => {
                let raw = f.bytes(o).ok_or("missing texture data")?;
                let start = (4 + word(raw, 0)?).next_multiple_of(4);
                let r = raw.get(start..).ok_or("missing texture fields")?;
                let len = word(r, 100)?;
                if word(r, 20)? != 0
                    || word(r, 80)? != 0
                    || word(r, 84)? != 0
                    || len > 4096
                    || !r
                        .get((104 + len).next_multiple_of(4)..)
                        .is_some_and(|tail| {
                            matches!(tail.len(), 0 | 24) && tail.iter().all(|b| *b == 0)
                        })
                {
                    return Err("unsupported 2021 texture layout".into());
                }
                let filename = utf(slice(r, 104, len)?)?;
                if !filename.ends_with(".resS") {
                    return Err("expected a texture resource".into());
                }
                let offset = u64::from_le_bytes(slice(r, 88, 8)?.try_into().unwrap());
                stream = self.payload(&sibling(path, filename)?)?;
                (
                    word(r, 8)? as u32,
                    word(r, 12)? as u32,
                    word(r, 24)? as i32,
                    slice(
                        &stream,
                        offset.try_into().map_err(|_| "offset")?,
                        word(r, 96)?,
                    )?,
                )
            }
            Err(e) => return Err(e.to_string()),
        };
        if width == 0
            || height == 0
            || width > 16384
            || height > 16384
            || u64::from(width) * u64::from(height) > 16_777_216
        {
            return Err("invalid texture dimensions or pixel limit".into());
        }
        let rgba = if matches!(format, 10 | 12 | 25..=27 | 34 | 41..=59) {
            let mut pixels = vec![0; (width * height) as usize];
            if format >= 48 {
                let block = [4, 5, 6, 8, 10, 12][(format as usize - 48) % 6];
                texture2ddecoder::decode_astc(
                    bytes,
                    width as usize,
                    height as usize,
                    block,
                    block,
                    &mut pixels,
                )
                .map_err(str::to_string)?;
            } else {
                let decode = match format {
                    10 => texture2ddecoder::decode_bc1,
                    12 => texture2ddecoder::decode_bc3,
                    25 => texture2ddecoder::decode_bc7,
                    26 => texture2ddecoder::decode_bc4,
                    27 => texture2ddecoder::decode_bc5,
                    34 => texture2ddecoder::decode_etc1,
                    41 => texture2ddecoder::decode_eacr,
                    42 => texture2ddecoder::decode_eacr_signed,
                    43 => texture2ddecoder::decode_eacrg,
                    44 => texture2ddecoder::decode_eacrg_signed,
                    45 => texture2ddecoder::decode_etc2_rgb,
                    46 => texture2ddecoder::decode_etc2_rgba1,
                    _ => texture2ddecoder::decode_etc2_rgba8,
                };
                decode(bytes, width as usize, height as usize, &mut pixels)
                    .map_err(str::to_string)?;
            }
            let mut rgba = Vec::with_capacity(pixels.len() * 4);
            for row in pixels.chunks_exact(width as usize).rev() {
                for pixel in row {
                    let [b, g, r, a] = pixel.to_le_bytes();
                    rgba.extend([r, g, b, a]);
                }
            }
            rgba
        } else {
            unity_bundle_assets::decode::decode(format, width, height, bytes)
                .map_err(|e| e.to_string())?
        };
        let img = image::RgbaImage::from_raw(width, height, rgba).ok_or("texture length")?;
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    }
    /// Return a single Unity AudioClip as Ogg Vorbis or WAV preview data.
    #[cfg(feature = "unity")]
    pub fn audio(&self, path: &str, id: i64) -> Result<Vec<u8>> {
        self.audio_with_limit(path, id, 16 << 20)
    }
    /// Export the full single-stream FSB5 clip, bounded by both the caller and session.
    #[cfg(feature = "unity")]
    pub fn audio_with_limit(&self, path: &str, id: i64, max_bytes: usize) -> Result<Vec<u8>> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 83)
            .ok_or("missing AudioClip")?;
        let r = f.bytes(o).ok_or("missing clip data")?;
        let p = (4 + word(r, 0)?).next_multiple_of(4) + 32;
        let len = word(r, p)?;
        let name = utf(slice(r, p + 4, len)?)?;
        let q = (p + 4 + len).next_multiple_of(4);
        let number = |p| -> Result<usize> {
            usize::try_from(u64::from_le_bytes(slice(r, p, 8)?.try_into().unwrap()))
                .map_err(|_| "stream size".into())
        };
        let start = number(q)?;
        let size = number(q + 8)?;
        if size > max_bytes.min(self.budget.member) {
            return Err("audio input limit".into());
        }
        let buf = self.payload(&sibling(path, name)?)?;
        let fsb = slice(&buf, start, size)?;
        if !fsb.starts_with(b"FSB5") || word(fsb, 8)? != 1 || word(fsb, 4)? != 1 {
            return Err("expected a single FSB5 stream".into());
        }
        let header = word(fsb, 12)?;
        let names = word(fsb, 16)?;
        let payload = word(fsb, 20)?;
        if !(8..=4096).contains(&header)
            || names > 4096
            || 60 + header + names + payload > fsb.len()
            || !matches!(word(fsb, 24)?, 1..=5 | 15)
        {
            return Err("invalid or unsupported FSB5 stream".into());
        }
        let bank = fsbex::Bank::new(fsb).map_err(|e| e.to_string())?;
        let stream = bank.into_iter().next().ok_or("empty bank")?;
        stream.write(Vec::new()).map_err(|e| e.to_string())
    }
}
