// Generate fixtures with:
// RSB_PATCH_FIXTURE_DIR="$PWD/target/rsb-patch-fixtures" cargo test -p rsb-tool --no-default-features write_patch_fixtures_when_requested
const assert = require('node:assert/strict');
const { assertInputContrast } = require('./input-contrast.cjs');
const { statSync } = require('node:fs');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const base = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.RSB_PATCH_FIXTURE_DIR || resolve(__dirname, '../../target/rsb-patch-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const fixture = name => resolve(fixtures, name);
const storedSize = statSync(fixture('after.rsbpatch')).size;
const targetKiB = (statSync(fixture('after.rsb')).size / 1024).toFixed(2);
// The fixture has a 48-byte RSBP header and three 152-byte packet records.
const deltaSize = storedSize - 48 - 3 * 152;

async function workflowLayout(page, dialog, { stacked = false } = {}) {
  const get = part => dialog.getByTestId(`rsb-patch-workflow-${part}`);
  const near = (actual, expected, name, tolerance = 2) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${name}: expected ${expected}px, got ${actual}px`);
  };
  const [card, head, slots, before, other, mode, options, stored, raw, footer, close] = await Promise.all([
    dialog, get('heading'), get('slots'), get('before'), get('other'), get('mode'),
    get('options'), get('stored'), get('raw'), get('buttons'), get('close'),
  ].map(locator => locator.boundingBox()));
  const bottom = bounds => bounds.y + bounds.height;
  near(card.width, stacked ? 358 : 648, 'responsive sheet width');
  near(card.x, (page.viewportSize().width - card.width) / 2, 'centered sheet');
  near(card.y, (page.viewportSize().height - card.height) / 2, 'vertical placement');
  near(head.x - card.x, stacked ? 17 : 25, 'heading inset');
  near(close.width, 36, 'visible close control');
  const progress = await dialog.getByTestId('patch-input-count').boundingBox();
  assert.ok(progress.y >= bottom(head) && bottom(progress) <= slots.y, 'input count separates the heading from the file slots');
  near(before.width, other.width, 'equal input widths');
  near(before.height, 92, 'three rows of file information');
  near(other.height, 92, 'both file slots have equal height');
  if (stacked) {
    near(other.y - bottom(before), 3, 'stacked input gap');
    near(before.width, slots.width, 'phone input fills the sheet');
  } else {
    near(before.y, other.y, 'aligned inputs');
    near(other.x - before.x - before.width, 3, 'horizontal input gap');
  }
  near(mode.y - bottom(slots), 16, 'mode follows the two file slots');
  near(stored.width, raw.width, 'mode options share a row');
  near(raw.x - stored.x - stored.width, 2, 'connected packet modes');
  near(options.y, stored.y, 'first mode top edge');
  near(raw.height, stored.height, 'mode options align');
  near(footer.y - bottom(mode), 16, 'footer follows the mode options');
  near(footer.height, 40, 'footer action height');
  assert.ok(bottom(footer) < bottom(card), 'footer stays inside sheet');
  await page.waitForFunction(() => {
    const close = document.querySelector('[data-testid="rsb-patch-workflow-close"]');
    return close && close.contains(document.activeElement);
  });
}

async function slotOutline(slot) {
  return slot.evaluate(node => getComputedStyle(node.querySelector(':scope > .nsh-border') || node).borderTopStyle);
}

async function emptyRecordDetail(page, { dark, narrow = false }) {
  const pane = page.getByTestId('rsb-patch-details');
  const overview = page.getByTestId('patch-overview');
  const largest = page.getByTestId('patch-open-largest');
  await largest.getByText('Data_Common', { exact: true }).waitFor();
  await overview.getByText('复用 · 0 B', { exact: true }).waitFor();
  assert.equal(await overview.getByText(deltaSize + ' B', { exact: true }).count(), 2,
    'unchanged metadata leaves the entire VCDIFF payload in RSG records');
  await overview.getByText('1 / 3 RSG', { exact: true }).waitFor();
  const [box, summary, entry] = await Promise.all([pane, overview, largest].map(node => node.boundingBox()));
  assert.ok(box.width >= 236 && (!narrow || box.width === 236));
  assert.ok(entry.y >= summary.y + summary.height && entry.y + entry.height < box.y + box.height);
  assert.equal(await pane.evaluate(node => getComputedStyle(node).borderRadius), '22px');
  const color = await pane.evaluate(node => Number(getComputedStyle(node).backgroundColor.match(/\d+/)[0]));
  assert.equal(color < 128, dark, 'details follow theme');
  return [box, summary, entry];
}

async function recordSearchStyle(page, { inline, dark }) {
  const shell = page.getByTestId('rsb-patch-search-box');
  const control = page.getByTestId('rsb-patch-search');
  const edit = control.getByRole('textbox', { name: '搜索 RSG…', exact: true });
  const table = page.getByTestId('rsb-patch-records-table');
  const outlineColor = dark ? 'rgb(51, 204, 187)' : 'rgb(0, 117, 104)';
  const boxes = await Promise.all([shell, control, edit].map(locator => locator.boundingBox()));
  const [outer, field, content] = boxes;
  await assertInputContrast(edit);
  assert.equal(await shell.getAttribute('role'), 'group');
  assert.notEqual(await shell.getAttribute('tabindex'), '0', 'the icon shell is not a separate Tab stop');
  assert.equal(outer.height, 40);
  assert.equal(field.height, 40, 'native input fills the search control');
  assert.equal(field.y, outer.y);
  assert.equal(Math.round(field.x - outer.x), 26, 'the search icon has dedicated space');
  assert.ok(content.height >= 38 && content.x > field.x, 'editable text stays inset');
  const filters = await page.getByTestId('patch-filters').boundingBox();
  assert.equal(filters.y === outer.y, inline, 'compact layouts stack filters above the field');
  const surface = await shell.evaluate(node => getComputedStyle(node).backgroundColor);
  assert.notEqual(surface, 'rgba(0, 0, 0, 0)');
  await edit.hover();
  assert.equal(await shell.evaluate(node => getComputedStyle(node).backgroundColor), surface);
  const waitForEditFocus = () => page.waitForFunction(() => {
    const field = document.querySelector('[data-testid="rsb-patch-search"] input');
    return field === document.activeElement;
  });
  await shell.click({ position: { x: 17, y: outer.height / 2 } });
  await waitForEditFocus();
  await page.keyboard.press('Tab');
  assert.ok(await table.evaluate(node => node.contains(document.activeElement)),
    'clicking the search icon focuses the field without adding a keyboard stop');
  await control.click({ position: { x: 5, y: field.height / 2 } });
  await waitForEditFocus();
  await page.keyboard.press('Tab');
  assert.ok(await table.evaluate(node => node.contains(document.activeElement)),
    'Tab moves from search into the record grid');
  await page.keyboard.press('Shift+Tab');
  await waitForEditFocus();
  // Traversal out of the grid goes in both directions without Escape.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  const next = page.viewportSize().width > 720 ? page.getByTestId('patch-open-largest') : null;
  if (next) {
    const divider = page.getByTestId('rsb-patch-inspector-splitter');
    const focused = node => node.contains(document.activeElement);
    assert.ok(await divider.evaluate(focused), 'Tab reaches the adjustable divider from the record grid');
    await page.keyboard.press('Tab');
    assert.ok(await next.evaluate(focused), 'Tab leaves the divider for the details pane');
    await page.keyboard.press('Shift+Tab');
    assert.ok(await divider.evaluate(focused), 'Shift+Tab returns through the divider');
  } else {
    assert.ok(await table.evaluate(node => !node.contains(document.activeElement)),
      'Tab leaves the last record on a phone');
  }
  await page.keyboard.press('Shift+Tab');
  assert.ok(await table.evaluate(node => node.contains(document.activeElement)),
    'Shift+Tab re-enters the record grid from the next control');
  await page.keyboard.press('Shift+Tab');
  await waitForEditFocus();
  await page.waitForFunction(color => {
    const surface = getComputedStyle(document.querySelector('[data-testid="rsb-patch-search-box"]'));
    return surface.outlineStyle === 'solid' && surface.outlineWidth === '2px'
      && surface.outlineOffset === '1px' && surface.outlineColor === color;
  }, outlineColor);
  return edit;
}

async function tabPastCommands(page) {
  const keys = ['patch-quick-apply', 'patch-quick-export'];
  if (page.viewportSize().width > 720) keys.push('rsb-patch-toggle-details');
  if (page.viewportSize().width <= 720 && await page.getByTestId('patch-clear-selection').isVisible()) keys.push('patch-clear-selection');
  for (const key of [...keys, 'patch-filter-all', 'patch-filter-changed', 'patch-filter-reused']) {
    await page.keyboard.press('Tab');
    assert.ok(await page.getByTestId(key).evaluate(node => node.contains(document.activeElement)), key + ' is keyboard reachable');
  }
  await page.keyboard.press('Tab');
}

async function workspaceNotice(browser, engine, width, height, colorScheme) {
  const page = await browser.newPage({
    locale: 'zh-CN', colorScheme, viewport: { width, height },
  });
  page.setDefaultTimeout(20_000);
  try {
    await page.goto(base);
    const id = name => page.getByTestId(name);
    const host = id('rsb-patch-workspace');
    const board = id('rsb-patch-board');
    const header = id('rsb-patch-record-header');
    const table = id('rsb-patch-records-table');
    const status = id('rsb-patch-status');
    const toggle = id('lawnforge-nav-toggle');
    const getError = () => status.getByRole('alert').filter({ hasText: /invalid RSBPatch magic/i });
    const edges = rect => [rect.x, rect.width, rect.y + rect.height];
    const phoneShell = [2, width - 4, height - 9];
    const noticeEdges = [12, width - 24, height - 14];
    const capture = async state => {
      if (screenshots) {
        await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-workspace-${width}x${height}-${state}.png`) });
      }
    };
    const drop = async (name, bytes) => host.evaluate((node, file) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(file.bytes)], file.name));
      for (const type of ['dragenter', 'dragover', 'drop']) {
        node.dispatchEvent(new DragEvent(type, { dataTransfer: transfer, bubbles: true, cancelable: true }));
      }
    }, { name, bytes: [...bytes] });
    if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
    await id('lawnforge-sidebar').getByRole('button', { name: 'RSB Patch', exact: true }).click();
    await board.getByText('创建、检查或应用 RSB 补丁', { exact: true }).waitFor();
    const empty = await board.boundingBox();
    assert.deepEqual(edges(empty), [8, width - 16, height - 15], 'shared launch insets');
    assert.equal(empty.y, 90);
    assert.equal(await status.count(), 0, 'the initial view has no status bar');
    await capture('empty');
    await drop('invalid.rsbpatch', Buffer.from('invalid-fixture'));
    await getError().waitFor();
    assert.deepEqual(await board.boundingBox(), empty);
    assert.deepEqual(edges(await status.boundingBox()), [18, width - 36, height - 20]);

    await drop('after.rsbpatch', await readFile(fixture('after.rsbpatch')));
    await status.getByText('已打开 1 个补丁。', { exact: true }).waitFor();
    await id('rsb-patch-details').waitFor({ state: 'hidden' });
    const loaded = await board.boundingBox();
    assert.deepEqual(edges(loaded), phoneShell, 'loaded board restores the editor gutters');
    assert.equal(loaded.y, 126, 'the content starts below the tab row and gap');
    const short = height < 560;
    const inline = false;
    const metrics = await id('rsb-patch-metrics').boundingBox();
    assert.equal(metrics.height, short ? 52 : 68, 'compact summary leaves room for records');
    await id('rsb-patch-metrics').getByText(storedSize + ' B → ' + targetKiB + ' KiB RSB', { exact: true }).waitFor();
    const opened = await table.boundingBox();
    assert.deepEqual(edges(opened), [2, width - 4, height - 9 - 48]);
    assert.ok(opened.height >= (short ? 105 : height - 460), `compact table is only ${opened.height}px high at H${height}`);
    assert.equal((await header.boundingBox()).height, short ? 96 : 106, 'record header frees space in short windows');
    const success = await status.boundingBox();
    assert.deepEqual(edges(success), noticeEdges);
    assert.equal(success.height, 36);
    await capture('loaded');
    const search = await recordSearchStyle(page, { inline, dark: colorScheme === 'dark' });
    await capture('search-focus');
    await page.keyboard.type('Textures');
    await header.getByText('1 / 3', { exact: true }).waitFor();
    await search.fill('');
    await header.getByText('3 / 3', { exact: true }).waitFor();
    // A pointer can select the first record without moving physical focus
    // from the add-file button. Tab must still reach the search, including
    // when the same row was already selected and no selection event fires.
    const add = id('rsb-patch-open-tab');
    for (const _ of [0, 1]) {
      await add.focus();
      await page.mouse.click(opened.x + 80, opened.y + 48);
      await id('rsb-patch-metrics').getByText(/^MD5\s+[\da-f]{32}$/).waitFor();
      assert.deepEqual(await table.boundingBox(), opened, 'inline packet summary keeps rows in place');
      assert.ok(await add.evaluate(node => node.contains(document.activeElement)),
        'pointer selection does not steal focus from the add-file button');
      await tabPastCommands(page);
      assert.ok(await search.evaluate(node => document.activeElement === node),
        'a pointer-selected record does not consume Tab on an unrelated control');
    }
    await page.keyboard.press('Tab');
    await page.waitForFunction(() => getComputedStyle(document.querySelector('[data-testid="rsb-patch-search-box"]')).outlineStyle === 'none');

    await host.getByRole('tab', { name: 'after.rsbpatch', exact: true }).click();
    await status.waitFor({ state: 'hidden' });
    assert.deepEqual(await table.boundingBox(), opened, 'clearing the notice does not move or resize the table');
    await drop('invalid.rsbpatch', Buffer.from('invalid-fixture'));
    await getError().waitFor();
    assert.deepEqual(await table.boundingBox(), opened, 'an error does not reduce the record viewport');
    const failed = await status.boundingBox();
    assert.deepEqual(edges(failed), noticeEdges);
    assert.ok(failed.height >= 30, 'the multiline error remains readable');

    for (const notice of [success, failed]) {
      assert.ok(opened.y + opened.height <= notice.y, 'status copy stays clear of the last record');
    }
    if (short) {
      const point = { x: opened.x + 80, y: opened.y + 48 };
      assert.ok(await table.evaluate((node, { x, y }) => node.contains(document.elementFromPoint(x, y)), point),
        'record selection remains accessible in a short viewport');
      await page.mouse.click(point.x, point.y);
    }
    await capture('error');
    if (width === 650) {
      await search.fill('no-such-record');
      await header.getByText('0 / 3', { exact: true }).waitFor();
      await page.setViewportSize({ width: 720, height });
      await page.waitForFunction(() => document.querySelector('[data-testid="rsb-patch-board"]')?.getBoundingClientRect().width === 716);
      await id('rsb-patch-details').waitFor({ state: 'hidden' });
      await page.setViewportSize({ width: 721, height });
      await emptyRecordDetail(page, { dark: colorScheme === 'dark', narrow: true });
      await page.setViewportSize({ width: 720, height });
      await id('rsb-patch-details').waitFor({ state: 'hidden' });
      await header.getByText('0 / 3', { exact: true }).waitFor();
    }
    console.log(engine.name(), `${width}×${height} RSBP empty and loaded frame, search, and notice: OK`);
  } finally {
    await page.close();
  }
}

