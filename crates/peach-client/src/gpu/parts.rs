use super::{InstanceData, RenderStats, culling::Frustum, geometry::GeometryVertex};
use crate::{Material, Mesh, MeshPart, Result};
use glam::Vec3;
use std::collections::{BTreeMap, HashSet};
use wgpu::*;

#[derive(Clone, Copy, Default)]
pub(super) struct DrawStats {
    pub draws: u64,
    pub culled: u64,
}

struct Uploaded {
    vertices: Buffer,
    indices: Buffer,
    instance: Buffer,
    count: u32,
    revision: u64,
    transform: InstanceData,
    bounds: Option<(Vec3, Vec3)>,
}

fn bounds(mesh: &Mesh) -> Option<(Vec3, Vec3)> {
    // Petals drift in the vertex shader beyond their undeformed bounds.
    if mesh.vertices.iter().any(|v| v.material == Material::Petal) {
        None
    } else {
        mesh.bounds()
    }
}

fn allocate(
    device: &Device,
    queue: &Queue,
    label: &str,
    bytes: &[u8],
    usage: BufferUsages,
    stats: &mut RenderStats,
) -> Buffer {
    let size = (bytes.len() as u64)
        .max(4)
        .next_power_of_two()
        .min(device.limits().max_buffer_size);
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytes);
    stats.part_buffer_allocations += 1;
    stats.part_bytes += bytes.len() as u64;
    buffer
}

fn rewrite(
    buffer: &mut Buffer,
    device: &Device,
    queue: &Queue,
    bytes: &[u8],
    stats: &mut RenderStats,
) {
    if bytes.len() as u64 > buffer.size() {
        *buffer = allocate(
            device,
            queue,
            "mesh part growth",
            bytes,
            buffer.usage(),
            stats,
        );
    } else {
        queue.write_buffer(buffer, 0, bytes);
        stats.part_buffer_reuses += 1;
        stats.part_bytes += bytes.len() as u64;
    }
}

#[derive(Default)]
pub(super) struct Parts(BTreeMap<String, Uploaded>);

impl Parts {
    pub fn sync(
        &mut self,
        device: &Device,
        queue: &Queue,
        parts: &[MeshPart],
        stats: &mut RenderStats,
    ) -> Result<bool> {
        let mut keys = HashSet::new();
        for part in parts {
            if !keys.insert(part.key()) || !part.translation.is_finite() {
                return Err(
                    format!("duplicate mesh part or invalid transform: {}", part.key()).into(),
                );
            }
            if self
                .0
                .get(part.key())
                .is_none_or(|p| p.revision != part.revision())
            {
                part.mesh().validate()?;
                u32::try_from(part.mesh().indices.len())?;
                let limit = device.limits().max_buffer_size;
                if part.mesh().vertices.len() as u64 * size_of::<GeometryVertex>() as u64 > limit
                    || size_of_val(part.mesh().indices.as_slice()) as u64 > limit
                {
                    return Err(
                        format!("mesh part exceeds device buffer limit: {}", part.key()).into(),
                    );
                }
            }
        }
        let before = self.0.len();
        self.0.retain(|key, _| keys.contains(key.as_str()));
        let mut dirty = self.0.len() != before;
        for part in parts {
            let transform = InstanceData {
                center: part
                    .translation
                    .extend(
                        -1. - part
                            .texture_orientation
                            .map_or(part.texture_axis as u8, |r| 3 + r.index())
                            as f32,
                    )
                    .to_array(),
                size: if part.visible { [1.; 4] } else { [0.; 4] },
                color: [1.; 4],
            };
            if let Some(uploaded) = self.0.get_mut(part.key()) {
                if uploaded.revision != part.revision() {
                    let mesh = part.mesh();
                    let vertices: Vec<_> = mesh.vertices.iter().map(GeometryVertex::from).collect();
                    rewrite(
                        &mut uploaded.vertices,
                        device,
                        queue,
                        bytemuck::cast_slice(&vertices),
                        stats,
                    );
                    rewrite(
                        &mut uploaded.indices,
                        device,
                        queue,
                        bytemuck::cast_slice(&mesh.indices),
                        stats,
                    );
                    uploaded.count = mesh.indices.len() as u32;
                    uploaded.revision = part.revision();
                    uploaded.bounds = bounds(mesh);
                    stats.part_uploads += 1;
                    dirty = true;
                }
                if uploaded.transform != transform {
                    queue.write_buffer(&uploaded.instance, 0, bytemuck::bytes_of(&transform));
                    uploaded.transform = transform;
                    stats.dynamic_uploads += 1;
                    stats.dynamic_bytes += size_of::<InstanceData>() as u64;
                    dirty = true;
                }
            } else {
                let mesh = part.mesh();
                let vertices: Vec<_> = mesh.vertices.iter().map(GeometryVertex::from).collect();
                let mut buffer = |label, bytes: &[u8], usage| {
                    allocate(device, queue, label, bytes, usage, stats)
                };
                let uploaded = Uploaded {
                    vertices: buffer(
                        "mesh part vertices",
                        bytemuck::cast_slice(&vertices),
                        BufferUsages::VERTEX,
                    ),
                    indices: buffer(
                        "mesh part indices",
                        bytemuck::cast_slice(&mesh.indices),
                        BufferUsages::INDEX,
                    ),
                    instance: buffer(
                        "mesh part transform",
                        bytemuck::bytes_of(&transform),
                        BufferUsages::VERTEX | BufferUsages::COPY_DST,
                    ),
                    count: mesh.indices.len() as u32,
                    revision: part.revision(),
                    transform,
                    bounds: bounds(mesh),
                };
                self.0.insert(part.key().into(), uploaded);
                stats.part_uploads += 1;
                dirty = true;
            }
        }
        stats.part_count = self.0.len() as u64;
        Ok(dirty)
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>, matrix: [f32; 16]) -> DrawStats {
        let frustum = Frustum::new(matrix);
        let mut stats = DrawStats::default();
        for part in self.0.values().filter(|p| p.transform.size[3] != 0.) {
            let translation = Vec3::from_slice(&part.transform.center);
            if part
                .bounds
                .is_some_and(|(min, max)| !frustum.intersects(min + translation, max + translation))
            {
                stats.culled += 1;
                continue;
            }
            pass.set_index_buffer(part.indices.slice(..), IndexFormat::Uint32);
            pass.set_vertex_buffer(1, part.vertices.slice(..));
            pass.set_vertex_buffer(0, part.instance.slice(..));
            pass.draw_indexed(0..part.count, 0, 0..1);
            stats.draws += 1;
        }
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_animated_petals_keep_conservative_visibility() {
        let mut mesh = Mesh::default();
        mesh.triangle([Vec3::ZERO, Vec3::X, Vec3::Y], [128; 3], Material::Petal);
        assert!(bounds(&mesh).is_none());
        for vertex in &mut mesh.vertices {
            vertex.material = Material::Stone;
        }
        assert_eq!(bounds(&mesh), Some((Vec3::ZERO, Vec3::new(1., 1., 0.))));
    }
}
