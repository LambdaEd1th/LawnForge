import { expect, open, test } from "nsh/test";
import { platform } from "process";

async function createRtonDocument(app, format: "json" | "yaml") {
  const option = "id:rton-new-" + format;
  await app.press("id:rton-new-menu");
  await app.waitFor(option);
  await app.press(option);
}

async function selectRtonMode(app, title: "RTON" | "JSON" | "YAML" | "TOML") {
  const panel = "id:tool-drawer-panel";
  const wasOpen = app.shows(panel);
  if (!wasOpen) await app.press("id:tool-drawer-handle");
  await app.waitFor(panel);
  await app.press("id:rton-mode-select");
  await app.waitFor("id:rton-mode-option-pill");
  // The RTON Export button shares the "RTON" label with a Select option.
  // Choose via the focused list, not by searching the whole drawer for text.
  await app.keyboard.press("home");
  for (let i = 0; i < ["RTON", "JSON", "YAML", "TOML"].indexOf(title); i++) {
    await app.keyboard.press("down");
  }
  await app.keyboard.press("enter");
  if (!wasOpen) {
    await app.press("id:tool-drawer-close");
    await app.waitFor(panel, { state: "gone" });
  }
}

function rtonHexByte(offset: number) {
  const address = offset.toString(16).toUpperCase().padStart(8, "0");
  return `label:/^${address}: [0-9A-F]{2}$/`;
}

