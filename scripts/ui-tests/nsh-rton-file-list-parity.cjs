// LEGACY_UI_TEST_URL adds the Dioxus reference; with only that URL, run the
// reference alone. The normal Web runner supplies UI_TEST_URL for NSH.
const assert = require('node:assert/strict');
const { mkdir, mkdtemp, rm, writeFile } = require('node:fs/promises');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const folderName = 'Root';
const longFileName = 'beta-CUSTOM_GAMEPLAY_RULES_MOVEMENT_AUTOMATION_EXTENDED_LANGUAGE_CONFIGURATION_植物世界图鉴翻译-0123456789.json';
const fileNames = ['alpha.json', longFileName, 'delta.json', 'gamma.json', 'omega.json'];
const match = 'delta.json';
const formats = ['RTON', 'JSON', 'YAML', 'TOML'];
const compactHeights = { empty: 276.5, expanded: 556.5, collapsed: 286.5, filtered: 340.5, noMatch: 276.5 };
const layouts = [
  // Still wide enough for the side sheet, below the desktop docking threshold.
  { width: 960, height: 960, theme: 'dark' },
  { width: 390, height: 844, theme: 'light' },
];

function near(actual, expected, label, tolerance = 1) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}px, got ${actual}px`);
}

function rect(actual, expected, label) {
  ['x', 'y', 'width', 'height'].forEach((part, index) => near(actual[part], expected[index], `${label}: ${part}`));
}

async function box(locator) {
  await locator.waitFor();
  const result = await locator.boundingBox();
  assert.ok(result, `${locator} has a visible box`);
  return result;
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function isFocused(locator, message) {
  const handle = await locator.elementHandle();
  try {
    await locator.page().waitForFunction(node => document.activeElement === node, handle);
  } catch (error) {
    throw new Error(message, { cause: error });
  } finally {
    await handle.dispose();
  }
}

async function hasPaintedCaption(control, caption) {
  return control.evaluate((node, caption) => {
    const walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    for (let text = walk.nextNode(); text; text = walk.nextNode()) {
      if (text.data.replace(/[\u2066-\u2069]/g, '').trim() !== caption) continue;
      // Dioxus retains the accessible label even when compact CSS paints
      // it at font-size:0. An accessible name alone is not a visible caption.
      const range = document.createRange();
      range.selectNodeContents(text);
      const bounds = range.getBoundingClientRect();
      if (parseFloat(getComputedStyle(text.parentElement).fontSize) > 0 && bounds.width > 0 && bounds.height > 0) return true;
    }
    return false;
  }, caption);
}

async function run(browser, url, legacy, layout, fixture) {
  const { width, height, theme } = layout;
  const compact = width === 390;
  const engine = browser.browserType().name();
  const name = `${legacy ? 'legacy' : 'nsh'}-${engine}-${width}-${theme}`;
  const context = await browser.newContext({ viewport: { width, height }, colorScheme: theme,
    locale: 'en-US', reducedMotion: 'reduce', deviceScaleFactor: 1 });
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
    const handle = tool.locator('.ui-tool-drawer-handle');
    const drawer = tool.locator('.ui-tool-drawer-panel:visible');
    const inner = legacy ? page.locator('#rton-file-sheet') : id('rton-file-sheet');
    const sheet = legacy ? inner.locator('..') : inner;
    const header = legacy ? inner.locator('.panel-header') : inner.getByTestId('rton-files-header');
    const searchFrame = legacy ? inner.locator('.file-search-inner') : inner.getByTestId('rton-file-search-frame');
    const query = searchFrame.getByPlaceholder('Search files', { exact: true });
    const rail = legacy ? inner.locator('.file-list') : inner.getByTestId('rton-files-rail');
    const tree = legacy ? rail : inner.getByTestId('rton-files');
    const empty = legacy ? rail.locator('.file-list-empty') : rail.getByTestId('rton-files-empty');
    const folder = legacy ? tree.locator('.file-tree-folder-row') : tree.getByTestId('rton-file-folder');
    const folderItem = tree.getByRole('treeitem').filter({ has: page.getByText(folderName, { exact: true }) });
    const folderButton = legacy ? folder.locator('.file-tree-disclosure') : folder.getByTestId('rton-file-collapse');
    const files = legacy ? tree.locator('.file-item') : tree.getByTestId('rton-file-row');
    const file = filename => files.filter({ has: filename === longFileName
      ? page.getByRole('button', { name: /^beta-CUSTOM_GAMEPLAY/ })
      : page.getByText(filename, { exact: true }) });
    const clear = legacy ? searchFrame.locator('.file-search-clear') : searchFrame.getByTestId('rton-file-search-clear');
    const all = legacy ? header.getByRole('button', { name: 'All', exact: true }) : header.getByTestId('rton-files-select-all');
    const none = legacy ? header.getByRole('button', { name: 'None', exact: true }) : header.getByTestId('rton-files-select-none');
    const exports = formats.map(format => legacy ? header.getByRole('button', { name: format, exact: true })
      : header.getByTestId(`rton-files-export-${format.toLowerCase()}`));
    const selection = legacy ? header.locator('.panel-header-main p') : header.getByTestId('rton-files-selection');
    // Fluent on the reference site isolates substituted numbers for bidi.
    const expectSelected = count => selection.filter({
      hasText: new RegExp(`^Selected[\\s\\u2066-\\u2069]+${count}[\\s\\u2066-\\u2069]*/[\\s\\u2066-\\u2069]*5[\\s\\u2066-\\u2069]+files$`),
    }).waitFor();
    const listButton = () => legacy ? drawer.getByRole('button', { name: 'File List', exact: true }) : id('rton-toggle-files');
    const openLegacyTools = async () => {
      if (!await drawer.isVisible()) await handle.click();
      await drawer.waitFor();
    };
    const closeSheet = async () => {
      await page.keyboard.press('Escape');
      await sheet.waitFor({ state: 'hidden' });
    };
    const waitForExpandedSheetWidth = async () => {
      const node = await sheet.elementHandle();
      try {
        await page.waitForFunction(node => node.getBoundingClientRect().width > 500, node);
      } finally {
        await node.dispose();
      }
    };
    const geometry = async state => {
      const sheetHeight = compact ? compactHeights[state] : 860;
      const top = compact ? 837 - sheetHeight : 88;
      const headerTop = top + (compact ? 33 : 18);
      const listTop = headerTop + 163.5;
      const target = [0, top, 390, sheetHeight];
      const node = await sheet.elementHandle();
      try {
        // The bottom/side tray can still be transitioning for several
        // frames after a responsive resize. Keep the exact assertion below
        // so a genuinely wrong box reports its observed geometry.
        await page.waitForFunction(({ node, target }) => {
          const box = node.getBoundingClientRect();
          return [box.x, box.y, box.width, box.height].every((value, i) => Math.abs(value - target[i]) <= 1);
        }, { node, target }, { timeout: 2500 });
      } catch (error) {
        if (error.name !== 'TimeoutError') throw error;
      } finally {
        await node.dispose();
      }
      await settle(page);
      const [outer, head, search, list] = await Promise.all([sheet, header, searchFrame, rail].map(box));
      rect(outer, target, `${name} ${state}: sheet`);
      rect(head, [18, headerTop, 354, 105.5], `${name} ${state}: header`);
      rect(search, [18, headerTop + 115.5, 354, 38], `${name} ${state}: search frame`);
      rect(list, [18, listTop, 354, (compact ? 819 : 930) - listTop], `${name} ${state}: list card`);
      if (state === 'empty' || state === 'noMatch') {
        rect(await box(empty), [27, listTop + 9, 336, 44], `${name} ${state}: empty notice`);
      }
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-files-${name}-${state}.png`), animations: 'disabled' });
      return list;
    };

    if (legacy) {
      await openLegacyTools();
      await listButton().click();
    } else {
      // Removing the only row keeps the sheet open to show its empty state.
      const choose = page.waitForEvent('filechooser');
      await id('rton-open-empty').click();
      await (await choose).setFiles({ name: 'empty.json', mimeType: 'application/json', buffer: Buffer.from('{}') });
      await files.getByTestId('rton-file-remove').click();
    }
    await empty.filter({ hasText: /^No file open$/ }).waitFor();
    assert.ok(await query.isDisabled(), `${name}: no files disables search`);
    for (const control of [all, none, ...exports]) assert.ok(await control.isDisabled(), `${name}: empty selection controls and exports are disabled`);
    await geometry('empty');
    await closeSheet();

    // Use the real directory picker to preserve webkitRelativePath and
    // exercise the root folder and exactly five imported child rows.
    if (legacy) {
      await openLegacyTools();
      await drawer.locator('input[webkitdirectory]').setInputFiles(fixture);
    } else {
      const pick = page.waitForEvent('filechooser');
      await id('rton-open-folder-empty').click();
      const chooser = await pick;
      // Check the live directory input before WebKit starts enumerating the
      // fixture. The preceding single-file picker is removed on change.
      assert.ok(await chooser.element().evaluate(input => input.isConnected && input.webkitdirectory),
        `${name}: Open Folder presents a mounted directory picker`);
      await chooser.setFiles(fixture);
    }
    await file(fileNames.at(-1)).waitFor();
    assert.equal(await files.count(), 5, `${name}: the folder imports five files`);
    assert.equal(await folderItem.getAttribute('aria-expanded'), 'true', `${name}: new folder opens expanded`);
    const list = await geometry('expanded');
    const rootCard = await box(folder);
    const firstCard = await box(file(fileNames[0]));
    const secondCard = await box(file(fileNames[1]));
    rect(rootCard, [list.x + 9, list.y + 9, 336, 46], `${name}: root folder card`);
    rect(firstCard, [list.x + 23, list.y + 63, 322, 48], `${name}: indented file card`);
    near(secondCard.y - firstCard.y, 54, `${name}: file row slot pitch`);

    await expectSelected(0);
    assert.ok(await all.isEnabled(), `${name}: loaded files enable All`);
    for (const control of [none, ...exports]) assert.ok(await control.isDisabled(), `${name}: zero selected disables None and export`);

    const longRow = file(longFileName);
    const opener = legacy ? longRow.locator('.file-item-main') : longRow.getByTestId('rton-file-open-row');
    const check = longRow.getByRole('checkbox');
    const path = `${folderName}/${longFileName}`;
    const tooltip = legacy ? page.getByRole('tooltip').filter({ hasText: 'beta-CUSTOM_GAMEPLAY' })
      : page.getByText(path, { exact: true }).filter({ visible: true });
    const expectFilenameLane = async dirty => {
      const name = longRow.getByTestId('rton-file-name');
      const remove = longRow.getByTestId('rton-file-remove');
      const mark = longRow.getByTestId('rton-file-dirty-mark');
      const [caption, trigger, action] = await Promise.all([name, opener, remove].map(box));
      assert.ok(caption.x + caption.width <= trigger.x + trigger.width - 9,
        `long filename stays within the opener's padded lane: ${JSON.stringify({ caption, trigger })}`);
      assert.ok(trigger.x + trigger.width <= action.x + 1, 'opening the file does not cover its remove control');
      const visibleName = await name.locator('.nsh-run').allTextContents();
      assert.match(visibleName.join(''), /…$/, 'NSH paints an ellipsis for the truncated filename');
      if (dirty) {
        const star = await box(mark);
        assert.ok(star.x >= caption.x + caption.width && star.x + star.width <= trigger.x + trigger.width - 9,
          `dirty mark stays visible between filename and remove control: ${JSON.stringify({ caption, star, trigger })}`);
      } else {
        assert.equal(await mark.count(), 0, 'unmodified file has no dirty mark');
      }
    };
    const expectPathHint = async trigger => {
      const hint = await box(tooltip);
      const text = (await tooltip.textContent()).replace(/[\r\n\u200b\u2066-\u2069]/g, '');
      assert.equal(text, path, `${name}: ${trigger} reveals the entire relative path`);
      assert.ok(hint.x >= 7 && hint.x + hint.width <= width - 7 && hint.y >= 7 && hint.y + hint.height <= height - 7,
        `${name}: ${trigger} hint stays inside the viewport: ${JSON.stringify(hint)}`);
    };
    await check.click();
    await expectSelected(1);
    if (!legacy) {
      await expectFilenameLane(false);
      assert.equal(await opener.getAttribute('aria-description'), path, `${name}: assistive technology can read the relative path`);
      // Use the existing tab order, not an additional focus stop for the hint.
      await page.mouse.move(width - 4, 4);
      await check.focus();
      await page.keyboard.press('Tab');
      await isFocused(opener, `${name}: Tab moves from selection to opening the file`);
      await expectPathHint('keyboard focus');
      await query.focus();
      await tooltip.waitFor({ state: 'hidden' });
    }
    await opener.hover();
    await expectPathHint('hover');
    if (screenshots) await page.screenshot({ path: join(screenshots, `rton-files-${name}-long-path.png`), animations: 'disabled' });
    await opener.click({ button: 'right' });
    await expectSelected(1);
    assert.equal(await page.getByRole('menu').count(), 0, `${name}: the File List does not open an app context menu`);
    await none.click();
    await expectSelected(0);

    await all.click();
    await expectSelected(5);
    for (const control of [none, ...exports]) assert.ok(await control.isEnabled(), `${name}: selection enables None and export`);
    const [headBox, allBox, noneBox, ...exportBoxes] = await Promise.all([header, all, none, ...exports].map(box));
    near(allBox.width, compact ? (legacy ? 42 : 40) : (legacy ? 57 : 54), `${name}: All button width`, compact ? 1 : 2);
    near(noneBox.width, compact ? (legacy ? 42 : 40) : (legacy ? 71 : 69), `${name}: None button width`, compact ? 1 : 2);
    near(allBox.height, 34, `${name}: All button height`);
    near(noneBox.height, 34, `${name}: None button height`);
    near(noneBox.x - allBox.x - allBox.width, legacy ? 5 : 2, `${name}: selection button gap`);
    near(noneBox.y, headBox.y + 13, `${name}: selection button top inset`);
    near(noneBox.x + noneBox.width, headBox.x + headBox.width - 13, `${name}: selection button trailing inset`);
    for (const [i, option] of exportBoxes.entries()) {
      const gap = legacy ? 5 : 2;
      const width = (headBox.width - 26 - 3 * gap) / 4;
      rect(option, [headBox.x + 13 + i * (width + gap), headBox.y + 59, width, 34], `${name}: ${formats[i]} export button`);
    }
    assert.equal(await hasPaintedCaption(all, 'All'), !compact, `${name}: All caption follows the narrow control breakpoint`);
    assert.equal(await hasPaintedCaption(none, 'None'), !compact, `${name}: None caption follows the narrow control breakpoint`);
    await none.click();
    await expectSelected(0);
    for (const control of exports) assert.ok(await control.isDisabled(), `${name}: clearing selection disables export again`);

    const treeNode = await tree.elementHandle();
    const queryNode = await query.elementHandle();
    try {
      await folderButton.click();
      await file(fileNames[0]).waitFor({ state: 'hidden' });
      assert.equal(await folderItem.getAttribute('aria-expanded'), 'false', `${name}: disclosure collapses the folder`);
      await geometry('collapsed');

      if (legacy) {
        await folderButton.press('Enter');
      } else {
        assert.equal(await tree.getAttribute('role'), 'tree', `${name}: File List remains a native Tree`);
        await tree.focus();
        await page.keyboard.press('Home');
        await page.keyboard.press('ArrowRight');
        await isFocused(tree, `${name}: keyboard expansion leaves focus on the Tree`);
      }
      await file(fileNames.at(-1)).waitFor();
      assert.equal(await folderItem.getAttribute('aria-expanded'), 'true', `${name}: keyboard reopens the folder`);

      await query.fill(match.toUpperCase());
      await file(match).waitFor();
      await file(fileNames[0]).waitFor({ state: 'hidden' });
      assert.equal(await files.count(), 1, `${name}: filtering is case insensitive and keeps the folder`);
      await isFocused(query, `${name}: filtering retains search focus`);
      await geometry('filtered');

      await query.fill('nothing-matches-this');
      await empty.filter({ hasText: /^No matching files$/ }).waitFor();
      await isFocused(query, `${name}: no matches does not lose search focus`);
      await geometry('noMatch');
      assert.equal(await files.filter({ visible: true }).count(), 0, `${name}: no matches hides every file`);
      assert.equal(await tree.getByRole('treeitem').count(), 0, `${name}: no matches hides rows from assistive technology`);
      if (!legacy) {
        for (const control of [all, none, ...exports]) assert.ok(await control.isDisabled(), `${name}: no matches and no selected files disables batch controls`);
        await page.keyboard.press('Shift+Tab');
        await isFocused(clear, `${name}: reverse Tab wraps from search to Clear and skips hidden rows`);
        await page.keyboard.press('Tab');
        await isFocused(query, `${name}: forward Tab wraps from Clear to search`);
      }
      await clear.click();
      await file(fileNames.at(-1)).waitFor();
      assert.equal(await query.inputValue(), '', `${name}: clear resets the filter`);
      assert.ok(await query.evaluate((node, original) => node === original, queryNode), `${name}: search input stays mounted`);
      assert.ok(await tree.evaluate((node, original) => node === original, treeNode), `${name}: Tree stays mounted during projection changes`);
    } finally {
      await treeNode.dispose();
      await queryNode.dispose();
    }

    if (!compact) {
      // Check this transition after the fixed desktop geometry cases: the
      // reference shell can change its sidebar state when resized back up.
      await all.click();
      await expectSelected(5);
      await page.setViewportSize({ width: 700, height });
      await waitForExpandedSheetWidth();
      await settle(page);
      assert.ok(await hasPaintedCaption(all, 'All'), `${name}: All still paints its caption at 700px`);
      assert.ok(await hasPaintedCaption(none, 'None'), `${name}: None still paints its caption at 700px`);
      await expectSelected(5);
      await none.click();
      await expectSelected(0);
    }
    if (!legacy) {
      await opener.click();
      if (await sheet.isVisible()) await closeSheet();
      await tool.getByRole('tab', { name: longFileName, exact: true, selected: true }).waitFor();
      const editor = tool.locator('[data-testid^="rton-code-editor-"]:visible');
      await editor.click({ position: { x: 120, y: 13 } });
      const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
      await page.keyboard.press(`${modifier}+a`);
      await page.keyboard.insertText('{"source":"changed-long-file"}');
      await listButton().click();
      await expectFilenameLane(true);
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-files-${name}-dirty-long-name.png`), animations: 'disabled' });
    }
    const action = legacy ? file(match).locator('.file-item-main') : file(match).getByTestId('rton-file-open-row');
    await action.click();
    if (await sheet.isVisible()) await closeSheet();
    await tool.getByRole('tab', { name: match, exact: true, selected: true }).waitFor();
    assert.deepEqual(errors, [], `${name}: no browser errors`);
    console.log(`${name}: File List layouts, selection and long file path${legacy ? '' : '/dirty-name lane'} passed`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const scratch = await mkdtemp(join(tmpdir(), 'nsh-rton-file-list-parity-'));
  const fixture = join(scratch, folderName);
  try {
    await mkdir(fixture);
    await Promise.all(fileNames.map((name, i) => writeFile(join(fixture, name), JSON.stringify({ source: `file-list-marker-${i}` }))));
    for (const engine of [chromium, webkit]) {
      if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
      const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
        ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
      try {
        for (const url of [legacyUrl, nshUrl].filter(Boolean)) {
          for (const layout of layouts) await run(browser, new URL(url), url === legacyUrl, layout, fixture);
        }
      } finally {
        await browser.close();
      }
    }
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
