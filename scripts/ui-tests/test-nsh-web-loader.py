"""Run with python3 -B scripts/ui-tests/test-nsh-web-loader.py."""

import hashlib
import importlib.util
import tempfile
import unittest
from pathlib import Path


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


if __name__ == "__main__":
    unittest.main()
