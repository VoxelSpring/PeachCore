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
    for client in ("sprout.exe", "range.exe", "peach.exe", "peach-server.exe", "peach-peer.exe"):
        shutil.copyfile(ROOT / "target/release" / client, PAYLOAD / client)
    (PAYLOAD / "editor").mkdir()
    for name in ("index.html", "editor.css", "editor.js", "scene.js", "packs.js", "builtin-packs.js", "demo.json", "README.md"):
        shutil.copyfile(ROOT / "tools/editor" / name, PAYLOAD / "editor" / name)
    shutil.copytree(ROOT / "assets/material-packs", PAYLOAD / "material-packs")
    shutil.copyfile(ROOT / "docs/material-packs.md", PAYLOAD / "material-packs/README.md")
    shutil.copyfile(ROOT / "crates/peach-net/README.md", PAYLOAD / "network.md")
    shutil.copytree(ROOT / "bindings", PAYLOAD / "bindings",
                    ignore=shutil.ignore_patterns("node_modules", "bin", "obj", "__pycache__", ".gitignore"))
    shutil.copytree(ROOT / "samples/sprout/content", PAYLOAD / "content")
    shutil.copyfile(ROOT / "tools/peach/cases/bridge-lamp.json", PAYLOAD / "bridge-lamp.json")
    shutil.copyfile(ROOT / "LICENSE", PAYLOAD / "LICENSE.txt")
    package_fonts()
    shutil.copyfile(rust_docs / "COPYRIGHT-library.html", PAYLOAD / "RUST-LIBRARY.html")
    (PAYLOAD / "THIRD-PARTY.txt").write_text(notices, encoding="utf-8")
    (PAYLOAD / "README.txt").write_text(fr"""桃核引擎 · 桃溪与水闸校准   |   Windows x64 · DX12   |   {date}

桃溪 · sprout.exe
按 F2 直达西灯，再按 F 熄灯或点亮。F1 看全景，F3 看水线，F4 看桥板。
可用 WASD 移动，Q 下降，E 上升。按住鼠标左键拖动转向，R 复位镜头。

水闸校准 · range.exe
点击一次捕获鼠标。用 WASD 移动、空格跳跃、左键射击、右键瞄准、Q 切换自动或三连发。
先向侧面移动绕过木挡板，命中固定靶。按 R 换弹后命中移动靶三次，按回车重试。

Esc 或右上角按钮打开设置。用 Tab 和方向键调整选项，Esc 返回。触屏可直接点按动作键。
设置按程序独立保存在 %LOCALAPPDATA%\PeachCore。建议使用支持 DirectX 12 的显卡。

开发工具 · 在解压目录用 PowerShell 运行
.\peach.exe describe
.\peach.exe inspect taoxi/lamp/west
.\peach.exe replay bridge-lamp.json
.\peach.exe replay range
.\peach.exe check content
.\sprout.exe --content content
.\peach.exe new fps MyRange
.\peach.exe new sandbox MyWorld
双击 editor\index.html 离线编辑关卡。用以下命令试玩示例，左键拆除、右键放置、Q 换材、F 存档。
.\peach.exe play editor\demo.json
.\peach.exe play editor\demo.json --resume
.\peach.exe play editor\demo.json --pack candy
.\peach.exe pack list
.\peach.exe pack export classic my-pack.json
.\peach.exe pack check my-pack.json
材质包支持顶、侧、底三面 16×16 像素贴图。编辑器可选三套风格、导入自定义包，导出关卡会包含贴图。
游戏中点击外观按钮，或用 Tab 选中它后按 Enter，可切换风格；F 存档会保存当前材质包。
.\peach.exe save export editor\demo.json edited.json
共同建造时先启动 peach-server.exe，再用独立窗口分别运行下列命令。
.\peach.exe join alice
.\peach.exe join bob
用 WASD 移动、Q/E 换层，F 放置或拆除标记格。更多用法请阅读 network.md。
仅用于可信网络，不要开放公网端口。脚本接入见 bindings\README.md。
编辑 content/taoxi.scene，将 amber.palette 换成 plum.palette。检查通过后带 --content 参数打开桃溪。
直接打开 sprout.exe 始终使用内置素材。创建新项目后请阅读项目许可，并保留源码与许可声明。

这是未签名的预览构建。许可见 LICENSE.txt。第三方声明见 THIRD-PARTY.txt 和 RUST-LIBRARY.html。
请保留程序旁的 fonts 目录。三个程序共用完整的思源黑体和 Noto Emoji 字体，版权和许可见目录中的 OFL 文件。
完整源码与变更记录
{source}
""", encoding="utf-8-sig")
    files = sorted(p for p in PAYLOAD.rglob("*") if p.is_file())
    sums = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(PAYLOAD).as_posix()}\n"
            for p in files]
    (PAYLOAD / "SHA256SUMS.txt").write_text("".join(sums), encoding="ascii")
    print("".join(sums))


if __name__ == "__main__":
    main()
