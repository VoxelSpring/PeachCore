//! Matched captures. Keep one device across state changes and destroy it
//! explicitly while the lamp is off, without reconstructing the game.
use super::{LAMP_CASE, replay, source};
use peach_client::{Game, Hud, Offscreen, Result};
use peach_core::{Action, Button, Clock};
use range::RangeGame;
use serde_json::{Value, json};
use sprout::{Valley, content, preset};
use std::{fs, path::Path};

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
        let camera = game.camera();
        let pixels = self.gpu.frame(game, camera, &self.hud)?;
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
                "time_s":game.time(),"exposure":1.,"lights":game.lights().iter().map(|l|l.key).collect::<Vec<_>>(),
                "material_pack":game.material_pack().map(|p|json!({"id":p.id(),"mask":p.mask()})),
                "layout":layout,"stats":{"frame":stats.frames,"frame_ms":stats.frame_ms,"gpu_ms":stats.gpu_ms,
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

fn lamp(dir: &Path) -> Result<()> {
    let mut game = Valley::default();
    let mut clock = Clock::default();
    game.freeze_time(true);
    game.select_view(2);
    let mut recorder = Recorder::new(dir, &game, 1280)?;
    recorder.take(&game, "lamp-before")?;
    let mut trace = vec![replay::lamp_snapshot(&game)];
    for (i, down) in [(0, true), (30, false), (31, true)] {
        clock.push(replay::at(i), Action::Key(Button::Interact, down));
    }
    for i in 0..=31 {
        clock.advance(replay::at(i + 1), |step| game.tick(step));
        let mut row = replay::lamp_snapshot(&game);
        row["tick"] = json!(i);
        trace.push(row);
        match i {
            0 => recorder.take(&game, "lamp-after")?,
            29 => {
                recorder.take(&game, "lamp-held")?;
                drop(recorder);
                recorder = Recorder::new(dir, &game, 1280)?;
                recorder.take(&game, "lamp-rebuilt")?;
                recorder.hud.touch = true;
                recorder.take(&game, "lamp-touch-off")?;
                recorder.hud.touch = false;
            }
            31 => {
                recorder.take(&game, "lamp-restored")?;
                recorder.hud.touch = true;
                recorder.take(&game, "lamp-touch-on")?;
            }
            _ => {}
        }
    }
    write(
        dir,
        "state",
        &json!({"case":"W1-01","commit":source(),"trace":trace}),
    )?;
    // Repeat at the wide view so both near lamps appear in the same image.
    recorder.hud.touch = false;
    game.select_view(1);
    recorder.take(&game, "bridge-on")?;
    game.select_view(2);
    clock.push(replay::at(32), Action::Key(Button::Interact, false));
    clock.push(replay::at(33), Action::Key(Button::Interact, true));
    clock.advance(replay::at(34), |step| game.tick(step));
    game.select_view(1);
    recorder.take(&game, "bridge-off")?;
    Ok(())
}

fn valley(dir: &Path) -> Result<()> {
    let mut game = Valley::default();
    for width in [1280, 1600] {
        let mut recorder = Recorder::new(dir, &game, width)?;
        for id in ['A', 'B', 'C', 'D'] {
            game.set_view(preset(id).unwrap());
            for quality in ["high", "low"] {
                recorder.hud.low_quality = quality == "low";
                for input in ["desktop", "touch"] {
                    recorder.hud.touch = input == "touch";
                    let name = match (id, quality, input, width) {
                        ('A', "high", "desktop", 1280) => String::from("desktop"),
                        ('A', "high", "touch", 1600) => String::from("touch"),
                        _ => format!("valley-{id}-{quality}-{input}-{width}"),
                    };
                    recorder.take(&game, &name)?;
                    if input == "desktop" {
                        recorder.depth(&name)?;
                    }
                }
            }
        }
        game.select_view(1);
        recorder.hud.low_quality = false;
        recorder.hud.touch = width == 1600;
        recorder.hud.paused = true;
        recorder.take(
            &game,
            if width == 1280 {
                "settings"
            } else {
                "settings-touch"
            },
        )?;
        recorder.hud.ui_scale = 1.25;
        recorder.take(
            &game,
            if width == 1280 {
                "settings-large"
            } else {
                "settings-touch-large"
            },
        )?;
        recorder.hud.ui_scale = 1.;
        recorder.hud.paused = false;
        recorder.hud.color_chart = true;
        recorder.take(&game, &format!("swatches-{width}"))?;
    }
    let mut rec = Recorder::new(dir, &game, 1280)?;
    game.select_view(3);
    let mut clock = Clock::default();
    rec.take(&game, "water-0")?;
    for i in 1..=60 {
        clock.advance(replay::at(i), |step| game.tick(step));
        if i == 30 || i == 60 {
            rec.take(&game, &format!("water-{i}"))?;
        }
    }
    rec.hud.paused = true;
    rec.take(&game, "water-paused")?;
    rec.take(&game, "water-paused-repeat")?;
    rec.hud.paused = false;
    rec.take(&game, "water-resumed")?;
    let mut camera = game.camera();
    camera.eye.x += 0.1;
    game.set_view(camera);
    rec.take(&game, "water-strafe")?;
    drop(rec);
    // Validate a real alternate resource with otherwise identical transforms.
    let mut game = Valley::default();
    game.select_view(2);
    content::replace_paper(
        &mut game,
        include_str!("../../../samples/sprout/content/materials/plum.palette"),
    )?;
    Recorder::new(dir, &game, 1280)?.take(&game, "paper-plum")
}

fn range(dir: &Path) -> Result<()> {
    let game = RangeGame::default();
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "range-spawn")?;
    rec.depth("range-spawn")?;
    // Display a sample player message without changing the simulation or replay.
    rec.hud.overlay.objective = "王喆的招牌 · 龘龍𰻞麵\n𠮷野 桜 한글 Hello 🍑";
    rec.capture_hud(&game, "player-text")?;
    let trace = replay::train(|world, tick| {
        let name = match tick {
            0 => "range-cover",
            5 => "range-chips",
            59 => "range-aim",
            60 => "range-hit",
            100 => "range-reload",
            151 => "range-track",
            181 => "range-moving",
            193 => "range-results",
            194 => "range-retry",
            _ => return Ok(()),
        };
        rec.take(world, name)?;
        if matches!(tick, 59 | 151 | 193) {
            rec.hud.touch = true;
            rec.take(world, &format!("{name}-touch"))?;
            rec.hud.touch = false;
        }
        Ok(())
    })?;
    write(dir, "range-steps", &trace)
}

