import { expect, open, test } from "nsh/test";
import { platform } from "process";
import { launchEditor } from "./test-utils/editors";

const appKitTest = platform === "macos" ? test : test.skip;

appKitTest("RTON Hex Find keeps AppKit query focus and replaces selected bytes", async () => {
  const app = await open(".", { locale: "en-US", platform: "macos" });
  const editor = "id:rton-code-editor-1";
  const find = "id:rton-hex-find-input";
  const replace = "id:rton-hex-find-replacement";
  const next = "id:rton-hex-find-next";
  const firstByte = "label:/^00000000: 52$/";
  const original = '{"marker":"xyz-xyz"}';
  const screenText = () => app.texts().map(text => text.replace(/[\u2066-\u2069]/g, "").trim());
  const waitText = (pattern: RegExp) => app.waitUntil(() => screenText().some(text => pattern.test(text)));
  // Native LawnForge locale can follow the OS rather than the test host's locale.
  const selectedRange = /([0-9A-F]{8}) - [0-9A-F]{8} · 3\b/;
  const selectMode = async (mode: "hex" | "json") => {
    await app.press(mode === "json" ? "id:rton-view-json" : "id:rton-view-rton");
  };

  await app.setViewport(1440, 960);
  await launchEditor(app, "rton");
  await selectMode("json");
  await app.press("id:rton-new");
  await app.waitFor(editor);
  await app.clear(editor);
  await app.type(editor, original);
  await app.waitUntil(() => app.value(editor) === original);
  await selectMode("hex");

  await app.press(firstByte);
  expect(app.shows(find)).toBe(false);
  await app.keyboard.press("cmd+f");
  await app.waitFor(find);
  // Send real keys to the focused control; app.type would focus it for us.
  for (const key of "78797a") await app.keyboard.press(key);
  await app.waitUntil(() => app.value(find) === "78797a");
  await app.waitUntil(() => app.enabled(next));

  await app.keyboard.press("enter");
  await waitText(/^1\s*\/\s*2$/);
  await waitText(selectedRange);
  const firstMatch = screenText().find(text => selectedRange.test(text))?.match(selectedRange)?.[1];
  if (!firstMatch) throw new Error("Expected the selected three-byte match to expose its address");
  await app.keyboard.press("enter");
  await waitText(/^2\s*\/\s*2$/);
  await app.press("id:rton-hex-find-previous");
  await waitText(/^1\s*\/\s*2$/);

  await app.type(replace, "58595A");
  await app.waitUntil(() => app.value(replace) === "58595A");
  await app.press("id:rton-hex-find-replace");
  await app.waitFor(`label:/^${firstMatch}: 58$/`);
  await app.waitUntil(() => app.enabled(next));
  await app.press(next);
  await waitText(/^1\s*\/\s*1$/);
  await app.press("id:rton-hex-find-replace-all");
  await app.press("id:rton-hex-find-close");
  await app.waitFor(find, { state: "gone" });

  // Switching back parses the edited byte document, not the original JSON.
  await selectMode("json");
  await app.waitFor(editor);
  await app.waitUntil(() => /"marker"\s*:\s*"XYZ-XYZ"/.test(app.value(editor) ?? ""));
  expect(JSON.parse(app.value(editor) ?? "{}")).toEqual({ marker: "XYZ-XYZ" });
});
