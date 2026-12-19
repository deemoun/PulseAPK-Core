//! Export supported previews in memory. The caller chooses all output paths.
use super::*;
impl MeshData {
    /// OBJ with original coordinate system and one-based indices.
    pub fn obj(&self) -> Result<String> {
        use std::fmt::Write;
        let mut s = String::new();
        for [x, y, z] in &self.geometry.positions {
            writeln!(s, "v {x} {y} {z}").unwrap()
        }
        for [x, y] in &self.uv {
            writeln!(s, "vt {x} {y}").unwrap()
        }
        for [x, y, z] in &self.normals {
            writeln!(s, "vn {x} {y} {z}").unwrap()
        }
        let n = self.geometry.positions.len();
        if !self.geometry.indices.len().is_multiple_of(3) {
            return Err("invalid triangles".into());
        }
        for face in self.geometry.indices.as_chunks::<3>().0 {
            s.push('f');
            for &j in face {
                if j as usize >= n {
                    return Err("invalid index".into());
                }
                let i = j + 1;
                write!(s, " {i}").unwrap();
                if self.uv.len() == n {
                    write!(s, "/{i}").unwrap()
                } else if self.normals.len() == n {
                    s.push('/')
                }
                if self.normals.len() == n {
                    write!(s, "/{i}").unwrap()
                }
            }
            s.push('\n')
        }
        Ok(s)
    }
    /// Static glTF 2.0 binary (GLB). Mirror X and reverse winding for handedness.
    pub fn glb(&self) -> Result<Vec<u8>> {
        self.glb_with_material(None, None)
    }
    /// GLB with optional base color and an embedded PNG. Caller chooses the material.
    pub fn glb_with_material(
        &self,
        color: Option<[f32; 4]>,
        png: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        let n = self.geometry.positions.len();
        let ix = &self.geometry.indices;
        if n == 0
            || n > 1_000_000
            || ix.is_empty()
            || ix.len() > 3_000_000
            || !ix.len().is_multiple_of(3)
            || ix.iter().any(|&v| v as usize >= n)
        {
            return Err("mesh limits".into());
        }
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        let mut bin = Vec::new();
        for &[x, y, z] in &self.geometry.positions {
            for (i, v) in [-x, y, z].into_iter().enumerate() {
                if !v.is_finite() {
                    return Err("invalid position".into());
                }
                min[i] = min[i].min(v);
                max[i] = max[i].max(v);
                bin.extend(v.to_le_bytes())
            }
        }
        for f in ix.as_chunks::<3>().0 {
            for i in [f[0], f[2], f[1]] {
                bin.extend(i.to_le_bytes())
            }
        }
        let mut doc = json!({"asset":{"version":"2.0"},"buffers":[{"byteLength":bin.len()}],
 "bufferViews":[{"buffer":0,"byteLength":12*n,"target":34962},{"buffer":0,"byteOffset":12*n,"byteLength":4*ix.len(),"target":34963}],
 "accessors":[{"bufferView":0,"componentType":5126,"count":n,"type":"VEC3","min":min,"max":max},{"bufferView":1,"componentType":5125,"count":ix.len(),"type":"SCALAR"}],
 "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0});
        for (key, dims, count) in [
            ("NORMAL", 3, self.normals.len()),
            ("TEXCOORD_0", 2, self.uv.len()),
        ] {
            if count == 0 {
                continue;
            }
            if count != n {
                return Err("vertex count mismatch".into());
            }
            let start = bin.len();
            for i in 0..n {
                let values = if dims == 3 {
                    let [x, y, z] = self.normals[i];
                    let length = x.hypot(y).hypot(z);
                    if !length.is_finite() || length <= f32::EPSILON {
                        return Err("invalid normal".into());
                    }
                    [-x / length, y / length, z / length]
                } else {
                    let [u, v] = self.uv[i];
                    [u, 1. - v, 0.]
                };
                for value in &values[..dims] {
                    if !value.is_finite() {
                        return Err("invalid channel".into());
                    }
                    bin.extend(value.to_le_bytes());
                }
            }
            let views = doc["bufferViews"].as_array_mut().unwrap();
            let id = views.len();
            views.push(
                json!({"buffer":0,"byteOffset":start,"byteLength":bin.len()-start,"target":34962}),
            );
            doc["accessors"].as_array_mut().unwrap().push(
                json!({"bufferView":id,"count":n,"componentType":5126,"type":format!("VEC{dims}")}),
            );
            doc["meshes"][0]["primitives"][0]["attributes"][key] = json!(id);
        }
        if color.is_some() || png.is_some() {
            let rgba = color.unwrap_or([1.; 4]);
            if !rgba.iter().all(|x| (0.0..=1.).contains(x)) {
                return Err("invalid color".into());
            }
            let mut pbr = json!({"baseColorFactor":rgba,"metallicFactor":0.0});
            if let Some(image) = png {
                if self.uv.len() != n
                    || image.len() > 32 << 20
                    || !image.starts_with(b"\x89PNG\r\n\x1a\n")
                {
                    return Err("expected PNG and UVs".into());
                }
                let views = doc["bufferViews"].as_array_mut().unwrap();
                let id = views.len();
                views.push(json!({"buffer":0,"byteOffset":bin.len(),"byteLength":image.len()}));
                bin.extend(image);
                doc["images"] = json!([{"bufferView":id,"mimeType":"image/png"}]);
                doc["textures"] = json!([{"source":0}]);
                pbr["baseColorTexture"] = json!({"index":0});
            }
            doc["materials"] = json!([{"pbrMetallicRoughness":pbr}]);
            doc["meshes"][0]["primitives"][0]["material"] = json!(0);
        }
        doc["buffers"][0]["byteLength"] = json!(bin.len());
        bin.resize(bin.len().next_multiple_of(4), 0);
        let mut meta = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        meta.resize(meta.len().next_multiple_of(4), 32);
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend(((28 + meta.len() + bin.len()) as u32).to_le_bytes());
        for (data, tag) in [(meta, b"JSON"), (bin, b"BIN\0")] {
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(tag);
            out.extend(data)
        }
        Ok(out)
    }
}
impl Session<'_> {
    /// Hierarchy lookup by parent, preserving detached and root objects under None.
    pub fn hierarchy(&self, path: &str) -> Result<BTreeMap<Option<i64>, Vec<i64>>> {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (id, node) in self.scene(path)? {
            groups.entry(node.parent).or_default().push(id)
        }
        Ok(groups)
    }
    /// Serialized prefab roots and prefab instances. Stripped player data may contain neither.
    pub fn prefabs(&self, path: &str) -> Result<Vec<i64>> {
        let f = self.serialized_file(path)?;
        Ok(f.objects()
            .iter()
            .filter(|o| matches!(o.class_id(), 1001 | 1001480554))
            .map(|o| o.path_id())
            .collect())
    }
    /// Direct links for a selected Unity object, including material textures and shaders.
    pub fn asset_links(&self, path: &str, id: i64) -> Result<Vec<String>> {
        let d = self.open(path)?;
        let item = d
            .items
            .iter()
            .find(|r| r.fields["id"] == id)
            .ok_or("object missing")?;
        let mut links = item.links.clone();
        if item.kind == "Material" {
            let m = self.material(path, id)?;
            for (file, obj) in m.textures.into_values().chain([m.shader]) {
                if obj != 0 {
                    links.push(format!("{file}#object:{obj}"))
                }
            }
        } else if let Ok((_, refs)) = self.typed_object(path, id) {
            links.extend(refs)
        }
        links.sort();
        links.dedup();
        Ok(links)
    }
}
impl Session<'_> {
    /// Resolve a Unity PPtr against the containing file or its named sibling.
    /// Never opens paths outside the archive.
    pub fn unity_target(&self, path: &str, file: usize, id: i64) -> Result<String> {
        if id == 0 {
            return Err("null PPtr".into());
        }
        let target = if file == 0 {
            path.to_owned()
        } else {
            let f = self.serialized_file(path)?;
            let name = &f.externals().get(file - 1).ok_or("external index")?.path;
            super::views::sibling(path, name)?
        };
        self.serialized_file(&target)?
            .object(id)
            .ok_or("unresolved PPtr")?;
        Ok(target)
    }
    /// Export the underlying rectangle, not a tight polygon mask. Reject rotated atlases.
    pub fn sprite_png(&self, path: &str, id: i64) -> Result<Vec<u8>> {
        let info = self.sprite(path, id)?;
        let settings = info["settings"].as_u64().ok_or("sprite settings")?;
        if settings & 1 != 0 && (settings >> 2) & 15 != 0 {
            return Err("rotated atlas".into());
        }
        let reference = |key: &str| -> Result<(usize, i64)> {
            Ok((
                usize::try_from(info[key][0].as_u64().ok_or("reference")?)
                    .map_err(|_| "reference")?,
                info[key][1].as_i64().ok_or("object")?,
            ))
        };
        let (file, atlas) = reference("atlas")?;
        let parent = if file == 0 {
            path.into()
        } else {
            self.unity_target(path, file, atlas)?
        };
        let (file, texture) = reference("texture")?;
        let target = self.unity_target(&parent, file, texture)?;
        let bytes = self.texture(&target, texture)?;
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        let mut rect = [0u32; 4];
        for (i, v) in rect.iter_mut().enumerate() {
            let n = info["rect"][i].as_f64().ok_or("sprite bounds")?;
            if n.fract() != 0. || !(0.0..=16384.0).contains(&n) {
                return Err("nonintegral rectangle".into());
            }
            *v = n as u32;
        }
        let [x, y, w, h] = rect;
        if w == 0 || h == 0 || x + w > img.width() || y + h > img.height() {
            return Err("sprite bounds".into());
        }
        let mut out = std::io::Cursor::new(Vec::new());
        img.crop_imm(x, img.height() - y - h, w, h)
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    }
    /// Resolve a material's optional texture slot and export a textured GLB.
    pub fn material_glb(
        &self,
        path: &str,
        mesh: i64,
        material: i64,
        slot: &str,
    ) -> Result<Vec<u8>> {
        let m = self.material(path, material)?;
        let (file, id) = *m.textures.get(slot).ok_or("missing texture slot")?;
        let png = if id == 0 {
            None
        } else {
            Some(self.texture(&self.unity_target(path, file, id)?, id)?)
        };
        let props = self.material_properties(path, material)?;
        let mut rgba = [1.; 4];
        if let Some(values) = props.get("_Color").and_then(|v| v.as_array()) {
            for (v, s) in rgba.iter_mut().zip(values) {
                *v = s.as_f64().ok_or("invalid color")? as f32;
            }
        }
        self.mesh_data(path, mesh)?
            .glb_with_material(Some(rgba), png.as_deref())
    }
    /// Shader record with object identity and optional embedded schema details.
    pub fn shader_info(&self, path: &str, id: i64) -> Result<Value> {
        let f = self.serialized_file(path)?;
        let o = f
            .object(id)
            .filter(|o| o.class_id() == 48)
            .ok_or("missing Shader")?;
        let raw = f.bytes(o).ok_or("missing shader data")?;
        let n = word(raw, 0)?;
        let label = if n <= 4096 {
            utf(slice(raw, 4, n)?).ok()
        } else {
            None
        };
        let mut result = json!({"id":id,"name":label,"bytes":raw.len(),"unity":f.unity_version()});
        drop(f);
        match self.typed_object(path, id) {
            Ok((fields, refs)) => {
                result["fields"] = fields;
                result["refs"] = json!(refs);
            }
            Err(error) => result["warning"] = json!(error),
        }
        Ok(result)
    }
    /// Serialized prefab source and overrides. Does not instantiate or merge them.
    pub fn prefab_details(&self, path: &str, id: i64) -> Result<Value> {
        let f = self.serialized_file(path)?;
        f.object(id)
            .filter(|o| matches!(o.class_id(), 1001 | 1001480554))
            .ok_or("not a prefab")?;
        drop(f);
        let (fields, links) = self.typed_object(path, id)?;
        Ok(
            json!({"id":id,"source":fields["m_SourcePrefab"],"modification":fields["m_Modification"],"links":links}),
        )
    }
    /// Full transform ancestry, from root to the selected GameObject. Reject cycles.
    pub fn scene_path(&self, path: &str, id: i64) -> Result<Vec<(i64, String)>> {
        let nodes = self.scene(path)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut at = Some(id);
        let mut chain = Vec::new();
        while let Some(i) = at {
            if !seen.insert(i) {
                return Err("scene cycle".into());
            }
            let node = nodes.get(&i).ok_or("missing scene node")?;
            chain.push((i, node.name.clone()));
            at = node.parent;
        }
        chain.reverse();
        Ok(chain)
    }
    /// Added, removed and changed scene nodes by local object ID.
    pub fn scene_diff(&self, path: &str, other: &Session<'_>, next: &str) -> Result<Value> {
        let a = self.scene(path)?;
        let b = other.scene(next)?;
        let added = b.keys().filter(|k| !a.contains_key(k)).collect::<Vec<_>>();
        let removed = a.keys().filter(|k| !b.contains_key(k)).collect::<Vec<_>>();
        let changed = a
            .iter()
            .filter_map(|(id, x)| {
                let y = b.get(id)?;
                (x.name != y.name || x.parent != y.parent || x.components != y.components)
                    .then_some(id)
            })
            .collect::<Vec<_>>();
        Ok(json!({"added":added,"removed":removed,"changed":changed}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn triangle() {
        let m = MeshData {
            geometry: Geometry {
                positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                indices: vec![0, 1, 2],
            },
            uv: vec![],
            normals: vec![],
        };
        assert!(m.obj().unwrap().ends_with("f 1 2 3\n"));
        let glb = m.glb().unwrap();
        assert_eq!(&glb[..4], b"glTF");
        assert_eq!(word(&glb, 8).unwrap(), glb.len());
        let doc: Value = serde_json::from_slice(&glb[20..20 + word(&glb, 12).unwrap()]).unwrap();
        assert_eq!(doc["accessors"][0]["min"][0], -1.);
        let mut m = m;
        m.uv = vec![[0., 0.], [1., 0.], [0., 1.]];
        m.normals = vec![[0., 0., 1.]; 3];
        let mut image = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(1, 1)
            .write_to(&mut image, image::ImageFormat::Png)
            .unwrap();
        let glb = m
            .glb_with_material(Some([0.5; 4]), Some(image.get_ref()))
            .unwrap();
        let n = word(&glb, 12).unwrap();
        let doc: Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
        let view = &doc["bufferViews"][4];
        let start = 28 + n + view["byteOffset"].as_u64().unwrap() as usize;
        assert_eq!(&glb[start..start + image.get_ref().len()], image.get_ref());
        assert_eq!(doc["images"][0]["bufferView"], 4);
        assert_eq!(glb.len() % 4, 0);
        assert!(m.glb_with_material(Some([f32::NAN; 4]), None).is_err());
        assert!(m.glb_with_material(None, Some(b"bad")).is_err());
    }
}
