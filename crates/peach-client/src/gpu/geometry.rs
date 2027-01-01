//! All boxes and models share one vertex/index arena. Indices stay immutable.
//! Only models with a changed vertex revision rewrite their particular slice.
use super::{InstanceData, RenderStats, linear};
use crate::{Cuboid, DynamicObject, Game, Material, Model, Result, Vertex};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::{collections::HashMap, ops::Range};
use wgpu::{util::DeviceExt, *};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct GeometryVertex {
    position_kind: [f32; 4],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
}

impl From<&Vertex> for GeometryVertex {
    fn from(v: &Vertex) -> Self {
        Self {
            position_kind: v.position.extend(v.material as u8 as f32).to_array(),
            normal: v.normal.to_array(),
            uv: v.uv.to_array(),
            color: linear(v.color, 1.),
        }
    }
}

const INSTANCE_ATTRIBUTES: [VertexAttribute; 3] =
    vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4];
const MESH_ATTRIBUTES: [VertexAttribute; 4] =
    vertex_attr_array![3=>Float32x4,4=>Float32x3,5=>Float32x2,6=>Float32x4];

pub(super) fn layouts() -> [Option<VertexBufferLayout<'static>>; 2] {
    [
        Some(VertexBufferLayout {
            array_stride: size_of::<InstanceData>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
        Some(VertexBufferLayout {
            array_stride: size_of::<GeometryVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &MESH_ATTRIBUTES,
        }),
    ]
}

#[derive(Default)]
struct Arena {
    vertices: Vec<GeometryVertex>,
    indices: Vec<u32>,
}

impl Arena {
    fn with_cube() -> Self {
        // The first face doubles as the two triangles for sky and UI.
        let mut arena = Self::default();
        for n in [
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
        ] {
            let right = if n.x == 0. { Vec3::X } else { Vec3::Z };
            let up = if n.y == 0. { Vec3::Y } else { Vec3::Z };
            let base = arena.vertices.len() as u32;
            for [u, v] in [[0., 0.], [1., 0.], [0., 1.], [1., 1.]] {
                let position = n * 0.5 + right * (u - 0.5) + up * (v - 0.5);
                arena.vertices.push(GeometryVertex {
                    position_kind: position.extend(0.).to_array(),
                    normal: n.to_array(),
                    uv: [u, v],
                    color: [1.; 4],
                });
            }
            arena.indices.extend([0, 1, 2, 2, 1, 3].map(|i| base + i));
        }
        arena
    }

    fn append(&mut self, model: &Model) -> Result<Range<u32>> {
        model
            .mesh
            .validate()
            .map_err(|error| format!("{}: {error}", model.key))?;
        let base = u32::try_from(self.vertices.len())?;
        let start = u32::try_from(self.indices.len())?;
        self.vertices
            .extend(model.mesh.vertices.iter().map(GeometryVertex::from));
        u32::try_from(self.vertices.len())?;
        self.indices
            .extend(model.mesh.indices.iter().map(|index| base + *index));
        Ok(start..u32::try_from(self.indices.len())?)
    }
}

fn box_instance(body: &Cuboid) -> InstanceData {
    InstanceData {
        center: body.center.extend(body.material as u8 as f32).to_array(),
        size: body.size.extend(0.).to_array(),
        color: linear(body.color, 1.),
    }
}

fn stream(device: &Device, label: &str, count: usize) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: count.max(1).next_power_of_two() as u64 * size_of::<InstanceData>() as u64,
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

struct ModelRange {
    key: &'static str,
    indices: Range<u32>,
    offset: u64,
    vertex_count: usize,
    revision: u64,
}

/// Preserve slots across reordered snapshots. Removing a decal moves at most
/// the last live slot, without invalidating the entire transform stream.
#[derive(Default)]
struct DynamicSlots {
    items: Vec<DynamicObject>,
    pending: HashMap<&'static str, DynamicObject>,
}

impl DynamicSlots {
    fn sync(&mut self, snapshot: &[DynamicObject]) {
        self.pending
            .extend(snapshot.iter().map(|item| (item.key, *item)));
        let mut i = 0;
        while i < self.items.len() {
            if let Some(item) = self.pending.remove(self.items[i].key) {
                self.items[i] = item;
                i += 1;
            } else {
                self.items.swap_remove(i);
            }
        }
        // New objects follow source order, independent of the hash seed.
        for item in snapshot {
            if let Some(new) = self.pending.remove(item.key) {
                self.items.push(new);
            }
        }
    }
}

pub(super) struct Geometry {
    parts: super::parts::Parts,
    revision: u64,
    rejected_revision: Option<u64>,
    vertices: Buffer,
    indices: Buffer,
    scenery: Buffer,
    scenery_count: u32,
    models: Vec<ModelRange>,
    deformed: Vec<GeometryVertex>,
    slots: DynamicSlots,
    dynamic: Buffer,
    previous: Vec<InstanceData>,
    next: Vec<InstanceData>,
    overlay: Buffer,
    overlay_count: u32,
}

impl Geometry {
    pub fn new(
        device: &Device,
        queue: &Queue,
        game: &impl Game,
        stats: &mut RenderStats,
    ) -> Result<Self> {
        let mut data = Vec::with_capacity(game.scenery().len() + 1);
        data.push(InstanceData {
            center: [0., 0., 0., 4.],
            ..InstanceData::zeroed()
        });
        data.extend(game.scenery().iter().map(box_instance));
        let mut arena = Arena::with_cube();
        let mut models = Vec::new();
        for model in game.models() {
            if models.iter().any(|m: &ModelRange| m.key == model.key) {
                return Err(format!("duplicate model key {}", model.key).into());
            }
            models.push(ModelRange {
                key: model.key,
                offset: size_of_val(arena.vertices.as_slice()) as u64,
                vertex_count: model.mesh.vertices.len(),
                revision: model.vertex_revision,
                indices: arena.append(model)?,
            });
        }
        let mut upload = |label: &str, contents: &[u8], usage| {
            stats.static_bytes += contents.len() as u64;
            device.create_buffer_init(&util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let vertices = upload(
            "mesh vertices",
            bytemuck::cast_slice(&arena.vertices),
            BufferUsages::VERTEX | BufferUsages::COPY_DST,
        );
        let indices = upload(
            "mesh triangles",
            bytemuck::cast_slice(&arena.indices),
            BufferUsages::INDEX,
        );
        let scenery = upload(
            "sky and scenery",
            bytemuck::cast_slice(&data),
            BufferUsages::VERTEX,
        );
        stats.static_uploads += 1;
        let mut parts = super::parts::Parts::default();
        parts.sync(device, queue, game.mesh_parts(), stats)?;
        Ok(Self {
            parts,
            revision: game.geometry_revision(),
            rejected_revision: None,
            vertices,
            indices,
            scenery,
            scenery_count: data.len() as u32,
            dynamic: stream(device, "instances", models.len() + game.dynamic().len()),
            models,
            deformed: Vec::new(),
            slots: DynamicSlots::default(),
            previous: Vec::new(),
            next: Vec::new(),
            overlay: stream(device, "HUD", 2048),
            overlay_count: 0,
        })
    }

    /// Return true if a caster moved, appeared or disappeared. Color changes
    /// should not invalidate the depth-only directional shadow maps.
    pub fn update(
        &mut self,
        device: &Device,
        queue: &Queue,
        game: &impl Game,
        ui: &[InstanceData],
        stats: &mut RenderStats,
    ) -> bool {
        // A topology edit is an explicit replacement of the full scene. Build
        // first so that a rejected mesh cannot leave a partially updated arena.
        let revision = game.geometry_revision();
        let mut dirty = false;
        if revision != self.revision && self.rejected_revision != Some(revision) {
            match Self::new(device, queue, game, stats) {
                Ok(replacement) => {
                    *self = replacement;
                    dirty = true;
                }
                Err(error) => {
                    self.rejected_revision = Some(revision);
                    eprintln!("Rejected geometry revision {revision}: {error}");
                }
            }
        }
        if size_of_val(ui) as u64 > self.overlay.size() {
            self.overlay = stream(device, "HUD", ui.len());
        }
        self.overlay_count = ui.len() as u32;
        if !ui.is_empty() {
            queue.write_buffer(&self.overlay, 0, bytemuck::cast_slice(ui));
        }
        if revision != self.revision {
            return false;
        }
        match self.parts.sync(device, queue, game.mesh_parts(), stats) {
            Ok(changed) => dirty |= changed,
            Err(error) => eprintln!("Rejected mesh parts: {error}"),
        }
        self.next.clear();
        let snapshot = game.models();
        for (i, range) in self.models.iter_mut().enumerate() {
            let model = snapshot
                .get(i)
                .filter(|m| m.key == range.key)
                .or_else(|| snapshot.iter().find(|m| m.key == range.key))
                .filter(|m| m.visible && m.mesh.vertices.len() == range.vertex_count);
            if let Some(m) = model
                && m.vertex_revision != range.revision
            {
                self.deformed.clear();
                self.deformed
                    .extend(m.mesh.vertices.iter().map(GeometryVertex::from));
                let bytes = bytemuck::cast_slice(&self.deformed);
                queue.write_buffer(&self.vertices, range.offset, bytes);
                stats.dynamic_uploads += 1;
                stats.dynamic_bytes += bytes.len() as u64;
                range.revision = m.vertex_revision;
                dirty = true;
            }
            self.next.push(match model {
                Some(m) => InstanceData {
                    center: m.translation.extend(-1.).to_array(),
                    size: [1.; 4],
                    color: [1.; 4],
                },
                _ => InstanceData::zeroed(),
            });
        }
        self.slots.sync(game.dynamic());
        self.next
            .extend(self.slots.items.iter().map(|item| box_instance(&item.body)));
        let stride = size_of::<InstanceData>() as u64;
        if self.next.len() as u64 * stride > self.dynamic.size() {
            self.dynamic = stream(device, "instances", self.next.len());
            self.previous.clear();
        }
        dirty |= self.next.len() != self.previous.len();
        for (i, instance) in self.next.iter().enumerate() {
            if let Some(old) = self.previous.get(i) {
                if old == instance {
                    continue;
                }
                dirty |= old.center[..3] != instance.center[..3]
                    || old.size != instance.size
                    || casts(old.center[3]) != casts(instance.center[3]);
            }
            queue.write_buffer(
                &self.dynamic,
                i as u64 * stride,
                bytemuck::bytes_of(instance),
            );
            stats.dynamic_uploads += 1;
            stats.dynamic_bytes += stride;
        }
        std::mem::swap(&mut self.previous, &mut self.next);
        dirty
    }

    pub fn draw(
        &self,
        pass: &mut RenderPass<'_>,
        include_overlay: bool,
        matrix: [f32; 16],
    ) -> super::parts::DrawStats {
        pass.set_index_buffer(self.indices.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(1, self.vertices.slice(..));
        pass.set_vertex_buffer(0, self.scenery.slice(..));
        if include_overlay {
            pass.draw_indexed(0..6, 0, 0..1);
        }
        if self.scenery_count > 1 {
            pass.draw_indexed(0..36, 0, 1..self.scenery_count);
        }
        pass.set_vertex_buffer(0, self.dynamic.slice(..));
        for (i, range) in self.models.iter().enumerate() {
            if self.previous.get(i).is_some_and(|slot| slot.size[3] != 0.) {
                let id = i as u32;
                pass.draw_indexed(range.indices.clone(), 0, id..id + 1);
            }
        }
        let first = self.models.len() as u32;
        let end = self.previous.len() as u32;
        if end > first {
            pass.draw_indexed(0..36, 0, first..end);
        }
        let stats = self.parts.draw(pass, matrix);
        if include_overlay && self.overlay_count != 0 {
            pass.set_index_buffer(self.indices.slice(..), IndexFormat::Uint32);
            pass.set_vertex_buffer(1, self.vertices.slice(..));
            pass.set_vertex_buffer(0, self.overlay.slice(..));
            pass.draw_indexed(0..6, 0, 0..self.overlay_count);
        }
        stats
    }
}

fn casts(kind: f32) -> bool {
    kind != Material::Water as u8 as f32 && kind != Material::Petal as u8 as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_keep_transform_slots_across_reorder_removal_and_recreation() {
        let mut slots = DynamicSlots::default();
        let a = DynamicObject {
            key: "a",
            revision: 0,
            body: Cuboid {
                center: Vec3::ZERO,
                size: Vec3::ONE,
                color: [90; 3],
                material: Material::Wood,
            },
        };
        let b = DynamicObject { key: "b", ..a };
        let mut moved = b;
        moved.revision = 1;
        moved.body.center = Vec3::X;
        slots.sync(&[a, b]);
        slots.sync(&[moved, a]);
        assert_eq!(slots.items, [a, moved]);
        slots.sync(&[moved]);
        assert_eq!(slots.items, [moved]);
        slots.sync(&[]);
        slots.sync(&[b]);
        assert_eq!(slots.items, [b]);
        assert!(slots.pending.is_empty());
    }

    #[test]
    fn cube_has_one_indexed_quad_per_unit_face() {
        let arena = Arena::with_cube();
        assert_eq!((arena.vertices.len(), arena.indices.len()), (24, 36));
        for face in arena.indices.as_chunks::<6>().0 {
            for index in face {
                let v = arena.vertices[*index as usize];
                let p = v.position_kind;
                let n = Vec3::from_array(v.normal);
                assert_eq!(n.dot(Vec3::new(p[0], p[1], p[2])), 0.5);
            }
        }
    }
}
