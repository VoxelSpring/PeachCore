//! Taoxi's CPU scene. Render geometry and the opaque interaction proxies are
//! assembled together. The runtime owns the one switchable wick separately.
use crate::content::{self, Assets, Paper};
use glam::{Vec2, Vec3};
use peach_client::{Cuboid, Material, Mesh, Model, PointLight};

mod terrain;

type Color = [u8; 3];
const BARK: Color = [113, 64, 51];
const TIMBER: Color = [188, 78, 46];
const TILE: Color = [34, 76, 83];
const IVORY: Color = [255, 236, 186];
const BRASS: Color = [225, 143, 66];
const PAPER_KEY: &str = "taoxi/materials/paper";
const WEST: Vec3 = Vec3::new(-3.87, 2.64, -4.14);
const LAMPS: [(&str, Vec3); 6] = [
    ("taoxi/lamp/west", WEST),
    ("taoxi/lamp/east", Vec3::new(3.87, 2.64, -4.14)),
    ("taoxi/lamp/west_back", Vec3::new(-3.87, 2.64, -6.46)),
    ("taoxi/lamp/east_back", Vec3::new(3.87, 2.64, -6.46)),
    ("taoxi/lamp/pavilion_left", Vec3::new(-9.4, 4.12, -9.66)),
    ("taoxi/lamp/pavilion_right", Vec3::new(-5.4, 4.12, -9.66)),
];

pub struct Landscape {
    pub scenery: Vec<Cuboid>,
    pub models: Vec<Model>,
    pub blockers: Vec<Cuboid>,
    pub wick: Cuboid,
    pub lights: Vec<PointLight>,
}

fn block(center: [f32; 3], size: [f32; 3], color: Color, material: Material) -> Cuboid {
    Cuboid {
        center: Vec3::from_array(center),
        size: Vec3::from_array(size),
        color,
        material,
    }
}

#[derive(Default)]
struct Structure {
    mesh: Mesh,
    solids: Vec<Cuboid>,
}

impl Structure {
    fn part(&mut self, center: [f32; 3], size: [f32; 3], color: Color, material: Material) {
        let body = block(center, size, color, material);
        self.solids.push(body);
        let start = self.mesh.vertices.len();
        self.mesh.cuboid(body);
        if material != Material::Wood {
            return;
        }
        // Wood uses meters along the long axis. A separate UV band marks end grain.
        let dominant = |v: Vec3| {
            if v.x >= v.y && v.x >= v.z {
                0_usize
            } else if v.y >= v.z {
                1
            } else {
                2
            }
        };
        let axis = dominant(body.size);
        for vertex in &mut self.mesh.vertices[start..] {
            let local = vertex.position - body.center + body.size * 0.5;
            let face = dominant(vertex.normal.abs());
            vertex.uv = if axis == face {
                Vec2::new(1000. + local[(axis + 1) % 3], local[(axis + 2) % 3])
            } else {
                Vec2::new(local[axis], local[3 - axis - face])
            };
        }
    }

    fn wood(&mut self, center: [f32; 3], size: [f32; 3], color: Color) {
        self.part(center, size, color, Material::Wood);
    }

    fn finish(self, key: &'static str, scene: &mut Landscape) {
        scene.models.push(Model::new(key, self.mesh));
        scene.blockers.extend(self.solids);
    }
}

