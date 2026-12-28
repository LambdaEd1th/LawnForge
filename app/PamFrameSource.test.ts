import { open, test } from "nsh/test";
import { platform } from "process";
import { launchEditor } from "./test-utils/editors";

// The NSH native IME driver sends AppKit NSTextInputClient operations.
const appKitTest = platform === "macos" ? test : test.skip;

appKitTest("applies PAM frame source after cancelling AppKit marked text", async () => {
  const app = await open(".", { locale: "en-US" });
  const source = "id:pam-frame-source-input";
  const left = '{\n  "label": "麦穗🌱';
  const right = '尾"\n}';
  const original = left + right;

  await app.setViewport(1440, 960);
  await launchEditor(app, "pam");
  await app.press("id:pam-new");
  await app.waitFor("id:pam-frame-source-toggle");
  await app.press("id:pam-frame-source-toggle");
  await app.waitFor(source);
  await app.clear(source);
  await app.type(source, original);
  await app.waitUntil(() => app.value(source) === original);
  for (const _ of right) await app.keyboard.press("left");

  await app.compose(source, "ni");
  await app.compose(source, "你好");
  await app.compose(source, "");
  await app.waitUntil(() => app.value(source) === original);

  // Insert at the existing caret, with no focus reset after cancellation.
  await app.type(source, "中");
  await app.waitUntil(() => app.value(source) === left + "中" + right);
  await app.press("id:pam-apply-frame-source");
  await app.waitUntil(() => app.value("id:pam-frame-label") === "麦穗🌱中尾");
  await app.press("id:pam-undo");
  await app.waitUntil(() => app.value("id:pam-frame-label") === "");
  await app.press("id:pam-redo");
  await app.waitUntil(() => app.value("id:pam-frame-label") === "麦穗🌱中尾");
});
