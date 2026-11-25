import { expect, open, test } from "nsh/test";
import { platform } from "process";

const appKitTest = platform === "macos" ? test : test.skip;

appKitTest("uses the native RTON text edit menu after an AppKit secondary click", async () => {
  const app = await open(".", { locale: "en-US", platform: "macos" });
  const editor = "id:rton-code-editor-1";
  const paste = "id:rton-text-paste";
  const original = "abc中文🌻";
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await app.press("id:rton-new-menu");
  await app.press("id:rton-new-yaml");
  await app.type(editor, original);
  await app.waitFor("text:" + original);

  await app.rightClick("text:" + original);
  await app.waitFor(paste);
  expect(app.enabled("id:rton-text-copy")).toBe(false);
  expect(app.enabled("id:rton-text-cut")).toBe(false);
  await app.press("id:rton-text-select-all");
  await app.waitFor(paste, { state: "gone" });

  await app.rightClick("text:" + original);
  await app.waitFor(paste);
  expect(app.enabled("id:rton-text-copy")).toBe(true);
  expect(app.enabled("id:rton-text-cut")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor(paste, { state: "gone" });

  // Escape returns keyboard focus to the editor without losing its selection.
  // No test action writes to the desktop's shared clipboard.
  await app.keyboard.press("backspace");
  await app.waitUntil(() => app.value(editor) === "");
  await app.keyboard.press("mod+z");
  await app.waitUntil(() => app.value(editor) === original);
});
