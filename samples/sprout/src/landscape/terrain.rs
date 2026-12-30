//! Riverbanks, orchard and the silhouette up the valley.
use super::{BARK, Color, Cuboid, IVORY, Material, TILE, TIMBER, block};
use crate::content::Tree;

const ROSE: Color = [247, 126, 142];

#[derive(Default)]
struct Terrain(Vec<Cuboid>);

impl Terrain {
    fn add(&mut self, center: [f32; 3], size: [f32; 3], color: Color, material: Material) {
        self.0.push(block(center, size, color, material));
    }

    fn ridges(&mut self) {
        // Leave a saddle behind the pavilion. The rear ridge catches more haze.
        for (layer, z) in [(-1., -52.), (1., -72.)] {
            let mut left: f32 = -96.;
            while left < 96. {
                let width = 5. + (left * 0.91 + layer).sin() * 2.7;
                let x = left + width * 0.5;
                let dip = (1. - ((x + 22.) / 10.).abs()).max(0.);
                let h = 11. + layer * 2. + (x * 0.16 + layer).sin() * 3.2 + (x * 0.4).cos() * 1.5
                    - dip * 4.;
                self.add(
                    [x, h * 0.5 - 1., z],
                    [width + 0.01, h, 9.],
                    [49, 114, 115],
                    Material::Stone,
                );
                self.add(
                    [x - 0.25, h - 1., z],
                    [width * 0.78, 1.3, 7.],
                    [65, 137, 126],
                    Material::Matte,
                );
                left += width;
            }
        }
    }

    fn gate(&mut self) {
        let z = -33.;
        for sign in [-1., 1.] {
            self.add(
                [sign * 5., 1.3, z],
                [5.5, 3.4, 1.9],
                [101, 127, 121],
                Material::Stone,
            );
            self.add(
                [sign * 5., 3.12, z],
                [5.6, 0.26, 2.1],
                TILE,
                Material::Stone,
            );
            self.add(
                [sign * 2.8, 3.2, z],
                [0.7, 6.4, 1.15],
                TIMBER,
                Material::Wood,
            );
            self.add(
                [sign * 2.8, 0.8, z],
                [1.2, 2.1, 2.6],
                [78, 91, 99],
                Material::Stone,
            );
            self.add(
                [sign * 3.8, 6.5, z],
                [0.6, 0.53, 2.8],
                TILE,
                Material::Stone,
            );
        }
        self.add([0., 5.76, z], [7.6, 0.6, 1.3], TIMBER, Material::Wood);
        self.add([0., 6.2, z], [8.2, 0.39, 2.8], TILE, Material::Stone);
        self.add(
            [0., 6.56, z],
            [6.6, 0.4, 1.8],
            [62, 118, 117],
            Material::Stone,
        );
        self.add([0., 6.88, z], [5.2, 0.34, 0.8], TILE, Material::Stone);
        for i in -3..=3 {
            self.add(
                [i as f32 * 0.66, 4.78, z],
                [0.63, 1.55, 0.4],
                BARK,
                Material::Wood,
            );
        }
    }

