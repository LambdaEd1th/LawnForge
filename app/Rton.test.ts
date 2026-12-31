import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { createRtonDocument, launchEditor, openRtonFixture, openToolMenu } from "./test-utils/editors";

async function selectRtonMode(app, title: "RTON" | "JSON" | "YAML" | "TOML") {
  const segment = "id:rton-view-" + title.toLowerCase();
  await app.waitFor(segment);
  await app.press(segment);
}

function rtonHexByte(offset: number) {
  const address = offset.toString(16).toUpperCase().padStart(8, "0");
  return `label:/^${address}: [0-9A-F]{2}$/`;
}

test("keeps the native RTON code editor and undo history on navigation", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  const text = "abc中文";
  const editor = await openRtonFixture(app, "yaml", text);
  await app.waitFor("text:" + text);
  await app.press("id:lawnforge-home");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("id:lawnforge-nav-rton");
  await app.waitFor("id:lawnforge-sidebar", { state: "gone" });
  await app.waitFor(editor);
  await app.waitUntil(() => app.value(editor) === text && app.enabled("id:rton-history-undo"));
  await app.press("id:rton-history-undo");
  await app.waitUntil(() => app.value(editor) === "" && app.enabled("id:rton-history-redo"));
  await app.press("id:rton-history-redo");
  await app.waitUntil(() => app.value(editor) === text);
  await app.waitFor("text:" + text);
});

test("cancels and discards a dirty RTON tab from the native unsaved dialog", async () => {
  const app = await open(".", { locale: "en-US" });
  const editor = "id:rton-code-editor-1";
  const tab = "id:rton-tab-1";
  const dialog = "id:rton-unsaved-dialog";
  const content = "value: keep this until discarded";
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "yaml");
  await app.type(editor, content);
  await app.waitUntil(() => app.value(editor) === content);
  const close = app.shows("label:Close tab untitled-1.yaml")
    ? "label:Close tab untitled-1.yaml" : "label:关闭标签 untitled-1.yaml";

  // Enter activates the initially focused Cancel button, then Escape cancels
  // through the platform's modal dismissal path on the next opening.
  for (const key of ["enter", "escape"]) {
    await app.press(close);
    await app.waitFor(dialog);
    await app.keyboard.press(key);
    await app.waitFor(dialog, { state: "gone" });
    await app.waitFor(tab);
    expect(app.value(editor)).toBe(content);
  }

  await app.press(close);
  await app.waitFor(dialog);
  await app.press(app.shows("label:Discard and close") ? "label:Discard and close" : "label:放弃并关闭");
  await app.waitFor(dialog, { state: "gone" });
  await app.waitFor(tab, { state: "gone" });
});

// NSH's native IME driver uses AppKit's NSTextInputClient; GTK does
// not expose this operation to nsh/test.
const appKitTest = platform === "macos" ? test : test.skip;
appKitTest("preserves the RTON caret through AppKit marked text and cancellation", async () => {
  const app = await open(".", { locale: "en-US" });
  const editor = "id:rton-code-editor-1";
  const left = "key: α🌻";
  const right = "尾";
  const original = left + right;
  const inserted = left + "中" + right;
  const column = left.length + 1; // UTF-16 column immediately after the emoji.
  const caret = col => app.waitUntil(() => app.texts().some(text => {
    const value = text.replace(/[\u2066-\u2069]/g, "");
    return value === `Ln 1, Col ${col}` || value === `第 1 行，第 ${col} 列`;
  }));

  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "yaml");
  await app.type(editor, original);
  await app.waitFor("text:" + original);
  await app.keyboard.press("left");
  await caret(column);

  await app.compose(editor, "ni");
  // NSH renders marked text inline, while the committed value stays unchanged.
  await app.waitFor("text:" + left + "ni" + right);
  await caret(column);
  expect(app.value(editor)).toBe(original);
  await app.compose(editor, "你好");
  await app.waitFor("text:" + left + "你好" + right);
  await app.waitFor("text:" + left + "ni" + right, { state: "gone" });
  await caret(column);
  expect(app.value(editor)).toBe(original);

  await app.compose(editor, "");
  await app.waitFor("text:" + original);
  await app.waitFor("text:" + left + "你好" + right, { state: "gone" });
  await caret(column);
  expect(app.value(editor)).toBe(original);
  // The driver ends marked text by cancellation. Type committed text at
  // the existing caret, without clicking or resetting the selection.
  await app.type(editor, "中");
  await app.waitFor("text:" + inserted);
  await caret(column + 1);
  expect(app.value(editor)).toBe(inserted);
  await app.press("id:rton-history-undo");
  await app.waitFor("text:" + original);
  await caret(column);
  expect(app.value(editor)).toBe(original);
  await app.press("id:rton-history-redo");
  await app.waitFor("text:" + inserted);
  await caret(column + 1);
  expect(app.value(editor)).toBe(inserted);
});

