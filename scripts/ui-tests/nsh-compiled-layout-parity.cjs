// Check Compiled Text workspace geometry and editable content.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./loaded-fixtures.cjs');

const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'sample.txt';
const contents = 'Example compiled text\nsecond line\n';
const fixture = { name: filename, testId: 'compiled-workspace', files: [{
  name: filename, mimeType: 'text/plain', buffer: Buffer.from(contents),
}] };
const layouts = [
  { width: 1440, height: 960, outer: [24, 144, 1392, 792], tab: 260, main: 'desktop' },
  { width: 900, height: 900, outer: [12, 144, 876, 732], tab: 198, main: 'paired' },
  { width: 650, height: 900, outer: [12, 138, 626, 743], tab: 150, main: 'stacked' },
  { width: 390, height: 844, outer: [12, 138, 366, 687], tab: 150, main: 'stacked' },
];

const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const clean = text => text.trim();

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
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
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

async function checkEditorChrome(page, ui, theme, name) {
  const dark = theme === 'dark';
  const background = dark ? 'rgb(26, 27, 29)' : 'rgb(255, 255, 255)';
  const accent = dark ? 'rgb(51, 204, 187)' : 'rgb(0, 117, 104)';
  const halo = dark ? 'rgb(32, 66, 64)' : 'rgb(224, 247, 245)';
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
    assert.deepEqual(paint.border, ['1px', dark ? 'rgb(48, 50, 53)' : 'rgb(221, 223, 226)'], `${name}: ${state} border`);
    // WebKit reports the native textarea's automatic I-beam as `auto`.
    assert.ok((['text']).includes(paint.cursor), `${name}: ${state} text cursor, got ${paint.cursor}`);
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
  const first = ui.editor.getByText('Example compiled text', { exact: true });
  await first.scrollIntoViewIfNeeded();
  const line = await box(first);
  await page.mouse.click(line.x + 2, line.y + 8);
  await settle(page);
  try {
    await expectPaint('focused', true);
  } finally {
    if (screenshots) await page.screenshot({ path: join(screenshots, `compiled-text-${name}-editor-focus.png`), animations: 'disabled' });
  }
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.insertText('§');
  await ui.editor.getByText('§xample compiled text', { exact: true }).waitFor();
  await ui.editor.getByText('second line', { exact: true }).waitFor();
  const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
  await page.keyboard.press(`${modifier}+z`);
  await ui.editor.getByText('Example compiled text', { exact: true }).waitFor();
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

async function run(browser, rawUrl, spec) {
  const url = new URL(rawUrl);
  const theme = spec.theme || 'dark';
  const name = `nsh-${browser.browserType().name()}-${spec.width}${spec.theme ? `-${theme}` : ''}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: theme, reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', theme);
    }, theme);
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
    await sidebar.getByRole('button', { name: 'Compiled Text', exact: true }).click();
    await sidebar.waitFor({ state: 'hidden' });
    await openLoadedFixture(page, 'compiled-text', fixture);

    const workspace = id('compiled-workspace');
    const cell = testId => workspace.getByTestId(testId);
    const strip = cell('document-tab-strip');
    const header = cell('compiled-document-header');
    const editor = cell('compiled-editor-1');
    const ui = { strip, header, editor,
      card: cell('compiled-document-card'),
      tab: cell('document-tab-frame'), blank: cell('compiled-blank-tab'),
      open: cell('compiled-open-tab'),
      heading: header.getByText(filename, { exact: true }),
      actions: cell('compiled-export-actions'),
      save: id('compiled-save-text'),
      encoded: id('compiled-save-encoded'),
      grid: cell('compiled-document-grid'), editorCard: cell('compiled-editor-card'),
      side: cell('compiled-side'), settings: cell('compiled-settings'),
      pipeline: cell('compiled-pipeline'),
      seed: id('compiled-seed').locator('input'),
      process: cell('compiled-process'),
    };
    await strip.getByRole('tab', { name: filename, selected: true, exact: true }).waitFor();
    await ui.heading.waitFor();
    assert.ok(await ui.blank.and(strip.getByRole('button', { name: 'New text', exact: true })).isVisible(), `${name}: New has an accessible label`);
    assert.ok(await ui.open.and(strip.getByRole('button', { name: 'Open files', exact: true })).isVisible(), `${name}: Open has an accessible label`);
    await editor.getByText('Example compiled text', { exact: true }).waitFor();
    for (const control of [ui.blank, ui.open]) assert.equal(clean(await control.textContent()), '', `${name}: tab actions are icon-only`);
    assert.ok(await ui.save.isEnabled(), `${name}: plain export is available`);
    assert.ok(await ui.encoded.isDisabled(), `${name}: compiled export waits for encoding`);
    assert.ok(await ui.process.isDisabled(), `${name}: process waits for a Seed`);
    await settle(page);
    await settle(page);
    try {
      await studioGeometry(ui, spec, name);
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `compiled-text-${name}.png`), animations: 'disabled' });
    }
    if (spec.width === 1440 || spec.width === 390) await checkEditorChrome(page, ui, theme, name);
    await checkLiveEditor(page, ui, spec, name);
    assert.deepEqual(errors, [], `${name}: no browser exceptions`);
    console.log(`${name}: compiled-text tabs, exports and responsive workspace passed`);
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
      for (const spec of layouts) await run(browser, nshUrl, spec);
      for (const spec of [layouts[0], layouts.at(-1)]) await run(browser, nshUrl, { ...spec, theme: 'light' });
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
