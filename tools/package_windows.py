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
    shutil.copyfile(ROOT / "target/release/sprout.exe", PAYLOAD / "sprout.exe")
    shutil.copyfile(ROOT / "LICENSE", PAYLOAD / "LICENSE.txt")
    shutil.copyfile(rust_docs / "COPYRIGHT-library.html", PAYLOAD / "RUST-LIBRARY.html")
    (PAYLOAD / "THIRD-PARTY.txt").write_text(notices, encoding="utf-8")
    (PAYLOAD / "README.txt").write_text(f"""桃核引擎 · 桃溪   |   Windows x64 · DX12   |   {date}

解压后打开 sprout.exe 进入自由观察模式。建议使用支持 DirectX 12 的显卡。
WASD 移动，Q 下降，E 上升。按住鼠标左键拖动转向，R 复位镜头。
Esc 或右上角按钮打开设置。拖动滑杆调整灵敏度，Esc 或“返回”继续。

这是未签名的预览构建。许可见 LICENSE.txt。第三方声明见 THIRD-PARTY.txt 和 RUST-LIBRARY.html。
完整源码与变更记录
{source}
""", encoding="utf-8-sig")
    files = sorted(PAYLOAD.iterdir())
    sums = [f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in files]
    (PAYLOAD / "SHA256SUMS.txt").write_text("".join(sums), encoding="ascii")
    print("".join(sums))


if __name__ == "__main__":
    main()