test("creates a default RTON tab using the preferred mode and then the active mode", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await app.waitFor("id:rton-empty-formats");
  await selectRtonMode(app, "YAML");
  await app.press("id:rton-toggle-wrap");
  expect(app.shows("id:rton-code-editor-1")).toBe(false);
  expect(app.shows("id:rton-hex-grid")).toBe(false);

  await app.press("id:rton-new");
  await app.waitFor("id:rton-code-editor-1");
  expect(app.texts()).toContain("untitled-1.yaml");

  // The default document is indexed on the next frame. Its new-file
  // controls move beside the first tab once the row has been measured.
  await app.waitFor("id:rton-index-rows");
  await app.waitUntil(() => {
    const tab = app.layout("id:document-tab-frame");
    const add = app.layout("id:rton-new");
    const menu = app.layout("id:rton-new-menu");
    return !!tab && !!add && !!menu && Math.abs(add.x - tab.x - tab.width - 3) <= 1
      && Math.abs(menu.x - add.x - add.width - 2) <= 1;
  });
  await createRtonDocument(app, "json");
  await app.waitFor("id:rton-code-editor-2");
  await app.press("id:rton-new");
  await app.waitFor("id:rton-code-editor-3");
  expect(app.texts()).toContain("untitled-3.json");
});

test("reorders RTON tabs on the native desktop without switching documents", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  for (const [index, text] of ["sunflower", "peashooter", "wallnut"].entries()) {
    await createRtonDocument(app, "yaml");
    await app.type("id:rton-code-editor-" + (index + 1), text);
    await app.waitFor("text:" + text);
  }
  const tab = (number: number) => app.layout("id:rton-tab-" + number);
  const first = tab(1);
  const third = tab(3);
  if (!first || !third) throw new Error("RTON document tabs are not laid out");
  await app.drag("id:rton-tab-1", { x: third.x + third.width * 0.9 - first.x - first.width / 2, y: 0 });
  await app.waitUntil(() => {
    const a = tab(1), b = tab(2), c = tab(3);
    return !!a && !!b && !!c && b.x < c.x && c.x < a.x;
  });
  expect(app.texts()).toContain("untitled-3.yaml");
  expect(app.shows("id:rton-code-editor-3")).toBe(true);
  expect(app.texts()).toContain("wallnut");
});

test("resizes both RTON side panels and restores them on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "json");
  await app.waitFor("id:rton-code-editor-1");
  await app.press("id:rton-toggle-files");
  const files = "id:rton-file-dock";
  const inspector = "id:rton-inspector-dock";
  const width = (id: string) => app.layout(id)?.width ?? 0;
  await app.waitUntil(() => width(files) > 0 && width(inspector) > 0);
  expect(app.shows("id:rton-file-sheet")).toBe(false);
  expect(app.shows("id:rton-quick-files")).toBe(false);
  const left = width(files), right = width(inspector);
  await app.drag("id:rton-files-splitter", { x: 48, y: 0 });
  await app.waitUntil(() => width(files) > left + 20);
  expect(width(inspector)).toBe(right);
  const newLeft = width(files);
  await app.drag("id:rton-inspector-splitter", { x: -48, y: 0 });
  await app.waitUntil(() => width(inspector) > right + 20);
  expect(width(files)).toBe(newLeft);
  const newRight = width(inspector);
  await app.setViewport(960, 820);
  await app.waitFor(files, { state: "gone" });
  await app.waitFor(inspector, { state: "gone" });
  expect(app.shows("id:rton-file-sheet")).toBe(false);
  await app.setViewport(1440, 960);
  await app.waitFor("id:lawnforge-sidebar");
  await app.press("id:lawnforge-nav-toggle");
  await app.waitFor("id:lawnforge-sidebar", { state: "gone" });
  await app.waitUntil(() => width(files) === newLeft && width(inspector) === newRight);
  expect(app.shows("id:rton-code-editor-1")).toBe(true);
});

