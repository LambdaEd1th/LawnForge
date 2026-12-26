// The same Index geometry and interactions are exercised against the old
// Dioxus site when LEGACY_UI_TEST_URL is set. With only that URL, run just
// the reference app. The normal Web runner supplies UI_TEST_URL for NSH.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'sunflower-index.json';
const source = JSON.stringify({
  className: 'Sunflower',
  nested: { seedCost: 50, category: 'plant', cooldown: 7.5, labels: ['producer', 'support'] },
  note: 'Same synthetic fixture in both apps.', probes: [false, 3],
}, null, 2);
const rawFixture = { name: 'raw-inspector.rton', mimeType: 'application/octet-stream', buffer: Buffer.of(0xde, 0xad, 0xbe, 0xef) };
const layouts = [
  { width: 1440, height: 960, theme: 'dark' },
  { width: 390, height: 844, theme: 'light' },
];
const compactHeights = { collapsed: 386.5, expanded: 498.5, one: 336.5, none: 314.5, raw: 311.5 };
const cardHeights = { collapsed: 162, expanded: 274, one: 112, none: 90 };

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
    // NSH paints view borders on this overlay; Dioxus paints the wrapper.
    const border = getComputedStyle(frame.querySelector(':scope > .nsh-border') || frame);
    const textStart = input.getBoundingClientRect().left - frame.getBoundingClientRect().left
      + parseFloat(inputStyle.paddingLeft) + parseFloat(inputStyle.borderLeftWidth);
    return { stroke: border.borderTopColor, width: parseFloat(border.borderTopWidth),
      shadow: frameStyle.boxShadow, inputOutline: inputStyle.outlineStyle, textStart };
  });
  const accent = theme === 'dark' ? 'rgb(51, 204, 187)' : 'rgb(0, 126, 114)';
  assert.equal(actual.stroke, accent, `${name}: focused field uses the theme's primary stroke`);
  near(actual.width, 1, `${name}: focused stroke width`);
  assert.equal(actual.shadow, `${accent} 0px 0px 0px 1px`, `${name}: opaque 1px focus spread`);
  assert.equal(actual.inputOutline, 'none', `${name}: only the outer field paints focus`);
  near(actual.textStart, 41, `${name}: focused search text uses the legacy leading inset`);
}

async function checkNoteTruncation(rows, page, legacy, engine, name) {
  // Dioxus keeps the key in the DOM; NSH gives the row action the same
  // accessible name even when its actual Text run is already truncated.
  const note = rows.filter({ has: legacy ? page.getByText('note', { exact: true })
    : page.getByRole('button', { name: 'note', exact: true }) });
  const key = legacy ? note.locator('.row-label') : note.getByTestId('rton-index-row-key');
  const preview = legacy ? note.locator('.row-preview') : note.getByTestId('rton-index-row-preview');
  const rowBox = await box(note);
  const [nameBox, valueBox] = await Promise.all([key, preview].map(locator => locator.evaluate(node => {
    const rect = node.getBoundingClientRect();
    const style = getComputedStyle(node);
    const runs = Array.from(node.querySelectorAll('.nsh-run'), run => run.textContent);
    return { x: rect.x, width: rect.width, content: (runs.join('') || node.textContent).trim(),
      textOverflow: style.textOverflow, overflow: style.overflowX, clipped: node.scrollWidth > node.clientWidth };
  })));
  near(nameBox.x - rowBox.x, 35, `${name}: long-note key start`);
  near(nameBox.width, engine === 'webkit' ? 22.72 : 22.83, `${name}: long-note key shrinks`, 1.5);
  near(valueBox.x - rowBox.x, engine === 'webkit' ? 116.23 : 115.19, `${name}: long-note preview start`, 1.5);
  near(valueBox.width, engine === 'webkit' ? 215.77 : 216.81, `${name}: long-note preview shrinks`, 1.5);
  for (const [label, part] of [['key', nameBox], ['preview', valueBox]]) {
    if (legacy) {
      // Real CSS ellipsis leaves the unabridged source in textContent.
      assert.ok(part.clipped && part.overflow === 'hidden' && part.textOverflow === 'ellipsis',
        `${name}: Dioxus paints an ellipsis for the overflowing ${label}`);
    } else {
      assert.match(part.content, /…$/, `${name}: NSH renders an ellipsis in the ${label} text run`);
    }
  }
}

