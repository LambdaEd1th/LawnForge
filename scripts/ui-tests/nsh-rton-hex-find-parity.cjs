// Keep search actions paired as the bottom panel reflows under the grid
// and inspector. Resizing must not remount the native text inputs.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { checkFindLayout } = require('./rton-find-layout.cjs');
const { chromium, webkit } = require('playwright');
const { hexByteSelector } = require('./rton-hex-selectors.cjs');
const { openRtonFile } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const desktop = { width: 1440, height: 960 };
const narrow = { width: 390, height: 844 };
const filename = 'find-empty.rton';
// RTON v1, empty object terminator, DONE. No external fixture needed.
const binary = Buffer.concat([Buffer.from('RTON'), Buffer.of(1, 0, 0, 0, 0xff), Buffer.from('DONE')]);

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ viewport: desktop, locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    const nav = page.getByTestId('lawnforge-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const workspace = page.getByTestId('rton-workspace');
    const picking = page.waitForEvent('filechooser');
    await workspace.getByTestId('rton-open-empty').click();
    await (await picking).setFiles({ name: filename, mimeType: 'application/octet-stream', buffer: binary });
    await openRtonFile(page, filename);

    const grid = workspace.getByTestId('rton-hex-grid');
    const inspector = workspace.getByTestId('rton-hex-inspector');
    const panel = workspace.getByTestId('rton-hex-find-bar');
    await inspector.waitFor();
    await grid.locator(hexByteSelector(0)).click();
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${mod}+f`);
    await panel.waitFor();
    await checkFindLayout(page, workspace, panel, 'desktop', engine.name(), 'hex');
    const search = panel.getByTestId('rton-hex-find-input');
    const input = search.getByRole('textbox');
    await input.fill('52 54');
    const field = await input.elementHandle();
    for (const [layout, screen] of [['tablet', { width: 860, height: 760 }], ['desktop', desktop],
      ['small', { width: 320, height: 640 }], ['narrow', narrow]]) {
      await page.setViewportSize(screen);
      await inspector.waitFor({ state: layout === 'desktop' ? 'visible' : 'hidden' });
      await checkFindLayout(page, workspace, panel, layout, engine.name(), 'hex');
      assert.ok(await field.evaluate(node => node.isConnected && node === document.activeElement),
        `${layout}: search keeps the same focused input`);
      assert.equal(await input.inputValue(), '52 54', `${layout}: search survives resize`);
    }
    // The app header, tabs and tool actions used to leave zero pixels for
    // bytes on a phone rotated into landscape. Type in the same input as
    // the panel adapts, then close it and verify navigation still works.
    for (const [width, height] of [[844, 390], [568, 320], [540, 320]]) {
      await page.setViewportSize({ width, height });
      await page.waitForFunction(() => {
        const list = document.querySelector('[data-testid="rton-hex-vertical-scroll"]');
        const bar = document.querySelector('[data-testid="rton-hex-find-bar"]')?.getBoundingClientRect();
        // Two landscape widths share a height. Wait for the centered panel
        // to reflect the new width before measuring its inputs and actions.
        return list?.clientHeight >= 30 && bar?.bottom <= window.innerHeight
          && Math.abs(bar.left - (window.innerWidth - bar.right)) <= 1;
      });
      assert.ok(await field.evaluate(node => node === document.activeElement), 'landscape retains query focus');
      await checkFindLayout(page, workspace, panel, 'landscape', engine.name(), 'hex');
    }
    await input.press('Enter');
    await workspace.getByTestId('rton-hex-summary-selection').filter({ hasText: /×2/ }).waitFor();
    await panel.getByTestId('rton-hex-find-close').click();
    await workspace.getByTestId('rton-editor-toolbar').waitFor();
    await page.waitForFunction(() => document.querySelector('[data-testid="rton-hex-vertical-scroll"]')?.clientHeight >= 30);
    await page.keyboard.press('ArrowRight');
    await workspace.getByTestId('rton-hex-summary-offset').filter({ hasText: /00000002/ }).waitFor();
    await workspace.getByTestId('rton-toggle-find').click();
    await input.waitFor();
    await page.setViewportSize(narrow);
    await field.dispose();
    await input.fill('0G');
    const count = panel.getByTestId('rton-hex-find-count');
    await count.filter({ hasText: /invalid|hex/i }).waitFor();
    for (const name of ['previous', 'next', 'replace', 'replace-all']) {
      assert.ok(await panel.getByTestId(`rton-hex-find-${name}`).isDisabled(), 'invalid HEX disables ' + name);
    }
    await input.fill('');
    await search.getByRole('textbox', { name: 'Search HEX', exact: true }).waitFor();
    await panel.getByRole('button', { name: 'HEX', exact: true }).waitFor();
    const matchCase = panel.getByTestId('rton-hex-find-case')
      .and(panel.getByRole('checkbox', { name: 'Case', exact: true }));
    assert.ok(await matchCase.isDisabled(), 'Case checkbox is disabled in HEX mode');
    await panel.getByRole('button', { name: 'ASCII', exact: true }).click();
    await search.getByRole('textbox', { name: 'Search ASCII', exact: true }).waitFor();
    assert.ok(await matchCase.isEnabled(), 'Case checkbox is enabled in ASCII mode');
    const checked = await matchCase.isChecked();
    await matchCase.click();
    await matchCase.and(panel.getByRole('checkbox', { checked: !checked })).waitFor();
    const close = panel.getByTestId('rton-hex-find-close')
      .and(panel.getByRole('button', { name: 'Close search panel', exact: true }));
    assert.equal(await close.locator('img, svg').count(), 1, 'close icon has its own accessible label');
    await close.press('Enter');
    await panel.waitFor({ state: 'hidden' });
    await page.waitForFunction(() => document.activeElement?.matches('[data-testid="rton-hex-grid"]'));
    assert.deepEqual(errors, [], 'no browser errors');
    console.log(`${engine.name()}: Hex Find / Replace keeps action pairs, placement and input focus through portrait and landscape resizing`);
  } finally {
    await browser.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
