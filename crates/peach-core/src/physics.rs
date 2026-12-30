//! Small fixed-step worlds of translating axis-aligned boxes. All quantities
//! use metres, seconds and kilograms. No angular motion or sleeping.

use crate::{Hit, Ray, Tick, character::Collider};
use glam::Vec3;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BodyId(u64);

#[derive(Clone, Copy, Debug)]
pub struct Body {
    position: Vec3,
    half: Vec3,
    velocity: Vec3,
    inverse_mass: f32,
    sensor: bool,
    bounce: f32,
    friction: f32,
}

impl Body {
    /// Centre position and positive half-extents, never the full dimensions.
    pub fn fixed(position: Vec3, half: Vec3) -> Self {
        assert!(half.min_element() > 0. && half.is_finite() && position.is_finite());
        Self {
            position,
            half,
            velocity: Vec3::ZERO,
            inverse_mass: 0.,
            sensor: false,
            bounce: 0.,
            friction: 0.5,
        }
    }

    pub fn dynamic(position: Vec3, half: Vec3, mass: f32) -> Self {
        assert!(mass.is_finite() && mass > 0. && mass.recip().is_finite());
        Self {
            inverse_mass: mass.recip(),
            ..Self::fixed(position, half)
        }
    }

    /// A stationary, non-blocking volume detecting dynamic bodies.
    pub fn sensor(position: Vec3, half: Vec3) -> Self {
        Self {
            sensor: true,
            ..Self::fixed(position, half)
        }
    }

    /// Pair contacts use the larger restitution and smaller sliding friction.
    pub fn with_material(mut self, bounce: f32, friction: f32) -> Self {
        assert!((0.0..=1.).contains(&bounce) && (0.0..=1.).contains(&friction));
        self.bounce = bounce;
        self.friction = friction;
        self
    }

    pub fn position(&self) -> Vec3 {
        self.position
    }

    pub fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// For character sweeps, ray queries and navigation. Omit sensor volumes.
    pub fn collider(&self) -> Option<Collider> {
        (!self.sensor).then(|| Collider::aabb(self.position - self.half, self.position + self.half))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Normal from b towards a. A pair can collide several times in one tick.
    Contact {
        a: BodyId,
        b: BodyId,
        normal: Vec3,
        impulse: f32,
    },
    Enter {
        sensor: BodyId,
        body: BodyId,
    },
    Exit {
        sensor: BodyId,
        body: BodyId,
    },
}

#[derive(Debug)]
pub struct PhysicsWorld {
    bodies: Vec<(BodyId, Body)>,
    next: u64,
    gravity: Vec3,
    inside: BTreeSet<(BodyId, BodyId)>,
    events: Vec<Event>,
    /// Ticks clipped by the impact budget. Residual displacement is discarded
    /// instead of advancing through an unresolved contact.
    pub clipped_steps: u64,
}

impl Default for PhysicsWorld {
    fn default() -> Self {
        Self {
            bodies: Vec::new(),
            next: 0,
            gravity: -Vec3::Y * 20.,
            inside: BTreeSet::new(),
            events: Vec::new(),
            clipped_steps: 0,
        }
    }
}

impl PhysicsWorld {
    pub fn set_gravity(&mut self, gravity: Vec3) {
        assert!(gravity.is_finite());
        self.gravity = gravity;
    }

    pub fn add(&mut self, body: Body) -> BodyId {
        let id = BodyId(self.next);
        self.next += 1;
        self.bodies.push((id, body));
        id
    }

    fn index(&self, id: BodyId) -> Option<usize> {
        self.bodies.binary_search_by_key(&id, |entry| entry.0).ok()
    }

    /// Despawning cancels the body's trigger subscriptions without an exit.
    pub fn remove(&mut self, id: BodyId) -> Option<Body> {
        let index = self.index(id)?;
        self.inside.retain(|&(a, b)| a != id && b != id);
        Some(self.bodies.remove(index).1)
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        Some(&self.bodies[self.index(id)?].1)
    }

    /// Current solids in insertion order. Collect these into the character's
    /// collision list once per tick and share the same list with navigation.
    pub fn colliders(&self) -> impl Iterator<Item = (BodyId, Collider)> + '_ {
        self.bodies
            .iter()
            .filter_map(|(id, body)| Some((*id, body.collider()?)))
    }

    /// The returned handle can receive an impulse from a projectile.
    pub fn raycast(&self, ray: &Ray) -> Option<(BodyId, Hit)> {
        self.colliders()
            .filter_map(|(id, bounds)| Some((id, bounds.raycast(ray)?)))
            .min_by(|(_, a), (_, b)| a.distance.total_cmp(&b.distance))
    }

