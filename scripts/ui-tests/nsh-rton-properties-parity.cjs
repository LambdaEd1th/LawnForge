// Set LEGACY_UI_TEST_URL to run the same geometry assertions on Dioxus.
// Supplying only LEGACY_UI_TEST_URL runs the reference app on its own.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const screenshotDir = process.env.NSH_SCREENSHOT_DIR;
const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const filename = 'sunflower-inspector.json';
const fixture = { name: filename, testId: 'rton-workspace', oldHost: '.rton-page-host', files: [{
  name: filename,
  mimeType: 'application/json',
  buffer: Buffer.from(JSON.stringify({
    className: 'Sunflower',
    nested: { seedCost: 50, category: 'plant', cooldown: 7.5, labels: ['producer', 'support'] },
    note: 'Same synthetic fixture in both apps.', probes: [false, 3],
  }, null, 2)),
}] };
const viewports = [
  { width: 1440, height: 960, theme: 'dark', panel: [1038, 88, 390, 860],
    control: [31, 32, 35], stroke: [48, 50, 53], stat: [31, 32, 35] },
  { width: 390, height: 844, theme: 'light', panel: [0, 345, 390, 492],
    control: [239, 240, 241], stroke: [221, 223, 226], stat: [255, 255, 255] },
];
const statKeys = ['nodes', 'objects', 'arrays', 'depth'];
const metaKeys = ['name', 'input', 'output'];
const activeColor = [51, 204, 187];
const activeInk = [23, 24, 26];
const clean = value => value.replace(/[\u2066-\u2069]/g, '').trim();
const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
function near(actual, expected, message, tolerance = 1) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${message}: expected ${expected}, got ${actual}`);
}

function color(actual, expected, message, alpha = 1) {
  const digits = actual.match(/-?\d*\.?\d+/g)?.map(Number) ?? [];
  assert.ok(digits.length >= 3, `${message}: ${actual} is a CSS color`);
  const scale = actual.startsWith('color(srgb ') ? 255 : 1;
  expected.forEach((value, index) => near(digits[index] * scale, value, `${message} channel ${index}`));
  near(digits[3] ?? 1, alpha, `${message} alpha`, 0.01);
}

async function measure(locator) {
  return locator.evaluate(node => {
    const { x, y, width, height } = node.getBoundingClientRect();
    const computed = getComputedStyle(node);
    const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    let glyph;
    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
      if (!text.data.replace(/[\u2066-\u2069]/g, '').trim()) continue;
      const span = document.createRange();
      span.selectNodeContents(text);
      const bounds = span.getBoundingClientRect();
      if (!bounds.width || !bounds.height) continue;
      const style = getComputedStyle(text.parentElement);
      glyph = { x: bounds.x, right: bounds.right, ink: style.color, size: parseFloat(style.fontSize), weight: style.fontWeight };
      break;
    }
    return { x, y, width, height, glyph, fill: computed.backgroundColor, stroke: border.borderTopColor,
      radius: parseFloat(computed.borderTopLeftRadius), border: parseFloat(border.borderTopWidth) };
  });
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function checkTabPaint(active, idle, name) {
  const [selected, other] = await Promise.all([measure(active), measure(idle)]);
  color(selected.fill, activeColor, `${name}: active teal pill`);
  color(selected.glyph.ink, activeInk, `${name}: active pill ink`);
  color(other.fill, [0, 0, 0], `${name}: idle pill is transparent`, 0);
  for (const [label, tab] of [['active', selected], ['idle', other]]) {
    near(tab.height, 36, `${name}: ${label} pill height`);
    near(tab.radius, 12, `${name}: ${label} pill radius`);
    assert.equal(tab.border, 0, `${name}: ${label} pill has no border`);
    near(tab.glyph.size, 11, `${name}: ${label} tab label size`);
  }
}

async function checkFocusRing(tab, name, visible) {
  const ring = await tab.evaluate(node => {
    const style = getComputedStyle(node);
    return style.outlineStyle !== 'none' ? {
      ink: style.outlineColor, width: parseFloat(style.outlineWidth), offset: parseFloat(style.outlineOffset),
    } : null;
  });
  assert.equal(Boolean(ring), visible, `${name}: correct focus ring visibility`);
  if (ring) {
    color(ring.ink, activeColor, `${name}: focus ring uses the tab accent`);
    near(ring.width, 2, `${name}: focus ring width`);
    near(ring.offset, 2, `${name}: focus ring offset`);
  }
}

async function verifyGeometry(ui, spec, name) {
  const { sheet, track, propertiesTab, indexTab, header, metadata, stats, cells, values, counts } = ui;
  const [shell, nav, left, rightTab, title, meta, summary] = await Promise.all([
    sheet, track, propertiesTab, indexTab, header, metadata, stats,
  ].map(measure));
  for (const [i, part] of ['x', 'y', 'width', 'height'].entries()) {
    near(shell[part], spec.panel[i], `${name}: sheet ${part}`, 1.5);
  }
  near(shell.radius, 28, `${name}: sheet top-left radius`);
  near(nav.x - shell.x, 18, `${name}: tab track side inset`);
  near(nav.y - shell.y, spec.width === 390 ? 33 : 18, `${name}: tab track vertical inset`);
  near(nav.height, 44, `${name}: tab track height`);
  near(nav.radius, 16, `${name}: tab track radius`);
  near(left.x - nav.x, 4, `${name}: first pill inset`);
  near(left.y - nav.y, 4, `${name}: pill top inset`);
  near(right(nav) - right(rightTab), 4, `${name}: last pill inset`);
  near(rightTab.x - right(left), 3, `${name}: pill gap`);
  near(left.width, rightTab.width, `${name}: equal pill widths`);
  color(nav.fill, spec.control, `${name}: track fill`);
  color(nav.stroke, spec.stroke, `${name}: track stroke`);
  await checkTabPaint(propertiesTab, indexTab, name);

  const [headerHeight, metadataHeight, statsHeight] = [76.5, 100.5, 189];
  for (const [box, height, label] of [[title, headerHeight, 'header'], [meta, metadataHeight, 'metadata'], [summary, statsHeight, 'stats']]) {
    near(box.height, height, `${name}: ${label} height`);
    near(box.width, 354, `${name}: ${label} width`);
    near(box.x, nav.x, `${name}: ${label} starts at track edge`);
    near(box.radius, 16, `${name}: ${label} radius`);
    color(box.stroke, spec.stroke, `${name}: ${label} stroke`);
    color(box.fill, spec.control, `${name}: ${label} fill`, label === 'header' ? 0.78 : 1);
  }
  for (const [a, b] of [[nav, title], [title, meta], [meta, summary]]) {
    near(b.y - bottom(a), 10, `${name}: gap between sections`);
  }
  await header.getByText('File properties', { exact: true }).waitFor();
  await header.getByText('Current file', { exact: true }).waitFor();
  const [file, input, output] = await Promise.all(values.map(locator => locator.textContent().then(clean)));
  assert.equal(file, filename, `${name}: file name`);
  assert.equal(input, 'Text', `${name}: file input kind`);
  assert.equal(output, '257 B · JSON', `${name}: output size and format`);
  const valueBoxes = await Promise.all(values.map(measure));
  valueBoxes.forEach((value, index) => {
    near(right(meta) - value.glyph.right, 13, `${name}: metadata value ${index + 1} right aligned`, 2);
    near(value.y - valueBoxes[0].y, index * 27.5, `${name}: metadata row pitch`);
    near(value.glyph.size, 13, `${name}: metadata value size`);
  });

  assert.equal(await cells.count(), 4, `${name}: four stat tiles`);
  const statText = await Promise.all(counts.map(locator => locator.textContent().then(clean)));
  assert.deepEqual(statText, ['13', '2', '2', '3'], `${name}: node, object, array and depth counts`);
  const [first, second, third, fourth] = await Promise.all((await cells.all()).map(measure));
  for (const [index, tile] of [first, second, third, fourth].entries()) {
    near(tile.width, 160.5, `${name}: tile ${index + 1} width`);
    near(tile.height, 66, `${name}: tile ${index + 1} height`);
    near(tile.radius, 10, `${name}: tile ${index + 1} radius`);
    color(tile.fill, spec.stat, `${name}: tile ${index + 1} fill`);
    color(tile.stroke, spec.stroke, `${name}: tile ${index + 1} stroke`);
  }
  near(first.x - summary.x, 13, `${name}: stat grid side inset`);
  near(first.y - summary.y, 37, `${name}: stat heading plus upper inset`);
  near(second.y, first.y, `${name}: first pair shares a row`);
  near(fourth.y, third.y, `${name}: second pair shares a row`);
  near(second.x - right(first), 7, `${name}: stat column gap`);
  near(third.y - bottom(first), 7, `${name}: stat row gap`);
  near(third.x, first.x, `${name}: first stat column aligns`);
  near(fourth.x, second.x, `${name}: second stat column aligns`);
  near(bottom(summary) - bottom(fourth), 13, `${name}: stat grid bottom inset`);
  for (const item of await Promise.all(counts.map(measure))) near(item.glyph.size, 20, `${name}: large stat numerals`);
  if (screenshotDir) console.log(`${name} ${JSON.stringify({ panel: spec.panel, header: title.height,
    meta: meta.height, stats: summary.height, cell: first.height, track: nav.height })}`);
}

async function run(engine, { url: rawUrl, legacy }, spec) {
  const url = new URL(rawUrl);
  const name = `${legacy ? 'legacy' : 'nsh'}-${engine.name()}-${spec.width}-${spec.theme}`;
  const context = await engine.browser.newContext({ viewport: { width: spec.width, height: spec.height },
    colorScheme: spec.theme, locale: 'en-US', reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
    }, spec.theme);
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = value => page.getByTestId(value);
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const toggle = legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await toggle.waitFor();
    if (legacy) {
      await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    }
    if (!await sidebar.isVisible()) await toggle.click();
    await (legacy ? sidebar.locator('button[data-tool="rton"]')
      : sidebar.getByRole('button', { name: 'RTON Editor', exact: true })).click();
    await openLoadedFixture(page, legacy, 'rton', fixture);

    const tool = legacy ? page.locator('.tk-tool-slot--active') : id('rton-workspace');
    const handle = legacy ? tool.locator('.ui-tool-drawer-handle') : tool.getByTestId('tool-drawer-handle');
    const drawer = legacy ? tool.locator('.ui-tool-drawer-panel:visible') : id('tool-drawer-panel').filter({ visible: true });
    const sheet = legacy ? page.locator('#rton-inspector-sheet').locator('..') : id('rton-inspector-sheet');
    const backdrop = legacy ? sheet.locator('..').locator('.ui-context-sheet-backdrop') : id('rton-inspector-backdrop');
    const props = legacy ? sheet.locator('.rton-inspector-summary') : sheet.getByTestId('rton-inspector-properties');
    const index = legacy ? sheet.locator('.rton-index-panel') : sheet.getByTestId('rton-index-panel');
    const track = legacy ? sheet.locator('.rton-inspector-tabs') : sheet.getByTestId('rton-inspector-tabs');
    const propertiesTab = track.getByRole('tab', { name: 'File properties', exact: true });
    const indexTab = track.getByRole('tab', { name: 'Inspector', exact: true });
    const header = legacy ? props.locator('.panel-header') : props.getByTestId('rton-inspector-properties-header');
    const metadata = legacy ? props.locator('.file-summary-meta-section') : props.getByTestId('rton-inspector-properties-metadata');
    const stats = legacy ? props.locator('.file-summary-stats-section') : props.getByTestId('rton-inspector-properties-stats');
    const cells = legacy ? stats.locator('.stat-cell') : stats.getByTestId('rton-inspector-stat-cell');
    const values = metaKeys.map((key, i) => legacy ? metadata.locator('dd').nth(i)
      : metadata.getByTestId(`rton-inspector-property-${key}`));
    const counts = statKeys.map((key, i) => legacy ? cells.nth(i).locator('strong')
      : stats.getByTestId(`rton-inspector-stat-${key}`));
    const open = async () => {
      if (!await drawer.isVisible()) await handle.click();
      const trigger = legacy ? drawer.getByRole('button', { name: 'Inspector sections', exact: true })
        : drawer.getByTestId('rton-inspector');
      await trigger.click();
      await sheet.waitFor();
      await props.waitFor();
      assert.equal(await propertiesTab.getAttribute('aria-selected'), 'true', `${name}: File properties opens by default`);
      assert.notEqual(await indexTab.getAttribute('aria-selected'), 'true', `${name}: Inspector opens inactive`);
    };
    await open();
    await counts[3].waitFor();
    await values[2].filter({ hasText: /257\s*B.*JSON/ }).waitFor();
    await page.mouse.move(4, 4);
    await settle(page);
    try {
      await verifyGeometry({ sheet, track, propertiesTab, indexTab, header, metadata, stats, cells, values, counts }, spec, name);
      await checkFocusRing(propertiesTab, name, engine.name() === 'chromium');
      const scrim = await measure(backdrop);
      near(scrim.radius, 16, `${name}: backdrop corner radius`);
      color(scrim.fill, [12, 26, 23], `${name}: backdrop fill`, 0.22);
    } finally {
      if (screenshotDir) await page.screenshot({ path: join(screenshotDir, `rton-properties-${name}.png`), animations: 'disabled' });
    }

    await indexTab.click();
    await index.waitFor();
    await props.waitFor({ state: 'hidden' });
    assert.equal(await indexTab.getAttribute('aria-selected'), 'true', `${name}: Inspector becomes selected`);
    await index.getByText('className', { exact: true }).first().waitFor();
    await page.mouse.move(4, 4);
    await settle(page);
    await checkTabPaint(indexTab, propertiesTab, name);
    await checkFocusRing(indexTab, name, engine.name() === 'chromium');
    await propertiesTab.click();
    await props.waitFor();
    await index.waitFor({ state: 'hidden' });
    assert.equal(await propertiesTab.getAttribute('aria-selected'), 'true', `${name}: returning restores File properties`);
    assert.equal(clean(await values[0].textContent()), filename, `${name}: switching sections preserves current file`);
    await page.keyboard.press('Escape');
    await sheet.waitFor({ state: 'hidden' });
    await open();
    await backdrop.click({ position: { x: 10, y: 26 } });
    await sheet.waitFor({ state: 'hidden' });

    if (!legacy) {
      await open();
      await propertiesTab.press('ArrowRight');
      await index.waitFor();
      await indexTab.press('ArrowLeft');
      await props.waitFor();
      await settle(page);
      await checkFocusRing(propertiesTab, name, true);
      const close = sheet.getByTestId('rton-close-index')
        .and(sheet.getByRole('button', { name: 'Close menu', exact: true }));
      await close.press('Enter');
      await sheet.waitFor({ state: 'hidden' });
    }
    assert.deepEqual(errors, [], `${name}: no browser errors`);
    console.log(`${name}: properties shell, metadata, stats and tab interactions match the reference`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshotDir) await mkdir(screenshotDir, { recursive: true });
  const targets = [];
  if (legacyUrl) targets.push({ url: legacyUrl, legacy: true });
  if (nshUrl) targets.push({ url: nshUrl, legacy: false });
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const target of targets) for (const viewport of viewports) {
        await run({ browser, name: engine.name.bind(engine) }, target, viewport);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
