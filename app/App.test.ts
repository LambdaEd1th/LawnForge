import { expect, open, test } from "nsh/test";
import { resolve } from "path";
import { platform } from "process";
import { pathToFileURL } from "url";
import { createRtonDocument, launchEditor, openEditorMenu, openRtonFixture } from "./test-utils/editors";

async function createPamTab(app, id = 1) {
  await app.press("id:pam-new");
  await app.waitFor("id:pam-tab-" + id);
}

async function openToolMenu(app, trigger: string, content: string) {
  await openEditorMenu(app, trigger, content, true);
}

const playbackSettings = "id:pam-playback-settings";
const fps = "id:pam-playback-fps";

async function openPamPlayback(app) {
  await openToolMenu(app, playbackSettings, "id:pam-playback-options");
  await app.waitUntil(() => app.shows(fps) && app.enabled(fps) && Number(app.value(fps)) > 0);
}

async function editPamFps(app, value: string) {
  // Give the AppKit panel keyboard focus after using a switch or picker.
  await app.press(fps);
  await app.clear(fps);
  await app.waitUntil(() => app.value(fps) === "");
  await app.type(fps, value);
  await app.waitUntil(() => app.value(fps) === value);
  await app.submit(fps);
  await app.waitUntil(() => app.value(fps) === value);
}

async function selectRtonMode(app, title: "RTON" | "JSON" | "YAML" | "TOML") {
  const segment = "id:rton-view-" + title.toLowerCase();
  await app.waitFor(segment);
  await app.press(segment);
}

function rtonHexByte(offset: number) {
  const address = offset.toString(16).toUpperCase().padStart(8, "0");
  return `label:/^${address}: [0-9A-F]{2}$/`;
}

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

test("edits Particle and REANIM documents on the native desktop", async () => {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(1440, 960);
  await app.press("Particle Editor");
  await app.press("id:particle-new");
  await app.waitFor("id:particle-emitters");
  await app.press("添加空发射器");
  await app.waitFor("Emitter 2");
  await app.press("删除当前发射器");
  expect(app.texts()).not.toContain("Emitter 2");
  await app.press("关闭 untitled.particle.xml");
  await app.waitFor("id:particle-discard");
  await app.press("取消");
  await app.waitFor("id:particle-source");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("REANIM Editor");
  await app.press("id:reanim-new");
  await app.waitFor("id:reanim-inspector");
  await app.press("id:reanim-add-frame");
  await app.waitFor("text:2 / 2");
  await app.waitFor("text:#1");
  await app.type("X", "-12.5");
  await app.waitFor("text:x -12.5");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("Particle Editor");
  await app.waitFor("id:particle-emitters");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("REANIM Editor");
  await app.waitFor("text:x -12.5");
  await app.press("id:reanim-remove-frame");
  await app.waitFor("text:1 / 1");
  await app.waitFor("text:#0");
});

test("edits a NEWTON manifest on the native desktop", async () => {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(1440, 960);
  await app.press("NEWTON Manifest");
  await app.press("id:newton-new");
  await app.waitFor("RESOURCES.NEWTON");
  await app.press("简单组");
  await app.waitFor("id:newton-add-record");
  await app.press("id:newton-add-record");
  await app.waitFor("NEW_RESOURCE_1");
  await app.type("路径", "assets/plant.txt");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("PAK Archive");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("NEWTON Manifest");
  await app.waitFor("NEW_RESOURCE_1");
  expect(app.texts()).toContain("assets/plant.txt");
  await app.press("关闭 RESOURCES.NEWTON");
  await app.waitFor("id:newton-discard");
  await app.press("取消");
  expect(app.texts()).toContain("assets/plant.txt");
});

