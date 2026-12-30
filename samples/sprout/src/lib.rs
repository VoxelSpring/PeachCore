use glam::Vec3;
use peach_client::{Cuboid, Game};
use peach_core::{Button, Camera, Tick};
mod landscape;

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    if let Err(error) = peach_client::run(Valley::default(), app) {
        eprintln!("PeachCore startup failed: {error}");
    }
}

const START: Camera = Camera {
    eye: Vec3::new(0., 3.4, 9.),
    yaw: 0.,
    pitch: -0.12,
    vertical_fov: 1.06,
};

pub struct Valley {
    camera: Camera,
    scenery: Vec<Cuboid>,
}

impl Default for Valley {
    fn default() -> Self {
        Self {
            camera: START,
            scenery: landscape::build(),
        }
    }
}

impl Game for Valley {
    fn scenery(&self) -> &[Cuboid] {
        &self.scenery
    }
    fn camera(&self) -> Camera {
        self.camera
    }
    fn reset_view(&mut self) {
        self.camera = START;
    }
    fn tick(&mut self, step: Tick<'_>) {
        let input = step.input;
        let c = &mut self.camera;
        c.yaw += input.look.x;
        c.pitch = (c.pitch - input.look.y).clamp(-1.5, 1.5);
        let right = Vec3::new(c.yaw.cos(), 0., c.yaw.sin());
        let movement = input.movement();
        let direction = right * movement.x
            + c.direction() * movement.y
            + Vec3::Y * input.axis(Button::Up, Button::Down);
        c.eye += direction.clamp_length_max(1.0) * Tick::SECONDS * 6.0;
        c.eye = c
            .eye
            .clamp(Vec3::new(-22., 0.8, -38.), Vec3::new(22., 24., 16.));
    }
}
