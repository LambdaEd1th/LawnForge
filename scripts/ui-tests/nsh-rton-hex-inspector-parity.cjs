// Check the legacy inspector's grouped content and measured layout. An
// optional LEGACY_UI_TEST_URL exercises the same expectations on Dioxus;
// the regular packaged Web test only requires an NSH build.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { hexAddress, hexByteSelector } = require('./rton-hex-selectors.cjs');
const { closeRtonFiles } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'hex-inspector.rton';
const ascii = (tag, value) => Buffer.concat([Buffer.of(tag, value.length), Buffer.from(value, 'ascii')]);
const definition = value => ascii(0x90, value);
// An actual RTON v1 object, with ASCII table definitions, a reference to
// the second entry, a plain bool tag, and an uninterned inline string.
const parts = [Buffer.from('RTON\x01\0\0\0', 'binary'),
  definition('lead'), definition('garden'), definition('again'), Buffer.of(0x91, 1),
  definition('flag'), Buffer.of(0x01), definition('inline'), ascii(0x81, 'literal'),
  Buffer.of(0xff), Buffer.from('DONE')];
const binary = Buffer.concat(parts);
const [def, ref, bool, direct] = [1, 4, 6, 8].map(i => parts.slice(0, i)
  .reduce((offset, part) => offset + part.length, 0));

const clean = value => value.replace(/[\u2066-\u2069]/g, '').trim();
const shortOffset = value => `0x${value.toString(16).toUpperCase()}`;
const offsetLabel = value => `0x${hexAddress(value)}`;
const bottom = box => box.y + box.height;
const right = box => box.x + box.width;
const sectionTitles = { basic: '', tag: 'Tag', payload: 'Payload', varint: 'VarInt',
  'string-table': 'String Table', 'ascii-run': 'Nearby ASCII' };

