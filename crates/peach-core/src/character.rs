//! Fixed-step movement against solid boxes and wedge-shaped ramps, in metres.
//! No game input bindings, rendering, or voxel storage are required.

use crate::{Hit, Ray, Tick};
use glam::{Vec2, Vec3};

pub const RADIUS: f32 = 0.32;
pub const HEIGHT: f32 = 1.80;
pub const EYE_HEIGHT: f32 = 1.62;
const SPEED: f32 = 4.2;
const STEP_HEIGHT: f32 = 0.35;
const SKIN: f32 = 0.002;
const SNAP: f32 = 0.06;
const EPS: f32 = 0.00001;
const WALKABLE: f32 = std::f32::consts::FRAC_1_SQRT_2 - EPS;

/// A bounded solid. For ramps, the upper face rises from min.y to max.y
/// in the indicated cardinal direction. All other faces are axis-aligned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider {
    min: Vec3,
    max: Vec3,
    uphill: Vec3,
}

impl Collider {
    /// Panics for inverted or non-finite level bounds.
    pub fn aabb(min: Vec3, max: Vec3) -> Self {
        assert!(min.is_finite() && max.is_finite() && min.cmple(max).all());
        Self {
            min,
            max,
            uphill: Vec3::ZERO,
        }
    }

    /// Requires positive dimensions and an uphill direction of ±X or ±Z.
    pub fn ramp(min: Vec3, max: Vec3, uphill: Vec3) -> Self {
        assert!(uphill.abs() == Vec3::X || uphill.abs() == Vec3::Z);
        assert!(min.cmplt(max).all());
        Self {
            uphill,
            ..Self::aabb(min, max)
        }
    }

    pub fn min(&self) -> Vec3 {
        self.min
    }

    pub fn max(&self) -> Vec3 {
        self.max
    }

    pub fn uphill(&self) -> Vec3 {
        self.uphill
    }

    /// One point on the lower lip and the outward normal of the incline.
    fn incline(&self) -> (Vec3, Vec3) {
        let extent = self.max - self.min;
        let lip = self.min - self.uphill.min(Vec3::ZERO) * extent;
        let run = self.uphill.abs().dot(extent);
        (lip, (Vec3::Y * run - self.uphill * extent.y).normalize())
    }

    /// Clip the enclosing box by the same incline used for movement.
    pub fn raycast(&self, ray: &Ray) -> Option<Hit> {
        let hit = ray.hit_box(self.min, self.max)?;
        if self.uphill == Vec3::ZERO {
            return Some(hit);
        }
        let (lip, normal) = self.incline();
        if (hit.point - lip).dot(normal) <= EPS {
            return Some(hit);
        }
        let closing = -ray.direction().dot(normal);
        if closing <= 0.0 {
            return None;
        }
        let distance = (ray.origin() - lip).dot(normal) / closing;
        let point = ray.origin() + ray.direction() * distance;
        (distance <= ray.limit()
            && point.cmpge(self.min - Vec3::splat(EPS)).all()
            && point.cmple(self.max + Vec3::splat(EPS)).all())
        .then_some(Hit {
            distance,
            point,
            normal,
        })
    }

    // Extrude the solid down by the length of the capsule's central segment.
    // Its distance to the bottom sphere centre is now the distance between
    // that segment and the original solid, including rounded corners.
    fn separation(&self, feet: Vec3) -> Vec3 {
        let center = feet + Vec3::Y * RADIUS;
        let bottom = self.min - Vec3::Y * (HEIGHT - 2.0 * RADIUS);
        let mut nearest = center.clamp(bottom, self.max);
        if self.uphill != Vec3::ZERO {
            let (lip, normal) = self.incline();
            if (nearest - lip).dot(normal) > 0.0 {
                let projected = center - normal * (center - lip).dot(normal);
                nearest = projected.clamp(self.min, self.max);
            }
        }
        center - nearest
    }

    /// Face contact alone does not block spawning or placing a new object.
    pub fn overlaps(&self, feet: Vec3) -> bool {
        self.separation(feet).length() < RADIUS - EPS
    }