async function run(browser, url, legacy, layout) {
  const { width, height, theme } = layout;
  const compact = width === 390;
  const engine = browser.browserType().name();
  const name = `${legacy ? 'legacy' : 'nsh'}-${engine}-${width}-${theme}`;
  const context = await browser.newContext({ viewport: { width, height }, colorScheme: theme,
    locale: 'en-US', deviceScaleFactor: 1, reducedMotion: 'reduce' });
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
    const id = value => page.getByTestId(value);
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const nav = legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await nav.waitFor();
    if (legacy) await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    if (!await sidebar.isVisible()) await nav.click();
    await (legacy ? sidebar.locator('button[data-tool="rton"]')
      : sidebar.getByRole('button', { name: 'RTON Editor', exact: true })).click();

    const tool = legacy ? page.locator('.tk-tool-slot--active') : id('rton-workspace');
    const handle = legacy ? tool.locator('.ui-tool-drawer-handle') : tool.getByTestId('tool-drawer-handle');
    const drawer = legacy ? tool.locator('.ui-tool-drawer-panel:visible') : id('tool-drawer-panel').filter({ visible: true });
    const sheet = legacy ? page.locator('#rton-inspector-sheet').locator('..') : id('rton-inspector-sheet');
    const index = legacy ? sheet.locator('.rton-index-panel') : sheet.getByTestId('rton-index-panel');
    const header = legacy ? index.locator('.rton-index-header') : index.getByTestId('rton-index-header');
    const searchField = legacy ? index.locator('.rton-index-search') : index.getByTestId('rton-index-search-field');
    const query = searchField.getByRole(legacy ? 'searchbox' : 'textbox');
    const tree = legacy ? index.locator('.value-tree') : index.getByTestId('rton-index-tree-card');
    const rows = legacy ? index.locator('.value-row') : index.getByTestId('rton-index-row');
    const results = legacy ? index.locator('.value-search-results') : index.getByTestId('rton-index-results-card');
    const matchSlot = legacy ? results.locator('.value-search-virtual-row') : results.getByTestId('rton-index-match-row');
    const matchHit = legacy ? results.locator('.rton-search-result-row') : results.getByTestId('rton-index-match');
    const matchPath = '$.nested.seedCost';
    const matchAction = legacy ? matchHit.locator('.rton-search-result-path')
      : matchHit.and(results.getByRole('button', { name: matchPath, exact: true }));
    const summary = legacy ? results.locator('.value-search-summary') : results.getByTestId('rton-index-search-summary');
    const empty = legacy ? index.locator('.empty-state') : index.getByTestId('rton-index-empty');
    const openDrawer = async () => {
      if (!await drawer.isVisible()) await handle.click();
      await drawer.waitFor();
    };
    const load = async fixture => {
      await openDrawer();
      if (legacy) {
        await drawer.locator('input.file-input:not([webkitdirectory])').setInputFiles(fixture);
        const files = page.locator('#rton-file-sheet');
        await files.locator('.file-item-main').filter({ hasText: fixture.name }).click();
        // A compact file sheet can cover the middle of its own backdrop.
        if (await files.isVisible()) await page.keyboard.press('Escape');
        await files.waitFor({ state: 'hidden' });
      } else {
        const choose = page.waitForEvent('filechooser');
        await drawer.getByTestId('rton-open').click();
        await (await choose).setFiles(fixture);
        const files = id('rton-file-sheet');
        await files.getByRole('button', { name: fixture.name, exact: true }).click();
        await page.keyboard.press('Escape');
        await files.waitFor({ state: 'hidden' });
      }
      await tool.getByRole('tab', { name: fixture.name, exact: true, selected: true }).waitFor();
    };
    const show = async () => {
      await openDrawer();
      await (legacy ? drawer.getByRole('button', { name: 'Inspector sections', exact: true }) : drawer.getByTestId('rton-inspector')).click();
      const indexTab = sheet.getByRole('tab', { name: 'Inspector', exact: true });
      await indexTab.click();
      await index.waitFor();
      assert.equal(await indexTab.getAttribute('aria-selected'), 'true', `${name}: real tab activation selects Inspector`);
      // Dioxus pointer activation displays this outline in Chromium but not WebKit.
      await page.mouse.move(4, 4);
      await settle(page);
      const outline = await indexTab.evaluate(node => getComputedStyle(node).outlineStyle);
      assert.equal(outline !== 'none', engine === 'chromium', `${name}: preserves pointer focus ring policy`);
    };
    const capture = async state => {
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-index-${name}-${state}.png`), animations: 'disabled' });
    };
    const geometry = async (state, card) => {
      await settle(page);
      const [sheetBox, head, search] = await Promise.all([sheet, header, searchField].map(box));
      const sh = compactHeights[state];
      const [left, top] = compact ? [18, 837 - sh + 87] : [1056, 160];
      rect(sheetBox, compact ? [0, 837 - sh, 390, sh] : [1038, 88, 390, 860], `${name} ${state} sheet`);
      rect(head, [left, top, 354, 109.5], `${name} ${state} header`);
      rect(search, [left + 13, top + 58.5, 176, 38], `${name} ${state} search field`);
      if (card) {
        const body = await box(card);
        rect(body, [left, top + 119.5, 354, compact ? cardHeights[state] : 650.5], `${name} ${state} card`);
        const radius = await card.evaluate(node => parseFloat(getComputedStyle(node).borderTopLeftRadius));
        near(radius, 16, `${name} ${state}: card corner radius`);
      }
      await capture(state);
      return { left, top, sheet: sheetBox.height };
    };

    await load({ name: filename, mimeType: 'application/json', buffer: Buffer.from(source) });
    await show();
    const nest = rows.filter({ has: page.getByText('nested', { exact: true }) });
    const seed = rows.filter({ has: page.getByText('seedCost', { exact: true }) });
    await nest.waitFor();
    assert.equal(await rows.count(), 5, `${name}: initial projection shows five rows`);
    const regular = await geometry('collapsed', tree);
    rect(await box(rows.first()), [regular.left + 9, regular.top + 130.5, 336, 28], `${name}: first tree row`);
    const disclosure = legacy ? nest.locator('.row-disclosure') : nest.getByTestId('rton-index-disclosure');
    await disclosure.click();
    await seed.waitFor();
    assert.equal(await rows.count(), 9, `${name}: expanding nested adds four rows`);
    await geometry('expanded', tree);
    if (!compact) await checkNoteTruncation(rows, page, legacy, engine, name);
    await disclosure.click();
    await seed.waitFor({ state: 'hidden' });

    await query.fill('unlikely-no-matches');
    const noMatch = (legacy ? results.locator('.value-search-empty') : results.getByTestId('rton-index-search-summary'))
      .filter({ hasText: 'No matches' });
    await noMatch.waitFor();
    await focused(query, `${name}: replacing the tree with results retains the input focus`);
    const none = await geometry('none', results);
    rect(await box(noMatch), [none.left + 23, none.top + 142.5, 308, 44], `${name}: no-match notice`);
    assert.equal(await matchHit.count(), 0, `${name}: no result rows for an unmatched query`);
    const clear = legacy ? searchField.locator('.rton-index-search-clear') : searchField.getByTestId('rton-index-clear');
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
    rect(await box(summary), [one.left + 13, one.top + 132.5, 328, 36], `${name}: one-result summary`);
    rect(await box(matchSlot), [one.left + 13, one.top + 174.5, 328, 44], `${name}: one-result virtual row`);
    near((await box(matchHit)).height, 40, `${name}: one-result hit area`);
    const [path, preview] = await Promise.all([
      legacy ? matchAction : matchHit.getByTestId('rton-index-match-path'),
      legacy ? matchHit.locator('.rton-search-result-preview') : matchHit.getByTestId('rton-index-match-preview'),
    ].map(box));
    near(path.x - one.left, 17, `${name}: path starts at the result's leading inset`);
    near(preview.x - one.left, 121.8125, `${name}: preview occupies the second column`, 2);
    near(path.y + path.height / 2, preview.y + preview.height / 2, `${name}: result path and preview stay on one line`);

    if (legacy) {
      await matchAction.click();
      await page.waitForFunction(() => document.querySelector('.tk-tool-slot--active .virtual-text-caret')
        ?.closest('.virtual-text-line-view')?.textContent.includes('seedCost'));
    } else {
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
    }
    assert.ok(await sheet.isVisible(), `${name}: source jump keeps the sheet open`);
    await page.keyboard.press('Escape');
    await sheet.waitFor({ state: 'hidden' });

    await load(rawFixture);
    await show();
    await empty.getByText('No RTON value', { exact: true }).waitFor();
    assert.ok(await query.isDisabled(), `${name}: unparsed documents disable search`);
    const blank = await geometry('raw');
    rect(await box(empty), [blank.left + 10, blank.top + 129.5, 334, 67], `${name}: unparsed empty card`);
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
      for (const url of [legacyUrl, nshUrl].filter(Boolean)) {
        for (const layout of layouts) await run(browser, new URL(url), url === legacyUrl, layout);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
