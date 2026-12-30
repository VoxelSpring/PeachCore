//! Fixed-step simulation and spatial math shared by headless and windowed games.
#![forbid(unsafe_code)]

pub mod character;
mod clock;
pub mod navigation;
pub mod physics;
mod spatial;

pub use clock::{Action, Button, Clock, Frame, HZ, Input, Tick};
pub use spatial::{Camera, Hit, Ray};
