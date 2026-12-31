//! Editable first-person preview. The authored scene is never overwritten.
use crate::scene::{self, Block, MAX_BLOCKS, PALETTE, Scene};
use glam::{IVec3, Vec3};
use peach_client::{
    Cuboid, Cue, Game, Material, MaterialPack, Model, Overlay, Result,
    ui::{UiEvent, Widget},
};
use peach_core::{
    Button, Camera, Ray, Tick,
    character::{Character, Collider},
};
use peach_save::SaveStore;
use peach_voxel::VoxelWorld;
use serde_json::{Value, json};
use std::path::Path;

fn store(path: &Path) -> SaveStore {
    let mut dir = path.as_os_str().to_owned();
    dir.push(".saves");
    SaveStore::new(dir)
}

fn saved(path: &Path) -> Result<(Scene, Value)> {
    let save = store(path).load("world")?;
    if save.version != 1 {
        return Err("unsupported preview save version".into());
    }
    let level: Scene = serde_json::from_slice(&save.data)?;
    let mut report = scene::check(&level)?;
    report["sequence"] = json!(save.sequence);
    report["recovered"] = json!(save.recovered);
    Ok((level, report))
}

pub fn verify(path: &Path) -> Result<Value> {
    Ok(saved(path)?.1)
}

pub fn export(path: &Path, dest: &Path) -> Result<Value> {
    let (level, report) = saved(path)?;
    let file = std::fs::File::create_new(dest)?;
    serde_json::to_writer_pretty(&file, &level)?;
    file.sync_all()?;
    Ok(report)
}

#[cfg(not(target_os = "android"))]
pub fn open(path: &Path, resume: bool) -> Result<Value> {
    open_with_pack(path, resume, None)
}

#[cfg(not(target_os = "android"))]
pub fn open_with_pack(path: &Path, resume: bool, pack: Option<MaterialPack>) -> Result<Value> {
    let mut level = if resume {
        let (level, report) = saved(path)?;
        if report["recovered"] == true {
            eprintln!("Restored previous intact checkpoint");
        }
        level
    } else {
        Scene::read(path)?
    };
    if let Some(pack) = pack {
        level.material_pack = Some(pack);
    }
    peach_client::run(Preview::new(level, store(path))?)?;
    Ok(json!({"status":"passed"}))
}

pub struct Preview {
    level: Scene,
    world: VoxelWorld,
    saves: SaveStore,
    camera: Camera,
    player: Character,
    floor: Cuboid,
    models: Vec<Model>,
    colliders: Vec<Collider>,
    controls: [Widget; 3],
    material: usize,
    next: bool,
    save: bool,
    next_pack: bool,
    cues: Vec<Cue>,
    seconds: f32,
}

fn solid(cell: IVec3) -> Collider {
    let min = cell.as_vec3();
    Collider::aabb(min, min + Vec3::ONE)
}

impl Preview {
    pub fn new(level: Scene, saves: SaveStore) -> Result<Self> {
        let world = level.world()?;
        let player = Character::new(level.start());
        let [x, z] = level.size.map(|n| n as f32);
        let mut game = Self {
            level,
            world,
            saves,
            camera: Camera {
                eye: player.eye(),
                yaw: std::f32::consts::PI,
                pitch: -0.25,
                vertical_fov: 1.06,
            },
            player,
            floor: Cuboid {
                center: Vec3::new(x / 2., -0.25, z / 2.),
                size: Vec3::new(x, 0.5, z),
                color: [175, 188, 148],
                material: Material::Grass,
            },
            models: Vec::new(),
            colliders: Vec::new(),
            controls: [
                Widget::button("material", PALETTE[0].0)
                    .shortcut("Q")
                    .place([0., 0.], [16., 76.], [118., 48.]),
                Widget::button("save", "存档").shortcut("F").place(
                    [0., 0.],
                    [142., 76.],
                    [124., 48.],
                ),
                Widget::button("pack", "原始外观").place([0., 0.], [274., 76.], [140., 48.]),
            ],
            material: 0,
            next: false,
            save: false,
            next_pack: false,
            cues: Vec::new(),
            seconds: 0.,
        };
        game.rebuild();
        game.update_pack_label();
        Ok(game)
    }

    fn update_pack_label(&mut self) {
        self.controls[2].text = self
            .level
            .material_pack
            .as_ref()
            .map_or("原始外观", MaterialPack::name)
            .to_owned()
            .into();
    }