    pub fn impulse(&mut self, id: BodyId, impulse: Vec3) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let body = &mut self.bodies[index].1;
        let velocity = body.velocity + impulse * body.inverse_mass;
        if body.inverse_mass == 0. || !velocity.is_finite() {
            return false;
        }
        body.velocity = velocity;
        true
    }

    /// Read after each step. A fast crossing can cause both Enter and Exit.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn step(&mut self) {
        self.events.clear();
        let mut remaining = Tick::SECONDS;
        for (_, body) in &mut self.bodies {
            if body.inverse_mass > 0. {
                body.velocity += self.gravity * remaining;
            }
        }
        // Resolve the earliest time of impact, then sweep the new velocities
        // over the remaining time. Equal times use insertion order.
        for _ in 0..(self.bodies.len() * 8).max(32) {
            let mut earliest = None;
            let mut time = remaining;
            for (i, (_, a)) in self.bodies.iter().enumerate() {
                for (j, (_, b)) in self.bodies.iter().enumerate().skip(i + 1) {
                    if a.sensor || b.sensor || a.inverse_mass + b.inverse_mass == 0. {
                        continue;
                    }
                    if let Some(hit) = impact(a, b, time)
                        && (earliest.is_none() || hit.time < time)
                    {
                        time = hit.time;
                        earliest = Some((i, j, hit));
                    }
                }
            }
            self.advance(time);
            let Some((i, j, hit)) = earliest else { return };
            remaining -= time;
            let (left, right) = self.bodies.split_at_mut(j);
            let (a, first) = &mut left[i];
            let (b, second) = &mut right[0];
            let impulse = resolve(first, second, hit);
            self.events.push(Event::Contact {
                a: *a,
                b: *b,
                normal: hit.normal,
                impulse,
            });
            if remaining <= 0. {
                return;
            }
        }
        self.clipped_steps += 1;
    }

    fn advance(&mut self, dt: f32) {
        for &(sensor, zone) in &self.bodies {
            if !zone.sensor {
                continue;
            }
            for &(body, moving) in &self.bodies {
                if moving.inverse_mass == 0. {
                    continue;
                }
                let end = moving.position + moving.velocity * dt;
                let inside = (end - zone.position)
                    .abs()
                    .cmplt(zone.half + moving.half)
                    .all();
                let crossed = || impact(&moving, &zone, dt).is_some_and(|hit| hit.time < dt);
                if (inside || crossed()) && self.inside.insert((sensor, body)) {
                    self.events.push(Event::Enter { sensor, body });
                }
                if !inside && self.inside.remove(&(sensor, body)) {
                    self.events.push(Event::Exit { sensor, body });
                }
            }
        }
        for (_, body) in &mut self.bodies {
            body.position += body.velocity * dt;
        }
    }
}

#[derive(Clone, Copy)]
struct Impact {
    time: f32,
    normal: Vec3,
    depth: f32,
}

// Slab intersection in relative coordinates. A strictly overlapping pair at
// time zero uses its minimum translation vector, including coincident centres.
fn impact(a: &Body, b: &Body, limit: f32) -> Option<Impact> {
    let p = a.position - b.position;
    let v = a.velocity - b.velocity;
    let radius = a.half + b.half;
    let overlap = radius - p.abs();
    let depth = overlap.min_element();
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    if depth > 0. {
        let i = overlap
            .to_array()
            .iter()
            .position(|&value| value == depth)?;
        return Some(Impact {
            time: 0.,
            normal: axes[i] * p[i].signum(),
            depth,
        });
    }
    let mut enter = f32::NEG_INFINITY;
    let mut leave = f32::INFINITY;
    let mut normal = Vec3::ZERO;
    for (i, axis) in axes.into_iter().enumerate() {
        if v[i] == 0. {
            if overlap[i] <= 0. {
                return None;
            }
            continue;
        }
        let t0 = (-radius[i] - p[i]) / v[i];
        let t1 = (radius[i] - p[i]) / v[i];
        let near = t0.min(t1);
        if near > enter {
            enter = near;
            normal = -axis * v[i].signum();
        }
        leave = leave.min(t0.max(t1));
    }
    (enter >= 0. && enter <= limit && enter < leave).then_some(Impact {
        time: enter,
        normal,
        depth: 0.,
    })
}

fn resolve(a: &mut Body, b: &mut Body, hit: Impact) -> f32 {
    let inv_sum = a.inverse_mass + b.inverse_mass;
    let n = hit.normal;
    let separation = n * ((hit.depth + 0.00001) / inv_sum);
    a.position += separation * a.inverse_mass;
    b.position -= separation * b.inverse_mass;
    let relative = a.velocity - b.velocity;
    let speed = -relative.dot(n);
    if speed <= 0. {
        return 0.;
    }
    let bounce = if speed < 0.5 {
        0.
    } else {
        a.bounce.max(b.bounce)
    };
    let amount = speed * (1. + bounce) / inv_sum;
    let tangent = relative + n * speed;
    let friction = (tangent / inv_sum).clamp_length_max(amount * a.friction.min(b.friction));
    let impulse = n * amount - friction;
    a.velocity += impulse * a.inverse_mass;
    b.velocity -= impulse * b.inverse_mass;
    amount
}