test("mounts the WEM and BNK workspaces in the desktop shell", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("WEM Audio");
  await app.waitFor("id:wem-open");
  expect(app.texts()).toContain("打开音频，立即播放或转换");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("BNK Archive");
  await app.waitFor("id:bnk-open");
  expect(app.texts()).toContain("打开 Wwise BNK");
  expect(app.shows("id:tool-drawer-handle")).toBe(false);
  expect(app.shows("id:workspace-commands")).toBe(false);
});

test("mounts the PAK workspace and creates a DZip archive", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("PAK Archive");
  await app.waitFor("id:pak-workspace");
  expect(app.texts()).toContain("打开 PopCap PAK");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("DZip Archive");
  await app.press("id:archive-new");
  await app.waitFor("archive.dz");
  await app.waitFor("id:archive-list-blank");
  await app.waitFor("此目录为空");
  await app.press("id:archive-quick-properties");
  await app.waitFor("id:archive-settings-panel");
  expect(app.texts()).toContain("分卷数量");
  await app.press("DZ Common Buffer");
  await app.press("应用");
  await app.press("关闭 archive.dz");
  await app.waitFor("尚未保存");
  await app.press("取消");
  await app.waitFor("archive.dz");
});

test("keeps a DZip settings draft while resizing and switching the native panels", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("id:lawnforge-nav-dzip");
  await app.press("id:archive-new");
  await app.waitFor("id:archive-directories");
  await app.press("id:archive-quick-properties");
  const settings = "id:archive-settings-panel";
  const folders = "id:archive-directories";
  const width = (id: string) => app.layout(id)?.width ?? 0;
  await app.waitUntil(() => width(settings) > 0 && width(folders) > 0);
  const left = width(folders), right = width(settings);
  await app.drag("id:archive-folders-splitter", { x: 42, y: 0 });
  await app.waitUntil(() => width(folders) > left + 20);
  expect(width(settings)).toBe(right);
  await app.drag("id:archive-inspector-splitter", { x: -42, y: 0 });
  await app.waitUntil(() => width(settings) > right + 20);
  const resized = width(settings);
  const name = "归档文件名";
  const saved = app.value(name);
  await app.type(name, "draft");
  await app.waitUntil(() => app.value(name) !== saved);
  const draft = app.value(name);
  await app.press("id:archive-toggle-details");
  await app.waitFor("id:archive-inspector");
  await app.press("id:archive-quick-properties");
  await app.waitFor(settings);
  expect(width(settings)).toBe(resized);
  expect(app.value(name)).toBe(draft);
  await app.press("id:archive-settings-cancel");
  await app.waitFor(settings, { state: "gone" });
  await app.press("id:archive-quick-properties");
  await app.waitFor(settings);
  expect(app.value(name)).toBe(saved);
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

test("opens both RSBP workflow dialogs", async () => {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(1440, 960);
  await app.press("RSB Patch");
  await app.waitFor("id:rsb-patch-workspace");
  await app.press("创建补丁");
  await app.waitFor("id:rsb-patch-workflow");
  expect(app.texts()).toContain("原始归档");
  expect(app.texts()).toContain("目标归档");
  await app.press("Raw");
  await app.press("取消");
  await app.press("应用补丁");
  await app.waitFor("id:rsb-patch-workflow");
  expect(app.texts()).toContain("补丁文件");
  await app.press("取消");
});

test("opens the Crypt-Data workspace in the LawnForge shell", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  expect(app.texts()).toContain("LawnForge");
  await app.press("Crypt-Data");
  expect(app.texts()).toContain("加密或解密 PopCap Crypt-Data");
  expect(app.texts()).toContain("选择文件");
  await app.press("id:lawnforge-home");
  await app.waitFor("PAM Editor");
  await app.setViewport(390, 844);
  await app.press("id:lawnforge-nav-toggle");
  await app.press("Crypt-Data");
  expect(app.texts()).toContain("选择文件");
});