fn bridge() -> Structure {
    let mut bridge = Structure::default();
    for index in -11_i32..=11 {
        let x = index as f32 * 0.43;
        let top = 1.78 - 0.035 * x * x;
        let planks = [
            [182, 104, 64],
            [191, 113, 71],
            [170, 93, 55],
            [194, 120, 76],
        ];
        bridge.wood(
            [x, top, -5.3],
            [0.417, 0.32, 2.55],
            planks[index.rem_euclid(4) as usize],
        );
        for z in [-6.46, -4.14] {
            let sign = if z < -5.3 { -1. } else { 1. };
            bridge.wood([x, top - 0.24, z], [0.434, 0.22, 0.24], BARK);
            bridge.wood([x, top + 0.9, z], [0.435, 0.13, 0.16], TIMBER);
            bridge.wood([x, top + 0.51, z], [0.435, 0.08, 0.105], [152, 62, 41]);
            // Visible end-grain tenons, inset peg heads and brass fasteners.
            bridge.wood([x, top, z + sign * 0.125], [0.12, 0.1, 0.03], BARK);
            bridge.part(
                [x, top, z + sign * 0.146],
                [0.046, 0.046, 0.016],
                BRASS,
                Material::Brass,
            );
            bridge.part(
                [x, top + 0.164, z - sign * 0.28],
                [0.056, 0.014, 0.056],
                BRASS,
                Material::Brass,
            );
            if index % 3 == 0 {
                bridge.wood([x, top + 0.47, z], [0.14, 1.05, 0.14], TIMBER);
                bridge.part(
                    [x, top + 0.99, z],
                    [0.18, 0.065, 0.18],
                    BRASS,
                    Material::Brass,
                );
                bridge.part(
                    [x, top + 0.9, z + sign * 0.09],
                    [0.06, 0.06, 0.03],
                    BRASS,
                    Material::Brass,
                );
            }
        }
    }
    for x in [-2.58, 2.58] {
        for z in [-6.46, -4.14] {
            bridge.part(
                [x, 0., z],
                [0.48, 0.52, 0.48],
                [87, 96, 85],
                Material::Stone,
            );
            bridge.wood([x, 0.76, z], [0.32, 1.15, 0.32], BARK);
            bridge.wood([x, 1.19, z], [0.74, 0.16, 0.36], [81, 49, 39]);
        }
    }
    bridge
}

fn pavilion(x: f32, z: f32) -> Structure {
    let mut p = Structure::default();
    p.part(
        [x, 1.29, z],
        [6., 1.02, 5.],
        [160, 141, 113],
        Material::Stone,
    );
    p.wood([x, 1.91, z], [6.2, 0.23, 5.2], TIMBER);
    for i in [-2.4, 0., 2.4] {
        for j in [-1.95, 1.95] {
            p.wood([x + i, 3.32, z + j], [0.29, 2.7, 0.29], TIMBER);
            p.wood([x + i, 4.48, z + j], [0.65, 0.32, 0.64], BARK);
            p.part(
                [x + i, 2.14, z + j],
                [0.42, 0.24, 0.42],
                [101, 124, 114],
                Material::Stone,
            );
        }
    }
    p.part(
        [x, 3.2, z - 1.99],
        [4.7, 2.34, 0.18],
        IVORY,
        Material::Matte,
    );
    for i in -4..=4 {
        p.wood(
            [x + i as f32 * 0.52, 3.2, z - 1.88],
            [0.065, 2.34, 0.08],
            TIMBER,
        );
    }
    p.wood([x, 4.75, z], [6.6, 0.35, 5.7], TIMBER);
    for level in 0..6 {
        let i = level as f32;
        let half = 4. - 0.58 * i;
        let depth = 3.55 - 0.585 * i;
        let y = 5. + i * 0.33;
        p.part(
            [x, y, z],
            [2. * half, 0.35, 2. * depth],
            TILE,
            Material::Stone,
        );
        for sign in [-1., 1.] {
            for front in [-1., 1.] {
                p.part(
                    [
                        x + sign * (half - 0.22),
                        y + 0.22,
                        z + front * (depth - 0.16),
                    ],
                    [0.55, 0.29, 0.46],
                    [60, 108, 113],
                    Material::Stone,
                );
            }
        }
    }
    p.wood([x, 7.06, z], [0.25, 0.9, 0.25], TIMBER);
    p.part([x, 7.5, z], [0.34, 0.15, 0.34], BRASS, Material::Brass);
    p
}

