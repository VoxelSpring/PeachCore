//! Scene document shared by the editor and its native preview.
use glam::{IVec3, Vec3};
use peach_client::{Material, MaterialPack, Mesh, Result};
use peach_voxel::{CHUNK_SIZE, VoxelWorld};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

pub const MAX_BLOCKS: usize = 1_048_576;
pub const MAX_CHUNKS: usize = 8192;
pub const MAX_AXIS: i32 = 4096;
pub const MAX_HEIGHT: i32 = 256;
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_OBJECT_BYTES: usize = 8 * 1024 * 1024;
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
        File::open(path)?
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut data)?;
        if data.len() > MAX_BYTES {
            return Err("scene exceeds 64 MiB".into());
        }
        Ok(serde_json::from_slice(&data)?)
    }
    pub fn start(&self) -> Vec3 {
        Vec3::new(self.spawn[0] as f32 + 0.5, 0., self.spawn[1] as f32 + 0.5)
    }
    pub fn editable(&self, [x, y, z]: [i32; 3]) -> bool {
        (0..self.size[0]).contains(&x)
            && (0..MAX_HEIGHT).contains(&y)
            && (0..self.size[1]).contains(&z)
            && [x, z] != self.spawn
    }
    pub fn world(&self) -> Result<VoxelWorld> {
        if self.schema != "peach.scene/1" {
            return Err("expected peach.scene/1".into());
        }
        if self.size.iter().any(|n| !(1..=MAX_AXIS).contains(n)) || self.blocks.len() > MAX_BLOCKS {
            return Err("expected 1..4096 cells per axis and at most 1048576 blocks".into());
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
        for (index, b) in self.blocks.iter().enumerate() {
            if !self.editable(b.cell)
                || !(1..=PALETTE.len() as u16).contains(&b.block)
                || world.get(IVec3::from_array(b.cell)) != 0
            {
                return Err(format!("blocks[{index}]: invalid material, occupied spawn, duplicate or out-of-bounds cell {:?}", b.cell).into());
            }
            world.set(IVec3::from_array(b.cell), b.block);
            if world.chunk_count() > MAX_CHUNKS {
                return Err("scene exceeds 8192 nonempty chunks; use paged worlds".into());
            }
        }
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
    // Count per chunk rather than allocating a whole-world client mesh.
    let faces: usize = world
        .chunk_keys()
        .map(|key| world.mesh_chunk(key).faces.len())
        .sum();
    Ok(
        json!({"status":"passed", "schema":scene.schema,"size":scene.size,"spawn":scene.spawn,
        "blocks":scene.blocks.len(),"chunks":world.chunk_count(),"faces":faces,
        "models":objects.parts.len(),"lights":objects.lights.len(),
        "material_pack":scene.material_pack.as_ref().map(|p| json!({"id":p.id(),"name":p.name()}))}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn million_blocks_and_large_coordinates_remain_valid() {
        let mut level: Scene = serde_json::from_value(json!({
            "schema":"peach.scene/1","size":[MAX_AXIS,MAX_AXIS],
            "spawn":[0,0],"blocks":[]
        }))
        .unwrap();
        level.blocks = (0..MAX_BLOCKS)
            .map(|i| Block {
                cell: [
                    (i % 128) as i32 + 1,
                    (i / 16_384) as i32,
                    (i / 128 % 128) as i32,
                ],
                block: 1,
            })
            .collect();
        assert!(level.world().is_ok());
        level.blocks.push(Block {
            cell: [4095, 255, 4095],
            block: 1,
        });
        assert!(level.world().is_err());
        level.blocks.remove(0);
        assert_eq!(level.world().unwrap().get(IVec3::new(4095, 255, 4095)), 1);
        assert!(serde_json::to_vec(&level).unwrap().len() < MAX_BYTES - MAX_OBJECT_BYTES);
    }

    #[test]
    fn sparse_chunks_are_bounded_before_allocating_unlimited_pages() {
        let mut level: Scene = serde_json::from_value(json!({
            "schema":"peach.scene/1","size":[MAX_AXIS,MAX_AXIS],
            "spawn":[4095,4095],"blocks":[]
        }))
        .unwrap();
        level.blocks = (0..=MAX_CHUNKS)
            .map(|i| Block {
                cell: [(i % 256) as i32 * 16, 0, (i / 256) as i32 * 16],
                block: 1,
            })
            .collect();
        assert!(level.world().is_err());
        level.blocks.pop();
        assert_eq!(level.world().unwrap().chunk_count(), MAX_CHUNKS);
    }

    #[test]
    fn check_editor_and_reject_bad_blocks() {
        let mut level: Scene = serde_json::from_str(include_str!("../../demo.json")).unwrap();
        assert!(check(&level).unwrap()["faces"].as_u64().unwrap() > 0);
        let [x, z] = level.spawn;
        for cell in [
            [x, 1, z],
            [-1, 0, 0],
            [0, MAX_HEIGHT, 0],
            level.blocks[0].cell,
        ] {
            level.blocks.push(Block { cell, block: 1 });
            assert!(level.world().is_err());
            level.blocks.pop();
        }
        level.blocks[0].block = 7;
        assert!(level.world().is_err());
    }
}
