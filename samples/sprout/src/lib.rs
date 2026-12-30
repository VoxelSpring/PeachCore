use glam::Vec3;
use peach_client::{Cuboid, Cue, DynamicObject, Game, Model, Overlay, PointLight};
use peach_core::{Button, Camera, HZ, Tick};

pub mod content;
mod lamp;
mod landscape;

pub use lamp::LampState;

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

/// Reproducible viewpoints from docs/rendering.md. The eye is not a spawn point.
pub fn preset(id: char) -> Option<Camera> {
    let (eye, target) = match id {
        'A' => return Some(START),
        'B' => (Vec3::new(-3.87, 2.64, -1.64), Vec3::new(-3.87, 2.64, -4.14)),
        'C' => (Vec3::new(0., 0.65, 1.5), Vec3::new(0., 0.55, -5.3)),
        'D' => (Vec3::new(-1.55, 3.62, -5.5), Vec3::new(1., 1.6, -5.5)),
        _ => return None,
    };
    let delta = target - eye;
    Some(Camera {
        eye,
        yaw: delta.x.atan2(-delta.z),
        pitch: delta.y.atan2(delta.x.hypot(delta.z)),
        ..START
    })
}

pub struct Valley {
    camera: Camera,
    scene: landscape::Landscape,
    lamp: LampState,
    wick: DynamicObject,
    lights: Vec<PointLight>,
    sounds: &'static [Cue],
    elapsed_ticks: u64,
    frozen: bool,
}

impl Default for Valley {
    fn default() -> Self {
        Self::from_scene(landscape::build())
    }
}

impl Valley {
    /// Validate every source before publishing a replacement scene.
    pub fn from_directory(root: &std::path::Path) -> Result<Self, String> {
        Ok(Self::from_scene(landscape::build_with(
            content::from_directory(root)?,
        )))
    }

    fn from_scene(scene: landscape::Landscape) -> Self {
        let lamp = LampState::new();
        let mut game = Self {
            camera: START,
            wick: lamp.instance(scene.wick),
            lamp,
            scene,
            lights: Vec::with_capacity(4),
            sounds: &[],
            elapsed_ticks: 0,
            frozen: false,
        };
        game.set_view(START);
        game
    }

    pub fn lamp(&self) -> LampState {
        self.lamp
    }

    /// Camera cuts have no history. Updating the view never replays an event.
    pub fn set_view(&mut self, camera: Camera) {
        self.camera = camera;
        self.sounds = &[];
        self.lights.clear();
        self.lamp.aim(camera, self.scene.wick, &self.scene.blockers);
        self.update_lights();
    }

    /// For matched captures, freeze only the environment while actions still run.
    pub fn freeze_time(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    fn update_lights(&mut self) {
        lamp::select_lights(
            self.camera.eye,
            self.lamp,
            &mut self.scene.lights,
            &mut self.lights,
        );
    }
}

impl Game for Valley {
    fn title(&self) -> &'static str {
        "PeachCore · 桃溪"
    }
    fn scenery(&self) -> &[Cuboid] {
        &self.scene.scenery
    }
    fn models(&self) -> &[Model] {
        &self.scene.models
    }
    fn dynamic(&self) -> &[DynamicObject] {
        std::slice::from_ref(&self.wick)
    }
    fn lights(&self) -> &[PointLight] {
        &self.lights
    }
    fn sounds(&self) -> &[Cue] {
        self.sounds
    }
    fn time(&self) -> f32 {
        self.elapsed_ticks as f32 / HZ as f32
    }
    fn overlay(&self) -> Overlay {
        Overlay {
            interact: self
                .lamp
                .hit_m
                .map(|_| if self.lamp.lit { "熄灭" } else { "点亮" }),
            ..Overlay::default()
        }
    }
    fn camera(&self) -> Camera {
        self.camera
    }
    fn reset_view(&mut self) {
        self.set_view(START);
    }
    fn select_view(&mut self, index: u8) -> bool {
        let Some(camera) = index
            .checked_sub(1)
            .and_then(|i| ['A', 'B', 'C', 'D'].get(usize::from(i)).copied())
            .and_then(preset)
        else {
            return false;
        };
        self.set_view(camera);
        true
    }
    fn tick(&mut self, step: Tick<'_>) {
        if !self.frozen {
            self.elapsed_ticks += 1;
        }
        self.sounds = &[];
        let input = step.input;
        let previous = self.camera;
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
            .clamp(Vec3::new(-22., 0.65, -38.), Vec3::new(22., 24., 16.));

        let moved = previous != *c;
        if moved {
            self.lamp.aim(*c, self.scene.wick, &self.scene.blockers);
        }
        let changed = self
            .lamp
            .interact(step.number, input.pressed(Button::Interact));
        if changed {
            self.wick = self.lamp.instance(self.scene.wick);
            self.sounds = if self.lamp.lit {
                &[Cue::On]
            } else {
                &[Cue::Off]
            };
        }
        if moved || changed {
            self.update_lights();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peach_core::Input;

    #[test]
    fn opaque_panel_hides_prompt_and_blocks_interaction_even_at_equal_distance() {
        let mut game = Valley::default();
        let view = preset('B').unwrap();
        let mut input = Input::default();
        input.edges.push((Button::Interact, true));
        for (number, offset) in [(0, 1.), (1, 0.)] {
            let mut panel = game.scene.wick;
            panel.center.z += offset;
            panel.material = peach_client::Material::Wood;
            game.scene.blockers.push(panel);
            game.set_view(view);
            assert_eq!(game.overlay().interact, None);
            game.tick(Tick {
                number,
                input: &input,
            });
            assert!((game.lamp().blocked_m.unwrap() - (2.33 - offset)).abs() < 1e-5);
            assert!(game.lamp().lit && game.sounds().is_empty());
            assert_eq!(game.dynamic()[0].revision, 0);
            game.scene.blockers.pop();
        }
        assert_eq!(game.lamp().command_count, 2);
        game.scene.blockers.reverse();
        game.set_view(view);
        assert_eq!(game.overlay().interact, Some("熄灭"));
    }
}
