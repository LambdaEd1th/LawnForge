import { expect, open, test } from "nsh/test";
import { platform } from "process";

const appKitTest = platform === "macos" ? test : test.skip;

appKitTest("uses the RTON Hex edit menu after AppKit secondary clicks", async () => {
  const app = await open(".", { locale: "en-US", colorScheme: "dark", platform: "macos" });
  const paste = "id:rton-hex-paste";
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await app.press("id:rton-new-menu");
  await app.press("id:rton-new-json");
  await app.type("id:rton-code-editor-1", '{"ok":true}');
  await app.press("id:rton-mode-select");
  await app.press("label:RTON");
  await app.waitFor("id:rton-hex-byte-0");

  await app.press("id:rton-hex-byte-0");
  await app.keyboard.press("shift+right");
  await app.keyboard.press("shift+right");
  await app.rightClick("id:rton-ascii-byte-1");
  await app.waitFor(paste);
  await app.waitFor("text:0x54"); // The inspector follows the clicked byte.
  await app.waitFor("text:/00000000.*00000002/"); // The old range remains selected.
  const colors = (pane: string) => [0, 1, 2].map(byte =>
    app.viewStyle(`id:rton-${pane}-byte-${byte}`)?.backgroundColor);
  const caretColors = [colors("hex"), colors("ascii")];
  for (const [left, caret, right] of caretColors) {
    expect(caret != null && left != null).toBe(true);
    expect(left).toBe(right);
    expect(caret).not.toBe(left);
  }
  await app.keyboard.press("escape");
  await app.waitFor(paste, { state: "gone" });
  await app.hover("id:rton-hex-byte-1");
  expect(colors("hex")).toEqual(caretColors[0]);
  await app.hover("id:rton-ascii-byte-1");
  expect(colors("ascii")).toEqual(caretColors[1]);
  await app.keyboard.press("right");
  await app.waitFor("text:/^00000002 · 4F · /");

  const byte = "id:rton-hex-byte-2";
  await app.rightClick(byte);
  await app.waitFor(paste);
  expect(app.enabled("id:rton-hex-copy")).toBe(true);
  expect(app.enabled("id:rton-hex-cut")).toBe(true);

  // Target the backdrop at the underlying byte's position, rather than
  // having the driver try to scroll the covered virtual-list row into view.
  const backdrop = "id:rton-hex-menu-backdrop";
  const shield = app.layout(backdrop);
  const otherByte = app.layout("id:rton-hex-byte-0");
  if (!shield || !otherByte) throw new Error("Expected the menu backdrop over the grid");
  await app.press(backdrop, { position: { x: otherByte.x - shield.x + 3, y: otherByte.y - shield.y + 3 } });
  await app.waitFor(paste, { state: "gone" });
  await app.waitFor("text:/^00000002 · 4F · /");
  await app.rightClick(byte);
  await app.waitFor(paste);
  await app.rightClick(backdrop);
  await app.waitFor(paste, { state: "gone" });
  await app.waitFor("text:/^00000002 · 4F · /");

  await app.rightClick(byte);
  await app.waitFor(paste);
  await app.press("id:rton-hex-select-all");
  await app.waitFor(paste, { state: "gone" });
  await app.rightClick(byte);
  await app.waitFor(paste);
  await app.keyboard.press("escape");
  await app.waitFor(paste, { state: "gone" });

  // Escape leaves the selected bytes and returns grid keyboard focus. Do
  // not run Copy or Cut against the desktop's shared clipboard.
  await app.keyboard.press("backspace");
  await app.waitFor("text:/^00000000 · 00 · /");
  await app.keyboard.press("mod+z");
  await app.waitFor("text:/^00000000 · 52 · /");
});
