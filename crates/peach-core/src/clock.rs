use glam::Vec2;
use std::{collections::VecDeque, time::Duration};

pub const HZ: u32 = 60;
const MAX_STEPS: u128 = 4;
// Time is measured in nanoseconds multiplied by HZ. No rounded 16.67 ms period.
const STEP: u128 = 1_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Forward,
    Back,
    Left,
    Right,
    Up,
    Down,
    Primary,
    Secondary,
    Interact,
    Jump,
    Reload,
    SwitchWeapon,
    Retry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Key(Button, bool),
    /// Relative view motion in radians, consumed once.
    Look(Vec2),
    /// Analog movement persists until replaced or reset.
    Stick(Vec2),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input {
    held: u16,
    stick: Vec2,
    pub look: Vec2,
    pub edges: Vec<(Button, bool)>,
}

impl Input {
    /// A short tap still produces a press when both edges fall in one tick.
    pub fn pressed(&self, key: Button) -> bool {
        self.edges.contains(&(key, true))
    }

    pub fn held(&self, key: Button) -> bool {
        self.held & (1 << key as u8) != 0
    }

    pub fn axis(&self, positive: Button, negative: Button) -> f32 {
        f32::from(self.held(positive) as u8) - f32::from(self.held(negative) as u8)
    }

    pub fn movement(&self) -> Vec2 {
        use Button::*;
        (self.stick + Vec2::new(self.axis(Right, Left), self.axis(Forward, Back)))
            .clamp_length_max(1.0)
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Key(key, down) if self.held(key) != down => {
                self.held ^= 1 << key as u8;
                self.edges.push((key, down));
            }
            Action::Stick(value) if value.is_finite() => self.stick = value.clamp_length_max(1.0),
            Action::Look(delta) if delta.is_finite() => self.look += delta,
            _ => {}
        }
    }
}

#[derive(Debug)]
pub struct Tick<'a> {
    pub number: u64,
    pub input: &'a Input,
}

impl Tick<'_> {
    pub const SECONDS: f32 = 1.0 / HZ as f32;
}

#[derive(Debug, PartialEq)]
pub struct Frame {
    pub steps: u32,
    pub skipped: u128,
    pub alpha: f32,
}

/// Feed timestamps relative to the same monotonic origin for both input and frames.
#[derive(Default)]
pub struct Clock {
    boundary: u128,
    number: u64,
    queue: VecDeque<(u128, Action)>,
    input: Input,
}

impl Clock {
    pub fn push(&mut self, at: Duration, action: Action) {
        let time = at.as_nanos() * HZ as u128;
        // Stable order for equal timestamps, also accepts out-of-order replay records.
        let index = self.queue.partition_point(|(t, _)| *t <= time);
        self.queue.insert(index, (time, action));
    }

    /// Drop stale inputs and elapsed wall time without rewinding game time.
    pub fn reset(&mut self, now: Duration) {
        self.boundary = now.as_nanos() * HZ as u128;
        self.input = Input::default();
        self.queue.clear();
    }

    pub fn advance(&mut self, now: Duration, mut simulate: impl FnMut(Tick<'_>)) -> Frame {
        let elapsed = (now.as_nanos() * HZ as u128).saturating_sub(self.boundary);
        let due = elapsed / STEP;
        let skipped = due.saturating_sub(MAX_STEPS);
        self.boundary += skipped * STEP;
        for _ in 0..due.min(MAX_STEPS) {
            self.boundary += STEP;
            self.input.look = Vec2::ZERO;
            self.input.edges.clear();
            // Half-open intervals: an event exactly on the boundary belongs to the next tick.
            while self.queue.front().is_some_and(|(t, _)| *t < self.boundary) {
                let (_, action) = self.queue.pop_front().unwrap();
                self.input.apply(action);
            }
            simulate(Tick {
                number: self.number,
                input: &self.input,
            });
            self.number += 1;
        }
        Frame {
            steps: due.min(MAX_STEPS) as u32,
            skipped,
            alpha: ((elapsed % STEP) as f64 / STEP as f64) as f32,
        }
    }
}
