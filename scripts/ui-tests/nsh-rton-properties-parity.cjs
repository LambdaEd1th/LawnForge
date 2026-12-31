// Verify the RTON properties panel in docked and compact layouts.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./loaded-fixtures.cjs');

const screenshotDir = process.env.NSH_SCREENSHOT_DIR;
const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const filename = 'sunflower-inspector.json';
const fixture = { name: filename, testId: 'rton-workspace', files: [{
  name: filename,
  mimeType: 'application/json',
  buffer: Buffer.from(JSON.stringify({
    className: 'Sunflower',
    nested: { seedCost: 50, category: 'plant', cooldown: 7.5, labels: ['producer', 'support'] },
    note: 'A long preview for the outline tree.', probes: [false, 3],
  }, null, 2)),
}] };
const viewports = [
  { width: 1440, height: 960, theme: 'dark', control: [31, 32, 35] },
  { width: 390, height: 844, theme: 'light', control: [239, 240, 241] },
];
const statKeys = ['nodes', 'objects', 'arrays', 'depth'];
const metaKeys = ['name', 'input', 'output'];
const activeColor = [51, 204, 187];
const clean = value => value.trim();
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
      if (!text.data.trim()) continue;
      const span = document.createRange();
      span.selectNodeContents(text);
      const bounds = span.getBoundingClientRect();
      if (!bounds.width || !bounds.height) continue;
      const style = getComputedStyle(text.parentElement);
      glyph = { x: bounds.x, right: bounds.right, ink: style.color, size: parseFloat(style.fontSize), weight: style.fontWeight };
      break;
    }
    return { x, y, width, height, glyph, fill: computed.backgroundColor,
      backdropFilter: computed.backdropFilter,
      radius: parseFloat(computed.borderTopLeftRadius), border: parseFloat(border.borderTopWidth) };
  });
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function checkTabPaint(active, idle, name, spec) {
  const [selected, other] = await Promise.all([measure(active), measure(idle)]);
  color(selected.fill, activeColor, `${name}: active teal pill`);
  color(selected.glyph.ink, [16, 33, 31], `${name}: active pill ink`);
  color(other.fill, spec.theme === 'dark' ? [32, 66, 64] : [224, 247, 245], `${name}: unselected tab uses the tonal surface`);
  for (const [label, tab] of [['active', selected], ['idle', other]]) {
    near(tab.height, 36, `${name}: ${label} pill height`);
    near(tab.radius, tab === selected || tab.x < selected.x ? 18 : 8, `${name}: ${label} pill radius`);
    assert.equal(tab.border, 0, `${name}: ${label} pill has no border`);
    near(tab.glyph.size, 13, `${name}: ${label} tab label size`);
  }
}

async function checkFocusRing(tab, name, visible, ink = activeColor) {
  const ring = await tab.evaluate(node => {
    const style = getComputedStyle(node);
    return style.outlineStyle !== 'none' ? {
      ink: style.outlineColor, width: parseFloat(style.outlineWidth), offset: parseFloat(style.outlineOffset),
    } : null;
  });
  assert.equal(Boolean(ring), visible, `${name}: correct focus ring visibility`);
  if (ring) {
    color(ring.ink, ink, `${name}: focus ring uses the tab accent`);
    near(ring.width, 2, `${name}: focus ring width`);
    near(ring.offset, 2, `${name}: focus ring offset`);
  }
}

