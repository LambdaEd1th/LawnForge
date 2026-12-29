// Home can show the same tool in the rail, shortcuts and catalog. Choose
// the shortcut explicitly, then wait for the workspace's first action.
export async function launchEditor(app, tool: "pam" | "rton" | "newton") {
  const shortcut = "id:lawnforge-shortcut-" + tool;
  await app.waitFor(shortcut);
  await app.press(shortcut);
  await app.waitFor(tool === "rton" ? "id:rton-new-menu" : "id:" + tool + "-new");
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

// The tab strip measures its actions again after a tab or viewport change.
// Wait for the anchor to stop moving before sending native pointer input.
export async function openEditorMenu(app, trigger: string, content: string, tooltip = false) {
  let previous: { x: number, y: number, width: number, height: number } | undefined;
  await app.waitUntil(() => {
    const box = app.layout(trigger);
    if (!box || !box.width || !box.height || !app.enabled(trigger)) return false;
    const stable = previous && previous.x === box.x && previous.y === box.y
      && previous.width === box.width && previous.height === box.height;
    previous = box;
    return !!stable;
  });
  await app.hover(trigger);
  if (tooltip) await app.waitFor("id:lawnforge-tooltip");
  await app.press(trigger);
  // A trigger can report expanded before AppKit has mounted the panel.
  await app.waitUntil(() => app.accessibility(trigger)?.expanded === true
    && app.shows(content) && app.layout(content)?.width > 0);
  if (tooltip) await app.waitFor("id:lawnforge-tooltip", { state: "gone" });
}

export async function openToolMenu(app, trigger: string, content: string) {
  await openEditorMenu(app, trigger, content, true);
}

// Let the editor regain focus before sending keystrokes.
export async function createRtonDocument(app, format: "json" | "yaml") {
  const option = "id:rton-new-" + format;
  await openEditorMenu(app, "id:rton-new-menu", option);
  await app.press(option);
  await app.waitFor(option, { state: "gone" });
}