test("mounts the PAM WGPU stage and edits frames", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
  expect(app.texts()).toContain("1/1");
  await app.press("id:pam-insert-frame");
  expect(app.texts()).toContain("2/2");
  await app.press("id:pam-undo");
  expect(app.texts()).toContain("1/1");
  await app.press("id:pam-redo");
  expect(app.texts()).toContain("1/2");
  await app.press("id:pam-stage-zoom-in");
  expect(app.texts()).toContain("125%");
  await app.press("id:pam-stage-fit");
  expect(app.texts()).toContain("100%");
  await app.press("id:lawnforge-home");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("id:lawnforge-nav-pam");
  expect(app.texts()).toContain("1/2");
  await app.waitFor("id:lawnforge-sidebar", { state: "gone" });
  await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
  await openPamPlayback(app);
  await app.waitFor("id:pam-speed-select");
  await app.press("id:pam-speed-select");
  await app.waitFor("label:2x");
  await app.press("label:2x");
  await app.waitFor("label:1x", { state: "gone" });
  await app.waitUntil(() => app.value(fps) === "60");
  await app.press(playbackSettings);
  await app.waitFor("id:pam-playback-options", { state: "gone" });

  // Play at a deliberately observable cadence on the mounted WGPU stage.
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:2/3");
  await openPamPlayback(app);
  await app.waitUntil(() => app.value(fps) === "60");
  await editPamFps(app, "4");
  await app.press(playbackSettings);
  await app.waitFor("id:pam-playback-options", { state: "gone" });
  await app.press("id:pam-previous-frame");
  await app.waitFor("text:1/3");
  await app.press("id:pam-play");
  await app.waitFor("text:2/3");
  await app.waitFor("text:3/3");
  await app.press("id:pam-play");
  const frame = () => app.texts().find(text => /^[123]\/3$/.test(text));
  const paused = frame();
  expect(["1/3", "2/3", "3/3"]).toContain(paused);
  for (const elapsed of [300, 350]) {
    await app.wait(elapsed);
    expect(frame()).toBe(paused);
  }
});

test("keeps PAM frame editing available in a short window", async () => {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
  await app.setViewport(320, 568);
  await app.waitFor("id:pam-show-timeline");
  await app.waitUntil(() => app.layout("id:pam-stage")?.height >= 160);
  await app.press("id:pam-show-timeline");
  await app.waitFor("id:pam-floating-timeline");
  await app.press("id:pam-duplicate-frame");
  await app.waitFor("text:2/2");
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-floating-timeline", { state: "gone" });
  await app.press("id:pam-undo");
  await app.waitFor("text:1/1");
  await app.setViewport(1440, 960);
  await app.waitFor("id:pam-timeline");
  await app.waitFor("id:pam-show-timeline", { state: "gone" });
});

test("edits PAM sprite and advanced frame properties on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.press("id:pam-add-sprite");
  expect(app.value("id:pam-sprite-name")).toBe("sprite_0");
  await app.clear("id:pam-sprite-name");
  await app.type("id:pam-sprite-name", "native-sprite");
  await app.keyboard.press("tab"); // Leaving the field commits exactly once.
  expect(app.value("id:pam-sprite-name")).toBe("native-sprite");
  await app.press("id:pam-undo");
  expect(app.value("id:pam-sprite-name")).toBe("sprite_0");
  await app.press("id:pam-redo");
  expect(app.value("id:pam-sprite-name")).toBe("native-sprite");

  await app.press("id:pam-frame-source-toggle");
  const source = "id:pam-frame-source-input";
  await app.waitFor(source);
  await app.clear(source);
  await app.type(source, '{"label":"native-advanced","stop":true,"command":[["event","pea"]]}');
  await app.press("id:pam-apply-frame-source");
  await app.waitUntil(() => app.value("id:pam-frame-label") === "native-advanced");
  await app.press("id:pam-insert-frame");
  await app.waitUntil(() => {
    const frame = app.value(source);
    return frame?.includes('"label": null') && !frame.includes("native-advanced");
  });
  await app.press("id:pam-undo");
  await app.waitUntil(() => app.value(source)?.includes("native-advanced"));
  await app.press("id:pam-undo");
  await app.waitUntil(() => app.value("id:pam-frame-label") === "");
});

