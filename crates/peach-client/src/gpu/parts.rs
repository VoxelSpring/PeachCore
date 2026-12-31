use super::{InstanceData, RenderStats, geometry::GeometryVertex};
use crate::{MeshPart, Result};
use std::collections::{BTreeMap, HashSet};
use wgpu::{util::DeviceExt, *};

struct Uploaded {
    vertices: Buffer,
    indices: Buffer,
    instance: Buffer,
    count: u32,
    revision: u64,
    transform: InstanceData,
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
            }
        }
        let before = self.0.len();
        self.0.retain(|key, _| keys.contains(key.as_str()));
        let mut dirty = self.0.len() != before;
        for part in parts {
            let transform = InstanceData {
                center: part.translation.extend(-1.).to_array(),
                size: if part.visible { [1.; 4] } else { [0.; 4] },
                color: [1.; 4],
            };
            if self
                .0
                .get(part.key())
                .is_none_or(|p| p.revision != part.revision())
            {
                let mesh = part.mesh();
                let vertices: Vec<_> = mesh.vertices.iter().map(GeometryVertex::from).collect();
                let mut buffer = |label, bytes: &[u8], usage| {
                    stats.part_bytes += bytes.len() as u64;
                    device.create_buffer_init(&util::BufferInitDescriptor {
                        label: Some(label),
                        contents: bytes,
                        usage,
                    })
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
                };
                self.0.insert(part.key().into(), uploaded);
                stats.part_uploads += 1;
                dirty = true;
            } else if let Some(uploaded) = self.0.get_mut(part.key())
                && uploaded.transform != transform
            {
                queue.write_buffer(&uploaded.instance, 0, bytemuck::bytes_of(&transform));
                uploaded.transform = transform;
                stats.dynamic_uploads += 1;
                stats.dynamic_bytes += size_of::<InstanceData>() as u64;
                dirty = true;
            }
        }
        stats.part_count = self.0.len() as u64;
        Ok(dirty)
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        for part in self.0.values().filter(|p| p.transform.size[3] != 0.) {
            pass.set_index_buffer(part.indices.slice(..), IndexFormat::Uint32);
            pass.set_vertex_buffer(1, part.vertices.slice(..));
            pass.set_vertex_buffer(0, part.instance.slice(..));
            pass.draw_indexed(0..part.count, 0, 0..1);
        }
    }
}
