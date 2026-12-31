//! Editable first-person preview. The authored scene is never overwritten.
use crate::scene::{self, Block, MAX_BLOCKS, PALETTE, Scene};
use glam::{IVec3, Vec3};
use peach_client::{
    Cuboid, Cue, Game, Material, MaterialPack, MeshPart, Overlay, PointLight, Result,
    ui::{UiEvent, Widget},
};
use peach_core::{
    Button, Camera, Ray, Tick,
    character::{Character, Collider},
};
use peach_save::SaveStore;
use peach_voxel::{CHUNK_SIZE, VoxelWorld};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, time::Instant};

#[derive(Default, Clone, Copy)]
pub struct PreviewStats {
    pub rebuilt_chunks: u64,
    pub rebuild_ms: f64,
}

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
    parts: Vec<MeshPart>,
    objects: crate::objects::Objects,
    chunks: BTreeMap<[i32; 3], MeshPart>,
    chunk_colliders: BTreeMap<[i32; 3], Vec<Collider>>,
    stats: PreviewStats,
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
        let objects = level.objects()?;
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
            parts: Vec::new(),
            objects,
            chunks: BTreeMap::new(),
            chunk_colliders: BTreeMap::new(),
            stats: PreviewStats::default(),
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
        game.rebuild_bounds();
        let keys: Vec<_> = game.world.chunk_keys().collect();
        for key in keys {
            game.rebuild_chunk(key);
        }
        game.publish_parts();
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

    fn rebuild_bounds(&mut self) {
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
        self.colliders.extend(&self.objects.colliders);
    }

    fn rebuild_chunk(&mut self, key: IVec3) {
        let start = Instant::now();
        let mesh = scene::terrain_chunk(&self.world, key);
        if mesh.indices.is_empty() {
            self.chunks.remove(&key.to_array());
        } else {
            let mut part = MeshPart::new(format!("terrain/{}/{}/{}", key.x, key.y, key.z), mesh)
                .expect("voxel faces form a valid mesh");
            part.translation = (key * CHUNK_SIZE).as_vec3();
            self.chunks.insert(key.to_array(), part);
        }
        let cells: Vec<_> = self
            .world
            .cells_in_chunk(key)
            .map(|(cell, _)| solid(cell))
            .collect();
        if cells.is_empty() {
            self.chunk_colliders.remove(&key.to_array());
        } else {
            self.chunk_colliders.insert(key.to_array(), cells);
        }
        self.stats.rebuilt_chunks += 1;
        self.stats.rebuild_ms += start.elapsed().as_secs_f64() * 1000.;
    }

    fn publish_parts(&mut self) {
        self.parts = self.chunks.values().cloned().collect();
        self.parts.extend(self.objects.parts.iter().cloned());
    }

    pub fn stats(&self) -> PreviewStats {
        self.stats
    }
    pub(crate) fn disable_lights(&mut self) {
        self.objects.lights.clear();
    }

    fn nearby_colliders(&self) -> Vec<Collider> {
        let mut colliders = self.colliders.clone();
        // A conservative broad phase around a capsule's next fixed step.
        let min = (self.player.feet - Vec3::splat(2.))
            .floor()
            .as_ivec3()
            .div_euclid(IVec3::splat(CHUNK_SIZE));
        let max = (self.player.feet + Vec3::new(2., 4., 2.))
            .floor()
            .as_ivec3()
            .div_euclid(IVec3::splat(CHUNK_SIZE));
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    if let Some(chunk) = self.chunk_colliders.get(&[x, y, z]) {
                        colliders.extend(chunk);
                    }
                }
            }
        }
        colliders
    }

    fn target(&self, place: bool) -> Option<IVec3> {
        let ray = Ray::new(self.camera.eye, self.camera.direction(), 6.)?;
        let obstruction = self
            .objects
            .colliders
            .iter()
            .filter_map(|c| c.raycast(&ray))
            .map(|h| h.distance)
            .min_by(f32::total_cmp)
            .unwrap_or(f32::INFINITY);
        if let Some(hit) = self.world.raycast(&ray) {
            if obstruction < hit.hit.distance {
                return None;
            }
            return Some(if place {
                hit.cell + hit.hit.normal.as_ivec3()
            } else {
                hit.cell
            });
        }
        if place && ray.direction().y < 0. {
            let d = -ray.origin().y / ray.direction().y;
            if (0.0..=ray.limit()).contains(&d) && d < obstruction {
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

    pub(crate) fn edit(&mut self, pos: IVec3, place: bool) -> bool {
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
        let chunk = pos.div_euclid(IVec3::splat(CHUNK_SIZE));
        self.rebuild_chunk(chunk);
        for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
            for direction in [-1, 1] {
                let neighbor = (pos + axis * direction).div_euclid(IVec3::splat(CHUNK_SIZE));
                if neighbor != chunk && self.world.cells_in_chunk(neighbor).next().is_some() {
                    self.rebuild_chunk(neighbor);
                }
            }
        }
        self.publish_parts();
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
    fn mesh_parts(&self) -> &[MeshPart] {
        &self.parts
    }
    fn lights(&self) -> &[PointLight] {
        &self.objects.lights
    }
    fn material_pack(&self) -> Option<&MaterialPack> {
        self.level.material_pack.as_ref()
    }
    fn geometry_revision(&self) -> u64 {
        0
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
        let colliders = self.nearby_colliders();
        self.player.step(
            input.movement(),
            self.camera.yaw,
            input.pressed(Button::Jump),
            &colliders,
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
    fn saves_and_exports_keep_model_geometry_and_point_lights() {
        let root =
            std::env::temp_dir().join(format!("peach-preview-objects-{}", std::process::id()));
        let path = root.join("scene.json");
        let scene: Scene = serde_json::from_str(include_str!("../../objects-demo.json")).unwrap();
        let expected = serde_json::to_value(&scene).unwrap();
        let game = Preview::new(scene, store(&path)).unwrap();
        game.persist().unwrap();
        let (loaded, report) = saved(&path).unwrap();
        assert_eq!(report["models"], 1);
        assert_eq!(report["lights"], 1);
        assert_eq!(serde_json::to_value(loaded).unwrap(), expected);
        let dest = root.join("export.json");
        export(&path, &dest).unwrap();
        assert_eq!(
            serde_json::to_value(Scene::read(&dest).unwrap()).unwrap(),
            expected
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn edits_rebuild_only_the_chunk_and_occupied_boundary_neighbors() {
        let scene = serde_json::from_value(json!({
            "schema":"peach.scene/1","size":[64,32],"spawn":[1,1],
            "blocks":[{"cell":[15,0,4],"block":1},{"cell":[16,0,4],"block":1},{"cell":[48,0,4],"block":1}]
        })).unwrap();
        let mut game = Preview::new(scene, SaveStore::new(std::env::temp_dir())).unwrap();
        let far = game.chunks[&[3, 0, 0]].revision();
        let before = game.stats.rebuilt_chunks;
        assert!(game.edit(IVec3::new(14, 0, 4), true));
        assert_eq!(game.stats.rebuilt_chunks - before, 1);
        let before = game.stats.rebuilt_chunks;
        assert!(game.edit(IVec3::new(15, 0, 4), false));
        assert_eq!(game.stats.rebuilt_chunks - before, 2);
        assert_eq!(game.chunks[&[3, 0, 0]].revision(), far);
        assert_eq!(game.chunk_colliders[&[1, 0, 0]].len(), 1);
        assert_eq!(game.geometry_revision(), 0);
        let chunk_faces: usize = game.parts.iter().map(|p| p.mesh().indices.len()).sum();
        assert_eq!(chunk_faces, scene::terrain(&game.world).indices.len());
    }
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
        assert_eq!(game.nearby_colliders().len(), 6);
        assert_eq!(game.mesh_parts()[0].mesh().indices.len(), 36);
        let revision = game.geometry_revision();
        let camera = game.camera();
        let mesh = game.mesh_parts()[0].mesh().clone();
        game.set_material_pack(Some(MaterialPack::builtin("ink").unwrap()));
        assert_eq!(game.geometry_revision(), revision);
        assert_eq!(game.mesh_parts()[0].mesh().vertices, mesh.vertices);
        assert_eq!(game.mesh_parts()[0].mesh().indices, mesh.indices);
        assert_eq!(game.camera(), camera);
        assert_eq!(game.nearby_colliders().len(), 6);
        assert_eq!(game.target(false), Some(cell));
        game.persist().unwrap();
        assert!(game.edit(cell, false));
        assert_eq!(game.geometry_revision(), revision);
        assert!(game.mesh_parts().is_empty());
        assert_eq!(game.nearby_colliders().len(), 5);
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
