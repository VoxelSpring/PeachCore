//! Portable, palette-indexed 16×16 surface tiles. Packs contain no external paths.
use crate::{Material, Result};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    io::Read,
    path::Path,
};

pub const TILE_SIZE: u32 = 16;
pub const LAYERS: u32 = 36;
pub const MAX_BYTES: usize = 256 * 1024;
pub const BUILTIN_IDS: [&str; 3] = ["classic", "ink", "candy"];

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: String,
    id: String,
    name: String,
    tile_size: u32,
    materials: Vec<Tiles>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tiles {
    slot: String,
    palette: Vec<[u8; 3]>,
    top: Vec<String>,
    side: Vec<String>,
    bottom: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct MaterialPack {
    document: Document,
    pixels: Vec<u8>,
    mask: u32,
    fingerprint: u64,
}

fn slot(name: &str) -> Result<Material> {
    Ok(match name {
        "matte" => Material::Matte,
        "water" => Material::Water,
        "unlit" => Material::Unlit,
        "wood" => Material::Wood,
        "stone" => Material::Stone,
        "grass" => Material::Grass,
        "petal" => Material::Petal,
        "brass" => Material::Brass,
        "target" => Material::Target,
        _ => return Err(format!("unknown material slot {name}").into()),
    })
}

impl MaterialPack {
    fn build(document: Document) -> Result<Self> {
        if document.schema != "peach.material-pack/1" || document.tile_size != TILE_SIZE {
            return Err("expected peach.material-pack/1 with tile_size 16".into());
        }
        if document.id.is_empty()
            || document.id.len() > 48
            || !document
                .id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || document.name.trim().is_empty()
            || document.name.chars().count() > 64
            || document.name.chars().any(char::is_control)
            || !(1..=9).contains(&document.materials.len())
        {
            return Err("invalid pack id, name or material count".into());
        }
        let mut pixels = vec![255; (TILE_SIZE * TILE_SIZE * LAYERS * 4) as usize];
        let mut mask = 0_u32;
        for tiles in &document.materials {
            let kind = slot(&tiles.slot)? as u32;
            if mask & (1 << kind) != 0 || !(1..=16).contains(&tiles.palette.len()) {
                return Err(format!(
                    "{}: duplicate slot or palette outside 1..16 colors",
                    tiles.slot
                )
                .into());
            }
            mask |= 1 << kind;
            for (face, rows) in [&tiles.top, &tiles.side, &tiles.bottom]
                .into_iter()
                .enumerate()
            {
                if rows.len() != TILE_SIZE as usize
                    || rows.iter().any(|r| r.len() != TILE_SIZE as usize)
                {
                    return Err(format!(
                        "{}: each face needs 16 rows of 16 hexadecimal indices",
                        tiles.slot
                    )
                    .into());
                }
                let layer = kind as usize * 3 + face;
                for (y, row) in rows.iter().enumerate() {
                    for (x, c) in row.bytes().enumerate() {
                        let index = (c as char)
                            .to_digit(16)
                            .ok_or("tile index must be hexadecimal")?
                            as usize;
                        let rgb = tiles
                            .palette
                            .get(index)
                            .ok_or("tile index exceeds palette")?;
                        let at = (layer * 256 + y * 16 + x) * 4;
                        pixels[at..at + 3].copy_from_slice(rgb);
                    }
                }
            }
        }
        let mut hash = DefaultHasher::new();
        pixels.hash(&mut hash);
        mask.hash(&mut hash);
        Ok(Self {
            document,
            pixels,
            mask,
            fingerprint: hash.finish(),
        })
    }

    pub fn from_json(text: &str) -> Result<Self> {
        if text.len() > MAX_BYTES {
            return Err("material pack exceeds 256 KiB".into());
        }
        Ok(serde_json::from_str(text)?)
    }

    pub fn read(path: &Path) -> Result<Self> {
        let mut text = String::new();
        std::fs::File::open(path)?
            .take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)?;
        Self::from_json(&text)
    }

    pub fn builtin(id: &str) -> Result<Self> {
        Self::from_json(match id {
            "classic" => include_str!("../../../assets/material-packs/classic.json"),
            "ink" => include_str!("../../../assets/material-packs/ink.json"),
            "candy" => include_str!("../../../assets/material-packs/candy.json"),
            _ => return Err(format!("unknown material pack {id}").into()),
        })
    }

    pub fn id(&self) -> &str {
        &self.document.id
    }
    pub fn name(&self) -> &str {
        &self.document.name
    }
    /// RGBA8 sRGB, layer = material discriminant * 3 + top/side/bottom.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn mask(&self) -> u32 {
        self.mask
    }
    /// In-process upload cache key; includes content, not just the author-assigned id.
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }
    pub fn contains(&self, material: Material) -> bool {
        self.mask & (1 << material as u8) != 0
    }
}

impl Serialize for MaterialPack {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.document.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MaterialPack {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let document = Document::deserialize(deserializer)?;
        Self::build(document).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn builtins_roundtrip_with_distinct_content_and_three_faces() {
        let mut hashes = std::collections::HashSet::new();
        for id in BUILTIN_IDS {
            let pack = MaterialPack::builtin(id).unwrap();
            assert_eq!(pack.id(), id);
            assert_eq!(
                pack.pixels.len(),
                (TILE_SIZE * TILE_SIZE * LAYERS * 4) as usize
            );
            assert!(hashes.insert(pack.fingerprint()));
            assert_eq!(pack.mask.count_ones(), 6);
            let top = Material::Grass as usize * 3 * 1024;
            assert_ne!(
                &pack.pixels[top..top + 1024],
                &pack.pixels[top + 1024..top + 2048]
            );
            let restored = MaterialPack::from_json(&serde_json::to_string(&pack).unwrap()).unwrap();
            assert_eq!(pack.pixels, restored.pixels);
        }
        assert!(MaterialPack::builtin("missing").is_err());
    }

    #[test]
    fn reject_bad_documents_before_publishing_pixels() {
        let base = serde_json::to_value(MaterialPack::builtin("classic").unwrap()).unwrap();
        let rejected = |value: Value| assert!(MaterialPack::from_json(&value.to_string()).is_err());
        for (field, value) in [
            ("schema", json!("other")),
            ("tile_size", json!(32)),
            ("id", json!("../bad")),
            ("name", json!(" ")),
            ("extra", json!(true)),
            ("materials", json!([])),
        ] {
            let mut bad = base.clone();
            bad[field] = value;
            rejected(bad);
        }
        for (field, value) in [
            ("slot", json!("sky")),
            ("palette", json!([])),
            ("top", json!(["0"])),
            ("extra", json!(0)),
        ] {
            let mut bad = base.clone();
            bad["materials"][0][field] = value;
            rejected(bad);
        }
        let mut bad = base.clone();
        bad["materials"][0]["top"][0] = json!("ffffffffffffffff");
        rejected(bad);
        let mut bad = base.clone();
        bad["materials"][1] = bad["materials"][0].clone();
        rejected(bad);
        let mut changed = base;
        changed["materials"][0]["palette"][0] = json!([255, 0, 0]);
        assert_ne!(
            MaterialPack::from_json(&changed.to_string())
                .unwrap()
                .fingerprint(),
            MaterialPack::builtin("classic").unwrap().fingerprint()
        );
        assert!(MaterialPack::from_json(&" ".repeat(MAX_BYTES + 1)).is_err());
    }
}
