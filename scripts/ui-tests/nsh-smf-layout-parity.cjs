// Check SMF layout, scrollable preview and export settings.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { deflateSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');

const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'sample.txt.smf';
const payload = Buffer.from('Example SMF payload\n');
const compactHeader = Buffer.alloc(8);
compactHeader.writeUInt32LE(0xDEAD_FED4, 0);
compactHeader.writeUInt32LE(payload.length, 4);
const file = { name: filename, mimeType: 'application/octet-stream',
  buffer: Buffer.concat([compactHeader, deflateSync(payload, { level: 9 })]) };
const longPreview = { name: 'preview-300.bin', mimeType: 'application/octet-stream',
  buffer: Buffer.from(Array.from({ length: 300 }, (_, i) => i & 255)) };
const cases = [
  { width: 1440, height: 960, card: [24, 144, 1392, 792], tabWidth: 260 },
  { width: 900, height: 900, card: [12, 144, 876, 732], tabWidth: 198 },
  { width: 650, height: 900, card: [12, 138, 626, 743], tabWidth: 150 },
  { width: 390, height: 844, card: [12, 138, 366, 687], tabWidth: 150 },
];
const clean = value => value.trim();
const right = box => box.x + box.width;
const bottom = box => box.y + box.height;

function near(actual, expected, label, tolerance = 1.5) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}px, got ${actual}px`);
}

function rect(box, values, label, tolerance) {
  ['x', 'y', 'width', 'height'].forEach((key, i) => near(box[key], values[i], `${label} ${key}`, tolerance));
}

async function box(locator) {
  const result = await locator.boundingBox();
  assert.ok(result, `${locator} has a box`);
  return result;
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function studioGeometry(page, ui, spec, name) {
  const id = key => page.getByTestId('smf-' + key);
  const [card, strip, tab, open, doc, header, title, actions, data, smf, tag, summary, files, main, settings, preview] =
    await Promise.all([ui.card, ui.strip, ui.tab, ui.open, ui.doc, ui.header, ui.title, ui.exports, ui.data, ui.smf,
      ui.tag, id('comparison'), id('files'), ui.main, ui.settings, ui.preview].map(box));
  rect(card, spec.card, name + ': work area');
  rect(strip, [card.x, card.y - 44, card.width, 34], name + ': tabs');
  rect(tab, [strip.x + 8, strip.y, spec.tabWidth, 33], name + ': selected tab');
  rect(open, [right(tab) + 4, strip.y + 1, 34, 32], name + ': add file');
  await ui.open.click({ trial: true });
  near(header.y, card.y, name + ': header at top');
  near(doc.y, bottom(header) + 10, name + ': content below exports');
  near(main.width, header.width, name + ': detail spans available width');
  assert.ok(title.x > header.x && bottom(title) < bottom(header));
  for (const control of [data, smf, tag]) {
    assert.ok(control.x >= actions.x - 1 && right(control) <= right(actions) + 1 && control.height >= 36);
    assert.ok(bottom(control) <= bottom(header) && control.y >= header.y);
  }
  assert.ok(right(data) < tag.x && right(tag) < smf.x, name + ': export actions never overlap');
  if (spec.width <= 720) assert.ok(actions.y >= bottom(title));
  else assert.ok(actions.x >= right(title));
  near(summary.x, main.x, name + ': comparison at leading edge');
  near(summary.y, main.y, name + ': comparison first');
  near(preview.width, summary.width, name + ': preview spans comparison width');
  near(preview.y, bottom(summary) + 10, name + ': container bytes follow the sizes');
  if (spec.width > 920) {
    near(settings.y, summary.y, name + ': settings at top right');
    near(settings.x, right(summary) + 10, name + ': inspector gutter');
    near(right(settings), right(main), name + ': inspector at right edge');
  } else {
    near(settings.y, bottom(preview) + 10, name + ': settings follow preview on phones');
    near(settings.width, main.width, name + ': single column on phones');
  }
  near(files.y, bottom(settings) + 10, name + ': output file names below settings');
  near(files.width, settings.width, name + ': output column width');
  await id('comparison').getByText('20 B', { exact: true }).waitFor();
  await id('comparison').getByText(file.buffer.length + ' B', { exact: true }).waitFor();
  await id('files').getByText('sample.txt.tag.smf', { exact: true }).waitFor();
  await id('view-encoded').click();
  await ui.bytes(ui.rows.first()).filter({ hasText: 'D4 FE AD DE' }).waitFor();
  await id('view-payload').click();
  await ui.ascii(ui.rows.first()).filter({ hasText: 'Example' }).waitFor();
  assert.ok(await id('restore').isDisabled());
}

async function visibleAtCenter(locator, card, label) {
  await locator.scrollIntoViewIfNeeded();
  const [control, workspace] = await Promise.all([box(locator), box(card)]);
  const y = control.y + control.height / 2;
  assert.ok(y >= workspace.y && y <= bottom(workspace), `${label} scrolls inside the workspace`);
  assert.ok(await locator.evaluate(node => {
    const r = node.getBoundingClientRect();
    return node.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
  }), `${label} is not clipped`);
}

async function previewAndSettings(page, ui, spec, name) {
  const lines = await ui.rows.all();
  assert.equal(lines.length, 2, `${name}: fixture renders two hex rows`);
  const hexBytes = bytes => [...bytes].map(v => v.toString(16).padStart(2, '0').toUpperCase()).join(' ');
  assert.equal(clean(await ui.offset(lines[0]).textContent()), '00000000');
  assert.equal(clean(await ui.offset(lines[1]).textContent()), '00000010');
  assert.equal(clean(await ui.bytes(lines[0]).textContent()), hexBytes(payload.subarray(0, 16)));
  assert.equal(clean(await ui.bytes(lines[1]).textContent()), hexBytes(payload.subarray(16)));
  assert.equal(clean(await ui.ascii(lines[0]).textContent()), 'Example SMF payl');
  assert.equal(clean(await ui.ascii(lines[1]).textContent()), 'oad·');

  await visibleAtCenter(ui.hex, ui.card, `${name}: hex preview`);
  const [preview, hex, row, offset, bytes, ascii] = await Promise.all([
    ui.preview, ui.hex, lines[0], ui.offset(lines[0]), ui.bytes(lines[0]), ui.ascii(lines[0]),
  ].map(box));
  const inset = spec.width <= 520 ? 13 : 18;
  near(hex.x, preview.x + inset, `${name}: preview inset`);
  near(hex.width, preview.width - 2 * inset, `${name}: preview inner width`);
  assert.ok(hex.height >= 91, `${name}: preview scroller has a usable vertical viewport`);
  near(row.width, Math.max(634, hex.width - 24), name + ': fixed minimum lane extents');
  assert.ok(row.height >= 20, `${name}: hex row has room for its text`);
  near(offset.x, row.x, `${name}: offset lane starts the row`);
  near(offset.width, 78, `${name}: offset lane width`);
  near(bytes.x, right(offset) + 14, `${name}: byte lane gap`);
  near(ascii.x, right(bytes) + 14, `${name}: ASCII lane gap`);
  near(ascii.width, 150, `${name}: ASCII lane width`);
  near(right(ascii), right(row), `${name}: ASCII lane anchors the row's end`);
  const scroll = () => ui.hex.evaluate(el => [el.scrollLeft, el.clientWidth, el.scrollWidth]);
  const [left, viewport, extent] = await scroll();
  if (spec.width < 720) {
    assert.ok(extent > viewport + 50, `${name}: narrow hex preview has real horizontal overflow`);
    assert.ok(right(ascii) > right(hex), `${name}: ASCII starts beyond the narrow viewport`);
    await page.mouse.move(hex.x + hex.width / 2, hex.y + hex.height / 2);
    await page.mouse.wheel(1000, 0);
    const element = await ui.hex.elementHandle();
    try {
      await page.waitForFunction(el => el.scrollLeft > 0 && Math.abs(el.scrollWidth - el.clientWidth - el.scrollLeft) < 3, element);
    } finally {
      await element.dispose();
    }
    const [scrolled] = await scroll();
    const revealed = await box(ui.ascii(lines[0]));
    near(ascii.x - revealed.x, scrolled - left, `${name}: scrolling really moves the ASCII lane`);
    assert.ok(right(revealed) <= right(hex) + 1, `${name}: complete ASCII lane is reachable`);
  } else {
    assert.ok(extent <= viewport + 1, `${name}: wide hex preview fits without horizontal scrolling`);
  }

  const settings = await box(ui.settings);
  for (const [control, label] of [[ui.layout, 'header layout'], [ui.level, 'zlib slider'], [ui.presets, 'presets'], [ui.rebuild, 'rebuild']]) {
    const bounds = await box(control);
    assert.ok(bounds.y >= settings.y - 1 && bottom(bounds) <= bottom(settings) + 1, `${name}: settings do not clip ${label}`);
  }
  await visibleAtCenter(ui.rebuild, ui.card, `${name}: rebuild`);
  await visibleAtCenter(ui.layout, ui.card, `${name}: select header layout`);
  await visibleAtCenter(ui.level, ui.card, `${name}: zlib slider`);
  const level = () => ui.level.getAttribute('aria-valuenow');
  assert.equal(await level(), '9', `${name}: starts at the loaded compression setting`);
  await ui.level.press('ArrowLeft');
  assert.equal(await level(), '8', `${name}: scrolling preserves slider keyboard operation`);
  assert.ok(await ui.smf.isDisabled() && await ui.tag.isDisabled(), `${name}: dirty settings block container and Tag exports`);
  assert.ok(await ui.data.isEnabled(), `${name}: raw payload stays exportable`);
}

