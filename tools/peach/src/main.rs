//! Deterministic development commands. The player executables have no debug socket.
#![forbid(unsafe_code)]

mod bridge;
mod frames;
mod multiplayer;
mod packs;
mod replay;
mod sandbox;
mod scene;
mod template;

use peach_client::{Game, Result};
use range::RangeGame;
use serde_json::{Value, json};
use sprout::{Valley, content};
use std::{env, fs, path::Path, process::ExitCode};

const LAMP_CASE: &str = include_str!("../cases/bridge-lamp.json");
const LAMP: &str = "taoxi/lamp/west";
const COMMANDS: &[&str] = &[
    "describe",
    "inspect <object-key>",
    "check [content-directory|scene.json|model.obj]",
    "play <scene.json> [--resume] [--pack <builtin|pack.json>]",
    "pack list",
    "pack check <builtin|pack.json>",
    "pack export <builtin|pack.json> <new.json>",
    "join <name> [host:port]",
    "save verify <scene.json>",
    "save export <scene.json> <new.json>",
    "bridge <requests.jsonl|->",
    "replay [bridge-lamp.json|range]",
    "capture <directory>",
    "diff <expected.json> <actual.json>",
    "new fps <directory> [--engine-dir <checkout>]",
    "new sandbox <directory> [--engine-dir <checkout>]",
];

fn source() -> &'static str {
    option_env!("GITHUB_SHA").unwrap_or("unversioned")
}

fn inspect(key: &str) -> Result<Value> {
    match key {
        LAMP => {
            let mut game = Valley::default();
            game.select_view(2);
            let body = game.dynamic()[0].body;
            Ok(
                json!({"object_key": key, "source": "samples/sprout/src/lamp.rs",
                "center_m": body.center.to_array(), "size_m": body.size.to_array(),
                "view": "B", "state": replay::lamp_snapshot(&game)}),
            )
        }
        "range/target" | "range/cover" => {
            let game = RangeGame::default();
            let camera = game.camera();
            let aim = game.training().aim(camera).ok_or("invalid spawn camera")?;
            Ok(
                json!({"object_key": key, "source":"samples/range/src/hall.rs",
                "feet_m": game.character().feet.to_array(), "eye_m":camera.eye.to_array(),
                "muzzle_m": aim.muzzle.to_array(), "target_m":game.training().target_center().map(|p|p.to_array()),
                "aim":replay::impact(aim.crosshair), "impact":replay::impact(aim.impact)}),
            )
        }
        _ => Err(format!("unknown object key {key}").into()),
    }
}

fn check(root: Option<&String>) -> Result<Value> {
    let valley = if let Some(path) = root {
        let path = Path::new(path);
        if path.is_file() {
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
            return scene::check(&scene::Scene::read(path)?);
        }
        Valley::from_directory(path)?
    } else {
        content::check()?;
        Valley::default()
    };
    let range = RangeGame::default();
    let mut models = serde_json::Map::new();
    for model in valley.models().iter().chain(range.models()) {
        model
            .mesh
            .validate()
            .map_err(|error| format!("{}: {error}", model.key))?;
        if models
            .insert(
                model.key.to_owned(),
                json!({"triangles": model.mesh.indices.len() / 3,
                "vertices": model.mesh.vertices.len()}),
            )
            .is_some()
        {
            return Err(format!("duplicate model {}", model.key).into());
        }
    }
    Ok(
        json!({"status":"passed", "models":models, "content":root.map_or("embedded", String::as_str)}),
    )
}

fn run(args: &[String]) -> Result<Value> {
    match args.first().map(String::as_str) {
        None | Some("describe" | "--help" | "-h") => Ok(json!({"schema":"peach.tools/1",
            "commit":source(), "hz":peach_core::HZ,"commands":COMMANDS,
            "objects":[LAMP,"range/target","range/cover"],
            "lamp_example":serde_json::from_str::<Value>(LAMP_CASE)?})),
        Some("inspect") if args.len() == 2 => inspect(&args[1]),
        Some("join") if (2..=3).contains(&args.len()) => multiplayer::join(
            &args[1],
            args.get(2).map_or(peach_net::DEFAULT_ADDR, String::as_str),
        ),
        Some("check") if args.len() <= 2 => check(args.get(1)),
        Some("play") if args.len() >= 2 => packs::play(&args[1..]),
        Some("pack") => packs::command(&args[1..]),
        Some("save") if args.len() == 3 && args[1] == "verify" => {
            sandbox::verify(Path::new(&args[2]))
        }
        Some("save") if args.len() == 4 && args[1] == "export" => {
            sandbox::export(Path::new(&args[2]), Path::new(&args[3]))
        }
        Some("replay") if args.len() <= 2 => match args.get(1).map(String::as_str) {
            Some("range") => replay::range(),
            Some(path) => replay::lamp(&serde_json::from_slice(&fs::read(path)?)?),
            None => replay::lamp(&serde_json::from_str(LAMP_CASE)?),
        },
        Some("capture") if args.len() == 2 => frames::capture(Path::new(&args[1])),
        Some("new") if args.len() == 3 => template::create(&args[1], Path::new(&args[2]), None),
        Some("new") if args.len() == 5 && args[3] == "--engine-dir" => {
            template::create(&args[1], Path::new(&args[2]), Some(Path::new(&args[4])))
        }
        Some("diff") if args.len() == 3 => {
            let file =
                |path: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(path)?)?) };
            let delta = replay::first_difference(&file(&args[1])?, &file(&args[2])?, "");
            Ok(
                json!({"status": if delta.is_some(){"failed"}else{"passed"}, "first_difference":delta}),
            )
        }
        _ => Err(format!("usage: peach {}", COMMANDS.join(" | ")).into()),
    }
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if let [command, path] = args.as_slice()
        && command == "bridge"
    {
        return match bridge::run(path) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}", json!({"status":"error","error":error.to_string()}));
                ExitCode::from(2)
            }
        };
    }
    match run(&args) {
        Ok(report) => {
            println!("{report:#}");
            if report["status"] == "failed" {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("{}", json!({"status":"error", "error":error.to_string()}));
            ExitCode::from(2)
        }
    }
}
