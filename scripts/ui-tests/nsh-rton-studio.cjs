// Exercise the editor's direct commands with a real document and a real download.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

async function check(engine) {
  const channel = engine === chromium ? process.env.PLAYWRIGHT_CHROMIUM_CHANNEL : undefined;
  const browser = await engine.launch(channel ? { channel } : {});
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, locale: 'en-US', reducedMotion: 'reduce', acceptDownloads: true,
    });
    page.setDefaultTimeout(15_000);
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    const id = name => page.getByTestId('rton-' + name);
    const editor = page.locator('[data-testid^="rton-code-editor-"]:visible');
    const data = { name: 'Preview', points: [1, 2, 3] };
    const name = 'outline.json';
    await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
    const nav = page.getByTestId('lawnforge-nav-toggle');
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await page.getByTestId('lawnforge-nav-rton').click();
    await openLoadedFixture(page, false, 'rton', {
      testId: 'rton-workspace', name, files: [
        { name, mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(data, null, 2)) },
      ],
    });
    const original = await editor.elementHandle();
    const dock = id('inspector-dock');
    const sheet = id('inspector-sheet');
    const trigger = id('toggle-outline');
    const outline = id('inspector-index-tab');
    const properties = id('inspector-properties-tab');
    const search = id('index-search').getByRole('textbox');
    const key = text => id('index-select-path').filter({ hasText: text });
    await dock.waitFor();
    assert.equal(await trigger.count(), 1);
    assert.equal(await id('quick-inspector').count(), 0, 'the tab strip has no duplicate inspector');
    assert.equal(await trigger.getAttribute('aria-pressed'), 'true');
    assert.equal(await outline.getAttribute('aria-selected'), 'true');
    assert.equal(await sheet.count(), 0);
    await key('points').click();
    await id('live-position').filter({ hasText: /Ln 3, Col 3/ }).waitFor();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.type('x');
    await id('refresh-index').click();
    await key('xpoints').waitFor();
    assert.equal(await id('inspector-sheet').count(), 0, 'refresh leaves focus in the workspace');
    await properties.click();
    await id('inspector-stat-nodes').filter({ hasText: /^6$/ }).waitFor();
    await id('close-index').click();
    await dock.waitFor({ state: 'hidden' });
    assert.equal(await trigger.getAttribute('aria-pressed'), 'false');
    await id('quick-check').click();
    await id('feedback').filter({ hasText: 'Document parsed successfully' }).waitFor();
    assert.equal(await sheet.or(dock).count(), 0, 'validation respects a collapsed panel');
    const wrap = id('toggle-wrap');
    const before = await wrap.getAttribute('aria-pressed');
    await wrap.click();
    assert.notEqual(await wrap.getAttribute('aria-pressed'), before);
    await trigger.click();
    await id('inspector-stat-nodes').waitFor();
    assert.equal(await properties.getAttribute('aria-selected'), 'true', 'reopening restores Properties');
    await outline.click();
    await key('xpoints').waitFor();
    await search.fill('Preview');
    await id('index-match').click();
    await id('live-position').filter({ hasText: /Ln 2, Col 3/ }).waitFor();
    assert.ok(await editor.evaluate(node => node.contains(document.activeElement)), 'docked search returns focus to the editor');
    await page.keyboard.insertText(' ');
    await id('refresh-index').waitFor();
    assert.equal(await id('index-match').count(), 0, 'editing hides stale matches');
    await properties.click();
    await id('refresh-index').click();
    await id('inspector-stat-nodes').waitFor();
    await id('history-undo').click();
    await id('refresh-index').waitFor();
    assert.equal(await id('inspector-stat-nodes').count(), 0, 'undo invalidates statistics');
    await id('quick-check').click();
    await id('inspector-stat-nodes').waitFor();
    assert.equal(await sheet.count(), 0, 'validation keeps Properties docked');
    await outline.click();
    await id('index-match').waitFor();
    assert.equal(await search.inputValue(), 'Preview', 'rebuilding the index repeats the current query');
    await trigger.click();
    await dock.waitFor({ state: 'hidden' });
    await page.setViewportSize({ width: 870, height: 810 });
    await trigger.click();
    await sheet.waitFor();
    assert.equal(await trigger.getAttribute('aria-pressed'), 'true');
    assert.equal(await search.inputValue(), 'Preview', 'the sheet reuses the document search');
    await properties.click();
    await page.setViewportSize({ width: 1440, height: 960 });
    await dock.getByTestId('rton-inspector-property-name').waitFor();
    await sheet.waitFor({ state: 'hidden' });
    assert.equal(await id('inspector-tabs').count(), 1);
    assert.equal(await id('inspector-backdrop').count(), 0, 'resizing releases the modal and its focus trap');
    await page.setViewportSize({ width: 390, height: 844 });
    await dock.waitFor({ state: 'hidden' });
    assert.equal(await sheet.count(), 0, 'shrinking a dock does not force a modal');
    assert.equal(await trigger.getAttribute('aria-pressed'), 'false');
    await trigger.click();
    await sheet.getByTestId('rton-inspector-property-name').waitFor();
    await page.keyboard.press('Escape');
    await sheet.waitFor({ state: 'hidden' });
    assert.equal(await trigger.getAttribute('aria-pressed'), 'false');
    await page.setViewportSize({ width: 1440, height: 960 });
    await outline.click();
    await id('index-clear').click();
    await key('xpoints').waitFor();
    assert.ok(await editor.evaluate((node, prev) => node === prev, original), 'layout controls retain the editor');
    await original.dispose();
    await id('history-undo').click();
    await editor.getByText(/"points"/).first().waitFor();
    await id('history-redo').click();
    await editor.getByText(/"xpoints"/).first().waitFor();
    await id('history-undo').click();
    await id('export-menu').click();
    const pending = page.waitForEvent('download');
    await id('download-json').click();
    const json = await pending;
    assert.equal(json.suggestedFilename(), name);
    assert.deepEqual(JSON.parse(await readFile(await json.path(), 'utf8')), data);
    await id('export-options').waitFor({ state: 'hidden' });
    await id('view-rton').click();
    await id('hex-grid').waitFor();
    await id('editor-toolbar').getByText(/B · RTON/).waitFor();
    await id('hex-inspector').waitFor();
    assert.equal(await dock.count(), 0, 'Byte Info keeps its own rail');
    await id('quick-check').click();
    await id('feedback').filter({ hasText: 'Document parsed successfully' }).waitFor();
    assert.equal(await sheet.count(), 0, 'validating bytes leaves the document sheet closed');
    await trigger.click();
    await sheet.getByTestId('rton-index-rows').waitFor();
    await id('close-index').click();
    await sheet.waitFor({ state: 'hidden' });
    await id('view-yaml').click();
    await id('editor-toolbar').getByText(/B · YAML/).waitFor();
    await key('points').waitFor();
    await id('view-toml').click();
    await id('editor-toolbar').getByText(/B · TOML/).waitFor();
    await key('points').waitFor();
    await properties.click();
    await id('inspector-property-output').filter({ hasText: /B · TOML/ }).waitFor();
    await id('new-menu').click();
    await id('new-json').click();
    await dock.getByTestId('rton-index-panel').waitFor();
    await id('tab-1').click();
    await id('inspector-property-output').filter({ hasText: /B · TOML/ }).waitFor();
    assert.deepEqual(errors, []);
    console.log(engine.name() + ': RTON unified dock and sheet, editor history, export and format selection passed');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