async function checkBoundedPreview(page, ui, name) {
  const chooser = page.waitForEvent('filechooser');
  await ui.open.click();
  await (await chooser).setFiles(longPreview);
  await ui.strip.getByRole('tab', { name: longPreview.name, selected: true, exact: true }).waitFor();
  await ui.preview.getByText('First 256 / 300 bytes', { exact: true }).waitFor();
  const vertical = ui.hex.getByTestId('smf-hex-scroll-y');
  const last = ui.offset(ui.rows.last());
  assert.equal(await ui.rows.count(), 16, `${name}: preview is capped at sixteen rows`);
  assert.equal(clean(await last.textContent()), '000000F0', `${name}: last row starts at byte 0xF0`);
  assert.equal(await ui.hex.getByText('00000100', { exact: true }).count(), 0, `${name}: no row at byte 0x100`);
  const [previewCard, doc] = await Promise.all([box(ui.preview), box(ui.doc)]);
  assert.ok(previewCard.height >= 240 && previewCard.height <= 430, name + ': long preview stays bounded');
  assert.ok(previewCard.width <= doc.width + 1);
  await visibleAtCenter(ui.hex, ui.card, `${name}: long preview`);
  const [hex, initialX, [initialY, scrollable]] = await Promise.all([
    box(ui.hex), ui.hex.evaluate(node => node.scrollLeft),
    vertical.evaluate(node => [node.scrollTop, node.scrollHeight - node.clientHeight]),
  ]);
  const minScroll = 100;
  assert.ok(scrollable >= minScroll, `${name}: long preview really overflows vertically, got ${scrollable}px`);
  const scroller = await vertical.elementHandle();
  const outer = await ui.hex.elementHandle();
  const preview = await ui.preview.elementHandle();
  const tail = await last.elementHandle();
  try {
    await page.mouse.move(hex.x + 45, hex.y + 22);
    await page.mouse.wheel(0, 900);
    await page.waitForFunction(({ scroller, outer, preview, tail, initialY }) => {
      const h = outer.getBoundingClientRect(), p = preview.getBoundingClientRect(), t = tail.getBoundingClientRect();
      const middle = t.y + t.height / 2;
      return scroller.scrollTop > initialY && middle >= h.y && middle <= Math.min(h.bottom, p.bottom, window.innerHeight);
    }, { scroller, outer, preview, tail, initialY });
    near(await ui.hex.evaluate(node => node.scrollLeft), initialX, `${name}: vertical wheel does not move horizontal lanes`);
    if (screenshots) await page.screenshot({ path: join(screenshots, `smf-preview-end-${name}.png`), animations: 'disabled' });
  } finally {
    await Promise.all([scroller, outer, preview, tail].map(node => node.dispose()));
  }
}

