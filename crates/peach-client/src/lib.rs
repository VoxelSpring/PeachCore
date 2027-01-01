//! Platform-independent scene and game contracts.
#![forbid(unsafe_code)]

use glam::Vec3;
use peach_core::{Camera, Tick};

pub mod animation;
pub mod assets;
mod frame;
mod gpu;
mod host;
mod hud;
pub mod material_pack;
mod mesh;
mod part;
mod performance;
pub mod ui;

pub use frame::FrameRate;
pub use gpu::{Offscreen, RenderStats, capture};
pub use host::run;
pub use hud::Hud;
pub use material_pack::MaterialPack;
pub use mesh::{Mesh, Model, Vertex};
pub use part::{MeshPart, TextureAxis, TextureFace, TextureOrientation};
pub use peach_audio as audio;
pub use peach_audio::Cue;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Material {
    Matte = 0,
    Water = 1,
    Unlit = 2,
    // The box shader reserves 3 and 4 for the overlay and sky.
    Wood = 5,
    Stone = 6,
    Grass = 7,
    Petal = 8,
    Brass = 9,
    Target = 10,
}

/// Static boxes use world-space meters and sRGB colors. The renderer uploads them once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cuboid {
    pub center: Vec3,
    pub size: Vec3,
    pub color: [u8; 3],
    pub material: Material,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynamicObject {
    pub key: &'static str,
    pub revision: u64,
    pub body: Cuboid,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    pub key: &'static str,
    pub position: Vec3,
    pub radius: f32,
    /// Linear RGB intensity at the center.
    pub color: [f32; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub hits: u32,
    pub shots: u32,
    pub elapsed_ticks: u64,
}

/// Presentation values only. Games own their objectives, scoring and timers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlay {
    /// Optional short names for the touch controls of the current game mode.
    pub action_labels: &'static [(peach_core::Button, &'static str)],
    pub interact: Option<&'static str>,
    pub objective: &'static str,
    pub touch_objective: Option<&'static str>,
    pub progress: Option<(u32, u32)>,
    pub ammo: Option<u8>,
    pub weapon: &'static str,
    pub reload_left: u64,
    pub reload_total: u64,
    pub hit_marker: bool,
    pub results: Option<Results>,
}

pub trait Game {
    fn scenery(&self) -> &[Cuboid];
    fn tick(&mut self, step: Tick<'_>);
    fn camera(&self) -> Camera;
    fn reset_view(&mut self);
    /// Flush application state before a platform suspension releases its display.
    /// Android may terminate a background process without running destructors.
    fn suspend(&mut self) {}
    /// A one-based inspection preset. Ignore unbound keys in other games.
    fn select_view(&mut self, _index: u8) -> bool {
        false
    }
    fn title(&self) -> &'static str {
        "PeachCore"
    }
    fn first_person(&self) -> bool {
        false
    }
    /// Release world pointer gestures while the game's own interface is open.
    /// Widgets, keyboard input and system menus remain available. Closing the
    /// interface leaves first-person capture to the next click, without firing.
    fn pointer_ui(&self) -> bool {
        false
    }
    fn models(&self) -> &[Model] {
        &[]
    }
    /// Stable keys identify independently uploaded meshes. Replacing or removing
    /// a part does not require a geometry_revision change.
    fn mesh_parts(&self) -> &[MeshPart] {
        &[]
    }
    /// Optional sRGB surface tiles. Changing a pack does not rebuild geometry.
    fn material_pack(&self) -> Option<&MaterialPack> {
        None
    }
    /// Change this when static geometry, model keys or index buffers change.
    /// Transforms, skinned vertices and dynamic objects update independently.
    fn geometry_revision(&self) -> u64 {
        0
    }
    fn widgets(&self) -> &[ui::Widget] {
        &[]
    }
    fn ui_event(&mut self, _event: ui::UiEvent) {}
    fn dynamic(&self) -> &[DynamicObject] {
        &[]
    }
    fn lights(&self) -> &[PointLight] {
        &[]
    }
    /// Simulation seconds, unchanged during pause, readback or device creation.
    fn time(&self) -> f32 {
        0.0
    }
    fn overlay(&self) -> Overlay {
        Overlay::default()
    }
    /// Only the host consumes this slice, exactly once after each executed tick.
    fn sounds(&self) -> &[Cue] {
        &[]
    }
}
