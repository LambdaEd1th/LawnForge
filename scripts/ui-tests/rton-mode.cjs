// Both the initial view preference and a loaded document use one format strip.
const activeRtonMode = (page, mode) => page.getByTestId('rton-view-' + mode.toLowerCase())
  .and(page.locator('[aria-pressed="true"]')).waitFor();

async function selectRtonMode(page, mode) {
  await page.getByTestId('rton-view-' + mode.toLowerCase()).click();
}

async function rtonPicker(page, folder = false) {
  const id = name => page.getByTestId('rton-' + name);
  const start = id(folder ? 'open-folder-empty' : 'open-empty');
  await start.or(id('tab-strip')).first().waitFor();
  if (await start.isVisible()) return start;
  await id('new-menu').click();
  return id(folder ? 'folder-menu' : 'open-menu');
}

// Tests focused on the editor start with its full width. Only the compact
// sheet handles Escape globally; the dock stays open while editing.
async function closeRtonFiles(page) {
  const dock = page.getByTestId('rton-file-dock');
  const sheet = page.getByTestId('rton-file-sheet');
  if (await dock.isVisible()) {
    // The first document adds two rows above the dock, moving its close button.
    await page.getByTestId('rton-editor-toolbar').waitFor();
    await dock.getByTestId('rton-files-close').click();
  } else if (await sheet.isVisible()) {
    await page.keyboard.press('Escape');
  }
  await dock.or(sheet).waitFor({ state: 'hidden' });
}

async function openRtonFile(page, name) {
  await page.getByTestId('rton-files').getByRole('button', { name, exact: true }).click();
  await closeRtonFiles(page);
}

module.exports = { activeRtonMode, selectRtonMode, rtonPicker, openRtonFile, closeRtonFiles };
