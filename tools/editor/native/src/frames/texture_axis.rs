use super::Recorder;
use glam::Vec3;
use peach_client::{Cuboid, Game, Material, MaterialPack, Mesh, MeshPart, Result, TextureAxis};
use peach_core::{Camera, Tick};
use std::path::Path;

struct Fixture {
    part: MeshPart,
    pack: MaterialPack,
}

impl Game for Fixture {
    fn scenery(&self) -> &[Cuboid] {
        &[]
    }
    fn mesh_parts(&self) -> &[MeshPart] {
        std::slice::from_ref(&self.part)
    }
    fn material_pack(&self) -> Option<&MaterialPack> {
        Some(&self.pack)
    }
    fn camera(&self) -> Camera {
        let eye = Vec3::new(2.7, 2.4, 4.);
        let direction = (Vec3::Y * 0.5 - eye).normalize();
        Camera {
            eye,
            yaw: direction.x.atan2(-direction.z),
            pitch: direction.y.asin(),
            vertical_fov: 1.06,
        }
    }
    fn tick(&mut self, _: Tick<'_>) {}
    fn reset_view(&mut self) {}
}

pub(super) fn capture(dir: &Path) -> Result<()> {
    let mut mesh = Mesh::default();
    mesh.cuboid(Cuboid {
        center: Vec3::Y * 0.5,
        size: Vec3::ONE,
        color: [180, 121, 74],
        material: Material::Wood,
    });
    let mut fixture = Fixture {
        part: MeshPart::new("wood", mesh)?,
        pack: MaterialPack::builtin("classic")?,
    };
    let mut rec = Recorder::new(dir, &fixture, 1280)?;
    for (name, axis) in [
        ("texture-y", TextureAxis::Y),
        ("texture-x", TextureAxis::X),
        ("texture-z", TextureAxis::Z),
        ("texture-restored", TextureAxis::Y),
    ] {
        fixture.part.texture_axis = axis;
        rec.take(&fixture, name)?;
        rec.depth(name)?;
    }
    drop(rec);
    fixture.part.texture_axis = TextureAxis::X;
    let mut rec = Recorder::new(dir, &fixture, 1280)?;
    rec.take(&fixture, "texture-rebuilt")?;
    rec.depth("texture-rebuilt")
}
