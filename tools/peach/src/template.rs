use crate::source;
use peach_client::Result;
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Copy only the two game crates. The engine stays an ordinary dependency.
/// A normal release pins the exact commit that produced the tool. CI may
/// supply its checkout to test the template before a commit is publicly visible.
pub fn create(root: &Path, checkout: Option<&Path>) -> Result<Value> {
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
    // Never overwrite an existing project, including a previously generated one.
    fs::create_dir(root)?;
    for dir in [
        "src",
        "content",
        "tests",
        "rules",
        "rules/src",
        "rules/tests",
    ] {
        fs::create_dir(root.join(dir))?;
    }
    for (name, body) in files {
        fs::write(root.join(name), body)?;
    }
    Ok(
        json!({"status":"passed","template":"fps","directory":root,"files":files.len(),"engine":core}),
    )
}