async function middleWorkspace(browser, engine) {
  const height = 844;
  const page = await browser.newPage({
    locale: 'zh-CN', colorScheme: 'light', reducedMotion: 'reduce',
    viewport: { width: 850, height },
  });
  page.setDefaultTimeout(20_000);
  const id = name => page.getByTestId(name);
  const host = id('rsb-patch-workspace');
  const board = id('rsb-patch-board');
  const table = id('rsb-patch-records-table');
  const details = id('rsb-patch-details');
  const nav = id('lawnforge-nav-toggle');
  const settle = () => page.evaluate(() => new Promise(done => {
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done)));
  }));
  const near = (actual, expected, name) => {
    assert.ok(Math.abs(actual - expected) <= 1, `${name}: expected ${expected}, saw ${actual}`);
  };
  const verify = async (width, { empty = false } = {}) => {
    const wide = width > 1200;
    const shellX = wide ? 12 : 0;
    const inset = empty ? 8 : wide ? 10 : 2;
    const x = shellX + inset;
    const y = empty ? 96 : 132 + (wide ? 4 : 0);
    const right = width - x;
    const bottom = height - 12 - inset;
    const shellWidth = wide ? width - 24 : width;
    await page.waitForFunction(async ({ x, right, y, shellX, shellWidth }) => {
      const matches = () => {
        const r = document.querySelector('[data-testid="rsb-patch-board"]')?.getBoundingClientRect();
        const shell = document.querySelector('[data-testid="lawnforge-content"]')?.getBoundingClientRect();
        return r && shell && Math.abs(r.x - x) < 0.5 && Math.abs(r.right - right) < 0.5 && Math.abs(r.y - y) < 0.5
          && Math.abs(shell.x - shellX) < 0.5 && Math.abs(shell.width - shellWidth) < 0.5;
      };
      for (let i = 0; i < 4; i += 1) {
        if (!matches()) return false;
        await new Promise(requestAnimationFrame);
      }
      return matches();
    }, { x, right, y, shellX, shellWidth });
    const outer = await board.boundingBox();
    near(outer.y + outer.height, bottom, `workspace bottom at ${width}`);
    const shell = await id('lawnforge-content').boundingBox();
    near(shell.x, shellX, `shell left at ${width}`);
    near(shell.width, shellWidth, `shell width at ${width}`);
    if (empty) return;
    const [records, pane] = await Promise.all([table.boundingBox(), details.boundingBox()]);
    near(pane.x + pane.width, right, 'right pane aligns with the header');
    near(records.x, x, 'record list leading edge');
    near(records.x + records.width + 12, pane.x, 'gutter between list and details');
    near(records.y + records.height, bottom - 48, 'record viewport bottom');
    assert.ok(pane.width >= 236 && records.width >= 380, 'both tracks remain usable');
    const metrics = await id('rsb-patch-metrics').boundingBox();
    near(metrics.width, outer.width, 'summary spans both tracks');
    near(pane.y, metrics.y + metrics.height + 8, 'summary clears both tracks');
  };
  try {
    await page.goto(base);
    if (await nav.getAttribute('aria-expanded') !== 'true') await nav.click();
    await id('lawnforge-sidebar').getByRole('button', { name: 'RSB Patch', exact: true }).click();
    await board.getByText('创建、检查或应用 RSB 补丁', { exact: true }).waitFor();
    await verify(850, { empty: true });
    await host.evaluate((node, bytes) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(bytes)], 'after.rsbpatch'));
      for (const type of ['dragenter', 'dragover', 'drop']) {
        node.dispatchEvent(new DragEvent(type, { dataTransfer: transfer, bubbles: true, cancelable: true }));
      }
    }, [...await readFile(fixture('after.rsbpatch'))]);
    await id('rsb-patch-status').getByText('已打开 1 个补丁。', { exact: true }).waitFor();
    for (const width of [721, 744, 850, 980, 981, 1023, 1024, 1040, 1200, 1201]) {
      await page.setViewportSize({ width, height });
      await settle();
      if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
      await verify(width);
      const notice = await id('rsb-patch-status').boundingBox();
      near(notice.x, width <= 1200 ? 12 : 32, `notice left at ${width}`);
      near(notice.y + notice.height, height - (width <= 1200 ? 19 : 27), `notice baseline at ${width}`);
      for (const key of ['patch-quick-apply', 'patch-quick-export']) {
        await id(key).click({ trial: true });
      }
    }
    console.log(engine.name(), 'RSBP 721–1201 viewport, 980/981 board split, document actions: OK');
  } finally {
    await page.close();
  }
}

