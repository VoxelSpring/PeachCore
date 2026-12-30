//! File-backed CPU assets. Keep asset keys separate from scene instance keys.
//!
//! ```no_run
//! use peach_client::{Material, Model, assets::{AssetStore, import_obj}};
//! # fn load() -> peach_client::Result<()> {
//! let mut meshes = AssetStore::new("content", |bytes| {
//!     import_obj(std::str::from_utf8(bytes)?, [180; 3], Material::Stone)
//! })?;
//! let lamp = meshes.load("props/lamp", "props/lamp.obj")?;
//! let west = Model::new("taoxi/lamp/west", (*lamp).clone());
//! # Ok(())
//! # }
//! ```

use crate::{Material, Mesh, Result, Vertex};
use glam::{Vec2, Vec3};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

type Decoder<T> = dyn Fn(&[u8]) -> Result<T> + Send + Sync;

/// One decoder per store. Reads are synchronous, so load during setup or on a worker.
pub struct AssetStore<T> {
    root: PathBuf,
    decode: Box<Decoder<T>>,
    entries: HashMap<String, (String, Arc<T>)>,
}

impl<T> AssetStore<T> {
    pub fn new(
        root: impl AsRef<Path>,
        decode: impl Fn(&[u8]) -> Result<T> + Send + Sync + 'static,
    ) -> Result<Self> {
        let root = root.as_ref();
        if !root.is_dir() {
            return Err(format!("invalid asset directory {}", root.display()).into());
        }
        Ok(Self {
            root: root.canonicalize()?,
            decode: Box::new(decode),
            entries: HashMap::new(),
        })
    }

    /// Keys consist of lowercase ASCII letters, digits, '_', '-' and '.' separated by '/'.
    /// Reusing a live key for another source is an error, even on a cache hit.
    pub fn load(&mut self, key: &str, source: &str) -> Result<Arc<T>> {
        if let Some((previous, asset)) = self.entries.get(key) {
            if previous != source {
                return Err(
                    format!("asset {key}: already bound to {previous}, got {source}").into(),
                );
            }
            return Ok(Arc::clone(asset));
        }
        if !relative(key)
            || !key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-./".contains(&b))
        {
            return Err(format!("invalid asset key {key:?}").into());
        }
        let asset = self.read(key, source)?;
        self.entries
            .insert(key.into(), (source.into(), Arc::clone(&asset)));
        Ok(asset)
    }

    pub fn get(&self, key: &str) -> Option<Arc<T>> {
        self.entries.get(key).map(|(_, asset)| Arc::clone(asset))
    }

    /// Publish only after the entire replacement decodes. Existing Arc snapshots stay valid.
    pub fn reload(&mut self, key: &str) -> Result<Arc<T>> {
        let (source, _) = self
            .entries
            .get(key)
            .ok_or_else(|| format!("unknown asset {key}"))?;
        let asset = self.read(key, source)?;
        self.entries.get_mut(key).unwrap().1 = Arc::clone(&asset);
        Ok(asset)
    }

    pub fn invalidate(&mut self, key: &str) -> bool {
        self.entries.remove(key).is_some()
    }

    fn read(&self, key: &str, source: &str) -> Result<Arc<T>> {
        let load = || -> Result<T> {
            const LIMIT: u64 = 64 * 1024 * 1024;
            if !relative(source) {
                return Err("expected a relative asset path".into());
            }
            // Check the resolved target on every read, including reloads across symlinks.
            let path = self.root.join(source).canonicalize()?;
            if !path.starts_with(&self.root) || !path.is_file() {
                return Err("expected a regular file inside the asset directory".into());
            }
            let mut bytes = Vec::new();
            File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > LIMIT {
                return Err("asset exceeds 64 MiB".into());
            }
            (self.decode)(&bytes)
        };
        load()
            .map(Arc::new)
            .map_err(|e| format!("asset {key} ({source}): {e}").into())
    }
}

fn relative(path: &str) -> bool {
    !path.contains([':', '\\']) && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Import a UTF-8 OBJ in engine coordinates (metres, Y up). Accept triangles and
/// convex quads. Supplied UVs are preserved and supplied normals normalized.
/// Missing normals use flat shading. Material libraries are never opened.
pub fn import_obj(text: &str, color: [u8; 3], material: Material) -> Result<Mesh> {
    let mut obj = Obj::default();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.split_once('#').map_or(line, |(body, _)| body);
        obj.line(line, color, material)
            .map_err(|e| format!("OBJ line {}: {e}", i + 1))?;
    }
    obj.mesh.validate().map_err(|e| format!("OBJ: {e}"))?;
    Ok(obj.mesh)
}

