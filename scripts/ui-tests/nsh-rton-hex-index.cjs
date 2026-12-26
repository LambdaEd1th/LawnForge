// The binary Inspector must locate the original tag, not the search text's
// spelling in the file or the first property with the same name.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { hexAddress, hexByteSelector, hexCellsSelector } = require('./rton-hex-selectors.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;

function string(value) {
  const bytes = Buffer.from(value, 'ascii');
  let remainder = bytes.length;
  const length = [];
  while (remainder >= 0x80) {
    length.push((remainder & 0x7f) | 0x80);
    remainder >>>= 7;
  }
  length.push(remainder);
  return Buffer.concat([Buffer.from([0x81, ...length]), bytes]);
}

const token = 'desired_second_value';
// Vary the printable bytes so a recycled glyph must actually change text,
// regardless of whether the scroll distance lines up with a repeated word.
const padding = Buffer.alloc(48 * 1024);
let seed = 0x12345;
for (let i = 0; i < padding.length; i++) {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  padding[i] = 0x41 + (seed >>> 24) % 26;
}
const prefix = Buffer.concat([
  Buffer.from('RTON\x01\0\0\0', 'binary'),
  string('padding'), string(padding.toString('ascii')),
  string('duplicate'), string('different_first_value'),
  string('duplicate'), Buffer.of(0x85), string('leaf'),
]);
const offset = prefix.length;
const binary = Buffer.concat([prefix, string(token), Buffer.of(0xff, 0xff), Buffer.from('DONE')]);

async function checkRecycledCells(page, grid, status) {
  const scroller = grid.getByTestId('rton-hex-vertical-scroll');
  const selectors = { hex: hexCellsSelector(), ascii: hexCellsSelector('ascii') };
  const before = await scroller.evaluateHandle((root, selectors) => {
    return new Map(Object.values(selectors).flatMap(selector => [...root.querySelectorAll(selector)]).map(cell => [
      cell, { label: cell.getAttribute('aria-label'), glyph: cell.firstElementChild, text: cell.textContent },
    ]));
  }, selectors);
  const scrollNode = await scroller.elementHandle();
  let recycled;
  try {
    // Skip several full viewports so none of the old byte addresses remains
    // visible. The same cell and its glyph should gain new data in each pane.
    await scroller.evaluate(node => { node.scrollTop = node.clientHeight * 8; });
    const observed = await page.waitForFunction(({ before, root, selectors }) => {
      const bounds = root.getBoundingClientRect();
      const result = {};
      for (const [pane, selector] of Object.entries(selectors)) {
        for (const cell of root.querySelectorAll(selector)) {
          const previous = before.get(cell);
          const label = cell.getAttribute('aria-label');
          if (!previous?.label || !label || label === previous.label || cell.textContent === previous.text
            || !previous.glyph || cell.firstElementChild !== previous.glyph) continue;
          const rect = cell.getBoundingClientRect();
          if (rect.height > 0 && rect.top >= bounds.top && rect.bottom <= bounds.bottom) {
            result[pane] = Number.parseInt(label, 16);
            break;
          }
        }
      }
      return result.hex !== undefined && result.ascii !== undefined ? result : false;
    }, { before, root: scrollNode, selectors });
    recycled = await observed.jsonValue();
    await observed.dispose();
  } finally {
    await before.dispose();
    await scrollNode.dispose();
  }

  for (const [pane, current] of Object.entries(recycled)) {
    const raw = binary[current];
    const hex = raw.toString(16).toUpperCase().padStart(2, '0');
    const ascii = String.fromCharCode(raw);
    const cell = grid.locator(hexByteSelector(current, pane));
    assert.equal((await cell.textContent()).trim(), pane === 'hex' ? hex : ascii);
    await cell.click();
    await expectHexStatus(status, current, hex);
    await page.keyboard.press('Control+c');
    await page.waitForFunction(value => window.rtonHexCopied === value, pane === 'hex' ? hex : ascii);
  }
}

