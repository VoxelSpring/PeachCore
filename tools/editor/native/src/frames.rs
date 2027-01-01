//! Render the editor preview through the regular engine path.
use crate::source;
use peach_client::{FrameRate, Game, Hud, Offscreen, Result};
use peach_core::{Action, Button, Camera, Clock};
use serde_json::{Value, json};
use std::{fs, path::Path};
mod parts;
mod probe;
mod texture_axis;
mod texture_orientation;

const HEIGHT: u32 = 720;

struct Recorder<'a> {
    dir: &'a Path,
    width: u32,
    gpu: Offscreen,
    hud: Hud,
}

fn write(dir: &Path, name: &str, value: &Value) -> Result<()> {
    fs::write(
        dir.join(format!("{name}.json")),
        serde_json::to_vec_pretty(value)?,
    )?;
    Ok(())
}

impl<'a> Recorder<'a> {
    fn new(dir: &'a Path, game: &impl Game, width: u32) -> Result<Self> {
        let gpu = Offscreen::new(game, width, HEIGHT)?;
        Ok(Self {
            dir,
            width,
            gpu,
            hud: Hud::default(),
        })
    }

    fn take(&mut self, game: &impl Game, name: &str) -> Result<()> {
        self.hud.overlay = game.overlay();
        self.hud.first_person = game.first_person();
        self.capture_hud(game, name)
    }

    fn capture_hud(&mut self, game: &impl Game, name: &str) -> Result<()> {
        self.capture_at(game, name, game.camera(), game.time())
    }

    fn capture_at(
        &mut self,
        game: &impl Game,
        name: &str,
        camera: Camera,
        time: f32,
    ) -> Result<()> {
        let pixels = self.gpu.frame_at(game, camera, &self.hud, time)?;
        let stats = self.gpu.stats();
        fs::write(self.dir.join(format!("{name}.rgba")), pixels)?;
        let layout: Value = serde_json::from_str(&self.hud.layout_with_widgets_json(
            self.width,
            HEIGHT,
            game.widgets(),
        ))?;
        let aspect = self.width as f32 / HEIGHT as f32;
        write(
            self.dir,
            name,
            &json!({
                "schema":"peach.frame/1","name":name,"commit":source(),"scene":game.title(),
                "eye_m":camera.eye.to_array(),"yaw_rad":camera.yaw,"pitch_rad":camera.pitch,
                "vertical_fov":camera.vertical_fov,"view_projection":camera.view_projection(aspect).to_cols_array(),
                "time_s":time,"exposure":1.,"lights":game.lights().iter().map(|l|l.key).collect::<Vec<_>>(),
                "material_pack":game.material_pack().map(|p|json!({"id":p.id(),"mask":p.mask()})),
                "layout":layout,"stats":{"frame":stats.frames,"frame_ms":stats.frame_ms,"gpu_ms":stats.gpu_ms,
                    "part_uploads":stats.part_uploads,"part_bytes":stats.part_bytes,"part_count":stats.part_count,
                    "part_buffer_allocations":stats.part_buffer_allocations,"part_buffer_reuses":stats.part_buffer_reuses,
                    "part_draws":stats.part_draws,"part_culled":stats.part_culled,
                    "static_uploads":stats.static_uploads,"static_bytes":stats.static_bytes,
                    "dynamic_uploads":stats.dynamic_uploads,"dynamic_bytes":stats.dynamic_bytes,
                    "glyph_uploads":stats.glyph_uploads,"material_uploads":stats.material_uploads,"material_bytes":stats.material_bytes}
            }),
        )
    }

    fn depth(&self, name: &str) -> Result<()> {
        fs::write(
            self.dir.join(format!("{name}-depth.rgba")),
            self.gpu.depth_rgba()?,
        )?;
        Ok(())
    }
}

fn preview(dir: &Path) -> Result<()> {
    let level = serde_json::from_str(include_str!("../../demo.json"))?;
    let mut game = crate::preview::Preview::new(level, peach_save::SaveStore::new(dir))?;
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "preview-spawn")?;
    let mut clock = Clock::default();
    clock.push(at(0), Action::Look(glam::Vec2::new(0., 0.35)));
    clock.advance(at(1), |step| game.tick(step));
    rec.take(&game, "preview-before")?;
    rec.depth("preview-before")?;
    clock.push(at(1), Action::Key(Button::Secondary, true));
    clock.advance(at(2), |step| game.tick(step));
    rec.take(&game, "preview-placed")?;
    rec.depth("preview-placed")?;
    clock.push(at(2), Action::Key(Button::Secondary, false));
    clock.push(at(2), Action::Key(Button::Primary, true));
    clock.advance(at(3), |step| game.tick(step));
    rec.take(&game, "preview-removed")?;
    rec.depth("preview-removed")?;
    rec.hud.touch = true;
    rec.take(&game, "preview-touch")
}

