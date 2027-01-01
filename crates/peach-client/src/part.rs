//! Independently replaceable meshes for chunked terrain and editor instances.
use crate::{Mesh, Result};
use glam::Vec3;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// World axis used as the vertical direction of material-pack projection.
/// Geometry, collision, lighting and mesh UVs remain unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextureAxis {
    #[default]
    Y = 0,
    X = 1,
    Z = 2,
}

/// World direction of a cube's local top face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextureFace {
    #[default]
    Up,
    Down,
    Right,
    Left,
    Forward,
    Back,
}

/// One of the 24 proper cube rotations, applied only to material-pack projection.
/// The local top points along `face`; `quarter_turns` rotates around that axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureOrientation(u8);

impl TextureOrientation {
    pub const COUNT: u8 = 24;

    pub fn new(face: TextureFace, quarter_turns: u8) -> Result<Self> {
        if quarter_turns >= 4 {
            return Err("texture rotation requires 0..3 quarter turns".into());
        }
        Ok(Self(face as u8 * 4 + quarter_turns))
    }

    pub fn from_index(index: u8) -> Result<Self> {
        if index >= Self::COUNT {
            return Err("texture orientation index must be below 24".into());
        }
        Ok(Self(index))
    }

    pub fn index(self) -> u8 {
        self.0
    }

    pub fn face(self) -> TextureFace {
        [
            TextureFace::Up,
            TextureFace::Down,
            TextureFace::Right,
            TextureFace::Left,
            TextureFace::Forward,
            TextureFace::Back,
        ][(self.0 / 4) as usize]
    }

    pub fn quarter_turns(self) -> u8 {
        self.0 % 4
    }

    /// Local X, Y and Z unit axes in world coordinates; always right handed.
    pub fn axes(self) -> [Vec3; 3] {
        let (x, y, z) = match self.face() {
            TextureFace::Up => (Vec3::X, Vec3::Y, Vec3::Z),
            TextureFace::Down => (Vec3::X, Vec3::NEG_Y, Vec3::NEG_Z),
            TextureFace::Right => (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            TextureFace::Left => (Vec3::Y, Vec3::NEG_X, Vec3::Z),
            TextureFace::Forward => (Vec3::X, Vec3::Z, Vec3::NEG_Y),
            TextureFace::Back => (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        };
        match self.quarter_turns() {
            0 => [x, y, z],
            1 => [-z, y, x],
            2 => [-x, y, -z],
            _ => [z, y, -x],
        }
    }
}

#[derive(Clone, Debug)]
pub struct MeshPart {
    key: String,
    mesh: Arc<Mesh>,
    revision: u64,
    pub translation: Vec3,
    pub visible: bool,
    pub texture_axis: TextureAxis,
    /// When set, overrides `texture_axis`. Does not rotate geometry or collision.
    pub texture_orientation: Option<TextureOrientation>,
}

impl MeshPart {
    pub fn new(key: impl Into<String>, mesh: Mesh) -> Result<Self> {
        mesh.validate()?;
        let key = key.into();
        if key.is_empty() || key.len() > 128 {
            return Err("mesh part key must contain 1..128 bytes".into());
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            key,
            mesh: Arc::new(mesh),
            revision: NEXT.fetch_add(1, Ordering::Relaxed),
            translation: Vec3::ZERO,
            visible: true,
            texture_axis: TextureAxis::Y,
            texture_orientation: None,
        })
    }
    pub fn key(&self) -> &str {
        &self.key
    }
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orientations_cover_the_24_right_handed_cube_rotations() {
        let mut seen = std::collections::BTreeSet::new();
        for index in 0..TextureOrientation::COUNT {
            let rotation = TextureOrientation::from_index(index).unwrap();
            assert_eq!(
                TextureOrientation::new(rotation.face(), rotation.quarter_turns()).unwrap(),
                rotation
            );
            let [x, y, z] = rotation.axes();
            assert_eq!(x.cross(y), z);
            assert_eq!((x.length(), y.length(), z.length()), (1., 1., 1.));
            seen.insert([
                x.as_ivec3().to_array(),
                y.as_ivec3().to_array(),
                z.as_ivec3().to_array(),
            ]);
        }
        assert_eq!(seen.len(), 24);
        assert!(TextureOrientation::from_index(24).is_err());
        assert!(TextureOrientation::new(TextureFace::Up, 4).is_err());
    }
}
