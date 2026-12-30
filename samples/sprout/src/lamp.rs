use glam::Vec3;
use peach_client::{Cuboid, DynamicObject, Material, PointLight};
use peach_core::{Camera, Ray};

const WEST: &str = "taoxi/lamp/west";
const REACH: f32 = 3.;
const TIE: f32 = 1e-5;

/// Diagnostics for the latest simulation step, also used to derive the prompt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampState {
    pub key: &'static str,
    pub lit: bool,
    /// Only set when the crosshair can actually operate the lamp.
    pub hit_m: Option<f32>,
    pub blocked_m: Option<f32>,
    pub action_received: bool,
    pub command_count: u64,
    pub toggle_count: u64,
    pub last_toggle_tick: Option<u64>,
}

impl LampState {
    pub(super) fn new() -> Self {
        Self {
            key: WEST,
            lit: true,
            hit_m: None,
            blocked_m: None,
            action_received: false,
            command_count: 0,
            toggle_count: 0,
            last_toggle_tick: None,
        }
    }

    pub(super) fn aim(&mut self, camera: Camera, wick: Cuboid, blockers: &[Cuboid]) {
        self.hit_m = None;
        self.blocked_m = None;
        let Some(ray) = Ray::new(camera.eye, camera.direction(), REACH + TIE) else {
            return;
        };
        let distance = |body: &Cuboid| {
            let half = body.size * 0.5;
            ray.hit_box(body.center - half, body.center + half)
                .map(|hit| hit.distance)
        };
        let Some(wick_m) = distance(&wick).filter(|&d| d <= REACH) else {
            return;
        };
        // Opaque geometry wins a tie, including the frame around the wick.
        self.blocked_m = blockers
            .iter()
            .filter_map(distance)
            .filter(|&d| d <= wick_m + TIE)
            .min_by(f32::total_cmp);
        if self.blocked_m.is_none() {
            self.hit_m = Some(wick_m);
        }
    }

    pub(super) fn interact(&mut self, tick: u64, pressed: bool) -> bool {
        self.action_received = pressed;
        if !pressed {
            return false;
        }
        self.command_count += 1;
        if self.hit_m.is_none() {
            return false;
        }
        self.lit = !self.lit;
        self.toggle_count += 1;
        self.last_toggle_tick = Some(tick);
        true
    }

    pub(super) fn instance(self, mut wick: Cuboid) -> DynamicObject {
        if !self.lit {
            wick.material = Material::Matte;
            wick.color = [86, 57, 46];
        }
        DynamicObject {
            key: self.key,
            revision: self.toggle_count,
            body: wick,
        }
    }
}

/// Keep already selected lights slightly longer at both the far cutoff and
/// the four-light budget boundary. A reachable lit wick always has priority.
pub(super) fn select_lights(
    eye: Vec3,
    lamp: LampState,
    sources: &mut [PointLight],
    visible: &mut Vec<PointLight>,
) {
    const ENTER: f32 = 28.;
    const EXIT: f32 = 32.;
    let distance = |light: &PointLight| {
        if light.key == lamp.key && lamp.hit_m.is_some() {
            return -1.;
        }
        let d = light.position.distance(eye);
        let retained = visible.iter().any(|prev| prev.key == light.key);
        let limit = if retained { EXIT } else { ENTER };
        if d > limit {
            f32::INFINITY
        } else if retained {
            d - 0.5
        } else {
            d
        }
    };
    sources.sort_unstable_by(|a, b| {
        distance(a)
            .total_cmp(&distance(b))
            .then_with(|| a.key.cmp(b.key))
    });
    let count = sources
        .iter()
        .take(4)
        .take_while(|l| distance(l).is_finite())
        .count();
    visible.clear();
    // Reserve the west lamp's slot while it is off so toggling it never
    // brings a fifth source into view and changes the distant pavilion.
    visible.extend(
        sources[..count]
            .iter()
            .filter(|l| lamp.lit || l.key != lamp.key),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_budget_has_stable_ties_and_separate_enter_exit_distances() {
        let mut lamp = LampState::new();
        let mut lights = ["d", "c", "b", "a", WEST].map(|key| PointLight {
            key,
            position: Vec3::ZERO,
            radius: 3.5,
            color: [1.; 3],
        });
        let mut visible = Vec::new();
        select_lights(Vec3::X * 29., lamp, &mut lights, &mut visible);
        assert!(visible.is_empty());
        select_lights(Vec3::X * 28., lamp, &mut lights, &mut visible);
        assert_eq!(visible.len(), 4);
        assert_eq!((visible[0].key, visible[3].key), ("a", "d"));
        select_lights(Vec3::X * 31., lamp, &mut lights, &mut visible);
        assert_eq!(visible.len(), 4);
        select_lights(Vec3::X * 33., lamp, &mut lights, &mut visible);
        assert!(visible.is_empty());
        lamp.hit_m = Some(1.);
        select_lights(Vec3::X, lamp, &mut lights, &mut visible);
        assert_eq!(visible[0].key, WEST);
    }
}
