import { expect, open, test } from "nsh/test";
import { createRtonDocument, launchEditor, openEditorMenu } from "./test-utils/editors";

test("restores the resized desktop window on the next launch", async () => {
  const first = await open(".", { platform: "macos", width: 1100, height: 760 });
  const initial = await first.storage();
  await first.setViewport(940, 680);
  await first.waitUntil(() => {
    const shell = first.layout("id:lawnforge-shell");
    return shell?.width === 940 && shell.height === 680;
  });

  const storage = await first.storage();
  expect(storage).not.toEqual(initial);
  const next = await open(".", { platform: "macos", storage });
  await next.waitFor("id:lawnforge-shell");
  const restored = next.layout("id:lawnforge-shell");
  expect(restored.width).toBe(940);
  expect(restored.height).toBe(680);
});

test("lays out the home sunflower at its display size on the native desktop", async () => {
  const app = await open(".");
  for (const [width, height, hero] of [
    [1440, 960, 1108 * 0.67 - 16], [1100, 960, 1060 * 0.67 - 16],
    [900, 960, 860], [390, 844, 366],
  ]) {
    const scale = Math.min(1.08, hero * (hero < 520 ? 0.54 : 0.49) / 360);
    const side = 490 * scale;
    await app.setViewport(width, height);
    await app.waitUntil(() => {
      const image = app.layout("id:lawnforge-home-sunflower");
      const stage = app.layout("id:lawnforge-home-preview-stage");
      if (!image || !stage) return false;
      const near = (a, b) => Math.abs(a - b) <= 1;
      return near(stage.width, 148 * scale) && near(stage.height, 192 * scale)
        && near(image.width, side) && near(image.height, side)
        && near(image.x + image.width / 2, stage.x + stage.width / 2)
        && near(image.y + image.height / 2, stage.y + stage.height / 2);
    });
  }
});

test("keeps Quick Access aligned when reversing the desktop drawer", async () => {
  const app = await open(".", { platform: "macos", width: 1440, height: 900, clock: {} });
  const customize = "id:lawnforge-customize";
  const toggle = "id:lawnforge-nav-toggle";
  await app.waitFor(customize);
  app.clock!.pause();
  const position = () => {
    const { x, width } = app.layout("id:lawnforge-content");
    const button = app.layout(customize);
    // The board is centered up to 1312px wide, with a 16px card inset.
    const right = x + (width + Math.min(width - 40, 1312)) / 2 - 16;
    expect(Math.abs(button.x + button.width - right)).toBeLessThan(1);
    expect(x + width).toBe(1440 - 12);
    return x;
  };
  expect(position()).toBe(280);
  await app.press(toggle);
  await app.clock!.runFor(52);
  const closing = position();
  expect(closing).toBeLessThan(280);
  await app.clock!.runFor(72);
  const turning = position();
  expect(turning > 12 && turning < closing).toBe(true);

  await app.press(toggle);
  await app.clock!.runFor(52);
  const opening = position();
  expect(opening > turning && opening < 280).toBe(true);
  await app.clock!.runFor(430);
  expect(position()).toBe(280);
  expect(app.shows("id:lawnforge-sidebar")).toBe(true);
  await app.press(toggle);
  await app.clock!.runFor(460);
  expect(position()).toBe(12);
});

test("selects Traditional Chinese for a Hong Kong system locale", async () => {
  const app = await open(".", { locale: "zh-HK", localeSettings: { languages: ["zh-HK"] } });
  await app.press("id:lawnforge-settings-open");
  await app.waitFor("id:lawnforge-settings-language");
  await app.waitFor("介面語言");
  expect(app.texts()).toContain("繁體中文");
  expect(app.texts()).toContain("檢查更新");
});

