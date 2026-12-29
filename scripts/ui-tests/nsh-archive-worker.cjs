const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { dropFiles, loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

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
      window.Worker = class extends Worker {
        constructor(url, options) {
          super(url, options);
          this.archive = String(url).includes('/archive-worker.js');
          if (this.archive) events.push('start');
        }
        postMessage(message, transfer) {
          if (!this.archive) return super.postMessage(message, transfer);
          const { payload, kind } = message.request;
          const direct = transfer?.length === 1 && transfer[0] === payload.buffer;
          const size = payload.byteLength;
          super.postMessage(message, transfer);
          events.push(direct && size && !payload.byteLength ? kind : 'copied');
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
    await openLoadedFixture(page, false, 'pak', pak);
    await navigate('bnk');
    await openLoadedFixture(page, false, 'bnk', fixtures.get('bnk'));
    await navigate('dzip');
    await openLoadedFixture(page, false, 'dzip', fixtures.get('dzip'));
    const opened = ['start', 'open-pak', 'start', 'open-pak', 'open-pak', 'open-bnk', 'dzip'];
    assert.deepEqual(await events(), opened);
    await id('dzip-workspace').getByTestId('document-tab-close').click();
    await id('archive-open').waitFor();
    await page.waitForFunction(count => window.archiveEvents.length > count, opened.length);
    assert.deepEqual(await events(), [...opened, 'dzip'], 'closing a tab releases its worker session');
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'archive worker lazy load, retry, shared connection, transfers and close: OK');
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
