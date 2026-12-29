// Resize without refocusing. An input recreated with the same value still
// loses its selection, native undo stack and any ongoing composition.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');
const { loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const fields = {
  pam: 'pam-sprite-name', pak: 'archive-search', dzip: 'archive-search',
  newton: 'newton-record-search', bnk: 'bnk-search', 'rsb-patch': 'rsb-patch-search',
  'crypt-data': 'crypt-key-field', rsb: 'rsb-file-search',
};

async function check(engine, fixtures) {
  const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, locale: 'en-US', reducedMotion: 'reduce',
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    const id = key => page.getByTestId(key);
    await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
    await id('lawnforge-welcome').waitFor();
    for (const [slug, key] of Object.entries(fields)) {
      const toggle = id('lawnforge-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
      await id('lawnforge-nav-' + slug).click();
      await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
      await openLoadedFixture(page, false, slug, fixtures.get(slug));
      if (slug === 'bnk') await id('bnk-section').nth(1).click();
      const field = id(key).locator('input').or(id(key).and(page.locator('input')));
      const original = await field.inputValue();
      await field.fill('ac');
      await field.press('ArrowLeft');
      const before = await field.elementHandle();
      for (const width of [1439, 1440]) {
        await page.setViewportSize({ width, height: 960 });
        await page.waitForFunction(width =>
          document.querySelector('[data-testid="lawnforge-shell"]').getBoundingClientRect().width === width,
          width);
        await page.evaluate(() => new Promise(resolve =>
          requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))));
        assert.ok(await field.evaluate((el, prev) =>
          el === prev && document.activeElement === el && el.selectionStart === 1, before), slug);
      }
      await page.keyboard.type('b');
      assert.equal(await field.inputValue(), 'abc', slug);
      if (slug === 'pam') {
        await field.press('Tab');
        await id('pam-undo').click();
        assert.equal(await field.inputValue(), original);
        await id('pam-redo').click();
        assert.equal(await field.inputValue(), 'abc');
        // Crossing the dock-to-overlay breakpoint must preserve pending text
        // even when the compact layout hides the inspector.
        await field.fill('unsubmitted');
        await page.setViewportSize({ width: 660, height: 880 });
        await id('pam-properties-panel').waitFor({ state: 'hidden' });
        await page.setViewportSize({ width: 1440, height: 960 });
        await id('pam-properties-panel').waitFor();
        assert.equal(await field.inputValue(), 'unsubmitted');
      }
      await before.dispose();
    }
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'workspace resize preserves focus, caret, drafts and undo');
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
