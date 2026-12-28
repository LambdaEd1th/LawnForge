// The adaptive NSH byte grid should fill each pane, keep glyphs aligned
// under selection and expose the same addresses after row recycling.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { hexAddress, hexByteSelector, hexCellsSelector } = require('./rton-hex-selectors.cjs');
const { openRtonFile } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'hex-grid-sample.rton';

// RTON v1 object with enough matching rows to recycle the grid at both widths.
function string(value) {
  const bytes = Buffer.from(value, 'ascii');
  const length = [];
  let remaining = bytes.length;
  for (; remaining >= 0x80; remaining >>>= 7) length.push((remaining & 0x7f) | 0x80);
  return Buffer.concat([Buffer.of(0x81, ...length, remaining), bytes]);
}
const repeated = 'Raw-payload-xyz-xyz ';
const binary = Buffer.concat([
  Buffer.from('RTON\x01\0\0\0', 'binary'), string('sample'),
  string(repeated.repeat(45)), Buffer.of(0xff), Buffer.from('DONE'),
]);

const cases = [
  { name: 'desktop-dark', width: 1440, height: 960, columns: 16, theme: 'dark',
    ink: ['rgb(236, 238, 240)', 'rgb(153, 230, 221)'], header: 'rgb(34, 35, 37)' },
  { name: 'narrow-light', width: 390, height: 844, columns: 8, theme: 'light',
    ink: ['rgb(23, 24, 26)', 'rgb(0, 93, 84)'], header: 'rgb(242, 243, 244)' },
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
      glyph = { x: bounds.x, y: bounds.y, width: bounds.width, color: font.color,
        size: font.fontSize, family: font.fontFamily, weight: font.fontWeight };
      break;
    }
    return { x, y, width, height, glyph, fill: style.backgroundColor };
  });
}

async function checkConnectedSelection(page, byte, { name, columns }, engine) {
  const lanes = ['hex', 'ascii'];
  const cells = async pane => Promise.all([0, 1, 2, 3, columns + 2, 2 * columns + 2, 4]
    .map(offset => measure(byte(offset, pane))));
  const before = await Promise.all(lanes.map(cells));
  await byte(1).click();
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Shift+ArrowRight');
  const check = async tall => {
    for (const [i, pane] of lanes.entries()) {
      const group = await cells(pane);
      const [outside, start, middle, end, below, last, across] = group;
      const label = `${name} ${pane}`;
      near(right(outside), right(before[i][0]), label + ': outside cell fixed', 0.1);
      near(start.x, before[i][1].x, label + ': selection starts at original edge', 0.1);
      near(right(start), middle.x, label + ': no first gap', 0.1);
      near(right(middle), end.x, label + ': no last gap', 0.1);
      if (tall) {
        near(right(end), across.x, label + ': selected quartets meet across a wider gap', 0.1);
        near(bottom(middle), below.y, label + ': no first row gap', 0.1);
        near(bottom(below), last.y, label + ': no last row gap', 0.1);
      } else {
        near(right(end), right(before[i][3]), label + ': selection ends at original edge', 0.1);
      }
      group.forEach(({ glyph }, j) => {
        near(glyph.x, before[i][j].glyph.x, label + ': no horizontal glyph shift', 0.1);
        near(glyph.y, before[i][j].glyph.y, label + ': no vertical glyph shift', 0.1);
      });
    }
  };
  await check(false);
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await check(true);
  if (screenshots) {
    await page.getByTestId('rton-hex-grid').screenshot({
      path: join(screenshots, `rton-hex-selection-${engine}-${name}.png`), animations: 'disabled',
    });
  }
  await byte(1).click();
  for (const [i, pane] of lanes.entries()) {
    const restored = await measure(byte(2, pane));
    for (const key of ['x', 'y', 'width', 'height']) {
      near(restored[key], before[i][2][key], `${name} ${pane}: restored ${key} after collapse`, 0.1);
    }
  }
}