async function run(browser, rawUrl, spec) {
  const url = new URL(rawUrl);
  const name = `nsh-${browser.browserType().name()}-${spec.width}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(() => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', 'dark');
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = key => page.getByTestId(key);
    const sidebar = id('lawnforge-sidebar');
    const nav = id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await nav.waitFor();
    if (!await sidebar.isVisible()) await nav.click();
    await sidebar.getByRole('button', { name: 'SMF Container', exact: true }).click();
    await sidebar.waitFor({ state: 'hidden' });
    const workspace = id('smf-workspace');
    const chooser = page.waitForEvent('filechooser');
    await workspace.getByTestId('smf-open').click();
    await (await chooser).setFiles(file);

    const cell = testId => workspace.getByTestId(testId);
    const strip = cell('document-tab-strip');
    const header = cell('smf-document-header');
    const settings = cell('smf-settings');
    const inner = (row, key) => row.getByTestId(`smf-hex-${key}`);
    const ui = { strip, header, settings,
      card: cell('smf-card'), doc: cell('smf-document'),
      tab: cell('document-tab-frame'), open: cell('smf-open-tab'),
      title: cell('smf-file-name'), exports: cell('smf-export-actions'),
      data: id('smf-save-payload'),
      smf: id('smf-save-container'),
      tag: id('smf-save-tag'),
      main: cell('smf-main'),
      preview: cell('smf-preview'), hex: cell('smf-hex-preview'),
      rows: cell('smf-hex-line'), offset: row => inner(row, 'offset'),
      bytes: row => inner(row, 'bytes'), ascii: row => inner(row, 'ascii'),
      layout: settings.getByRole('combobox', { name: 'Header layout', exact: true }),
      level: settings.getByRole('slider', { name: 'zlib level', exact: true }),
      presets: cell('smf-presets'), rebuild: cell('smf-rebuild'),
    };
    await strip.getByRole('tab', { name: filename, selected: true, exact: true }).waitFor();
    assert.equal(clean(await ui.title.textContent()), filename, `${name}: opened the real SMF container`);
    assert.ok(await ui.open.and(strip.getByRole('button', { name: 'Open files', exact: true })).isVisible(), `${name}: icon tab action remains named`);
    for (const [control, label] of [[ui.data, 'Raw file'], [ui.smf, 'SMF'], [ui.tag, 'Export tag']]) {
      assert.ok(await control.and(header.getByRole('button', { name: label, exact: true })).isVisible(), `${name}: export ${label} remains named`);
      assert.ok(await control.isEnabled(), `${name}: uploaded SMF permits ${label} export`);
    }
    await settle(page);
    try {
      await studioGeometry(page, ui, spec, name);
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `smf-layout-${name}.png`), animations: 'disabled' });
    }
    await previewAndSettings(page, ui, spec, name);
    await id('smf-restore').click();
    assert.equal(await ui.level.getAttribute('aria-valuenow'), '9');
    assert.ok(await ui.smf.isEnabled() && await ui.tag.isEnabled(), 'restore enables built outputs');
    if (spec.width === 1440 || spec.width === 390) await checkBoundedPreview(page, ui, name);
    assert.deepEqual(errors, [], `${name}: no browser exceptions`);
    console.log(`${name}: SMF layout, data lanes, scrolling and settings passed`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const spec of cases) await run(browser, nshUrl, spec);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
