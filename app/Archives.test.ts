import { expect, open, test } from "nsh/test";
import { resolve } from "path";
import { pathToFileURL } from "url";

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

async function openRsbFixture() {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(1440, 960);
  await app.press("RSB Archive");
  await app.waitFor("id:rsb-open");
  const sample = pathToFileURL(resolve("../scripts/ui-tests/fixtures/rsb-sort.rsb"));
  await app.dropFiles("id:rsb-workspace", [sample.href]);
  await app.waitFor("id:rsb-file-check");
  return app;
}

test("keeps RSB resource details on demand across the phone height breakpoint", async () => {
  const app = await openRsbFixture();
  await app.press("id:rsb-show-resources");
  await app.waitFor("id:rsb-catalog-ready");
  const list = () => app.layout("id:rsb-resource-table")?.height ?? 0;
  await app.setViewport(390, 715);
  await app.waitUntil(() => list() >= 4 * 56 && !app.shows("id:rsb-mapping-summary"));
  const before = list();
  await app.setViewport(390, 716);
  await app.waitUntil(() => list() >= before);
  expect(app.shows("id:rsb-mapping-summary")).toBe(false);
  await app.press("id:rsb-toggle-details");
  await app.waitFor("id:rsb-mapping-summary");
  await app.press("id:rsb-close-details");
  await app.waitFor("id:rsb-details-sheet", { state: "gone" });
  await app.setViewport(1440, 960);
  await app.waitFor("id:rsb-mapping-summary");
});

test("keeps RSB draft input focused when the resource editor changes columns", async () => {
  const app = await openRsbFixture();
  await app.press("id:rsb-show-resources");
  await app.waitFor("id:rsb-catalog-ready");
  await app.press("新增定义");
  const dialog = "id:rsb-resource-editor";
  const field = "label:资源 ID";
  await app.waitFor(dialog);
  await app.type(field, "draft");
  await app.waitUntil(() => app.value(field) === "draft");
  await app.setViewport(390, 716);
  await app.waitUntil(() => app.layout(dialog)?.width === 366);
  await app.keyboard.press("x");
  await app.waitUntil(() => app.value(field) === "draftx");
  await app.setViewport(1440, 960);
  await app.waitUntil(() => app.layout(dialog)?.width === 700);
  await app.keyboard.press("y");
  await app.waitUntil(() => app.value(field) === "draftxy");
  await app.press("id:rsb-resource-editor-cancel");
  await app.waitFor(dialog, { state: "gone" });
  expect(app.shows("id:rsb-unsaved")).toBe(false);
});

test("keeps RSB physical selection shortcuts in the list after a pointer press", async () => {
  const app = await openRsbFixture();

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