    /// Conservative advancement. Each supporting plane bounds the earliest
    /// possible entry, so the sweep cannot jump through a thin solid.
    fn sweep(&self, feet: Vec3, direction: Vec3, limit: f32) -> Option<Contact> {
        let mut distance = 0.0;
        for _ in 0..24 {
            let offset = self.separation(feet + direction * distance);
            let normal = offset.try_normalize().unwrap_or(-direction);
            let closing = -direction.dot(normal);
            if closing <= EPS {
                return None;
            }
            let gap = offset.length() - RADIUS;
            if gap <= EPS {
                return Some(Contact {
                    distance,
                    normal,
                    solid: *self,
                });
            }
            distance += gap / closing;
            if distance > limit + EPS {
                return None;
            }
        }
        // Stop short if the contact is too close to tangential to resolve.
        Some(Contact {
            distance,
            normal: -direction,
            solid: *self,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    pub distance: f32,
    pub normal: Vec3,
    pub solid: Collider,
}

/// Earliest blocking contact along a finite displacement, ignoring tangencies.
/// The character must start outside the solids. Test spawning with overlaps.
pub fn sweep_capsule(feet: Vec3, delta: Vec3, solids: &[Collider]) -> Option<Contact> {
    if !feet.is_finite() || !delta.is_finite() {
        return None;
    }
    let direction = delta.try_normalize()?;
    let limit = delta.length();
    solids
        .iter()
        .filter_map(|solid| solid.sweep(feet, direction, limit))
        .min_by(|a, b| {
            a.distance
                .total_cmp(&b.distance)
                .then_with(|| a.normal.y.total_cmp(&b.normal.y))
                .then_with(|| a.normal.x.total_cmp(&b.normal.x))
                .then_with(|| a.normal.z.total_cmp(&b.normal.z))
        })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Character {
    pub feet: Vec3,
    pub velocity: Vec3,
    pub grounded: bool,
    /// Number of steps which ran out of slide iterations.
    pub blocked_steps: u64,
}

impl Character {
    pub fn new(feet: Vec3) -> Self {
        Self {
            feet,
            velocity: Vec3::ZERO,
            grounded: false,
            blocked_steps: 0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.feet + Vec3::Y * EYE_HEIGHT
    }

    /// Advance one 60 Hz tick. Movement is (right, forward) and jump_pressed
    /// is the press edge, never the held state. Yaw is in radians.
    pub fn step(&mut self, movement: Vec2, yaw: f32, jump_pressed: bool, solids: &[Collider]) {
        let dt = Tick::SECONDS;
        let support = sweep_capsule(self.feet, -Vec3::Y * SNAP, solids);
        self.grounded = self.velocity.y <= 0.0
            && support.is_some_and(|hit| {
                hit.distance <= SKIN + EPS && (hit.normal.y >= WALKABLE || self.grounded)
            });
        let (sin, cos) = yaw.sin_cos();
        let right = Vec3::new(cos, 0.0, sin);
        let wish = right * movement.x + Vec3::Y.cross(right) * movement.y;
        let horizontal = self.velocity.with_y(0.0);
        let acceleration = if !self.grounded {
            8.0
        } else if movement == Vec2::ZERO {
            36.0
        } else {
            28.0
        };
        let change = wish.clamp_length_max(1.0) * SPEED - horizontal;
        self.velocity += change.clamp_length_max(acceleration * dt);
        if self.grounded && jump_pressed {
            self.velocity.y = 7.0;
            self.grounded = false;
        }
        self.velocity.y -= 20.0 * dt;
        let mut movement = self.velocity * dt;
        if self.grounded
            && let Some(hit) = support
        {
            // Do not let gravity pull an idle player down a walkable incline.
            movement.y = 0.0;
            if hit.normal.y >= WALKABLE {
                movement.y = -movement.dot(hit.normal) / hit.normal.y;
            }
        }
        // A slow walker can stop part-way onto a confirmed tread. Keep its
        // rounded lip as support until the capsule clears it or steps away.
        let mut on_step = self.grounded
            && support.is_some_and(|hit| hit.normal.y < WALKABLE && hit.solid.uphill == Vec3::ZERO);
        for _ in 0..4 {
            let Some(hit) = sweep_capsule(self.feet, movement, solids) else {
                self.feet += movement;
                movement = Vec3::ZERO;
                break;
            };
            let travel = movement.normalize() * (hit.distance - SKIN).max(0.0);
            self.feet += travel;
            movement -= travel;
            let normal = hit.normal;
            if normal.y >= WALKABLE {
                self.velocity.y = self.velocity.y.max(0.0);
            } else if normal.y < 0.0 {
                self.velocity.y = self.velocity.y.min(0.0);
            } else {
                if self.grounded
                    && let Some(landing) = self.try_step(hit.solid, movement, solids)
                {
                    self.feet = landing;
                    movement = Vec3::ZERO;
                    on_step = true;
                    break;
                }
                // Remove uphill drive before projecting gravity. This prevents
                // climbing a steep face and still lets an airborne player slide
                // down it instead of hanging in midair.
                let wall = normal.with_y(0.0).normalize();
                movement -= wall * movement.dot(wall).min(0.0);
                self.velocity -= wall * self.velocity.dot(wall).min(0.0);
                if !self.grounded {
                    self.velocity -= normal * self.velocity.dot(normal).min(0.0);
                    self.velocity = self.velocity.with_y(0.0).clamp_length_max(SPEED)
                        + Vec3::Y * self.velocity.y;
                }
            }
            movement -= normal * movement.dot(normal).min(0.0);
        }
        if movement.length() > EPS {
            self.blocked_steps += 1;
        }
        let probe = if self.grounded { SNAP } else { SKIN + EPS };
        self.grounded = false;
        if self.velocity.y <= 0.0
            && let Some(hit) = sweep_capsule(self.feet, -Vec3::Y * probe, solids)
            && (hit.normal.y >= WALKABLE || (on_step && hit.solid.uphill == Vec3::ZERO))
        {
            self.feet.y -= hit.distance;
            self.velocity.y = 0.0;
            self.grounded = true;
        }
    }

    fn try_step(&self, ledge: Collider, remaining: Vec3, solids: &[Collider]) -> Option<Vec3> {
        let rise = ledge.max.y - self.feet.y;
        if ledge.uphill != Vec3::ZERO || !(0.0..=STEP_HEIGHT + EPS).contains(&rise) {
            return None;
        }
        let lift = Vec3::Y * (rise + SKIN);
        let forward = remaining.with_y(0.0);
        let raised = self.feet + lift;
        if sweep_capsule(self.feet, lift, solids).is_some()
            || sweep_capsule(raised, forward, solids).is_some()
        {
            return None;
        }
        // At walking speed the foot advances less than one radius per step.
        // The rounded end may first touch the lip before its centre is above
        // the tread. Require a real flat tread and headroom directly over it.
        let next = raised + forward;
        let tread = next.clamp(ledge.min, ledge.max).with_y(next.y);
        if sweep_capsule(next, tread - next, solids).is_some() {
            return None;
        }
        let floor = sweep_capsule(tread, -lift, solids)?;
        let landing = sweep_capsule(next, -lift, solids)?;
        (floor.normal.y >= WALKABLE && landing.solid == ledge && landing.normal.y > EPS)
            .then_some(next - Vec3::Y * landing.distance)
    }
}
