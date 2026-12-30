use crate::source;
use peach_client::Result;
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Copy only the selected sample. The engine stays an ordinary dependency.
/// A normal release pins the exact commit that produced the tool. CI may
/// supply its checkout to test the template before a commit is publicly visible.
pub fn create(kind: &str, root: &Path, checkout: Option<&Path>) -> Result<Value> {
    let revision = source();
    let dependency = |name: &str| -> Result<String> {
        if let Some(path) = checkout {
            let dir = path.join("crates").join(name).canonicalize()?;
            if !dir.join("Cargo.toml").is_file() {
                return Err(format!("{name} not found").into());
            }
            let dir = dir
                .to_str()
                .ok_or("engine path must be UTF-8")?
                .trim_start_matches(r"\\?\")
                .replace('\\', "/");
            return Ok(format!("{{ path = {} }}", json!(dir)));
        }
        if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("unversioned tool: pass --engine-dir <checkout>".into());
        }
        Ok(format!(
            r#"{{ git = "https://github.com/VoxelSpring/PeachCore.git", rev = "{revision}" }}"#
        ))
    };
    let core = dependency("peach-core")?;
    let client = dependency("peach-client")?;
    if kind == "sandbox" {
        let voxel = dependency("peach-voxel")?;
        let save = dependency("peach-save")?;
        let package = format!(
            r#"[workspace]
resolver = "3"

[package]
name = "block-workshop"
version = "0.1.0"
edition = "2024"
license-file = "LICENSE"
publish = false

[dependencies]
glam = "=0.34.4"
peach-core = {core}
peach-client = {client}
peach-voxel = {voxel}
peach-save = {save}
serde = {{ version = "=1.0.230", features = ["derive"] }}
serde_json = "=1.0.145"
"#
        );
        let scene =
            include_str!("scene.rs").replace("../../editor/demo.json", "../content/demo.json");
        let files = [
            ("Cargo.toml", package.as_str()),
            ("LICENSE", include_str!("../../../LICENSE")),
            (
                "rust-toolchain.toml",
                include_str!("../../../rust-toolchain.toml"),
            ),
            (".gitignore", "/target/\n*.saves/\n"),
            (
                "README.md",
                "# 方块工坊\n\n在 Windows 云端运行 cargo test 和 cargo build --release。工作目录为此项目根目录。程序默认读取 content/demo.json，可用桃核编辑器导出并替换。左键拆除、右键放置、Q 换材、F 存档、R 返回出生点。传入 --resume 可继续上次保存的地图。项目许可见 LICENSE。\n",
            ),
            (
                "src/main.rs",
                r#"pub mod sandbox;
pub mod scene;

fn main() -> peach_client::Result<()> {
    let path = std::path::Path::new("content/demo.json");
    sandbox::play(path, std::env::args().any(|s| s == "--resume"))?;
    Ok(())
}
"#,
            ),
            ("src/sandbox.rs", include_str!("sandbox.rs")),
            ("src/scene.rs", scene.as_str()),
            ("content/demo.json", include_str!("../../editor/demo.json")),
        ];
        return write_project(root, kind, &core, &files);
    }
    if kind != "fps" {
        return Err("expected fps or sandbox".into());
    }
    let package = format!(
        r#"[workspace]
resolver = "3"
members = ["rules"]

[workspace.package]
version = "0.1.0"
edition = "2024"
license-file = "LICENSE"
publish = false

[workspace.dependencies]
glam = "=0.34.4"
peach-core = {core}

[package]
name = "practice-fps"
version.workspace = true
edition.workspace = true
license-file.workspace = true
publish.workspace = true

[lib]
name = "range"

[dependencies]
glam.workspace = true
peach-core.workspace = true
peach-client = {client}
range-rules = {{ path = "rules" }}
"#
    );
    let rules = include_str!("../../../samples/range-rules/Cargo.toml")
        .replace("rust-version.workspace = true\n", "");
    let game = include_str!("../../../samples/range/src/lib.rs")
        .replace("mod hall;", "#[path = \"../content/hall.rs\"]\nmod hall;");
    let notes = format!(
        "# 水闸校准\n\nPeachCore 源码版本 {revision}。项目沿用仓库的非商业使用和源码公开许可，详见 LICENSE。\n\n入口位于 src/main.rs，地图和碰撞体在 content/hall.rs，武器和计分在 rules/src/training.rs。按键与移动轨迹在 tests/play.rs。\n\n在 Windows 云端运行 cargo test --workspace，并用 cargo build --release -p practice-fps 构建。\n"
    );
    let files = [
        ("Cargo.toml", package.as_str()),
        (
            "rust-toolchain.toml",
            include_str!("../../../rust-toolchain.toml"),
        ),
        ("LICENSE", include_str!("../../../LICENSE")),
        (".gitignore", "/target/\n"),
        ("README.md", &notes),
        ("src/lib.rs", &game),
        (
            "src/main.rs",
            include_str!("../../../samples/range/src/main.rs"),
        ),
        (
            "src/feedback.rs",
            include_str!("../../../samples/range/src/feedback.rs"),
        ),
        (
            "content/hall.rs",
            include_str!("../../../samples/range/src/hall.rs"),
        ),
        (
            "tests/play.rs",
            include_str!("../../../samples/range/tests/play.rs"),
        ),
        ("rules/Cargo.toml", &rules),
        (
            "rules/src/lib.rs",
            include_str!("../../../samples/range-rules/src/lib.rs"),
        ),
        (
            "rules/src/training.rs",
            include_str!("../../../samples/range-rules/src/training.rs"),
        ),
        (
            "rules/tests/rules.rs",
            include_str!("../../../samples/range-rules/tests/rules.rs"),
        ),
        (
            "rules/tests/training.rs",
            include_str!("../../../samples/range-rules/tests/training.rs"),
        ),
    ];
    write_project(root, kind, &core, &files)
}

fn write_project(root: &Path, kind: &str, core: &str, files: &[(&str, &str)]) -> Result<Value> {
    // Never overwrite an existing project, including a previously generated one.
    fs::create_dir(root)?;
    for (name, body) in files {
        let path = root.join(name);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, body)?;
    }
    Ok(
        json!({"status":"passed","template":kind,"directory":root,"files":files.len(),"engine":core}),
    )
}
