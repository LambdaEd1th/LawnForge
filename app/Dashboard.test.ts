import { expect, open, test } from "nsh/test";
import { createRtonDocument, launchEditor } from "./test-utils/editors";

test("opens keyboard shortcuts from the app bar and the keyboard", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  const popup = "id:lawnforge-shortcuts";
  await app.hover("id:lawnforge-shortcuts-open");
  await app.waitFor("id:lawnforge-tooltip");
  await app.press("id:lawnforge-shortcuts-open");
  await app.waitFor(popup);
  await app.waitFor("id:lawnforge-tooltip", { state: "gone" });
  expect(app.shows("id:lawnforge-shortcuts-list")).toBe(true);
  for (const key of ["K", "P", "O", "/", "?", "Esc"]) {
    expect(app.texts()).toContain(key);
  }
  expect(app.shows("id:lawnforge-settings")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitFor(popup, { state: "gone" });
  await app.keyboard.press("enter");
  await app.waitFor(popup);
  await app.press("id:lawnforge-shortcuts-close");
  await app.waitFor(popup, { state: "gone" });
  for (const key of ["/", "shift+/"]) {
    await app.keyboard.press(key);
    await app.waitFor(popup);
    await app.keyboard.press("mod+k");
    expect(app.shows("id:lawnforge-search")).toBe(false);
    await app.keyboard.press("escape");
    await app.waitFor(popup, { state: "gone" });
  }
  await app.setViewport(390, 844);
  await app.waitFor("id:lawnforge-shortcuts-open", { state: "gone" });
  expect(app.shows("id:lawnforge-settings-open")).toBe(true);
});

test("searches for tools and resumes the last workspace on native desktop", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.waitFor("id:lawnforge-welcome");
  await app.keyboard.press("mod+k");
  await app.waitFor("id:lawnforge-search-input");
  await app.type("id:lawnforge-search-input", ".rsb");
  await app.waitFor("id:lawnforge-search-rsb-patch");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  await app.waitFor("id:rsb-patch-board");
  await app.press("id:lawnforge-home");
  await app.waitFor("id:lawnforge-resume");
  await app.press("id:lawnforge-resume");
  await app.waitFor("id:rsb-patch-board");
  await app.press("id:lawnforge-search-open");
  await app.waitFor("id:lawnforge-search-input");
  expect(app.value("id:lawnforge-search-input")).toBe("");
  await app.keyboard.press("escape");
  await app.waitFor("id:lawnforge-search", { state: "gone" });
  expect(app.shows("id:rsb-patch-board")).toBe(true);
});

test("uses the app bar to switch tools without losing a native edit", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1280, 840);
  const groups = "id:lawnforge-breadcrumb-groups";
  const pages = "id:lawnforge-breadcrumb-pages";
  const jump = async (group: string, page: string) => {
    await app.press(groups);
    await app.waitFor("id:lawnforge-go-" + group);
    await app.press("id:lawnforge-go-" + group);
    await app.waitFor("id:lawnforge-go-" + page);
    await app.press("id:lawnforge-go-" + page);
    await app.waitFor("id:lawnforge-go-" + page, { state: "gone" });
  };
  await app.waitFor(groups);
  await jump("tools-data", "rton");
  await createRtonDocument(app, "yaml");
  const editor = "id:rton-code-editor-1";
  await app.type(editor, "untouched");
  await app.press(pages);
  await app.waitFor("id:lawnforge-go-newton");
  await app.keyboard.press("escape");
  await app.waitFor("id:lawnforge-go-newton", { state: "gone" });
  await app.press(groups);
  await app.waitFor("id:lawnforge-go-home");
  await app.keyboard.press("mod+k");
  await app.waitFor("id:lawnforge-search-input");
  await app.waitFor("id:lawnforge-go-home", { state: "gone" });
  await app.keyboard.press("escape");
  await app.waitFor("id:lawnforge-search", { state: "gone" });
  expect(app.shows("id:lawnforge-go-home")).toBe(false);
  expect(app.value(editor)).toBe("untouched");
  await jump("tools-motion", "pam");
  await app.waitFor("id:pam-new");
  await app.setViewport(390, 844);
  await app.waitFor(pages, { state: "gone" });
  await app.press(groups);
  await app.waitFor("id:lawnforge-go-home");
  // The phone sheet shows one level at a time. Compact desktop popovers
  // already list the destinations under their section headings.
  if (app.shows("id:lawnforge-go-tools-data")) {
    await app.press("id:lawnforge-go-tools-data");
    await app.waitFor("id:lawnforge-breadcrumb-back");
  }
  await app.waitFor("id:lawnforge-go-rton");
  await app.press("id:lawnforge-go-rton");
  await app.waitFor(editor);
  expect(app.value(editor)).toBe("untouched");
  await app.setViewport(1280, 840);
  await app.waitFor("id:rton-history-undo");
  await app.press("id:rton-history-undo");
  await app.waitUntil(() => app.value(editor) === "");
});