test("lays out the home sunflower at its display size on the native desktop", async () => {
  const app = await open(".");
  for (const [width, height, side] of [[1440, 960, 403.2], [1100, 960, 362.88], [900, 960, 403.2], [390, 844, 334.656]]) {
    await app.setViewport(width, height);
    await app.waitUntil(() => {
      const image = app.layout("id:lawnforge-home-sunflower");
      const stage = app.layout("id:lawnforge-home-preview-stage");
      if (!image || !stage) return false;
      const near = (a, b) => Math.abs(a - b) <= 1;
      return near(image.width, side) && near(image.height, side)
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
  await app.press("id:lawnforge-settings-logs");
  await app.waitFor("id:lawnforge-log-viewer");
  await app.setViewport(390, 844);
  await app.press("id:lawnforge-settings-general");
  await app.waitFor("id:lawnforge-settings-language");
  expect(app.shows("id:lawnforge-appearance-light")).toBe(true);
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
  for (const width of [721, 1024, 1200, 720]) {
    await app.setViewport(width, 960);
    await app.waitUntil(() => {
      const board = app.layout("id:rsb-patch-board");
      return fillsViewport(width) && board && Math.abs(board.x - 2) < 1
        && Math.abs(board.width - (width - 4)) < 1;
    });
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
  await app.waitFor("text:Frame 1");
  await app.type("X", "-12.5");
  await app.waitFor("text:x -12.5");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("Particle Editor");
  await app.waitFor("id:particle-emitters");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("REANIM Editor");
  await app.waitFor("text:x -12.5");
  await app.press("id:reanim-remove-frame");
  await app.waitFor("text:Frame 0");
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
  await app.press("id:tool-drawer-handle");
  await app.waitFor("id:tool-drawer-panel");
  expect(app.texts()).toContain("校验当前 BNK");
  expect(app.texts()).toContain("重建并另存当前 BNK");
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
  await app.press("归档设置");
  await app.waitFor("id:archive-edit-dialog");
  expect(app.texts()).toContain("分卷数量");
  await app.press("DZ Common Buffer");
  await app.press("应用");
  await app.press("关闭 archive.dz");
  await app.waitFor("尚未保存");
  await app.press("取消");
  await app.waitFor("archive.dz");
});

test("docks the native tool drawer and restores keyboard focus at narrow widths", async () => {
  const app = await open(".", { locale: "en-US" });
  const handle = "id:tool-drawer-handle";
  const panel = "id:tool-drawer-panel";
  const close = "id:tool-drawer-close";
  await app.setViewport(1440, 960);
  await app.press("PAK Archive");
  await app.waitFor("id:pak-workspace");
  await app.waitUntil(() => {
    const handleBox = app.layout(handle);
    const glyph = app.layout("id:tool-drawer-handle-icon");
    const caption = app.layout("id:tool-drawer-handle-label");
    const chevron = app.layout("id:tool-drawer-handle-chevron");
    if (!handleBox || !glyph || !caption || !chevron) return false;
    const near = (actual: number, expected: number) => Math.abs(actual - expected) <= 1;
    return near(handleBox.width, 44) && near(handleBox.height, 120)
      && near(glyph.height, 15) && near(chevron.height, 13)
      && near(caption.y - glyph.y - glyph.height, 7)
      && near(chevron.y - caption.y - caption.height, 7)
      && near(glyph.y - handleBox.y, handleBox.y + handleBox.height - chevron.y - chevron.height);
  });
  await app.press(handle);
  await app.waitFor(panel);
  expect(app.shows(handle)).toBe(true);
  expect(app.shows(close)).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor(panel, { state: "gone" });
  // The handle is focused again, and its movement keys must not reopen it.
  await app.keyboard.press("shift+down");
  expect(app.shows(panel)).toBe(false);
  // Reopen without touching the pointer: Escape returned focus to the handle.
  await app.keyboard.press("enter");
  await app.waitFor(panel);

  await app.setViewport(390, 844);
  await app.waitFor(handle, { state: "gone" });
  await app.waitFor(close);
  // The compact modal opens with the close button focused.
  await app.keyboard.press("enter");
  await app.waitFor(panel, { state: "gone" });
  await app.waitFor(handle);
  await app.keyboard.press("enter");
  await app.waitFor(panel);
  await app.keyboard.press("escape");
  await app.waitFor(panel, { state: "gone" });
  await app.waitFor(handle);

  await app.press(handle);
  await app.waitFor(close);
  await app.press(close);
  await app.waitFor(panel, { state: "gone" });
});

test("opens both RSBP workflow dialogs", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("RSB Patch");
  await app.waitFor("id:rsb-patch-workspace");
  await app.press("创建补丁");
  await app.waitFor("id:rsb-patch-workflow");
  expect(app.texts()).toContain("Before archive");
  expect(app.texts()).toContain("After archive");
  await app.press("Raw");
  await app.press("取消");
  await app.press("应用补丁");
  await app.waitFor("id:rsb-patch-workflow");
  expect(app.texts()).toContain("Patch file");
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
  await app.press("PAM Editor");
  await app.press("id:pam-new");
  await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
  expect(app.texts()).toContain("1/1");
  await app.press("id:pam-insert-frame");
  expect(app.texts()).toContain("2/2");
  await app.press("id:pam-undo");
  expect(app.texts()).toContain("1/1");
  await app.press("id:pam-redo");
  expect(app.texts()).toContain("1/2");
  await app.press("id:tool-drawer-handle");
  await app.waitFor("id:tool-drawer-panel");
  await app.press("id:pam-zoom-in");
  expect(app.texts()).toContain("125%");
  await app.press("id:pam-reset-view");
  expect(app.texts()).toContain("100%");
  await app.press("id:tool-drawer-handle");
  await app.press("id:lawnforge-home");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("PAM Editor");
  expect(app.texts()).toContain("1/2");
  await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
  await app.press("id:pam-playback-settings");
  await app.waitFor("id:pam-speed-select");
  await app.press("id:pam-speed-select");
  await app.press("label:2x");
  expect(app.value("id:pam-playback-fps")).toBe("60");
  await app.press("id:pam-playback-settings");

  // Play at a deliberately observable cadence on the mounted WGPU stage.
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:2/3");
  await app.press("id:pam-playback-settings");
  await app.waitFor("id:pam-playback-fps");
  await app.clear("id:pam-playback-fps");
  await app.waitUntil(() => app.value("id:pam-playback-fps") === "");
  await app.type("id:pam-playback-fps", "4");
  await app.submit("id:pam-playback-fps");
  expect(app.value("id:pam-playback-fps")).toBe("4");
  await app.press("id:pam-playback-settings");
  await app.press(app.shows("label:Previous frame") ? "label:Previous frame" : "label:上一帧");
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

test("edits PAM sprite and advanced frame properties on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("PAM Editor");
  await app.press("id:pam-new");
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
  await app.press("PAM Editor");
  await app.press("id:pam-new");
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:2/2");
  await app.press("id:pam-new");
  await app.press("id:pam-new");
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
  await app.press("PAM Editor");
  await app.press("id:pam-new");
  await app.press("id:pam-add-sprite");
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-sprite-select");
  await app.press("label:MainSprite");
  await app.press("id:tool-drawer-close");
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
  await app.press("PAM Editor");
  await app.press("id:pam-new");
  await app.press("id:tool-drawer-handle");
  const width = "id:pam-export-width";
  const height = "id:pam-export-height";
  await app.press("id:pam-export-scale");
  await app.press("label:2x");
  await app.waitUntil(() => app.value(width) === "1280" && app.value(height) === "960");
  await app.clear(width);
  await app.type(width, "700");
  await app.keyboard.press("tab");
  expect(app.value(width)).toBe("700");
  expect(app.value(height)).toBe("960");
  await app.press("id:tool-drawer-close");
  await app.press("id:pam-new");
  await app.press("id:tool-drawer-handle");
  expect(app.value(width)).toBe("640");
  expect(app.value(height)).toBe("480");
});

test("clears PAM tabs only after confirming unsaved work on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("PAM Editor");
  await app.press("id:pam-new");
  await app.press("id:pam-insert-frame");
  await app.waitFor("text:2/2");
  await app.press("id:pam-new");
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-clear-tabs");
  await app.waitFor("id:pam-close-confirmation");
  await app.press("id:pam-close-cancel");
  await app.waitFor("id:pam-close-confirmation", { state: "gone" });
  await app.press("id:tool-drawer-close");
  await app.press("id:pam-tab-1");
  await app.waitFor("text:2/2");
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-clear-tabs");
  await app.press("id:pam-close-discard");
  await app.waitFor("id:pam-tab-1", { state: "gone" });
  expect(app.shows("id:pam-tab-2")).toBe(false);
  expect(app.shows("id:pam-stage-heading")).toBe(false);
  await app.waitFor("id:pam-drawer-document");
  expect(app.texts().some(text => text === "No animation" || text === "未加载动画")).toBe(true);
  await app.press("id:tool-drawer-close");
  await app.press("id:pam-new");
  await app.waitFor("id:pam-tab-3");
  await app.waitFor("text:1/1");
  await app.setViewport(390, 844);
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-clear-tabs");
  await app.waitFor("id:pam-close-cancel");
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-close-confirmation", { state: "gone" });
  await app.waitFor("id:tool-drawer-panel");
  await app.keyboard.press("enter"); // focus returns to Clear in the still-open drawer
  await app.waitFor("id:pam-close-discard");
  await app.press("id:pam-close-discard");
  await app.waitFor("id:pam-tab-3", { state: "gone" });
});

test("opens PAM resource sheets and activates the main timeline on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("PAM Editor");
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-images-open");
  await app.waitFor("id:pam-images-sheet");
  expect(app.shows("id:pam-images-filter")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-images-sheet", { state: "gone" });
  await app.keyboard.press("enter"); // Returns to the Images opener.
  await app.waitFor("id:pam-images-sheet");
  await app.press("id:pam-images-close");
  await app.press("id:tool-drawer-close");

  await app.press("id:pam-new");
  await app.press("id:pam-insert-frame");
  await app.press("id:pam-add-sprite");
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-sprites-open");
  await app.waitFor("id:pam-sprite-row-0");
  expect(app.shows("id:pam-image-row-0")).toBe(false);
  await app.type("id:pam-sprites-regex", "^MAIN");
  await app.waitFor("id:pam-sprite-row-0", { state: "gone" });
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-sprites-sheet", { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor("id:pam-sprites-sheet");
  await app.press("id:pam-sprite-activate-main");
  await app.waitFor("text:1/2");
  expect(app.shows("id:pam-sprites-sheet")).toBe(true);
  await app.press("id:pam-sprites-close");
  await app.press("id:pam-sprites-open");
  expect(app.value("id:pam-sprites-regex")).toBe("^MAIN");
});

test("resizes the PAM boundary with the native pointer and undoes it in one step", async () => {
  const app = await open(".", { locale: "en-US" });
  const stage = "id:pam-stage-input";
  const undo = "id:pam-undo";
  await app.setViewport(1440, 960);
  await app.press("PAM Editor");
  await app.press("id:pam-new");
  await app.waitFor("id:pam-gpu-ready");
  await app.waitFor("text:640 x 480");
  // The pinned driver's drag starts at the locator center. A shallow
  // canvas puts its north handle within range without guessing DPI/layout.
  const height = app.shows("label:Height") ? "label:Height" : "label:高度";
  await app.clear(height);
  await app.type(height, "2");
  await app.keyboard.press("enter");
  await app.waitFor("text:640 x 2");
  await app.press("id:tool-drawer-handle");
  await app.press("id:pam-reset-view");
  await app.press("id:tool-drawer-close");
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
  await app.press("id:tool-drawer-handle");
  await app.waitFor("id:tool-drawer-panel");
});

test("remembers the PAM playback speed across native app instances", async () => {
  const launchPam = async () => {
    const app = await open(".", { locale: "en-US" });
    await app.setViewport(1440, 960);
    await app.press("PAM Editor");
    await app.press("id:pam-new");
    await app.waitFor("id:pam-gpu-ready", { timeout: 20_000 });
    await app.press("id:pam-playback-settings");
    await app.waitFor("id:pam-playback-fps");
    return app;
  };
  const fps = "id:pam-playback-fps";
  const keep = "id:pam-keep-speed-toggle";
  const app = await launchPam();
  await app.press(keep);
  await app.clear(fps);
  await app.waitUntil(() => app.value(fps) === "");
  await app.type(fps, "8");
  await app.submit(fps);
  await app.waitUntil(() => app.value(fps) === "8");

  // End the first AppKit session, including its popover, before the next
  // instance takes keyboard focus and reads the saved preferences.
  await app.press("id:pam-playback-settings");
  await app.waitFor(fps, { state: "gone" });
  app.dispose();
  const reopened = await launchPam();
  expect(reopened.value(fps)).toBe("8");
  await reopened.press(keep);
});

test("keeps the native RTON code editor and undo history on navigation", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "yaml");
  await app.waitFor("id:rton-code-editor-1");
  await app.type("id:rton-code-editor-1", "abc中文");
  await app.waitFor("text:abc中文");
  await app.press("id:lawnforge-home");
  await app.press("id:lawnforge-nav-toggle");
  await app.press("RTON Editor");
  await app.waitFor("text:abc中文");
  await app.press("id:tool-drawer-handle");
  await app.press("id:rton-undo");
  await app.waitFor("text:abc中文", { state: "gone" });
  await app.press("id:rton-redo");
  await app.waitFor("text:abc中文");
});

test("cancels and discards a dirty RTON tab from the native unsaved dialog", async () => {
  const app = await open(".", { locale: "en-US" });
  const editor = "id:rton-code-editor-1";
  const tab = "id:rton-tab-1";
  const dialog = "id:rton-unsaved-dialog";
  const content = "value: keep this until discarded";
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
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
  await app.press("RTON Editor");
  await createRtonDocument(app, "yaml");
  await app.press("id:tool-drawer-handle");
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
  await app.press("id:rton-undo");
  await app.waitFor("text:" + original);
  await caret(column);
  expect(app.value(editor)).toBe(original);
  await app.press("id:rton-redo");
  await app.waitFor("text:" + inserted);
  await caret(column + 1);
  expect(app.value(editor)).toBe(inserted);
});

test("creates a default RTON tab using the preferred mode and then the active mode", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  expect(app.shows("id:rton-mode-select")).toBe(false);
  await selectRtonMode(app, "YAML");
  expect(app.shows("id:rton-mode-select")).toBe(false);
  await app.press("id:tool-drawer-handle");
  await app.press("id:rton-wrap");
  expect(app.shows("id:rton-code-editor-1")).toBe(false);
  expect(app.shows("id:rton-hex-grid")).toBe(false);
  await app.press("id:tool-drawer-close");

  await app.press("id:rton-new");
  await app.waitFor("id:rton-code-editor-1");
  expect(app.texts()).toContain("untitled-1.yaml");

  await createRtonDocument(app, "json");
  await app.waitFor("id:rton-code-editor-2");
  await app.press("id:rton-new");
  await app.waitFor("id:rton-code-editor-3");
  expect(app.texts()).toContain("untitled-3.json");
});

