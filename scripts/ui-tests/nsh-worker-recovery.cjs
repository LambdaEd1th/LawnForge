const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { dropFiles, loadedFixtures } = require('./loaded-fixtures.cjs');

const tools = [
  ['smf', 'smf_worker'],
  ['wem', 'wem_audio_worker'],
  ['compiled-text', 'compiled_text_worker'],
  ['rsb-patch', 'rsb_patch_worker'],
  ['rsb', 'rsb_preview_worker'],
];

async function check(browser, slug, moduleName, fixture) {
  const page = await browser.newPage({
    viewport: { width: 1440, height: 960 }, locale: 'en-US', reducedMotion: 'reduce',
  });
  page.setDefaultTimeout(15_000);
  const id = key => page.getByTestId(key);
  const target = id(fixture.testId);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    const entry = `/${slug}/worker/${slug}-worker.js`;
    await page.addInitScript(entry => {
      const trace = window.recovery = { starts: 0, sent: 0, replies: [], versions: [] };
      window.Worker = class extends Worker {
        constructor(url, options) {
          super(url, options);
          this.observed = new URL(url, document.baseURI).pathname.endsWith(entry);
          if (!this.observed) return;
          trace.versions.push(new URL(url, document.baseURI).searchParams.get('v'));
          trace.starts++;
          this.addEventListener('message', event => trace.replies.push(event.data.ok));
          this.addEventListener('error', () => trace.replies.push('load'));
        }
        postMessage(...args) {
          if (this.observed) trace.sent++;
          super.postMessage(...args);
        }
      };
    }, entry);
    // Each failure must settle one operation. Only the next user action may
    // retry. A rejected import and a failed outer Worker are different paths.
    const failures = [`**/pkg/${moduleName}.js*`, `**/pkg/${moduleName}_bg.wasm*`];
    const requested = new Set();
    const revisions = [];
    page.context().on('request', request => {
      const url = new URL(request.url());
      if (url.pathname.endsWith('/' + moduleName + '.js') || url.pathname.endsWith('/' + moduleName + '_bg.wasm')) {
        requested.add(url.pathname.split('/').pop());
        revisions.push(url.searchParams.get('v'));
      }
    });
    const checkEntry = slug === 'rsb' || slug === 'smf';
    if (checkEntry) failures.unshift(`**${entry}*`);
    for (const pattern of failures) {
      await page.context().route(pattern, route => route.abort('failed'), { times: 1 });
    }

    await page.goto(process.env.UI_TEST_URL);
    await id('lawnforge-welcome').waitFor();
    const toggle = id('lawnforge-nav-toggle');
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('lawnforge-nav-' + slug).click();
    await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
    await id('workspace-launch').filter({ visible: true }).waitFor();
    const packet = page.getByRole('row', { name: 'Preview_Wide', exact: true });
    if (slug === 'rsb') {
      await dropFiles(page, target, [process.env.RSB_PTX_PREVIEW_FIXTURE_PATH]);
      await packet.waitFor();
    } else if (slug === 'compiled-text') {
      await dropFiles(page, target, fixture.files);
      await id('compiled-editor-1').waitFor();
      await target.locator('[data-testid="compiled-seed"]:visible input').fill('recovery');
    }

    const expected = checkEntry ? ['load', false, false, true] : [false, false, true];
    for (let i = 0; i < expected.length; i++) {
      if (slug === 'rsb') await packet.dblclick();
      else if (slug === 'compiled-text') await id('compiled-process').filter({ visible: true }).click();
      else await dropFiles(page, target, fixture.files);
      await page.waitForFunction(n => window.recovery.replies.length >= n, i + 1);
      const trace = await page.evaluate(() => window.recovery);
      assert.deepEqual(trace.replies, expected.slice(0, i + 1), slug);
      assert.equal(trace.sent, i + 1, `${slug} must not replay requests`);
      assert.equal(trace.starts, checkEntry && i > 0 ? 2 : 1, slug);
    }
    if (slug === 'rsb') await page.getByRole('row', { name: /^wide\.ptx$/i }).waitFor();
    else if (slug !== 'compiled-text') {
      await target.getByText(fixture.name, { exact: true }).filter({ visible: true }).first().waitFor();
    }
    if (slug === 'smf' || slug === 'wem') {
      // A rejected file is a successful round trip, not a broken connection.
      const name = slug === 'smf' ? 'invalid.smf' : 'invalid.bin';
      const detail = slug === 'smf' ? /invalid SMF signature/ : /Unrecognized audio format/;
      await dropFiles(page, target, [{ name, mimeType: 'application/octet-stream', buffer: Buffer.from('invalid') }]);
      await target.getByText(detail).first().waitFor();
      await target.getByText(fixture.name, { exact: true }).filter({ visible: true }).first().waitFor();
      const trace = await page.evaluate(() => window.recovery);
      assert.deepEqual(trace.replies, [...expected, true]);
      assert.equal(trace.starts, checkEntry ? 2 : 1);
    }
    const versions = await page.evaluate(() => window.recovery.versions);
    assert.match(versions[0], /^[0-9a-f]{16}$/);
    assert.deepEqual(requested, new Set([moduleName + '.js', moduleName + '_bg.wasm']));
    assert.deepEqual([...new Set([...versions, ...revisions])], [versions[0]]);
    assert.deepEqual(errors, []);
    console.log(browser.browserType().name(), slug, 'Worker recovery OK');
  } finally {
    await page.close();
  }
}

(async () => {
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT);
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch();
    try {
      for (const [slug, moduleName] of tools) await check(browser, slug, moduleName, fixtures.get(slug));
    } finally {
      await browser.close();
    }
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
