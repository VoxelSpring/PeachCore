//! Bounded, purely visual impact effects. Only the rule snapshot moves a target.

use glam::Vec3;
use peach_client::{Cuboid, DynamicObject, Material};
use peach_core::Tick;
use range_rules::{Impact, Surface, TARGET_HALF};

const MARKS: [&str; 6] = [
    "range/mark/0",
    "range/mark/1",
    "range/mark/2",
    "range/mark/3",
    "range/mark/4",
    "range/mark/5",
];
const CHIPS: [&str; 5] = [
    "range/chip/0",
    "range/chip/1",
    "range/chip/2",
    "range/chip/3",
    "range/chip/4",
];

#[derive(Default)]
pub struct Feedback {
    pub objects: Vec<DynamicObject>,
    marks: [Option<DynamicObject>; MARKS.len()],
    next_mark: usize,
    impact: Option<(u64, Impact)>,
}

impl Feedback {
    pub fn hit_marker(&self, tick: u64) -> bool {
        self.impact.is_some_and(|(start, hit)| {
            matches!(hit.surface, Surface::Target(_)) && tick.saturating_sub(start) < 8
        })
    }

    pub fn update(&mut self, tick: u64, target: Option<Vec3>, hit: Option<Impact>) {
        if let Some(impact) = hit {
            self.impact = Some((tick, impact));
            if impact.surface == Surface::Wall(0) {
                let normal = impact.hit.normal;
                self.marks[self.next_mark] = Some(DynamicObject {
                    key: MARKS[self.next_mark],
                    revision: tick,
                    body: Cuboid {
                        center: impact.hit.point + normal * 0.005,
                        size: Vec3::splat(0.074) - normal.abs() * 0.07,
                        color: [63, 32, 29],
                        material: Material::Matte,
                    },
                });
                self.next_mark = (self.next_mark + 1) % MARKS.len();
            }
        }
        self.objects.clear();
        if let Some(center) = target {
            self.objects.push(DynamicObject {
                key: "range/target",
                revision: tick,
                body: Cuboid {
                    center,
                    size: 2. * TARGET_HALF,
                    color: if self.hit_marker(tick) {
                        [255, 238, 67]
                    } else {
                        [247, 70, 36]
                    },
                    material: Material::Target,
                },
            });
        }
        self.objects.extend(self.marks.iter().flatten().copied());
        if let Some((start, impact)) = self.impact
            && tick.saturating_sub(start) < 15
        {
            self.chips(tick, start, impact);
        }
    }

    fn chips(&mut self, tick: u64, start: u64, impact: Impact) {
        let seconds = (tick - start) as f32 * Tick::SECONDS;
        let normal = impact.hit.normal;
        let (u, v) = if normal.y.abs() < 0.9 {
            let right = Vec3::Y.cross(normal).normalize_or_zero();
            (right, normal.cross(right))
        } else {
            (Vec3::X, Vec3::Z)
        };
        let wood = impact.surface == Surface::Wall(0);
        for (i, key) in CHIPS.into_iter().enumerate() {
            let angle = i as f32 * std::f32::consts::TAU / CHIPS.len() as f32 + 0.36;
            let spread = angle.cos() * u + angle.sin() * v;
            let velocity = normal * 1.5 + spread * (1.3 + i as f32 * 0.32) + Vec3::Y * 0.7;
            let center = impact.hit.point + normal * 0.04 + spread * 0.065 + velocity * seconds
                - Vec3::Y * (4.905 * seconds * seconds);
            let (size, color, material) = if wood {
                (
                    Vec3::new(0.022, 0.057, 0.025),
                    [242, 170, 88],
                    Material::Matte,
                )
            } else {
                (
                    Vec3::splat(0.018) + spread.abs() * 0.052,
                    [255, 214, 100],
                    Material::Unlit,
                )
            };
            self.objects.push(DynamicObject {
                key,
                revision: tick,
                body: Cuboid {
                    center,
                    size,
                    color,
                    material,
                },
            });
        }
    }
}
