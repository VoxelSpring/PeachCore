//! The room is authored in metres. Solid geometry and its query proxies share
//! dimensions. Inset panel seams, paint and fasteners are decoration only.

use glam::Vec3;
use peach_client::{Cuboid, Material, Mesh, Model, PointLight};
use peach_core::character::Collider;
use range_rules::COVER;

type Color = [u8; 3];
const INK: Color = [28, 44, 56];
const STEEL: Color = [78, 110, 126];
const PALE: Color = [195, 219, 221];
const TEAL: Color = [66, 196, 189];
const AMBER: Color = [255, 179, 68];

const fn light(key: &'static str, x: f32, z: f32, color: [f32; 3]) -> PointLight {
    PointLight {
        key,
        position: Vec3::new(x, 4.7, z),
        radius: 10.,
        color,
    }
}

pub const LIGHTS: [PointLight; 4] = [
    light("range/light/left", -3.6, -1., [0.66, 0.76, 0.92]),
    light("range/light/right", 3.6, -1., [0.66, 0.76, 0.92]),
    light("range/light/rail-left", -3.6, -10.5, [0.95, 0.85, 0.72]),
    light("range/light/rail-right", 3.6, -10.5, [0.95, 0.85, 0.72]),
];

fn block(mesh: &mut Mesh, center: [f32; 3], size: [f32; 3], color: Color, material: Material) {
    mesh.cuboid(Cuboid {
        center: Vec3::from_array(center),
        size: Vec3::from_array(size),
        color,
        material,
    });
}

fn cover() -> Mesh {
    let mut mesh = Mesh::default();
    let width = COVER.max.x - COVER.min.x;
    let height = COVER.max.y;
    // Wood slats sit in a steel channel. The front surface stays at z = -4.
    block(
        &mut mesh,
        [0., height / 2., -4.135],
        [width, height, 0.23],
        INK,
        Material::Matte,
    );
    // An odd count centers the calibration shot on a plank.
    let plank = width / 15.;
    for i in 0..15 {
        let x = COVER.min.x + (i as f32 + 0.5) * plank;
        let tone = [[178, 102, 60], [164, 89, 55], [184, 113, 72], [178, 98, 60]][i % 4];
        block(
            &mut mesh,
            [x, height / 2., -4.01],
            [plank - 0.006, height, 0.02],
            tone,
            Material::Wood,
        );
    }
    for y in [0.15, height - 0.15] {
        block(
            &mut mesh,
            [0., y, -3.996],
            [width, 0.2, 0.01],
            INK,
            Material::Matte,
        );
        for i in -4..=4 {
            block(
                &mut mesh,
                [i as f32 * 0.46, y, -3.986],
                [0.044, 0.044, 0.012],
                PALE,
                Material::Matte,
            );
        }
    }
    for side in [-1., 1.] {
        // White double chevrons point down the open lanes even in grayscale.
        for distance in [0.94, 1.31] {
            let point = |x: f32, y: f32| Vec3::new(side * (x + distance), y + 1.62, -3.997);
            for sign in [-1., 1.] {
                let mut quad = [
                    point(0., 0.35 * sign),
                    point(0.27, 0.),
                    point(0.46, 0.),
                    point(0.19, 0.35 * sign),
                ];
                if sign * side < 0. {
                    quad.reverse();
                }
                mesh.quad(quad, [255, 235, 184], Material::Unlit);
            }
        }
    }
    mesh
}

fn paint_floor(mesh: &mut Mesh) {
    for x in -7..=7 {
        block(
            mesh,
            [x as f32, 0.0005, -7.],
            [0.009, 0.001, 22.],
            STEEL,
            Material::Matte,
        );
    }
    for z in -17..=3 {
        block(
            mesh,
            [0., 0.001, z as f32],
            [16., 0.001, 0.009],
            STEEL,
            Material::Matte,
        );
    }
    for sign in [-1., 1.] {
        let point = |x: f32, z: f32| Vec3::new(x * sign, 0.004, z);
        for (x, z, next_x, next_z) in [(0.55, 1., 3.2, -3.), (3.2, -3., 3.2, -9.5)] {
            let mut stripe = [
                point(x, z),
                point(x + 0.12, z),
                point(next_x + 0.12, next_z),
                point(next_x, next_z),
            ];
            if sign < 0. {
                stripe.reverse();
            }
            mesh.quad(stripe, AMBER, Material::Unlit);
        }
        for i in 0..7 {
            block(
                mesh,
                [sign * 4.94, 0.003, 1. - i as f32 * 1.6],
                [0.08, 0.002, 0.95],
                PALE,
                Material::Unlit,
            );
        }
    }
}

