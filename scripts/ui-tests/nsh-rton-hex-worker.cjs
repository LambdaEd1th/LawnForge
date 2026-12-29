const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { dropFiles } = require('./parity-loaded-fixtures.cjs');
const { hexByteSelector } = require('./rton-hex-selectors.cjs');
const { openRtonFile } = require('./rton-mode.cjs');

async function observeSearches(page) {
  await page.addInitScript(() => {
    window.searches = [];
    window.Worker = class extends Worker {
      constructor(...args) {
        super(...args);
        this.addEventListener('message', event => {
          if (this.trace && window.holdReply) {
            event.stopImmediatePropagation();
            window.holdReply = false;
            window.releaseReply = () => this.dispatchEvent(new MessageEvent('message', { data: event.data }));
          }
        });
      }
      postMessage(message, transfer) {
        if (message.kind !== 'hex-search') return super.postMessage(message, transfer);
        if (!this.trace) {
          this.trace = { sizes: [], closed: false };
          window.searches.push(this.trace);
        }
        const bytes = message.request.source?.Bytes;
        const size = bytes?.byteLength ?? 0;
        const owned = bytes && transfer?.includes(bytes.buffer);
        super.postMessage(message, transfer);
        this.trace.sizes.push(bytes && (!owned || bytes.byteLength) ? 'copied' : size);
      }
      terminate() {
        if (this.trace) this.trace.closed = true;
        super.terminate();
      }
    };
  });
}

async function check(engine) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({ locale: 'en-US', reducedMotion: 'reduce', viewport: { width: 1440, height: 960 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await observeSearches(page);
    await page.goto(process.env.UI_TEST_URL);
    const id = name => page.getByTestId(name);
    await id('lawnforge-welcome').waitFor();
    const nav = id('lawnforge-nav-toggle');
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await id('lawnforge-nav-rton').click();
    await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
    const binary = Buffer.concat([Buffer.from('RTON'), Buffer.of(1, 0, 0, 0, 0xff), Buffer.from('DONE')]);
    const name = 'search.rton';
    await dropFiles(page, id('rton-workspace'), [{ name, buffer: binary, mimeType: 'application/octet-stream' }]);
    await openRtonFile(page, name);
    const grid = id('rton-hex-grid');
    await grid.locator(hexByteSelector(0)).click();
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${mod}+f`);
    const input = id('rton-hex-find-input').getByRole('textbox');
    const count = id('rton-hex-find-count');
    const matches = text => count.filter({ hasText: text }).waitFor();
    const traces = () => page.evaluate(() => window.searches);

    await input.fill('00');
    await matches('3 matches');
    // Delay a real reply until after a newer query has completed.
    await page.evaluate(() => { window.holdReply = true; });
    await input.fill('FF');
    await page.waitForFunction(() => Boolean(window.releaseReply));
    await input.fill('4F');
    await matches('2 matches');
    await page.evaluate(() => {
      window.releaseReply();
      return new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    });
    assert.match(await count.innerText(), /2 matches/);
    await input.fill('52 54');
    await matches(/1\s*\/\s*1/);
    assert.deepEqual(await traces(), [{ sizes: [binary.length, 0, 0, 0], closed: false }]);

    // Change the RTON magic. Searching raw bytes must work before the file is
    // valid again, and a replacement must never find the old header.
    await id('rton-hex-find-replacement').getByRole('textbox').fill('FA FB');
    await id('rton-hex-find-replace-all').click();
    await matches('No matches');
    await input.fill('FA FB');
    await matches(/1\s*\/\s*1|1 matches/);
    await id('rton-hex-find-close').click();
    await page.waitForFunction(() => window.searches.every(trace => trace.closed));
    assert.deepEqual(await traces(), [
      { sizes: [binary.length, 0, 0, 0], closed: true },
      { sizes: [binary.length, 0], closed: true },
    ]);

    // The first request to a fresh Worker may fail during initialization.
    // The next query needs the snapshot again, even without another edit.
    await page.context().route('**/pkg/rton_editor_worker_bg.wasm*',
      route => route.abort('failed'), { times: 1 });
    await grid.locator(hexByteSelector(0)).click();
    await page.keyboard.press(`${mod}+f`);
    await matches('Scan stopped');
    await input.fill('4F');
    await matches('2 matches');
    assert.deepEqual((await traces()).slice(2), [
      { sizes: [binary.length], closed: true },
      { sizes: [binary.length], closed: false },
    ]);

    // Tabs stay mounted. Inactive tabs must not hold the snapshot Worker.
    await id('rton-new-menu').click();
    await page.getByRole('menuitem', { name: 'New blank JSON file' }).click();
    await page.waitForFunction(() => window.searches.every(trace => trace.closed));
    await id('rton-workspace').getByRole('tab', { name: /search\.rton/ }).click();
    await matches('2 matches');
    assert.deepEqual((await traces()).slice(4), [{ sizes: [binary.length], closed: false }]);
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'Hex search snapshot, late replies, retries and tab lifetime OK');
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
