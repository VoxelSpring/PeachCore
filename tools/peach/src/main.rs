//! Deterministic development commands. The player executables have no debug socket.
#![forbid(unsafe_code)]

mod frames;
mod replay;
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
    "check [content-directory]",
    "replay [bridge-lamp.json|range]",
    "capture <directory>",
    "diff <expected.json> <actual.json>",
    "new fps <directory> [--engine-dir <checkout>]",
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
        Valley::from_directory(Path::new(path))?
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
        Some("check") if args.len() <= 2 => check(args.get(1)),
        Some("replay") if args.len() <= 2 => match args.get(1).map(String::as_str) {
            Some("range") => replay::range(),
            Some(path) => replay::lamp(&serde_json::from_slice(&fs::read(path)?)?),
            None => replay::lamp(&serde_json::from_str(LAMP_CASE)?),
        },
        Some("capture") if args.len() == 2 => frames::capture(Path::new(&args[1])),
        Some("new") if args.len() == 3 && args[1] == "fps" => {
            template::create(Path::new(&args[2]), None)
        }
        Some("new") if args.len() == 5 && args[1] == "fps" && args[3] == "--engine-dir" => {
            template::create(Path::new(&args[2]), Some(Path::new(&args[4])))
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
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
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
