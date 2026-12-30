use crate::{Cuboid, Material, Result};
use glam::{Vec2, Vec3};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub color: [u8; 3],
    pub material: Material,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Use [Model::update_vertices] for deformation after upload. Topology is fixed.
#[derive(Clone, Debug)]
pub struct Model {
    pub key: &'static str,
    pub mesh: Mesh,
    pub translation: Vec3,
    pub visible: bool,
    pub(crate) vertex_revision: u64,
}

impl Model {
    pub fn new(key: &'static str, mesh: Mesh) -> Self {
        Self {
            key,
            mesh,
            translation: Vec3::ZERO,
            visible: true,
            vertex_revision: 0,
        }
    }

    /// Replace the vertex stream atomically, retaining the old pose on error.
    pub fn update_vertices(&mut self, vertices: Vec<Vertex>) -> Result<()> {
        if vertices.len() != self.mesh.vertices.len() {
            return Err("vertex count changed after upload".into());
        }
        if vertices == self.mesh.vertices {
            return Ok(());
        }
        let old = std::mem::replace(&mut self.mesh.vertices, vertices);
        if let Err(error) = self.mesh.validate() {
            self.mesh.vertices = old;
            return Err(error);
        }
        // Independently posed clones must never look identical to the renderer.
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.vertex_revision = NEXT.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
}

impl Mesh {
    /// Add a hard-edged face, counter-clockwise when viewed from outside.
    pub fn triangle(&mut self, points: [Vec3; 3], color: [u8; 3], material: Material) {
        self.face(&points, color, material, &[0, 1, 2]);
    }

    pub fn quad(&mut self, points: [Vec3; 4], color: [u8; 3], material: Material) {
        self.face(&points, color, material, &[0, 1, 2, 0, 2, 3]);
    }

    fn face(&mut self, points: &[Vec3], color: [u8; 3], material: Material, indices: &[u32]) {
        let base = self.vertices.len() as u32;
        let normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        let uv = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        for (&position, uv) in points.iter().zip(uv) {
            self.vertices.push(Vertex {
                position,
                normal,
                uv,
                color,
                material,
            });
        }
        self.indices.extend(indices.iter().map(|i| base + i));
    }

    /// Separate face vertices preserve the sharp normal and the UV seam at each edge.
    pub fn cuboid(&mut self, body: Cuboid) {
        let half = body.size * 0.5;
        let x = Vec3::X * half.x;
        let y = Vec3::Y * half.y;
        let z = Vec3::Z * half.z;
        for (offset, right, up) in [
            (x, -z, y),
            (-x, z, y),
            (y, x, -z),
            (-y, x, z),
            (z, x, y),
            (-z, -x, y),
        ] {
            let p = body.center + offset;
            self.quad(
                [
                    p - right - up,
                    p + right - up,
                    p + right + up,
                    p - right + up,
                ],
                body.color,
                body.material,
            );
        }
    }

    /// Local-space axis-aligned bounds, before the model's translation.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let p = self.vertices.first()?.position;
        Some(self.vertices.iter().fold((p, p), |(lo, hi), v| {
            (lo.min(v.position), hi.max(v.position))
        }))
    }

    /// Validate before staging buffers. Report the first bad source element.
    pub fn validate(&self) -> Result<()> {
        if self.indices.is_empty() || !self.indices.len().is_multiple_of(3) {
            return Err(format!(
                "expected complete triangles, got {} indices",
                self.indices.len()
            )
            .into());
        }
        for (i, vertex) in self.vertices.iter().enumerate() {
            if !vertex.position.is_finite()
                || !vertex.uv.is_finite()
                || vertex.normal.try_normalize().is_none()
            {
                return Err(format!("vertex {i} has invalid position, UV or normal").into());
            }
        }
        for (i, &index) in self.indices.iter().enumerate() {
            if index as usize >= self.vertices.len() {
                return Err(format!(
                    "index {i} references vertex {index}, only {} vertices",
                    self.vertices.len()
                )
                .into());
            }
        }
        for (i, triangle) in self.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = triangle.map(|index| self.vertices[index as usize].position);
            if (b - a).cross(c - a).try_normalize().is_none() {
                return Err(format!("triangle {i} has zero or invalid area").into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_winding_bounds_and_uv_are_local_to_the_model() {
        let mut mesh = Mesh::default();
        let center = Vec3::new(-5., 2., 1.);
        let half = Vec3::new(1., 0.25, 0.5);
        mesh.cuboid(Cuboid {
            center,
            size: half * 2.,
            color: [180, 90, 40],
            material: Material::Wood,
        });
        mesh.validate().unwrap();
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
        assert_eq!(mesh.bounds(), Some((center - half, center + half)));
        for vertex in &mesh.vertices {
            assert!((vertex.position - center).dot(vertex.normal) > 0.);
            assert_eq!(vertex.normal.length(), 1.);
            assert!(vertex.uv.cmpge(Vec2::ZERO).all() && vertex.uv.cmple(Vec2::ONE).all());
        }
    }

    #[test]
    fn corrupt_indices_and_attributes_report_the_source_location() {
        let mut mesh = Mesh::default();
        assert_eq!(mesh.bounds(), None);
        assert!(mesh.validate().is_err());
        mesh.triangle([Vec3::ZERO, Vec3::X, Vec3::Y], [128; 3], Material::Matte);
        mesh.indices[2] = 3;
        assert!(mesh.validate().unwrap_err().to_string().contains("index 2"));
        mesh.indices[2] = 1;
        assert!(
            mesh.validate()
                .unwrap_err()
                .to_string()
                .contains("triangle 0")
        );
        mesh.indices[2] = 2;
        mesh.vertices[1].uv.x = f32::NAN;
        assert!(
            mesh.validate()
                .unwrap_err()
                .to_string()
                .contains("vertex 1")
        );
    }
}
