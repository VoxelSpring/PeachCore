//! Compare GPU projection with independently rotated, vertex-colored texels.
use super::Recorder;
use glam::Vec3;
use peach_client::{
    Cuboid, Game, Material, MaterialPack, Mesh, MeshPart, Result, TextureOrientation,
};
use peach_core::{Camera, Tick};
use serde_json::json;
use std::path::Path;

const PALETTE: [[u8; 3]; 12] = [
    [240, 35, 45],
    [180, 80, 30],
    [250, 160, 80],
    [160, 35, 95],
    [25, 220, 55],
    [40, 130, 110],
    [170, 245, 30],
    [45, 180, 170],
    [35, 55, 240],
    [100, 35, 160],
    [45, 175, 250],
    [140, 95, 230],
];

struct Fixture {
    parts: Vec<MeshPart>,
    pack: Option<MaterialPack>,
    reverse: bool,
}

impl Game for Fixture {
    fn scenery(&self) -> &[Cuboid] {
        &[]
    }
    fn mesh_parts(&self) -> &[MeshPart] {
        &self.parts
    }
    fn material_pack(&self) -> Option<&MaterialPack> {
        self.pack.as_ref()
    }
    fn tick(&mut self, _: Tick<'_>) {}
    fn reset_view(&mut self) {}
    fn camera(&self) -> Camera {
        let eye = Vec3::new(11., 9., 20.) * if self.reverse { -1. } else { 1. };
        let direction = -eye.normalize();
        Camera {
            eye,
            yaw: direction.x.atan2(-direction.z),
            pitch: direction.y.asin(),
            vertical_fov: 1.06,
        }
    }
}

fn tile(face: usize, x: usize, y: usize) -> usize {
    face * 4 + usize::from(x >= 8) + usize::from(y >= 8) * 2
}

fn pack() -> Result<MaterialPack> {
    let rows = |face| {
        (0..16)
            .map(|y| {
                (0..16)
                    .map(|x| char::from_digit(tile(face, x, y) as u32, 16).unwrap())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
    };
    Ok(serde_json::from_value(json!({
        "schema":"peach.material-pack/1","id":"rotation-probe","name":"Rotation probe","tile_size":16,
        "materials":[{"slot":"unlit","palette":PALETTE,"top":rows(0),"side":rows(1),"bottom":rows(2)}]
    }))?)
}

fn reference(rotation: TextureOrientation) -> Mesh {
    let mut cube = Mesh::default();
    cube.cuboid(Cuboid {
        center: Vec3::ZERO,
        size: Vec3::ONE,
        color: [255; 3],
        material: Material::Unlit,
    });
    let [x, y, z] = rotation.axes();
    let rotate = |p: Vec3| x * p.x + y * p.y + z * p.z;
    let mut mesh = Mesh::default();
    for face in cube.vertices.as_chunks::<4>().0 {
        let origin = face[0].position;
        let right = (face[1].position - origin) / 16.;
        let up = (face[3].position - origin) / 16.;
        let n = face[0].normal;
        for row in 0..16 {
            for col in 0..16 {
                let p = origin + right * col as f32 + up * row as f32;
                let mid = p + (right + up) * 0.5;
                let (layer, u, v) = if n.y.abs() > 0.5 {
                    (if n.y > 0. { 0 } else { 2 }, mid.x, -mid.z)
                } else if n.x.abs() > 0.5 {
                    (1, mid.z, -mid.y)
                } else {
                    (1, mid.x, -mid.y)
                };
                let color = PALETTE[tile(
                    layer,
                    (u.rem_euclid(1.) * 16.) as usize,
                    (v.rem_euclid(1.) * 16.) as usize,
                )];
                mesh.quad(
                    [
                        rotate(p),
                        rotate(p + right),
                        rotate(p + right + up),
                        rotate(p + up),
                    ],
                    color,
                    Material::Unlit,
                );
            }
        }
    }
    mesh
}

pub(super) fn capture(dir: &Path) -> Result<()> {
    let mut actual = Fixture {
        parts: Vec::new(),
        pack: Some(pack()?),
        reverse: false,
    };
    let mut expected = Fixture {
        parts: Vec::new(),
        pack: None,
        reverse: false,
    };
    for index in 0..TextureOrientation::COUNT {
        let rotation = TextureOrientation::from_index(index)?;
        let mut mesh = Mesh::default();
        mesh.cuboid(Cuboid {
            center: Vec3::ZERO,
            size: Vec3::ONE,
            color: [255; 3],
            material: Material::Unlit,
        });
        let mut part = MeshPart::new(format!("rotation/{index}"), mesh)?;
        part.translation = Vec3::new(
            (index % 6) as f32 * 2. - 5.,
            (index / 6) as f32 * 2. - 3.,
            0.,
        );
        let mut reference = MeshPart::new(format!("reference/{index}"), reference(rotation))?;
        reference.translation = part.translation;
        part.texture_orientation = Some(rotation);
        actual.parts.push(part);
        expected.parts.push(reference);
    }
    let mut rec = Recorder::new(dir, &actual, 1280)?;
    let mut reference = Recorder::new(dir, &expected, 1280)?;
    for (name, reverse) in [("rotation-front", false), ("rotation-back", true)] {
        actual.reverse = reverse;
        expected.reverse = reverse;
        rec.take(&actual, name)?;
        rec.depth(name)?;
        reference.take(&expected, &format!("{name}-reference"))?;
        reference.depth(&format!("{name}-reference"))?;
    }
    for part in &mut actual.parts {
        part.texture_orientation = Some(TextureOrientation::default());
    }
    rec.take(&actual, "rotation-reset")?;
    for (index, part) in actual.parts.iter_mut().enumerate() {
        part.texture_orientation = Some(TextureOrientation::from_index(index as u8)?);
    }
    rec.take(&actual, "rotation-restored")?;
    rec.depth("rotation-restored")?;
    drop(rec);
    let mut rec = Recorder::new(dir, &actual, 1280)?;
    rec.take(&actual, "rotation-rebuilt")?;
    rec.depth("rotation-rebuilt")
}