test("reorders RTON tabs on the native desktop without switching documents", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  for (const [index, text] of ["sunflower", "peashooter", "wallnut"].entries()) {
    await createRtonDocument(app, "yaml");
    await app.type("id:rton-code-editor-" + (index + 1), text);
    await app.waitFor("text:" + text);
  }
  await app.drag("id:rton-tab-1", { x: 590, y: 0 });
  const order = app.texts().filter(text => /^untitled-[1-3]\.yaml$/.test(text));
  expect(order.join(",")).toBe("untitled-2.yaml,untitled-3.yaml,untitled-1.yaml");
  expect(app.shows("id:rton-code-editor-3")).toBe(true);
  expect(app.texts()).toContain("wallnut");
});

test("shows RTON Inspector properties and expands a branch on native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"nested":{"leaf":"inside"}}');
  await app.press("id:tool-drawer-handle");
  await app.press(app.texts().includes("Validate") ? "Validate" : "校验");
  await app.waitFor("id:rton-inspector-properties");
  expect(app.shows("id:rton-index-panel")).toBe(false);
  await app.waitFor("id:rton-inspector-properties-header");
  await app.waitFor("id:rton-inspector-property-name");
  await app.waitFor("id:rton-inspector-stat-nodes");
  await app.press("id:rton-inspector-properties-tab");
  await app.keyboard.press("right");
  await app.waitFor("id:rton-index-panel");
  await app.keyboard.press("left");
  await app.waitFor("id:rton-inspector-properties");
  await app.keyboard.press("right");
  await app.waitFor("id:rton-index-panel");
  expect(app.shows("text:leaf")).toBe(false);
  await app.press("$.nested#0");
  await app.waitFor("text:leaf");
  await app.keyboard.press("escape");
  await app.waitFor("id:rton-inspector-sheet", { state: "gone" });
});