test("reorders PAM tabs with live documents on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:2/2");
  await createPamTab(app, 2);
  await createPamTab(app, 3);
  await app.press("id:pam-insert-frame");
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:3/3");

  const first = "id:pam-tab-1";
  const second = "id:pam-tab-2";
  const third = "id:pam-tab-3";
  const source = app.layout(first);
  const target = app.layout(third);
  if (!source || !target) throw new Error("PAM document tabs are not laid out");
  await app.drag(first, { x: target.x + target.width * 0.9 - source.x - source.width / 2, y: 0 });
  await app.waitUntil(() => {
    const a = app.layout(first);
    const b = app.layout(second);
    const c = app.layout(third);
    return !!a && !!b && !!c && b.x < c.x && c.x < a.x;
  });
  expect(app.shows("text:3/3")).toBe(true);
  await app.press(first);
  await app.waitFor("text:2/2");
  await app.press("id:pam-undo");
  await app.waitFor("text:1/1");
  await app.press(third);
  await app.waitFor("text:3/3");
});

test("adds, transforms and removes a PAM instance on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.press("id:pam-add-sprite");
  if (app.shows("id:pam-choose-clip")) await app.press("id:pam-choose-clip");
  await app.waitFor("id:pam-scene-main");
  await app.press("id:pam-scene-main");
  await app.press("id:pam-instance-add-disclosure");
  await app.press("id:pam-add-instance");
  const translation = "id:pam-instance-transform-x";
  await app.waitFor(translation);
  await app.clear(translation);
  await app.type(translation, "42.5");
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.value(translation) === "42.5");
  await app.press("id:pam-remove-instance");
  await app.waitFor(translation, { state: "gone" });
  await app.press("id:pam-undo");
  await app.waitUntil(() => app.value(translation) === "42.5");
  await app.press("id:pam-undo");
  await app.waitUntil(() => app.value(translation) === "0");
});

test("keeps PAM export dimensions and presets separate from native document edits", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  const width = "id:pam-render-width";
  const height = "id:pam-render-height";
  await openToolMenu(app, "id:pam-render-menu", width);
  await app.press("id:pam-render-scale");
  await app.waitFor("label:2x");
  await app.press("label:2x");
  await app.waitFor("label:1x", { state: "gone" });
  await app.waitUntil(() => app.value(width) === "1280" && app.value(height) === "960");
  await app.clear(width);
  await app.waitUntil(() => app.value(width) === "");
  await app.type(width, "700");
  await app.waitUntil(() => app.value(width) === "700");
  await app.keyboard.press("tab");
  await app.waitFor("text:700 x 960");
  expect(app.value(width)).toBe("700");
  expect(app.value(height)).toBe("960");
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-render-options", { state: "gone" });
  await createPamTab(app, 2);
  await openToolMenu(app, "id:pam-render-menu", width);
  expect(app.value(width)).toBe("640");
  expect(app.value(height)).toBe("480");
});

