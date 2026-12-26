import { expect, open, test } from "nsh/test";
import { platform } from "process";

test("keeps the RTON scrollbars at the native editor edges", async () => {
  const app = await open(".", { locale: "en-US" });
  const editor = "id:rton-code-editor-1";
  const horizontal = "id:rton-editor-scrollbar-x";
  const vertical = "id:rton-editor-scrollbar-y";
  const anchor = "text:scroll-anchor";
  const wide = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".repeat(8);
  const rows = ["scroll-anchor", wide, ...Array.from({ length: 79 }, (_, i) => `r${i}`)];
  await app.setViewport(900, 680);
  const route = "id:lawnforge-nav-rton";
  if (!app.shows(route)) await app.press("id:lawnforge-nav-toggle");
  await app.press(route);
  await app.press("id:rton-new-menu");
  await app.press("id:rton-new-yaml");
  await app.waitFor(vertical);
  const toggleWrap = async () => {
    await app.press("id:tool-drawer-handle");
    await app.press("id:rton-wrap");
    await app.press("id:tool-drawer-close");
  };
  // The track wrapper is laid out even before the document overflows.
  const initiallyWrapped = !app.shows(horizontal);
  if (initiallyWrapped) {
    await toggleWrap();
    await app.waitFor(horizontal);
  }
  await app.type(editor, rows.join("\n"));
  await app.keyboard.press(platform === "macos" ? "cmd+up" : "ctrl+home");
  await app.waitFor(anchor);

  await app.waitUntil(() => {
    const frame = app.layout(editor);
    const x = app.layout(horizontal);
    const y = app.layout(vertical);
    const near = (a: number, b: number) => Math.abs(a - b) <= 1;
    return !!frame && !!x && !!y && x.height > 0 && y.width > 0
      && near(x.y + x.height, frame.y + frame.height)
      && near(y.x + y.width, frame.x + frame.width);
  });

  const track = app.layout(vertical)!;
  const origin = app.layout(anchor)!;
  await app.drag(vertical, { x: 0, y: 130 });
  // NSH recycles row slots and may keep the first line mounted offscreen.
  // It must leave the viewport, whether or not its slot was recycled.
  await app.waitUntil(() => {
    const row = app.layout(anchor);
    return !row || row.y + row.height <= track.y;
  });
  await app.drag(vertical, { x: 0, y: 4 - track.height / 2 });
  await app.waitUntil(() => {
    const row = app.layout(anchor);
    return !!row && Math.abs(row.y - origin.y) <= 1;
  });

  const initial = app.layout(anchor);
  expect(!!initial).toBe(true);
  await app.drag(horizontal, { x: 130, y: 0 });
  await app.waitUntil(() => {
    const shifted = app.layout(anchor);
    return !shifted || shifted.x + 100 < initial!.x;
  });

  await toggleWrap();
  await app.waitFor(horizontal, { state: "gone" });
  expect(app.shows(vertical)).toBe(true);
  if (!initiallyWrapped) await toggleWrap();
});
