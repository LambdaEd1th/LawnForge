"""Run with python3 -B scripts/ui-tests/test-nsh-web-loader.py."""

import hashlib
import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


spec = importlib.util.spec_from_file_location(
    "patch_loader", Path(__file__).resolve().parents[1] / "patch-nsh-web-loader.py"
)
loader = importlib.util.module_from_spec(spec)
spec.loader.exec_module(loader)


class SyntaxAssetTest(unittest.TestCase):
    data = loader.SYNTAX_MAGIC + b"postcard syntax dump"

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.bundle = Path(directory.name)
        digest = hashlib.sha256(self.data).hexdigest()
        self.asset = self.bundle / f"nsh-syntaxes.{digest[:10]}.bin"
        self.asset.write_bytes(self.data)
        self.vendor = self.bundle / "vendored.bin"
        self.vendor.write_bytes(self.data)
        syntax_patch = patch.object(loader, "POSTCARD_SYNTAX", self.vendor)
        syntax_patch.start()
        self.addCleanup(syntax_patch.stop)
        self.index = self.bundle / "index.html"
        self.index.write_text(
            '<script type="application/json" id="nsh-app">'
            f'{{"data":{{"syntaxes":"{self.asset.name}"}}}}</script>'
            f'<script type="application/json" id="nsh-fetch">["{self.asset.name}"]</script>'
            '<script type="module" src="nsh-start.0123456789.js"></script>',
            encoding="utf-8",
        )
        (self.bundle / "nsh-start.0123456789.js").write_text(
            "function take(url) {\n  const response = requested.get(url) ?? fetch(url);\n"
            "  requested.delete(url);\n  return response;\n}",
            encoding="utf-8",
        )

    def test_accepts_postcard_and_preserves_cli_owned_assets(self):
        sidecars = (f"{self.asset.name}.gz", f"{self.asset.name}.br", "runtime.wasm.gz")
        for name in ("index.html.br", *sidecars):
            (self.bundle / name).write_bytes(b"original sidecar")
        loader.patch_loader(self.bundle)
        html = self.index.read_text(encoding="utf-8")
        self.assertEqual(html.count(self.asset.name), 2)
        self.assertNotIn("nsh-start.0123456789.js", html)
        [script] = self.bundle.glob("nsh-start.*.js")
        self.assertIn("response.catch(() => fetch(url))", script.read_text(encoding="utf-8"))
        self.assertEqual(self.asset.read_bytes(), self.data)
        self.assertFalse((self.bundle / "index.html.br").exists())
        for name in sidecars:
            self.assertEqual((self.bundle / name).read_bytes(), b"original sidecar", name)

    def test_refuses_a_changed_loader_before_rewriting(self):
        script = self.bundle / "nsh-start.0123456789.js"
        script.write_text("function take(url) { return fetch(url); }", encoding="utf-8")
        original_index = self.index.read_bytes()
        with self.assertRaisesRegex(SystemExit, "Unexpected NSH startup script body"):
            loader.patch_loader(self.bundle)
        self.assertEqual(self.index.read_bytes(), original_index)
        self.assertTrue(script.is_file())

    def test_refuses_changed_input_before_rewriting(self):
        self.asset.write_bytes(loader.SYNTAX_MAGIC + b"unexpected Postcard syntax dump")
        original_index = self.index.read_bytes()
        with self.assertRaisesRegex(SystemExit, "Missing or mismatched NSH Postcard syntax asset"):
            loader.patch_loader(self.bundle)
        self.assertEqual(self.index.read_bytes(), original_index)
        self.assertTrue((self.bundle / "nsh-start.0123456789.js").is_file())

    def test_refuses_legacy_asset_reference(self):
        html = self.index.read_text(encoding="utf-8")
        self.index.write_text(html.replace(self.asset.name, "nsh-syntaxes.ea0da56d04.bin"),
                              encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "Unexpected NSH syntax asset reference"):
            loader.patch_loader(self.bundle)

    def test_refuses_bad_postcard_header(self):
        self.vendor.write_bytes(b"different codec")
        with self.assertRaisesRegex(SystemExit, "Invalid Postcard syntax asset header"):
            loader.patch_loader(self.bundle)


if __name__ == "__main__":
    unittest.main()
