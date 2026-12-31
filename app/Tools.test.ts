import { expect, open, test } from "nsh/test";
import { resolve } from "path";
import { pathToFileURL } from "url";
import { launchEditor } from "./test-utils/editors";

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
  await app.press("BNK Studio");
  await app.waitFor("id:bnk-open");
  expect(app.texts()).toContain("打开 Wwise BNK");
  expect(app.shows("id:tool-drawer-handle")).toBe(false);
  expect(app.shows("id:workspace-commands")).toBe(false);
});

test("keeps the NEWTON path focused on resize", async () => {
  const app = await open(".", { locale: "en-US", localeSettings: { languages: ["en-US"] } });
  await app.setViewport(1440, 960);
  await launchEditor(app, "newton");
  await app.press("id:newton-new");
  // In English the group filter and the create action are both named Simple.
  const addSimple = "id:newton-add-group >> text:Simple";
  await app.waitFor(addSimple);
  await app.press(addSimple);
  await app.waitFor("id:newton-add-record");
  await app.press("id:newton-add-record");
  await app.waitFor("NEW_RESOURCE_1");
  const path = "id:newton-inspector >> label:Path";
  await app.waitFor(path);
  await app.type(path, "assets/a");
  await app.setViewport(1440, 959);
  await app.keyboard.press("b");
  await app.waitUntil(() => app.value(path) === "assets/ab");
  await app.setViewport(1439, 959);
  await app.keyboard.press("c");
  await app.waitUntil(() => app.value(path) === "assets/abc");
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

for (const [locale, signature, audio] of [
  ["en-US", "invalid SMF signature", "Unrecognized audio format"],
  ["zh-TW", "有效的 SMF 檔頭", "無法辨識此音訊格式"],
]) {
  test(`localizes conversion errors without losing valid files in ${locale}`, async () => {
    const app = await open(".", { locale, localeSettings: { languages: [locale] } });
    await app.setViewport(1440, 960);
    await app.press("id:lawnforge-nav-smf");
    await app.waitFor("id:smf-open");
    const invalid = pathToFileURL(resolve("../scripts/ui-tests/fixtures/invalid.smf")).href;
    const valid = pathToFileURL(resolve("nsh.json")).href;
    await app.dropFiles("id:smf-workspace", [invalid, valid]);
    await app.waitFor("id:smf-hex-preview");
    await app.waitUntil(() => app.texts().some(text => text.includes("invalid.smf") && text.includes(signature)));
    expect(app.texts().some(text => text.includes("nsh.json"))).toBe(true);

    await app.press("id:lawnforge-nav-toggle");
    await app.press("id:lawnforge-nav-wem");
    await app.waitFor("id:wem-open");
    await app.dropFiles("id:wem-workspace", [invalid]);
    await app.waitUntil(() => app.texts().some(text => text.includes("invalid.smf") && text.includes(audio)));
  });
}