function near(actual, expected, label, tolerance = 1) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}px, got ${actual}px`);
}

function locators(page, legacy) {
  const panel = legacy ? page.locator('.rton-hex-inspector') : page.getByTestId('rton-hex-inspector');
  const section = (id) => legacy
    ? panel.locator('.rton-hex-inspector-section').filter({ has: id === 'basic'
      ? page.getByText('Offset', { exact: true })
      : page.getByRole('heading', { name: sectionTitles[id], exact: true }) })
    : panel.getByTestId(`rton-hex-inspector-section-${id}`);
  return { panel, section,
    header: legacy ? panel.locator('.rton-hex-inspector-header') : panel.getByTestId('rton-hex-inspector-header'),
    preview: legacy ? panel.locator('.rton-hex-inspector-preview') : panel.getByTestId('rton-hex-inspector-preview'),
    sectionList: panel.locator(legacy ? '.rton-hex-inspector-section' : '[data-testid^="rton-hex-inspector-section-"]'),
    row: id => section(id).locator(legacy ? '.rton-hex-inspector-row' : '[data-testid="rton-hex-inspector-row"]'),
    cell: offset => legacy ? page.locator('.rton-hex-byte').nth(offset) : page.locator(hexByteSelector(offset)),
  };
}

async function openBinary(page, legacy) {
  await page.addInitScript(() => {
    localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
    localStorage.setItem('ed1ths-pvz-toolkit-appearance', 'dark');
  });
  await page.goto(legacy ? legacyUrl : url);
  const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : page.getByTestId('lawnforge-sidebar');
  if (legacy) {
    await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    await page.waitForFunction(() => getComputedStyle(document.querySelector('.tk-appbar')).position === 'fixed');
  } else await page.getByTestId('lawnforge-welcome').waitFor();
  if (!await sidebar.isVisible()) {
    await (legacy ? page.locator('.tk-appbar .tk-icon-button').first() : page.getByTestId('lawnforge-nav-toggle')).click();
  }
  await (legacy ? sidebar.locator('button[data-tool="rton"]') : sidebar.getByRole('button', { name: 'RTON Editor', exact: true })).click();
  if (legacy) {
    await page.locator('.tk-tool-slot--active .rton-page-host').evaluate((node, [bytes, name]) => {
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(new File([new Uint8Array(bytes)], name, { type: 'application/octet-stream' }));
      for (const type of ['dragenter', 'dragover', 'drop']) {
        node.dispatchEvent(new DragEvent(type, { dataTransfer, bubbles: true, cancelable: true }));
      }
    }, [[...binary], filename]);
  } else {
    const picking = page.waitForEvent('filechooser');
    await page.getByTestId('rton-workspace').getByTestId('rton-open-empty').click();
    await (await picking).setFiles({ name: filename, mimeType: 'application/octet-stream', buffer: binary });
  }
  const files = legacy ? page.locator('#rton-file-sheet') : page.getByTestId('rton-files');
  await (legacy ? files.locator('.file-list-virtual-row').getByText(filename, { exact: true }).first()
    : files.getByRole('button', { name: filename, exact: true })).click();
  await (legacy ? page.locator('.rton-hex-editor') : page.getByTestId('rton-hex')).waitFor();
  if (legacy) {
    const close = page.locator('.tk-tool-slot--active').getByRole('button', { name: 'Close menu', exact: true }).first();
    if (await close.isVisible()) await close.click();
    await files.waitFor({ state: 'hidden' });
  } else {
    await closeRtonFiles(page);
  }
  await page.evaluate(() => document.fonts.ready);
}

async function checkGeometry(ui, legacy) {
  const [panel, header, basic, preview, rowBoxes] = await Promise.all([
    ui.panel.boundingBox(), ui.header.boundingBox(), ui.section('basic').boundingBox(), ui.preview.boundingBox(),
    ui.row(legacy ? 'basic' : 'varint').evaluateAll(rows => rows.slice(0, 2).map(row => [...row.children].map(part => {
      const { x, y, width } = part.getBoundingClientRect();
      const walker = document.createTreeWalker(part, NodeFilter.SHOW_TEXT);
      let glyph = walker.nextNode();
      while (glyph && !glyph.textContent.trim()) glyph = walker.nextNode();
      const style = getComputedStyle(glyph?.parentElement || part);
      return { x, y, width, fontSize: style.fontSize };
    }))),
  ]);
  near(panel.width, 310, 'default inspector width');
  near(header.y, panel.y, 'header at the top of the right pane');
  near(header.height, legacy ? 34.55 : 56, 'pinned header height');
  near(basic.y, bottom(header), 'first section directly follows the header');
  if (legacy) {
    near(basic.height, 126, 'five facts plus section insets and rule', 2);
  } else {
    near(basic.x - panel.x, 10, 'inset card at the leading edge');
    near(right(panel) - right(basic), 10, 'inset card at the trailing edge');
    const metric = ui.panel.getByTestId('rton-hex-inspector-metric');
    const boxes = await metric.evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().toJSON()));
    assert.equal(boxes.length, 3, 'one tile for each byte representation');
    for (const [i, box] of boxes.entries()) {
      near(box.width, boxes[0].width, 'equal metric widths');
      near(box.y, boxes[0].y, 'metrics share one row');
      if (i) near(box.x - right(boxes[i - 1]), 4, 'gap between metrics');
    }
    const bits = await ui.panel.getByTestId('rton-hex-inspector-bits').boundingBox();
    near(bits.y - bottom(boxes[0]), 8, 'bits follow metrics');
    near(bits.x, boxes[0].x, 'bits and metrics start together');
    near(right(bits), right(boxes[2]), 'bits and metrics end together');
    near((await ui.section('tag').boundingBox()).y - bottom(basic), 6, 'consistent gap between sections');
  }
  const [[firstLabel, firstValue], [secondLabel, secondValue]] = rowBoxes;
  const inset = legacy ? 10 : 22;
  near(firstLabel.x - panel.x, inset, 'lead section inset');
  if (legacy) near(firstLabel.y - basic.y, 10, 'top section inset');
  near(firstLabel.width, legacy ? 77.65 : 87.72, 'label track', 1.5);
  near(firstValue.x - firstLabel.x - firstLabel.width, 8, 'gap between label and value tracks');
  near(firstValue.x, secondValue.x, 'values share a left-aligned column');
  near(firstValue.x + firstValue.width, right(panel) - inset, 'value track ends at the section inset');
  near(secondLabel.y - firstLabel.y, legacy ? 22.19 : 25, 'fact row pitch');
  assert.equal(firstLabel.fontSize, '12px', 'sans-serif fact labels');
  assert.equal(firstValue.fontSize, legacy ? '11px' : '12px', 'mono fact values');
  near(preview.x, panel.x + inset, 'preview shares the section inset');
  near(preview.width, panel.width - 2 * inset, 'preview spans both tracks');
  near(preview.height, legacy ? 30 : 35, 'single-line ASCII preview', 2);
  return { rail: panel.width, header: header.height, basic: basic.height,
    labelTrack: firstLabel.width, valueTrack: firstValue.width,
    rowPitch: secondLabel.y - firstLabel.y, preview: preview.height };
}

async function checkStickyHeader(page, ui, legacy) {
  const original = page.viewportSize();
  await page.setViewportSize({ ...original, height: 560 });
  const scroller = legacy ? ui.panel : ui.panel.getByTestId('rton-hex-inspector-scroll');
  const node = await scroller.elementHandle();
  try {
    await page.waitForFunction(el => el.scrollHeight > el.clientHeight + 70, node);
    const [header, section, scroll] = await Promise.all([
      ui.header.boundingBox(), ui.section('basic').boundingBox(), scroller.boundingBox(),
    ]);
    await page.mouse.move(scroll.x + scroll.width / 2, scroll.y + 60);
    await page.mouse.wheel(0, 96);
    await page.waitForFunction(el => el.scrollTop >= 70, node);
    near((await ui.header.boundingBox()).y, header.y, 'header remains pinned while the inspector scrolls');
    assert.ok((await ui.section('basic').boundingBox()).y < section.y - 60, 'the facts scroll below the pinned header');
  } finally {
    await node.dispose();
    await page.setViewportSize(original);
  }
}

async function checkInspector(page, legacy, engine) {
  const ui = locators(page, legacy);
  const capture = async name => {
    if (screenshots) await ui.panel.screenshot({
      path: join(screenshots, `rton-hex-inspector-${engine}-${legacy ? 'dioxus' : 'nsh'}-${name}.png`),
      animations: 'disabled',
    });
  };
  const sections = async names => {
    assert.deepEqual(await ui.sectionList.evaluateAll((nodes, legacy) => nodes.map(node =>
      legacy ? node.querySelector('h3')?.textContent.trim() || '' : node.dataset.testid.split('rton-hex-inspector-section-')[1]), legacy),
    names.map(name => legacy ? sectionTitles[name] : name), 'only applicable sections, in legacy order');
    if (!legacy) {
      for (const name of names.filter(name => sectionTitles[name])) {
        const heading = await ui.section(name).evaluate(node => [...node.children].find(part => part.textContent.trim())?.textContent);
        assert.equal(clean(heading), sectionTitles[name], name + ' heading');
      }
    }
  };
  const rows = async (name, expected) => {
    const actual = await ui.row(name).evaluateAll(nodes => nodes.map(node => [...node.children].map(child => child.textContent)));
    assert.deepEqual(actual.map(parts => parts.map(clean)), expected, `${name} rows`);
  };
  const checkBasic = async () => {
    const metrics = [['Byte', '0x52'], ['Decimal', '82'], ['ASCII', 'R']];
    const region = ['Region', 'RTON header magic'];
    if (legacy) return rows('basic', [['Offset', '0x00000000'], ...metrics, region]);
    const actual = await ui.section('basic').getByTestId('rton-hex-inspector-metric')
      .evaluateAll(nodes => nodes.map(node => [...node.children].map(child => child.textContent)));
    assert.deepEqual(actual.map(parts => parts.map(clean)), metrics, 'live byte representations');
    await rows('basic', [region]);
    assert.equal(await ui.section('basic').getByText('Offset', { exact: true }).count(), 0,
      'the pinned address is not repeated in the facts');
  };
  const select = async offset => {
    await ui.cell(offset).click();
    await ui.header.getByText(offsetLabel(offset), { exact: true }).waitFor();
    if (!legacy) {
      const bits = ui.panel.getByTestId('rton-hex-inspector-bits');
      const binaryByte = binary[offset].toString(2).padStart(8, '0');
      assert.equal(clean(await bits.textContent()), binaryByte, 'bit order follows the byte');
      assert.equal(await bits.getAttribute('aria-label'), '0b' + binaryByte, 'one accessible binary value');
    }
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  };
  await ui.panel.waitFor();
  await select(0);
  assert.match(clean(await ui.header.textContent()), /^Byte Info\s*0x00000000$/);
  await sections(['basic', 'tag', 'varint', 'ascii-run']);
  await checkBasic();
  await ui.section('tag').getByText('Not a known RTON tag', { exact: true }).waitFor();
  await rows('tag', []);
  await rows('varint', [['Unsigned', '82'], ['ZigZag', '41'], ['Length', '1 bytes'], ['Bytes', '52'], ['Next', '0x00000001']]);
  await rows('ascii-run', [['Range', '0x00000000..0x00000004']]);
  assert.equal(clean(await ui.preview.textContent()), 'RTON');
  const geometry = await checkGeometry(ui, legacy);
  if (screenshots) console.log(`${engine}/${legacy ? 'Dioxus' : 'NSH'} ${JSON.stringify(geometry)}`);
  await capture('offset-0');

  await select(def);
  await sections(['basic', 'tag', 'payload', 'varint', 'string-table']);
  await rows('tag', [['Tag', 'StrAsciiDef · 0x90'], ['Category', 'string table'], ['Payload', 'ascii definition']]);
  await rows('payload', [['ascii string', 'lead'], ['Range', `${shortOffset(def + 1)}..${shortOffset(def + parts[1].length)}`]]);
  await rows('string-table', [['Mode', 'Definition'], ['Encoding', 'ASCII'], ['Table', 'ASCII'],
    ['Index', '0'], ['Length', '4'], ['Bytes', '4'], ['Text', 'lead'], ['Table counts', 'ASCII 0 · UTF-8 0']]);
  await capture('definition');
  await checkStickyHeader(page, ui, legacy);

  await select(ref);
  await sections(['basic', 'tag', 'payload', 'varint', 'string-table']);
  await rows('tag', [['Tag', 'StrAsciiRef · 0x91'], ['Category', 'string table'], ['Payload', 'ascii reference']]);
  await rows('payload', [['table index', '1'], ['Bytes', '01'], ['Range', `${shortOffset(ref + 1)}..${shortOffset(ref + 2)}`]]);
  await rows('string-table', [['Mode', 'Reference'], ['Encoding', 'ASCII'], ['Table', 'ASCII'],
    ['Index', '1'], ['Resolved', 'garden'], ['Table counts', 'ASCII 3 · UTF-8 0']]);

  await select(bool);
  await sections(['basic', 'tag', 'payload', 'varint']);
  await rows('tag', [['Tag', 'BoolTrue · 0x01'], ['Category', 'bool'], ['Payload', 'none']]);
  await rows('payload', [['bool', 'true']]);

  await select(direct);
  await sections(['basic', 'tag', 'payload', 'varint', 'string-table']);
  await rows('string-table', [['Mode', 'Direct'], ['Encoding', 'ASCII'], ['Length', '7'], ['Bytes', '7'], ['Text', 'literal']]);

  const mode = legacy ? page.locator('.rton-hex-mode-button') : page.getByTestId('rton-hex-mode');
  await mode.click();
  await ui.cell(0).click();
  await ui.cell(binary.length - 1).click({ modifiers: ['Shift'] });
  await page.keyboard.press('Delete');
  // Empty is a whole-editor state; the byte inspector's defensive no-byte
  // message should not replace it or leave its old caption visible.
  const empty = legacy ? page.locator('.rton-hex-empty') : page.getByTestId('rton-hex-empty');
  await empty.waitFor();
  assert.equal(clean(await empty.textContent()), 'No editable bytes');
  await ui.panel.waitFor({ state: 'hidden' });
  assert.equal(await ui.header.count(), 0, 'an invalid offset does not render a heading or stale badge');
  await sections([]);
  if (!legacy) {
    await page.getByTestId('rton-hex-summary').waitFor({ state: 'hidden' });
    // Don't click a replacement focus target: the empty editor must retain
    // keyboard focus so Undo brings the bytes and inspector back immediately.
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${mod}+z`);
    await empty.waitFor({ state: 'hidden' });
    await ui.panel.waitFor();
    await select(0);
    await checkBasic();
  }
}

async function run(engine, legacy) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 },
      locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    page.setDefaultTimeout(15_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await openBinary(page, legacy);
    await checkInspector(page, legacy, engine.name());
    assert.deepEqual(errors, [], 'no browser errors');
    console.log(`${engine.name()}/${legacy ? 'Dioxus' : 'NSH'}: Hex byte inspector contents and geometry`);
  } finally {
    await browser.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    if (legacyUrl) await run(engine, true);
    await run(engine, false);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
