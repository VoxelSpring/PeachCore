//! Native companion for the scene editor.
#![forbid(unsafe_code)]

use peach_client::Result;
use peach_editor::{benchmark, frames, packs, preview, scene, source, world_benchmark};
use serde_json::{Value, json};
use std::{env, path::Path, process::ExitCode};

const COMMANDS: &[&str] = &[
    "describe",
    "check <scene.json|model.obj>",
    "preview <scene.json> [--resume] [--pack <builtin|pack.json>]",
    "pack list",
    "pack check <builtin|pack.json>",
    "pack export <builtin|pack.json> <new.json>",
    "save verify <scene.json>",
    "save export <scene.json> <new.json>",
    "capture <directory>",
    "benchmark <scene.json> [frames:16..600]",
    "world-benchmark <new-directory> [chunks:1..262144]",
];

fn check(path: &Path) -> Result<Value> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("obj"))
    {
        let path = path.canonicalize()?;
        let mut store = peach_client::assets::AssetStore::new(
            path.parent().ok_or("missing model directory")?,
            |bytes| {
                peach_client::assets::import_obj(
                    std::str::from_utf8(bytes)?,
                    [255; 3],
                    peach_client::Material::Matte,
                )
            },
        )?;
        let mesh = store.load(
            "model",
            path.file_name()
                .and_then(|s| s.to_str())
                .ok_or("invalid model name")?,
        )?;
        return Ok(
            json!({"status":"passed","vertices":mesh.vertices.len(),"triangles":mesh.indices.len()/3}),
        );
    }
    scene::check(&scene::Scene::read(path)?)
}

fn run(args: &[String]) -> Result<Value> {
    match args.first().map(String::as_str) {
        None | Some("describe" | "--help" | "-h") if args.len() <= 1 => Ok(json!({
            "schema":"peach.editor/1","commit":source(),"hz":peach_core::HZ,
            "commands":COMMANDS,"scene_schema":"peach.scene/1","editor":"index.html",
            "default_render_fps":peach_client::FrameRate::default().fps(),"render_fps":[60,120],
            "scene_limits":{"blocks":scene::MAX_BLOCKS,"nonempty_chunks":scene::MAX_CHUNKS,
                "axis":scene::MAX_AXIS,"height":scene::MAX_HEIGHT,"bytes":scene::MAX_BYTES},
            "paged_world":{"total_block_limit":null,"cell_coordinate_bits":32,
                "default_resident_chunks":peach_voxel::RuntimeConfig::default().max_resident,
                "default_pending_commands":peach_voxel::RuntimeConfig::default().max_pending,
                "default_meshes_per_poll":peach_voxel::RuntimeConfig::default().max_meshes_per_poll}
        })),
        Some("check") if args.len() == 2 => check(Path::new(&args[1])),
        Some("preview") if args.len() >= 2 => packs::preview(&args[1..]),
        Some("pack") => packs::command(&args[1..]),
        Some("save") if args.len() == 3 && args[1] == "verify" => {
            preview::verify(Path::new(&args[2]))
        }
        Some("save") if args.len() == 4 && args[1] == "export" => {
            preview::export(Path::new(&args[2]), Path::new(&args[3]))
        }
        Some("capture") if args.len() == 2 => frames::capture(Path::new(&args[1])),
        Some("benchmark") if (2..=3).contains(&args.len()) => {
            let frames = args.get(2).map(|n| n.parse()).transpose()?.unwrap_or(120);
            benchmark::run(Path::new(&args[1]), frames)
        }
        Some("world-benchmark") if (2..=3).contains(&args.len()) => {
            let chunks = args
                .get(2)
                .map(|n| n.parse())
                .transpose()?
                .unwrap_or(world_benchmark::DEFAULT_CHUNKS);
            world_benchmark::run(Path::new(&args[1]), chunks)
        }
        _ => Err(format!("usage: peach {}", COMMANDS.join(" | ")).into()),
    }
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(report) => {
            println!("{report:#}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", json!({"status":"error","error":error.to_string()}));
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn companion_exposes_only_editor_commands() {
        let args = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(run(&[]).unwrap()["schema"], "peach.editor/1");
        for removed in ["join", "new", "bridge", "inspect", "replay", "play", "diff"] {
            assert!(
                run(&args(&[removed])).is_err(),
                "old command {removed} survived"
            );
        }
        for invalid in [
            &["describe", "extra"][..],
            &["check"],
            &["preview"],
            &["save", "verify"],
        ] {
            assert!(run(&args(invalid)).is_err());
        }
        let scene: scene::Scene = serde_json::from_str(include_str!("../../demo.json")).unwrap();
        assert_eq!(scene::check(&scene).unwrap()["status"], "passed");
    }
}
