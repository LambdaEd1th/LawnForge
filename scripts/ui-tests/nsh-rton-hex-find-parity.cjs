// The legacy Hex Find panel belongs below both the byte grid and its
// inspector, and wraps into four rows at a 390px window.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { hexByteSelector } = require('./rton-hex-selectors.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const desktop = { width: 1440, height: 960 };
const narrow = { width: 390, height: 844 };
const filename = 'find-empty.rton';
// RTON v1, empty object terminator, DONE. No external fixture needed.
const binary = Buffer.concat([Buffer.from('RTON'), Buffer.of(1, 0, 0, 0, 0xff), Buffer.from('DONE')]);

function near(actual, expected, message) {
  assert.ok(Math.abs(actual - expected) <= 1, `${message}: expected ${expected}px, got ${actual}px`);
}

const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const center = box => box.y + box.height / 2;

async function box(locator) {
  await locator.waitFor();
  const bounds = await locator.boundingBox();
  assert.ok(bounds, `${locator} has a visible bounding box`);
  return bounds;
}

function row(label, ...boxes) {
  for (const [index, item] of boxes.entries()) {
    near(center(item), center(boxes[0]), `${label}: center of item ${index + 1}`);
    if (index > 0) assert.ok(item.x > right(boxes[index - 1]), `${label}: item ${index + 1} follows its neighbor`);
  }
}

async function checkGeometry(page, workspace, panel, layout, engine) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  const names = ['mode-hex', 'mode-ascii', 'input', 'previous', 'next', 'case', 'replacement',
    'replace', 'replace-all', 'count', 'close'];
  const [bar, grid, ...controls] = await Promise.all([
    box(panel), box(workspace.getByTestId('rton-hex-grid')),
    ...names.map(name => box(panel.getByTestId(`rton-hex-find-${name}`))),
  ]);
  const [hex, ascii, search, previous, next, matchCase, replaceField, replace, all, status, close] = controls;
  if (screenshots) {
    await page.screenshot({ path: join(screenshots, `rton-hex-find-${engine}-${layout}.png`), animations: 'disabled' });
    console.log(`${engine}/${layout} ${JSON.stringify({ bar, gridBottom: bottom(grid), search, replaceField, close })}`);
  }
  // Check this before looking for the wrapper or measuring individual
  // controls so a top-docked panel fails with a placement-specific error.
  near(bar.y, bottom(grid), `${layout}: panel directly follows the byte grid`);
  const body = await box(workspace.getByTestId('rton-hex-body'));
  const editor = await box(workspace.getByTestId('rton-hex'));
  near(bar.y, bottom(body), `${layout}: panel directly follows the whole Hex body`);
  near(bar.x, body.x, `${layout}: panel starts at the body edge`);
  near(right(bar), right(body), `${layout}: panel covers the body width`);
  near(bottom(bar), bottom(editor), `${layout}: panel is docked at the editor bottom`);
  for (const field of [search, replaceField]) near(field.height, 40, `${layout}: search/replace field height`);
  for (const control of [hex, ascii, previous, next, replace, all, close]) {
    near(control.height, 28, `${layout}: compact button height`);
  }
  near(close.width, 28, `${layout}: icon-only close hit width`);
  near(hex.x - bar.x, 10, `${layout}: left inset`);
  near(right(bar) - right(close), 10, `${layout}: close aligned to right inset`);
  near(ascii.x - right(hex), 4, `${layout}: mode pair gap`);
  near(search.x - right(ascii), 6, `${layout}: gap after the mode pair`);
  if (layout === 'narrow') {
    row('narrow mode/search row', hex, ascii, search);
    row('narrow navigation row', previous, next, matchCase);
    row('narrow replacement row', replaceField, replace, all);
    row('narrow status row', status, close);
    for (const [before, after] of [[search, previous], [previous, replaceField], [replaceField, close]]) {
      near(after.y - bottom(before), 6, 'narrow: gap between adjacent rows');
    }
    near(right(bar) - right(search), 10, 'narrow: search field expands to the right inset');
    near(right(bar) - right(all), 10, 'narrow: replacement field expands to fill its row');
    near(bar.height, 171, 'narrow: four-row panel height');
  } else {
    row('desktop: one row', hex, ascii, search, previous, next, matchCase, replaceField, replace, all, status, close);
    for (const field of [search, replaceField]) near(field.width, 260, 'desktop: capped field width');
    near(bar.height, 57, 'desktop: single-row panel height');
  }
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ viewport: desktop, locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    const nav = page.getByTestId('toolkit-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await page.getByTestId('toolkit-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const workspace = page.getByTestId('rton-workspace');
    const picking = page.waitForEvent('filechooser');
    await workspace.getByTestId('rton-open-empty').click();
    await (await picking).setFiles({ name: filename, mimeType: 'application/octet-stream', buffer: binary });
    const files = page.getByTestId('rton-file-sheet');
    await files.getByRole('button', { name: filename, exact: true }).click();
    await files.getByTestId('rton-close-files').click();
    await files.waitFor({ state: 'hidden' });

    const grid = workspace.getByTestId('rton-hex-grid');
    const inspector = workspace.getByTestId('rton-hex-inspector');
    const panel = workspace.getByTestId('rton-hex-find-bar');
    await inspector.waitFor();
    await grid.locator(hexByteSelector(0)).click();
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${mod}+f`);
    await panel.waitFor();
    await checkGeometry(page, workspace, panel, 'desktop', engine.name());
    await page.setViewportSize(narrow);
    await inspector.waitFor({ state: 'hidden' });
    await checkGeometry(page, workspace, panel, 'narrow', engine.name());

    const search = panel.getByTestId('rton-hex-find-input');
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
    assert.equal((await close.textContent()).replace(/[\u2066-\u2069]/g, '').trim(), '×');
    await close.press('Enter');
    await panel.waitFor({ state: 'hidden' });
    await page.waitForFunction(() => document.activeElement?.matches('[data-testid="rton-hex-grid"]'));
    assert.deepEqual(errors, [], 'no browser errors');
    console.log(`${engine.name()}: Hex Find / Replace preserves Dioxus placement, wrapping and controls`);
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
