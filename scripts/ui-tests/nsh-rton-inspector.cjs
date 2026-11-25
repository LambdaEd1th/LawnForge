// Browse the structured inspection index without changing the code editor.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const documentText = '{\n  "nested": {"leaves":["deep token"]},\n  "emoji":"😀", "dup":"first_unique", "dup":"second_unique"\n}\n';

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, acceptDownloads: true });
    const errors = [], workers = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('worker', worker => workers.push(worker.url()));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const app = id('rton-workspace');
    const toolbar = id('tool-drawer-panel').filter({ visible: true });
    const action = name => toolbar.getByTestId(name);
    const handle = app.getByTestId('tool-drawer-handle');
    const sheet = id('rton-inspector-sheet');
    const index = id('rton-index-panel');
    const tab = name => app.getByRole('tab', { name, exact: true });
    const editor = () => app.locator('[data-testid^="rton-code-editor-"]:visible');
    const query = () => index.getByRole('textbox', { name: 'Search', exact: true });
    const result = token => index.getByTestId('rton-index-match').filter({ hasText: token });
    const summary = text => index.getByTestId('rton-index-search-summary').filter({ hasText: text });
    const scrollToEnd = async list => {
      await list.waitFor();
      assert.ok(await list.evaluate(node => {
        node.scrollTop = node.scrollHeight;
        return node.scrollTop > 0;
      }), 'the virtual list has offscreen rows');
    };

    await id('toolkit-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const openToolbar = async () => {
      if (!await toolbar.isVisible()) await handle.click();
      await toolbar.waitFor();
    };
    const load = async (name, text) => {
      const empty = app.getByTestId('rton-open-empty');
      let picker = empty;
      if (!await empty.isVisible()) {
        await openToolbar();
        picker = action('rton-open');
      }
      const pending = page.waitForEvent('filechooser');
      await picker.click();
      await (await pending).setFiles({ name, mimeType: 'application/json', buffer: Buffer.from(text) });
      await id('rton-files').getByRole('button', { name, exact: true }).click();
      await tab(name).waitFor();
      await id('rton-close-files').click();
      await editor().waitFor();
    };
    const inspect = async label => {
      await openToolbar();
      await toolbar.getByRole('button', { name: label, exact: true }).click();
      await sheet.getByTestId('rton-inspector-index-tab').click();
      await index.waitFor();
      await index.getByTestId('rton-index-count').waitFor();
      await toolbar.waitFor({ state: 'hidden' });
    };
    const closeInspector = async () => {
      await sheet.getByTestId('rton-close-index').click();
      await sheet.waitFor({ state: 'hidden' });
    };
    const save = async expected => {
      await openToolbar();
      const pending = page.waitForEvent('download');
      await action('rton-save').click();
      const download = await pending;
      assert.equal(download.suggestedFilename(), expected);
      return readFile(await download.path(), 'utf8');
    };

    await load('inspected.json', documentText);
    const originalEditor = await editor().elementHandle();
    await inspect('Validate');
    const mountedSearch = await query().elementHandle();
    await query().fill('nested.leaves[0]');
    await result('deep token').getByText('$.nested.leaves[0]', { exact: true }).waitFor();
    assert.ok(await query().evaluate((node, previous) => node === previous, mountedSearch), 'live results do not remount the query input');
    await query().fill('does_not_exist');
    await summary('No matches').waitFor();
    await query().fill('first_unique');
    await query().fill('SECOND_UNIQUE');
    await result('second_unique').waitFor();
    assert.equal(await result('first_unique').count(), 0, 'an older query does not replace the latest results');
    await closeInspector();

    await load('many.json', JSON.stringify(Object.fromEntries(
      Array.from({ length: 320 }, (_, number) => [`entry${number}`, 'only_other']),
    )));
    await inspect('Inspector');
    assert.equal(await query().inputValue(), '', 'search text belongs to its document tab');
    const rows = index.getByTestId('rton-index-rows');
    await scrollToEnd(rows);
    await rows.getByRole('button', { name: 'entry319', exact: true }).waitFor();
    await query().fill('only_other');
    await summary('Showing first 256 matches').waitFor();
    const hits = index.getByTestId('rton-index-matches');
    await scrollToEnd(hits);
    await hits.getByRole('button', { name: '$.entry255', exact: true }).waitFor();
    await id('rton-index-clear').click();
    await index.getByTestId('rton-index-rows').waitFor();
    assert.equal(await query().inputValue(), '');
    await closeInspector();

    await tab('inspected.json').click();
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')?.getBoundingClientRect().width === 280);
    await inspect('Inspector');
    assert.equal(await query().inputValue(), 'SECOND_UNIQUE');
    const hit = result('second_unique');
    await hit.getByText('$.dup', { exact: true }).waitFor();
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: resolve(screenshots, `nsh-${engine.name()}-rton-inspector-mobile.png`), animations: 'disabled' });
    }
    await hit.and(index.getByRole('button', { name: '$.dup', exact: true })).click();
    await sheet.waitFor({ state: 'hidden' });
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    assert.ok(await editor().evaluate((node, previous) => node === previous, originalEditor), 'source navigation uses the existing editor');
    await page.keyboard.insertText(' ');
    const position = documentText.lastIndexOf('"dup"');
    assert.equal(await save('inspected.json'), documentText.slice(0, position) + ' ' + documentText.slice(position),
      'caret lands at the second duplicate key, after the non-BMP character');
    assert.ok(workers.some(url => url.endsWith('/assets/rton/worker/rton-worker-runtime.js')));
    assert.deepEqual(errors, []);
    console.log(`${engine.name()} RTON Inspector: structured/path search, bounded results, per-tab state and compact UTF-16 jump passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
