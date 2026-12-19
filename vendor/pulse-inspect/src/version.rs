use apkscope::{Apk, Limits, zip::Data};
use serde::Serialize;
/// One component label and the exact archive entry that supplied it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionInfo {
    /// What the version measures (e.g. Hermes bytecode, not React Native).
    pub component: String,
    /// Literal version or numeric file-format revision.
    pub version: String,
    /// Archive path of the evidence.
    pub source: String,
}

pub(crate) fn payload<'a, 's>(
    apk: &Apk<'a>,
    path: &str,
    limits: Limits,
    cap: u64,
    buf: &'s mut Vec<u8>,
) -> Option<Data<'a, 's>> {
    let entry = apk.zip().by_name(path.as_bytes())?;
    if entry.compressed_size().max(entry.uncompressed_size()) > cap {
        return None;
    }
    let read = apk
        .zip()
        .read(&entry, buf, &limits.with_inflate_bytes(cap))
        .ok()?;
    (read.crc_matches && read.data.len() as u64 == entry.uncompressed_size()).then_some(read.data)
}
fn semver(value: &str) -> bool {
    let core = value.split(['-', '+']).next().unwrap_or("");
    value.len() <= 64
        && value
            .bytes()
            .all(|n| n.is_ascii_alphanumeric() || b".-_+".contains(&n))
        && core.split('.').count() == 3
        && core
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))
}
pub(crate) fn dart(data: &[u8]) -> Option<String> {
    // Only accept a complete Dart VM release banner in the Flutter engine.
    for i in memchr::memmem::find_iter(data, b" (stable) (").take(16) {
        let prefix = &data[i.saturating_sub(40)..i];
        let start = prefix.iter().rposition(|b| *b == 0).map_or(0, |p| p + 1);
        let Ok(version) = std::str::from_utf8(&prefix[start..]) else {
            continue;
        };
        let tail = &data[i..data.len().min(i + 160)];
        let line = tail.split(|b| *b == 0).next()?;
        if semver(version) && memchr::memmem::find(line, b") on \"android_").is_some() {
            return Some(version.into());
        }
    }
    None
}
fn cstring(data: &[u8]) -> Option<(&str, &[u8])> {
    let len = data.iter().take(64).position(|b| *b == 0)?;
    Some((std::str::from_utf8(&data[..len]).ok()?, &data[len + 1..]))
}
pub(crate) fn unity(data: &[u8], bundle: bool) -> Option<String> {
    let version = if bundle {
        if !data.starts_with(b"UnityFS\0") {
            return None;
        }
        let (_, rest) = cstring(data.get(12..)?)?;
        cstring(rest)?.0
    } else {
        let format = u32::from_be_bytes(data.get(8..12)?.try_into().ok()?);
        let offset = match format {
            9..=21 => 20,
            22 => 48,
            _ => return None,
        };
        cstring(data.get(offset..)?)?.0
    };
    let at = version.find(['a', 'b', 'f', 'p'])?;
    let suffix = &version[at + 1..];
    if !semver(&version[..at])
        || !suffix.as_bytes().first()?.is_ascii_digit()
        || !suffix.bytes().all(|b| b.is_ascii_digit() || b == b'c')
    {
        return None;
    }
    Some(version.into())
}
pub(crate) fn hermes(data: &[u8]) -> Option<String> {
    if !data.starts_with(&0x1F1903C103BC1FC6u64.to_le_bytes()) {
        return None;
    }
    let version = u32::from_le_bytes(data.get(8..12)?.try_into().ok()?);
    let size = u32::from_le_bytes(data.get(32..36)?.try_into().ok()?) as usize;
    (version > 0 && size >= 128 && size <= data.len()).then(|| version.to_string())
}

