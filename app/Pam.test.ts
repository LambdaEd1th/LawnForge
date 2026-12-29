import { expect, open, test } from "nsh/test";
import { launchEditor, openToolMenu } from "./test-utils/editors";

async function createPamTab(app, id = 1) {
  await app.press("id:pam-new");
  await app.waitFor("id:pam-tab-" + id);
}

const playbackSettings = "id:pam-playback-settings";
const fps = "id:pam-playback-fps";

async function openPamPlayback(app) {
  await openToolMenu(app, playbackSettings, "id:pam-playback-options");
  await app.waitUntil(() => app.shows(fps) && app.enabled(fps) && Number(app.value(fps)) > 0);
}

async function submitPanelValue(app, field: string, value: string) {
  // Replace the selection in one edit. After a picker closes, Tab can
  // leave the AppKit panel's draft uncommitted, so submit the field by ID.
  await app.press(field);
  await app.keyboard.press("mod+a");
  await app.type(field, value);
  await app.waitUntil(() => app.value(field) === value).catch((error) => {
    throw new Error(`Expected ${field} to contain ${value}, got ${app.value(field)}. ${error}`);
  });
  await app.submit(field);
  expect(app.value(field)).toBe(value);
}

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
  await submitPanelValue(app, fps, "4");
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

test("preserves a PAM sprite draft and one undo step on resize", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await createPamTab(app);
  const field = "id:pam-sprite-name";
  await app.waitFor(field);
  const original = app.value(field);
  await app.clear(field);
  await app.type(field, "draft");
  await app.waitUntil(() => app.value(field) === "draft");
  await app.setViewport(1439, 960);
  await app.keyboard.press("x");
  await app.waitUntil(() => app.value(field) === "draftx");
  await app.keyboard.press("tab");
  await app.press("id:pam-undo");
  await app.waitUntil(() => app.value(field) === original);
  await app.press("id:pam-redo");
  await app.waitUntil(() => app.value(field) === "draftx");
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
  await app.waitFor("text:1280 x 960");
  expect(app.value(width)).toBe("1280");
  expect(app.value(height)).toBe("960");
  await submitPanelValue(app, width, "700");
  await app.waitFor("text:700 x 960");
  expect(app.value(width)).toBe("700");
  expect(app.value(height)).toBe("960");
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-render-options", { state: "gone" });
  expect(app.enabled("id:pam-undo")).toBe(false);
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
  await submitPanelValue(app, fps, "8");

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