fn sandbox(dir: &Path) -> Result<()> {
    let level = serde_json::from_str(include_str!("../../editor/demo.json"))?;
    let mut game = crate::sandbox::Sandbox::new(level, peach_save::SaveStore::new(dir))?;
    let mut rec = Recorder::new(dir, &game, 1280)?;
    rec.take(&game, "sandbox-spawn")?;
    let mut clock = Clock::default();
    clock.push(replay::at(0), Action::Look(glam::Vec2::new(0., 0.35)));
    clock.advance(replay::at(1), |step| game.tick(step));
    rec.take(&game, "sandbox-before")?;
    rec.depth("sandbox-before")?;
    clock.push(replay::at(1), Action::Key(Button::Secondary, true));
    clock.advance(replay::at(2), |step| game.tick(step));
    rec.take(&game, "sandbox-placed")?;
    rec.depth("sandbox-placed")?;
    clock.push(replay::at(2), Action::Key(Button::Secondary, false));
    clock.push(replay::at(2), Action::Key(Button::Primary, true));
    clock.advance(replay::at(3), |step| game.tick(step));
    rec.take(&game, "sandbox-removed")?;
    rec.depth("sandbox-removed")?;
    rec.hud.touch = true;
    rec.take(&game, "sandbox-touch")
}

fn material_packs(dir: &Path) -> Result<()> {
    let level = serde_json::from_str(include_str!("../../editor/demo.json"))?;
    let mut game = crate::sandbox::Sandbox::new(level, peach_save::SaveStore::new(dir))?;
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

pub fn capture(dir: &Path) -> Result<Value> {
    fs::create_dir_all(dir)?;
    let bridge = replay::lamp(&serde_json::from_str(LAMP_CASE)?)?;
    let training = replay::range()?;
    write(dir, "bridge-replay", &bridge)?;
    write(dir, "range-replay", &training)?;
    lamp(dir)?;
    valley(dir)?;
    range(dir)?;
    sandbox(dir)?;
    material_packs(dir)?;
    let passed = bridge["status"] == "passed" && training["status"] == "passed";
    Ok(json!({"status":if passed{"passed"}else{"failed"},"commit":source(),"directory":dir}))
}
