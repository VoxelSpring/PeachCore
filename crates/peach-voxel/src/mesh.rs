use super::{CHUNK_SIZE, VoxelWorld};
use glam::{IVec3, Vec3};
use std::sync::Arc;

/// Corners are counter-clockwise in chunk-local meters. Add the chunk origin
/// relative to the camera before conversion to world-space floats at a distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub corners: [Vec3; 4],
    pub normal: IVec3,
    pub block: u16,
}

#[derive(Debug, Clone)]
pub struct ChunkMesh {
    pub key: IVec3,
    pub faces: Vec<Face>,
    pub(super) stamp: Option<Arc<()>>,
}

pub(super) const NEIGHBORS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

pub(super) fn local(index: usize) -> IVec3 {
    let i = index as i32;
    IVec3::new(i & 15, (i >> 4) & 15, i >> 8)
}

/// Only face neighbors touched by this cell can change their visible surface.
pub(super) fn affected_chunks(cell: IVec3) -> impl Iterator<Item = IVec3> {
    let key = cell.div_euclid(IVec3::splat(CHUNK_SIZE));
    let local = cell.rem_euclid(IVec3::splat(CHUNK_SIZE));
    std::iter::once(key).chain(NEIGHBORS.into_iter().filter_map(move |normal| {
        let adjacent = local + normal;
        (adjacent.min_element() < 0 || adjacent.max_element() >= CHUNK_SIZE).then_some(key + normal)
    }))
}

impl VoxelWorld {
    /// Iterate occupied cells in one chunk without scanning the rest of the world.
    pub fn cells_in_chunk(&self, key: IVec3) -> impl Iterator<Item = (IVec3, u16)> + '_ {
        self.chunks
            .get(&key.to_array())
            .into_iter()
            .flat_map(move |chunk| {
                chunk
                    .blocks
                    .iter()
                    .enumerate()
                    .filter(|(_, block)| **block != 0)
                    .map(move |(i, &block)| (key * CHUNK_SIZE + local(i), block))
            })
    }
    pub fn chunk_keys(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.chunks.keys().copied().map(IVec3::from_array)
    }

    /// Opaque cells share no internal faces, even across a chunk boundary.
    /// Missing neighbors temporarily expose the boundary.
    pub fn mesh_chunk(&self, key: IVec3) -> ChunkMesh {
        let mut mesh = ChunkMesh {
            key,
            faces: Vec::new(),
            stamp: None,
        };
        let Some(chunk) = self.chunks.get(&key.to_array()) else {
            return mesh;
        };
        // Resolve the six adjacent chunks once. Interior neighbors use direct
        // linear offsets; only border cells sample these cached references.
        let neighbors = NEIGHBORS.map(|normal| self.chunks.get(&(key + normal).to_array()));
        for (i, &block) in chunk.blocks.iter().enumerate() {
            if block == 0 {
                continue;
            }
            let x = i & 15;
            let y = (i >> 4) & 15;
            let z = i >> 8;
            let adjacent = [
                if x < 15 {
                    chunk.blocks[i + 1]
                } else {
                    neighbors[0].map_or(0, |n| n.blocks[i - 15])
                },
                if x > 0 {
                    chunk.blocks[i - 1]
                } else {
                    neighbors[1].map_or(0, |n| n.blocks[i + 15])
                },
                if y < 15 {
                    chunk.blocks[i + 16]
                } else {
                    neighbors[2].map_or(0, |n| n.blocks[i - 240])
                },
                if y > 0 {
                    chunk.blocks[i - 16]
                } else {
                    neighbors[3].map_or(0, |n| n.blocks[i + 240])
                },
                if z < 15 {
                    chunk.blocks[i + 256]
                } else {
                    neighbors[4].map_or(0, |n| n.blocks[i - 3840])
                },
                if z > 0 {
                    chunk.blocks[i - 256]
                } else {
                    neighbors[5].map_or(0, |n| n.blocks[i + 3840])
                },
            ];
            let cell = IVec3::new(x as i32, y as i32, z as i32);
            for (normal, neighbor) in NEIGHBORS.into_iter().zip(adjacent) {
                if neighbor != 0 {
                    continue;
                }
                let n = normal.as_vec3();
                let u = if normal.x == 0 { Vec3::X } else { Vec3::Y } * 0.5;
                let v = n.cross(u);
                let p = cell.as_vec3() + (Vec3::ONE + n) * 0.5;
                mesh.faces.push(Face {
                    corners: [p - u - v, p + u - v, p + u + v, p - u + v],
                    normal,
                    block,
                });
            }
        }
        mesh
    }
}

#[cfg(test)]
mod tests;