#[derive(Default)]
struct Obj {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    mesh: Mesh,
}

type Fields<'a> = std::str::SplitAsciiWhitespace<'a>;

impl Obj {
    fn line(&mut self, line: &str, color: [u8; 3], material: Material) -> Result<()> {
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            None | Some("o" | "g" | "s" | "mtllib" | "usemtl") => (),
            Some("v") => self.positions.push(Vec3::from_array(coords(fields)?)),
            Some("vt") => self.uvs.push(Vec2::from_array(coords(fields)?)),
            Some("vn") => self.normals.push(
                Vec3::from_array(coords(fields)?)
                    .try_normalize()
                    .ok_or("invalid normal")?,
            ),
            Some("f") => self.face(fields, color, material)?,
            Some(keyword) => return Err(format!("unsupported OBJ directive {keyword}").into()),
        }
        Ok(())
    }

    fn face(&mut self, fields: Fields<'_>, color: [u8; 3], material: Material) -> Result<()> {
        let mut corners = [(Vec3::ZERO, None, None); 4];
        let mut count = 0;
        for field in fields {
            if count == corners.len() {
                return Err("triangulate faces with more than four corners".into());
            }
            let mut parts = field.split('/');
            let position = resolve(&self.positions, parts.next().unwrap(), "position")?;
            let texture = parts.next();
            let normal = parts.next();
            if parts.next().is_some() || (texture == Some("") && normal.is_none()) {
                return Err(format!("invalid face corner {field}").into());
            }
            let uv = texture
                .filter(|s| !s.is_empty())
                .map(|s| resolve(&self.uvs, s, "UV"))
                .transpose()?;
            let normal = normal
                .map(|s| resolve(&self.normals, s, "normal"))
                .transpose()?;
            corners[count] = (position, uv, normal);
            count += 1;
        }
        if count < 3 {
            return Err("expected at least three corners".into());
        }
        let (a, uv, normal) = corners[0];
        let face_normal = (corners[1].0 - a)
            .cross(corners[2].0 - a)
            .try_normalize()
            .ok_or("degenerate triangle")?;
        if count == 4 {
            for i in 1..4 {
                let p = corners[i].0;
                let u = corners[(i + 1) % 4].0 - p;
                let v = corners[(i + 2) % 4].0 - p;
                if u.cross(v)
                    .try_normalize()
                    .is_none_or(|n| n.dot(face_normal) <= 0.)
                {
                    return Err("expected a convex quad".into());
                }
            }
        }
        if self.mesh.vertices.len() + count > 4_000_000 {
            return Err("OBJ exceeds four million output vertices".into());
        }
        let base = self.mesh.vertices.len() as u32;
        for &(position, tex, n) in &corners[..count] {
            if tex.is_some() != uv.is_some() || n.is_some() != normal.is_some() {
                return Err("inconsistent attributes in face".into());
            }
            self.mesh.vertices.push(Vertex {
                position,
                normal: n.unwrap_or(face_normal),
                uv: tex.unwrap_or(Vec2::ZERO),
                color,
                material,
            });
        }
        self.mesh.indices.extend([base, base + 1, base + 2]);
        if count == 4 {
            self.mesh.indices.extend([base, base + 2, base + 3]);
        }
        Ok(())
    }
}

fn coords<const N: usize>(mut fields: Fields<'_>) -> Result<[f32; N]> {
    let mut values = [0_f32; N];
    for v in &mut values {
        *v = fields.next().ok_or("missing coordinate")?.parse()?;
        if !v.is_finite() {
            return Err("non-finite coordinate".into());
        }
    }
    if fields.next().is_some() {
        return Err(format!("expected {N} coordinates").into());
    }
    Ok(values)
}

fn resolve<T: Copy>(values: &[T], field: &str, label: &str) -> Result<T> {
    let index = field.parse::<isize>()?;
    let offset = if index < 0 {
        values.len().checked_sub(index.unsigned_abs())
    } else {
        (index as usize).checked_sub(1)
    };
    offset.and_then(|i| values.get(i)).copied().ok_or_else(|| {
        format!(
            "{label} index {index} out of range ({} entries)",
            values.len()
        )
        .into()
    })
}

#[cfg(test)]
mod tests;
