import { expect, open, test } from "nsh/test";
import { platform } from "process";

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
  await app.press("RTON Editor");
  await app.press("id:rton-new-menu");
  await app.press("id:rton-new-yaml");
  await app.type(editor, original);
  await app.waitUntil(() => app.value(editor) === original);
  expect(app.shows(find)).toBe(false);

  await app.keyboard.press("cmd+f");
  await app.waitFor(find);
  // Do not focus the field through the driver: typing goes to it on open.
  for (const letter of "red") await app.keyboard.press(letter);
  await app.waitUntil(() => app.value(find) === "red");
  await match(1);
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