fn material_packs(dir: &Path) -> Result<()> {
    let level = serde_json::from_str(include_str!("../../demo.json"))?;
    let mut game = crate::preview::Preview::new(level, peach_save::SaveStore::new(dir))?;
    game.set_material_pack(None);
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "pack-legacy")?;
    rec.depth("pack-legacy")?;
    for id in peach_client::material_pack::BUILTIN_IDS {
        game.set_material_pack(Some(peach_client::MaterialPack::builtin(id)?));
        rec.take(&game, &format!("pack-{id}"))?;
        rec.depth(&format!("pack-{id}"))?;
    }
    rec.take(&game, "pack-repeat")?;
    // Same id, different bytes: the cache must publish the new texture.
    let mut custom = serde_json::to_value(game.material_pack().unwrap())?;
    custom["materials"][2]["palette"][0] = json!([220, 90, 190]);
    game.set_material_pack(Some(serde_json::from_value(custom)?));
    rec.take(&game, "pack-custom")?;
    drop(rec);
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "pack-rebuilt")?;
    game.set_material_pack(None);
    rec.take(&game, "pack-restored")
}

fn at(tick: u64) -> std::time::Duration {
    std::time::Duration::from_nanos((tick * 1_000_000_000).div_ceil(u64::from(peach_core::HZ)))
}

fn interface(dir: &Path) -> Result<()> {
    let scene = serde_json::from_str(include_str!("../../demo.json"))?;
    let game = crate::preview::Preview::new(scene, peach_save::SaveStore::new(dir))?;
    for width in [1280, 1600] {
        let mut rec = Recorder::new(dir, &game, width)?;
        rec.hud.touch = width == 1600;
        rec.take(
            &game,
            if width == 1280 {
                "editor-desktop"
            } else {
                "editor-touch"
            },
        )?;
        rec.hud.paused = true;
        let name = if width == 1280 {
            "settings"
        } else {
            "settings-touch"
        };
        rec.take(&game, name)?;
        rec.hud.ui_scale = 1.25;
        rec.take(&game, &format!("{name}-large"))?;
        rec.hud.ui_scale = 1.;
        rec.hud.frame_rate = FrameRate::Fps60;
        rec.take(&game, &format!("{name}-60"))?;
        rec.hud.frame_rate = FrameRate::Fps120;
        rec.hud.paused = false;
        rec.hud.color_chart = true;
        rec.take(&game, &format!("swatches-{width}"))?;
        rec.hud.color_chart = false;
        rec.hud.low_quality = true;
        rec.take(&game, &format!("preview-low-{width}"))?;
    }
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.hud.overlay = game.overlay();
    rec.hud.first_person = game.first_person();
    rec.hud.overlay.objective = "王喆的招牌 · 龘龍𰻞麵
𠮷野 桜 한글 Hello 🍑";
    rec.capture_hud(&game, "text-coverage")?;
    rec.capture_hud(&game, "text-repeat")
}

fn high_refresh(dir: &Path) -> Result<()> {
    let scene = serde_json::from_str(include_str!("../../demo.json"))?;
    let game = crate::preview::Preview::new(scene, peach_save::SaveStore::new(dir))?;
    let mut rec = Recorder::new(dir, &game, 1280)?;
    let camera = game.camera();
    for (name, time) in [
        ("refresh-start", 1.),
        ("refresh-half", 1. + 1. / 120.),
        ("refresh-next", 1. + 1. / 60.),
        ("refresh-held", 1. + 1. / 60.),
    ] {
        rec.capture_at(&game, name, camera, time)?;
    }
    Ok(())
}

fn incremental(dir: &Path) -> Result<()> {
    let scene = serde_json::from_value(json!({
        "schema":"peach.scene/1","size":[64,32],"spawn":[14,2],
        "blocks":[{"cell":[14,0,5],"block":1},{"cell":[15,0,5],"block":1},{"cell":[16,0,5],"block":1},{"cell":[48,0,5],"block":1}]
    }))?;
    let mut game = crate::preview::Preview::new(scene, peach_save::SaveStore::new(dir))?;
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "chunk-before")?;
    rec.depth("chunk-before")?;
    assert!(game.edit(glam::IVec3::new(15, 0, 5), false));
    rec.take(&game, "chunk-removed")?;
    rec.depth("chunk-removed")?;
    assert!(game.edit(glam::IVec3::new(15, 0, 5), true));
    rec.take(&game, "chunk-restored")?;
    rec.depth("chunk-restored")?;
    drop(rec);
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "chunk-rebuilt")?;
    let scene = serde_json::from_str(include_str!("../../objects-demo.json"))?;
    let mut game = crate::preview::Preview::new(scene, peach_save::SaveStore::new(dir))?;
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "objects-light-on")?;
    rec.depth("objects-light-on")?;
    game.disable_lights();
    rec.take(&game, "objects-light-off")?;
    rec.depth("objects-light-off")
}

pub fn capture(dir: &Path) -> Result<Value> {
    fs::create_dir_all(dir)?;
    preview(dir)?;
    material_packs(dir)?;
    interface(dir)?;
    high_refresh(dir)?;
    incremental(dir)?;
    probe::capture(dir)?;
    parts::capture(dir)?;
    texture_axis::capture(dir)?;
    texture_orientation::capture(dir)?;
    Ok(json!({"status":"passed","commit":source(),"directory":dir}))
}
