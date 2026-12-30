//! W2's small, closed asset format. Only the two typed leaf resources listed in
//! the scene can be referenced. Neither a mesh nor a palette can import a file.
use glam::Vec3;
use peach_client::{Material, Mesh};
use std::{collections::BTreeSet, fs, path::Path};

const SCENE: &str = "taoxi.scene";
const SOURCE: &str = include_str!("../content/taoxi.scene");
const FILES: &[(&str, &str)] = &[
    (
        "models/ferry_lamp.mesh",
        include_str!("../content/models/ferry_lamp.mesh"),
    ),
    (
        "materials/amber.palette",
        include_str!("../content/materials/amber.palette"),
    ),
    (
        "materials/plum.palette",
        include_str!("../content/materials/plum.palette"),
    ),
];

#[derive(Debug)]
pub(crate) struct Assets {
    pub cap: Mesh,
    pub socket: Vec3,
    pub paper: Paper,
    pub trees: Vec<Tree>,
}

#[derive(Debug)]
pub(crate) struct Tree {
    pub x: f32,
    pub z: f32,
    pub scale: f32,
    pub width: f32,
}

#[derive(Debug)]
pub(crate) struct Paper {
    pub glow: [u8; 3],
    pub ink: [u8; 3],
    pub pattern: [[u8; 8]; 12],
}

fn rows(source: &str) -> impl Iterator<Item = (usize, &str)> {
    source.lines().enumerate().filter_map(|(i, raw)| {
        let line = raw.trim();
        (!line.is_empty() && !line.starts_with("# ")).then_some((i + 1, line))
    })
}

fn number(s: &str, limit: f32) -> Result<f32, String> {
    s.parse::<f32>()
        .ok()
        .filter(|n| n.abs() <= limit)
        .ok_or_else(|| format!("invalid coordinate '{s}'"))
}

fn fixture(source: &str) -> Result<(Mesh, Vec3), String> {
    let mut socket = None;
    let mut points: Vec<Vec3> = Vec::new();
    let mut cap = Mesh::default();
    for (n, row) in rows(source) {
        let point = |a: &str, b: &str, c: &str| -> Result<Vec3, String> {
            let coord = |s: &str| number(s, 1.).map_err(|e| format!("line {n}: {e}"));
            Ok(Vec3::new(coord(a)?, coord(b)?, coord(c)?))
        };
        match row.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["socket", "wick", x, y, z] if socket.is_none() => socket = Some(point(x, y, z)?),
            ["v", x, y, z] => points.push(point(x, y, z)?),
            ["f", i, j, k] => {
                let fetch = |s: &str| {
                    s.parse::<usize>()
                        .ok()
                        .and_then(|i| points.get(i).copied())
                        .ok_or_else(|| format!("line {n}: invalid triangle index '{s}'"))
                };
                let [a, b, c] = [fetch(i)?, fetch(j)?, fetch(k)?];
                if (b - a).cross(c - a).try_normalize().is_none() {
                    return Err(format!("line {n}: triangle has zero or invalid area"));
                }
                cap.triangle([a, b, c], [53, 93, 93], Material::Stone);
            }
            _ => return Err(format!("line {n}: invalid fixture row '{row}'")),
        }
    }
    let socket = socket.ok_or("missing socket wick at mount")?;
    cap.validate().map_err(|e| e.to_string())?;
    Ok((cap, socket))
}

fn paper(source: &str) -> Result<Paper, String> {
    let mut rows = rows(source);
    let mut color = |name: &str| -> Result<[u8; 3], String> {
        let (n, row) = rows.next().ok_or_else(|| format!("missing {name} color"))?;
        let value = |s: &str| {
            s.parse::<u8>()
                .map_err(|_| format!("line {n}: invalid sRGB channel '{s}'"))
        };
        match row.split_whitespace().collect::<Vec<_>>().as_slice() {
            [tag, r, g, b] if *tag == name => Ok([value(r)?, value(g)?, value(b)?]),
            _ => Err(format!("line {n}: expected {name} and three channels")),
        }
    };
    let glow = color("paper")?;
    let ink = color("ink")?;
    let mut pattern = [[0_u8; 8]; 12];
    for (y, line) in pattern.iter_mut().enumerate() {
        let (n, row) = rows
            .next()
            .ok_or_else(|| format!("missing texture row {y}"))?;
        if row.len() != line.len() || !row.bytes().all(|b| matches!(b, b'.' | b'#')) {
            return Err(format!("line {n}: expected eight '.' or '#' texels"));
        }
        line.copy_from_slice(row.as_bytes());
    }
    if let Some((n, _)) = rows.next() {
        return Err(format!("line {n}: extra texture row"));
    }
    if !pattern.iter().any(|line| line.contains(&b'#')) {
        return Err("empty ink mask in texture rows 0..=11".into());
    }
    Ok(Paper { glow, ink, pattern })
}

