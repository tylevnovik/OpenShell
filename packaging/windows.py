"""从当前工作树发布 Windows x64 便携包。Python 3.11+，MSVC，Windows SDK 和 .NET。"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
PACKAGE = ROOT / "artifacts" / "portable"
CARGO_OUTPUT = ROOT / "target" / "portable"
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["workspace"]["package"]["version"]


def run(*args: str) -> str:
    return subprocess.check_output(args, cwd=ROOT, encoding="utf8").strip()


def publish(dest: Path, version: str) -> None:
    if sys.platform != "win32" or f"host: {TARGET}" not in run("rustc", "-vV"):
        raise SystemExit("Windows x64 MSVC is required.")
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    rustup = Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup"))
    flags = []
    for source, label in [(ROOT, "/OpenShell"), (cargo, "/cargo"), (rustup, "/rustup")]:
        for path in dict.fromkeys([str(source), source.as_posix()]):
            flags.append(f"--remap-path-prefix={path}={label}")
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), CARGO_INCREMENTAL="0")
    env.setdefault("CARGO_BUILD_JOBS", "6")
    subprocess.run([
        "dotnet", "publish", "src/OpenShell.Gui.Host/OpenShell.Gui.Host.csproj",
        "-c", "Release", "-r", "win-x64", "--self-contained", "true", "-o", str(dest),
        "-p:Version=" + version, "-p:DesktopCargoDir=" + str(CARGO_OUTPUT),
        "-p:DebugType=None", "-p:DebugSymbols=false",
    ], cwd=ROOT, env=env, check=True)


def check_exe(path: Path) -> None:
    data = path.read_bytes()
    offset = int.from_bytes(data[60:64], "little")
    if data[offset:offset+6] != b"PE\0\0\x64\x86" or data[offset+92:offset+94] != b"\x02\0":
        raise ValueError(f"Expected a Windows x64 GUI application: {path.name}")
    if b"glass_optics\0" not in data or b"GLASS_SNAPSHOT" in data or b"openshell-gui.dll" in data:
        raise ValueError("Unexpected renderer, test configuration or managed apphost.")
    folded = data.lower()
    for needle in [ROOT, Path.home(), Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]:
        for text in (str(needle).lower(), needle.as_posix().lower()):
            if text.encode() in folded or text.encode("utf-16-le") in folded:
                raise ValueError(f"Local path in executable: {needle.name}")


def smoke(folder: Path) -> None:
    with tempfile.TemporaryDirectory(prefix="openshell-package-") as isolated:
        home = Path(isolated)
        (home / "root").mkdir()
        (home / "root" / "演示.txt").write_text("OpenShell", encoding="utf8")
        path = "fs::" + (home / "root").as_posix()
        requests = [{"id": 1, "op": "hello"}, {"id": 2, "op": "list", "path": path},
                    {"id": 3, "op": "command", "path": path, "text": "Get-Date -Format yyyy"}]
        result = subprocess.run([str(folder / "openshell-cli.exe"), "--desktop-bridge"],
                                cwd=home, encoding="utf8", capture_output=True, check=True, timeout=60,
                                env=dict(os.environ, OPENSHELL_HOME=str(home / "state")),
                                input="".join(json.dumps(r) + "\n" for r in requests))
        hello, items, command = (json.loads(line) for line in result.stdout.splitlines())
        if (not all(r.get("ok") for r in [hello, items, command])
                or hello["data"]["version"] != 1 or len(hello["data"]["commands"]) < 100
                or items["data"]["items"][0]["name"] != "演示.txt" or command["data"]["exitCode"]):
            raise ValueError("Portable backend failed the smoke test.")
        print("Portable shell:", len(hello["data"]["commands"]), "commands,", len(hello["data"]["providers"]), "providers")


def dependencies() -> list[dict]:
    graph = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET))
    tree = run("cargo", "tree", "--locked", "--target", TARGET, "-p", "openshell-gui",
               "--edges", "normal", "--prefix", "none", "--format", "{p}")
    required = {tuple(line.split()[:2]) for line in tree.splitlines()}
    entries = [pkg for pkg in graph["packages"] if (pkg["name"], "v" + pkg["version"]) in required]
    if len(entries) != len(required):
        raise ValueError("Native dependency inventory mismatch.")
    return sorted(entries, key=lambda item: (item["name"], item["version"]))


def notices(folder: Path) -> None:
    deps = dependencies()
    target = folder / "licenses"
    target.mkdir(parents=True, exist_ok=True)
    packages = {p["name"]: Path(p["manifest_path"]).parent for p in deps}
    glass = packages["gpui-liquid-glass"]
    renderer = packages["gpui_renderer_d3d11"]
    if renderer.parent.parent != glass or any(name.startswith("webview2-") for name in packages):
        raise ValueError("Expected the pinned glass renderer without WebView2.")
    for origin, filename in [
        (glass / "LICENSE", "LICENSE-GLASS.txt"), (glass / "NOTICE", "NOTICE-GLASS.txt"),
        (glass / "docs/LICENSE-LUCIDE", "LICENSE-LUCIDE.txt"),
        (renderer / "LICENSE-APACHE", "LICENSE-RENDERER.txt"), (renderer / "README.md", "RENDERER.md"),
        (Path(run("rustc", "--print", "sysroot")) / "share/doc/rust/COPYRIGHT-library.html", "RUST.html"),
    ]:
        shutil.copyfile(origin, target / filename)

    # 只列出实际 Windows 产品依赖，不带截图工具或构建依赖。
    entries = ["OpenShell / Windows x64 runtime dependencies", ""]
    texts: dict[str, list[str]] = {}
    notice = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense)", re.I)
    for dep in deps:
        if dep["source"] is None:
            continue
        name, version = dep["name"], dep["version"]
        key = f"{name} {version}"
        location = Path(dep["manifest_path"]).parent
        source = dep["source"] if dep["source"].startswith("git+") else f"https://crates.io/crates/{name}/{version}"
        entries.append(f"{key} | {dep['license']} | {source}")
        files = [f for f in sorted(location.iterdir()) if f.is_file() and notice.match(f.name)]
        if name in {"rust-i18n-macro", "rust-i18n-support"}:
            files.append(packages["rust-i18n"] / "LICENSE")
        if name == "taffy" and version == "0.16.1":
            files.append(glass / "docs/licenses/taffy-MIT.txt")
        if not files and "Apache-2.0" in (dep["license"] or ""):
            files.append(glass / "LICENSE")
        if not files and dep["license"] == "MIT" and dep["authors"]:
            license_text = (packages["rust-i18n"] / "LICENSE").read_text(encoding="utf8")
            terms = license_text[license_text.index("Permission is hereby granted"):]
            texts.setdefault("Authors: " + ", ".join(dep["authors"]) + "\n\n" + terms, []).append(key)
        elif not files:
            raise ValueError(f"Check upstream notices for {key}")
        for file in files:
            text = file.read_text(encoding="utf-8-sig").strip()
            texts.setdefault(text, []).append(f"{key} / {file.name}")
        if name == "option-ext":
            # 保留未修改的上游源码包及 Cargo.lock 的对应校验值。
            archive = location.parents[2] / "cache" / location.parent.name / (location.name + ".crate")
            lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf8"))
            expected = next(p["checksum"] for p in lock["package"] if p["name"] == name and p["version"] == version)
            if hashlib.sha256(archive.read_bytes()).hexdigest() != expected:
                raise ValueError("option-ext source checksum mismatch")
            shutil.copyfile(archive, target / (location.name + ".tar.gz"))
    for body, owners in texts.items():
        entries.extend(["", "=" * 74, *owners, "", body])
    (target / "RUST-DEPENDENCIES.txt").write_text("\n".join(entries), encoding="utf8")

    # 取实际发布引擎的还原元数据，避免手工维护两个版本号列表。
    assets = json.loads((ROOT / "artifacts/obj/OpenShell.Cli.Host/project.assets.json").read_bytes())
    roots = [Path(r) for r in assets["packageFolders"]]
    managed = []
    packages = dict(assets["libraries"])
    for framework in assets["project"]["frameworks"].values():
        for runtime in framework.get("downloadDependencies", []):
            if runtime["name"] == "Microsoft.NETCore.App.Runtime.win-x64":
                version = runtime["version"].lstrip("[").split(",")[0]
                key = f"{runtime['name']}/{version}"
                packages[key] = {"type": "package", "path": key.lower()}
    notes: dict[str, list[str]] = {}
    for key, dep in sorted(packages.items()):
        if dep["type"] != "package":
            continue
        managed.append(f"{key}  https://www.nuget.org/packages/{key}")
        base = next(root / dep["path"] for root in roots if (root / dep["path"]).is_dir())
        for file in sorted(base.iterdir()):
            if file.is_file() and (notice.match(file.name) or re.match("third[-_]?party", file.name, re.I)):
                note = file.read_text(encoding="utf-8-sig").strip()
                notes.setdefault(note, []).append(f"{key} / {file.name}")
    for body, owners in notes.items():
        managed.extend(["", "=" * 74, *owners, "", body])
    (target / "NUGET.txt").write_text("\n".join(managed), encoding="utf8")
    print(f"Notices: {len(deps)} Rust packages including OpenShell,{len(managed)} NuGet references")


def bundle(output: Path, version: str, tar: bool, verify_window: bool) -> None:
    if not re.fullmatch(r"[0-9]+(?:\.[0-9]+){2}(?:[-+][A-Za-z0-9.+-]+)?", version):
        raise ValueError("Expected a release version without the v prefix.")
    output.mkdir(parents=True, exist_ok=True)
    stem = f"openshell-{version}-win-x64"
    with tempfile.TemporaryDirectory(dir=output, prefix=".publish-") as temp:
        work = Path(temp)
        folder = work / "app"
        publish(work / "build", version)
        folder.mkdir()
        for file in ("openshell-gui.exe", "openshell-cli.exe", "ThirdPartyNotices.md"):
            shutil.copyfile(work / "build" / file, folder / file)
        shutil.copyfile(ROOT / "packaging/README-win-x64.txt", folder / "README.txt")
        check_exe(folder / "openshell-gui.exe")
        notices(folder)
        files = sorted(f for f in folder.rglob("*") if f.is_file())
        zip_path = work / (stem + ".zip")
        with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED, compresslevel=8) as archive:
            for file in files:
                archive.write(file, file.relative_to(folder).as_posix())

        # 只从刚生成的压缩包启动，并逐文件核对内容。
        unpacked = work / "unpacked"
        with zipfile.ZipFile(zip_path) as archive:
            archive.extractall(unpacked)
        for file in files:
            if (unpacked / file.relative_to(folder)).read_bytes() != file.read_bytes():
                raise ValueError(f"Round trip mismatch: {file}")
        smoke(unpacked)
        if verify_window:
            subprocess.run(["pwsh", "-File", str(ROOT / "packaging/Test-NativeWindow.ps1"),
                            "-Directory", str(unpacked)], cwd=ROOT, check=True, timeout=120)
        deliver = [zip_path]
        if tar:
            import tarfile
            path = work / (stem + ".tar.gz")
            with tarfile.open(path, "w:gz") as archive:
                for file in files:
                    archive.add(file, arcname=file.relative_to(folder).as_posix())
            deliver.append(path)
        for archive in deliver:
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            (output / (archive.name + ".sha256")).write_text(f"{digest}  {archive.name}\n", encoding="ascii")
            archive.replace(output / archive.name)
            print(digest, archive.name)


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--output", type=Path, default=PACKAGE)
    args.add_argument("--version", default=VERSION)
    args.add_argument("--tar", action="store_true", help="同时创建原发布渠道使用的 tar.gz")
    args.add_argument("--verify-window", action="store_true", help="在独立桌面上启动并关闭解压后的正式窗口")
    settings = args.parse_args()
    bundle(settings.output.resolve(), settings.version, settings.tar, settings.verify_window)
