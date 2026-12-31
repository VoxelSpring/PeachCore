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
    IVec3::new(
        i % CHUNK_SIZE,
        i / CHUNK_SIZE % CHUNK_SIZE,
        i / (CHUNK_SIZE * CHUNK_SIZE),
    )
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
                    .filter_map(move |(i, &block)| {
                        (block != 0).then(|| (key * CHUNK_SIZE + local(i), block))
                    })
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
        for (i, &block) in chunk.blocks.iter().enumerate() {
            if block == 0 {
                continue;
            }
            let cell = local(i);
            for normal in NEIGHBORS {
                // Compute the neighbor in chunk coordinates. Global cell + 1
                // would overflow for a cell at i32::MAX.
                let adjacent = (cell + normal).to_array();
                let delta = IVec3::from_array(adjacent.map(|a| a.div_euclid(CHUNK_SIZE)));
                let neighbor = if delta == IVec3::ZERO {
                    Some(chunk)
                } else {
                    self.chunks.get(&(key + delta).to_array())
                };
                let [x, y, z] = adjacent.map(|a| a.rem_euclid(CHUNK_SIZE) as usize);
                if neighbor.is_some_and(|n| n.blocks[x + y * 16 + z * 256] != 0) {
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
