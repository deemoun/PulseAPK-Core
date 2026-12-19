//! Self-contained previews. Never resolve a host file or URL from an APK.
use super::*;
#[cfg(feature = "media")]
use std::io::Cursor;
/// A presentation-ready representation of one resource.
#[derive(Debug, Serialize)]
#[serde(tag = "type", content = "content")]
#[cfg(feature = "media")]
pub enum Preview {
    /// PNG image, including rendered font samples and vector images.
    Png(Vec<u8>),
    /// Decoded interleaved PCM, up to three seconds.
    Audio {
        /// Number of channels.
        channels: usize,
        /// Samples per second per channel.
        rate: u32,
        /// Interleaved signed 16-bit samples.
        samples: Vec<i16>,
    },
    /// Pretty JSON, XML or UTF-8.
    Text(String),
    /// Initial bytes of other binary formats.
    Hex(Vec<u8>),
}
pub(super) fn binary_xml(data: &[u8], limits: &apkscope::Limits) -> Result<String> {
    struct XmlText(String);
    impl std::fmt::Write for XmlText {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            if self.0.len() + s.len() > 8 << 20 {
                return Err(std::fmt::Error);
            }
            self.0.push_str(s);
            Ok(())
        }
    }
    let mut out = XmlText(String::new());
    let xml = apkscope::Axml::parse(data, limits).map_err(|e| e.to_string())?;
    xml.write_xml(&apkscope::axml::NoNames, &mut out)
        .map_err(|e| e.to_string())?;
    Ok(out.0)
}
#[cfg(feature = "media")]
fn font(b: &[u8]) -> Result<Vec<u8>> {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
    let f = FontRef::try_from_slice(b).map_err(|e| e.to_string())?;
    let face = f.as_scaled(PxScale::from(38.));
    let mut img = image::GrayImage::new(512, 110);
    for (line, text) in ["Aa Bb Cc 0123456789", "PulseInspect Привет"]
        .iter()
        .enumerate()
    {
        let mut x = 8.;
        for c in text.chars() {
            let mut g = face.scaled_glyph(c);
            g.position = point(x, 42. + line as f32 * 50.);
            x += face.h_advance(g.id);
            if let Some(o) = f.outline_glyph(g) {
                let bounds = o.px_bounds();
                if bounds.width() > 2048. || bounds.height() > 2048. {
                    return Err("oversized glyph".into());
                }
                o.draw(|x, y, v| {
                    let x = bounds.min.x as i64 + x as i64;
                    let y = bounds.min.y as i64 + y as i64;
                    if (0..512).contains(&x) && (0..110).contains(&y) {
                        img.put_pixel(x as u32, y as u32, image::Luma([(v * 255.) as u8]))
                    }
                });
            }
        }
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}
#[cfg(feature = "media")]
fn svg(b: &[u8]) -> Result<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(utf(b)?, &options).map_err(|e| e.to_string())?;
    let mut pixels = tiny_skia::Pixmap::new(512, 512).ok_or("PNG allocation")?;
    let scale = 512. / tree.size().width().max(tree.size().height());
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    pixels.encode_png().map_err(|e| e.to_string())
}
#[cfg(feature = "media")]
fn audio(b: Vec<u8>) -> Result<Preview> {
    use symphonia::core::{audio::SampleBuffer, io::MediaSourceStream, probe::Hint};
    let m = MediaSourceStream::new(Box::new(Cursor::new(b)), Default::default());
    let mut reader = symphonia::default::get_probe()
        .format(&Hint::new(), m, &Default::default(), &Default::default())
        .map_err(|e| e.to_string())?
        .format;
    let t = reader.default_track().ok_or("missing track")?;
    let id = t.id;
    let mut codec = symphonia::default::get_codecs()
        .make(&t.codec_params, &Default::default())
        .map_err(|e| e.to_string())?;
    let mut samples = vec![];
    let mut spec = None;
    for _ in 0..2048 {
        let Ok(packet) = reader.next_packet() else {
            break;
        };
        if packet.track_id() != id {
            continue;
        }
        let pcm = codec.decode(&packet).map_err(|e| e.to_string())?;
        let rate = pcm.spec().rate;
        let channels = pcm.spec().channels.count();
        if !(1..=8).contains(&channels)
            || !(1..=192000).contains(&rate)
            || pcm.capacity() > 1 << 20
            || spec.is_some_and(|p| p != (channels, rate))
        {
            return Err("unsupported audio format".into());
        }
        spec = Some((channels, rate));
        let mut buf = SampleBuffer::<i16>::new(pcm.capacity() as u64, *pcm.spec());
        buf.copy_interleaved_ref(pcm);
        let cap = rate as usize * channels * 3;
        samples.extend_from_slice(&buf.samples()[..buf.len().min(cap - samples.len())]);
        if samples.len() == cap {
            break;
        }
    }
    let (channels, rate) = spec.ok_or("empty audio")?;
    Ok(Preview::Audio {
        rate,
        channels,
        samples,
    })
}
#[cfg(feature = "media")]
impl Session<'_> {
    /// Preview an archive member without a GUI or playback device.
    pub fn preview(&self, path: &str) -> Result<Preview> {
        preview_member(path, self.payload(path)?.into_owned())
    }
}
#[cfg(feature = "media")]
pub(crate) fn preview_member(path: &str, b: Vec<u8>) -> Result<Preview> {
    let lower = path.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    if matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return thumbnail_bytes(&b).map(Preview::Png);
    }

    match ext {
        "xml" if b.starts_with(&[3, 0, 8, 0]) => binary_xml(
            &b,
            &apkscope::Limits::NONE
                .with_xml_depth(128)
                .with_xml_nodes(200000)
                .with_string_bytes(1 << 20)
                .with_notes(32),
        )
        .map(Preview::Text),
        "ttf" | "otf" => font(&b).map(Preview::Png),
        "svg" if b.len() <= 2 << 20 => svg(&b).map(Preview::Png),
        "wav" | "mp3" | "ogg" | "flac" => audio(b),
        "json" | "arb" if b.len() <= 2 << 20 => {
            let value: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
            Ok(Preview::Text(
                serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?,
            ))
        }
        _ if b.len() <= 2 << 20 && !b.contains(&0) && utf(&b).is_ok() => {
            let s = utf(&b)?;
            if ext == "xml" {
                roxmltree::Document::parse(s).map_err(|e| e.to_string())?;
            }
            Ok(Preview::Text(s.into()))
        }
        _ => Ok(Preview::Hex(b[..b.len().min(4096)].to_vec())),
    }
}
#[cfg(all(feature = "media", feature = "unity"))]
impl Session<'_> {
    /// Min/max envelopes over up to three seconds of decoded Unity audio.
    pub fn waveform(&self, path: &str, id: i64, bins: usize) -> Result<Vec<[i16; 2]>> {
        if !(1..=8192).contains(&bins) {
            return Err("invalid waveform size".into());
        }
        let Preview::Audio {
            samples, channels, ..
        } = audio(self.audio(path, id)?)?
        else {
            return Err("invalid audio".into());
        };
        if channels == 0 || samples.is_empty() {
            return Err("no samples".into());
        }
        Ok(samples
            .chunks(samples.len().div_ceil(channels).div_ceil(bins) * channels)
            .map(|part| [*part.iter().min().unwrap(), *part.iter().max().unwrap()])
            .collect())
    }
}
#[cfg(all(feature = "media", feature = "unity"))]
impl Session<'_> {
    /// Encode the decoded preview (up to three seconds) as PCM WAV.
    pub fn preview_wav(&self, path: &str, id: i64) -> Result<Vec<u8>> {
        let Preview::Audio {
            samples,
            channels,
            rate,
        } = audio(self.audio(path, id)?)?
        else {
            return Err("unsupported audio".into());
        };
        if channels == 0 || channels > 32 || rate > 768000 {
            return Err("invalid audio format".into());
        }
        let bytes = samples.len() as u32 * 2;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + bytes).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend((channels as u16).to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * channels as u32 * 2).to_le_bytes());
        out.extend((channels as u16 * 2).to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"data");
        out.extend(bytes.to_le_bytes());
        for v in samples {
            out.extend(v.to_le_bytes())
        }
        Ok(out)
    }
}
