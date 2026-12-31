const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { dirname, join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { dropFiles, loadedFixtures, openLoadedFixture } = require('./loaded-fixtures.cjs');

async function check(engine, fixtures) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, locale: 'en-US', reducedMotion: 'reduce',
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    // Observe the native transfer list. A copied buffer in the transfer
    // list leaves the original payload attached and costs another clone.
    await page.addInitScript(() => {
      const events = window.archiveEvents = [];
      const sessions = window.pakSessions = [];
      window.Worker = class extends Worker {
        constructor(url, options) {
          super(url, options);
          this.archive = String(url).includes('/archive-worker.js');
          if (this.archive) {
            window.currentArchiveWorker = this;
            events.push('start');
          }
        }
        postMessage(message, transfer) {
          if (!this.archive) return super.postMessage(message, transfer);
          const { payload, kind } = message.request;
          const direct = transfer?.length === 1 && transfer[0] === payload.buffer;
          const size = payload.byteLength;
          const session = /^(open-pak|save-pak)\/(\d+)$/.exec(kind);
          if (session) sessions.push([session[1], session[2]]);
          if (kind === 'close-pak') {
            const id = new DataView(payload.buffer, payload.byteOffset, size).getBigUint64(0, true);
            sessions.push([kind, String(id)]);
          }
          super.postMessage(message, transfer);
          const task = session?.[1] ?? kind;
          events.push(direct && size && !payload.byteLength ? task : 'copied');
          // Simulate a load error before the first job can complete.
          if (events.length === 2) {
            queueMicrotask(() => {
              this.dispatchEvent(new ErrorEvent('error', { message: 'retry-worker' }));
              this.terminate();
            });
          }
        }
      };
    });
    const id = key => page.getByTestId(key);
    const events = () => page.evaluate(() => window.archiveEvents);
    const navigate = async slug => {
      const toggle = id('lawnforge-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
      await id('lawnforge-nav-' + slug).click();
      await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
    };
    await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
    await id('lawnforge-welcome').waitFor();
    await navigate('pak');
    assert.deepEqual(await events(), [], 'archive worker starts on demand');
    const pak = fixtures.get('pak');
    await dropFiles(page, id(pak.testId), pak.files);
    const status = id('archive-status');
    await status.filter({ hasText: 'retry-worker' }).waitFor();

    // A fetch failure reaches the worker's own catch block instead of
    // Worker.onerror. The next attempt must not reuse a rejected import.
    await page.context().route('**/archive/worker/pkg/archive_worker.js*',
      route => route.abort('failed'), { times: 1 });
    await dropFiles(page, id(pak.testId), pak.files);
    await status.filter({ hasText: 'Could not open sample.pak', hasNotText: 'retry-worker' }).waitFor();
    await openLoadedFixture(page, 'pak', pak);
    await navigate('bnk');
    await openLoadedFixture(page, 'bnk', fixtures.get('bnk'));
    await navigate('dzip');
    await openLoadedFixture(page, 'dzip', fixtures.get('dzip'));
    const opened = ['start', 'open-pak', 'start', 'open-pak', 'open-pak', 'open-bnk', 'dzip'];
    assert.deepEqual(await events(), opened);
    await id('dzip-workspace').getByTestId('document-tab-close').click();
    await id('archive-open').waitFor();
    await page.waitForFunction(count => window.archiveEvents.length > count, opened.length);
    assert.deepEqual(await events(), [...opened, 'dzip'], 'closing a tab releases its worker session');
    await navigate('pak');
    const closePak = id(pak.testId).getByTestId('document-tab-close');
    await closePak.click();
    await id('archive-open').waitFor();

    // A valid short last slot may contain extra zero padding. Reuse keeps it
    // byte for byte. The canonical fallback after a restart drops the padding.
    const canonical = await readFile(join(dirname(pak.files[0]), 'xbox360.pak'));
    const padded = Buffer.concat([canonical, Buffer.alloc(47)]);
    const name = 'cached.pak';
    await openLoadedFixture(page, 'pak', {
      ...pak, name, files: [{ name, mimeType: 'application/octet-stream', buffer: padded }],
    });
    const save = async () => {
      const pending = page.waitForEvent('download');
      await id('archive-quick-save').click();
      const file = await pending;
      assert.equal(file.suggestedFilename(), name);
      return readFile(await file.path());
    };
    assert.deepEqual(await save(), padded);
    await page.evaluate(() => {
      const worker = window.currentArchiveWorker;
      worker.dispatchEvent(new ErrorEvent('error', { message: 'discard-cache' }));
      worker.terminate();
    });
    assert.deepEqual(await save(), canonical);
    await closePak.click();
    await id('archive-open').waitFor();
    await page.waitForFunction(() => window.archiveEvents.at(-1) === 'close-pak');
    const sessions = await page.evaluate(() => window.pakSessions.slice(-4));
    const source = sessions[0][1];
    assert.deepEqual(sessions, [
      ['open-pak', source], ['save-pak', source], ['save-pak', source], ['close-pak', source],
    ]);
    assert.deepEqual((await events()).slice(-5), ['open-pak', 'save-pak', 'start', 'save-pak', 'close-pak']);
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'archive worker recovery, transfers, PAK reuse, fallback and session release: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT || 'target');
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine, fixtures);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
