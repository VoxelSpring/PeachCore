//! Portable static geometry and point lights embedded in scene documents.
use crate::scene::{MAX_HEIGHT, MAX_OBJECT_BYTES, PALETTE, Scene};
use glam::{Quat, Vec3};
use peach_client::{Mesh, MeshPart, PointLight, Result};
use peach_core::character::Collider;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SceneModel {
    pub id: String,
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub position: [f32; 3],
    pub yaw: f32,
    pub scale: f32,
    pub color: [u8; 3],
    pub material: u16,
    pub solid: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SceneLight {
    pub id: String,
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
}

fn id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

pub struct Objects {
    pub parts: Vec<MeshPart>,
    pub colliders: Vec<Collider>,
    pub lights: Vec<PointLight>,
}

impl Scene {
    pub fn objects(&self) -> Result<Objects> {
        if self.models.len() > 64 || self.lights.len() > 4 {
            return Err("scene supports at most 64 models and 4 point lights".into());
        }
        if serde_json::to_vec(&(&self.models, &self.lights))?.len() > MAX_OBJECT_BYTES {
            return Err("scene models and lights exceed 8 MiB".into());
        }
        let mut ids = HashSet::new();
        let mut result = Objects {
            parts: Vec::new(),
            colliders: Vec::new(),
            lights: Vec::new(),
        };
        let in_bounds = |p: Vec3| {
            p.is_finite()
                && p.cmpge(Vec3::splat(-0.0001)).all()
                && p.cmple(
                    Vec3::new(
                        self.size[0] as f32,
                        MAX_HEIGHT as f32,
                        self.size[1] as f32,
                    ) + Vec3::splat(0.0001),
                )
                .all()
        };
        for model in &self.models {
            if !id(&model.id)
                || !ids.insert(model.id.as_str())
                || !(1..=6).contains(&model.material)
                || !model.yaw.is_finite()
                || model.yaw.abs() > std::f32::consts::TAU
                || !(0.01..=64.).contains(&model.scale)
                || !in_bounds(Vec3::from_array(model.position))
                || !(3..=16_384).contains(&model.vertices.len())
                || !(1..=32_768).contains(&model.triangles.len())
            {
                return Err(format!("invalid scene model {}", model.id).into());
            }
            let rotation = Quat::from_rotation_y(model.yaw);
            let mut points = Vec::new();
            for &vertex in &model.vertices {
                let v = Vec3::from_array(vertex);
                let p = rotation * (v * model.scale) + Vec3::from_array(model.position);
                if !v.is_finite() || v.abs().max_element() > 1024. || !in_bounds(p) {
                    return Err(format!("model {} is outside scene bounds", model.id).into());
                }
                points.push(p);
            }
            let mut mesh = Mesh::default();
            for triangle in &model.triangles {
                let mut positions = [Vec3::ZERO; 3];
                for (i, &index) in triangle.iter().enumerate() {
                    positions[i] = *points
                        .get(index as usize)
                        .ok_or("model triangle index out of bounds")?;
                }
                mesh.triangle(
                    positions,
                    model.color,
                    PALETTE[model.material as usize - 1].2,
                );
            }
            if model.solid {
                let (min, max) = mesh.bounds().ok_or("empty model")?;
                if (max - min).min_element() < 0.001 {
                    return Err("solid model must have volume".into());
                }
                let collider = Collider::aabb(min, max);
                if collider.overlaps(self.start()) {
                    return Err("solid model overlaps spawn".into());
                }
                result.colliders.push(collider);
            }
            result
                .parts
                .push(MeshPart::new(format!("model/{}", model.id), mesh)?);
        }
        ids.clear();
        const KEYS: [&str; 4] = [
            "scene/light/0",
            "scene/light/1",
            "scene/light/2",
            "scene/light/3",
        ];
        for (i, light) in self.lights.iter().enumerate() {
            if !id(&light.id)
                || !ids.insert(light.id.as_str())
                || !in_bounds(Vec3::from_array(light.position))
                || !light.color.iter().all(|c| (0.0..=1.).contains(c))
                || !(0.0..=8.).contains(&light.intensity)
                || !(0.1..=64.).contains(&light.radius)
            {
                return Err(format!("invalid point light {}", light.id).into());
            }
            result.lights.push(PointLight {
                key: KEYS[i],
                position: Vec3::from_array(light.position),
                radius: light.radius,
                color: light.color.map(|c| c * light.intensity),
            });
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_objects_validate_transform_collide_and_roundtrip() {
        let mut scene: Scene =
            serde_json::from_str(include_str!("../../objects-demo.json")).unwrap();
        let objects = scene.objects().unwrap();
        assert_eq!(
            (
                objects.parts.len(),
                objects.lights.len(),
                objects.colliders.len()
            ),
            (1, 1, 1)
        );
        assert!(objects.colliders[0].overlaps(Vec3::new(8.5, 0., 4.)));
        assert!((objects.lights[0].color[1] - 1.95).abs() < 0.00001);
        let encoded = serde_json::to_value(&scene).unwrap();
        let decoded: Scene = serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), encoded);
        scene.models[0].triangles[0][0] = 999999;
        assert!(scene.objects().is_err());
    }
}