async function check(engine) {
  const browser = await engine.launch({
    headless: true,
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const page = await browser.newPage({
      locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(20_000);
    const workers = [], errors = [];
    page.on('worker', worker => workers.push(worker.url()));
    page.on('pageerror', error => { errors.push(error.message); console.error(error); });
    await page.goto(base);
    const id = name => page.getByTestId(name);
    const button = (name, scope = page) => scope.getByRole('button', { name, exact: true });
    const tab = name => page.getByRole('tab', { name, exact: true });
    const dialog = id('rsb-patch-workflow');
    const table = id('rsb-patch-records-table');
    const recordCell = name => table.locator('[data-testid^="rsb-patch-record-"]:not([data-testid^="rsb-patch-record-status-"])')
      .filter({ has: page.getByText(name, { exact: true }) });
    const record = recordCell('Data_Common');
    const textures = recordCell('Textures_768');
    const recordBadge = async (cell, value) => {
      const name = await cell.getAttribute('data-testid');
      const badge = name.replace('record-', 'record-status-');
      await table.getByTestId(badge).getByText(value, { exact: true }).waitFor();
    };
    const pressRecord = async cell => {
      await cell.waitFor();
      const [body, row] = await Promise.all([table.boundingBox(), cell.boundingBox()]);
      assert.ok(body && row, 'the grid and its rendered record are visible');
      // DataTable has a hit layer above its cells: send an actual press to
      // the record's coordinates through the grid, just as a user does.
      await table.click({ position: { x: row.x - body.x + row.width / 2, y: row.y - body.y + row.height / 2 } });
    };
    const details = id('rsb-patch-details');
    const status = id('rsb-patch-status');
    const search = id('rsb-patch-search').locator('input');

    const route = async name => {
      const toggle = id('lawnforge-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
      await button(name, id('lawnforge-sidebar')).click();
    };
    const pick = async (trigger, file) => {
      const [chooser] = await Promise.all([page.waitForEvent('filechooser'), trigger.click()]);
      await chooser.setFiles(typeof file === 'string' ? fixture(file) : file);
    };
    const download = async (trigger, name) => {
      const pending = page.waitForEvent('download');
      await trigger.click();
      const file = await pending;
      assert.equal(file.suggestedFilename(), name);
      return readFile(await file.path());
    };
    const drop = async (name, bytes) => {
      await id('rsb-patch-workspace').evaluate((el, { name, bytes }) => {
        const files = new DataTransfer();
        files.items.add(new File([new Uint8Array(bytes)], name));
        for (const type of ['dragenter', 'dragover', 'drop']) {
          el.dispatchEvent(new DragEvent(type, { dataTransfer: files, bubbles: true, cancelable: true }));
        }
      }, { name, bytes: [...bytes] });
    };

    await id('lawnforge-sidebar').waitFor();
    await route('RSB Patch');
    await button('创建补丁').click();
    await dialog.waitFor();
    await workflowLayout(page, dialog);
    assert.equal(await slotOutline(dialog.getByTestId('rsb-patch-workflow-before')), 'dashed');
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-create-workflow.png`) });
    }
    await page.keyboard.press('Tab');
    assert.ok(await dialog.getByTestId('rsb-patch-workflow-before').evaluate(node => node.contains(document.activeElement)),
      'Tab moves from Close to the first file slot');
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    await button('创建补丁').click();
    await dialog.waitFor();
    assert.equal(await button('创建补丁', dialog).isDisabled(), true);
    await pick(button('原始归档', dialog), 'before.rsb');
    await dialog.getByText('before.rsb', { exact: true }).waitFor();
    assert.equal(await slotOutline(dialog.getByTestId('rsb-patch-workflow-before')), 'solid');
    await pick(button('目标归档', dialog), 'after.rsb');
    await dialog.getByText('after.rsb', { exact: true }).waitFor();
    await id('patch-input-count').filter({ hasText: /2 \/ 2/ }).waitFor();
    await id('patch-swap-sources').click();
    await id('rsb-patch-workflow-before').getByText('after.rsb', { exact: true }).waitFor();
    await id('rsb-patch-workflow-other').getByText('before.rsb', { exact: true }).waitFor();
    await id('patch-swap-sources').click();
    await button('创建补丁', dialog).click();
    await tab('after.rsbpatch').waitFor();
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(await table.getAttribute('role'), 'grid');
    const deltaHeader = table.getByRole('columnheader', { name: 'Delta', exact: true });
    await deltaHeader.waitFor();
    await recordBadge(record, '已更改');
    await recordBadge(textures, '复用');
    const emptyLayout = await emptyRecordDetail(page, { dark: true });
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-detail-empty.png`) });
    }
    await id('patch-open-largest').click();
    await details.getByText('Before MD5', { exact: true }).waitFor();
    assert.equal(await search.inputValue(), 'Data_Common');
    await id('patch-filter-reused').click();
    await id('rsb-patch-record-header').getByText('0 / 3', { exact: true }).waitFor();
    await search.fill('');
    await id('rsb-patch-record-header').getByText('2 / 3', { exact: true }).waitFor();
    await textures.waitFor();
    await record.waitFor({ state: 'hidden' });
    await id('patch-filter-changed').click();
    await record.waitFor();
    await textures.waitFor({ state: 'hidden' });
    await id('patch-filter-all').click();
    await textures.waitFor();
    await recordSearchStyle(page, { inline: true, dark: true });
    const headerBounds = await deltaHeader.boundingBox();
    const cellBounds = await record.locator('xpath=ancestor::*[@role="cell"][1]').boundingBox();
    assert.equal(Math.round(headerBounds.height), 33, 'record table header height');
    assert.equal(Math.round(cellBounds.height), 43, 'record row hit target');
    const add = id('rsb-patch-open-tab');
    await add.focus();
    await pressRecord(record);
    await details.getByText('Before MD5', { exact: true }).waitFor();
    await id('patch-open-largest').waitFor({ state: 'hidden' });
    await details.getByText(/^[\da-f]{32}$/).waitFor();
    assert.ok(await add.evaluate(node => node.contains(document.activeElement)));
    await tabPastCommands(page);
    assert.ok(await search.evaluate(node => node === document.activeElement),
      'mouse selection keeps the chosen record without taking Tab from add-file');
    await details.getByText('Data_Common', { exact: true }).waitFor();
    await add.focus();
    await table.click({ position: { x: 80, y: 15 } });
    assert.ok(await add.evaluate(node => node.contains(document.activeElement)));
    await tabPastCommands(page);
    assert.ok(await search.evaluate(node => node === document.activeElement),
      'a column-header click does not capture the keyboard from a different control');
    await page.keyboard.press('Tab');
    assert.ok(await table.evaluate(node => node.contains(document.activeElement)), 'Tab enters the native records grid');
    await pressRecord(record);
    await page.keyboard.press('ArrowUp');
    await details.getByText('Textures_768', { exact: true }).waitFor();
    await page.keyboard.press('ArrowDown');
    await details.getByText('Data_Common', { exact: true }).waitFor();
    await page.keyboard.press('Enter');
    await details.getByText('Data_Common', { exact: true }).waitFor();
    assert.ok(await table.evaluate(node => node.contains(document.activeElement)),
      'arrow navigation and Enter stay inside the focused record grid');
    await page.keyboard.press('Shift+Tab');
    assert.ok(await search.evaluate(node => node === document.activeElement),
      'a selected row does not block reverse Tab');
    await details.getByText('Data_Common', { exact: true }).waitFor();
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-loaded.png`) });
    }
    await page.keyboard.press('Tab');
    await page.keyboard.press('Escape');
    assert.deepEqual(await emptyRecordDetail(page, { dark: true }), emptyLayout,
      'clearing the selected row restores the same interactive summary');
    await search.fill('Data');
    await search.evaluate(input => input.setSelectionRange(2, 2));
    await pressRecord(record);
    await details.getByText('Data_Common', { exact: true }).waitFor();
    assert.deepEqual(await search.evaluate(input => [
      document.activeElement === input, input.value, input.selectionStart,
    ]), [true, 'Data', 2], 'pointer selection leaves the search editor and caret untouched');
    await search.fill('not-a-packet');
    await record.waitFor({ state: 'hidden' });
    assert.deepEqual(await emptyRecordDetail(page, { dark: true }), emptyLayout,
      'filtering away the selected row restores the same interactive summary');
    await search.fill('textures');
    await pressRecord(textures);
    await details.getByText('Textures_768', { exact: true }).waitFor();
    await id('patch-open-largest').waitFor({ state: 'hidden' });
    await search.fill('data');
    await textures.waitFor({ state: 'hidden' });
    await record.waitFor();
    await route('SMF Container');
    await route('RSB Patch');
    assert.equal(await search.inputValue(), 'data');

    const stored = await download(id('patch-quick-export'), 'after.rsbpatch');
    assert.deepEqual(stored, await readFile(fixture('after.rsbpatch')));
    const privateSaveError = 'Synthetic write error in /private/test/rsbp-should-not-log/out.rsbpatch';
    await page.evaluate(message => {
      const create = URL.createObjectURL;
      URL.createObjectURL = () => {
        URL.createObjectURL = create;
        throw message;
      };
    }, privateSaveError);
    await id('patch-quick-export').click();
    await status.getByText(privateSaveError).waitFor();
    await id('patch-quick-apply').click();
    await dialog.getByText('after.rsbpatch', { exact: true }).waitFor();
    await pick(button('原始归档', dialog), 'after.rsb');
    await dialog.getByText('after.rsb', { exact: true }).waitFor();
    const originalSheet = await dialog.boundingBox();
    const originalFooter = await id('rsb-patch-workflow-footer').boundingBox();
    await button('应用并导出', dialog).click();
    const feedback = id('rsb-patch-workflow-status');
    await feedback.getByRole('alert').filter({ hasText: /MD5 mismatch/i }).waitFor();
    assert.deepEqual(await dialog.boundingBox(), originalSheet, 'workflow failure does not re-center the dialog');
    assert.deepEqual(await id('rsb-patch-workflow-footer').boundingBox(), originalFooter,
      'workflow failure does not shift the footer');
    const notice = await feedback.boundingBox();
    assert.equal(notice.x, 37);
    assert.equal(notice.y + notice.height, 960 - 37);
    assert.ok(notice.y > originalSheet.y + originalSheet.height, 'desktop feedback is below the form');

    // Resize with the same error still present. The old background notice
    // would lie underneath the dialog at this height; the new tray keeps it
    // visible below the fixed action buttons.
    await page.setViewportSize({ width: 1440, height: 360 });
    await page.waitForFunction(() => {
      const panels = document.querySelectorAll('[data-testid="rsb-patch-workflow"]');
      const notices = document.querySelectorAll('[data-testid="rsb-patch-workflow-status"]');
      // Web can briefly keep the retiring portal during the viewport handoff.
      return panels.length === 1 && notices.length === 1 && panels[0].contains(notices[0])
        && Math.abs(panels[0].getBoundingClientRect().height - 328) <= 1;
    });
    const shortDialog = dialog.filter({ has: feedback });
    const shortFeedback = shortDialog.getByTestId('rsb-patch-workflow-status');
    await shortFeedback.getByRole('alert').filter({ hasText: /MD5 mismatch/i }).first().waitFor();
    const shortSheet = await shortDialog.boundingBox();
    const shortTray = await shortFeedback.boundingBox();
    assert.equal(shortTray.height, 56);
    assert.ok(shortTray.y >= shortSheet.y && shortTray.y + shortTray.height <= shortSheet.y + shortSheet.height,
      'short-window feedback remains inside the visible dialog');
    const scrolling = shortDialog.getByTestId('rsb-patch-workflow-scroll');
    const pinned = await shortDialog.getByTestId('rsb-patch-workflow-footer').boundingBox();
    assert.ok(await scrolling.evaluate(el => el.scrollHeight > el.clientHeight));
    await scrolling.evaluate(el => { el.scrollTop = el.scrollHeight; });
    assert.deepEqual(await shortDialog.getByTestId('rsb-patch-workflow-footer').boundingBox(), pinned);

    const shortSubmit = await button('应用并导出', shortDialog).boundingBox();
    assert.ok(shortSubmit.y >= shortSheet.y && shortSubmit.y + shortSubmit.height <= shortTray.y + 1,
      'the submit action stays visible above the status tray');
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-apply-error-short.png`) });
    }
    await page.setViewportSize({ width: 1440, height: 960 });
    await page.waitForFunction(() => {
      const panels = document.querySelectorAll('[data-testid="rsb-patch-workflow"]');
      const notices = document.querySelectorAll('[data-testid="rsb-patch-workflow-status"]');
      return panels.length === 1 && notices.length === 1 && !panels[0].contains(notices[0])
        && Math.abs(panels[0].getBoundingClientRect().width - 648) <= 1;
    });
    await pick(button('原始归档', dialog), 'before.rsb');
    const after = await download(button('应用并导出', dialog), 'after.rsb');
    assert.deepEqual(after, await readFile(fixture('after.rsb')));
    await dialog.waitFor({ state: 'hidden' });

    await drop('invalid.rsbpatch', Buffer.from('not RSBP'));
    await status.getByRole('alert').waitFor();
    await tab('after.rsbpatch').waitFor();
    await drop('saved.rsbpatch', stored);
    await tab('saved.rsbpatch').waitFor();
    await id('lawnforge-quick-new').click();
    await id('lawnforge-create-patch').click();
    await pick(button('原始归档', dialog), 'before.rsb');
    await pick(button('目标归档', dialog), 'after.rsb');
    await button('Raw', dialog).click();
    await button('创建补丁', dialog).click();
    await dialog.waitFor({ state: 'hidden' });
    await status.getByText(/已创建 after.rsbpatch/).waitFor();
    const raw = await download(id('patch-quick-export'), 'after.rsbpatch');
    assert.deepEqual(raw, await readFile(fixture('raw.rsbpatch')));
    await id('patch-quick-apply').click();
    assert.equal(await button('Raw', dialog).getAttribute('aria-pressed'), 'true');
    await pick(button('原始归档', dialog), 'before.rsb');
    const normalized = await download(button('应用并导出', dialog), 'after.rsb');
    await dialog.waitFor({ state: 'hidden' });

    await page.setViewportSize({ width: 390, height: 844 });
    await details.waitFor({ state: 'hidden' });
    await table.getByRole('columnheader', { name: 'Delta', exact: true }).waitFor({ state: 'hidden' });
    await record.waitFor();
    await id('patch-quick-apply').click();
    await dialog.waitFor();
    await workflowLayout(page, dialog, { stacked: true });
    assert.equal(await slotOutline(dialog.getByTestId('rsb-patch-workflow-other')), 'solid', 'the open patch is styled as a populated slot');
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-apply-workflow-390.png`) });
    }
    await page.setViewportSize({ width: 390, height: 360 });
    await page.waitForFunction(() => document.querySelector('[data-testid="rsb-patch-workflow"]')?.getBoundingClientRect().height <= 329);
    await button('取消', dialog).click();
    await dialog.waitFor({ state: 'hidden' });
    await page.setViewportSize({ width: 390, height: 844 });

    // Raw re-compression is not byte-deterministic across native zlib and Wasm.
    // Reopen the actual download and verify the logical content it rebuilt.
    await route('RSB Archive');
    await pick(id('rsb-open'), {
      name: 'normalized.rsb', buffer: normalized, mimeType: 'application/octet-stream',
    });
    await tab('normalized.rsb').waitFor();
    await id('rsb-show-resources').click();
    await id('rsb-catalog-ready').waitFor();
    await id('rsb-resource-search').locator('input').fill('CONFIG');
    await button('CONFIG').click();
    assert.equal(
      (await download(button('导出所选 (1)'), 'config.txt')).toString(),
      'changed packet contents',
    );
    assert.ok(workers.some(url => /\/rsb-patch-worker\.js/.test(url)), workers);
    await page.setViewportSize({ width: 1440, height: 960 });
    const logs = (await copyConverterLogs(page))
      .split('\n').filter(line => line.includes('[RSBP] '))
      .map(line => line.replace(/^\[\d\d:\d\d:\d\d\] /, ''));
    assert.deepEqual(logs, [
      '[RSBP] [INFO] [CREATE] Created after.rsbpatch',
      '[RSBP] [INFO] [EXPORT] Exported after.rsbpatch',
      '[RSBP] [ERROR] [EXPORT] Could not export patch',
      '[RSBP] [ERROR] [APPLY] Could not rebuild or export archive',
      '[RSBP] [INFO] [APPLY] Rebuilt and exported after.rsb',
      '[RSBP] [ERROR] [OPEN] Could not open patch',
      '[RSBP] [INFO] [OPEN] Opened saved.rsbpatch',
      '[RSBP] [INFO] [CREATE] Created after.rsbpatch',
      '[RSBP] [INFO] [EXPORT] Exported after.rsbpatch',
      '[RSBP] [INFO] [APPLY] Rebuilt and exported after.rsb',
    ], 'copyable logs record completed attempts but no cancelled operation, raw path, or MD5');
    assert.deepEqual(errors, []);
    for (const [width, height, theme] of [[390, 460, 'light'], [390, 844, 'dark'], [650, 844, 'dark']]) {
      await workspaceNotice(browser, engine, width, height, theme);
    }
    await middleWorkspace(browser, engine);
    console.log(engine.name(), 'RSBP Stored byte match and Raw rebuild, MD5, records, mobile dialog, redacted operation logs: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
