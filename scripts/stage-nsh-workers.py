"""Stage the Web Worker assets declared in the Rust transport crate."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "crates/runtime/worker"
SHARED = "../../worker-runtime.js"
MODULE = "./pkg/__MODULE__.js"


def plan():
    entries = json.loads((RUNTIME / "assets.json").read_text())
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
        cwd=ROOT,
    )
    crates = {
        package["name"]: Path(package["manifest_path"]).parent
        for package in json.loads(metadata)["packages"]
        if package["name"].endswith("_worker")
    }
    declared = {entry["module"] for entry in entries.values()}
    if declared != crates.keys():
        raise ValueError(f"Worker manifest differs from workspace: {declared ^ crates.keys()}")
    loaders = {}
    for entry in entries.values():
        path = Path(entry["path"])
        tool, folder, leaf = path.parts
        if folder != "worker" or not leaf.endswith(".js") or path in loaders:
            raise ValueError(f"Invalid or duplicate Worker path: {path}")
        source = ROOT / "crates" / entry.get("source", f"tools/{tool}-tool/assets/{path}")
        script = source.read_text()
        if script.count(MODULE) != 1 or script.count(SHARED) != 1:
            raise ValueError(f"Expected one shared runtime and one module URL in {source}")
        loaders[path] = (entry["module"], script)
    return crates, loaders


def build(module, crate, output):
    subprocess.run(
        [
            os.environ.get("WASM_PACK", "wasm-pack"), "build", str(crate),
            "--target", "web", "--release", "--out-dir", str(output),
            "--out-name", module, "--locked",
        ],
        cwd=ROOT, check=True, stdout=sys.stderr,
    )


def stage(work, compile_worker=build):
    crates, loaders = plan()
    assets = work / "assets"
    assets.mkdir()
    shutil.copyfile(RUNTIME / "worker-runtime.js", assets / "worker-runtime.js")
    for module, crate in crates.items():
        output = work / module
        compile_worker(module, crate, output)
        # RSB ZIP and catalog loads deliberately use the same Wasm build.
        for folder in {p.parent for p, (m, _) in loaders.items() if m == module}:
            pkg = assets / folder / "pkg"
            pkg.mkdir(parents=True, exist_ok=True)
            for name in (f"{module}.js", f"{module}_bg.wasm"):
                shutil.copyfile(output / name, pkg / name)
    # Include the loader text, routing and actual build artifacts. No timestamps
    # or absolute staging paths are part of the cache key.
    digest = hashlib.sha256()
    for path in sorted(assets.rglob("*")):
        if path.is_file():
            digest.update(path.relative_to(assets).as_posix().encode())
            digest.update(path.read_bytes())
    for path, (module, script) in sorted(loaders.items()):
        digest.update(f"{path.as_posix()}:{module}:{script}".encode())
    version = digest.hexdigest()[:16]
    for path, (module, script) in loaders.items():
        script = script.replace(SHARED, f"{SHARED}?v={version}")
        script = script.replace(MODULE, f"./pkg/{module}.js?v={version}")
        (assets / path).write_text(script)
    return version


if __name__ == "__main__":
    print(stage(Path(sys.argv[1]).resolve()))
