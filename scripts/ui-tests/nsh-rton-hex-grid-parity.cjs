// Legacy Dioxus byte-grid geometry and appearance, with the current NSH
// virtual rows and actual accessible byte targets exercised underneath.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { hexAddress, hexByteSelector, hexCellsSelector } = require('./rton-hex-selectors.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'hex-grid-sample.rton';

// RTON v1 object with one string property. Include enough bytes for several
// virtual rows at both widths while keeping the fixture local and readable.
function string(value) {
  const bytes = Buffer.from(value, 'ascii');
  const length = [];
  let remaining = bytes.length;
  for (; remaining >= 0x80; remaining >>>= 7) length.push((remaining & 0x7f) | 0x80);
  return Buffer.concat([Buffer.of(0x81, ...length, remaining), bytes]);
}
const binary = Buffer.concat([
  Buffer.from('RTON\x01\0\0\0', 'binary'), string('sample'),
  string('Raw-payload-xyz-xyz '.repeat(25)), Buffer.of(0xff), Buffer.from('DONE'),
]);

const cases = [
  { name: 'desktop-dark', width: 1440, height: 960, columns: 16, theme: 'dark',
    ink: ['rgb(196, 181, 253)', 'rgb(253, 186, 116)'], header: 'rgb(31, 32, 35)' },
  { name: 'narrow-light', width: 390, height: 844, columns: 8, theme: 'light',
    ink: ['rgb(109, 40, 217)', 'rgb(180, 83, 9)'], header: 'rgb(239, 240, 241)' },
];

