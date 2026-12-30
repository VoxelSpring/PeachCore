use crate::{
    BoxCollider, Impact, Magazine, RELOAD_TICKS, Shot, Surface, TIE_METERS, Target, closest,
};
use glam::Vec3;
use peach_core::{Button, Camera, Input, Ray, character::Collider};

pub const COVER: BoxCollider = BoxCollider {
    min: Vec3::new(-2., 0., -4.25),
    max: Vec3::new(2., 3.62, -4.),
};
pub const FIXED_CENTER: Vec3 = Vec3::new(0., 1.62, -12.125);
pub const TARGET_HALF: Vec3 = Vec3::new(0.75, 0.75, 0.125);
const TRACK: Target = Target {
    center: FIXED_CENTER,
    half_extent: TARGET_HALF,
    travel: 3.,
    period: 120,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Fixed,
    AwaitReload,
    Moving,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    Auto,
    Burst,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub hits: u32,
    pub shots: u32,
    pub elapsed_ticks: u64,
}

impl Score {
    /// Rounded to whole percent. Zero shots has no accuracy yet.
    pub fn accuracy_percent(&self) -> Option<u32> {
        let shots = u64::from(self.shots);
        let rounded = (100 * u64::from(self.hits) + shots / 2).checked_div(shots)?;
        Some(rounded as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Fire(Weapon),
    Wall(usize),
    Target,
    Reload,
    Loaded,
    Switch(Weapon),
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundEvent {
    pub tick: u64,
    pub ordinal: u8,
    pub kind: Sound,
}

/// Consume once at simulation time, including each tick of a catch-up frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepEvents {
    pub shot: Option<Shot>,
    pub sounds: Vec<SoundEvent>,
    pub retried: bool,
}

impl StepEvents {
    fn emit(&mut self, tick: u64, kind: Sound) {
        self.sounds.push(SoundEvent {
            tick,
            ordinal: self.sounds.len() as u8,
            kind,
        });
    }
}

/// Both distances are measured from the eye, including a muzzle obstruction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    pub muzzle: Vec3,
    pub crosshair: Option<Impact>,
    pub impact: Option<Impact>,
}

/// A training round. The caller supplies the simulation camera after movement.
/// Pausing simply stops stepping this instance, without advancing tick numbers.
#[derive(Clone, Debug)]
pub struct Training {
    solids: Vec<Collider>,
    phase: Phase,
    target: Option<Vec3>,
    track_start: Option<u64>,
    last_tick: Option<u64>,
    first_shot: Option<u64>,
    score: Score,
    magazine: Magazine,
    weapon: Weapon,
    burst_left: u8,
    automatic: bool,
}

impl Default for Training {
    fn default() -> Self {
        Self::new(vec![Collider::aabb(COVER.min, COVER.max)])
    }
}

impl Training {
    /// Use the same ordered room proxies for movement, aiming and shots.
    pub fn new(solids: Vec<Collider>) -> Self {
        Self {
            solids,
            phase: Phase::Fixed,
            target: Some(FIXED_CENTER),
            track_start: None,
            last_tick: None,
            first_shot: None,
            score: Score::default(),
            magazine: Magazine::default(),
            weapon: Weapon::Auto,
            burst_left: 0,
            automatic: false,
        }
    }

