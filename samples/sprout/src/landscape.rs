//! Original static reference scene. All measurements are in meters.
use glam::Vec3;
use peach_client::{Cuboid, Material};

type Color = [u8; 3];
const BARK: Color = [113, 64, 51];
const ROSE: Color = [247, 126, 142];
const TIMBER: Color = [188, 78, 46];
const TILE: Color = [34, 76, 83];
const IVORY: Color = [255, 236, 186];

#[derive(Default)]
struct Scene(Vec<Cuboid>);
impl Scene {
    fn block(&mut self, center: [f32; 3], size: [f32; 3], color: Color) {
        self.0.push(Cuboid {
            center: Vec3::from_array(center),
            size: Vec3::from_array(size),
            color,
            material: Material::Matte,
        });
    }
    fn lantern(&mut self, x: f32, y: f32, z: f32) {
        self.block([x, y, z], [0.34, 0.55, 0.34], [255, 180, 91]);
        self.0.last_mut().unwrap().material = Material::Unlit;
        for dy in [-0.32, 0.32] {
            self.block([x, y + dy, z], [0.4, 0.11, 0.4], TILE);
        }
    }
    fn peach(&mut self, x: f32, y: f32, z: f32, s: f32) {
        let mut part = |cx: f32, cy: f32, cz: f32, w: f32, h: f32, d: f32, color| {
            self.block(
                [x + cx * s, y + cy * s, z + cz * s],
                [w * s, h * s, d * s],
                color,
            )
        };
        part(0., 1.5, 0., 0.57, 3., 0.59, BARK);
        for side in [-1., 1.] {
            part(side * 0.6, 2.16, 0., 1.2, 0.42, 0.44, BARK);
            part(side * 1.1, 2.55, 0., 0.42, 1.02, 0.44, BARK);
        }
        for (cx, cy, cz, w) in [
            (-1.64, 3., 0.4, 1.62),
            (1.52, 3.36, 0., 1.78),
            (-0.8, 3.72, -1., 2.22),
            (0.18, 3.62, 1.05, 2.18),
            (0.1, 4.38, -0.12, 2.66),
        ] {
            part(cx, cy, cz, w, 0.79, w * 0.87, [201, 76, 104]);
            part(cx - 0.16, cy + 0.27, cz + 0.1, w + 0.1, 0.69, w * 0.9, ROSE);
            part(
                cx - 0.25,
                cy + 0.73,
                cz + 0.09,
                w * 0.74,
                0.38,
                w * 0.71,
                [255, 172, 171],
            );
            part(
                cx + 0.19,
                cy + 0.56,
                cz + w * 0.5,
                0.38,
                0.32,
                0.25,
                [255, 205, 183],
            );
        }
    }
    fn pavilion(&mut self, x: f32, z: f32) {
        self.block([x, 1.45, z], [6., 0.75, 5.], [160, 141, 113]);
        self.block([x, 1.91, z], [6.2, 0.23, 5.2], TIMBER);
        for i in [-2.4, 0., 2.4] {
            for j in [-1.95, 1.95] {
                self.block([x + i, 3.32, z + j], [0.29, 2.7, 0.29], TIMBER);
                self.block([x + i, 4.48, z + j], [0.65, 0.32, 0.64], BARK);
            }
        }
        self.block([x, 3.2, z - 1.99], [4.7, 2.34, 0.18], IVORY);
        self.block([x, 4.75, z], [6.6, 0.35, 5.7], TIMBER);
        for level in 0..6 {
            let i = level as f32;
            self.block(
                [x, 5. + i * 0.33, z],
                [8. - 1.16 * i, 0.35, 7.1 - 1.17 * i],
                TILE,
            );
            for sign in [-1., 1.] {
                self.block(
                    [
                        x + sign * (3.7 - 0.58 * i),
                        5.24 + i * 0.33,
                        z + 3.24 - 0.585 * i,
                    ],
                    [0.65, 0.26, 0.63],
                    [60, 108, 113],
                );
            }
        }
        self.block([x, 7.06, z], [0.25, 0.9, 0.25], TIMBER);
        self.lantern(x - 2., 4.12, z + 2.84);
        self.lantern(x + 2., 4.12, z + 2.84);
    }
}