    /// A presentation-only replacement: block ids, colliders and mesh revisions stay intact.
    pub fn set_material_pack(&mut self, pack: Option<MaterialPack>) {
        self.level.material_pack = pack;
        self.update_pack_label();
        self.controls[1].text = "未保存".into();
    }

    fn cycle_pack(&mut self) {
        let ids = peach_client::material_pack::BUILTIN_IDS;
        let next = self
            .level
            .material_pack
            .as_ref()
            .and_then(|p| ids.iter().position(|id| *id == p.id()))
            .map_or(0, |i| i + 1);
        let pack = ids
            .get(next)
            .map(|id| MaterialPack::builtin(id).expect("validated builtin material pack"));
        self.set_material_pack(pack);
    }

    fn rebuild(&mut self) {
        let [x, z] = self.level.size.map(|n| n as f32);
        let wall = |x1, z1, x2, z2| Collider::aabb(Vec3::new(x1, 0., z1), Vec3::new(x2, 24., z2));
        self.colliders.clear();
        self.colliders.extend([
            Collider::aabb(Vec3::new(0., -0.5, 0.), Vec3::new(x, 0., z)),
            wall(-1., 0., 0., z),
            wall(x, 0., x + 1., z),
            wall(0., -1., x, 0.),
            wall(0., z, x, z + 1.),
        ]);
        self.colliders.extend(
            self.level
                .blocks
                .iter()
                .map(|b| solid(IVec3::from_array(b.cell))),
        );
        self.models.clear();
        if !self.level.blocks.is_empty() {
            self.models
                .push(Model::new("sandbox/world", scene::terrain(&self.world)));
        }
    }

    fn target(&self, place: bool) -> Option<IVec3> {
        let ray = Ray::new(self.camera.eye, self.camera.direction(), 6.)?;
        if let Some(hit) = self.world.raycast(&ray) {
            return Some(if place {
                hit.cell + hit.hit.normal.as_ivec3()
            } else {
                hit.cell
            });
        }
        if place && ray.direction().y < 0. {
            let d = -ray.origin().y / ray.direction().y;
            if (0.0..=ray.limit()).contains(&d) {
                return Some(
                    (ray.origin() + d * ray.direction())
                        .with_y(0.)
                        .floor()
                        .as_ivec3(),
                );
            }
        }
        None
    }

    fn edit(&mut self, pos: IVec3, place: bool) -> bool {
        let cell = pos.to_array();
        if !self.level.editable(cell) {
            return false;
        }
        let block = if place {
            if self.world.get(pos) != 0
                || self.level.blocks.len() >= MAX_BLOCKS
                || solid(pos).overlaps(self.player.feet)
            {
                return false;
            }
            let block = self.material as u16 + 1;
            self.level.blocks.push(Block { cell, block });
            block
        } else {
            let Some(i) = self.level.blocks.iter().position(|b| b.cell == cell) else {
                return false;
            };
            self.level.blocks.swap_remove(i);
            0
        };
        self.world.set(pos, block);
        self.rebuild();
        self.cues.push(if place { Cue::Wood } else { Cue::Off });
        self.controls[1].text = "未保存".into();
        true
    }

    fn persist(&self) -> Result<u64> {
        Ok(self
            .saves
            .save("world", 1, &serde_json::to_vec(&self.level)?)?)
    }
}