test("shows RTON Inspector properties and expands a branch on native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"nested":{"leaf":"inside"}}');
  await app.press("id:rton-quick-check");
  await app.waitFor("id:rton-inspector-dock");
  await app.waitFor("text:nested");
  expect(app.shows("id:rton-inspector-sheet")).toBe(false);
  expect(app.shows("id:rton-quick-inspector")).toBe(false);
  await app.press("id:rton-inspector-index-tab");
  await app.keyboard.press("right");
  await app.waitFor("id:rton-inspector-properties");
  expect(app.shows("id:rton-index-panel")).toBe(false);
  await app.waitFor("id:rton-inspector-property-name");
  await app.waitFor("id:rton-inspector-stat-nodes");
  await app.press("id:rton-close-index");
  await app.waitFor("id:rton-inspector-dock", { state: "gone" });
  await app.press("id:rton-toggle-outline");
  await app.waitFor("id:rton-inspector-stat-nodes");
  await app.press("id:rton-inspector-properties-tab");
  await app.keyboard.press("left");
  await app.waitFor("id:rton-index-panel");
  await app.waitFor("text:nested");
  expect(app.shows("text:leaf")).toBe(false);
  await app.press("$.nested#0");
  await app.waitFor("text:leaf");
  await app.setViewport(960, 820);
  await app.waitFor("id:rton-inspector-dock", { state: "gone" });
  expect(app.shows("id:rton-inspector-sheet")).toBe(false);
  await app.press("id:rton-toggle-outline");
  await app.waitFor("id:rton-inspector-sheet");
  await app.waitFor("text:leaf");
  await app.keyboard.press("escape");
  await app.waitFor("id:rton-inspector-sheet", { state: "gone" });
});

test("jumps from an RTON Inspector match to native editor source", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(960, 820);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{\n  "🌻": 0, "needle": "sunflower"\n}');
  await app.press("id:rton-quick-check");
  await app.waitFor("text:/^(Document parsed successfully|文档解析成功)$/");
  expect(app.shows("id:rton-inspector-sheet")).toBe(false);
  await app.press("id:rton-toggle-outline");
  await app.waitFor("id:rton-index-panel");
  await app.type("id:rton-index-search", "sunflower");
  await app.waitFor("id:rton-index-match");
  await app.press("id:rton-index-match");
  expect(app.shows("id:rton-inspector-sheet")).toBe(true);
  await app.press("id:rton-close-index");
  await app.waitFor("id:rton-inspector-sheet", { state: "gone" });
  await app.waitFor("id:rton-live-position");
  // The preceding 🌻 takes two UTF-16 units. The quote before needle is column 12.
  expect(app.texts().some(text =>
    /Ln 2, Col 12|第 2 行，第 12 列/.test(text.replace(/[\u2066-\u2069]/g, "")),
  )).toBe(true);
});

test("edits binary RTON bytes and undoes on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "yaml");
  await app.type("id:rton-code-editor-1", "name: example");
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(0));
  // The ASCII column owns printable keys even though it isn't a text field.
  for (const [key, byte] of [["/", "2F"], ["shift+/", "3F"]]) {
    await app.press("label:/^00000000: R$/");
    await app.keyboard.press(key);
    expect(app.shows("id:lawnforge-shortcuts")).toBe(false);
    await app.waitFor(`label:/^00000000: ${byte}$/`);
    await app.press("id:rton-history-undo");
    await app.waitFor("label:/^00000000: 52$/");
  }
  await app.press(rtonHexByte(0));
  await app.keyboard.press("5");
  await app.keyboard.press("1");
  await app.press(rtonHexByte(0));
  await app.waitFor("text:0x51");
  await app.press("id:rton-history-undo");
  await app.waitFor("text:0x52");
  await app.press("id:rton-history-redo");
  await app.waitFor("text:0x51");
});