pub fn build() -> Vec<Cuboid> {
    let mut s = Scene::default();
    s.block([0., -0.32, -22.], [130., 0.64, 90.], [26, 145, 157]);
    s.0[0].material = Material::Water;
    for i in -15_i32..=15 {
        let x = i as f32 * 5.;
        for layer in 0..2 {
            let offset = layer as f32 * 2.4;
            let h = 6. + (x * 0.24 + offset).sin() * 3.2 + (x * 0.15).cos() * 2.5 + offset * 2.;
            s.block(
                [x + offset, h * 0.5 - 1., -50. - offset * 7.],
                [5.05, h, 10.],
                [42, 115, 112],
            );
        }
    }
    // Terraced riverbanks frame the central bridge and open into a distant lake.
    for i in -9_i32..=25 {
        let z = 6. - i as f32 * 2.;
        for side in [-1., 1.] {
            let shore = 3.2 + (z * 0.38).sin() * 0.8 * side + (-z - 12.).max(0.) * 0.12;
            for tier in 0..4 {
                let t = tier as f32;
                let x = side * (shore + 2.35 + t * 4.69);
                let top = if tier == 0 {
                    1.
                } else {
                    1.5 + t * t * 0.33 + (z * 0.46 + side).cos() * 0.32 * t
                };
                let grass = [[153, 195, 85], [115, 175, 80], [80, 151, 92], [51, 123, 98]][tier];
                s.block(
                    [x, (top - 1.26) * 0.5, z],
                    [4.7, top + 0.74, 2.0],
                    [137, 94, 71],
                );
                s.block([x, top - 0.135, z], [4.74, 0.27, 2.02], grass);
            }
            if i % 3 == 0 {
                s.block([shore * side, 0.18, z], [1.46, 0.69, 1.22], [121, 136, 117]);
            }
            if !(0..=10).contains(&i) {
                let x = side * (9. + (z * 1.7).cos() * 2.3);
                let h = 3.2 + (z * 1.14).cos();
                s.block([x, 2.8, z], [0.44, 2.8, 0.44], BARK);
                for tier in 0..3 {
                    let t = tier as f32;
                    s.block(
                        [x, 3.1 + h * t * 0.32, z],
                        [3.1 - t, h * 0.64, 3.1 - t],
                        [44, 127, 96],
                    );
                }
            }
            for j in 0..6 {
                let n = (i * 13 + j) as f32;
                let x = side * (shore + 0.45 + (n * 7.47).cos().abs() * 2.7);
                let p = z + (n * 4.13).sin() * 0.9;
                let h = 0.19 + 0.11 * n.sin();
                s.block([x, 1. + h * 0.5, p], [0.07, h, 0.07], [69, 133, 72]);
                if j % 2 == 0 {
                    s.block(
                        [x, 1. + h, p],
                        [0.15, 0.12, 0.15],
                        if j == 0 { ROSE } else { IVORY },
                    );
                }
            }
        }
    }
    for (x, z, scale) in [
        (-5.8, 1.1, 1.43),
        (5.2, 1.6, 1.24),
        (-5.2, -6., 0.84),
        (6.9, -10., 1.25),
        (-7.3, -20., 1.3),
        (7.5, -21., 1.44),
        (-10., -25., 1.18),
        (10., -29., 1.36),
    ] {
        s.peach(x, 1., z, scale);
    }
    s.pavilion(-8.8, -12.5);
    for index in -11_i32..=11 {
        let x = index as f32 * 0.43;
        let top = 1.78 - 0.035 * x * x;
        s.block([x, top, -5.3], [0.42, 0.32, 2.55], [178, 103, 68]);
        for z in [-6.46, -4.14] {
            s.block([x, top + 0.9, z], [0.44, 0.13, 0.16], TIMBER);
            if index % 3 == 0 {
                s.block([x, top + 0.47, z], [0.14, 1.05, 0.14], TIMBER);
            }
        }
    }
    for x in [-3.87, 3.87] {
        for z in [-6.46, -4.14] {
            s.block([x, 0.46, z], [0.22, 1.36, 0.22], BARK);
            s.lantern(x, 2.64, z);
        }
    }
    for i in 0..80 {
        let f = i as f32;
        let x = (f * 8.2).sin() * 3.5;
        let z = 7. - (f * 1.32).sin().abs() * 12.;
        s.block([x, 0.025, z], [0.084, 0.027, 0.072], [255, 178, 176]);
    }
    s.0
}
