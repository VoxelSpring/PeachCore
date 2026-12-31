use peach_client::{MaterialPack, Result, material_pack::BUILTIN_IDS};
use serde_json::{Value, json};
use std::path::Path;

pub fn load(source: &str) -> Result<MaterialPack> {
    if BUILTIN_IDS.contains(&source) {
        MaterialPack::builtin(source)
    } else {
        MaterialPack::read(Path::new(source))
    }
}

fn report(pack: &MaterialPack) -> Value {
    json!({"status":"passed","schema":"peach.material-pack/1","id":pack.id(),
        "name":pack.name(),"tile_size":16,"materials":pack.mask().count_ones(),"texture_bytes":pack.pixels().len()})
}

pub fn command(args: &[String]) -> Result<Value> {
    match args.first().map(String::as_str) {
        Some("list") if args.len() == 1 => {
            let packs: Result<Vec<_>> = BUILTIN_IDS.iter().map(|id| Ok(report(&MaterialPack::builtin(id)?))).collect();
            Ok(json!({"status":"passed","packs":packs?}))
        }
        Some("check") if args.len() == 2 => Ok(report(&load(&args[1])?)),
        Some("export") if args.len() == 3 => {
            let pack = load(&args[1])?;
            let file = std::fs::File::create_new(&args[2])?;
            serde_json::to_writer_pretty(&file, &pack)?;
            file.sync_all()?;
            Ok(report(&pack))
        }
        _ => Err("usage: peach pack list | check <builtin|pack.json> | export <builtin|pack.json> <new.json>".into()),
    }
}

#[cfg(not(target_os = "android"))]
pub fn preview(args: &[String]) -> Result<Value> {
    let path = args.first().ok_or("missing scene path")?;
    let mut resume = false;
    let mut pack = None;
    let mut flags = args[1..].iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--resume" if !resume => resume = true,
            "--pack" if pack.is_none() => {
                pack = Some(load(flags.next().ok_or("missing material pack")?)?);
            }
            _ => return Err(format!("unexpected or repeated preview option {flag}").into()),
        }
    }
    if pack.is_none() {
        crate::preview::open(Path::new(path), resume)
    } else {
        crate::preview::open_with_pack(Path::new(path), resume, pack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_commands_report_and_roundtrip_custom_content() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command(&args(&["list"])).unwrap()["packs"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        for id in BUILTIN_IDS {
            assert_eq!(command(&args(&["check", id])).unwrap()["id"], id);
        }
        let file =
            std::env::temp_dir().join(format!("peach-export-pack-{}.json", std::process::id()));
        let path = file.to_str().unwrap();
        command(&args(&["export", "ink", path])).unwrap();
        assert_eq!(
            load(path).unwrap().fingerprint(),
            load("ink").unwrap().fingerprint()
        );
        assert!(command(&args(&["export", "candy", path])).is_err());
        std::fs::remove_file(file).unwrap();
        for bad in [&["check"][..], &["list", "extra"], &["unknown"]] {
            assert!(command(&args(bad)).is_err());
        }
        assert!(preview(&args(&["missing.json", "--pack"])).is_err());
        assert!(preview(&args(&["missing.json", "--resume", "--resume"])).is_err());
    }
}
