// Check the RTON outline, search results and source navigation.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { rtonPicker, openRtonFile } = require('./rton-mode.cjs');

const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'sunflower-index.json';
const source = JSON.stringify({
  className: 'Sunflower',
  nested: { seedCost: 50, category: 'plant', cooldown: 7.5, labels: ['producer', 'support'] },
  note: 'A long preview for the outline tree.', probes: [false, 3],
}, null, 2);
const rawFixture = { name: 'raw-inspector.rton', mimeType: 'application/octet-stream', buffer: Buffer.of(0xde, 0xad, 0xbe, 0xef) };
const layouts = [
  { width: 1440, height: 960, theme: 'dark' },
  { width: 390, height: 844, theme: 'light' },
];

function near(actual, expected, message, epsilon = 1) {
  assert.ok(Math.abs(actual - expected) <= epsilon, `${message}: expected ${expected}px, got ${actual}px`);
}

async function box(locator) {
  await locator.waitFor();
  const measured = await locator.boundingBox();
  assert.ok(measured, `${locator} has a box`);
  return measured;
}

function rect(actual, expected, name) {
  ['x', 'y', 'width', 'height'].forEach((part, i) => near(actual[part], expected[i], `${name}: ${part}`));
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function focused(locator, message) {
  const handle = await locator.elementHandle();
  try {
    await locator.page().waitForFunction(node => document.activeElement === node, handle);
  } catch (error) {
    throw new Error(message, { cause: error });
  } finally {
    await handle.dispose();
  }
}

async function checkSearchPaint(field, theme, name) {
  const actual = await field.evaluate(frame => {
    const input = frame.querySelector('input');
    const inputStyle = getComputedStyle(input);
    const frameStyle = getComputedStyle(frame);
    const border = getComputedStyle(frame.querySelector(':scope > .nsh-border') || frame);
    const textStart = input.getBoundingClientRect().left - frame.getBoundingClientRect().left
      + parseFloat(inputStyle.paddingLeft) + parseFloat(inputStyle.borderLeftWidth);
    return { width: parseFloat(border.borderTopWidth),
      shadow: frameStyle.boxShadow, inputOutline: inputStyle.outlineStyle, textStart };
  });
  const accent = theme === 'dark' ? 'rgb(51, 204, 187)' : 'rgb(0, 117, 104)';
  near(actual.width, 0, name + ': tonal search field has no border');
  assert.equal(actual.shadow, `${accent} 0px 0px 0px 2px inset`, name + ': inset focus indicator');
  assert.equal(actual.inputOutline, 'none', name + ': no second focus ring');
  near(actual.textStart, 42, name + ': search text follows the icon');
}

async function checkNoteTruncation(rows, page, name) {
  // A truncated preview still exposes the complete value to assistive technology.
  const note = rows.filter({ has: page.getByRole('button', { name: 'note', exact: true }) });
  const key = note.getByTestId('rton-index-row-key');
  const preview = note.getByTestId('rton-index-row-preview');
  const rowBox = await box(note);
  const [nameBox, valueBox] = await Promise.all([key, preview].map(locator => locator.evaluate(node => {
    const rect = node.getBoundingClientRect();
    const runs = Array.from(node.querySelectorAll('.nsh-run'), run => run.textContent);
    return { x: rect.x, width: rect.width, content: (runs.join('') || node.textContent).trim() };
  })));
  near(nameBox.x - rowBox.x, 45, name + ': key follows the branch guide and disclosure');
  assert.equal(nameBox.content, 'note', name + ': long values leave short keys intact');
  assert.ok(valueBox.x > nameBox.x + nameBox.width, name + ': preview follows the key and type');
  near(valueBox.x + valueBox.width, rowBox.x + rowBox.width - 4, name + ': preview uses remaining space', 2);
  assert.match(valueBox.content, /…$/, name + ': long value is ellipsized');
  assert.equal(await preview.getAttribute('aria-label'), '"A long preview for the outline tree."',
    name + ': assistive text retains the complete value preview');
}

async function run(browser, url, layout) {
  const { height, theme } = layout;
  const width = layout.width === 1440 ? 960 : layout.width;
  const compact = width === 390;
  const engine = browser.browserType().name();
  const name = `nsh-${engine}-${width}-${theme}`;
  const context = await browser.newContext({ viewport: { width, height }, colorScheme: theme,
    locale: 'en-US', deviceScaleFactor: 1, reducedMotion: 'reduce' });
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
    const id = value => page.getByTestId(value);
    const sidebar = id('lawnforge-sidebar');
    const nav = id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await nav.waitFor();
    if (!await sidebar.isVisible()) await nav.click();
    await sidebar.getByRole('button', { name: 'RTON Editor', exact: true }).click();

    const tool = id('rton-workspace');
    const sheet = id('rton-inspector-sheet');
    const index = sheet.getByTestId('rton-index-panel');
    const header = sheet.getByTestId('rton-inspector-tabs');
    const searchField = index.getByTestId('rton-index-search-field');
    const query = searchField.getByRole('textbox');
    const tree = index.getByTestId('rton-index-tree-card');
    const rows = index.getByTestId('rton-index-row');
    const results = index.getByTestId('rton-index-results-card');
    const matchSlot = results.getByTestId('rton-index-match-row');
    const matchHit = results.getByTestId('rton-index-match');
    const matchPath = '$.nested.seedCost';
    const matchAction = matchHit.and(results.getByRole('button', { name: matchPath, exact: true }));
    const summary = index.getByTestId('rton-index-search-summary');
    const empty = index.getByTestId('rton-index-empty');
    const load = async fixture => {
      const picker = await rtonPicker(page);
      const choose = page.waitForEvent('filechooser');
      await picker.click();
      await (await choose).setFiles(fixture);
      await openRtonFile(page, fixture.name);
      await tool.getByRole('tab', { name: fixture.name, exact: true, selected: true }).waitFor();
    };
    const show = async () => {
      await id('rton-toggle-outline').click();
      const indexTab = sheet.getByRole('tab', { name: 'Outline', exact: true });
      await indexTab.click();
      await index.waitFor();
      assert.equal(await indexTab.getAttribute('aria-selected'), 'true', `${name}: real tab activation selects Inspector`);
      await page.mouse.move(4, 4);
      await settle(page);
      const outline = await indexTab.evaluate(node => getComputedStyle(node).outlineStyle);
      assert.equal(outline !== 'none', false, `${name}: preserves pointer focus ring policy`);
    };
    const capture = async state => {
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-index-${name}-${state}.png`), animations: 'disabled' });
    };
    const geometry = async (state, card) => {
      await settle(page);
      const [sheetBox, head, search] = await Promise.all([sheet, header, searchField].map(box));
      const heights = { collapsed: 346, expanded: 490, none: 248, one: 250, raw: 318 };
      const sh = heights[state];
      rect(sheetBox, compact ? [0, 837 - sh, 390, sh] : [558, 88, 390, 860], `${name} ${state}: sheet`);
      const left = sheetBox.x + 15;
      const top = sheetBox.y + (compact ? 30 : 15);
      rect(head, [left, top, 316, 40], `${name} ${state}: section tabs`);
      rect(search, [left, top + 52, 360, 42], `${name} ${state}: full-width query`);
      if (card) {
        const body = await box(card);
        rect(body, [left, top + 104, 360, sheetBox.y + sheetBox.height - 15 - (top + 104)],
          `${name} ${state}: list fills available space`);
      }
      await capture(state);
      return { left, top };
    };

    await load({ name: filename, mimeType: 'application/json', buffer: Buffer.from(source) });
    await show();
    const nest = rows.filter({ has: page.getByText('nested', { exact: true }) });
    const seed = rows.filter({ has: page.getByText('seedCost', { exact: true }) });
    await nest.waitFor();
    assert.equal(await rows.count(), 5, `${name}: initial projection shows five rows`);
    const regular = await geometry('collapsed', tree);
    rect(await box(rows.first()), [regular.left + 2, regular.top + 110, 356, 36], `${name}: first tree row`);
    const disclosure = nest.getByTestId('rton-index-disclosure');
    await disclosure.click();
    await seed.waitFor();
    assert.equal(await rows.count(), 9, `${name}: expanding nested adds four rows`);
    await geometry('expanded', tree);
    if (!compact) await checkNoteTruncation(rows, page, name);
    await disclosure.click();
    await seed.waitFor({ state: 'hidden' });

    await query.fill('unlikely-no-matches');
    const noMatch = summary.filter({ hasText: 'No matches' });
    await noMatch.waitFor();
    await focused(query, `${name}: replacing the tree with results retains the input focus`);
    const none = await geometry('none', undefined);
    rect(await box(noMatch), [none.left + 14, none.top + 118, 332, 19], `${name}: no-match notice`);
    assert.equal(await matchHit.count(), 0, `${name}: no result rows for an unmatched query`);
    const clear = searchField.getByTestId('rton-index-clear');
    await clear.click();
    await tree.waitFor();
    assert.equal(await query.inputValue(), '', `${name}: clear restores the empty query`);

    await query.fill('seedCost');
    await matchAction.waitFor();
    await focused(query, `${name}: search remains focused as the one-match result arrives`);
    assert.equal(await matchHit.count(), 1, `${name}: a unique query produces only one row`);
    await matchHit.getByText('50', { exact: true }).waitFor();
    const one = await geometry('one', results);
    await checkSearchPaint(searchField, theme, name);
    rect(await box(summary), [one.left, one.top + 104, 360, 18], `${name}: one-result summary`);
    rect(await box(matchSlot), [one.left, one.top + 128, 360, 56], `${name}: one-result virtual row`);
    near((await box(matchHit)).height, 52, `${name}: one-result hit area`);
    const [path, preview] = await Promise.all([
      matchHit.getByTestId('rton-index-match-path'),
      matchHit.getByTestId('rton-index-match-preview'),
    ].map(box));
    near(path.x - one.left, 12, name + ': path leading inset');
    near(preview.x, path.x, name + ': value aligns with the path');
    near(preview.width, path.width, name + ': both lines have the full width');
    near(preview.y - path.y, 20, name + ': value follows the path on the next line');
    const input = tool.locator('[data-testid^="rton-code-editor-"]:visible textarea');
    const before = await box(input);
    const link = await input.elementHandle();
    try {
      await matchAction.click();
      await page.waitForFunction(({ link, x, y }) => {
        const at = link.getBoundingClientRect();
        return Math.hypot(at.x - x, at.y - y) > 4;
      }, { link, x: before.x, y: before.y });
      await focused(matchAction, `${name}: source jump retains focus on the result`);
    } finally {
      await link.dispose();
    }
    assert.ok(await sheet.isVisible(), `${name}: source jump keeps the sheet open`);
    await page.keyboard.press('Escape');
    await sheet.waitFor({ state: 'hidden' });

    await load(rawFixture);
    await show();
    await empty.getByTestId('rton-refresh-index').waitFor();
    assert.ok(await query.isDisabled(), `${name}: unparsed documents disable search`);
    const blank = await geometry('raw');
    const card = await box(empty);
    near(card.x, blank.left, name + ': refresh card aligned with search');
    near(card.y, blank.top + 104, name + ': refresh card follows search');
    near(card.width, 360, name + ': refresh card width');
    const update = await box(empty.getByTestId('rton-refresh-index'));
    assert.ok(update.y + update.height <= (compact ? 822 : 933), name + ': refresh action is visible');
    assert.deepEqual(errors, [], `${name}: no browser errors`);
    console.log(`${name}: regular, expanded, one-match, no-match and raw Index layouts and navigation passed`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const layout of layouts) await run(browser, new URL(nshUrl), layout);
    } finally {
      await browser.close();
    }
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
