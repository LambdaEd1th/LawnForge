// LEGACY_UI_TEST_URL adds the Dioxus reference, or runs it on its own.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'sample.txt';
const contents = 'Example compiled text\nsecond line\n';
const fixture = { name: filename, testId: 'compiled-workspace', oldHost: '.compiled-page-host', files: [{
  name: filename, mimeType: 'text/plain', buffer: Buffer.from(contents),
}] };
const layouts = [
  { width: 1440, height: 960, outer: [24, 144, 1392, 792], tab: 260, header: 59, metrics: [4, 61], webkit: [57, 58], main: 'desktop' },
  { width: 900, height: 900, outer: [12, 144, 876, 732], tab: 198, header: 59, metrics: [4, 61], webkit: [57, 58], main: 'paired' },
  { width: 650, height: 900, outer: [12, 138, 626, 743], tab: 150, header: 111, metrics: [2, 129], webkit: [109, 125], main: 'stacked' },
  { width: 390, height: 844, outer: [12, 138, 366, 687], tab: 150, header: 152, metrics: [1, 265], webkit: [150, 259], main: 'stacked' },
];

const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const clean = text => text.replace(/[\u2066-\u2069]/g, '').trim();

function near(actual, expected, message, tolerance = 1.5) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${message}: expected ${expected}px, got ${actual}px`);
}

function rect(actual, expected, message, tolerance) {
  ['x', 'y', 'width', 'height'].forEach((key, i) => near(actual[key], expected[i], `${message} ${key}`, tolerance));
}

async function box(locator) {
  const result = await locator.boundingBox();
  assert.ok(result, `${locator} has a box`);
  return result;
}

async function settle(page) {
  await page.evaluate(async () => {
    // Playwright can snapshot while the legacy shell's CSS spring still
    // holds an intermediate width. Measure the completed layout instead.
    for (const animation of document.getAnimations()) {
      if (animation.playbackRate > 0 && Number.isFinite(animation.effect?.getComputedTiming().endTime)) animation.finish();
    }
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function waitForShell(card, spec) {
  const node = await card.elementHandle();
  try {
    // Closing the legacy desktop dock flips its class before the width
    // transition has finished. Check the settled rectangle on both hosts.
    await card.page().waitForFunction(({ node, x, width }) => {
      const bounds = node.getBoundingClientRect();
      return Math.abs(bounds.x - x) <= 1 && Math.abs(bounds.width - width) <= 1;
    }, { node, x: spec.outer[0], width: spec.outer[2] }, { timeout: 3500 });
  } catch (error) {
    if (error.name !== 'TimeoutError') throw error;
    // The precise assertions below include the actual coordinates on failure.
  } finally {
    await node.dispose();
  }
}

async function studioGeometry(ui, spec, name) {
  const [card, strip, tab, heading, actions, header, save, encoded, grid, editor, side, settings, pipeline] =
    await Promise.all([ui.card, ui.strip, ui.tab, ui.heading, ui.actions, ui.header, ui.save, ui.encoded,
      ui.grid, ui.editorCard, ui.side, ui.settings, ui.pipeline].map(box));
  rect(card, spec.outer, name + ': work area');
  rect(strip, [card.x, card.y - 44, card.width, 34], name + ': tabs');
  rect(tab, [strip.x + 8, strip.y, spec.tab, 33], name + ': document tab');
  near(header.y, card.y, name + ': anchored file bar');
  near(header.width, card.width, name + ': file bar width');
  near(grid.y, bottom(header) + 10, name + ': editor directly follows file bar');
  assert.ok(right(save) < encoded.x && right(encoded) <= right(header));
  for (const target of [save, encoded]) near(target.height, 40, name + ': export target height');
  if (spec.width <= 720) assert.ok(actions.y >= bottom(heading));
  else assert.ok(actions.x >= right(heading));
  near(editor.x, grid.x, name + ': text at leading edge');
  if (spec.main === 'desktop') {
    near(editor.y, side.y, name + ': settings start at text top');
    near(side.x, right(editor) + 10, name + ': text and settings gap');
    assert.ok(editor.width > side.width * 2);
    near(right(side), right(grid), name + ': right alignment');
  } else {
    near(editor.width, grid.width, name + ': full width text');
    near(side.y, bottom(editor) + 10, name + ': inspector follows text');
    near(side.width, grid.width, name + ': full width inspector');
  }
  near(settings.x, side.x, name + ': settings start at left edge');
  if (spec.main === 'paired') {
    near(pipeline.x, right(settings) + 10, name + ': pipeline beside settings');
    near(pipeline.y, settings.y, name + ': pipeline alignment');
  } else {
    near(pipeline.y, bottom(settings) + 10, name + ': pipeline below settings');
  }
  near(pipeline.width, settings.width, name + ': equal detail widths');
  assert.equal(await ui.pipeline.getByTestId('compiled-step').count(), 4);
  await ui.pipeline.getByText('34 B', { exact: true }).waitFor();
}

async function geometry(ui, spec, name, legacy, webkitReference) {
  const [shell, strip, tab, blank, open, header, heading, actions, save, encoded, metrics, grid,
    editor, side, settings, pipeline] = await Promise.all([
    ui.card, ui.strip, ui.tab, ui.blank, ui.open, ui.header, ui.heading, ui.actions, ui.save, ui.encoded,
    ui.metrics, ui.grid, ui.editorCard, ui.side, ui.settings, ui.pipeline,
  ].map(box));
  rect(shell, spec.outer, `${name}: workspace card`);
  rect(strip, [shell.x, shell.y - 44, shell.width, 34], `${name}: tab strip`);
  rect(tab, [strip.x + 8, strip.y, spec.tab, 33], `${name}: active tab`);
  rect(blank, [right(tab) + 1, strip.y + 1, 34, 32], `${name}: icon-only New`);
  rect(open, [right(blank) + 4, strip.y + 1, 30, 30], `${name}: icon-only Open`);

  const inset = spec.width <= 720 ? 14 : 20;
  // Legacy WebKit's default CJK line boxes are a little shorter. The NSH
  // layout uses explicit line heights, so it does not vary with the engine.
  const headerHeight = legacy ? (webkitReference ? spec.webkit[0] : spec.header)
    : spec.width > 720 ? 62 : spec.width > 480 ? 114 : 155;
  rect(header, [shell.x + inset, shell.y + inset, shell.width - 2 * inset, headerHeight], `${name}: document header`);
  near(heading.x, header.x, `${name}: filename aligns to header`);
  near(heading.y - header.y, 22, `${name}: filename follows eyebrow`, 3);
  if (spec.width > 720) {
    const [plain, packed] = legacy ? [90, 110] : [104, 128];
    const group = plain + 7 + packed;
    rect(actions, [right(header) - group, header.y + (header.height - 34) / 2, group, 34], `${name}: trailing exports`);
    rect(save, [actions.x, actions.y, plain, 34], `${name}: text export`);
    rect(encoded, [actions.x + plain + 7, actions.y, packed, 34], `${name}: compiled export`);
  } else if (spec.width > 480) {
    rect(actions, [header.x, bottom(header) - 34, header.width, 34], `${name}: equal-width exports`);
    const width = (actions.width - 7) / 2;
    rect(save, [actions.x, actions.y, width, 34], `${name}: text export`);
    rect(encoded, [actions.x + width + 7, actions.y, width, 34], `${name}: compiled export`);
  } else {
    rect(actions, [header.x, bottom(header) - 75, header.width, 75], `${name}: stacked exports`);
    rect(save, [actions.x, actions.y, actions.width, 34], `${name}: text export`);
    rect(encoded, [actions.x, actions.y + 41, actions.width, 34], `${name}: compiled export`);
  }

  const [columns] = spec.metrics;
  const metricHeight = legacy ? (webkitReference ? spec.webkit[1] : spec.metrics[1])
    : ({ 4: 64, 2: 135, 1: 277 })[columns];
  rect(metrics, [header.x, bottom(header) + 17, header.width, metricHeight], `${name}: metric grid`, 2);
  const cards = await ui.metric.all();
  assert.equal(cards.length, 4, `${name}: exactly four document metrics`);
  const metricWidth = (metrics.width - (columns - 1) * 9) / columns;
  const metricBoxes = await Promise.all(cards.map(box));
  for (const [i, item] of metricBoxes.entries()) {
    const start = metricBoxes[i - i % columns];
    near(item.x, metrics.x + i % columns * (metricWidth + 9), `${name}: metric ${i} column`);
    near(item.y, start.y, `${name}: metric ${i} row alignment`);
    near(item.width, metricWidth, `${name}: metric ${i} column width`);
    if (i === 0) near(item.y, metrics.y, `${name}: first metric row`);
    if (i > 0 && i % columns === 0) near(item.y, bottom(metricBoxes[i - columns]) + 9, `${name}: metric row gap`);
  }
  near(bottom(metricBoxes.at(-1)), bottom(metrics), `${name}: metrics fill their grid`);
  for (const [i, caption] of ['输入类型', '明文大小', '密文大小', 'SMF 头'].entries()) {
    await cards[i].getByText(caption, { exact: true }).waitFor();
  }
  await cards[1].getByText('34 B', { exact: true }).waitFor();

  near(grid.x, metrics.x, `${name}: main grid left edge`);
  near(grid.width, metrics.width, `${name}: main grid width`);
  near(grid.y - bottom(metrics), 11, `${name}: gap before main grid`);
  near(editor.x, grid.x, `${name}: editor starts at grid edge`);
  near(editor.y, grid.y, `${name}: editor starts at grid top`);
  if (spec.main === 'desktop') {
    near(editor.width, (grid.width - 11) * 1.6 / 2.32, `${name}: editor column split`, 2);
    near(side.x, right(editor) + 11, `${name}: sidebar column gap`);
    near(side.y, editor.y, `${name}: editor and sidebar share a row`);
    near(right(side), right(grid), `${name}: sidebar fills the right column`);
  } else {
    near(editor.width, grid.width, `${name}: editor spans the full grid`);
    near(side.x, grid.x, `${name}: lower sidebar group starts at grid edge`);
    near(side.width, grid.width, `${name}: lower sidebar group spans the full grid`);
    near(side.y, bottom(editor) + 11, `${name}: sidebar follows the editor`);
  }
  near(settings.x, side.x, `${name}: settings starts at sidebar left`);
  near(settings.y, side.y, `${name}: settings starts at sidebar top`);
  if (spec.main === 'paired') {
    near(settings.width, (side.width - 11) / 2, `${name}: half-width settings`);
    near(pipeline.x, right(settings) + 11, `${name}: pipeline beside settings`);
    near(pipeline.y, settings.y, `${name}: settings and pipeline share a row`);
    near(pipeline.width, settings.width, `${name}: equal side card widths`);
  } else {
    near(settings.width, side.width, `${name}: full-width settings`);
    near(pipeline.x, settings.x, `${name}: pipeline below settings`);
    near(pipeline.y, bottom(settings) + 11, `${name}: gap between side cards`);
    near(pipeline.width, settings.width, `${name}: full-width pipeline`);
  }
  if (screenshots) console.log(`${name}: ${JSON.stringify({ shell, header, actions, metrics, editor, settings, pipeline })}`);
}

async function reachable(locator, card, name) {
  await locator.scrollIntoViewIfNeeded();
  const [hit, container] = await Promise.all([box(locator), box(card)]);
  const y = hit.y + hit.height / 2;
  assert.ok(y >= container.y && y <= bottom(container), `${name}: control scrolls inside the workspace`);
  assert.ok(await locator.evaluate(node => {
    const r = node.getBoundingClientRect();
    return node.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
  }), `${name}: scrolled control is not clipped`);
}

async function checkEditorChrome(page, ui, legacy, theme, name) {
  const dark = theme === 'dark';
  const background = dark ? (legacy ? 'rgb(21, 22, 24)' : 'rgb(26, 27, 29)') : 'rgb(255, 255, 255)';
  const accent = dark ? 'rgb(51, 204, 187)' : legacy ? 'rgb(0, 126, 114)' : 'rgb(0, 117, 104)';
  const halo = dark ? 'rgb(32, 66, 64)' : legacy ? 'rgb(226, 248, 245)' : 'rgb(224, 247, 245)';
  const read = () => ui.editor.evaluate(el => {
    const frame = el.querySelector(':scope > [data-testid="compiled-text-frame"]') || el;
    const css = getComputedStyle(frame);
    // The NSH Web host paints a clipped view's border on its own layer.
    const border = getComputedStyle(frame.querySelector(':scope > .nsh-border') || frame);
    return {
      background: css.backgroundColor, radius: css.borderTopLeftRadius,
      border: [border.borderTopWidth, border.borderTopColor],
      outline: [css.outlineStyle, css.outlineWidth, css.outlineColor, css.outlineOffset],
      shadow: css.boxShadow, cursor: getComputedStyle(el).cursor, focused: el.contains(document.activeElement),
    };
  });
  const expectPaint = async (state, focused = false) => {
    const paint = await read();
    assert.equal(paint.background, background, `${name}: ${state} background`);
    assert.equal(paint.radius, '12px', `${name}: ${state} corner radius`);
    assert.deepEqual(paint.border, ['1px', legacy ? 'rgb(138, 142, 148)' : dark ? 'rgb(48, 50, 53)' : 'rgb(221, 223, 226)'], `${name}: ${state} border`);
    // WebKit reports the native textarea's automatic I-beam as `auto`.
    assert.ok((legacy ? ['text', 'auto'] : ['text']).includes(paint.cursor), `${name}: ${state} text cursor, got ${paint.cursor}`);
    assert.equal(paint.focused, focused, `${name}: ${state} editable focus`);
    if (focused) {
      assert.deepEqual(paint.outline, ['solid', '2px', accent, '1px'], `${name}: focused outline`);
      assert.ok(paint.shadow.includes(halo) && paint.shadow.includes('0px 0px 0px 3px'), `${name}: focused halo, got ${paint.shadow}`);
    } else {
      assert.equal(paint.outline[0], 'none', `${name}: ${state} has no outline`);
      assert.equal(paint.shadow, 'none', `${name}: ${state} has no halo`);
    }
  };

  await ui.editor.scrollIntoViewIfNeeded();
  await page.mouse.move(0, 0);
  await settle(page);
  await expectPaint('default');
  await ui.editor.hover({ position: { x: 60, y: 30 } });
  await expectPaint('hover');

  // Click before the first glyph. In NSH the text is a paint-only child:
  // the real hit lands on the editor's existing pointer/keyboard surface.
  const first = legacy ? ui.editor : ui.editor.getByText('Example compiled text', { exact: true });
  await first.scrollIntoViewIfNeeded();
  const line = await box(first);
  await page.mouse.click(line.x + (legacy ? 18 : 2), line.y + (legacy ? 25 : 8));
  await settle(page);
  try {
    await expectPaint('focused', true);
  } finally {
    if (screenshots) await page.screenshot({ path: join(screenshots, `compiled-text-${name}-editor-focus.png`), animations: 'disabled' });
  }
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.insertText('§');
  if (legacy) {
    assert.equal(await ui.editor.inputValue(), `§${contents.slice(1)}`, `${name}: typing replaces only the selected character`);
  } else {
    await ui.editor.getByText('§xample compiled text', { exact: true }).waitFor();
    await ui.editor.getByText('second line', { exact: true }).waitFor();
  }
  const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
  await page.keyboard.press(`${modifier}+z`);
  if (legacy) assert.equal(await ui.editor.inputValue(), contents, `${name}: Undo restores the selection edit`);
  else await ui.editor.getByText('Example compiled text', { exact: true }).waitFor();
  await ui.seed.focus();
  await settle(page);
  await expectPaint('blurred');
}

async function checkLiveEditor(page, ui, spec, name) {
  const viewport = ui.editor.locator('.nsh-scroll.nsh-oy').first();
  await viewport.waitFor();
  await viewport.scrollIntoViewIfNeeded();
  const [field, enclosing, card] = await Promise.all([box(viewport), box(ui.editorCard), box(ui.card)]);
  const intersection = Math.min(bottom(field), bottom(enclosing), bottom(card)) - Math.max(field.y, enclosing.y, card.y);
  assert.ok(intersection >= 310, `${name}: at least 310px of editable viewport, got ${intersection}px`);

  if (spec.width === 1440) {
    const originalEditor = await ui.editor.elementHandle();
    const originalViewport = await viewport.elementHandle();
    try {
      const firstLine = await box(ui.editor.getByText('Example compiled text', { exact: true }));
      await page.mouse.click(firstLine.x + firstLine.width / 2, firstLine.y + firstLine.height / 2);
      await page.keyboard.insertText('layout-edit');
      await ui.editor.filter({ hasText: /layout-edit/ }).waitFor();
      for (const id of ['compiled-lines', 'compiled-wrap']) {
        const control = page.getByTestId(id);
        assert.equal(await control.getAttribute('aria-pressed'), 'true');
        await control.click();
        assert.equal(await control.getAttribute('aria-pressed'), 'false');
        await ui.editor.filter({ hasText: /layout-edit/ }).waitFor();
      }
      await page.setViewportSize({ width: 390, height: 844 });
      await page.waitForFunction(() => {
        const a = document.querySelector('[data-testid="compiled-editor-card"]').getBoundingClientRect();
        const b = document.querySelector('[data-testid="compiled-side"]').getBoundingClientRect();
        return a.width <= 390 && Math.abs(a.x - b.x) <= 1 && b.y > a.bottom;
      });
      assert.ok(await ui.editor.evaluate((node, original) => node === original, originalEditor), `${name}: editor survives resize`);
      assert.ok(await viewport.evaluate((node, original) => node === original, originalViewport), `${name}: native viewport survives resize`);
      await ui.editor.filter({ hasText: /layout-edit/ }).waitFor();
    } finally {
      await originalEditor.dispose();
      await originalViewport.dispose();
    }
  }

  const [before, scrollCard] = await Promise.all([box(ui.seed), box(ui.card)]);
  await reachable(ui.seed, ui.card, `${name}: Seed`);
  if (bottom(before) > bottom(scrollCard)) {
    assert.ok((await box(ui.seed)).y < before.y, `${name}: outer document scroll moves the settings`);
  }
  await ui.seed.fill('compiled-layout-seed');
  assert.equal(await ui.seed.inputValue(), 'compiled-layout-seed');
  await ui.process.and(page.locator(':not([disabled]):not([aria-disabled="true"])')).waitFor();
  await reachable(ui.process, ui.card, `${name}: Process`);
}

async function run(browser, rawUrl, legacy, spec) {
  const url = new URL(rawUrl);
  const theme = spec.theme || 'dark';
  const name = `${legacy ? 'legacy' : 'nsh'}-${browser.browserType().name()}-${spec.width}${spec.theme ? `-${theme}` : ''}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: theme, reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
    }, theme);
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = key => page.getByTestId(key);
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const nav = legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle');
    await page.goto(url.href);
    if (legacy) await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    await nav.waitFor();
    if (!await sidebar.isVisible()) await nav.click();
    await sidebar.getByRole('button', { name: 'Compiled Text', exact: true }).click();
    if (legacy && await sidebar.isVisible()) await nav.click();
    await sidebar.waitFor({ state: 'hidden' });
    await openLoadedFixture(page, legacy, 'compiled-text', fixture);

    const workspace = legacy ? page.locator('.compiled-page-host') : id('compiled-workspace');
    const cell = (old, modern) => legacy ? workspace.locator(old) : workspace.getByTestId(modern);
    const strip = cell('.compiled-tab-strip', 'document-tab-strip');
    const header = cell('.compiled-document-header', 'compiled-document-header');
    const editor = cell('.compiled-editor', 'compiled-editor-1');
    const ui = { strip, header, editor,
      card: cell('.compiled-workspace-card', 'compiled-document-card'),
      tab: cell('.compiled-tab', 'document-tab-frame'), blank: cell('.compiled-new-text', 'compiled-blank-tab'),
      open: cell('.compiled-tab-add', 'compiled-open-tab'),
      heading: header.getByText(filename, { exact: true }),
      actions: cell('.compiled-header-actions', 'compiled-export-actions'),
      save: legacy ? header.getByRole('button', { name: '导出文本', exact: true }) : id('compiled-save-text'),
      encoded: legacy ? header.getByRole('button', { name: '导出编译文件', exact: true }) : id('compiled-save-encoded'),
      metrics: cell('.compiled-summary-grid', 'compiled-metrics'), metric: cell('.compiled-summary-card', 'compiled-metric'),
      grid: cell('.compiled-main-grid', 'compiled-document-grid'), editorCard: cell('.compiled-editor-card', 'compiled-editor-card'),
      side: cell('.compiled-side-stack', 'compiled-side'), settings: cell('.compiled-settings-card', 'compiled-settings'),
      pipeline: cell('.compiled-pipeline-card', 'compiled-pipeline'),
      seed: legacy ? workspace.locator('.compiled-settings-card input[type="password"]') : id('compiled-seed').locator('input'),
      process: cell('.compiled-process', 'compiled-process'),
    };
    await strip.getByRole('tab', { name: filename, selected: true, exact: true }).waitFor();
    if (legacy) await header.getByText('COMPILED TEXT', { exact: true }).waitFor();
    else await ui.heading.waitFor();
    assert.ok(await ui.blank.and(strip.getByRole('button', { name: legacy ? '新建文本' : 'New text', exact: true })).isVisible(), `${name}: New has an accessible label`);
    if (legacy) {
      assert.equal(await ui.open.getAttribute('aria-label'), '打开文件', `${name}: Open labels the file picker`);
      assert.equal(await ui.open.locator('input[type="file"]').count(), 1, `${name}: Open contains a file picker`);
      assert.equal(await editor.inputValue(), contents);
    } else {
      assert.ok(await ui.open.and(strip.getByRole('button', { name: 'Open files', exact: true })).isVisible(), `${name}: Open has an accessible label`);
      await editor.getByText('Example compiled text', { exact: true }).waitFor();
    }
    for (const control of [ui.blank, ui.open]) assert.equal(clean(await control.textContent()), '', `${name}: tab actions are icon-only`);
    assert.ok(await ui.save.isEnabled(), `${name}: plain export is available`);
    assert.ok(await ui.encoded.isDisabled(), `${name}: compiled export waits for encoding`);
    assert.ok(await ui.process.isDisabled(), `${name}: process waits for a Seed`);
    await settle(page);
    await waitForShell(ui.card, spec);
    await settle(page);
    try {
      if (!legacy) await studioGeometry(ui, spec, name);
      else await geometry(ui, spec, name, legacy, legacy && browser.browserType().name() === 'webkit');
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `compiled-text-${name}.png`), animations: 'disabled' });
    }
    if (spec.width === 1440 || spec.width === 390) await checkEditorChrome(page, ui, legacy, theme, name);
    if (!legacy) await checkLiveEditor(page, ui, spec, name);
    assert.deepEqual(errors, [], `${name}: no browser exceptions`);
    console.log(`${name}: compiled-text tabs, exports, metrics and responsive workspace passed`);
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
        if (url) {
          for (const spec of layouts) await run(browser, url, legacy, spec);
          for (const spec of [layouts[0], layouts.at(-1)]) await run(browser, url, legacy, { ...spec, theme: 'light' });
        }
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