impl Game for Preview {
    fn title(&self) -> &'static str {
        "PeachCore · 编辑器预览"
    }
    fn first_person(&self) -> bool {
        true
    }
    fn scenery(&self) -> &[Cuboid] {
        std::slice::from_ref(&self.floor)
    }
    fn models(&self) -> &[Model] {
        &self.models
    }
    fn material_pack(&self) -> Option<&MaterialPack> {
        self.level.material_pack.as_ref()
    }
    fn geometry_revision(&self) -> u64 {
        self.world.version()
    }
    fn camera(&self) -> Camera {
        self.camera
    }
    fn time(&self) -> f32 {
        self.seconds
    }
    fn reset_view(&mut self) {
        self.player = Character::new(self.level.start());
        self.camera.eye = self.player.eye();
        self.camera.yaw = std::f32::consts::PI;
        self.camera.pitch = -0.25;
    }
    fn overlay(&self) -> Overlay {
        Overlay {
            objective: "左键拆除  右键放置",
            touch_objective: Some("对准方块或地面后点按操作"),
            action_labels: &[
                (Button::Primary, "拆除"),
                (Button::Secondary, "放置"),
                (Button::Reload, "复位"),
                (Button::SwitchWeapon, "换材"),
            ],
            ..Overlay::default()
        }
    }
    fn sounds(&self) -> &[Cue] {
        &self.cues
    }
    fn widgets(&self) -> &[Widget] {
        &self.controls
    }
    fn ui_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Click("material") => self.next = true,
            UiEvent::Click("save") => self.save = true,
            UiEvent::Click("pack") => self.next_pack = true,
            _ => {}
        }
    }
    fn tick(&mut self, step: Tick<'_>) {
        self.cues.clear();
        self.seconds = step.number as f32 * Tick::SECONDS;
        let input = step.input;
        if std::mem::take(&mut self.next_pack) {
            self.cycle_pack();
        }
        self.camera.yaw += input.look.x;
        self.camera.pitch = (self.camera.pitch - input.look.y).clamp(-1.55, 1.55);
        self.player.step(
            input.movement(),
            self.camera.yaw,
            input.pressed(Button::Jump),
            &self.colliders,
        );
        self.camera.eye = self.player.eye();
        if input.pressed(Button::Reload) {
            self.reset_view();
        }
        if std::mem::take(&mut self.next) || input.pressed(Button::SwitchWeapon) {
            self.material = (self.material + 1) % PALETTE.len();
            self.controls[0].text = PALETTE[self.material].0.into();
        }
        let place = input.pressed(Button::Secondary);
        if (place || input.pressed(Button::Primary))
            && let Some(cell) = self.target(place)
        {
            self.edit(cell, place);
        }
        if std::mem::take(&mut self.save) || input.pressed(Button::Interact) {
            self.controls[1].text = match self.persist() {
                Ok(_) => "已保存".into(),
                Err(error) => {
                    eprintln!("Save failed: {error}");
                    "保存失败".into()
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_change_visible_faces_collision_selection_and_disk_together() {
        let root = std::env::temp_dir().join(format!("peach-preview-{}", std::process::id()));
        let path = root.join("test.json");
        let level = serde_json::from_value(
            json!({"schema":"peach.scene/1","size":[5,5],"spawn":[1,1],"blocks":[]}),
        )
        .unwrap();
        let mut game = Preview::new(level, store(&path)).unwrap();
        game.camera.pitch = -0.6;
        let cell = game.target(true).unwrap();
        assert!(!game.edit(IVec3::new(1, 0, 1), true));
        assert!(game.edit(cell, true));
        assert!(!game.edit(cell, true));
        assert_eq!(game.target(false), Some(cell));
        assert_eq!(game.colliders.len(), 6);
        assert_eq!(game.models()[0].mesh.indices.len(), 36);
        let revision = game.geometry_revision();
        let camera = game.camera();
        let mesh = game.models()[0].mesh.clone();
        game.set_material_pack(Some(MaterialPack::builtin("ink").unwrap()));
        assert_eq!(game.geometry_revision(), revision);
        assert_eq!(game.models()[0].mesh.vertices, mesh.vertices);
        assert_eq!(game.models()[0].mesh.indices, mesh.indices);
        assert_eq!(game.camera(), camera);
        assert_eq!(game.colliders.len(), 6);
        assert_eq!(game.target(false), Some(cell));
        game.persist().unwrap();
        assert!(game.edit(cell, false));
        assert!(game.geometry_revision() > revision);
        assert!(game.models().is_empty());
        assert_eq!(game.colliders.len(), 5);
        assert_eq!(game.target(false), None);
        let (loaded, report) = saved(&path).unwrap();
        assert_eq!(report["faces"], 6);
        assert_eq!(loaded.material_pack.as_ref().unwrap().id(), "ink");
        assert_eq!(loaded.world().unwrap().get(cell), 1);
        let exported = root.join("edit.json");
        export(&path, &exported).unwrap();
        assert_eq!(
            Scene::read(&exported).unwrap().world().unwrap().get(cell),
            1
        );
        assert!(export(&path, &exported).is_err());
        assert_eq!(
            Scene::read(&exported).unwrap().material_pack.unwrap().id(),
            "ink"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
