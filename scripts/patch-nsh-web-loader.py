"""Retry failed NSH Web prefetches and verify the bundled Postcard syntax data."""

import hashlib
import json
import re
import sys
from pathlib import Path


SYNTAX_MAGIC = b"STPC\x01"
POSTCARD_SYNTAX = (
    Path(__file__).resolve().parents[1] / "vendor/two-face/generated/syntaxes-fancy-newlines.bin"
)


def verify_syntax_asset(bundle: Path, html: str) -> None:
    manifests = re.findall(
        r'<script type="application/json" id="nsh-app">(.*?)</script>', html, re.DOTALL
    )
    if len(manifests) != 1:
        raise SystemExit("Unexpected NSH app manifest; review the Web syntax asset patch")
    try:
        name = json.loads(manifests[0])["data"]["syntaxes"]
    except (KeyError, TypeError, ValueError) as error:
        raise SystemExit("Missing NSH syntax asset reference; review the Web syntax asset patch") from error

    wanted = POSTCARD_SYNTAX.read_bytes()
    if len(wanted) <= len(SYNTAX_MAGIC) or not wanted.startswith(SYNTAX_MAGIC):
        raise SystemExit(f"Invalid Postcard syntax asset header: {POSTCARD_SYNTAX}")
    # NSH packages syntax data from the resolved two-face crate and owns
    # the precompressed files. Refuse a stale asset or mismatched runtime.
    expected_name = f"nsh-syntaxes.{hashlib.sha256(wanted).hexdigest()[:10]}.bin"
    if name != expected_name:
        raise SystemExit(f"Unexpected NSH syntax asset reference {name!r}; expected {expected_name}")
    asset = bundle / expected_name
    if not asset.is_file() or asset.read_bytes() != wanted:
        raise SystemExit(f"Missing or mismatched NSH Postcard syntax asset: {asset}")


def patch_loader(bundle: Path) -> None:
    index = bundle / "index.html"
    html = index.read_text(encoding="utf-8")
    verify_syntax_asset(bundle, html)
    tags = list(
        re.finditer(r'<script type="module" src="(nsh-start\.[0-9a-f]{10}\.js)">', html)
    )
    if len(tags) != 1:
        raise SystemExit("Unexpected NSH startup script tag; review the Web loader patch")
    tag = tags[0]
    old_loader = bundle / tag.group(1)
    source = old_loader.read_text(encoding="utf-8")
    # NSH supplies an empty map when its early script is missing. Only retry
    # a rejected prefetch; a normal fetch must still report its own failure.
    original = """function take(url) {
  const response = requested.get(url) ?? fetch(url);
  requested.delete(url);
  return response;
}"""
    replacement = """function take(url) {
  const response = requested.get(url);
  requested.delete(url);
  return response ? response.catch(() => fetch(url)) : fetch(url);
}"""
    if source.count(original) != 1:
        raise SystemExit("Unexpected NSH startup script body; review the Web loader patch")
    patched = source.replace(original, replacement).encode("utf-8")
    fingerprint = hashlib.sha256(patched).hexdigest()[:10]
    loader_name = f"nsh-start.{fingerprint}.js"
    assert loader_name != old_loader.name
    (bundle / loader_name).write_bytes(patched)
    index.write_text(f"{html[:tag.start(1)]}{loader_name}{html[tag.end(1):]}", encoding="utf-8")
    old_loader.unlink()
    # Static servers can negotiate the precompressed HTML instead of the
    # rewritten index. Discard both stale representations of these tiny files;
    # keep the compressed Wasm, syntax data, runtime modules and other assets.
    for path in (index, old_loader):
        for extension in (".br", ".gz"):
            path.with_name(path.name + extension).unlink(missing_ok=True)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} <NSH Web package directory>")
    patch_loader(Path(sys.argv[1]))