fn parse(source: &str, read: impl Fn(&str) -> Result<String, String>) -> Result<Assets, String> {
    let mut keys = BTreeSet::new();
    let mut trees = Vec::new();
    let mut lamp = None;
    let mut fabric = None;
    let mut lines = rows(source);
    if !matches!(lines.next(), Some((_, "scene taoxi/w2 1"))) {
        return Err(format!("{SCENE}: expected scene taoxi/w2 1"));
    }
    for (n, row) in lines {
        let fields = row.split_whitespace().collect::<Vec<_>>();
        let Some(&key) = fields.get(1) else {
            return Err(format!("{SCENE}:{n}: missing key"));
        };
        let at = format!("{SCENE}:{n} {key}");
        if !keys.insert(key.to_ascii_lowercase()) {
            return Err(format!("{at}: duplicate content key"));
        }
        let load = |path: &str| {
            // Only exact, case-sensitive entries in the package can be opened,
            // even when the development filesystem is case-insensitive.
            if !FILES.iter().any(|&(name, _)| name == path) {
                return Err(format!("{at}: unknown asset '{path}'"));
            }
            read(path).map_err(|e| format!("{at}: {path}: {e}"))
        };
        match fields.as_slice() {
            ["fixture", "taoxi/props/ferry_lamp", path] => {
                lamp = Some(fixture(&load(path)?).map_err(|e| format!("{at}: {path}: {e}"))?);
            }
            ["paper", "taoxi/materials/paper", path] => {
                fabric = Some(paper(&load(path)?).map_err(|e| format!("{at}: {path}: {e}"))?);
            }
            ["tree", name, x, z, scale, width] if name.starts_with("taoxi/tree/") => {
                let coord = |s: &str| number(s, 45.).map_err(|e| format!("{at}: {e}"));
                let tree = Tree {
                    x: coord(x)?,
                    z: coord(z)?,
                    scale: coord(scale)?,
                    width: coord(width)?,
                };
                if !(0.2..=2.).contains(&tree.scale) || !(0.2..=2.).contains(&tree.width) {
                    return Err(format!("{at}: scale and width must be in 0.2..=2"));
                }
                trees.push(tree);
            }
            _ => return Err(format!("{at}: unknown declaration '{row}'")),
        }
    }
    let (cap, socket) = lamp.ok_or("taoxi.scene: missing taoxi/props/ferry_lamp")?;
    let paper = fabric.ok_or("taoxi.scene: missing taoxi/materials/paper")?;
    Ok(Assets {
        cap,
        socket,
        paper,
        trees,
    })
}

fn bundled(path: &str) -> Result<String, String> {
    FILES
        .iter()
        .find(|&&(name, _)| name == path)
        .map(|&(_, text)| text.to_owned())
        .ok_or_else(|| format!("missing {path}"))
}

pub(crate) fn assets() -> Result<Assets, String> {
    parse(SOURCE, bundled)
}

/// Validate the exact scene embedded in the packaged client.
pub fn check() -> Result<(), String> {
    assets().map(|_| ())
}

/// Validate edited sources independently, leaving the running scene intact.
pub fn check_directory(root: &Path) -> Result<(), String> {
    from_directory(root).map(|_| ())
}

pub(crate) fn from_directory(root: &Path) -> Result<Assets, String> {
    let root = root
        .canonicalize()
        .map_err(|e| format!("{}: {e}", root.display()))?;
    let read = |path: &str| {
        let file = root.join(path).canonicalize().map_err(|e| e.to_string())?;
        if !file.starts_with(&root) {
            return Err(format!("{path} outside content root"));
        }
        fs::read_to_string(file).map_err(|e| e.to_string())
    };
    let scene = read(SCENE).map_err(|e| format!("{SCENE}: {e}"))?;
    parse(&scene, read)
}

