import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { launchEditor } from "./test-utils/editors";

const appKitTest = platform === "macos" ? test : test.skip;

appKitTest("RTON text Find uses the AppKit keyboard and editor selection", async () => {
  const app = await open(".", { locale: "en-US", platform: "macos" });
  const editor = "id:rton-code-editor-1";
  const find = "id:rton-find-query";
  const replace = "id:rton-replace-query";
  const original = "red first\nred second\nred third";
  const match = (position: number) =>
    app.waitUntil(() => app.texts().some(text =>
      text.replace(/[\u2066-\u2069]/g, "").trim() === `${position} / 3`));

  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  // Use the empty workspace's format selector so the search test does
  // not depend on the timing of the New menu's AppKit popover.
  await app.press("id:rton-view-yaml");
  await app.press("id:rton-new");
  await app.waitFor(editor);
  await app.clear(editor);
  await app.type(editor, original);
  await app.waitUntil(() => app.value(editor) === original);
  expect(app.shows(find)).toBe(false);

  await app.keyboard.press("cmd+f");
  await app.waitFor(find);
  // Do not focus the field through the driver: typing goes to it on open.
  for (const letter of "red") await app.keyboard.press(letter);
  await app.waitUntil(() => app.value(find) === "red");
  await match(1);
  // A resize must not replace the focused AppKit input or hide the editor.
  for (const [width, height, rows] of [
    [860, 760, 2], [1440, 960, 1], [320, 640, 3], [568, 320, 2], [1440, 960, 1],
  ]) {
    await app.setViewport(width, height);
    await app.waitUntil(() => {
      const bar = app.layout("id:rton-find-bar");
      const text = app.layout(editor);
      const query = app.layout(find);
      const replacement = app.layout(replace);
      const close = app.layout("id:rton-find-close");
      if (!bar || !text || !query || !replacement || !close) return false;
      return bar.y + bar.height <= height && text.height >= 42 &&
        query.height === 40 && replacement.height === 40 && close.height === 36 &&
        (rows === 1 ? close.y >= query.y : close.y < query.y) &&
        (rows === 3 ? replacement.y > query.y : replacement.y === query.y);
    });
  }
  await app.keyboard.press("enter");
  await match(2);
  await app.keyboard.press("shift+enter");
  await match(1);

  await app.keyboard.press("escape");
  await app.waitFor(find, { state: "gone" });
  // Closing Find restores editor focus without dropping the selected match.
  await app.keyboard.press("q");
  await app.waitUntil(() => app.value(editor) === "q first\nred second\nred third");
  await app.keyboard.press("cmd+z");
  await app.waitUntil(() => app.value(editor) === original);

  await app.keyboard.press("cmd+f");
  await app.waitFor(find);
  expect(app.value(find)).toBe("red");
  await match(1);
  await app.type(replace, "blue");
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.value(editor) === "blue first\nred second\nred third");
  await app.keyboard.press("escape");
  await app.waitFor(find, { state: "gone" });
});
