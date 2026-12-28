// An existing document gets an Inspector index without an explicit Validate.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { rtonPicker, closeRtonFiles } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';

function binary(value) {
  const string = text => {
    const bytes = Buffer.from(text, 'ascii');
    assert.ok(bytes.length < 0x80);
    return Buffer.concat([Buffer.of(0x81, bytes.length), bytes]);
  };
  return Buffer.concat([
    Buffer.from('RTON\x01\0\0\0', 'binary'), string('value'), string(value), Buffer.of(0xff), Buffer.from('DONE'),
  ]);
}

function pak(name, contents) {
  const header = Buffer.alloc(8);
  header.writeUInt32LE(0xbac04ac0);
  const path = Buffer.from(name);
  const metadata = Buffer.alloc(12);
  metadata.writeUInt32LE(contents.length);
  return Buffer.concat([header, Buffer.of(0, path.length), path, metadata, Buffer.of(0x80), contents]);
}

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({
      locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, acceptDownloads: true,
    });
    const errors = [];
    let downloads = 0;
    page.on('pageerror', error => errors.push(error.message));
    page.on('download', () => downloads++);
    page.setDefaultTimeout(15_000);
    await page.addInitScript(() => {
      // Hold the actual worker job so edit/close races do not depend on timing.
      const gate = window.inspectorGate = { paused: false, held: [], completed: 0 };
      const NativeWorker = window.Worker;
      window.Worker = class extends NativeWorker {
        postMessage(message, ...args) {
          if (message.kind !== 'inspect') return super.postMessage(message, ...args);
          this.addEventListener('message', () => gate.completed++, { once: true });
          const send = () => super.postMessage(message, ...args);
          if (gate.paused) gate.held.push(send);
          else send();
        }
      };
    });
    await page.goto(url);

    const id = name => page.getByTestId(name);
    const app = id('rton-workspace');
    const sheet = id('rton-inspector-sheet');
    const dock = id('rton-inspector-dock');
    const inspector = dock.or(sheet);
    const panel = id('rton-index-panel');
    const tree = panel.getByTestId('rton-index-rows');
    const row = text => panel.getByTestId('rton-index-row').filter({ hasText: text });
    const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
    const hex = app.getByTestId('rton-hex-grid').filter({ visible: true });
    const route = async name => {
      const toggle = id('lawnforge-nav-toggle');
      await toggle.waitFor();
      if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
      await id('lawnforge-sidebar').getByRole('button', { name, exact: true }).click();
    };
    const tab = name => app.getByRole('tab', { name, exact: true });
    const close = async () => {
      await inspector.getByTestId('rton-close-index').click();
      await inspector.waitFor({ state: 'hidden' });
    };
    const choose = async (button, name, data) => {
      const request = page.waitForEvent('filechooser');
      await button.click();
      await (await request).setFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(data) });
    };
    const load = async (name, data) => {
      await choose(await rtonPicker(page), name, data);
      await id('rton-files').getByRole('button', { name, exact: true }).click();
      await tab(name).waitFor();
      await closeRtonFiles(page);
    };
    const inspect = async (validate = false) => {
      if (validate) {
        const wasDocked = await dock.isVisible();
        await id('rton-quick-check').click();
        await id('rton-feedback').filter({ hasText: 'Document parsed successfully' }).waitFor();
        assert.equal(await sheet.count(), 0, 'validation never presents a sheet');
        assert.equal(await dock.isVisible(), wasDocked, 'validation preserves the dock setting');
      }
      if (!await dock.isVisible()) await id('rton-toggle-outline').click();
      await inspector.waitFor();
      assert.equal(await inspector.count(), 1, 'only one inspector mounts at a time');
      await panel.waitFor();
    };
    const indexed = async marker => {
      await tree.waitFor();
      await row(marker).waitFor();
    };
    const emptyIndex = async () => {
      await panel.getByTestId('rton-refresh-index').waitFor();
      assert.equal(await tree.count(), 0);
    };
    const completed = () => page.evaluate(() => window.inspectorGate.completed);
    const afterCompletion = async before => {
      await page.waitForFunction(value => window.inspectorGate.completed > value, before);
      await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    };
    const pause = () => page.evaluate(() => { window.inspectorGate.paused = true; });
    const held = () => page.waitForFunction(() => window.inspectorGate.held.length === 1);
    const release = () => page.evaluate(() => {
      window.inspectorGate.paused = false;
      window.inspectorGate.held.shift()();
    });

    await route('RTON Editor');
    await load('direct.json', '{"value":"text_auto_marker"}');
    await editor.waitFor();
    await inspect();
    await indexed('text_auto_marker');
    await close();

    await load('direct.rton', binary('binary_auto_marker'));
    await hex.waitFor();
    await inspect();
    await indexed('binary_auto_marker');
    await close();

    await route('PAK Archive');
    await choose(id('archive-open'), 'index-fixture.pak', pak('handoff.rton', binary('archive_auto_marker')));
    await id('archive-file-row').and(id('pak-workspace').getByRole('button', { name: 'handoff.rton', exact: true })).dblclick();
    await tab('handoff.rton').waitFor();
    await hex.waitFor();
    await inspect();
    await indexed('archive_auto_marker');
    await close();
    assert.equal(downloads, 0, 'archive open hands off directly without a download');

    const beforeInvalid = await completed();
    await load('broken.json', '{"broken_source":');
    await editor.getByText(/broken_source/).waitFor();
    await afterCompletion(beforeInvalid);
    await page.setViewportSize({ width: 900, height: 760 });
    await inspect();
    await emptyIndex();
    await id('rton-refresh-index').click();
    await sheet.getByTestId('rton-inspector-validation-error').waitFor();
    await close();
    await page.setViewportSize({ width: 1440, height: 960 });
    await editor.getByText(/broken_source/).waitFor();

    await pause();
    await load('stale.json', '{"value":"stale_auto_marker"}');
    await held();
    await editor.click({ position: { x: 120, y: 13 } });
    const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${modifier}+a`);
    await page.keyboard.insertText('{"value":"edited_marker"}');
    await editor.getByText(/edited_marker/).waitFor();
    await inspect();
    await emptyIndex();
    const beforeStale = await completed();
    await release();
    await afterCompletion(beforeStale);
    await emptyIndex();
    await close();
    await inspect(true);
    await indexed('edited_marker');
    assert.equal(await row('stale_auto_marker').count(), 0);
    await close();

    await pause();
    await load('closed.json', '{"value":"closed_marker"}');
    await held();
    await app.getByRole('button', { name: 'Close tab closed.json', exact: true }).click();
    await tab('closed.json').waitFor({ state: 'hidden' });
    await load('survivor.json', '{"value":"survivor_marker"}');
    await editor.getByText(/survivor_marker/).waitFor();
    assert.equal(await page.evaluate(() => window.inspectorGate.held.length), 1, 'at most one automatic job reaches the worker');
    await release();
    await inspect();
    await indexed('survivor_marker');
    assert.equal(await row('closed_marker').count(), 0);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()} RTON auto index: text, binary, PAK handoff, invalid source, edit and close races passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
