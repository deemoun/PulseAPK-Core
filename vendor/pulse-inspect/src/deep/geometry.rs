//! Selected little-endian Unity player layouts.
use super::*;
/// Indexed triangles from an inline float32 position stream.
#[derive(Debug, Serialize)]
pub struct Geometry {
    /// Object-local coordinates.
    pub positions: Vec<[f32; 3]>,
    /// Three indices per triangle.
    pub indices: Vec<u32>,
}
fn string<'a>(b: &'a [u8], p: &mut usize) -> Result<&'a str> {
    let n = word(b, *p)?;
    if n > 16384 {
        return Err("name too long".into());
    }
    let s = utf(slice(b, *p + 4, n)?)?;
    *p = (*p + 4 + n).next_multiple_of(4);
    Ok(s)
}
fn reference(b: &[u8], p: usize) -> Result<(usize, i64)> {
    Ok((
        word(b, p)?,
        i64::from_le_bytes(slice(b, p + 4, 8)?.try_into().unwrap()),
    ))
}
/// Additional inline float32 vertex channels, empty when absent or encoded differently.
#[derive(Debug, Serialize)]
pub struct MeshData {
    /// Triangles and positions.
    pub geometry: Geometry,
    /// Object space normals.
    pub normals: Vec<[f32; 3]>,
    /// First texture coordinates.
    pub uv: Vec<[f32; 2]>,
}
fn float(b: &[u8], p: usize) -> Result<f32> {
    let f = f32::from_bits(word(b, p)? as u32);
    if f.is_finite() {
        Ok(f)
    } else {
        Err("nonfinite float".into())
    }
}
/// Inline mesh and skin channels.
#[derive(Debug, Serialize)]
pub struct Model {
    /// Static geometry and UV coordinates.
    pub mesh: MeshData,
    /// Triangle index counts in serialized submesh order.
    pub parts: Vec<usize>,
    /// Object-space bind matrices.
    pub poses: Vec<[f32; 16]>,
    /// Bone name hashes in file order.
    pub bones: Vec<usize>,
    /// Per-vertex influences.
    pub weights: Vec<[f32; 4]>,
    /// Four bone indices per vertex.
    pub joints: Vec<[usize; 4]>,
}
type Channels = (Model, Vec<[f32; 4]>);
fn mesh(b: &[u8], with_color: bool) -> Result<Channels> {
    let mut p = 0;
    string(b, &mut p)?;
    let parts = word(b, p)?;
    p += 4;
    if !(1..=4096).contains(&parts) {
        return Err("invalid submesh count".into());
    }
    let mut spans = vec![];
    let mut count = 0;
    for _ in 0..parts {
        let n = word(b, p + 4)?;
        if word(b, p + 8)? != 0 || n % 3 != 0 || n > 3_000_000 - count {
            return Err("unsupported submesh".into());
        }
        spans.push((word(b, p)?, n, word(b, p + 12)?));
        count += n;
        p += 48;
    }
    if slice(b, p, 16)?.iter().any(|&x| x != 0) {
        return Err("blend shapes unsupported".into());
    }
    p += 16;
    let bounded = |p: usize| -> Result<usize> {
        let n = word(b, p)?;
        if n > 65536 {
            return Err("bone limit".into());
        }
        Ok(n)
    };
    let nposes = bounded(p)?;
    p += 4;
    let poses = (0..nposes)
        .map(|i| vector::<16>(b, p + i * 64))
        .collect::<Result<Vec<_>>>()?;
    p += nposes * 64;
    let nb = bounded(p)?;
    p += 4;
    let bones = (0..nb)
        .map(|i| word(b, p + i * 4))
        .collect::<Result<Vec<_>>>()?;
    p += nb * 4 + 4;
    p += 4 + bounded(p)? * 24;
    if word(b, p)? != 0 || slice(b, p + 4, 1)?[0] != 0 {
        return Err("variable skin or compressed mesh".into());
    }
    p += 8;
    let width = match word(b, p)? {
        0 => 2,
        1 => 4,
        _ => return Err("bad index format".into()),
    };
    let len = word(b, p + 4)?;
    if count > 3_000_000 || count % 3 != 0 || len < count * width {
        return Err("invalid index buffer".into());
    }
    let ix = slice(b, p + 8, len)?;
    p = (p + 8 + len).next_multiple_of(4);
    let n = word(b, p)?;
    let channels = word(b, p + 4)?;
    if !(1..=1_000_000).contains(&n) || !(1..=32).contains(&channels) {
        return Err("invalid vertex count".into());
    }
    let attrs = slice(b, p + 8, channels * 4)?;
    p += 8 + channels * 4;
    let data = slice(b, p + 4, word(b, p)?)?;
    let mut strides = [0usize; 16];
    let attrs = attrs.as_chunks::<4>().0;
    for &[stream, offset, format, dim] in attrs {
        if dim == 0 {
            continue;
        }
        if dim > 4 || stream >= 16 {
            return Err("invalid channel".into());
        }
        let width = match format {
            0 | 10 | 11 => 4,
            1 | 4 | 5 | 8 | 9 => 2,
            2 | 3 | 6 | 7 => 1,
            _ => return Err("unsupported channel format".into()),
        };
        let stride = &mut strides[stream as usize];
        *stride = (*stride).max(offset as usize + width * dim as usize)
    }
    let mut len = 0usize;
    let mut starts = [0; 16];
    for (i, stride) in strides.iter().enumerate() {
        if *stride == 0 {
            continue;
        }
        starts[i] = len.next_multiple_of(16usize);
        len = starts[i] + n * stride;
    }
    if len > data.len() || data.len() > len.next_multiple_of(16) {
        return Err("invalid vertex streams".into());
    }
    let read = |ch: usize, dim: u8| -> Result<Vec<[f32; 3]>> {
        let Some(&[stream, offset, format, count]) = attrs.get(ch) else {
            return Ok(vec![]);
        };
        if count == 0 || !matches!(format, 0 | 2 | 3) || count != dim {
            return Ok(vec![]);
        }
        let i = stream as usize;
        (0..n)
            .map(|j| {
                let mut v = [0.; 3];
                for (a, x) in v.iter_mut().take(dim as usize).enumerate() {
                    let base = starts[i] + j * strides[i] + offset as usize;
                    *x = match format {
                        2 => data[base + a] as f32 / 255.,
                        3 => (data[base + a] as i8 as f32 / 127.).max(-1.),
                        _ => float(data, base + a * 4)?,
                    }
                }
                Ok(v)
            })
            .collect()
    };
    let positions = read(0, 3)?;
    if positions.is_empty() {
        return Err("expected float32 positions".into());
    }
    let normals = read(1, 3)?;
    let uv = read(4, 2)?.into_iter().map(|[x, y, _]| [x, y]).collect();
    let mut indices = Vec::with_capacity(count);
    let mut weights = vec![];
    let mut joints = vec![];
    if let (Some(&[ws, wo, wf @ (0 | 2 | 4), 4]), Some(&[js, jo, jf @ (6 | 8 | 10), 4])) =
        (attrs.get(12), attrs.get(13))
    {
        for i in 0..n {
            let wp = starts[ws as usize] + i * strides[ws as usize] + wo as usize;
            let values = match wf {
                2 => std::array::from_fn(|j| data[wp + j] as f32 / 255.),
                4 => {
                    let mut w = [0.; 4];
                    for (j, v) in w.iter_mut().enumerate() {
                        *v = short(data, wp + 2 * j)? as f32 / 65535.
                    }
                    w
                }
                _ => vector::<4>(data, wp)?,
            };
            weights.push(values);
            let jp = starts[js as usize] + i * strides[js as usize] + jo as usize;
            let mut ids = [0; 4];
            for (j, v) in ids.iter_mut().enumerate() {
                *v = match jf {
                    6 => data[jp + j] as usize,
                    8 => short(data, jp + 2 * j)?,
                    _ => word(data, jp + 4 * j)?,
                };
                if *v >= nposes {
                    return Err("invalid joint".into());
                }
            }
            joints.push(ids);
        }
    }
    for &(start, len, base) in &spans {
        if start % width != 0 {
            return Err("unaligned index".into());
        }
        for i in start / width..start / width + len {
            let v = if width == 2 {
                short(ix, i * 2)?
            } else {
                word(ix, i * 4)?
            };
            let v = v.checked_add(base).ok_or("index overflow")?;
            if v >= n {
                return Err("vertex index out of range".into());
            }
            indices.push(v as u32)
        }
    }
    let mut colors = Vec::new();
    if with_color && let Some(&[cs, co, cf @ (0 | 2), 4]) = attrs.get(3) {
        for i in 0..n {
            let p = starts[cs as usize] + i * strides[cs as usize] + co as usize;
            colors.push(if cf == 0 {
                vector::<4>(data, p)?
            } else {
                std::array::from_fn(|k| data[p + k] as f32 / 255.)
            })
        }
    }
    Ok((
        Model {
            poses,
            bones,
            weights,
            joints,
            parts: spans.iter().map(|x| x.1).collect(),
            mesh: MeshData {
                geometry: Geometry { positions, indices },
                normals,
                uv,
            },
        },
        colors,
    ))
}
/// Material shader and named texture slots. References use the Unity file and object IDs.
#[derive(Debug, Serialize)]
pub struct Material {
    /// Shader PPtr.
    pub shader: (usize, i64),
    /// Texture PPtrs by property, including empty slots.
    pub textures: BTreeMap<String, (usize, i64)>,
}
impl Session<'_> {
    /// Extract the positions and triangles of a supported Mesh.
    pub fn geometry(&self, path: &str, id: i64) -> Result<Geometry> {
        Ok(self.mesh_data(path, id)?.geometry)
    }
    /// Decode positions, triangles, normals and UV0 across vertex streams.
    pub fn mesh_data(&self, path: &str, id: i64) -> Result<MeshData> {
        Ok(self.model(path, id)?.mesh)
    }
    /// Read all supported submeshes and fixed-width skin channels.
    pub fn model(&self, path: &str, id: i64) -> Result<Model> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 43)
            .ok_or("not a mesh")?;
        Ok(mesh(f.bytes(o).ok_or("missing mesh")?, false)?.0)
    }
    /// Vertex colors from inline float32 or normalized byte RGBA streams.
    pub fn vertex_colors(&self, path: &str, id: i64) -> Result<Vec<[f32; 4]>> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 43)
            .ok_or("missing mesh")?;
        Ok(mesh(f.bytes(o).ok_or("missing mesh")?, true)?.1)
    }
    /// Read material properties without loading shaders. Local texture IDs work with texture().
    pub fn material(&self, path: &str, id: i64) -> Result<Material> {
        Ok(self.material_data(path, id, false)?.0)
    }
    /// Read integer, scalar and color properties from a player material.
    pub fn material_properties(&self, path: &str, id: i64) -> Result<BTreeMap<String, Value>> {
        Ok(self.material_data(path, id, true)?.1)
    }
    fn material_data(
        &self,
        path: &str,
        id: i64,
        properties: bool,
    ) -> Result<(Material, BTreeMap<String, Value>)> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 21)
            .ok_or("not a material")?;
        let b = f.bytes(o).ok_or("missing material")?;
        let mut p = 0;
        string(b, &mut p)?;
        let shader = reference(b, p)?;
        p += 12;
        let strings = |p: &mut usize, mul: usize| -> Result<()> {
            let n = word(b, *p)?;
            if n > 4096 {
                return Err("material list limit".into());
            }
            *p += 4;
            for _ in 0..n * mul {
                string(b, p)?;
            }
            Ok(())
        };
        let v = f
            .unity_version()
            .split('.')
            .take(2)
            .map(|n| n.parse::<u32>().unwrap_or(0))
            .collect::<Vec<_>>();
        if v.as_slice() >= &[2021, 3][..] {
            strings(&mut p, 1)?;
            strings(&mut p, 1)?;
        } else {
            string(b, &mut p)?;
        }
        p += 12;
        strings(&mut p, 2)?;
        strings(&mut p, 1)?;
        let n = word(b, p)?;
        if n > 4096 {
            return Err("material property limit".into());
        }
        p += 4;
        let mut textures = BTreeMap::new();
        for _ in 0..n {
            let key = string(b, &mut p)?;
            let r = reference(b, p)?;
            slice(b, p, 28)?;
            textures.insert(key.into(), r);
            p += 28;
        }
        let mut values = BTreeMap::new();
        if properties {
            for dim in [0, 1, 4] {
                if dim == 0 && v.as_slice() < &[2021, 1][..] {
                    continue;
                }
                let n = word(b, p)?;
                p += 4;
                if n > 4096 {
                    return Err("too many properties".into());
                }
                for _ in 0..n {
                    let key = string(b, &mut p)?;
                    let val = match dim {
                        0 => json!(word(b, p)? as i32),
                        1 => json!(float(b, p)?),
                        _ => json!(vector::<4>(b, p)?),
                    };
                    p += if dim == 4 { 16 } else { 4 };
                    values.insert(key.to_owned(), val);
                }
            }
        }
        Ok((Material { shader, textures }, values))
    }
}
/// A scene node keyed by GameObject ID.
#[derive(Debug, Serialize)]
pub struct SceneNode {
    /// Object name.
    pub name: String,
    /// Parent GameObject, if local.
    pub parent: Option<i64>,
    /// Attached component references.
    pub components: Vec<String>,
}
impl Session<'_> {
    /// Map transforms to GameObjects. A flat parent map cannot recurse on cycles.
    pub fn scene(&self, path: &str) -> Result<BTreeMap<i64, SceneNode>> {
        let f = self.serialized_file(path)?;
        let mut parents = BTreeMap::new();
        let mut objects = BTreeMap::new();
        for o in f
            .objects()
            .iter()
            .filter(|o| matches!(o.class_id(), 4 | 224))
        {
            let b = f.bytes(o).ok_or("missing transform")?;
            let (file, owner) = reference(b, 0)?;
            let (parent_file, parent) = reference(b, 56 + 12 * word(b, 52)?)?;
            if file == 0 {
                objects.insert(o.path_id(), owner);
                if parent_file == 0 && parent != 0 {
                    parents.insert(owner, parent);
                }
            }
        }
        drop(f);
        let doc = self.open(path)?;
        let mut out = BTreeMap::new();
        for item in doc.items.iter().filter(|i| i.kind == "GameObject") {
            let id = item.fields["id"].as_i64().ok_or("missing GameObject ID")?;
            out.insert(
                id,
                SceneNode {
                    name: item.name.clone(),
                    parent: parents.get(&id).and_then(|p| objects.get(p)).copied(),
                    components: item.links.clone(),
                },
            );
        }
        Ok(out)
    }
}
fn vector<const N: usize>(b: &[u8], p: usize) -> Result<[f32; N]> {
    let mut a = [0.; N];
    for (i, x) in a.iter_mut().enumerate() {
        *x = float(b, p + i * 4)?
    }
    Ok(a)
}
/// Supported aligned player fields in serialization order.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum FieldType {
    /// Signed integer.
    Int,
    /// Single precision.
    Float,
    /// Boolean with four-byte alignment.
    Bool,
    /// Aligned Unity string.
    String,
    /// Serialized object pointer.
    Reference,
}
fn component(b: &[u8], schema: &[(&str, FieldType)]) -> Result<Value> {
    if schema.len() > 1024 {
        return Err("field count limit".into());
    }
    let mut p = 28;
    let name = string(b, &mut p)?;
    let mut fields = BTreeMap::new();
    for &(key, t) in schema {
        let v = match t {
            FieldType::Int => json!(word(b, p)? as i32),
            FieldType::Float => json!(float(b, p)?),
            FieldType::Bool => match slice(b, p, 1)?[0] {
                0 => json!(false),
                1 => json!(true),
                _ => return Err("invalid boolean".into()),
            },
            FieldType::String => json!(string(b, &mut p)?),
            FieldType::Reference => json!(reference(b, p)?),
        };
        p += match t {
            FieldType::Reference => 12,
            FieldType::String => 0,
            _ => 4,
        };
        if fields.insert(key, v).is_some() || p > b.len() {
            return Err("invalid field layout".into());
        }
    }
    Ok(
        json!({"name":name,"owner":reference(b,0)?,"enabled":b[12]!=0,"script":reference(b,16)?,"fields":fields,"remaining_bytes":b.len()-p}),
    )
}
impl Session<'_> {
    /// Read a local Transform or RectTransform. Pointer pairs are (file, object).
    pub fn transform(&self, path: &str, id: i64) -> Result<Value> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| matches!(o.class_id(), 4 | 224))
            .ok_or("expected transform")?;
        let b = f.bytes(o).ok_or("missing transform")?;
        let n = word(b, 52)?;
        if n > 100000 {
            return Err("child limit".into());
        }
        let children = (0..n)
            .map(|i| reference(b, 56 + 12 * i))
            .collect::<Result<Vec<_>>>()?;
        Ok(
            json!({"owner":reference(b,0)?,"rotation":vector::<4>(b,12)?,"position":vector::<3>(b,28)?,"scale":vector::<3>(b,40)?,"children":children,"parent":reference(b,56+12*n)?}),
        )
    }
    /// Decode a MonoBehaviour header and an optional caller-supplied field layout.
    pub fn behaviour(&self, path: &str, id: i64, schema: &[(&str, FieldType)]) -> Result<Value> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 114)
            .ok_or("expected MonoBehaviour")?;
        component(f.bytes(o).ok_or("missing behaviour")?, schema)
    }
    /// Sprite texture and rectangle. Follow a local atlas if available.
    pub fn sprite(&self, path: &str, id: i64) -> Result<Value> {
        use unity_bundle_assets::{Sprite, SpriteAtlas};
        let f = self.serialized_file(path)?;
        let s =
            Sprite::read(&f, f.object(id).ok_or("missing sprite")?).map_err(|e| e.to_string())?;
        let packed = s.atlas.file_id == 0 && s.atlas.path_id != 0;
        let placement = if s.atlas.file_id > 0 {
            let name = f
                .externals()
                .get(s.atlas.file_id as usize - 1)
                .ok_or("atlas reference")?
                .path
                .rsplit('/')
                .next()
                .ok_or("atlas path")?;
            let sibling = format!(
                "{}/{}",
                path.rsplit_once('/').ok_or("missing base")?.0,
                name
            );
            let other = self.serialized_file(&sibling)?;
            SpriteAtlas::read(
                &other,
                other
                    .object(s.atlas.path_id)
                    .ok_or("missing external atlas")?,
            )
            .map_err(|e| e.to_string())?
            .placement(&s.render_data_key)
            .ok_or("external placement")?
        } else if packed {
            SpriteAtlas::read(&f, f.object(s.atlas.path_id).ok_or("missing atlas")?)
                .map_err(|e| e.to_string())?
                .placement(&s.render_data_key)
                .ok_or("missing placement")?
        } else {
            s.own
        };
        let r = placement.texture_rect;
        Ok(
            json!({"name":s.name,"atlas":[s.atlas.file_id,s.atlas.path_id],"settings":placement.settings.0,"resolved_local_atlas":packed,"texture":[placement.texture.file_id,placement.texture.path_id],"rect":[r.x,r.y,r.width,r.height]}),
        )
    }
    /// Read uncompressed quaternion tracks of modern Unity player AnimationClips.
    pub fn rotation_tracks(&self, path: &str, id: i64) -> Result<Value> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 74)
            .ok_or("expected AnimationClip")?;
        rotations(f.bytes(o).ok_or("missing animation")?)
    }
}
fn rotations(b: &[u8]) -> Result<Value> {
    Ok(clip(b, false)?.0)
}
impl Session<'_> {
    /// Rotation, Euler, position and scale tracks from an uncompressed modern player clip.
    pub fn animation(&self, path: &str, id: i64) -> Result<Value> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 74)
            .ok_or("expected AnimationClip")?;
        let (mut result, tracks) = clip(f.bytes(o).ok_or("missing animation")?, true)?;
        result["vectors"] = tracks;
        Ok(result)
    }
}
fn clip(b: &[u8], vectors: bool) -> Result<(Value, Value)> {
    let mut p = 0;
    let name = string(b, &mut p)?;
    if slice(b, p, 4)?[1] != 0 {
        return Err("compressed clip".into());
    }
    let n = word(b, p + 4)?;
    p += 8;
    if n > 4096 {
        return Err("track limit".into());
    }
    let mut remaining = 65536usize;
    let mut tracks = vec![];
    for _ in 0..n {
        let count = word(b, p)?;
        p += 4;
        remaining = remaining.checked_sub(count).ok_or("key limit")?;
        let mut keys = vec![];
        for _ in 0..count {
            slice(b, p, 88)?;
            keys.push(json!({"time":float(b,p)?,"value":vector::<4>(b,p+4)?,"in":vector::<4>(b,p+20)?,"out":vector::<4>(b,p+36)?,"weighted":word(b,p+52)?,"in_weights":vector::<4>(b,p+56)?,"out_weights":vector::<4>(b,p+72)?}));
            p += 88;
        }
        let params = [word(b, p)?, word(b, p + 4)?, word(b, p + 8)?];
        p += 12;
        tracks.push(json!({"path":string(b,&mut p)?,"pre":params[0],"post":params[1],"order":params[2],"keys":keys}))
    }
    let rotation = json!({"name":name,"tracks":tracks});
    if !vectors {
        return Ok((rotation, Value::Null));
    }
    if word(b, p)? != 0 {
        return Err("compressed rotation curves".into());
    }
    p += 4;
    let mut extra = json!({});
    for kind in ["euler", "position", "scale"] {
        let n = word(b, p)?;
        p += 4;
        if n > 4096 {
            return Err("track limit".into());
        }
        let mut curves = vec![];
        for _ in 0..n {
            let count = word(b, p)?;
            p += 4;
            remaining = remaining.checked_sub(count).ok_or("key limit")?;
            let mut keys = vec![];
            for _ in 0..count {
                slice(b, p, 68)?;
                keys.push(json!({"time":float(b,p)?,"value":vector::<3>(b,p+4)?,"in":vector::<3>(b,p+16)?,"out":vector::<3>(b,p+28)?,"weighted":word(b,p+40)?,"in_weights":vector::<3>(b,p+44)?,"out_weights":vector::<3>(b,p+56)?}));
                p += 68;
            }
            let params = [word(b, p)?, word(b, p + 4)?, word(b, p + 8)?];
            p += 12;
            curves.push(json!({"path":string(b,&mut p)?,"pre":params[0],"post":params[1],"order":params[2],"keys":keys}))
        }
        extra[kind] = Value::Array(curves)
    }
    // In supported modern layouts the optional float curves follow the vector curves.
    if p < b.len() {
        let n = word(b, p)?;
        if n > 4096 {
            return Err("float track limit".into());
        }
        p += 4;
        let mut curves = vec![];
        for _ in 0..n {
            let count = word(b, p)?;
            p += 4;
            remaining = remaining.checked_sub(count).ok_or("key limit")?;
            let mut keys = vec![];
            for _ in 0..count {
                keys.push(json!({"time":float(b,p)?,"value":float(b,p+4)?,"in":float(b,p+8)?,"out":float(b,p+12)?,"weighted":word(b,p+16)?,"in_weight":float(b,p+20)?,"out_weight":float(b,p+24)?}));
                p += 28;
            }
            let params = [word(b, p)?, word(b, p + 4)?, word(b, p + 8)?];
            p += 12;
            let attribute = string(b, &mut p)?;
            let path = string(b, &mut p)?;
            let class = word(b, p)?;
            let script = reference(b, p + 4)?;
            p += 16;
            curves.push(json!({"path":path,"attribute":attribute,"class":class,"script":script,"params":params,"keys":keys}));
        }
        extra["float"] = Value::Array(curves);
    }
    Ok((rotation, extra))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligned_fields() {
        let mut b = vec![0; 32];
        b.extend(42i32.to_le_bytes());
        b.extend(2.5f32.to_le_bytes());
        let fields = [("x", FieldType::Int), ("y", FieldType::Float)];
        assert_eq!(
            component(&b, &fields).unwrap()["fields"],
            json!({"x":42,"y":2.5})
        );
        assert!(component(&b[..38], &fields).is_err());
    }
    #[test]
    fn float_track() {
        let mut b = vec![0; 28];
        b.extend(1u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(0.25f32.to_le_bytes());
        b.extend(0.75f32.to_le_bytes());
        b.extend([0; 20 + 12 + 8 + 16]);
        let (_, extra) = clip(&b, true).unwrap();
        assert_eq!(extra["float"][0]["keys"][0]["value"], 0.75);
        assert!(clip(&b[..b.len() - 1], true).is_err());
    }
    #[test]
    fn quaternion_track() {
        let mut b = vec![0; 120];
        b[8] = 1;
        b[12] = 1;
        b[16..20].copy_from_slice(&0.5f32.to_le_bytes());
        assert_eq!(rotations(&b).unwrap()["tracks"][0]["keys"][0]["time"], 0.5);
        assert!(rotations(&b[..111]).is_err())
    }
}