const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const cx = box => box.x + box.width / 2;
const cy = box => box.y + box.height / 2;
const text = value => value.replace(/[\u2066-\u2069]/g, '').trim();
function near(actual, expected, title, tolerance = 1) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${title}: expected ${expected}px, got ${actual}px`);
}

async function measure(locator) {
  return locator.evaluate(node => {
    const { x, y, width, height } = node.getBoundingClientRect();
    const style = getComputedStyle(node);
    const walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    let glyph;
    for (let run = walk.nextNode(); run; run = walk.nextNode()) {
      if (!run.data.replace(/[\u2066-\u2069]/g, '').trim()) continue;
      const range = document.createRange();
      range.selectNodeContents(run);
      const bounds = range.getBoundingClientRect();
      if (!bounds.width || !bounds.height) continue;
      const font = getComputedStyle(run.parentElement);
      glyph = { x: bounds.x, width: bounds.width, color: font.color,
        size: font.fontSize, family: font.fontFamily, weight: font.fontWeight };
      break;
    }
    return { x, y, width, height, glyph, fill: style.backgroundColor };
  });
}

async function checkSplitter(page, workspace, byte, status) {
  const inspector = workspace.getByTestId('rton-hex-inspector');
  const splitter = workspace.getByTestId('rton-hex-inspector-splitter');
  const selection = status.getByTestId('rton-hex-summary-selection');
  const drag = async (x, y, to) => {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(to, y, { steps: 16 });
    await page.mouse.up();
  };
  const widthIs = async width => {
    await page.waitForFunction(expected => {
      const panel = document.querySelector('[data-testid="rton-hex-inspector"]');
      return panel && Math.abs(panel.getBoundingClientRect().width - expected) <= 1;
    }, width);
  };
  await inspector.waitFor();
  await widthIs(310);

  // Select three bytes by starting on a real hex cell, not by synthesizing
  // state. Then drag the divider back across the same row and its byte cells.
  const [first, third] = await Promise.all([byte(1), byte(3)].map(measure));
  await drag(cx(first), cy(first), cx(third));
  await selection.filter({ hasText: /\b3 bytes\b/ }).waitFor();
  assert.match(text(await selection.textContent()), /00000001.*00000003.*\b3 bytes\b/);
  const selected = text(await status.textContent());
  const handle = await measure(splitter);
  await drag(cx(handle), cy(first), cx(first));
  await widthIs(620);
  assert.equal(text(await status.textContent()), selected, 'leftward splitter drag does not extend the byte range');
  const expanded = await measure(splitter);
  await drag(cx(expanded), cy(first), page.viewportSize().width - 4);
  await widthIs(220);
  assert.equal(text(await status.textContent()), selected, 'rightward splitter drag preserves the byte range');

  const original = page.viewportSize();
  await page.setViewportSize({ width: 900, height: original.height });
  await inspector.waitFor({ state: 'hidden' });
  await splitter.waitFor({ state: 'hidden' });
  await page.setViewportSize({ width: 901, height: original.height });
  await splitter.waitFor();
  await widthIs(220);
}

async function checkLayout(page, spec, engine) {
  const { name, width, columns, ink, header: headerFill } = spec;
  const workspace = page.getByTestId('rton-workspace');
  const grid = workspace.getByTestId('rton-hex-grid');
  const byte = (offset, pane = 'hex') => grid.locator(hexByteSelector(offset, pane));
  await byte(0).waitFor();
  await page.mouse.move(width - 3, 10);
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });

  // The real addressed cells detect a regression even in builds predating
  // the dedicated layout IDs. A byte at the row boundary must wrap.
  const [first, last, next] = await Promise.all([byte(0), byte(columns - 1), byte(columns)].map(measure));
  near(last.y, first.y, `${name}: last column belongs to the first row`);
  near(next.y - first.y, 28, `${name}: the next address starts a new 28px row`);
  near(next.x, first.x, `${name}: the next row starts in the same column`);
  near(first.height, 22, `${name}: byte hit height`);

  const header = grid.getByTestId('rton-hex-column-header');
  const labels = header.getByTestId('rton-hex-column-byte');
  const headerOffset = header.getByTestId('rton-hex-column-offset');
  const headerAscii = header.getByTestId('rton-hex-column-ascii');
  const summary = workspace.getByTestId('rton-hex-summary');
  const mode = workspace.getByTestId('rton-hex-mode');
  const status = workspace.getByTestId('rton-hex-status');
  const [size, offset, value] = ['size', 'offset', 'value'].map(segment => status.getByTestId(`rton-hex-summary-${segment}`));
  await offset.filter({ hasText: /00000000/ }).waitFor();
  assert.match(text(await size.textContent()), new RegExp(`^${binary.length} B$`), `${name}: separate size caption`);
  assert.match(text(await value.textContent()), /0x52/, `${name}: separate byte value caption`);
  assert.deepEqual((await labels.allTextContents()).map(text),
    Array.from({ length: columns }, (_, column) => column.toString(16).toUpperCase().padStart(2, '0')),
    `${name}: sequential HEX column labels`);

  const rows = Array.from({ length: 3 }, (_, index) => grid.getByTestId('rton-hex-row')
    .filter({ has: page.locator(hexByteSelector(index * columns)) }));
  for (const [index, row] of rows.entries()) {
    const base = index * columns;
    assert.equal(text(await row.getByTestId('rton-hex-row-offset').textContent()), hexAddress(base));
    for (const pane of ['hex', 'ascii']) {
      assert.equal(await row.locator(`${hexCellsSelector(pane)}[aria-label]`).count(), columns,
        `${name}: row ${index} has ${columns} addressable ${pane} cells`);
    }
  }

  const [gridBox, summaryBox, modeBox, sizeBox, offsetBox, valueBox, headerBox, labelOffset, labelAscii,
    hexByte, asciiByte, finalAscii, rowOffset] = await Promise.all([
    grid, summary, mode, size, offset, value, header, headerOffset, headerAscii,
    byte(1), byte(1, 'ascii'), byte(columns - 1, 'ascii'), rows[0].getByTestId('rton-hex-row-offset'),
  ].map(measure));
  const rowBoxes = await Promise.all(rows.map(measure));
  near(summaryBox.height, 31, `${name}: summary height`);
  near(headerBox.height, 28, `${name}: column header height`);
  near(headerBox.y, bottom(summaryBox), `${name}: header immediately follows summary`);
  near(rowBoxes[0].y, bottom(headerBox), `${name}: data immediately follows header`);
  near(modeBox.height, 22, `${name}: overwrite toggle height`);
  near(sizeBox.x - summaryBox.x, 12, `${name}: size uses the summary's leading inset`);
  for (const [prev, curr] of [[sizeBox, offsetBox], [offsetBox, valueBox], [valueBox, modeBox]]) {
    assert.ok(curr.x >= right(prev) - 1, `${name}: size, offset, value and mode remain separate and ordered`);
    near(cy(curr), cy(prev), `${name}: each status part stays on the summary center line`);
  }
  assert.ok(right(modeBox) <= right(summaryBox) + 1, `${name}: overwrite stays in the summary`);
  assert.equal(headerBox.fill, headerFill, `${name}: filled column header`);
  for (const [index, row] of rowBoxes.entries()) {
    near(row.height, 28, `${name}: virtual row ${index} height`);
    near(row.y - rowBoxes[0].y, index * 28, `${name}: virtual row ${index} pitch`);
  }
  assert.equal(rowBoxes[2].fill, rowBoxes[0].fill, `${name}: even rows share a fill`);
  assert.notEqual(rowBoxes[1].fill, rowBoxes[0].fill, `${name}: the alternating row has its own fill`);
  near(right(labelOffset.glyph), right(rowOffset.glyph), `${name}: right-aligned OFFSET and row address`, 2);
  const firstAscii = await measure(byte(0, 'ascii'));
  near(labelAscii.glyph.x, firstAscii.glyph.x, `${name}: ASCII label starts the data lane`, 2);
  const ch = await labels.first().evaluate(node => {
    const font = getComputedStyle(node.querySelector('.nsh-run') || node);
    const ruler = document.createElement('div');
    Object.assign(ruler.style, { position: 'absolute', visibility: 'hidden', width: '128ch',
      fontFamily: font.fontFamily, fontSize: font.fontSize, fontWeight: font.fontWeight });
    document.body.appendChild(ruler);
    const unit = ruler.getBoundingClientRect().width / 128;
    ruler.remove();
    return unit;
  });
  const legacyAsciiX = gridBox.x + 12 + 10 * ch + 24 + columns * 2.6 * ch + (columns - 1) * 4;
  near(firstAscii.x, legacyAsciiX, `${name}: absolute ASCII lane matches the CSS ch layout`, 1.25);
  assert.ok(right(finalAscii.glyph) <= right(gridBox) + 1, `${name}: last ASCII glyph fits inside the pane`);
  for (const column of [0, 1, columns - 1]) {
    const [label, cell] = await Promise.all([labels.nth(column), byte(column)].map(measure));
    near(cx(label.glyph), cx(cell.glyph), `${name}: header number centers above byte column ${column}`);
  }
  for (const [index, item] of [hexByte, asciiByte].entries()) {
    assert.equal(item.glyph.color, ink[index], `${name}: ordinary ${index ? 'ASCII' : 'hex'} ink`);
    assert.equal(item.glyph.size, '12px', `${name}: ordinary byte glyph size`);
    assert.match(item.glyph.family, /mono/i, `${name}: ordinary byte glyph is monospaced`);
    assert.equal(item.glyph.weight, '400', `${name}: ordinary byte glyph weight`);
  }

  if (screenshots) {
    await page.screenshot({ path: join(screenshots, `rton-hex-grid-${engine}-${name}.png`), animations: 'disabled' });
    console.log(`${engine}/${name} ${JSON.stringify({ columns, summary: summaryBox.height,
      header: headerBox.height, rowPitch: rowBoxes[1].y - rowBoxes[0].y,
      firstHexX: first.x, lastHexRight: right(last), asciiHeaderX: labelAscii.glyph.x,
      firstAsciiX: firstAscii.x, firstAsciiGlyphX: firstAscii.glyph.x, ink })}`);
  }

  const rowAddress = hexAddress(columns);
  const rowButton = rows[1].getByTestId('rton-hex-row-offset')
    .and(rows[1].getByRole('button', { name: `Offset ${rowAddress}`, exact: true }));
  await rowButton.click();
  await offset.filter({ hasText: new RegExp(rowAddress) }).waitFor();
  await value.filter({ hasText: new RegExp(`0x${binary[columns].toString(16).padStart(2, '0')}`, 'i') }).waitFor();

  const address = 2; // 'O' in the RTON signature.
  const hex = byte(address);
  const ascii = byte(address, 'ascii');
  // Pointer activation in each lane must keep working even when its visual
  // hit target is now narrower than the previous NSH layout.
  await hex.click();
  await offset.filter({ hasText: new RegExp(hexAddress(address)) }).waitFor();
  await value.filter({ hasText: /0x4F/i }).waitFor();
  await page.keyboard.type('41');
  await hex.getByText('41', { exact: true }).waitFor();
  await ascii.getByText('A', { exact: true }).waitFor();
  await ascii.click();
  await offset.filter({ hasText: new RegExp(hexAddress(address)) }).waitFor();
  await value.filter({ hasText: /0x41/i }).waitFor();
  await page.keyboard.type('Z');
  await hex.getByText('5A', { exact: true }).waitFor();
  await ascii.getByText('Z', { exact: true }).waitFor();
  const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
  await page.keyboard.press(`${mod}+z`);
  await ascii.getByText('A', { exact: true }).waitFor();
  await page.keyboard.press(`${mod}+z`);
  await hex.getByText('4F', { exact: true }).waitFor();
  await ascii.getByText('O', { exact: true }).waitFor();
  if (name === 'desktop-dark') await checkSplitter(page, workspace, byte, status);
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    for (const spec of cases) {
      const page = await browser.newPage({ viewport: { width: spec.width, height: spec.height },
        locale: 'en-US', colorScheme: spec.theme, reducedMotion: 'reduce' });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      try {
        page.setDefaultTimeout(15_000);
        await page.addInitScript(theme => {
          localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
          localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
          localStorage.setItem('ed1ths-pvz-toolkit.tool-drawer-handle-ratio.v1', '0.35');
        }, spec.theme);
        await page.goto(url);
        const nav = page.getByTestId('toolkit-nav-toggle');
        await nav.waitFor();
        if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
        await page.getByTestId('toolkit-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
        const choosing = page.waitForEvent('filechooser');
        await page.getByTestId('rton-workspace').getByTestId('rton-open-empty').click();
        await (await choosing).setFiles({ name: filename, mimeType: 'application/octet-stream', buffer: binary });
        const files = page.getByTestId('rton-file-sheet');
        await files.getByRole('button', { name: filename, exact: true }).click();
        await page.keyboard.press('Escape');
        await files.waitFor({ state: 'hidden' });
        await checkLayout(page, spec, engine.name());
        assert.deepEqual(errors, [], 'no browser errors');
      } finally {
        await page.close();
      }
    }
    console.log(`${engine.name()}: desktop and narrow Hex grid match Dioxus layout and editing`);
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
