use super::*;
use unity_bundle_assets::{Bundle, Limits, SerializedFile};
pub(super) fn limits(b: Budget) -> Limits {
    let mut l = Limits::default();
    l.max_file_size = b.member as u64;
    l.max_decompressed = b.unity as u64;
    l.max_objects = MAX as u64;
    l
}
pub(super) fn bundle(b: &[u8], budget: Budget) -> Result<Bundle> {
    Bundle::parse_with(b, limits(budget)).map_err(|e| e.to_string())
}
pub(super) fn index(b: &[u8], d: &mut Document, budget: Budget) -> Result<()> {
    let a = bundle(b, budget)?;
    d.add(
        "unityfs",
        a.unity_revision(),
        json!({"format":a.format(),"version":a.unity_version()}),
    )?;
    for e in a.entries() {
        let p = e.path();
        let child = format!("{}!/{p}", d.path);
        let kind = if is_level(p) { "scene" } else { "member" };
        d.add(kind, p, json!({"bytes":e.size()}))?.links.push(child);
    }
    Ok(())
}
pub(super) fn serialized(b: &[u8]) -> bool {
    b.len() >= 48
        && b[8..11] == [0, 0, 0]
        && (17..=22).contains(&b[11])
        && (if b[11] >= 22 {
            u64::from_be_bytes(b[24..32].try_into().unwrap())
        } else {
            u32::from_be_bytes(b[4..8].try_into().unwrap()) as u64
        }) == b.len() as u64
}
pub(super) fn objects(b: Vec<u8>, d: &mut Document, budget: Budget) -> Result<()> {
    let f = SerializedFile::parse_with(b, limits(budget)).map_err(|e| e.to_string())?;
    d.add(
        "serialized",
        f.unity_version(),
        json!({"format":f.version(),"objects":f.objects().len(),"types":f.types().len()}),
    )?;
    for e in f.externals() {
        d.add("external", &e.path, Value::Null)?
            .links
            .push(e.path.clone());
    }
    for o in f.objects() {
        let id = o.class_id();
        let kind = match id {
            1 => "GameObject",
            4 => "Transform",
            21 => "Material",
            28 => "Texture2D",
            43 => "Mesh",
            48 => "Shader",
            49 => "TextAsset",
            74 => "AnimationClip",
            83 => "AudioClip",
            213 => "Sprite",
            224 => "RectTransform",
            687078895 => "SpriteAtlas",
            114 => "MonoBehaviour",
            115 => "MonoScript",
            142 => "AssetBundle",
            1001 => "PrefabInstance",
            1001480554 => "Prefab",
            _ => "object",
        };
        let mut name = None;
        let mut links = vec![];
        if id == 1
            && let Some(raw) = f.bytes(o)
        {
            let count = word(raw, 0)?;
            if count > 10000 {
                return Err("component count limit".into());
            }
            let pos = 8 + count * 12;
            let n = word(raw, pos)?;
            if n < 4096 {
                name = utf(slice(raw, pos + 4, n)?).ok().map(str::to_string);
            }
            for j in 0..count {
                let i = 4 + 12 * j;
                let file = word(raw, i)?;
                let pid = i64::from_le_bytes(slice(raw, i + 4, 8)?.try_into().unwrap());
                links.push(format!("{file}#object:{pid}"));
            }
        } else if matches!(id, 4 | 224 | 114)
            && let Some(b) = f.bytes(o)
        {
            for at in [
                Some(0),
                match id {
                    114 => Some(16),
                    _ => word(b, 52)
                        .ok()
                        .filter(|&n| n <= 100000)
                        .map(|n| 56 + 12 * n),
                },
            ]
            .into_iter()
            .flatten()
            {
                if let Ok(ptr) = slice(b, at, 12) {
                    let file = word(ptr, 0)?;
                    let pid = i64::from_le_bytes(ptr[4..].try_into().unwrap());
                    if pid != 0 {
                        links.push(format!("{file}#object:{pid}"))
                    }
                }
            }
        } else if matches!(
            id,
            21 | 28 | 43 | 48 | 49 | 74 | 83 | 115 | 142 | 213 | 687078895
        ) {
            name = f.name(o);
        }
        d.add(
            kind,
            name.unwrap_or_else(|| format!("object {}", o.path_id())),
            json!({"id":o.path_id(),"class":id,"bytes":o.size()}),
        )?
        .links = links;
    }
    Ok(())
}