/// Reimport just the paper before GPU upload. A failed edit leaves the prior
/// artwork, interaction target and lamp state unchanged.
pub fn replace_paper(game: &mut crate::Valley, source: &str) -> Result<(), String> {
    let paper = paper(source).map_err(|e| format!("taoxi/materials/paper: {e}"))?;
    game.scene.apply_paper(&paper);
    game.wick = game.lamp.instance(game.scene.wick);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Valley, preset};
    use peach_client::Game;

    #[test]
    fn authored_scene_and_embedded_scene_are_both_valid() {
        check().unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
        check_directory(&root).unwrap();
        let game = Valley::default();
        let edited = Valley::from_directory(&root).unwrap();
        assert_eq!(edited.scenery(), game.scenery());
        assert_eq!(edited.dynamic(), game.dynamic());
        for model in game.models() {
            model
                .mesh
                .validate()
                .unwrap_or_else(|e| panic!("{}: {e}", model.key));
        }
        assert_eq!(game.scene.lights.len(), 6);
        assert!(
            !game
                .scenery()
                .iter()
                .any(|o| o.center == game.scene.wick.center)
        );
    }

    #[test]
    fn real_bridge_post_blocks_the_west_wick_from_the_side() {
        let mut game = Valley::default();
        let mut view = preset('B').unwrap();
        view.eye = Vec3::new(-2.3, 2.25, -4.14);
        view.yaw = -std::f32::consts::FRAC_PI_2;
        view.pitch = 0.39_f32.atan2(1.57);
        game.set_view(view);
        assert_eq!(game.overlay().interact, None);
        // The near face of the post at X=-2.58 lies 0.21 m west of the eye.
        let distance = game.lamp().blocked_m.unwrap();
        assert!((distance * view.pitch.cos() - 0.21).abs() < 1e-4);
    }

    #[test]
    fn only_the_paper_and_wick_colors_change_on_reimport() {
        let mut game = Valley::default();
        game.set_view(preset('B').unwrap());
        let models = game.models().to_vec();
        let scenery = game.scenery().to_vec();
        let blockers = game.scene.blockers.clone();
        let lamp = game.lamp();
        let wick = game.dynamic()[0];
        let alternate = if SOURCE.contains("paper taoxi/materials/paper materials/amber.palette") {
            "materials/plum.palette"
        } else {
            "materials/amber.palette"
        };
        replace_paper(&mut game, &bundled(alternate).unwrap()).unwrap();
        let mut changed = Vec::new();
        for (before, after) in models.iter().zip(game.models()) {
            assert_eq!(before.key, after.key);
            if before.mesh != after.mesh {
                changed.push(after.key);
            }
        }
        assert_eq!(changed, ["taoxi/materials/paper"]);
        assert_eq!(game.scene.blockers, blockers);
        assert_eq!(game.lamp(), lamp);
        assert_ne!(wick.body.color, game.dynamic()[0].body.color);
        assert_eq!(wick.body.center, game.dynamic()[0].body.center);
        assert_eq!(wick.body.size, game.dynamic()[0].body.size);
        for (before, after) in scenery.iter().zip(game.scenery()) {
            if before != after {
                assert_eq!(after.material, Material::Unlit);
                assert_eq!(before.center, after.center);
                assert_eq!(before.size, after.size);
            }
        }
        let retained = game.dynamic()[0];
        let error = replace_paper(&mut game, "paper 300 0 0").unwrap_err();
        assert!(error.contains("taoxi/materials/paper: line 1"));
        assert_eq!(game.dynamic()[0], retained);
    }

    #[test]
    fn invalid_edits_report_key_and_location_and_leave_the_baseline_openable() {
        for (from, to, reason) in [
            ("socket wick 0 0.32 0", "", "missing socket wick"),
            ("f 0 1 4", "f 0 1 999", "invalid triangle index '999'"),
            ("v 0 0.86 0", "v NaN 0.86 0", "invalid coordinate"),
            ("f 0 1 4", "f 0 1 1", "zero or invalid area"),
        ] {
            let result = parse(SOURCE, |path| Ok(bundled(path)?.replace(from, to)));
            let e = result.expect_err("fixture must be rejected");
            assert!(
                e.contains("taoxi.scene:")
                    && e.contains("taoxi/props/ferry_lamp")
                    && e.contains("models/ferry_lamp.mesh")
                    && e.contains(reason),
                "{e}"
            );
        }
        for duplicate in ["taoxi/materials/paper", "Taoxi/Materials/Paper"] {
            let source = format!("{SOURCE}\npaper {duplicate} materials/amber.palette");
            let e = parse(&source, bundled).expect_err("duplicate content key");
            assert!(e.contains("taoxi.scene:") && e.contains(duplicate) && e.contains("duplicate"));
        }
        for path in [
            "../outside.mesh",
            "models/MISSING.mesh",
            "models/Ferry_Lamp.mesh",
        ] {
            let source = SOURCE.replace("models/ferry_lamp.mesh", path);
            let e = parse(&source, bundled).expect_err("invalid reference");
            assert!(
                e.contains("taoxi.scene:")
                    && e.contains("taoxi/props/ferry_lamp")
                    && e.contains(path)
            );
        }
        let mut game = Valley::default();
        game.set_view(preset('B').unwrap());
        assert!((game.lamp().hit_m.unwrap() - 2.33).abs() < 1e-5);
    }
}