    pub fn solids(&self) -> &[Collider] {
        &self.solids
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn target_center(&self) -> Option<Vec3> {
        self.target
    }

    pub fn weapon(&self) -> Weapon {
        self.weapon
    }

    pub fn rounds(&self) -> u8 {
        self.magazine.rounds()
    }

    pub fn reload_left(&self) -> u64 {
        match (self.magazine.reload_started, self.last_tick) {
            (Some(start), Some(now)) => RELOAD_TICKS.saturating_sub(now - start),
            _ => 0,
        }
    }

    pub fn score(&self) -> Score {
        self.score
    }

    fn trace(&self, ray: &Ray) -> Option<Impact> {
        let walls = self.solids.iter().enumerate().filter_map(|(id, wall)| {
            Some(Impact {
                surface: Surface::Wall(id),
                hit: wall.raycast(ray)?,
            })
        });
        let target = self.target.and_then(|center| {
            Some(Impact {
                surface: Surface::Target(0),
                hit: ray.hit_box(center - TARGET_HALF, center + TARGET_HALF)?,
            })
        });
        closest(walls.chain(target))
    }

    /// Resolve the crosshair, the eye-to-muzzle segment, then the barrel ray.
    /// A valid miss returns Some(Aim { impact: None, .. }); invalid poses fail.
    pub fn aim(&self, camera: Camera) -> Option<Aim> {
        let eye = camera.eye;
        let sight = Ray::new(eye, camera.direction(), 100.)?;
        let forward = sight.direction();
        let right = Vec3::new(camera.yaw.cos(), 0., camera.yaw.sin());
        let offset = right * 0.18 - right.cross(forward) * 0.16 + forward * 0.36;
        let muzzle = eye + offset;
        let crosshair = self.trace(&sight);
        let point = crosshair.map_or(eye + forward * sight.limit(), |i| i.hit.point);
        let guard = Ray::new(eye, offset, offset.length())?;
        let impact = self.trace(&guard).or_else(|| {
            let path = point - muzzle;
            // Preserve the full tie group even if the exact end point rounds
            // past the last slab. Keep a missed sight ray strictly bounded.
            let extra = if crosshair.is_some() { TIE_METERS } else { 0. };
            Ray::new(muzzle, path, path.length() + extra)
                .and_then(|ray| self.trace(&ray))
                .or(crosshair)
                .map(|mut impact| {
                    impact.hit.distance = eye.distance(impact.hit.point);
                    impact
                })
        });
        Some(Aim {
            muzzle,
            crosshair,
            impact,
        })
    }

    fn advance(&mut self, tick: u64, events: &mut StepEvents) {
        let loading = self.magazine.reload_started.is_some();
        self.magazine.advance(tick);
        if loading && self.magazine.reload_started.is_none() {
            events.emit(tick, Sound::Loaded);
            // A fixed hit requires a shot, so any earlier reload necessarily
            // finished before the AwaitReload phase began.
            if self.phase == Phase::AwaitReload {
                self.phase = Phase::Moving;
                self.track_start = Some(tick);
            }
        }
        if let Some(start) = self.track_start {
            self.target = Some(TRACK.center_at(tick - start));
        } else if self.phase == Phase::AwaitReload {
            self.target = None;
        }
        if let Some(first) = self.first_shot {
            self.score.elapsed_ticks = (tick - first).saturating_add(1);
        }
    }

    fn trigger(&mut self, tick: u64, input: &Input, events: &mut StepEvents) -> bool {
        if input.pressed(Button::SwitchWeapon) {
            // Switching cancels a pending burst but never resets the magazine,
            // reload or cooldown. A held trigger cannot start the new weapon.
            self.weapon = match self.weapon {
                Weapon::Auto => Weapon::Burst,
                Weapon::Burst => Weapon::Auto,
            };
            self.burst_left = 0;
            self.automatic = false;
            events.emit(tick, Sound::Switch(self.weapon));
        }
        if input.pressed(Button::Reload) && self.magazine.reload(tick) {
            self.burst_left = 0;
            events.emit(tick, Sound::Reload);
        }
        let pressed = input.pressed(Button::Primary) && !input.held(Button::Retry);
        match self.weapon {
            Weapon::Auto => {
                self.automatic = pressed || (self.automatic && input.held(Button::Primary));
                self.automatic
            }
            Weapon::Burst => {
                if pressed && self.burst_left == 0 && self.magazine.ready(tick) {
                    self.burst_left = self.rounds().min(3);
                }
                self.burst_left > 0
            }
        }
    }

    /// One call per fixed step. Repeated or stale tick numbers cannot replay
    /// feedback. The same instance keeps monotonically increasing ticks on retry.
    pub fn step(&mut self, tick: u64, camera: Camera, input: &Input) -> StepEvents {
        let mut events = StepEvents::default();
        if self.last_tick.is_some_and(|last| tick <= last) {
            return events;
        }
        self.last_tick = Some(tick);
        if self.phase == Phase::Finished {
            if input.pressed(Button::Retry) {
                *self = Self::new(std::mem::take(&mut self.solids));
                self.last_tick = Some(tick);
                events.retried = true;
            }
            return events;
        }
        self.advance(tick, &mut events);
        if !self.trigger(tick, input, &mut events) || !self.magazine.ready(tick) {
            return events;
        }
        let Some(aim) = self.aim(camera) else {
            self.burst_left = 0;
            return events;
        };
        if !self.magazine.try_fire(tick) {
            return events;
        }
        self.burst_left = self.burst_left.saturating_sub(1);
        if self.first_shot.is_none() {
            self.first_shot = Some(tick);
            self.score.elapsed_ticks = 1;
        }
        self.score.shots = self.score.shots.saturating_add(1);
        events.shot = Some(Shot {
            tick,
            impact: aim.impact,
        });
        events.emit(tick, Sound::Fire(self.weapon));
        if let Some(impact) = aim.impact {
            match impact.surface {
                Surface::Wall(id) => events.emit(tick, Sound::Wall(id)),
                Surface::Target(_) => {
                    events.emit(tick, Sound::Target);
                    self.score.hits += 1;
                    if self.phase == Phase::Fixed {
                        self.phase = Phase::AwaitReload;
                    } else if self.score.hits == 4 {
                        self.phase = Phase::Finished;
                        events.emit(tick, Sound::Finish);
                    }
                }
            }
        }
        events
    }
}
