//! A fixed rendering fixture keeps engine coverage independent of game samples.
use super::Recorder;
use glam::Vec3;
use peach_client::{Cuboid, DynamicObject, Game, Material, PointLight, Result};
use peach_core::{Camera, Tick};
use std::path::Path;

struct Probe {
    floor: Cuboid,
    emitter: [DynamicObject; 1],
    lights: Vec<PointLight>,
}

impl Game for Probe {
    fn scenery(&self) -> &[Cuboid] {
        std::slice::from_ref(&self.floor)
    }
    fn dynamic(&self) -> &[DynamicObject] {
        &self.emitter
    }
    fn lights(&self) -> &[PointLight] {
        &self.lights
    }
    fn tick(&mut self, _: Tick<'_>) {}
    fn reset_view(&mut self) {}
    fn camera(&self) -> Camera {
        Camera {
            eye: Vec3::new(0., 2., 4.),
            yaw: 0.,
            pitch: -0.3,
            vertical_fov: 1.06,
        }
    }
}

pub(super) fn capture(dir: &Path) -> Result<()> {
    let mut probe = Probe {
        floor: Cuboid {
            center: Vec3::new(0., -0.15, 0.),
            size: Vec3::new(8., 0.3, 8.),
            color: [110, 100, 85],
            material: Material::Wood,
        },
        emitter: [DynamicObject {
            key: "fixture/emitter",
            revision: 0,
            body: Cuboid {
                center: Vec3::new(0., 0.7, 0.),
                size: Vec3::splat(0.4),
                color: [255, 221, 151],
                material: Material::Unlit,
            },
        }],
        lights: vec![PointLight {
            key: "fixture/light",
            position: Vec3::new(0., 1., 0.3),
            radius: 3.5,
            color: [3., 1.8, 0.5],
        }],
    };
    let mut rec = Recorder::new(dir, &probe, 1280)?;
    rec.take(&probe, "engine-light-on")?;
    probe.emitter[0].body.color = [50, 45, 40];
    probe.emitter[0].revision += 1;
    probe.lights.clear();
    rec.take(&probe, "engine-light-off")?;
    rec.take(&probe, "engine-light-repeat")?;
    drop(rec);
    Recorder::new(dir, &probe, 1280)?.take(&probe, "engine-light-rebuilt")
}