async function verifyLayout({ sheet, track, propertiesTab, indexTab, metadata, stats }, spec, name) {
  const compact = spec.width === 390;
  const [shell, nav, left, last, close, meta, summary] = await Promise.all([
    sheet, track, indexTab, propertiesTab, sheet.getByTestId('rton-close-index'), metadata, stats,
  ].map(measure));
  const expected = compact ? [0, 287, 390, 550] : [1062, 212, 356, 682];
  for (const [i, part] of ['x', 'y', 'width', 'height'].entries()) {
    near(shell[part], expected[i], `${name}: panel ${part}`, 1.5);
  }
  near(shell.radius, compact ? 28 : 22, name + ': panel shape');
  color(shell.fill, compact ? [255, 255, 255] : [26, 27, 29], name + ': solid surface');
  near(nav.x - shell.x, compact ? 15 : 14, name + ': tab inset');
  near(nav.y - shell.y, compact ? 30 : 14, name + ': tabs below top edge or grabber');
  near(nav.height, 40, name + ': tab track height');
  assert.equal(nav.border, 0);
  near(left.x, nav.x, name + ': first tab starts the track');
  near(left.y - nav.y, 2, name + ': vertical tab inset');
  near(right(nav), right(last), name + ': properties ends the track');
  near(last.x - right(left), 2, name + ': tab gap');
  near(left.width, last.width, name + ': equal tabs');
  near(close.x - right(nav), 8, name + ': close has a dedicated target');
  near(close.width, 36, name + ': close button diameter');
  near(meta.x, nav.x, name + ': metadata aligns with tabs');
  near(meta.y - bottom(nav), 12, name + ': filename immediately follows the tabs');
  near(right(meta), right(close), name + ': aligned end edges');
  near(meta.height, 120, name + ': metadata height');
  near(meta.radius, 18, name + ': metadata shape');
  color(meta.fill, spec.control, name + ': tonal metadata');
  assert.equal(meta.border, 0);
  near(summary.x, meta.x, name + ': stats align with metadata');
  near(summary.width, meta.width, name + ': stats span the available width');
  near(summary.y - bottom(meta), 16, name + ': stats section gap');
  const kinds = sheet.getByTestId('rton-inspector-value-kind');
  const distribution = await kinds.evaluateAll(rows => rows.map(row => row.textContent));
  assert.deepEqual(distribution.map(s => clean(s).replace(/\s+/g, '')),
    ['Strings5', 'Numbers3', 'Booleans1'], name + ': value types counted across folded rows');
  assert.ok(bottom(await measure(kinds.last())) <= bottom(shell) - 12, name + ': all three types fit');
}

async function verifyGeometry(ui, spec, name) {
  const { metadata, stats, cells, values, counts, propertiesTab, indexTab } = ui;
  await verifyLayout(ui, spec, name);
  await checkTabPaint(propertiesTab, indexTab, name, spec);
  const [meta, summary] = await Promise.all([metadata, stats].map(measure));
  const [file, input, output] = await Promise.all(values.map(locator => locator.textContent().then(clean)));
  assert.equal(file, filename, `${name}: file name`);
  assert.equal(input, 'Text', `${name}: file input kind`);
  assert.equal(output, '257 B · JSON', `${name}: output size and format`);
  const valueBoxes = await Promise.all(values.map(measure));
  valueBoxes.forEach((value, index) => {
    if (index === 0) {
      near(value.x - meta.x, 60, name + ': file name follows its glyph');
      near(value.glyph.size, 15, name + ': file name hierarchy');
      return;
    }
    near(right(meta) - value.glyph.right, 14, `${name}: metadata value ${index + 1} right aligned`, 2);
    near(value.y - valueBoxes[0].y, 36 + (index - 1) * 28, `${name}: metadata row pitch`);
    near(value.glyph.size, 13, `${name}: metadata value size`);
  });

  assert.equal(await cells.count(), 4, `${name}: four stat tiles`);
  const statText = await Promise.all(counts.map(locator => locator.textContent().then(clean)));
  assert.deepEqual(statText, ['13', '2', '2', '3'], `${name}: node, object, array and depth counts`);
  const [first, second, third, fourth] = await Promise.all((await cells.all()).map(measure));
  for (const [index, tile] of [first, second, third, fourth].entries()) {
    near(tile.width, (summary.width - 6) / 2, `${name}: tile ${index + 1} width`);
    near(tile.height, index < 2 ? 64 : 76, `${name}: tile ${index + 1} height`);
    near(tile.radius, 16, `${name}: tile ${index + 1} radius`);
    const tonal = spec.theme === 'dark' ? [32, 66, 64] : [224, 247, 245];
    color(tile.fill, index < 2 ? tonal : spec.control, name + ': tile fill');
    assert.equal(tile.border, 0);
  }
  near(first.x - summary.x, 0, name + ': grid side inset');
  near(first.y - summary.y, 32, name + ': stats heading');
  near(second.y, first.y, `${name}: first pair shares a row`);
  near(fourth.y, third.y, `${name}: second pair shares a row`);
  near(second.x - right(first), 6, `${name}: stat column gap`);
  near(third.y - bottom(first), 6, `${name}: stat row gap`);
  near(third.x, first.x, `${name}: first stat column aligns`);
  near(fourth.x, second.x, `${name}: second stat column aligns`);
  near(bottom(summary) - bottom(fourth), 0, `${name}: stat grid bottom inset`);
  for (const item of await Promise.all(counts.map(measure))) near(item.glyph.size, 21, `${name}: large stat numerals`);
}

