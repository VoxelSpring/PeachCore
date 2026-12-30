//! Deterministic, windowless shooting rules driven by 60 Hz simulation ticks.
#![forbid(unsafe_code)]

use glam::Vec3;
use peach_core::{Hit, Ray};

mod training;
pub use training::{
    Aim, COVER, FIXED_CENTER, Phase, Score, Sound, SoundEvent, StepEvents, TARGET_HALF, Training,
    Weapon,
};

pub const MAGAZINE_CAPACITY: u8 = 30;
pub const FIRE_INTERVAL_TICKS: u64 = 6;
pub const RELOAD_TICKS: u64 = 90;
const TIE_METERS: f32 = 0.00001;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Magazine {
    rounds: u8,
    last_fired: Option<u64>,
    reload_started: Option<u64>,
}

impl Default for Magazine {
    fn default() -> Self {
        Self {
            rounds: MAGAZINE_CAPACITY,
            last_fired: None,
            reload_started: None,
        }
    }
}

impl Magazine {
    pub fn rounds(&self) -> u8 {
        self.rounds
    }

    /// Advance pending reloads even when the trigger is released.
    pub fn advance(&mut self, tick: u64) {
        if self.reload_started.is_some_and(|start| {
            tick.checked_sub(start)
                .is_some_and(|age| age >= RELOAD_TICKS)
        }) {
            self.reload_started = None;
            self.rounds = MAGAZINE_CAPACITY;
        }
    }

    /// Begin a 90-tick reload. The sample has an unlimited reserve supply.
    pub fn reload(&mut self, tick: u64) -> bool {
        self.advance(tick);
        if self.rounds == MAGAZINE_CAPACITY
            || self.reload_started.is_some()
            || self.last_fired.is_some_and(|last| tick < last)
        {
            return false;
        }
        self.reload_started = Some(tick);
        true
    }

    fn ready(&self, tick: u64) -> bool {
        self.rounds > 0
            && self.reload_started.is_none()
            && self.last_fired.is_none_or(|last| {
                tick.checked_sub(last)
                    .is_some_and(|age| age >= FIRE_INTERVAL_TICKS)
            })
    }

    pub fn try_fire(&mut self, tick: u64) -> bool {
        self.advance(tick);
        if !self.ready(tick) {
            return false;
        }
        self.rounds -= 1;
        self.last_fired = Some(tick);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxCollider {
    pub min: Vec3,
    pub max: Vec3,
}

impl BoxCollider {
    pub fn hit(&self, ray: &Ray) -> Option<Hit> {
        ray.hit_box(self.min, self.max)
    }
}

/// Fixed target centered on the forward axis with its front face at z = -12 m.
pub fn target_hit(ray: &Ray) -> Option<Hit> {
    Target::default().hit(ray, 0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub center: Vec3,
    pub half_extent: Vec3,
    /// Side-to-side displacement from the center, in meters.
    pub travel: f32,
    /// Full triangle-wave period in simulation ticks. Zero keeps the target still.
    pub period: u64,
}

impl Default for Target {
    fn default() -> Self {
        Self {
            center: Vec3::new(0.0, 0.0, -12.125),
            half_extent: Vec3::new(0.75, 0.75, 0.125),
            travel: 0.0,
            period: 0,
        }
    }
}

impl Target {
    pub fn center_at(&self, tick: u64) -> Vec3 {
        let offset = if self.period == 0 {
            0.0
        } else {
            let phase = (tick % self.period) as f32 / self.period as f32;
            (1.0 - (phase * 4.0 - 2.0).abs()) * self.travel
        };
        self.center + Vec3::X * offset
    }

    pub fn hit(&self, ray: &Ray, tick: u64) -> Option<Hit> {
        let center = self.center_at(tick);
        ray.hit_box(center - self.half_extent, center + self.half_extent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Wall(usize),
    Target(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub surface: Surface,
    pub hit: Hit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub tick: u64,
    pub impact: Option<Impact>,
}

// Use the true minimum to form the tie group, so a chain of near-equal
// distances cannot move the cutoff. Scene indices are stable proxy IDs.
fn closest(hits: impl Iterator<Item = Impact> + Clone) -> Option<Impact> {
    let distance = hits.clone().map(|i| i.hit.distance).reduce(f32::min)?;
    hits.filter(|i| i.hit.distance <= distance + TIE_METERS)
        .min_by_key(|i| match i.surface {
            Surface::Wall(id) => (0, id),
            Surface::Target(id) => (1, id),
        })
}

#[derive(Clone, Debug)]
pub struct Range {
    pub magazine: Magazine,
    pub walls: Vec<BoxCollider>,
    pub targets: Vec<Target>,
}

impl Default for Range {
    fn default() -> Self {
        Self {
            magazine: Magazine::default(),
            walls: vec![BoxCollider {
                min: Vec3::new(-2.0, -2.0, -4.25),
                max: Vec3::new(2.0, 2.0, -4.0),
            }],
            targets: vec![Target::default()],
        }
    }
}

impl Range {
    /// Walls win ties, so a target sharing a wall face remains occluded.
    pub fn trace(&self, ray: &Ray, tick: u64) -> Option<Impact> {
        let walls = self.walls.iter().enumerate().filter_map(|(id, wall)| {
            Some(Impact {
                surface: Surface::Wall(id),
                hit: wall.hit(ray)?,
            })
        });
        let targets = self.targets.iter().enumerate().filter_map(|(id, target)| {
            Some(Impact {
                surface: Surface::Target(id),
                hit: target.hit(ray, tick)?,
            })
        });
        closest(walls.chain(targets))
    }

    /// Call once per simulation tick. Reload takes priority over the trigger.
    pub fn step(&mut self, tick: u64, ray: &Ray, trigger: bool, reload: bool) -> Option<Shot> {
        self.magazine.advance(tick);
        if reload {
            self.magazine.reload(tick);
        }
        (trigger && self.magazine.try_fire(tick)).then(|| Shot {
            tick,
            impact: self.trace(ray, tick),
        })
    }
}
