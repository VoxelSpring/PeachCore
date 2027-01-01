//! Actual engine rendering with explicit readback costs, not a display-FPS claim.
use crate::{preview::Preview, scene::Scene, source};
use peach_client::{Game, Hud, Offscreen, Result};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn percentile(samples: &[f64], fraction: f64) -> f64 {
    samples[((samples.len() as f64 * fraction).ceil() as usize - 1).min(samples.len() - 1)]
}

pub fn run(path: &Path, frames: usize) -> Result<Value> {
    if !(16..=600).contains(&frames) {
        return Err("benchmark frames must be within 16..600".into());
    }
    let scene = Scene::read(path)?;
    let blocks = scene.blocks.len();
    let occupied = !scene.blocks.is_empty();
    let candidate = scene.blocks.first().map(|b| b.cell).or_else(|| {
        (0..scene.size[0])
            .flat_map(|x| (0..scene.size[1]).map(move |z| [x, 0, z]))
            .find(|cell| scene.editable(*cell) && !scene.blocks.iter().any(|b| b.cell == *cell))
    });
    let mut game = Preview::new(scene, peach_save::SaveStore::new(std::env::temp_dir()))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while !game.terrain_settled() {
        game.prepare_terrain();
        if Instant::now() >= deadline {
            return Err("scene mesh warmup timed out".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut gpu = Offscreen::new(&game, 1280, 720)?;
    let hud = Hud::default();
    for _ in 0..8 {
        gpu.frame(&game, game.camera(), &hud)?;
        game.prepare_terrain();
    }
    let before = game.stats();
    let mut wall = Vec::new();
    let mut device = Vec::new();
    let mut edits = 0;
    for frame in 0..frames {
        let start = Instant::now();
        game.prepare_terrain();
        if frame % 8 == 0
            && let Some(cell) = candidate
            && game.edit(glam::IVec3::from_array(cell), (edits % 2 == 0) != occupied)
        {
            edits += 1;
        }
        gpu.frame(&game, game.camera(), &hud)?;
        wall.push(start.elapsed().as_secs_f64() * 1000.);
        if let Some(ms) = gpu.stats().gpu_ms {
            device.push(ms);
        }
    }
    let total: f64 = wall.iter().sum();
    wall.sort_by(f64::total_cmp);
    device.sort_by(f64::total_cmp);
    let stats = gpu.stats();
    let preview = game.stats();
    Ok(json!({
        "schema":"peach.benchmark/1","commit":source(),"adapter":gpu.adapter_name(),
        "mode":"offscreen-with-synchronous-readback","display_fps_measured":false,
        "width":1280,"height":720,"frames":frames,"warmup_frames":8,"blocks":blocks,
        "wall_fps":frames as f64*1000./total,"wall_ms_p50":percentile(&wall,0.5),"wall_ms_p95":percentile(&wall,0.95),
        "gpu_ms_p50":(!device.is_empty()).then(||percentile(&device,0.5)),
        "gpu_ms_p95":(!device.is_empty()).then(||percentile(&device,0.95)),
        "edits":edits,"rebuilt_chunks":preview.rebuilt_chunks-before.rebuilt_chunks,
        "rebuild_ms":preview.rebuild_ms-before.rebuild_ms,"static_uploads":stats.static_uploads,
        "part_uploads":stats.part_uploads,"part_bytes":stats.part_bytes,"resident_parts":stats.part_count
        ,"part_buffer_allocations":stats.part_buffer_allocations,"part_buffer_reuses":stats.part_buffer_reuses
        ,"part_draws":stats.part_draws,"part_culled":stats.part_culled
        ,"resident_terrain_meshes":preview.resident_meshes,"discarded_meshes":preview.discarded_meshes
    }))
}
