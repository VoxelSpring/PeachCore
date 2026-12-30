//! Platform-independent scene and game contracts.
#![forbid(unsafe_code)]

use glam::Vec3;
use peach_core::{Camera, Tick};

/// Static boxes use world-space meters and sRGB colors. The renderer uploads them once.
#[derive(Clone, Copy, Debug)]
pub struct Cuboid {
    pub center: Vec3,
    pub size: Vec3,
    pub color: [u8; 3],
}

pub trait Game {
    fn scenery(&self) -> &[Cuboid];
    fn tick(&mut self, step: Tick<'_>);
    fn camera(&self) -> Camera;
    fn reset_view(&mut self);
}
