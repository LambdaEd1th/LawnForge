import { open, test } from "nsh/test";
import { platform } from "process";
import { createRtonDocument, launchEditor } from "./test-utils/editors";

const appKitTest = platform === "macos" ? test : test.skip;

appKitTest("uses the native RTON text edit menu after an AppKit secondary click", async () => {
  const app = await open(".", { locale: "en-US", platform: "macos" });
  const editor = "id:rton-code-editor-1";
  const paste = "id:rton-text-paste";
  const original = "abc中文🌻";
  const openEditMenu = async (text: string, selected: boolean) => {
    const selector = "text:" + text;
    // Wait for the edit, its selection and AppKit's line layout to agree.
    // A pending selection update dismisses an already open context menu.
    let previous: { x: number, y: number } | undefined;
    await app.waitUntil(() => {
      if (app.value(editor) !== text || !app.shows("id:rton-live-position")) return false;
      const field = app.layout(editor);
      const line = app.layout(selector);
      if (!field || !line || !line.width || !line.height) return false;
      const x = line.x + line.width / 2;
      const y = line.y + line.height / 2;
      const settled = previous?.x === x && previous.y === y;
      previous = { x, y };
      return settled && x >= field.x && x < field.x + field.width && y >= field.y && y < field.y + field.height;
    });
    await app.rightClick(selector);
    await app.waitFor(paste);
    // Selection and menu visibility arrive in separate AppKit events.
    await app.waitUntil(() => app.shows(paste) && app.enabled(paste)
      && app.enabled("id:rton-text-copy") === selected
      && app.enabled("id:rton-text-cut") === selected);
  };
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "yaml");
  await app.type(editor, original);
  await openEditMenu(original, false);
  await app.press("id:rton-text-select-all");
  await app.waitFor(paste, { state: "gone" });

  await openEditMenu(original, true);
  await app.keyboard.press("escape");
  await app.waitFor(paste, { state: "gone" });

  // Escape returns keyboard focus to the editor without losing its selection.
  // No test action writes to the desktop's shared clipboard.
  await app.keyboard.press("backspace");
  await app.waitUntil(() => app.value(editor) === "");
  await app.keyboard.press("mod+z");
  await app.waitUntil(() => app.value(editor) === original);

  // Typing while the menu has focus replaces the editor's selection and
  // leaves a normal undo step instead of swallowing the first keystroke.
  await app.keyboard.press("mod+a");
  await openEditMenu(original, true);
  await app.keyboard.press("q");
  await app.waitFor(paste, { state: "gone" }).catch((error) => {
    throw new Error(`Typing q did not dismiss RTON text menu: ${error}; editor=${app.value(editor)}`);
  });
  await app.waitUntil(() => app.value(editor) === "q");
  // The replacement must leave a caret, or the next character overwrites q.
  await app.keyboard.press("w");
  await app.waitUntil(() => app.value(editor) === "qw");
  await app.keyboard.press("mod+z");
  await app.waitUntil(() => app.value(editor) === "q");
  await openEditMenu("q", false);
  await app.keyboard.press("mod+z");
  await app.waitFor(paste, { state: "gone" }).catch((error) => {
    throw new Error(`Undo did not dismiss RTON text menu: ${error}; editor=${app.value(editor)}`);
  });
  await app.waitUntil(() => app.value(editor) === original);
});