test("jumps from an RTON Inspector match to native editor source", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{\n  "🌻": 0, "needle": "sunflower"\n}');
  await app.press("id:tool-drawer-handle");
  await app.press(app.texts().includes("Validate") ? "Validate" : "校验");
  await app.press("id:rton-inspector-index-tab");
  await app.waitFor("id:rton-index-panel");
  await app.type("id:rton-index-search", "sunflower");
  await app.waitFor("id:rton-index-match");
  await app.press("id:rton-index-match");
  expect(app.shows("id:rton-inspector-sheet")).toBe(true);
  await app.press("id:rton-close-index");
  await app.waitFor("id:rton-inspector-sheet", { state: "gone" });
  await app.press("id:tool-drawer-handle");
  await app.waitFor("id:rton-caret");
  // The preceding 🌻 takes two UTF-16 units. The quote before needle is column 12.
  expect(app.texts().some(text =>
    /Ln 2, Col 12|第 2 行，第 12 列/.test(text.replace(/[\u2066-\u2069]/g, "")),
  )).toBe(true);
});

test("edits binary RTON bytes and undoes on the native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "yaml");
  await app.type("id:rton-code-editor-1", "name: example");
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(0));
  await app.press(rtonHexByte(0));
  await app.keyboard.press("5");
  await app.keyboard.press("1");
  await app.press(rtonHexByte(0));
  await app.waitFor("text:0x51");
  await app.press("id:tool-drawer-handle");
  await app.press("id:rton-undo");
  await app.waitFor("text:0x52");
  await app.press("id:rton-redo");
  await app.waitFor("text:0x51");
});