    fn banks(&mut self) {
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
                    let grass =
                        [[153, 195, 85], [115, 175, 80], [80, 151, 92], [51, 123, 98]][tier];
                    self.add(
                        [x, (top - 1.26) * 0.5, z],
                        [4.7, top + 0.74, 2.0],
                        [137, 94, 71],
                        Material::Matte,
                    );
                    self.add(
                        [x, top - 0.135, z],
                        [4.74, 0.27, 2.02],
                        grass,
                        Material::Grass,
                    );
                }
                if i % 3 == 0 {
                    self.add(
                        [shore * side, 0.18, z],
                        [1.46, 0.69, 1.22],
                        [121, 136, 117],
                        Material::Stone,
                    );
                }
                if !(0..=10).contains(&i) {
                    let x = side * (9. + (z * 1.7).cos() * 2.3);
                    let h = 3.2 + (z * 1.14).cos();
                    self.add([x, 2.2, z], [0.44, 3.2, 0.44], BARK, Material::Wood);
                    for tier in 0..3 {
                        let t = tier as f32;
                        self.add(
                            [x, 3.1 + h * t * 0.32, z],
                            [3.1 - t, h * 0.64, 3.1 - t],
                            [44, 127, 96],
                            Material::Matte,
                        );
                    }
                }
                for j in 0..6 {
                    let n = (i * 13 + j) as f32;
                    let x = side * (shore + 0.45 + (n * 7.47).cos().abs() * 2.7);
                    let p = z + (n * 4.13).sin() * 0.9;
                    let h = 0.19 + 0.11 * n.sin();
                    self.add(
                        [x, 1. + h * 0.5, p],
                        [0.07, h, 0.07],
                        [69, 133, 72],
                        Material::Grass,
                    );
                    if j % 2 == 0 {
                        self.add(
                            [x, 1. + h, p],
                            [0.15, 0.12, 0.15],
                            if j == 0 { ROSE } else { IVORY },
                            Material::Matte,
                        );
                    }
                }
            }
        }
    }

    fn peach(&mut self, tree: &Tree) {
        let Tree { x, z, scale, width } = *tree;
        let lean = -x.signum();
        let seed = (x * 1.73 + z * 3.1).sin();
        let mut part = |[cx, cy, cz]: [f32; 3], [w, h, d]: [f32; 3], color| {
            self.add(
                [
                    x + cx * lean * width * scale,
                    1. + cy * scale,
                    z + cz * scale,
                ],
                [w * scale * width, h * scale, d * scale],
                color,
                if color == BARK {
                    Material::Wood
                } else {
                    Material::Matte
                },
            );
        };
        part([0., 1.42, 0.], [0.55, 3., 0.59], BARK);
        for side in [-1., 1.] {
            let y = 2.17 + side * 0.29 * seed;
            part([side * 0.6, y, 0.], [1.2, 0.42, 0.44], BARK);
            part([side * 1.1, y + 0.39, 0.], [0.42, 1.04, 0.44], BARK);
        }
        for (cx, cy, cz, w) in [
            (-1.53, 3.1 - seed * 0.29, 0.34, 1.54),
            (1.59, 3.02 + seed * 0.29, 0., 1.7),
            (-0.8, 3.72, -0.8, 2.09),
            (0.25, 3.35, 0.88, 1.95),
            (seed * 0.4, 4.16, -0.12, 2.41),
        ] {
            part([cx, cy, cz], [w, 0.74, w * 0.85], [197, 73, 99]);
            part(
                [cx - 0.08, cy + 0.27, cz + 0.1],
                [w + 0.13, 0.69, w * 0.9],
                ROSE,
            );
            part(
                [cx - 0.25, cy + 0.73, cz + 0.09],
                [w * 0.74, 0.38, w * 0.71],
                [255, 172, 171],
            );
            for j in 0..3 {
                let t = j as f32 - 1.;
                part(
                    [
                        cx + t * w * 0.35,
                        cy + 0.3 + 0.21 * (t + seed).sin(),
                        cz + w * 0.48,
                    ],
                    [0.24, 0.25, 0.25],
                    [255, 205, 183],
                );
            }
        }
    }

    fn petals(&mut self) {
        for i in 0..112 {
            let f = i as f32;
            let x = (f * 8.2).sin() * 3.1;
            let z = 7. - (f * 1.32).sin().abs() * 12.;
            let y = if i % 3 == 0 {
                3.2 + 1.6 * (f * 0.38).sin()
            } else {
                0.025
            };
            self.add(
                [x, y, z],
                [0.076, 0.019, 0.059],
                [255, 178, 176],
                Material::Petal,
            );
        }
    }
}

pub(super) fn build(trees: &[Tree]) -> Vec<Cuboid> {
    let mut terrain = Terrain::default();
    terrain.add(
        [0., -0.32, -22.],
        [130., 0.64, 90.],
        [26, 145, 157],
        Material::Water,
    );
    terrain.ridges();
    terrain.banks();
    terrain.gate();
    for tree in trees {
        terrain.peach(tree);
    }
    terrain.petals();
    terrain.0
}
