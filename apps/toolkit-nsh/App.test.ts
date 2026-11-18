import { expect, open, test } from "nsh/test";

test("opens the Crypt-Data workspace in the Toolkit shell", async () => {
  const app = await open(".");
  await app.setViewport(1440, 960);
  expect(app.texts()).toContain("Ed1th's PvZ Toolkit");
  await app.press("Crypt-Data");
  expect(app.texts()).toContain("加密或解密 PopCap Crypt-Data");
  expect(app.texts()).toContain("选择文件");
  await app.press("Ed1th's PvZ Toolkit");
  expect(app.texts()).toContain("PAM Editor");
  await app.setViewport(390, 844);
  await app.press("id:toolkit-nav-toggle");
  await app.press("Crypt-Data");
  expect(app.texts()).toContain("选择文件");
});
