//! Finite sparse voxel storage with atomic versioned edits and meter-based picking.
#![forbid(unsafe_code)]

use std::{collections::BTreeMap, sync::Arc};

use glam::{IVec3, Vec3};
use peach_core::{Hit, Ray};

mod mesh;
mod runtime;
mod storage;
mod stream;

pub use mesh::{ChunkMesh, Face};
pub use runtime::{
    RuntimeBatch, RuntimeCompletion, RuntimeConfig, RuntimeError, RuntimeStats, VoxelRuntime,
};
pub use stream::{MeshJob, VoxelStream};

pub const CHUNK_SIZE: i32 = 16;
const CHUNK_VOLUME: usize = 4096;

#[derive(Debug, Clone)]
struct Chunk {
    blocks: Arc<[u16; CHUNK_VOLUME]>,
    occupied: usize,
}

/// Only allocated, nonempty 16³ chunks are stored. Block zero represents air.
#[derive(Debug, Clone, Default)]
pub struct VoxelWorld {
    chunks: BTreeMap<[i32; 3], Chunk>,
    version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoxelHit {
    pub hit: Hit,
    pub cell: IVec3,
    pub block: u16,
}

/// An isolated batch. Queries continue to see committed data until commit.
#[derive(Debug, Clone)]
pub struct Edit {
    base_version: u64,
    changes: BTreeMap<[i32; 3], u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditConflict {
    pub expected: u64,
    pub actual: u64,
}

impl Edit {
    pub fn set(&mut self, cell: IVec3, block: u16) {
        self.changes.insert(cell.to_array(), block);
    }

    pub fn base_version(&self) -> u64 {
        self.base_version
    }
}

fn address(cell: IVec3) -> ([i32; 3], usize) {
    let global = cell.to_array();
    let chunk = global.map(|value| value.div_euclid(CHUNK_SIZE));
    let local = global.map(|value| value.rem_euclid(CHUNK_SIZE) as usize);
    (chunk, local[0] + local[1] * 16 + local[2] * 256)
}

impl VoxelWorld {
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn get(&self, cell: IVec3) -> u16 {
        let (key, index) = address(cell);
        self.chunks.get(&key).map_or(0, |chunk| chunk.blocks[index])
    }

    pub fn set(&mut self, cell: IVec3, block: u16) {
        if self.apply(cell, block) {
            self.advance_version();
        }
    }

    pub fn begin_edit(&self) -> Edit {
        Edit {
            base_version: self.version,
            changes: BTreeMap::new(),
        }
    }

    /// A conflicting batch changes no blocks. A changed batch advances once.
    pub fn commit(&mut self, edit: Edit) -> Result<u64, EditConflict> {
        if edit.base_version != self.version {
            return Err(EditConflict {
                expected: edit.base_version,
                actual: self.version,
            });
        }
        let mut changed = false;
        for (cell, block) in edit.changes {
            changed |= self.apply(IVec3::from_array(cell), block);
        }
        if changed {
            self.advance_version();
        }
        Ok(self.version)
    }

    fn advance_version(&mut self) {
        self.version = self
            .version
            .checked_add(1)
            .expect("voxel version exhausted");
    }

    fn apply(&mut self, cell: IVec3, block: u16) -> bool {
        let (key, index) = address(cell);
        if self.get(cell) == block {
            return false;
        }
        let chunk = self.chunks.entry(key).or_insert_with(|| Chunk {
            blocks: Arc::new([0; CHUNK_VOLUME]),
            occupied: 0,
        });
        if chunk.blocks[index] == 0 {
            chunk.occupied += 1;
        } else if block == 0 {
            chunk.occupied -= 1;
        }
        Arc::make_mut(&mut chunk.blocks)[index] = block;
        if chunk.occupied == 0 {
            self.chunks.remove(&key);
        }
        true
    }

