//! Watergate calibration. The window and deterministic replay use this same game.
#![forbid(unsafe_code)]

mod feedback;
mod hall;

use feedback::Feedback;
use glam::{Vec2, Vec3};
use peach_client::{Cuboid, Cue, DynamicObject, Game, Model, Overlay, PointLight, Results};
use peach_core::{Action, Button, Camera, Tick, character::Character};
use range_rules::{Phase, RELOAD_TICKS, Sound, StepEvents, Training, Weapon};

const FOV: f32 = 1.06;

pub struct RangeGame {
    models: Vec<Model>,
    player: Character,
    camera: Camera,
    training: Training,
    events: StepEvents,
    sounds: Vec<Cue>,
    feedback: Feedback,
    tick: u64,
}

impl Default for RangeGame {
    fn default() -> Self {
        let (models, solids) = hall::build();
        let player = Character::new(Vec3::ZERO);
        let training = Training::new(solids);
        let mut feedback = Feedback::default();
        feedback.update(0, training.target_center(), None);
        Self {
            models,
            player,
            camera: Camera {
                eye: player.eye(),
                yaw: 0.,
                pitch: 0.,
                vertical_fov: FOV,
            },
            training,
            events: StepEvents::default(),
            sounds: Vec::new(),
            feedback,
            tick: 0,
        }
    }
}

impl RangeGame {
    pub fn training(&self) -> &Training {
        &self.training
    }

    pub fn character(&self) -> &Character {
        &self.player
    }

    /// Inspect once after each simulation step, including catch-up steps.
    pub fn events(&self) -> &StepEvents {
        &self.events
    }
}

impl Game for RangeGame {
    fn title(&self) -> &'static str {
        "PeachCore · 试射场 · 水闸校准"
    }

    fn first_person(&self) -> bool {
        true
    }

    fn scenery(&self) -> &[Cuboid] {
        &[]
    }

    fn models(&self) -> &[Model] {
        &self.models
    }

    fn dynamic(&self) -> &[DynamicObject] {
        &self.feedback.objects
    }

    fn lights(&self) -> &[PointLight] {
        &hall::LIGHTS
    }

    fn sounds(&self) -> &[Cue] {
        &self.sounds
    }

    fn camera(&self) -> Camera {
        self.camera
    }

    fn reset_view(&mut self) {
        self.camera.yaw = 0.;
        self.camera.pitch = 0.;
        self.camera.vertical_fov = FOV;
    }

    fn time(&self) -> f32 {
        self.tick as f32 * Tick::SECONDS
    }

    fn tick(&mut self, step: Tick<'_>) {
        self.tick = step.number;
        let input = step.input;
        if self.training.phase() != Phase::Finished {
            let camera = &mut self.camera;
            camera.yaw += input.look.x;
            camera.pitch = (camera.pitch - input.look.y).clamp(-1.5, 1.5);
            camera.vertical_fov = if input.held(Button::Secondary) {
                0.62
            } else {
                FOV
            };
            self.player.step(
                input.movement(),
                camera.yaw,
                input.pressed(Button::Jump),
                self.training.solids(),
            );
            camera.eye = self.player.eye();
        }
        self.events = self.training.step(step.number, self.camera, input);
        self.sounds.clear();
        self.sounds
            .extend(self.events.sounds.iter().map(|event| match event.kind {
                Sound::Fire(Weapon::Auto) => Cue::Fire,
                Sound::Fire(Weapon::Burst) => Cue::Burst,
                Sound::Wall(0) => Cue::Wood,
                Sound::Wall(_) | Sound::Target => Cue::Metal,
                Sound::Reload => Cue::Reload,
                Sound::Loaded => Cue::Loaded,
                Sound::Switch(_) => Cue::Switch,
                Sound::Finish => Cue::Finish,
            }));
        if self.events.retried {
            self.player = Character::new(Vec3::ZERO);
            self.camera.eye = self.player.eye();
            self.reset_view();
            self.feedback = Feedback::default();
        }
        self.feedback.update(
            step.number,
            self.training.target_center(),
            self.events.shot.and_then(|shot| shot.impact),
        );
    }

    fn overlay(&self) -> Overlay {
        let score = self.training.score();
        let phase = self.training.phase();
        Overlay {
            objective: match phase {
                Phase::Fixed => "绕过掩体 命中固定靶",
                Phase::AwaitReload => "换弹 启动轨道",
                Phase::Moving => "命中移动靶",
                Phase::Finished => "训练完成",
            },
            progress: (phase == Phase::Moving).then_some((score.hits.saturating_sub(1), 3)),
            weapon: match self.training.weapon() {
                Weapon::Auto => "自动",
                Weapon::Burst => "三连发",
            },
            ammo: Some(self.training.rounds()),
            reload_left: self.training.reload_left(),
            reload_total: RELOAD_TICKS,
            hit_marker: self.feedback.hit_marker(self.tick),
            results: (phase == Phase::Finished).then_some(Results {
                hits: score.hits,
                shots: score.shots,
                elapsed_ticks: score.elapsed_ticks,
            }),
            ..Overlay::default()
        }
    }
}

/// Five-shot acceptance route from spawn. Feed these actions into the clock at
/// the start of each tick. The player strafes, brakes and aims using only the
/// previous snapshot, with no teleporting or privileged changes to the rules.
pub fn calibration(tick: u64, game: &RangeGame) -> Vec<Action> {
    let mut actions = Vec::new();
    if (59..=193).contains(&tick)
        && let Some(target) = game.training.target_center()
    {
        let camera = game.camera;
        let delta = target - camera.eye;
        let yaw = delta.x.atan2(-delta.z);
        let pitch = delta.y.atan2(delta.x.hypot(delta.z));
        actions.push(Action::Look(Vec2::new(
            yaw - camera.yaw,
            camera.pitch - pitch,
        )));
    }
    match tick {
        1 => actions.push(Action::Key(Button::Right, true)),
        59 => actions.push(Action::Key(Button::Right, false)),
        61 => actions.push(Action::Key(Button::Reload, true)),
        62 => actions.push(Action::Key(Button::Reload, false)),
        _ => {}
    }
    match tick {
        0 | 60 | 181 | 187 | 193 => actions.push(Action::Key(Button::Primary, true)),
        1 | 61 | 182 | 188 | 194 => actions.push(Action::Key(Button::Primary, false)),
        _ => {}
    }
    actions
}
