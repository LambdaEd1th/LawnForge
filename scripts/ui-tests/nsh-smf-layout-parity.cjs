// LEGACY_UI_TEST_URL adds the Dioxus reference, or runs it on its own.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { deflateSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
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
  { width: 1440, height: 960, card: [24, 144, 1392, 792], tabWidth: 260, columns: 4, metricHeight: 53 },
  { width: 900, height: 900, card: [12, 144, 876, 732], tabWidth: 198, columns: 4, metricHeight: 53 },
  { width: 650, height: 900, card: [12, 138, 626, 743], tabWidth: 150, columns: 2, metricHeight: 53 },
  { width: 390, height: 844, card: [12, 138, 366, 687], tabWidth: 150, columns: 2, metricHeight: 49 },
];
const clean = value => value.replace(/[\u2066-\u2069]/g, '').trim();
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
    // Legacy dock collapse can still be in a CSS spring after it closes.
    for (const animation of document.getAnimations()) {
      if (animation.playbackRate > 0 && Number.isFinite(animation.effect?.getComputedTiming().endTime)) animation.finish();
    }
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function referenceShellReady(page) {
  const wait = async () => {
    await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    await page.waitForFunction(() => {
      const appbar = document.querySelector('.tk-appbar')?.getBoundingClientRect();
      return appbar && Math.abs(appbar.x - 12) < 1 && Math.abs(appbar.y - 12) < 1
        && Math.abs(appbar.width - (window.innerWidth - 24)) < 2;
    }, undefined, { timeout: 3500 });
  };
  try {
    await wait();
  } catch (error) {
    if (error.name !== 'TimeoutError') throw error;
    // Retry an unstyled reference startup, not a failing parity assertion.
    await page.reload();
    await wait();
  }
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

async function geometry(ui, spec, name, webkitReference) {
  const [card, strip, tab, open, doc, header, title, exports, data, smf, tag, metrics, main, flow, stages, settings, preview] =
    await Promise.all([ui.card, ui.strip, ui.tab, ui.open, ui.doc, ui.header, ui.title, ui.exports, ui.data, ui.smf,
      ui.tag, ui.metrics, ui.main, ui.flow, ui.stages, ui.settings, ui.preview].map(box));
  rect(card, spec.card, `${name}: workspace card`);
  rect(strip, [card.x, card.y - 44, card.width, 34], `${name}: tab rail`);
  rect(tab, [strip.x + 8, strip.y, spec.tabWidth, 33], `${name}: selected tab`);
  rect(open, [right(tab) + 4, strip.y + 1, 30, 30], `${name}: tab Open button`);
  rect(doc, [card.x + 1, card.y + 1, card.width - 2, card.height - 2], `${name}: scrollable document`);

  const inset = spec.width <= 520 ? 7 : 11;
  const compact = spec.width <= 720;
  const headlineHeight = (compact ? 114 : 62) - (webkitReference ? 2 : 0);
  rect(header, [doc.x + inset, doc.y + inset, doc.width - 2 * inset, headlineHeight], `${name}: document header`);
  near(title.x, header.x + 4, `${name}: filename left inset`);
  near(title.y, header.y + 25, `${name}: filename below kicker`, 3);
  const barWidth = compact ? header.width - 8 : 198.27;
  rect(exports, [right(header) - barWidth - 4, compact ? bottom(header) - 36 : header.y + (header.height - 34) / 2,
    barWidth, 34], `${name}: export actions`);
  const dataWidth = compact ? (barWidth - 46) / 2 : 84;
  const smfWidth = compact ? dataWidth : 68.27;
  rect(data, [exports.x, exports.y, dataWidth, 34], `${name}: payload export`);
  rect(smf, [right(data) + 6, data.y, smfWidth, 34], `${name}: SMF export`);
  rect(tag, [right(smf) + 6, data.y, 34, 34], `${name}: Tag icon export`);

  const { columns, metricHeight } = spec;
  const rows = 4 / columns;
  rect(metrics, [header.x, bottom(header) + 10, header.width, rows * metricHeight + (rows - 1) * 8], `${name}: metrics grid`);
  const cells = await ui.metric.all();
  assert.equal(cells.length, 4, `${name}: four metadata tiles`);
  const cellWidth = (metrics.width - (columns - 1) * 8) / columns;
  for (const [i, label] of ['原始大小', 'SMF 大小', '压缩率', '头部'].entries()) {
    const cell = cells[i];
    rect(await box(cell), [metrics.x + (i % columns) * (cellWidth + 8),
      metrics.y + Math.floor(i / columns) * (metricHeight + 8), cellWidth, metricHeight], `${name}: metric ${i + 1}`);
    await cell.getByText(label, { exact: true }).waitFor();
  }
  await cells[0].getByText('20 B', { exact: true }).waitFor();
  await cells[1].getByText(`${file.buffer.length} B`, { exact: true }).waitFor();

  near(main.x, metrics.x, `${name}: main left edge`);
  near(main.y, bottom(metrics) + 10, `${name}: main follows metrics`);
  near(main.width, metrics.width, `${name}: main width`);
  near(flow.x, main.x, `${name}: flow left edge`);
  near(flow.y, main.y, `${name}: flow on first row`);
  if (spec.width > 920) {
    near(flow.width, (main.width - 9) * 1.18 / 2, `${name}: desktop flow column width`);
    near(settings.x, right(flow) + 9, `${name}: settings beside flow`);
    near(settings.y, flow.y, `${name}: desktop cards share a row`);
    near(right(settings), right(main), `${name}: desktop settings reach main edge`);
  } else {
    near(flow.width, main.width, `${name}: full-width flow`);
    near(settings.x, main.x, `${name}: settings left edge`);
    near(settings.width, main.width, `${name}: full-width settings`);
    near(settings.y, bottom(flow) + 9, `${name}: settings follow flow`);
  }
  near(preview.x, main.x, `${name}: preview starts at main edge`);
  near(preview.width, main.width, `${name}: preview spans all main lanes`);
  near(preview.y, Math.max(bottom(flow), bottom(settings)) + 9, `${name}: preview follows information cards`);
  assert.ok(preview.height >= 219, `${name}: preview retains a usable card`);
  if (spec.width > 920) near(bottom(preview), bottom(doc) - inset, `${name}: desktop preview fills the remaining grid`, 2);

  const blocks = await Promise.all(ui.stage.map(box));
  near(stages.x, flow.x + 14, `${name}: flow stage gutter`);
  for (const [i, block] of blocks.entries()) {
    near(block.height, 82, `${name}: stage ${i + 1} height`);
    if (spec.width <= 520) {
      near(block.x, stages.x, `${name}: vertical stage ${i + 1} left edge`);
      near(block.width, stages.width, `${name}: vertical stage ${i + 1} width`);
      if (i) near(block.y, bottom(blocks[i - 1]) + 34, `${name}: vertical arrow slot`);
    } else {
      near(block.y, blocks[0].y, `${name}: horizontal stage ${i + 1} alignment`);
      near(block.width, blocks[0].width, `${name}: horizontal stages have equal widths`);
      if (i) assert.ok(block.x > right(blocks[i - 1]), `${name}: horizontal arrow separates stages`);
    }
  }
  if (screenshots) console.log(`${name}: ${JSON.stringify({ card, header, exports, metrics, flow, settings, preview })}`);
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

async function previewAndSettings(page, ui, spec, name, legacy) {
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
  const inset = legacy ? 14 : spec.width <= 520 ? 13 : 18;
  near(hex.x, preview.x + inset, `${name}: preview inset`);
  near(hex.width, preview.width - 2 * inset, `${name}: preview inner width`);
  assert.ok(hex.height >= 91, `${name}: preview scroller has a usable vertical viewport`);
  near(row.width, legacy ? Math.max(680, hex.width - 22) : Math.max(634, hex.width - 24), name + ': fixed minimum lane extents');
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
  const level = () => legacy ? ui.level.inputValue() : ui.level.getAttribute('aria-valuenow');
  assert.equal(await level(), '9', `${name}: starts at the loaded compression setting`);
  await ui.level.press('ArrowLeft');
  assert.equal(await level(), '8', `${name}: scrolling preserves slider keyboard operation`);
  assert.ok(await ui.smf.isDisabled() && await ui.tag.isDisabled(), `${name}: dirty settings block container and Tag exports`);
  assert.ok(await ui.data.isEnabled(), `${name}: raw payload stays exportable`);
}

async function checkBoundedPreview(page, ui, spec, name, legacy) {
  if (legacy) await ui.open.locator('input[type="file"]').setInputFiles(longPreview);
  else {
    const chooser = page.waitForEvent('filechooser');
    await ui.open.click();
    await (await chooser).setFiles(longPreview);
  }
  await ui.strip.getByRole('tab', { name: longPreview.name, selected: true, exact: true }).waitFor();
  await ui.preview.getByText(legacy ? '前 256 / 300 字节' : 'First 256 / 300 bytes', { exact: true }).waitFor();
  const vertical = legacy ? ui.hex : ui.hex.getByTestId('smf-hex-scroll-y');
  const last = ui.offset(ui.rows.last());
  assert.equal(await ui.rows.count(), 16, `${name}: preview is capped at sixteen rows`);
  assert.equal(clean(await last.textContent()), '000000F0', `${name}: last row starts at byte 0xF0`);
  assert.equal(await ui.hex.getByText('00000100', { exact: true }).count(), 0, `${name}: no row at byte 0x100`);
  const [previewCard, doc] = await Promise.all([box(ui.preview), box(ui.doc)]);
  if (!legacy) {
    assert.ok(previewCard.height >= 240 && previewCard.height <= 430, name + ': long preview stays bounded');
    assert.ok(previewCard.width <= doc.width + 1);
  } else if (spec.width === 390) near(previewCard.height, 220, `${name}: long preview does not stretch the phone card`);
  else near(bottom(previewCard), bottom(doc) - 11, `${name}: long preview still fills the desktop grid`, 2);
  await visibleAtCenter(ui.hex, ui.card, `${name}: long preview`);
  const [hex, initialX, [initialY, scrollable]] = await Promise.all([
    box(ui.hex), ui.hex.evaluate(node => node.scrollLeft),
    vertical.evaluate(node => [node.scrollTop, node.scrollHeight - node.clientHeight]),
  ]);
  const minScroll = !legacy || spec.width === 390 ? 100 : 80;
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

async function run(browser, rawUrl, legacy, spec) {
  const url = new URL(rawUrl);
  const name = `${legacy ? 'legacy' : 'nsh'}-${browser.browserType().name()}-${spec.width}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(() => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', 'dark');
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = key => page.getByTestId(key);
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const nav = legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle');
    await page.goto(url.href);
    if (legacy) await referenceShellReady(page);
    await nav.waitFor();
    if (!await sidebar.isVisible()) await nav.click();
    await sidebar.getByRole('button', { name: 'SMF Container', exact: true }).click();
    if (legacy && await sidebar.isVisible()) await nav.click();
    await sidebar.waitFor({ state: 'hidden' });
    const workspace = legacy ? page.locator('.smf-page-host') : id('smf-workspace');
    if (legacy) await workspace.locator('.smf-empty .smf-file-input').setInputFiles(file);
    else {
      const chooser = page.waitForEvent('filechooser');
      await workspace.getByTestId('smf-open').click();
      await (await chooser).setFiles(file);
    }

    const cell = (old, modern) => legacy ? workspace.locator(old) : workspace.getByTestId(modern);
    const strip = cell('.smf-tab-strip', 'document-tab-strip');
    const header = cell('.smf-document-header', 'smf-document-header');
    const settings = cell('.smf-settings-card', 'smf-settings');
    const stages = cell('.smf-flow', 'smf-flow-stages');
    const inner = (row, key) => legacy ? row.locator(`.${key}`) : row.getByTestId(`smf-hex-${key}`);
    const ui = { strip, header, settings, stages,
      card: cell('.smf-workspace-card', 'smf-card'), doc: cell('.smf-document', 'smf-document'),
      tab: cell('.smf-tab', 'document-tab-frame'), open: cell('.smf-tab-add', 'smf-open-tab'),
      title: cell('.smf-document-header h2', 'smf-file-name'), exports: cell('.smf-header-actions', 'smf-export-actions'),
      data: legacy ? header.getByRole('button', { name: '原始文件', exact: true }) : id('smf-save-payload'),
      smf: legacy ? header.getByRole('button', { name: 'SMF', exact: true }) : id('smf-save-container'),
      tag: legacy ? header.getByRole('button', { name: '导出 Tag', exact: true }) : id('smf-save-tag'),
      metrics: cell('.smf-summary-grid', 'smf-metrics'), metric: cell('.smf-summary-card', 'smf-metric'),
      main: cell('.smf-main-grid', 'smf-main'), flow: cell('.smf-flow-card', 'smf-flow'),
      stage: ['payload', 'zlib', 'container'].map((key, i) => legacy ? stages.locator(':scope > div').nth(i) : stages.getByTestId(`smf-flow-stage-${key}`)),
      preview: cell('.smf-preview-card', 'smf-preview'), hex: cell('.smf-hex', 'smf-hex-preview'),
      rows: cell('.smf-hex-line', 'smf-hex-line'), offset: row => inner(row, 'offset'),
      bytes: row => inner(row, 'bytes'), ascii: row => inner(row, 'ascii'),
      layout: legacy ? settings.locator('.ui-select-trigger') : settings.getByRole('combobox', { name: 'Header layout', exact: true }),
      level: legacy ? settings.locator('input[type="range"]') : settings.getByRole('slider', { name: 'zlib level', exact: true }),
      presets: cell('.smf-presets', 'smf-presets'), rebuild: cell('.smf-rebuild', 'smf-rebuild'),
    };
    await strip.getByRole('tab', { name: filename, selected: true, exact: true }).waitFor();
    assert.equal(clean(await ui.title.textContent()), filename, `${name}: opened the real SMF container`);
    if (legacy) assert.equal(await ui.open.getAttribute('aria-label'), '添加文件');
    else assert.ok(await ui.open.and(strip.getByRole('button', { name: 'Open files', exact: true })).isVisible(), `${name}: icon tab action remains named`);
    for (const [control, label] of [[ui.data, legacy ? '原始文件' : 'Raw file'], [ui.smf, 'SMF'], [ui.tag, legacy ? '导出 Tag' : 'Export tag']]) {
      assert.ok(await control.and(header.getByRole('button', { name: label, exact: true })).isVisible(), `${name}: export ${label} remains named`);
      assert.ok(await control.isEnabled(), `${name}: uploaded SMF permits ${label} export`);
    }
    await settle(page);
    try {
      if (!legacy) await studioGeometry(page, ui, spec, name);
      else await geometry(ui, spec, name, legacy && browser.browserType().name() === 'webkit');
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `smf-layout-${name}.png`), animations: 'disabled' });
    }
    await previewAndSettings(page, ui, spec, name, legacy);
    if (!legacy) {
      await id('smf-restore').click();
      assert.equal(await ui.level.getAttribute('aria-valuenow'), '9');
      assert.ok(await ui.smf.isEnabled() && await ui.tag.isEnabled(), 'restore enables built outputs');
    }
    if (spec.width === 1440 || spec.width === 390) await checkBoundedPreview(page, ui, spec, name, legacy);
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
      for (const [url, legacy] of [[legacyUrl, true], [nshUrl, false]]) {
        if (url) for (const spec of cases) await run(browser, url, legacy, spec);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