test("clears PAM tabs only after confirming unsaved work on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  const openFileMenu = () => openToolMenu(app, "id:pam-file-menu", "id:pam-clear-tabs");
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:2/2");
  await createPamTab(app, 2);
  await openFileMenu();
  await app.press("id:pam-clear-tabs");
  await app.waitFor("id:pam-close-confirmation");
  await app.press("id:pam-close-cancel");
  await app.waitFor("id:pam-close-confirmation", { state: "gone" });
  await app.press("id:pam-tab-1");
  await app.waitFor("text:2/2");
  await openFileMenu();
  await app.press("id:pam-clear-tabs");
  await app.waitFor("id:pam-close-discard");
  await app.press("id:pam-close-discard");
  await app.waitFor("id:pam-tab-1", { state: "gone" });
  expect(app.shows("id:pam-tab-2")).toBe(false);
  expect(app.shows("id:pam-stage-heading")).toBe(false);
  await app.waitFor("id:pam-start-open");
  expect(app.shows("id:pam-file-menu")).toBe(false);
  await createPamTab(app, 3);
  await app.waitFor("text:1/1");
  await app.setViewport(390, 844);
  await app.waitUntil(() => {
    const strip = app.layout("id:pam-tab-strip");
    const menu = app.layout("id:pam-file-menu");
    return !!strip && !!menu && strip.x + strip.width <= 390
      && menu.x >= strip.x && menu.x + menu.width <= strip.x + strip.width;
  });
  await openFileMenu();
  await app.press("id:pam-clear-tabs");
  await app.waitFor("id:pam-close-cancel");
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-close-confirmation", { state: "gone" });
  await app.waitFor("id:pam-file-menu");
  await app.keyboard.press("enter"); // Cancel restores focus to the file menu.
  await app.waitFor("id:pam-clear-tabs");
  await app.press("id:pam-clear-tabs");
  await app.waitFor("id:pam-close-discard");
  await app.press("id:pam-close-discard");
  await app.waitFor("id:pam-tab-3", { state: "gone" });
});

test("switches PAM resource panels and activates the main timeline on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.waitFor("id:pam-quick-images");
  await app.press("id:pam-quick-images");
  await app.waitFor("id:pam-images-dock");
  expect(app.shows("id:pam-resource-backdrop")).toBe(false);
  expect(app.shows("id:pam-scenes")).toBe(false);
  expect(app.shows("id:pam-stage")).toBe(true);
  expect(app.shows("id:pam-image-row-0")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-images-dock", { state: "gone" });
  await app.keyboard.press("enter"); // Returns to the Images opener.
  await app.waitFor("id:pam-images-dock");
  await app.press("id:pam-images-close");
  await app.waitFor("id:pam-images-dock", { state: "gone" });
  await app.press("id:pam-insert-frame");
  await app.press("id:pam-add-sprite");
  await app.press("id:pam-quick-sprites");
  await app.waitFor("id:pam-sprite-row-0");
  expect(app.shows("id:pam-image-row-0")).toBe(false);
  await app.type("id:pam-sprites-regex", "^MAIN");
  await app.waitFor("id:pam-sprite-row-0", { state: "gone" });
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-sprites-dock", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:pam-sprites-dock");
  await app.press("id:pam-sprite-activate-main");
  await app.waitFor("text:1/2");
  expect(app.shows("id:pam-sprites-dock")).toBe(true);
  await app.press("id:pam-sprites-close");
  await app.press("id:pam-quick-sprites");
  expect(app.value("id:pam-sprites-regex")).toBe("^MAIN");
});

test("resizes the PAM boundary with the native pointer and undoes it in one step", async () => {
  const app = await open(".", { locale: "en-US" });
  const stage = "id:pam-stage-input";
  const undo = "id:pam-undo";
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  await app.waitFor("id:pam-gpu-ready");
  await app.waitFor("text:640 x 480");
  // The pinned driver's drag starts at the locator center. A shallow
  // canvas puts its north handle within range without guessing DPI/layout.
  const height = app.shows("label:Height") ? "label:Height" : "label:高度";
  await app.clear(height);
  await app.type(height, "2");
  await app.keyboard.press("enter");
  await app.waitFor("text:640 x 2");
  await app.press("id:pam-stage-fit");
  await app.drag(stage, { x: 0, y: -24 });
  await app.waitUntil(() => app.texts().some(text => {
    const dimensions = /^(\d+) x (\d+)$/.exec(text);
    return dimensions && Number(dimensions[1]) === 640 && Number(dimensions[2]) > 5;
  }));
  expect(app.enabled(undo)).toBe(true);
  await app.press(undo);
  await app.waitFor("text:640 x 2");
  await app.press(undo);
  await app.waitFor("text:640 x 480");
  expect(app.enabled(undo)).toBe(false);

  await app.setViewport(620, 844);
  await app.waitFor("id:pam-export-dimensions", { state: "gone" });
  await app.press("id:pam-render-menu");
  await app.waitFor("id:pam-render-width");
});