test("jumps from an RTON Inspector match to native binary bytes", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"nested":{"leaf":true}}');
  await selectRtonMode(app, "RTON");
  await app.waitFor("id:rton-hex-grid");
  await app.press("id:tool-drawer-handle");
  await app.press("id:rton-inspector");
  await app.press("id:rton-inspector-index-tab");
  await app.waitFor("id:rton-index-rows");
  await app.type("id:rton-index-search", "leaf");
  await app.waitFor("id:rton-index-match");
  await app.press("id:rton-index-match");
  // Standard RTON places the nested `true` tag at byte 0x17 in this fixture.
  await app.waitFor("text:Offset 00000017");
  await app.waitFor("text:Value 0x01");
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
  await app.waitFor("text:Offset 00000017");
  await app.waitFor("text:Value 0x00");
});

test("keeps native RTON mode clear with the encrypted output option", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"value":"visible-in-both-modes"}');
  await app.press("id:tool-drawer-handle");
  await app.press("id:rton-encrypted");
  await app.press("id:tool-drawer-close");
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(7));
  await app.press(rtonHexByte(0));
  await app.waitFor("text:0x52");
  await app.press("id:tool-drawer-handle");
  await app.press("id:rton-compact");
  await app.press("id:tool-drawer-close");
  await app.press(rtonHexByte(6));
  await app.waitFor("text:0x01");
  await selectRtonMode(app, "JSON");
  await app.waitFor("id:rton-code-editor-1");
  expect(app.texts().some(text => text.includes("visible-in-both-modes"))).toBe(true);
  await selectRtonMode(app, "RTON");
  await app.waitFor(rtonHexByte(0));
  await app.press(rtonHexByte(0));
  await app.waitFor("text:0x52");
});

test("protects a dirty document removed from the native RTON file list", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.press("RTON Editor");
  await createRtonDocument(app, "json");
  await app.type("id:rton-code-editor-1", '{"value":"kept-until-confirmed"}');
  await app.press("id:tool-drawer-handle");
  await app.press(app.texts().includes("File List") ? "File List" : "文件列表");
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
  await app.waitFor("id:rton-file-sheet", { state: "gone" });
  await app.waitFor("id:rton-code-editor-1");
  await app.press("id:tool-drawer-handle");
  await app.press(app.texts().includes("File List") ? "File List" : "文件列表");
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
  await app.waitFor("id:rsb-new-tab");
  expect(app.texts()).toContain("打开 RSB 归档");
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
