//! Independently replaceable meshes for chunked terrain and editor instances.
use crate::{Mesh, Result};
use glam::Vec3;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Debug)]
pub struct MeshPart {
    key: String,
    mesh: Arc<Mesh>,
    revision: u64,
    pub translation: Vec3,
    pub visible: bool,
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