    /// Tests allocated chunks, then runs DDA through each intersected chunk.
    /// Cost is bounded by stored chunks even across enormous empty gaps.
    /// Cells are half-open. At an exact boundary, travel selects the entering
    /// cell. Simultaneous crossings advance every tied axis, with X/Y/Z normal
    /// priority. Starting inside an occupied cell returns a zero normal.
    pub fn raycast(&self, ray: &Ray) -> Option<VoxelHit> {
        let mut closest: Option<(f64, VoxelHit)> = None;
        for (key, chunk) in &self.chunks {
            if let Some(candidate) = cast_chunk(*key, chunk, ray)
                && closest.is_none_or(|previous| candidate.0 < previous.0)
            {
                closest = Some(candidate);
            }
        }
        closest.map(|(_, hit)| hit)
    }
}

fn cast_chunk(key: [i32; 3], chunk: &Chunk, ray: &Ray) -> Option<(f64, VoxelHit)> {
    // Double precision preserves integer cell boundaries across the i32 domain.
    let origin = ray.origin().to_array().map(f64::from);
    let direction = ray.direction().to_array().map(f64::from);
    let min = key.map(|value| i64::from(value) * i64::from(CHUNK_SIZE));
    let max = min.map(|value| value + i64::from(CHUNK_SIZE));
    let mut time = 0.0_f64;
    let mut exit = f64::from(ray.limit());
    let mut normal = Vec3::ZERO;
    for axis in 0..3 {
        let (low, high) = (min[axis] as f64, max[axis] as f64);
        if direction[axis] == 0.0 {
            if origin[axis] < low || origin[axis] >= high {
                return None;
            }
        } else {
            let a = (low - origin[axis]) / direction[axis];
            let b = (high - origin[axis]) / direction[axis];
            if a.min(b) > time {
                time = a.min(b);
                normal = Vec3::ZERO;
                normal[axis] = -direction[axis].signum() as f32;
            }
            exit = exit.min(a.max(b));
        }
    }
    if time > exit {
        return None;
    }
    let mut cell = [0_i64; 3];
    let mut next = [f64::INFINITY; 3];
    let mut delta = [f64::INFINITY; 3];
    let mut step = [0_i64; 3];
    for axis in 0..3 {
        let point = origin[axis] + direction[axis] * time;
        let coordinate = if direction[axis] < 0.0 {
            point.ceil() - 1.0
        } else {
            point.floor()
        };
        // An outward-facing boundary has no interior intersection.
        if (time == 0.0 || time == exit)
            && (coordinate < min[axis] as f64 || coordinate >= max[axis] as f64)
        {
            return None;
        }
        cell[axis] = (coordinate as i64).clamp(min[axis], max[axis] - 1);
        if direction[axis] != 0.0 {
            step[axis] = if direction[axis] > 0.0 { 1 } else { -1 };
            let boundary = cell[axis] + i64::from(step[axis] > 0);
            next[axis] = (boundary as f64 - origin[axis]) / direction[axis];
            delta[axis] = direction[axis].recip().abs();
        }
    }
    // A line crosses at most 46 cells inside a 16³ chunk. The extra iterations
    // accommodate boundary rounding, and also make termination unconditional.
    for _ in 0..64 {
        let local = std::array::from_fn::<_, 3, _>(|axis| (cell[axis] - min[axis]) as usize);
        let block = chunk.blocks[local[0] + local[1] * 16 + local[2] * 256];
        if block != 0 {
            let distance = time as f32;
            return Some((
                time,
                VoxelHit {
                    hit: Hit {
                        distance,
                        point: ray.origin() + ray.direction() * distance,
                        normal,
                    },
                    cell: IVec3::new(cell[0] as i32, cell[1] as i32, cell[2] as i32),
                    block,
                },
            ));
        }
        let crossing = next.into_iter().fold(f64::INFINITY, f64::min);
        if !crossing.is_finite() || crossing > exit {
            return None;
        }
        normal = Vec3::ZERO;
        let mut picked_normal = false;
        for axis in 0..3 {
            if next[axis] == crossing {
                cell[axis] += step[axis];
                next[axis] += delta[axis];
                if !picked_normal {
                    normal[axis] = -step[axis] as f32;
                    picked_normal = true;
                }
            }
        }
        if (0..3).any(|axis| cell[axis] < min[axis] || cell[axis] >= max[axis]) {
            return None;
        }
        time = crossing.max(time);
    }
    None
}

#[cfg(test)]
mod tests;