fn equipment(mesh: &mut Mesh, solids: &mut Vec<Collider>) {
    // Both wedges rise toward -Z. The exposed side triangles, incline and back
    // use exactly the same rise and run as the sweep and raycast provider.
    for (front, degrees) in [(-1.5, 30_f32), (-6., 50.)] {
        let height = 1.2;
        let back = front - height / degrees.to_radians().tan();
        let a = Vec3::new(-7.65, 0., front);
        let b = Vec3::new(-5.5, 0., front);
        let c = Vec3::new(-5.5, height, back);
        let d = Vec3::new(-7.65, height, back);
        let e = Vec3::new(-7.65, 0., back);
        let f = Vec3::new(-5.5, 0., back);
        solids.push(Collider::ramp(e, b + Vec3::Y * height, Vec3::NEG_Z));
        mesh.quad([a, b, c, d], STEEL, Material::Matte);
        mesh.quad([e, d, c, f], INK, Material::Matte);
        mesh.triangle([a, d, e], TEAL, Material::Matte);
        mesh.triangle([b, f, c], TEAL, Material::Matte);
        let offset = Vec3::Y * 0.004;
        for i in 1..=4 {
            let t = i as f32 / 5.;
            mesh.quad(
                [
                    a.lerp(d, t) + offset,
                    b.lerp(c, t) + offset,
                    b.lerp(c, t + 0.03) + offset,
                    a.lerp(d, t + 0.03) + offset,
                ],
                PALE,
                Material::Matte,
            );
        }
    }
    for (top, front) in [(0.2, -1.5), (0.8, -5.)] {
        let min = Vec3::new(5.5, 0., front - 2.);
        let max = Vec3::new(7.65, top, front);
        solid(mesh, solids, min, max, STEEL);
        block(
            mesh,
            [6.575, top - 0.06, front + 0.002],
            [2.15, 0.06, 0.004],
            AMBER,
            Material::Unlit,
        );
    }
    solid(
        mesh,
        solids,
        Vec3::new(5.5, 2.12, -10.),
        Vec3::new(8., 2.4, -8.),
        TEAL,
    );
    solid(
        mesh,
        solids,
        Vec3::new(-8., 0., -9.55),
        Vec3::new(-5.5, 2., -9.52),
        STEEL,
    );
}

fn solid(mesh: &mut Mesh, solids: &mut Vec<Collider>, min: Vec3, max: Vec3, color: Color) {
    solids.push(Collider::aabb(min, max));
    block(
        mesh,
        ((min + max) / 2.).to_array(),
        (max - min).to_array(),
        color,
        Material::Matte,
    );
}

fn architecture(mesh: &mut Mesh) {
    for side in [-1., 1.] {
        // Recessed lights break up the long side walls.
        for i in 0..7 {
            let z = 2.5 - 3. * i as f32;
            block(
                mesh,
                [side * 7.99, 3., z],
                [0.02, 6., 0.18],
                INK,
                Material::Matte,
            );
            block(
                mesh,
                [side * 7.97, 3.45, z],
                [0.025, 2., 0.068],
                TEAL,
                Material::Unlit,
            );
            block(
                mesh,
                [side * 3.9, 5.98, z],
                [0.28, 0.026, 2.62],
                [235, 249, 255],
                Material::Unlit,
            );
        }
        for (y, color) in [(0.24, INK), (2.5, TEAL), (4.75, INK)] {
            block(
                mesh,
                [side * 7.99, y, -7.],
                [0.024, 0.18, 22.],
                color,
                Material::Matte,
            );
        }
    }
    for x in -25..=25 {
        block(
            mesh,
            [x as f32 * 0.31, 3., -17.98],
            [0.225, 6., 0.04],
            [22, 32, 44],
            Material::Matte,
        );
    }
}

pub fn build() -> (Vec<Model>, Vec<Collider>) {
    // Index zero is the wooden cover. Every other static impact is metal.
    let mut solids = vec![Collider::aabb(COVER.min, COVER.max)];
    let mut hall = Mesh::default();
    for (lo, hi, color) in [
        ([-8., -0.5, -18.], [8., 0., 4.], [123, 148, 157]),
        ([-8., 6., -18.], [8., 6.5, 4.], STEEL),
        ([-8.5, 0., -18.], [-8., 6., 4.], [141, 163, 171]),
        ([8., 0., -18.], [8.5, 6., 4.], [141, 163, 171]),
        ([-8., 0., 4.], [8., 6., 4.5], STEEL),
        ([-8., 0., -18.5], [8., 6., -18.], INK),
        // A 1.68 m opening exposes the entire target but keeps the player out
        // of the moving carrier's swept volume, including while jumping.
        ([-8., 0., -11.5], [8., 0.78, -11.25], INK),
        ([-8., 2.46, -11.5], [8., 6., -11.25], STEEL),
        ([-4.1, 0.68, -12.2], [4.1, 0.84, -12.], STEEL),
    ] {
        solid(
            &mut hall,
            &mut solids,
            Vec3::from_array(lo),
            Vec3::from_array(hi),
            color,
        );
    }
    for sign in [-1., 1.] {
        let x = sign * 3.92;
        solid(
            &mut hall,
            &mut solids,
            Vec3::new(x - 0.1, 0.84, -12.25),
            Vec3::new(x + 0.1, 1.25, -12.),
            AMBER,
        );
    }
    for y in [0.7, 2.54] {
        block(
            &mut hall,
            [0., y, -11.245],
            [8.2, 0.048, 0.01],
            TEAL,
            Material::Unlit,
        );
    }
    paint_floor(&mut hall);
    architecture(&mut hall);
    equipment(&mut hall, &mut solids);
    (
        vec![
            Model::new("range/hall", hall),
            Model::new("range/cover", cover()),
        ],
        solids,
    )
}
