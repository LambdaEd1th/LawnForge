// Home can show the same tool in the rail, shortcuts and catalog. Choose
// the shortcut explicitly, then wait for the workspace's first action.
export async function launchEditor(app, tool: "pam" | "rton") {
  const shortcut = "id:lawnforge-shortcut-" + tool;
  await app.waitFor(shortcut);
  await app.press(shortcut);
  await app.waitFor(tool === "pam" ? "id:pam-new" : "id:rton-new-menu");
  // The editor mounts while the rail is still sliding out. Wait for the
  // workspace to settle before opening a menu anchored to it.
  await app.waitFor("id:lawnforge-sidebar", { state: "gone" });
}

// Seed the first tab using the empty workspace's format selector. This keeps
// the New popover and its focus restoration out of editing and export tests.
export async function openRtonFixture(app, format: "json" | "yaml", source: string) {
  await launchEditor(app, "rton");
  await app.press("id:rton-view-" + format);
  await app.press("id:rton-new");
  const editor = "id:rton-code-editor-1";
  await app.waitFor(editor);
  await app.clear(editor);
  await app.type(editor, source);
  await app.waitUntil(() => app.value(editor) === source);
  return editor;
}

// NSH presents the format menu on a later frame. Select only after it
// is mounted, then let the editor regain focus before sending keystrokes.
export async function createRtonDocument(app, format: "json" | "yaml") {
  const option = "id:rton-new-" + format;
  await app.waitFor("id:rton-new-menu");
  await app.press("id:rton-new-menu");
  await app.waitFor(option);
  await app.press(option);
  await app.waitFor(option, { state: "gone" });
}
