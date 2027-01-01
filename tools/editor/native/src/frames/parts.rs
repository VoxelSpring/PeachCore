//! Compare independently updated parts with the unculled, freshly uploaded model path.
use super::Recorder;
use glam::Vec3;
use peach_client::{Cuboid, Game, Material, Mesh, MeshPart, Model, Result};
use peach_core::{Camera, Tick};
use std::path::Path;

struct Fixture {
    floor: [Cuboid; 1],
    parts: Vec<MeshPart>,
    models: Vec<Model>,
}

impl Game for Fixture {
    fn scenery(&self) -> &[Cuboid] {
        &self.floor
    }
    fn mesh_parts(&self) -> &[MeshPart] {
        &self.parts
    }
    fn models(&self) -> &[Model] {
        &self.models
    }
    fn tick(&mut self, _: Tick<'_>) {}
    fn reset_view(&mut self) {}
    fn camera(&self) -> Camera {
        Camera {
            eye: Vec3::new(0., 2., 5.),
            yaw: 0.,
            pitch: -0.35,
            vertical_fov: 1.06,
        }
    }
}

fn cubes(count: usize, offset: Vec3, color: [u8; 3]) -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..count {
        mesh.cuboid(Cuboid {
            center: offset + Vec3::new(-2. + (i % 4) as f32 * 0.7, 0.6, -((i / 4) as f32)),
            size: Vec3::splat(0.6),
            color,
            material: Material::Stone,
        });
    }
    mesh
}

fn reference(dir: &Path, fixture: &Fixture, name: &str, camera: Camera) -> Result<()> {
    let mut models = Vec::new();
    for (i, part) in fixture.parts.iter().enumerate() {
        let mut model = Model::new(["a", "b", "c", "d"][i], part.mesh().clone());
        model.translation = part.translation;
        model.visible = part.visible;
        models.push(model);
    }
    let reference = Fixture {
        floor: fixture.floor,
        parts: Vec::new(),
        models,
    };
    let mut recorder = Recorder::new(dir, &reference, 1280)?;
    recorder.capture_at(&reference, &format!("{name}-reference"), camera, 0.)?;
    recorder.depth(&format!("{name}-reference"))
}

fn take(rec: &mut Recorder<'_>, fixture: &Fixture, name: &str) -> Result<()> {
    rec.take(fixture, name)?;
    rec.depth(name)?;
    reference(rec.dir, fixture, name, fixture.camera())
}

pub(super) fn capture(dir: &Path) -> Result<()> {
    let original = MeshPart::new("a", cubes(1, Vec3::ZERO, [160, 110, 70]))?;
    let mut caster_mesh = Mesh::default();
    caster_mesh.cuboid(Cuboid {
        center: Vec3::new(-0.39, 0.38, -1.) * (8. / 0.38),
        size: Vec3::splat(1.2),
        color: [90; 3],
        material: Material::Stone,
    });
    let caster = MeshPart::new("b", caster_mesh)?;
    let mut distant = MeshPart::new("c", original.mesh().clone())?;
    distant.translation = Vec3::X * 1000.;
    let mut hidden = MeshPart::new("d", original.mesh().clone())?;
    hidden.visible = false;
    let mut fixture = Fixture {
        floor: [Cuboid {
            center: Vec3::new(0., -0.15, -10.),
            size: Vec3::new(20., 0.3, 50.),
            color: [130; 3],
            material: Material::Matte,
        }],
        parts: vec![original.clone(), caster, distant, hidden],
        models: Vec::new(),
    };
    let mut rec = Recorder::new(dir, &fixture, 1280)?;
    take(&mut rec, &fixture, "parts-before")?;
    fixture.parts[0] = MeshPart::new("a", cubes(1, Vec3::ZERO, [70, 140, 180]))?;
    take(&mut rec, &fixture, "parts-rewritten")?;
    let mut triangle = Mesh::default();
    triangle.triangle(
        [
            Vec3::new(-2., 0., 0.),
            Vec3::new(-1., 0., 0.),
            Vec3::new(-2., 1., 0.),
        ],
        [70, 140, 180],
        Material::Stone,
    );
    fixture.parts[0] = MeshPart::new("a", triangle)?;
    take(&mut rec, &fixture, "parts-shrunk")?;
    fixture.parts[0] = MeshPart::new("a", cubes(8, Vec3::ZERO, [70, 140, 180]))?;
    take(&mut rec, &fixture, "parts-grown")?;
    fixture.parts[0] = MeshPart::new("a", cubes(8, Vec3::X * 1000., [70, 140, 180]))?;
    take(&mut rec, &fixture, "parts-outside")?;
    fixture.parts[0].translation = Vec3::NEG_X * 1000.;
    take(&mut rec, &fixture, "parts-translated")?;
    fixture.parts[0].visible = false;
    take(&mut rec, &fixture, "parts-hidden")?;
    fixture.parts[0] = original.clone();
    take(&mut rec, &fixture, "parts-restored")?;
    fixture.parts.remove(0);
    take(&mut rec, &fixture, "parts-removed")?;
    fixture.parts.insert(0, original);
    take(&mut rec, &fixture, "parts-readded")?;
    let mut camera = fixture.camera();
    camera.yaw = std::f32::consts::PI;
    rec.capture_at(&fixture, "parts-turned", camera, 0.)?;
    rec.depth("parts-turned")?;
    reference(dir, &fixture, "parts-turned", camera)?;
    take(&mut rec, &fixture, "parts-returned")?;
    // Removing a caster outside the view must still change its visible shadow.
    fixture.parts.remove(1);
    take(&mut rec, &fixture, "parts-no-caster")
}