test("jumps from an RTON Inspector match to native binary bytes", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"nested":{"leaf":true}}');
  await selectRtonMode(app, "RTON");
  await app.waitFor("id:rton-hex-grid");
  await app.press("id:rton-toggle-outline");
  await app.press("id:rton-inspector-index-tab");
  await app.waitFor("id:rton-index-rows");
  await app.type("id:rton-index-search", "leaf");
  await app.waitFor("id:rton-index-match");
  await app.press("id:rton-index-match");
  // Standard RTON places the nested `true` tag at byte 0x17 in this fixture.
  await app.waitFor("text:/^(Offset|偏移量) 00000017$/");
  await app.waitFor("text:/^(Value|值) 0x01$/");
  expect(app.shows("id:rton-inspector-sheet")).toBe(true);
  // Moving backward from the focused match reaches the preceding Clear button.
  await app.keyboard.press("shift+tab");
  await app.keyboard.press("enter");
  await app.waitFor("id:rton-index-match", { state: "gone" });
  expect(app.value("id:rton-index-search")).toBe("");
  await app.press("id:rton-close-index");
  await app.waitFor("id:rton-inspector-sheet", { state: "gone" });
  const byte = rtonHexByte(0x17);
  await app.press(byte);
  await app.keyboard.press("0");
  await app.keyboard.press("0");
  await app.press(byte);
  await app.waitFor("text:/^(Offset|偏移量) 00000017$/");
  await app.waitFor("text:/^(Value|值) 0x00$/");
});

test("keeps native RTON mode clear with the encrypted output option", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  const document = { value: "visible-in-both-modes" };
  const editor = await openRtonFixture(app, "json", JSON.stringify(document));
  const enableExportOption = async (name: "encrypted" | "indexed") => {
    const trigger = "id:rton-export-menu";
    const panel = "id:rton-export-options";
    const option = "id:rton-download-" + name;
    await app.waitUntil(() => app.enabled(trigger));
    await openToolMenu(app, trigger, panel);
    await app.waitFor(option);
    // The switch can appear in the layout before AppKit routes pointer
    // events to the popover. Its hover fill confirms the row has the pointer.
    await app.hover(option);
    await app.waitUntil(() => app.enabled(option) && app.viewStyle(option)?.backgroundColor != null);
    expect(app.accessibility(option)?.checked).toBe("false");
    await app.press(option);
    await app.waitUntil(() => app.accessibility(option)?.checked === "true");
    await app.keyboard.press("escape");
    await app.waitFor(panel, { state: "gone" });
  };

  await enableExportOption("encrypted");
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(7));
  await app.press(rtonHexByte(0));
  await app.waitFor("text:0x52");
  await enableExportOption("indexed");
  // Indexed re-encodes in the background. Byte 6 changes from 00 to 01
  // when the grid has received the new header (version 0x00010001).
  await app.waitFor("label:/^00000006: 01$/");
  await app.press(rtonHexByte(6));
  await app.waitFor("text:0x01");
  await selectRtonMode(app, "JSON");
  await app.waitFor(editor);
  expect(JSON.parse(app.value(editor) ?? "null")).toEqual(document);
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(0));
  await app.press(rtonHexByte(0));
  await app.waitFor("text:0x52");
});

test("protects a dirty document removed from the native RTON file list", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"value":"kept-until-confirmed"}');
  await app.press("id:rton-toggle-files");
  await app.waitFor("id:rton-file-row");
  await app.press("id:rton-file-select");
  await app.waitFor("id:rton-files-export-json");
  await app.press("id:rton-file-remove");
  await app.waitFor("id:rton-files-remove-confirm");
  await app.keyboard.press("escape");
  await app.waitFor("id:rton-files-remove-confirm", { state: "gone" });
  await app.waitFor("id:rton-file-row");
  await app.type("id:rton-file-search", "untitled");
  await app.keyboard.press("escape");
  await app.waitFor("id:rton-file-dock", { state: "gone" });
  await app.waitFor("id:rton-code-editor-1");
  await app.press("id:rton-toggle-files");
  await app.waitFor("id:rton-file-row");
  await app.press("id:rton-file-remove");
  await app.press("id:rton-files-remove-discard");
  await app.waitFor("id:rton-file-row", { state: "gone" });
  await app.waitFor("id:rton-code-editor-1", { state: "gone" });
});

test("RTON validation reports China UID slot limits without changing the document", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1280, 860);
  const text = '{"ref":"RTID(1.4294967296.00000003@Book)"}';
  const editor = await openRtonFixture(app, "json", text);
  await app.press("id:rton-quick-check");
  await app.waitFor("text:/.*slot.*4294967296.*/");
  expect(app.value(editor)).toBe(text);
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(0));
  await selectRtonMode(app, "JSON");
  await app.waitFor(editor);
  await app.waitUntil(() => app.value(editor).includes("RTID(1.4294967296.00000003@Book)"));
});
