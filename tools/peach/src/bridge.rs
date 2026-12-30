//! A single batch owns its world. A bad command never resets the batch.
use crate::scene::Scene;
use glam::{IVec3, Vec3};
use peach_client::Result;
use peach_core::{Ray, navigation::NavGrid};
use peach_voxel::VoxelWorld;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Load {
        scene: Scene,
    },
    Get {
        cell: [i32; 3],
    },
    Set {
        cell: [i32; 3],
        block: u16,
    },
    Path {
        size: [u32; 2],
        start: [u32; 2],
        goal: [u32; 2],
    },
    Raycast {
        origin: [f32; 3],
        direction: [f32; 3],
        limit: f32,
    },
}

fn execute(world: &mut VoxelWorld, line: &[u8]) -> Result<Value> {
    match serde_json::from_slice(line)? {
        Request::Load { scene } => {
            *world = scene.world()?;
            Ok(json!({"version":world.version()}))
        }
        Request::Get { cell } => {
            Ok(json!({"version":world.version(), "block":world.get(IVec3::from_array(cell))}))
        }
        Request::Set { cell, block } => {
            let cell = IVec3::from_array(cell);
            if block != 0
                && world.chunk_count() >= 4096
                && !world
                    .chunk_keys()
                    .any(|key| key == cell.div_euclid(IVec3::splat(peach_voxel::CHUNK_SIZE)))
            {
                return Err("batch exceeds 4096 chunks".into());
            }
            world.set(cell, block);
            Ok(json!({"version":world.version()}))
        }
        Request::Path {
            size: [width, depth],
            start,
            goal,
        } => {
            if width > 512
                || depth > 512
                || [start, goal].iter().any(|&[x, z]| x >= width || z >= depth)
            {
                return Err("expected 1..512 per axis and endpoints inside grid".into());
            }
            let mut grid = NavGrid::try_new(width, depth).ok_or("invalid navigation grid")?;
            for z in 0..depth {
                for x in 0..width {
                    if world.get(IVec3::new(x as i32, 0, z as i32)) != 0 {
                        grid.set_blocked([x, z], true);
                    }
                }
            }
            Ok(json!({"path":grid.path(start, goal)}))
        }
        Request::Raycast {
            origin,
            direction,
            limit,
        } => {
            let ray = Ray::new(Vec3::from_array(origin), Vec3::from_array(direction), limit)
                .ok_or("invalid ray")?;
            Ok(world.raycast(&ray).map_or(Value::Null, |hit| json!({"cell":hit.cell.to_array(), "block":hit.block, "distance":hit.hit.distance})))
        }
    }
}

pub fn run(file: &str) -> Result<()> {
    let input: Box<dyn BufRead> = if file == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(io::BufReader::new(std::fs::File::open(file)?))
    };
    batch(input, io::stdout().lock())
}

fn batch(mut input: impl BufRead, mut output: impl Write) -> Result<()> {
    use std::io::Read;
    const MAX_LINE: u64 = 4 * 1024 * 1024;
    let mut world = VoxelWorld::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        let report = if n as u64 > MAX_LINE {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            json!({"ok":false,"error":"request exceeds 4 MiB"})
        } else {
            match execute(&mut world, &line) {
                Ok(result) => json!({"ok":true,"result":result}),
                Err(e) => json!({"ok":false,"error":e.to_string()}),
            }
        };
        writeln!(output, "{report}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_load_is_atomic_and_batch_can_continue() {
        let mut out = Vec::new();
        batch(
            &br#"{"op":"set","cell":[1,0,0],"block":4}
{"op":"load","scene":{"schema":"peach.scene/1","size":[1,1],"spawn":[2,2],"blocks":[]}}
{"op":"path","size":[3,1],"start":[0,0],"goal":[2,0]}
broken
{"op":"get","cell":[1,0,0]}"#[..],
            &mut out,
        )
        .unwrap();
        let rows: Vec<Value> = serde_json::Deserializer::from_slice(&out)
            .into_iter()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[1]["ok"], false);
        assert_eq!(rows[2], json!({"ok":true,"result":{"path":null}}));
        assert_eq!(rows[3]["ok"], false);
        assert_eq!(rows[4]["result"], json!({"block":4,"version":1}));
    }
}
