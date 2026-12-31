//! Scene document shared by the editor and its native preview.
use glam::{IVec3, Vec3};
use peach_client::{Material, MaterialPack, Mesh, Result};
use peach_voxel::{CHUNK_SIZE, VoxelWorld};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

pub const MAX_BLOCKS: usize = 16_384;
pub const PALETTE: [(&str, [u8; 3], Material); 6] = [
    ("青石", [126, 148, 157], Material::Stone),
    ("木材", [180, 121, 74], Material::Wood),
    ("青草", [118, 169, 80], Material::Grass),
    ("黄铜", [214, 161, 75], Material::Brass),
    ("水面", [64, 154, 194], Material::Water),
    ("花瓣", [243, 159, 161], Material::Petal),
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    schema: String,
    pub size: [i32; 2],
    pub spawn: [i32; 2],
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_pack: Option<MaterialPack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<crate::objects::SceneModel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<crate::objects::SceneLight>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub cell: [i32; 3],
    pub block: u16,
}

impl Scene {
    pub fn read(path: &Path) -> Result<Self> {
        let mut data = Vec::new();
        const MAX: u64 = 4 * 1024 * 1024;
        File::open(path)?.take(MAX + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX {
            return Err("scene exceeds 4 MiB".into());
        }
        Ok(serde_json::from_slice(&data)?)
    }
    pub fn start(&self) -> Vec3 {
        Vec3::new(self.spawn[0] as f32 + 0.5, 0., self.spawn[1] as f32 + 0.5)
    }
    pub fn editable(&self, [x, y, z]: [i32; 3]) -> bool {
        (0..self.size[0]).contains(&x)
            && (0..16).contains(&y)
            && (0..self.size[1]).contains(&z)
            && [x, z] != self.spawn
    }
    pub fn world(&self) -> Result<VoxelWorld> {
        if self.schema != "peach.scene/1" {
            return Err("expected peach.scene/1".into());
        }
        if self.size.iter().any(|n| !(1..=128).contains(n)) || self.blocks.len() > MAX_BLOCKS {
            return Err("expected 1..128 cells per axis and at most 16384 blocks".into());
        }
        if self
            .spawn
            .into_iter()
            .zip(self.size)
            .any(|(x, n)| !(0..n).contains(&x))
        {
            return Err("spawn outside scene".into());
        }
        let mut world = VoxelWorld::default();
        let mut edit = world.begin_edit();
        let mut seen = std::collections::HashSet::new();
        for (index, b) in self.blocks.iter().enumerate() {
            if !self.editable(b.cell)
                || !(1..=PALETTE.len() as u16).contains(&b.block)
                || !seen.insert(b.cell)
            {
                return Err(format!("blocks[{index}]: invalid material, occupied spawn, duplicate or out-of-bounds cell {:?}", b.cell).into());
            }
            edit.set(IVec3::from_array(b.cell), b.block);
        }
        world
            .commit(edit)
            .map_err(|_| "unexpected initial edit conflict")?;
        Ok(world)
    }
}

pub fn terrain(world: &VoxelWorld) -> Mesh {
    let mut mesh = Mesh::default();
    for key in world.chunk_keys() {
        let base = (key * CHUNK_SIZE).as_vec3();
        for face in world.mesh_chunk(key).faces {
            let (_, color, material) = PALETTE[face.block as usize - 1];
            mesh.quad(face.corners.map(|p| p + base), color, material);
        }
    }
    mesh
}

pub fn terrain_chunk(world: &VoxelWorld, key: IVec3) -> Mesh {
    let mut mesh = Mesh::default();
    for face in world.mesh_chunk(key).faces {
        let (_, color, material) = PALETTE[face.block as usize - 1];
        mesh.quad(face.corners, color, material);
    }
    mesh
}

pub fn check(scene: &Scene) -> Result<Value> {
    let objects = scene.objects()?;
    let world = scene.world()?;
    let mesh = terrain(&world);
    if !mesh.vertices.is_empty() {
        mesh.validate()?;
    }
    Ok(
        json!({"status":"passed", "schema":scene.schema,"size":scene.size,"spawn":scene.spawn,
        "blocks":scene.blocks.len(),"chunks":world.chunk_count(),"faces":mesh.indices.len()/6,
        "models":objects.parts.len(),"lights":objects.lights.len(),
        "material_pack":scene.material_pack.as_ref().map(|p| json!({"id":p.id(),"name":p.name()}))}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_editor_and_reject_bad_blocks() {
        let mut level: Scene = serde_json::from_str(include_str!("../../demo.json")).unwrap();
        assert!(check(&level).unwrap()["faces"].as_u64().unwrap() > 0);
        let [x, z] = level.spawn;
        for cell in [[x, 1, z], [-1, 0, 0], [0, 16, 0], level.blocks[0].cell] {
            level.blocks.push(Block { cell, block: 1 });
            assert!(level.world().is_err());
            level.blocks.pop();
        }
        level.blocks[0].block = 7;
        assert!(level.world().is_err());
    }
}
