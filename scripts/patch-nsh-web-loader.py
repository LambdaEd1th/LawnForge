"""Keep NSH 0.7.0 Web startup working without its optional early prefetch."""

import hashlib
import re
import sys
from pathlib import Path


def patch_loader(bundle: Path) -> None:
    index = bundle / "index.html"
    html = index.read_text(encoding="utf-8")
    tags = list(
        re.finditer(r'<script type="module" src="(nsh-start\.[0-9a-f]{10}\.js)">', html)
    )
    if len(tags) != 1:
        raise SystemExit("Unexpected NSH startup script tag; review the Web loader patch")
    tag = tags[0]
    old_loader = bundle / tag.group(1)
    source = old_loader.read_text(encoding="utf-8")
    original = """function take(url) {
  const response = fetches.get(url) ?? fetch(url);
  fetches.delete(url);
  return response;
}"""
    replacement = """function take(url) {
  let response;
  try {
    response = fetches.get(url);
    fetches.delete(url);
  } catch (error) {
    // The early script may not have loaded or initialized its binding.
    if (!(error instanceof ReferenceError)) throw error;
  }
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
    # keep the compressed Wasm, runtime modules and other generated assets.
    for path in (index, old_loader):
        for extension in (".br", ".gz"):
            path.with_name(path.name + extension).unlink(missing_ok=True)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} <NSH Web package directory>")
    patch_loader(Path(sys.argv[1]))
