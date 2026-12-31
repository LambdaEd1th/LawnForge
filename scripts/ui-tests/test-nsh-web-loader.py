"""Run with python3 -B scripts/ui-tests/test-nsh-web-loader.py."""

import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


spec = importlib.util.spec_from_file_location(
    "patch_loader", Path(__file__).resolve().parents[1] / "patch-nsh-web-loader.py"
)
loader = importlib.util.module_from_spec(spec)
spec.loader.exec_module(loader)


class WebLoaderTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.bundle = Path(directory.name)
        self.script = self.bundle / "nsh-start.0123456789.js"
        self.script.write_text(
            "function take(url) {\n  const response = requested.get(url) ?? fetch(url);\n"
            "  requested.delete(url);\n  return response;\n}",
            encoding="utf-8",
        )
        self.index = self.bundle / "index.html"
        self.tag = f'<script type="module" src="{self.script.name}"></script>'
        self.index.write_text(self.tag, encoding="utf-8")

    def test_rewrites_loader_and_updates_its_fingerprint(self):
        loader.patch_loader(self.bundle)
        [script] = self.bundle.glob("nsh-start.*.js")
        self.assertIn("response.catch(() => fetch(url))", script.read_text(encoding="utf-8"))
        digest = hashlib.sha256(script.read_bytes()).hexdigest()[:10]
        self.assertEqual(script.name, f"nsh-start.{digest}.js")
        self.assertEqual(
            self.index.read_text(encoding="utf-8"), self.tag.replace(self.script.name, script.name)
        )
        self.assertFalse(self.script.exists())

    def test_preserves_cli_assets_and_removes_stale_compressed_files(self):
        asset = "nsh-syntaxes.1234567890.bin"
        manifest = (
            '<script type="application/json" id="nsh-app">'
            f'{{"data":{{"syntaxes":"{asset}"}}}}</script>'
        )
        self.index.write_text(manifest + self.tag, encoding="utf-8")
        keep = (asset, f"{asset}.br", f"{asset}.gz", "runtime.wasm.gz")
        stale = [f"{path.name}{ext}" for path in (self.index, self.script) for ext in (".br", ".gz")]
        for name in (*keep, *stale):
            (self.bundle / name).write_bytes(b"original")
        loader.patch_loader(self.bundle)
        self.assertIn(manifest, self.index.read_text(encoding="utf-8"))
        for name in keep:
            self.assertEqual((self.bundle / name).read_bytes(), b"original", name)
        for name in stale:
            self.assertFalse((self.bundle / name).exists(), name)

    def test_refuses_missing_or_duplicate_loader_tags(self):
        for html in ("", self.tag * 2):
            with self.subTest(html=html):
                self.index.write_text(html, encoding="utf-8")
                with self.assertRaisesRegex(SystemExit, "Unexpected NSH startup script tag"):
                    loader.patch_loader(self.bundle)
                self.assertEqual(self.index.read_text(encoding="utf-8"), html)
                self.assertTrue(self.script.is_file())

    def test_refuses_a_changed_loader_before_rewriting(self):
        self.script.write_text("function take(url) { return fetch(url); }", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "Unexpected NSH startup script body"):
            loader.patch_loader(self.bundle)
        self.assertEqual(self.index.read_text(encoding="utf-8"), self.tag)
        self.assertTrue(self.script.is_file())


class WorkerAssetsTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        spec = importlib.util.spec_from_file_location(
            "stage_workers", Path(__file__).resolve().parents[1] / "stage-nsh-workers.py"
        )
        cls.workers = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(cls.workers)

    def test_rejects_missing_modules_and_duplicate_urls_before_compiling(self):
        manifest = (self.workers.RUNTIME / "assets.json").read_text()
        with tempfile.TemporaryDirectory() as folder, patch.object(self.workers, "RUNTIME", Path(folder)):
            staged = Path(folder) / "assets.json"
            entries = json.loads(manifest)
            del entries["WEM"]
            staged.write_text(json.dumps(entries))
            with self.assertRaisesRegex(ValueError, "differs from workspace"):
                self.workers.plan()
            entries = json.loads(manifest)
            entries["WEM"]["path"] = entries["SMF"]["path"]
            staged.write_text(json.dumps(entries))
            with self.assertRaisesRegex(ValueError, "duplicate Worker path"):
                self.workers.plan()

    def test_packaging_shares_builds_and_propagates_content_changes(self):
        # Exercise the real manifest and staging code without compiling Wasm.
        workers = self.workers
        entries = json.loads((workers.RUNTIME / "assets.json").read_text())
        modules = {entry["module"] for entry in entries.values()}
        self.assertEqual(entries["RSB_CATALOG"]["module"], entries["RSB_ZIP"]["module"])

        def stage(content):
            built = []

            def fake_build(module, _crate, output):
                built.append(module)
                output.mkdir()
                (output / (module + ".js")).write_text(module)
                (output / (module + "_bg.wasm")).write_bytes(content)

            with tempfile.TemporaryDirectory() as folder:
                version = workers.stage(Path(folder), fake_build)
                self.assertCountEqual(built, modules)
                for entry in entries.values():
                    path = Path(folder) / "assets" / entry["path"]
                    script = path.read_text()
                    self.assertNotIn("__MODULE__", script)
                    self.assertIn(f"../../worker-runtime.js?v={version}", script)
                    module = entry["module"]
                    self.assertIn(f"./pkg/{module}.js?v={version}", script)
                    self.assertEqual((path.parent / "pkg" / (module + "_bg.wasm")).read_bytes(), content)
                return version

        original = stage(b"one")
        self.assertEqual(original, stage(b"one"))
        self.assertNotEqual(original, stage(b"two"))


if __name__ == "__main__":
    unittest.main()
