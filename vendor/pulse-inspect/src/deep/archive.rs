//! ZIP mounts, including JAR, AAR and nested APK members.
use super::*;
use std::io::Cursor;
fn safe(s: &str) -> bool {
    !s.contains(['\\', '\0', ':'])
        && !s.contains("!/")
        && !s
            .trim_end_matches('/')
            .split('/')
            .any(|p| matches!(p, "" | "." | ".."))
}
fn archive(b: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>> {
    let z = zip::ZipArchive::new(Cursor::new(b)).map_err(|e| e.to_string())?;
    if z.len() > 20_000 || z.file_names().any(|s| !s.is_ok_and(|p| safe(&p))) {
        return Err("unsafe archive or too many entries".into());
    }
    Ok(z)
}
pub(super) fn index(b: &[u8], d: &mut Document) -> Result<()> {
    let z = archive(b)?;
    for name in z.file_names() {
        let name = name.map_err(|e| e.to_string())?;
        let path = format!("{}!/{name}", d.path);
        d.add("member", name, Value::Null)?.links.push(path);
    }
    Ok(())
}
pub(super) fn read(b: &[u8], path: &str, limit: usize) -> Result<Vec<u8>> {
    fn one(b: &[u8], name: &str, limit: usize) -> Result<Vec<u8>> {
        let mut z = archive(b)?;
        let f = z.by_name(name).map_err(|e| e.to_string())?;
        let size = f.size();
        if size > limit as u64 || f.is_dir() {
            return Err("archive member limit".into());
        }
        let mut out = Vec::new();
        f.take(size + 1)
            .read_to_end(&mut out)
            .map_err(|e| e.to_string())?;
        if out.len() as u64 != size {
            return Err("invalid archive member".into());
        }
        Ok(out)
    }
    let mut out = None;
    let mut remaining = limit;
    for (i, name) in path.split("!/").enumerate() {
        if i >= 3 || !safe(name) {
            return Err("invalid nested path or depth".into());
        }
        let data = one(out.as_deref().unwrap_or(b), name, remaining)?;
        remaining -= data.len();
        out = Some(data);
    }
    out.ok_or("missing path".into())
}