async function expectHexStatus(status, offset, byte) {
  await status.getByTestId('rton-hex-summary-offset').filter({ hasText: `Offset ${hexAddress(offset)}` }).waitFor();
  await status.getByTestId('rton-hex-summary-value').filter({ hasText: `Value 0x${byte}` }).waitFor();
}

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({
      locale: 'en-US', colorScheme: 'dark', viewport: { width: 390, height: 844 }, acceptDownloads: true,
    });
    await page.addInitScript(() => {
      // NSH tries the synchronous copy command first during a key press.
      // Force the browser API fallback so both engines use a test clipboard.
      const execCommand = document.execCommand;
      document.execCommand = function (command, ...args) {
        return command === 'copy' ? false : execCommand.call(this, command, ...args);
      };
      Object.defineProperty(navigator.clipboard, 'writeText', {
        async value(text) { window.rtonHexCopied = text; },
      });
    });
    page.setDefaultTimeout(15_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const id = name => page.getByTestId(name);
    const app = id('rton-workspace');
    const sheet = id('rton-inspector-sheet');
    const panel = id('rton-index-panel');
    const grid = id('rton-hex-grid');
    const selector = hexByteSelector(offset);
    const byte = grid.locator(selector);
    const status = id('rton-hex-status');
    const toolbar = id('tool-drawer-panel').filter({ visible: true });
    const openToolbar = async () => {
      if (!await toolbar.isVisible()) await app.getByTestId('tool-drawer-handle').click();
      await toolbar.waitFor();
    };

    await page.goto(url);
    await id('lawnforge-nav-toggle').click();
    await id('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const chooser = page.waitForEvent('filechooser');
    await app.getByTestId('rton-open-empty').click();
    await (await chooser).setFiles({ name: 'raw-offset.rton', mimeType: 'application/octet-stream', buffer: binary });
    await id('rton-files').getByRole('button', { name: 'raw-offset.rton', exact: true }).click();
    await grid.waitFor();
    await page.keyboard.press('Escape');
    await id('rton-file-sheet').waitFor({ state: 'hidden' });
    await grid.locator(hexByteSelector(0)).waitFor();
    const original = await grid.elementHandle();
    assert.equal(await byte.count(), 0, 'the target starts outside the virtualized viewport');
    await checkRecycledCells(page, grid, status);

    await openToolbar();
    await toolbar.getByTestId('rton-inspector').click();
    await sheet.getByTestId('rton-inspector-index-tab').click();
    await panel.getByRole('textbox', { name: 'Search', exact: true, disabled: false }).waitFor();
    await panel.getByRole('textbox', { name: 'Search', exact: true }).fill(token);
    const target = panel.getByRole('button', { name: '$.duplicate.leaf', exact: true });
    await target.getByText(token, { exact: false }).waitFor();
    await target.click();

    const address = hexAddress(offset);
    await expectHexStatus(status, offset, '81');
    try {
      await byte.waitFor();
    } catch (error) {
      const state = await grid.evaluate((node, cellsSelector) => {
        const mounted = [...node.querySelectorAll(`${cellsSelector}[aria-label]`)];
        const scrolls = [...node.querySelectorAll('*')].filter(el => el.scrollHeight > el.clientHeight + 16);
        return {
          first: mounted[0]?.getAttribute('aria-label'),
          last: mounted.at(-1)?.getAttribute('aria-label'),
          active: document.activeElement?.dataset.testid,
          scroll: scrolls.map(el => [el.tagName, el.className, el.scrollTop, el.scrollHeight, el.clientHeight]).slice(0, 5),
        };
      }, hexCellsSelector());
      throw new Error(`Hex grid did not reveal ${address}: ${JSON.stringify(state)}`, { cause: error });
    }
    await page.waitForFunction(selector => {
      const grid = document.querySelector('[data-testid="rton-hex-grid"]');
      const byte = grid?.querySelector(selector);
      if (!grid || !byte) return false;
      const bounds = grid.getBoundingClientRect();
      const target = byte.getBoundingClientRect();
      return target.top >= bounds.top && target.bottom <= bounds.bottom;
    }, selector);
    assert.ok(await sheet.isVisible(), 'the byte jump leaves Inspector open');
    assert.ok(await target.evaluate(node => node === document.activeElement), 'focus stays on the clicked result, not the Hex grid');
    assert.ok(await grid.evaluate((node, previous) => node === previous, original), 'the jump reuses the mounted grid');
    await sheet.getByTestId('rton-close-index').click();
    await sheet.waitFor({ state: 'hidden' });
    await grid.focus();
    await page.waitForFunction(() => document.activeElement?.dataset.testid === 'rton-hex-grid');
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: resolve(screenshots, `nsh-${engine.name()}-rton-hex-index.png`), animations: 'disabled' });
    }

    // Focusing the grid without another byte click keeps the jump selection.
    await page.keyboard.press('Shift+ArrowRight');
    await page.keyboard.press('Control+c');
    const selected = [...binary.subarray(offset, offset + 2)]
      .map(value => value.toString(16).padStart(2, '0').toUpperCase()).join(' ');
    await page.waitForFunction(expected => window.rtonHexCopied === expected, selected);
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.type('80');
    await byte.getByText('80', { exact: true }).waitFor();
    await openToolbar();
    const pending = page.waitForEvent('download');
    await toolbar.getByTestId('rton-save').click();
    const download = await pending;
    assert.equal(download.suggestedFilename(), 'raw-offset.rton');
    const expected = Buffer.from(binary);
    expected[offset] = 0x80;
    assert.deepEqual(await readFile(await download.path()), expected);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()} RTON binary Inspector: recycled Hex/ASCII cells, exact duplicate-key offset, virtual scroll, focus, clipboard and unchanged surrounding bytes passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
