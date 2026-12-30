//! Platform-independent scene and game contracts.
#![forbid(unsafe_code)]

use glam::Vec3;
use peach_core::{Camera, Tick};

mod gpu;
mod host;
mod hud;

pub use gpu::capture;
pub use host::run;
pub use hud::Hud;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug)]
pub enum Material {
    Matte,
    Water,
    Unlit,
}

/// Static boxes use world-space meters and sRGB colors. The renderer uploads them once.
#[derive(Clone, Copy, Debug)]
pub struct Cuboid {
    pub center: Vec3,
    pub size: Vec3,
    pub color: [u8; 3],
    pub material: Material,
}

pub trait Game {
    fn scenery(&self) -> &[Cuboid];
    fn tick(&mut self, step: Tick<'_>);
    fn camera(&self) -> Camera;
    fn reset_view(&mut self);
}