test("opens the About and settings pages on the native desktop", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("id:lawnforge-nav-about");
  await app.waitFor("id:lawnforge-about");
  expect(app.texts()).toContain("Native Shell 0.11.0");
  await app.press("id:lawnforge-settings-open");
  await app.waitFor("id:lawnforge-settings-language");
  await app.waitFor("id:lawnforge-settings-update");
  expect(app.shows("id:lawnforge-settings-tabs")).toBe(true);
  expect(app.shows("id:lawnforge-settings-appearance")).toBe(true);
  expect(app.shows("id:lawnforge-settings-preview")).toBe(false);
  expect(app.shows("id:lawnforge-settings-shortcuts")).toBe(false);
  const tabs = app.layout("id:lawnforge-settings-tabs");
  const info = app.layout("id:lawnforge-settings-info");
  expect(info.x).toBe(tabs.x);
  expect(info.width).toBe(tabs.width);
  await app.press("id:lawnforge-settings-logs");
  await app.waitFor("id:lawnforge-log-viewer");
  await app.setViewport(390, 844);
  await app.press("id:lawnforge-settings-general");
  await app.waitFor("id:lawnforge-settings-language");
  expect(app.shows("id:lawnforge-appearance-light")).toBe(true);
  expect(app.shows("id:lawnforge-settings-shortcuts")).toBe(false);
  expect(app.shows("id:lawnforge-settings-info")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:lawnforge-settings", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:lawnforge-settings");
  await app.press("id:lawnforge-settings-close");
  await app.waitFor("id:lawnforge-settings", { state: "gone" });
});

test("keeps tablet workspaces edge to edge under the floating navigation", async () => {
  const app = await open(".");
  const fillsViewport = width => {
    const content = app.layout("id:lawnforge-content");
    const bar = app.layout("id:lawnforge-topbar");
    return content && bar && Math.abs(content.x) < 1 && Math.abs(content.width - width) < 1
      && Math.abs(bar.x - 12) < 1 && Math.abs(bar.width - (width - 24)) < 1;
  };
  await app.setViewport(850, 960);
  await app.waitUntil(() => fillsViewport(850));
  await app.press("id:lawnforge-nav-toggle");
  await app.waitFor("id:lawnforge-nav-rsb-patch");
  await app.waitUntil(() => fillsViewport(850));
  await app.press("id:lawnforge-nav-rsb-patch");
  const launchInset = 8;
  for (const width of [721, 1024, 1200, 720]) {
    await app.setViewport(width, 960);
    await app.waitUntil(() => {
      const board = app.layout("id:rsb-patch-board");
      return fillsViewport(width) && board && Math.abs(board.x - launchInset) < 1
        && Math.abs(board.width - (width - 2 * launchInset)) < 1;
    });
    expect(app.shows("id:rsb-patch-status")).toBe(false);
  }
});

test("keeps file actions visible and dismisses the file menu across window sizes", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "json");
  await app.waitFor("id:rton-code-editor-1");
  for (const width of [1440, 390, 850]) {
    await app.setViewport(width, 844);
    await app.waitFor("id:rton-new-menu");
    expect(app.shows("id:tool-drawer-handle")).toBe(false);
    expect(app.shows("id:tool-drawer-panel")).toBe(false);
    await app.waitUntil(() => {
      const save = app.layout("id:rton-quick-save");
      const strip = app.layout("id:rton-tab-strip");
      return !!strip && !!save && save.x >= strip.x
        && save.x + save.width <= Math.min(width, strip.x + strip.width) + 1;
    });
    await openEditorMenu(app, "id:rton-new-menu", "id:rton-folder-menu");
    await app.keyboard.press("escape");
    await app.waitFor("id:rton-folder-menu", { state: "gone" });
    await app.waitUntil(() => app.accessibility("id:rton-new-menu")?.expanded === false);
    await app.waitFor("id:rton-toggle-files");
  }

  // A click inside the test window must still dismiss the menu and reach
  // the file list button even when clicks in other apps are ignored.
  await openEditorMenu(app, "id:rton-new-menu", "id:rton-folder-menu");
  await app.press("id:rton-toggle-files");
  await app.waitFor("id:rton-folder-menu", { state: "gone" });
  await app.waitFor("id:rton-file-sheet");
  expect(app.accessibility("id:rton-new-menu")?.expanded).toBe(false);
});