async function run(engine, rawUrl, spec) {
  const url = new URL(rawUrl);
  const name = `nsh-${engine.name()}-${spec.width}-${spec.theme}`;
  const context = await engine.browser.newContext({ viewport: { width: spec.width, height: spec.height },
    colorScheme: spec.theme, locale: 'en-US', reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', theme);
    }, spec.theme);
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = value => page.getByTestId(value);
    const sidebar = id('lawnforge-sidebar');
    const toggle = id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await toggle.waitFor();
    if (!await sidebar.isVisible()) await toggle.click();
    await sidebar.getByRole('button', { name: 'RTON Editor', exact: true }).click();
    await openLoadedFixture(page, 'rton', fixture);

    const docked = spec.width === 1440;
    const sheet = id(docked ? 'rton-inspector-dock' : 'rton-inspector-sheet');
    const backdrop = id('rton-inspector-backdrop');
    const props = sheet.getByTestId('rton-inspector-properties');
    const index = sheet.getByTestId('rton-index-panel');
    const track = sheet.getByTestId('rton-inspector-tabs');
    const propertiesTab = track.getByRole('tab', { name: 'Properties', exact: true });
    const indexTab = track.getByRole('tab', { name: 'Outline', exact: true });
    const metadata = props.getByTestId('rton-inspector-properties-metadata');
    const stats = props.getByTestId('rton-inspector-properties-stats');
    const cells = stats.getByTestId('rton-inspector-stat-cell');
    const values = metaKeys.map(key => metadata.getByTestId(`rton-inspector-property-${key}`));
    const counts = statKeys.map(key => stats.getByTestId(`rton-inspector-stat-${key}`));
    const open = async () => {
      const trigger = id('rton-toggle-outline');
      if (!docked || !await sheet.isVisible()) await trigger.click();
      await sheet.waitFor();
      if (await index.isVisible()) await propertiesTab.click();
      await props.waitFor();
      assert.equal(await propertiesTab.getAttribute('aria-selected'), 'true', `${name}: Properties is active`);
      assert.notEqual(await indexTab.getAttribute('aria-selected'), 'true', `${name}: Outline is inactive`);
    };
    await open();
    await counts[3].waitFor();
    await values[2].filter({ hasText: /257\s*B.*JSON/ }).waitFor();
    await page.mouse.move(4, 4);
    await settle(page);
    try {
      await verifyGeometry({ sheet, track, propertiesTab, indexTab, metadata, stats, cells, values, counts }, spec, name);
      await checkFocusRing(propertiesTab, name, false);
      if (docked) {
        assert.equal(await backdrop.count(), 0, 'a dock never blocks the editor');
      } else {
        const scrim = await measure(backdrop);
        near(scrim.radius, 16, `${name}: backdrop corner radius`);
        color(scrim.fill, [0, 0, 0], `${name}: neutral scrim`, 0.32);
        assert.equal(scrim.backdropFilter, 'none', `${name}: no blur behind the inspector`);
      }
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
    await checkTabPaint(indexTab, propertiesTab, name, spec);
    await checkFocusRing(indexTab, name, false);
    await propertiesTab.click();
    await props.waitFor();
    await index.waitFor({ state: 'hidden' });
    assert.equal(await propertiesTab.getAttribute('aria-selected'), 'true', `${name}: returning restores File properties`);
    assert.equal(clean(await values[0].textContent()), filename, `${name}: switching sections preserves current file`);
    if (docked) {
      await id('rton-toggle-outline').click();
      await sheet.waitFor({ state: 'hidden' });
    } else {
      await page.keyboard.press('Escape');
      await sheet.waitFor({ state: 'hidden' });
      await open();
      await backdrop.click({ position: { x: 10, y: 26 } });
      await sheet.waitFor({ state: 'hidden' });
    }
    await open();
    await propertiesTab.press('ArrowLeft');
    await index.waitFor();
    await indexTab.press('ArrowRight');
    await props.waitFor();
    await settle(page);
    await checkFocusRing(propertiesTab, name, true, spec.theme === 'dark' ? [108, 248, 230] : [0, 117, 104]);
    const close = sheet.getByTestId('rton-close-index')
      .and(sheet.getByRole('button', { name: 'Close inspector', exact: true }));
    await close.press('Enter');
    await sheet.waitFor({ state: 'hidden' });
    assert.deepEqual(errors, [], `${name}: no browser errors`);
    console.log(`${name}: properties layout, metadata, statistics and keyboard controls passed`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshotDir) await mkdir(screenshotDir, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const viewport of viewports) {
        await run({ browser, name: engine.name.bind(engine) }, nshUrl, viewport);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