test("remembers the PAM playback speed across native app instances", async () => {
  const launchPam = async () => {
    const app = await open(".", { locale: "en-US" });
    await app.setViewport(1440, 960);
    await launchEditor(app, "pam");
    await createPamTab(app);
    await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
    await openPamPlayback(app);
    return app;
  };
  const keep = "id:pam-keep-speed-toggle";
  const app = await launchPam();
  expect(app.accessibility(keep)?.checked).toBe("false");
  await app.press(keep);
  await app.waitUntil(() => app.accessibility(keep)?.checked === "true");
  await editPamFps(app, "8");

  // End the first AppKit session, including its popover, before the next
  // instance takes keyboard focus and reads the saved preferences.
  await app.press(playbackSettings);
  await app.waitFor(fps, { state: "gone" });
  app.dispose();
  const reopened = await launchPam();
  expect(reopened.accessibility(keep)?.checked).toBe("true");
  expect(reopened.value(fps)).toBe("8");
  await reopened.press(keep);
  await reopened.waitUntil(() => reopened.accessibility(keep)?.checked === "false");
});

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
  const enableExportOption = async (name: "encrypted" | "compact") => {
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
  await enableExportOption("compact");
  // Compact re-encodes in the background. Byte 6 changes from 00 to 01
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

test("opens the NSH RSB workspace at desktop and mobile widths", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("RSB Archive");
  await app.waitFor("id:rsb-workspace");
  await app.waitFor("id:rsb-open");
  expect(app.texts()).toContain("打开 RSB 归档");
  await app.setViewport(390, 844);
  await app.waitFor("id:rsb-open");
  expect(app.shows("id:rsb-new-tab")).toBe(false);
  expect(app.texts()).toContain("打开 RSB 归档");
});

test("keeps RSB physical selection shortcuts in the list after a pointer press", async () => {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(1440, 960);
  await app.press("RSB Archive");
  await app.waitFor("id:rsb-open");
  const sample = pathToFileURL(resolve("../scripts/ui-tests/fixtures/rsb-sort.rsb"));
  await app.dropFiles("id:rsb-workspace", [sample.href]);
  await app.waitFor("id:rsb-file-check");

  await app.press("label:/^选择 Data_Common$/");
  await app.waitFor("text:已选 1 项");
  await app.keyboard.press("mod+a");
  await app.waitFor("text:已选 3 项");
  await app.waitFor("id:archive-multi-inspector");
  await app.press("id:archive-delete-selected");
  await app.waitFor("id:rsb-delete-selected-dialog");
  await app.press("取消");
  await app.waitFor("id:rsb-delete-selected-dialog", { state: "gone" });
  expect(app.shows("id:rsb-unsaved")).toBe(false);

  await app.press("label:/^选择 Data_Common$/");
  await app.waitFor("text:已选 2 项");
  await app.keyboard.press("escape");
  await app.waitFor("id:archive-selection-count", { state: "gone" });
});

test("opens the SMF and Compiled Text workspaces in the desktop shell", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("SMF Container");
  await app.waitFor("id:smf-open");
  expect(app.texts()).toContain("压缩或解开 PopCap SMF");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("Compiled Text");
  await app.press("id:compiled-blank");
  await app.waitFor("id:compiled-editor-1");
  await app.type("文本内容", "编译测试");
  await app.waitFor("text:编译测试");
  await app.press("关闭 untitled-1.txt");
  await app.waitFor("放弃并关闭");
  await app.press("取消");
  expect(app.texts()).toContain("编译测试");
});