async function checkConnectedMatches(page, byte, { name, columns }, engine, mod) {
  // Adjacent matches have no unmarked byte between them. The pattern is
  // wider than both grid layouts, so the first match also joins vertically.
  const start = binary.indexOf(repeated);
  const next = start + repeated.length;
  const cells = pane => Promise.all([start, start + 1, start + columns, next - 1, next]
    .map(offset => measure(byte(offset, pane))));
  const lanes = ['hex', 'ascii'];
  const before = await Promise.all(lanes.map(cells));
  await byte(0).click();
  await page.keyboard.press(`${mod}+f`);
  const panel = page.getByTestId('rton-hex-find-bar');
  const count = panel.getByTestId('rton-hex-find-count');
  await panel.getByTestId('rton-hex-find-input').getByRole('textbox').fill(Buffer.from(repeated).toString('hex'));
  await count.filter({ hasText: /45 matches/ }).waitFor();
  for (const [i, pane] of lanes.entries()) {
    const [first, second, below, end, neighbour] = await cells(pane);
    const label = `${name} ${pane}`;
    near(right(first), second.x, label + ': ordinary hit has no horizontal gap', 0.1);
    near(bottom(first), below.y, label + ': ordinary hit has no row gap', 0.1);
    near(neighbour.x - right(end), before[i][4].x - right(before[i][3]), label + ': distinct hits stay separate', 0.1);
    near(first.glyph.x, before[i][0].glyph.x, label + ': hit keeps glyph aligned', 0.1);
  }
  // A single click makes this hit current without selecting the full range.
  await byte(start + 1, 'ascii').click();
  await count.filter({ hasText: /1\s*\/\s*45/ }).waitFor();
  for (const pane of lanes) {
    const [first, second, below, , neighbour] = await cells(pane);
    near(right(first), second.x, `${name} ${pane}: current hit is joined`, 0.1);
    near(bottom(first), below.y, `${name} ${pane}: current hit spans rows`, 0.1);
    assert.notEqual(first.fill, neighbour.fill, 'current hit remains distinct');
  }
  if (screenshots) {
    await page.getByTestId('rton-hex-grid').screenshot({
      path: join(screenshots, `rton-hex-matches-${engine}-${name}.png`), animations: 'disabled',
    });
  }
  // Scroll beyond the mounted rows while the search is still active.
  const scroller = page.getByTestId('rton-hex-vertical-scroll');
  const last = binary.lastIndexOf(repeated);
  assert.equal(await byte(last).count(), 0, 'the final hit has not been mounted yet');
  await scroller.evaluate(node => { node.scrollTop = node.scrollHeight; });
  await byte(last).waitFor();
  for (const pane of lanes) {
    const [a, b, below] = await Promise.all([last, last + 1, last + columns]
      .map(offset => measure(byte(offset, pane))));
    near(right(a), b.x, `${name} ${pane}: recycled row joins the last hit`, 0.1);
    near(bottom(a), below.y, `${name} ${pane}: last hit spans rows`, 0.1);
  }
  await scroller.evaluate(node => { node.scrollTop = 0; });
  await byte(start).waitFor();
  await panel.getByTestId('rton-hex-find-close').click();
  await panel.waitFor({ state: 'hidden' });
  for (const [i, pane] of lanes.entries()) {
    const restored = await measure(byte(start, pane));
    near(restored.width, before[i][0].width, `${name} ${pane}: restored width after search`, 0.1);
    near(restored.height, before[i][0].height, `${name} ${pane}: restored height after search`, 0.1);
  }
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

async function checkNavigation(page, byte) {
  const id = key => page.getByTestId('rton-' + key);
  const address = id('hex-summary-offset');
  await id('goto-offset').click();
  const input = id('offset-input').getByRole('textbox');
  await input.fill(binary.length.toString(16));
  await input.press('Enter');
  assert.ok(await id('offset-sheet').isVisible(), 'offset equal to length stays out of range');
  await input.fill('0x300');
  await id('offset-commit').click();
  await address.filter({ hasText: /00000300/ }).waitFor();
  await byte(0x300).waitFor();
  await id('show-byte').click();
  const sheet = id('byte-sheet');
  await sheet.getByTestId('rton-hex-inspector-offset').filter({ hasText: /0x00000300/ }).waitFor();
  await id('close-byte').click();
  await sheet.waitFor({ state: 'hidden' });
  await page.keyboard.press('ArrowRight');
  await address.filter({ hasText: /00000301/ }).waitFor();
  // Both address and caret must survive row reflow.
  await page.setViewportSize({ width: 320, height: 640 });
  const grid = id('hex-grid');
  await page.waitForFunction(() => document.querySelectorAll('[data-testid="rton-hex-column-byte"]').length === 4);
  await byte(0x301).waitFor();
  const [cell, ascii, bounds] = await Promise.all([byte(0x301), byte(0x303, 'ascii'), grid].map(measure));
  assert.ok(right(ascii.glyph) <= right(bounds) + 1, 'last ASCII character fits a 320px phone');
  assert.ok(cell.y >= bounds.y && bottom(cell) <= bottom(bounds), 'caret remains visible after resize');
  await address.filter({ hasText: /00000301/ }).waitFor();
  await id('goto-offset').click();
  await input.fill('a');
  await input.press('Enter');
  await address.filter({ hasText: /0000000A/ }).waitFor();
  await byte(10).waitFor();
  await page.keyboard.press('ArrowDown');
  await address.filter({ hasText: /0000000E/ }).waitFor();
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
  near(next.y - first.y, 30, `${name}: the next address starts a new row`);
  near(next.x, first.x, `${name}: the next row starts in the same column`);
  near(first.height, 26, `${name}: byte hit height`);

  const header = grid.getByTestId('rton-hex-column-header');
  const labels = header.getByTestId('rton-hex-column-byte');
  const headerOffset = header.getByTestId('rton-hex-column-offset');
  const headerAscii = header.getByTestId('rton-hex-column-ascii');
  const summary = workspace.getByTestId('rton-hex-summary');
  const mode = workspace.getByTestId('rton-hex-mode');
  const status = workspace.getByTestId('rton-hex-status');
  const [size, offset, value] = ['size', 'offset', 'value'].map(segment => status.getByTestId(`rton-hex-summary-${segment}`));
  await offset.filter({ hasText: /00000000/ }).waitFor();
  if (columns === 16) {
    assert.equal(await size.count(), 0, 'the desktop document identity already shows the file size');
    await workspace.getByText(new RegExp(`${binary.length} B.*RTON`)).first().waitFor();
  } else {
    assert.match(text(await size.textContent()), new RegExp(`^${binary.length} B$`), `${name}: size caption on mobile`);
  }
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

  const [gridBox, summaryBox, modeBox, jumpBox, offsetBox, valueBox, headerBox, labelOffset, labelAscii,
    hexByte, asciiByte, finalAscii, rowOffset] = await Promise.all([
    grid, summary, mode, status.getByTestId('rton-goto-offset'), offset, value, header, headerOffset, headerAscii,
    byte(1), byte(1, 'ascii'), byte(columns - 1, 'ascii'), rows[0].getByTestId('rton-hex-row-offset'),
  ].map(measure));
  const rowBoxes = await Promise.all(rows.map(measure));
  near(summaryBox.height, 56, `${name}: summary height`);
  near(headerBox.height, 36, `${name}: column header height`);
  near(headerBox.y, bottom(summaryBox), `${name}: header immediately follows summary`);
  near(rowBoxes[0].y, bottom(headerBox), `${name}: data immediately follows header`);
  near(modeBox.height, 36, `${name}: overwrite toggle height`);
  near(jumpBox.x - summaryBox.x, columns === 16 ? 12 : 8, `${name}: go-to leading inset`);
  assert.ok(offsetBox.x >= jumpBox.x && right(offsetBox) <= right(jumpBox) + 1, 'the address is the jump target');
  const facts = [jumpBox, valueBox, ...(columns === 16 ? [] : [await measure(size)]), modeBox];
  for (let i = 1; i < facts.length; ++i) {
    const [prev, curr] = [facts[i - 1], facts[i]];
    assert.ok(curr.x >= right(prev) - 1, `${name}: address, facts and mode remain separate`);
    near(cy(curr), cy(prev), `${name}: each status part stays on the summary center line`);
  }
  assert.ok(right(modeBox) <= right(summaryBox) + 1, `${name}: overwrite stays in the summary`);
  assert.equal(headerBox.fill, headerFill, `${name}: filled column header`);
  for (const [index, row] of rowBoxes.entries()) {
    near(row.height, 30, `${name}: virtual row ${index} height`);
    near(row.y - rowBoxes[0].y, index * 30, `${name}: virtual row ${index} pitch`);
  }
  assert.equal(rowBoxes[2].fill, rowBoxes[1].fill, `${name}: unselected rows have a neutral surface`);
  assert.notEqual(rowBoxes[1].fill, rowBoxes[0].fill, `${name}: the caret row has its own fill`);
  near(cx(labelOffset.glyph), cx(rowOffset.glyph), `${name}: centered OFFSET and address`, 2);
  const firstAscii = await measure(byte(0, 'ascii'));
  near(labelAscii.glyph.x, firstAscii.x, `${name}: ASCII label starts the data lane`, 2);
  const [fourth, fifth] = await Promise.all([byte(3), byte(4)].map(measure));
  assert.ok(fifth.x - right(fourth) >= hexByte.x - right(first) + 6, `${name}: quartets are visually grouped`);
  assert.ok(firstAscii.x >= right(last) + 8, `${name}: lanes are separated`);
  near(right(gridBox) - right(finalAscii), rowOffset.x - gridBox.x, `${name}: no unused strip right of ASCII`);
  assert.ok(right(finalAscii.glyph) <= right(gridBox) + 1, `${name}: last ASCII glyph fits inside the pane`);
  for (const column of [0, 1, columns - 1]) {
    const [label, cell] = await Promise.all([labels.nth(column), byte(column)].map(measure));
    near(cx(label.glyph), cx(cell.glyph), `${name}: header number centers above byte column ${column}`);
  }
  for (const [index, item] of [hexByte, asciiByte].entries()) {
    assert.equal(item.glyph.color, ink[index], `${name}: ordinary ${index ? 'ASCII' : 'hex'} ink`);
    assert.equal(item.glyph.size, '13px', `${name}: ordinary byte glyph size`);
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

  await checkConnectedSelection(page, byte, spec, engine);
  const rowAddress = hexAddress(columns);
  const rowButton = rows[1].getByTestId('rton-hex-row-offset')
    .and(rows[1].getByRole('button', { name: `Offset ${rowAddress}`, exact: true }));
  await rowButton.click();
  await offset.filter({ hasText: new RegExp(rowAddress) }).waitFor();
  await value.filter({ hasText: new RegExp(`0x${binary[columns].toString(16).padStart(2, '0')}`, 'i') }).waitFor();

  const address = 2; // 'O' in the RTON signature.
  const hex = byte(address);
  const ascii = byte(address, 'ascii');
  // Pointer activation in both lanes must target the same address.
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
  await checkConnectedMatches(page, byte, spec, engine, mod);
  if (name === 'desktop-dark') await checkSplitter(page, workspace, byte, status);
  else await checkNavigation(page, byte);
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
          localStorage.setItem('lawnforge-locale', 'en-US');
          localStorage.setItem('lawnforge-appearance', theme);
        }, spec.theme);
        await page.goto(url);
        const nav = page.getByTestId('lawnforge-nav-toggle');
        await nav.waitFor();
        if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
        await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
        const choosing = page.waitForEvent('filechooser');
        await page.getByTestId('rton-workspace').getByTestId('rton-open-empty').click();
        await (await choosing).setFiles({ name: filename, mimeType: 'application/octet-stream', buffer: binary });
        await openRtonFile(page, filename);
        await checkLayout(page, spec, engine.name());
        assert.deepEqual(errors, [], 'no browser errors');
      } finally {
        await page.close();
      }
    }
    console.log(`${engine.name()}: 16 / 8 / 4 byte grids, editing, offset navigation and byte sheet passed`);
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
