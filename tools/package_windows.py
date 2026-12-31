"""Stage the tested Windows preview and the notices for its actual Cargo build."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[1]
PAYLOAD = ROOT / "artifacts" / "windows-x64"
NOTICE_PREFIXES = ("license", "licence", "copying", "copyright", "notice", "unlicense")
FONTS = {
    "SourceHanSansSC-VF.ttf": "68f866374d8ff04d2103c5b2907f1cab2dbec91ac0fb6ad0b801c6db0c1faa80",
    "NotoEmoji.ttf": "de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551",
}


def package_fonts():
    source = ROOT / "crates/peach-client/fonts"
    dest = PAYLOAD / "fonts"
    dest.mkdir()
    for name, digest in FONTS.items():
        if hashlib.sha256((source / name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"Bundled font differs from upstream: {name}")
        shutil.copyfile(source / name, dest / name)
    for name in ("OFL-SourceHanSans.txt", "OFL-NotoEmoji.txt", "README.md"):
        shutil.copyfile(source / name, dest / name)


def dependency_notices(messages, rust_docs):
    # Cargo reports fresh dependencies too. Avoid including other platforms from Cargo.lock.
    manifests = {
        Path(event["manifest_path"])
        for event in map(json.loads, messages)
        if event["reason"] == "compiler-artifact"
    }
    packages = []
    for path in sorted(manifests):
        if path.is_relative_to(ROOT):
            continue
        crate = tomllib.loads(path.read_text(encoding="utf-8"))["package"]
        name, version = crate["name"], crate["version"]
        license_id = crate["license"]
        files = sorted(p for p in path.parent.iterdir()
                       if p.is_file() and p.name.lower().startswith(NOTICE_PREFIXES))
        if not any(p.name.lower().startswith(("licen", "copying", "unlicense")) for p in files):
            # profiling and spirv publish their SPDX expression without a license file.
            if license_id not in {"Apache-2.0", "MIT OR Apache-2.0"}:
                raise ValueError(f"Missing license text for {name} {version}")
            files.append(rust_docs / "licenses/Apache-2.0.txt")
            license_id = "Apache-2.0"
        sections = [f"{name} {version}   {license_id}",
                    f"https://crates.io/crates/{name}/{version}",
                    *crate.get("authors", [])]
        for file in files:
            sections += [f"\n--- {file.name} ---", file.read_text(encoding="utf-8-sig")]
        packages.append("\n".join(sections))
    if not packages:
        raise ValueError("Missing Cargo dependency records")
    print(f"Collected notices for {len(packages)} external packages, including build tools")
    return "\n\n".join(sorted(packages))


def main():
    sha = os.environ["GITHUB_SHA"]
    source = f"{os.environ['GITHUB_SERVER_URL']}/{os.environ['GITHUB_REPOSITORY']}/tree/{sha}"
    date = subprocess.check_output(["git", "show", "-s", "--format=%cs", sha], text=True).strip()
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    rust_docs = Path(sysroot) / "share/doc/rust"
    with Path(sys.argv[1]).open(encoding="utf-8-sig") as messages:
        notices = dependency_notices(messages, rust_docs)
    PAYLOAD.mkdir(parents=True)
    shutil.copyfile(ROOT / "target/release/peach.exe", PAYLOAD / "peach.exe")
    for name in ("index.html", "editor.css", "editor.js", "scene.js", "packs.js",
                 "objects.js", "object-editor.js", "builtin-packs.js", "demo.json", "objects-demo.json", "README.md"):
        shutil.copyfile(ROOT / "tools/editor" / name, PAYLOAD / name)
    shutil.copytree(ROOT / "assets/material-packs", PAYLOAD / "material-packs")
    shutil.copyfile(ROOT / "LICENSE", PAYLOAD / "LICENSE.txt")
    package_fonts()
    shutil.copyfile(rust_docs / "COPYRIGHT-library.html", PAYLOAD / "RUST-LIBRARY.html")
    (PAYLOAD / "THIRD-PARTY.txt").write_text(notices, encoding="utf-8")
    (PAYLOAD / "README.txt").write_text(fr"""桃核 · 编辑器与引擎预览 | Windows x64 · DX12 | {date}

双击 index.html 打开编辑器。选择方块、绘制场景、切换材质包后导出 JSON。
peach.exe 是编辑器的原生预览与校验工具。请在本目录的 PowerShell 中运行：
.\peach.exe check demo.json
.\peach.exe preview demo.json
.\peach.exe preview demo.json --pack candy
.\peach.exe preview demo.json --resume
.\peach.exe save verify demo.json
.\peach.exe save export demo.json edited.json
.\peach.exe pack list
.\peach.exe pack export classic my-pack.json
.\peach.exe pack check my-pack.json
.\peach.exe preview objects-demo.json
.\peach.exe benchmark demo.json 120

预览：WASD 移动、空格跳跃、左键拆除、右键放置、Q 换材、F 保存、R 复位。
Tab 释放鼠标并选择界面控件，Enter 确认。外观按钮切换材质包，Esc 打开设置。
默认目标为 120 FPS；设置中的帧率按钮可切换 60/120 并记住选择。
移动与碰撞按 60 Hz 模拟，相机和材质效果插值。实际帧率取决于屏幕刷新率与性能。
F8 在标题栏显示帧率、p95 帧间隔及区块上传量。benchmark 含同步回读成本。
侧栏支持 OBJ 几何和点光源，导入 objects-demo.json 查看示例；修改随 JSON 保存。
存档位于场景 JSON 旁的同名 .saves 目录，预览不会覆盖原场景。关闭前请保存。
编辑器导出的材质包随场景与存档保存。水面方块也参与碰撞。
请保留 fonts、material-packs 及本目录的编辑器脚本。源码中的 crates 是引擎库。

这是未签名的开发预览。项目许可见 LICENSE.txt，第三方声明见 THIRD-PARTY.txt、
RUST-LIBRARY.html 和 fonts 中的 OFL 文件。引擎与编辑器源码：
{source}
""", encoding="utf-8-sig")
    files = sorted(p for p in PAYLOAD.rglob("*") if p.is_file())
    sums = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(PAYLOAD).as_posix()}" + chr(10)
            for p in files]
    (PAYLOAD / "SHA256SUMS.txt").write_text("".join(sums), encoding="ascii")
    print("".join(sums))


if __name__ == "__main__":
    main()