fn fixtures(assets: &Assets) -> Structure {
    let mut frame = Structure::default();
    for (_, position) in LAMPS {
        let [x, y, z] = position.to_array();
        for dy in [-0.32, 0.32] {
            frame.part([x, y + dy, z], [0.414, 0.104, 0.414], TILE, Material::Stone);
            frame.part(
                [x, y + dy * 0.86, z],
                [0.392, 0.035, 0.392],
                BRASS,
                Material::Brass,
            );
        }
        for dx in [-0.172, 0.172] {
            for dz in [-0.172, 0.172] {
                frame.part(
                    [x + dx, y, z + dz],
                    [0.031, 0.56, 0.031],
                    BRASS,
                    Material::Brass,
                );
            }
        }
        let mount = position - assets.socket;
        let start = frame.mesh.vertices.len() as u32;
        frame
            .mesh
            .vertices
            .extend(assets.cap.vertices.iter().copied().map(|mut vertex| {
                vertex.position += mount;
                vertex
            }));
        frame
            .mesh
            .indices
            .extend(assets.cap.indices.iter().map(|&i| start + i));
        let (min, max) = assets.cap.bounds().expect("validated cap has vertices");
        frame.solids.push(Cuboid {
            center: mount + (min + max) * 0.5,
            size: max - min,
            color: TILE,
            material: Material::Stone,
        });
    }
    frame
}

// Ink is a tiny indexed cutout, not an opaque collision surface. The glowing
// paper behind it remains a single independently updated instance.
fn print(paper: &Paper) -> Mesh {
    let mut mesh = Mesh::default();
    for (_, center) in LAMPS {
        for normal in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
            let right = Vec3::Y.cross(normal) * 0.038;
            let down = Vec3::NEG_Y * 0.042;
            let corner = center + normal * 0.171 - right * 4. - down * 6.;
            for (y, line) in paper.pattern.iter().enumerate() {
                for (x, texel) in line.iter().enumerate() {
                    if *texel == b'#' {
                        let p = corner + right * x as f32 + down * y as f32;
                        mesh.quad(
                            [p, p + down, p + down + right, p + right],
                            paper.ink,
                            Material::Brass,
                        );
                    }
                }
            }
        }
    }
    mesh
}

impl Landscape {
    pub(super) fn apply_paper(&mut self, paper: &Paper) {
        let artwork = print(paper);
        let model = self
            .models
            .iter_mut()
            .find(|m| m.key == PAPER_KEY)
            .expect("lamp paper model");
        model.mesh = artwork;
        self.wick.color = paper.glow;
        for body in &mut self.scenery {
            if body.material == Material::Unlit && LAMPS.iter().any(|&(_, p)| p == body.center) {
                body.color = paper.glow;
            }
        }
    }
}

pub fn build() -> Landscape {
    build_with(content::assets().expect("invalid embedded Taoxi content"))
}

pub(crate) fn build_with(assets: Assets) -> Landscape {
    let mut scene = Landscape {
        scenery: terrain::build(&assets.trees),
        models: vec![Model::new(PAPER_KEY, Mesh::default())],
        blockers: Vec::new(),
        wick: Cuboid {
            center: WEST,
            size: Vec3::new(0.34, 0.55, 0.34),
            color: assets.paper.glow,
            material: Material::Unlit,
        },
        lights: Vec::with_capacity(LAMPS.len()),
    };
    for (key, position) in LAMPS {
        if position != WEST {
            scene.scenery.push(Cuboid {
                center: position,
                ..scene.wick
            });
        }
        scene.lights.push(PointLight {
            key,
            position,
            radius: 3.5,
            color: [2.9, 1.15, 0.31],
        });
    }
    scene.blockers.extend(
        scene
            .scenery
            .iter()
            .copied()
            .filter(|b| !matches!(b.material, Material::Water | Material::Petal)),
    );
    bridge().finish("taoxi/bridge", &mut scene);
    pavilion(-7.4, -12.5).finish("taoxi/pavilion", &mut scene);
    fixtures(&assets).finish("taoxi/props/ferry_lamp", &mut scene);
    scene.apply_paper(&assets.paper);
    scene
}