pub(crate) fn scan(apk: &Apk<'_>, limits: Limits) -> Vec<VersionInfo> {
    let mut buf = Vec::new();
    let mut result = Vec::new();
    for (path, component) in [
        (
            "META-INF/androidx.compose.runtime_runtime.version",
            "Compose Runtime",
        ),
        ("META-INF/androidx.compose.ui_ui.version", "Compose UI"),
        ("META-INF/androidx.core_core.version", "AndroidX Core"),
        (
            "META-INF/androidx.activity_activity.version",
            "AndroidX Activity",
        ),
        (
            "META-INF/androidx.lifecycle_lifecycle-runtime.version",
            "AndroidX Lifecycle Runtime",
        ),
        (
            "META-INF/kotlinx_coroutines_core.version",
            "Kotlin Coroutines Core",
        ),
        (
            "META-INF/kotlinx_coroutines_android.version",
            "Kotlin Coroutines Android",
        ),
        (
            "META-INF/androidx.navigation_navigation-runtime.version",
            "AndroidX Navigation",
        ),
        (
            "META-INF/androidx.room_room-runtime.version",
            "Room Runtime",
        ),
        ("assets/bin/Data/globalgamemanagers", "Unity"),
        ("assets/bin/Data/data.unity3d", "Unity"),
    ] {
        let cap = match path {
            "assets/bin/Data/globalgamemanagers" | "assets/bin/Data/data.unity3d" => 16 << 20,
            _ => 128,
        };
        let Some(data) = payload(apk, path, limits, cap, &mut buf) else {
            continue;
        };
        let label = match path {
            "assets/bin/Data/globalgamemanagers" => unity(&data, false),
            "assets/bin/Data/data.unity3d" => unity(&data, true),

            _ => std::str::from_utf8(&data)
                .ok()
                .map(str::trim)
                .filter(|v| semver(v))
                .map(str::to_owned),
        };
        if let Some(version) = label {
            result.push(VersionInfo {
                component: component.into(),
                version,
                source: path.into(),
            })
        }
    }
    result
}

/// Match known Flutter engine revisions only. Preserve every release sharing a revision.
pub(crate) fn flutter(data: &[u8], source: &str, out: &mut Vec<VersionInfo>) {
    if let Some(version) = dart(data) {
        out.push(VersionInfo {
            component: "Dart SDK".into(),
            version,
            source: source.into(),
        });
    }
    // SHA-like strings also occur for unrelated dependencies. Never identify
    // an arbitrary 40-character string as a Flutter revision.
    let mut ids = std::collections::BTreeSet::new();
    for part in data
        .split(|b| *b == 0)
        .filter(|s| s.len() == 40 && s.iter().all(u8::is_ascii_hexdigit))
        .take(256)
    {
        ids.insert(part);
    }
    let mut found = std::collections::BTreeSet::new();
    for line in include_str!("flutter-engines.txt").lines() {
        let Some((hash, tag)) = line.split_once(' ') else {
            continue;
        };
        if ids.contains(hash.as_bytes()) {
            if found.insert(hash) {
                out.push(VersionInfo {
                    component: "Flutter engine revision".into(),
                    version: hash.into(),
                    source: source.into(),
                });
            }
            out.push(VersionInfo {
                component: "Flutter SDK candidate".into(),
                version: tag.into(),
                source: source.into(),
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_revision_is_ambiguous() {
        let mut out = Vec::new();
        flutter(
            b"\x00b5990e5ccc5e325fd24f0746e7d6689bbebc7c65\x00",
            "test",
            &mut out,
        );
        assert_eq!(
            out.iter()
                .filter(|v| v.component == "Flutter SDK candidate")
                .map(|v| v.version.as_str())
                .collect::<Vec<_>>(),
            ["3.38.1", "3.38.2"]
        );
        out.clear();
        flutter(b"\x003.11.5 (stable) (date) on \"android_arm64\"\x00aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\0","test",&mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].component, "Dart SDK");
    }
    #[test]
    fn reject_truncated_headers() {
        for n in 0..128 {
            let mut b = vec![0; 128];
            b[..8].copy_from_slice(&0x1F1903C103BC1FC6u64.to_le_bytes());
            b[8] = 96;
            b[32] = 128;
            assert_eq!(hermes(&b[..n]), None);
            assert_eq!(hermes(&b).as_deref(), Some("96"));
            assert_eq!(unity(&b[..n], false), None);
            assert_eq!(unity(&b[..n], true), None);
        }
    }
    #[test]
    fn unity_layouts() {
        let mut u = vec![0; 48];
        u[11] = 22;
        u.extend(b"2022.2.4f1\0");
        assert_eq!(unity(&u, false).as_deref(), Some("2022.2.4f1"));
        assert_eq!(
            unity(b"UnityFS\0\0\0\0\x085.x.x\x002021.3.33f1c1\0", true).as_deref(),
            Some("2021.3.33f1c1")
        );
    }
}