test("returns to the current editor after closing search", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await createRtonDocument(app, "yaml");
  const editor = "id:rton-code-editor-1";
  await app.waitFor(editor);
  await app.type(editor, "lawn");
  await app.keyboard.press("mod+k");
  await app.waitFor("id:lawnforge-search-input");
  await app.keyboard.press("escape");
  await app.waitFor("id:lawnforge-search", { state: "gone" });
  await app.keyboard.press("s");
  await app.waitUntil(() => app.value(editor) === "lawns");
  await app.keyboard.press("/");
  await app.keyboard.press("shift+/");
  await app.waitUntil(() => app.value(editor) === "lawns/?");
  expect(app.shows("id:lawnforge-shortcuts")).toBe(false);
});

test("switches documents with keyboard shortcuts without losing edits", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(1440, 960);
  await app.waitFor("id:lawnforge-new-file");
  await app.press("id:lawnforge-new-file");
  const query = "id:lawnforge-sheet-filter";
  await app.waitFor(query);
  await app.type(query, "rton");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  const editor = "id:rton-code-editor-1";
  await app.waitFor(editor);
  await app.type(editor, "sprout");
  await app.keyboard.press("mod+shift+p");
  await app.waitFor("id:lawnforge-document-rton-1");
  expect(app.shows("id:lawnforge-modified-dot")).toBe(true);
  await app.keyboard.press("escape");
  await app.waitFor("id:lawnforge-documents-sheet", { state: "gone" });
  await app.keyboard.press("s");
  await app.waitUntil(() => app.value(editor) === "sprouts");
  await app.press("id:lawnforge-quick-new");
  await app.waitFor("id:lawnforge-create-trail");
  await app.press("id:lawnforge-create-trail");
  await app.waitFor("id:particle-source");
  await app.press("id:workspace-view-secondary");
  await app.waitUntil(() => !app.shows("id:particle-main-grid"));
  expect(app.shows("id:particle-source")).toBe(true);
  await app.press("id:lawnforge-switch-files");
  await app.waitFor(query);
  await app.type(query, "yaml");
  await app.keyboard.press("enter");
  await app.waitFor(editor);
  expect(app.value(editor)).toBe("sprouts");
  await app.keyboard.press("mod+z");
  await app.waitUntil(() => app.value(editor) !== "sprouts");
});

test("keeps all PAM entry actions on screen on a phone", async () => {
  const app = await open(".", { locale: "en-US" });
  await app.setViewport(390, 844);
  await app.press("id:lawnforge-shortcut-pam");
  await app.waitFor("id:pam-empty-actions");
  await app.waitUntil(() => {
    const landing = app.layout("id:pam-empty");
    return landing && ["pam-load-folder", "pam-start-open", "pam-new"].every(id => {
      const control = app.layout("id:" + id);
      return control && control.y >= landing.y && control.y + control.height <= landing.y + landing.height;
    });
  });
  for (const id of ["pam-status", "pam-stage", "pam-timeline-card", "pam-playback-dock"]) {
    expect(app.shows("id:" + id)).toBe(false);
  }
  await app.press("id:pam-new");
  await app.waitFor("id:pam-empty", { state: "gone" });
  await app.waitFor("id:pam-playback-dock");
  await app.waitFor("id:pam-quick-images");
  await app.press("id:pam-quick-images");
  await app.waitFor("id:pam-images-sheet");
  await app.keyboard.press("escape");
  await app.waitFor("id:pam-images-sheet", { state: "gone" });
});

test("edits NEWTON in full-width panes and keeps the selection on a phone", async () => {
  const app = await open(".", { locale: "zh-CN" });
  await app.setViewport(390, 844);
  await app.press("id:lawnforge-new-file");
  await app.press("id:lawnforge-create-newton");
  await app.waitFor("id:newton-view-groups");
  await app.waitFor("简单组");
  await app.waitUntil(() => {
    const action = app.layout("简单组");
    const notice = app.layout("id:newton-status-card");
    return action && notice && action.y + action.height <= notice.y;
  });
  await app.press("简单组");
  await app.waitFor("id:newton-add-record");
  await app.press("id:newton-add-record");
  await app.waitFor("id:newton-inspector");
  await app.type("路径", "assets/leaf.txt");
  await app.press("id:newton-view-groups");
  await app.waitFor("id:newton-group-row");
  await app.press("id:newton-view-properties");
  await app.waitFor("id:newton-inspector");
  await app.waitUntil(() => app.value("路径") === "assets/leaf.txt");
  await app.press("id:newton-view-records");
  await app.waitFor("id:newton-record-row");
  await app.waitUntil(() => app.texts().includes("assets/leaf.txt"));
});
