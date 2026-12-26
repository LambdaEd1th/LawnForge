// Generate fixtures with:
// RSB_PATCH_FIXTURE_DIR="$PWD/target/rsb-patch-fixtures" cargo test -p rsb-tool --no-default-features write_patch_fixtures_when_requested
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const base = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.RSB_PATCH_FIXTURE_DIR || resolve(__dirname, '../../target/rsb-patch-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const fixture = name => resolve(fixtures, name);

async function workflowLayout(page, dialog, { stacked = false } = {}) {
  const get = part => dialog.getByTestId(`rsb-patch-workflow-${part}`);
  const near = (actual, expected, name, tolerance = 2) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${name}: expected ${expected}px, got ${actual}px`);
  };
  const [card, head, slots, before, other, mode, options, stored, raw, footer, close] = await Promise.all([
    dialog, get('heading'), get('slots'), get('before'), get('other'), get('mode'),
    get('options'), get('stored'), get('raw'), get('footer'), get('close'),
  ].map(locator => locator.boundingBox()));
  const bottom = bounds => bounds.y + bounds.height;
  const right = bounds => bounds.x + bounds.width;
  near(card.width, stacked ? 358 : 610, 'legacy sheet width');
  // Use explicit shared line boxes instead of Chromium/WebKit's different
  // normal font heights (the reference varies by 9px between the engines).
  near(card.height, stacked ? 502 : 406, 'legacy sheet height');
  near(card.x, stacked ? 22 : (page.viewportSize().width - card.width) / 2, 'legacy horizontal placement');
  near(card.y + card.height / 2, page.viewportSize().height / 2, 'sheet vertically centers');
  near(head.x - card.x, 23, 'header includes padding and outline');
  near(head.y - card.y, 23, 'header top inset');
  near(head.height, 72, 'header title rhythm');
  near(close.width, 34, 'close glyph control width');
  near(close.height, 40, 'close glyph control height');
  near(slots.y - bottom(head), 18, 'file slots follow the header');
  near(before.height, 86, 'before slot height');
  near(other.height, 86, 'second slot height');
  if (stacked) {
    near(before.width, 312, 'compact slot fills the panel');
    near(other.x, before.x, 'compact slots share the same column');
    near(other.y - bottom(before), 10, 'compact slots stack');
  } else {
    near(before.width, 277, 'desktop slot width');
    near(other.x - right(before), 10, 'desktop slot column gap');
    near(other.y, before.y, 'desktop slots share a row');
  }
  near(mode.y - bottom(slots), 18, 'mode divider is separated from the slots');
  near(options.y - mode.y, 55, 'mode description rhythm below the divider');
  near(stored.height, 53, 'stored option height');
  near(raw.height, 53, 'raw option height');
  near(raw.x - right(stored), 8, 'mode option horizontal spacing');
  near(footer.y - bottom(mode), 18, 'footer follows mode options');
  near(footer.height, 40, 'legacy M3 footer height');
  await page.waitForFunction(() => {
    const close = document.querySelector('[data-testid="rsb-patch-workflow-close"]');
    return close && close.contains(document.activeElement);
  });
}

async function slotOutline(slot) {
  return slot.evaluate(node => getComputedStyle(node.querySelector(':scope > .nsh-border') || node).borderTopStyle);
}

async function emptyRecordDetail(page, { dark, narrow = false }) {
  const id = name => page.getByTestId(`rsb-patch-${name}`);
  const card = id('details');
  const empty = id('detail-empty');
  const icon = id('detail-empty-icon');
  const title = id('detail-empty-title');
  const description = id('detail-empty-description');
  await title.getByText('选择一个 RSG 记录', { exact: true }).waitFor();
  await description.waitFor();
  assert.equal((await description.innerText()).replace(/\s/g, ''),
    '这里会显示该包是否包含差分、VCDIFF大小与原始MD5。');
  await card.getByText('Before MD5', { exact: true }).waitFor({ state: 'hidden' });
  const [pane, area, mark, heading, copy] = await Promise.all([card, empty, icon, title, description]
    .map(locator => locator.boundingBox()));
  const within = (actual, expected, message) => {
    assert.ok(Math.abs(actual - expected) <= 1, `${message}: expected ${expected}, saw ${actual}`);
  };
  const midX = rect => rect.x + rect.width / 2;
  const bottom = rect => rect.y + rect.height;
  if (narrow) assert.equal(pane.width, 220);
  within(area.x - pane.x, 19, 'empty pane content inset');
  within(area.y - pane.y, 19, 'empty pane vertical inset');
  within(bottom(pane) - bottom(area), 19, 'empty pane uses the full available height');
  assert.deepEqual([mark.width, mark.height], [28, 28]);
  for (const rect of [mark, heading, copy]) within(midX(rect), midX(pane), 'empty pane contents center horizontally');
  within((mark.y + bottom(copy)) / 2, pane.y + pane.height / 2, 'entire hint centers vertically');
  within(heading.y - bottom(mark), 12, 'space between bare icon and title');
  within(copy.y - bottom(heading), 8, 'space before help text');
  within(copy.width, Math.min(210, area.width), 'help text wraps to the legacy max width');
  const visual = await card.evaluate(node => {
    const s = getComputedStyle(node);
    return [s.borderRadius, s.backgroundColor.match(/[\d.]+/g).map(Number)];
  });
  assert.equal(visual[0], '16px');
  assert.deepEqual(visual[1].slice(0, 3), dark ? [31, 32, 35] : [255, 255, 255]);
  assert.ok(Math.abs(visual[1][3] - 0.54) <= 0.01, 'detail card uses the legacy translucent fill');
  return [mark.y - pane.y, copy.height];
}

async function recordSearchStyle(page, { inline, dark }) {
  const shell = page.getByTestId('rsb-patch-search-box');
  const control = page.getByTestId('rsb-patch-search');
  const edit = control.getByRole('textbox', { name: '搜索 RSG…', exact: true });
  const table = page.getByTestId('rsb-patch-records-table');
  const outlineColor = dark ? 'rgb(51, 204, 187)' : 'rgb(0, 126, 114)';
  const boxes = await Promise.all([shell, control, edit].map(locator => locator.boundingBox()));
  const [outer, field, content] = boxes;
  assert.equal(await shell.getAttribute('role'), 'group');
  assert.notEqual(await shell.getAttribute('tabindex'), '0', 'the icon shell is not a separate Tab stop');
  assert.equal(outer.height, inline ? 32 : 42);
  assert.equal(field.height, 40, 'the visible native input has the same height in both layouts');
  assert.equal(field.y - outer.y, inline ? -4 : 1);
  assert.equal(Math.round(field.x - outer.x), 33);
  assert.equal(Math.round(outer.x + outer.width - field.x - field.width), 11);
  // NSH places the browser's inner editable region inside the native
  // field's 1px border and 10px horizontal content padding.
  assert.equal(content.height, 38);
  assert.equal(Math.round(content.x - field.x), 11);
  assert.equal(Math.round(field.x + field.width - content.x - content.width), 11);
  const readPaint = () => control.evaluate(node => {
    const surface = getComputedStyle(node);
    const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
    return [surface.backgroundColor, surface.borderRadius, border.borderTopWidth,
      border.borderTopStyle, border.borderTopColor, surface.outlineStyle];
  });
  const idle = [dark ? 'rgb(21, 22, 24)' : 'rgb(255, 255, 255)', '12px',
    '1px', 'solid', 'rgb(138, 142, 148)', 'none'];
  assert.deepEqual(await readPaint(), idle, 'idle search paint');
  await edit.hover();
  assert.deepEqual(await readPaint(), idle, 'legacy hover does not recolor the field');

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
  const tools = page.getByTestId('tool-drawer-handle');
  assert.ok(await tools.evaluate(node => node.contains(document.activeElement)),
    'Tab leaves the record grid for the next workspace control');
  await page.keyboard.press('Shift+Tab');
  assert.ok(await table.evaluate(node => node.contains(document.activeElement)),
    'Shift+Tab re-enters the record grid from the next control');
  await page.keyboard.press('Shift+Tab');
  await waitForEditFocus();
  await page.waitForFunction(color => {
    const surface = getComputedStyle(document.querySelector('[data-testid="rsb-patch-search"]'));
    return surface.outlineStyle === 'solid' && surface.outlineWidth === '2px'
      && surface.outlineOffset === '1px' && surface.outlineColor === color;
  }, outlineColor);
  assert.deepEqual(await readPaint(), [...idle.slice(0, -1), 'solid'], 'focus preserves the gray inner border');
  return edit;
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
    const noticeEdges = [17, width - 34, height - 24];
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
    assert.deepEqual(edges(empty), phoneShell, 'empty board has the legacy compact gutters');
    assert.equal(empty.y, 82);
    await capture('empty');
    await drop('invalid.rsbpatch', Buffer.from('invalid-fixture'));
    await getError().waitFor();
    assert.deepEqual(await board.boundingBox(), empty);
    assert.deepEqual(edges(await status.boundingBox()), noticeEdges);

    await drop('after.rsbpatch', await readFile(fixture('after.rsbpatch')));
    await status.getByText('已打开 1 个补丁。', { exact: true }).waitFor();
    await id('details').waitFor({ state: 'hidden' });
    const loaded = await board.boundingBox();
    assert.deepEqual(edges(loaded), phoneShell, 'loaded board has the same compact gutters');
    assert.equal(loaded.y, 126, 'tab row and gap match the legacy card origin');
    if (width <= 520) {
      const heights = await id('rsb-patch-summary-card').evaluateAll(nodes => nodes.map(node => node.offsetHeight));
      assert.deepEqual(heights, [65, 65, 66, 66], 'summary rows keep the legacy label and value line heights');
    }
    const opened = await table.boundingBox();
    assert.deepEqual(edges(opened), [14, width - 28, height - 21]);
    assert.ok(opened.height >= height - 410, `compact table is only ${opened.height}px high at H${height}`);
    assert.equal((await header.boundingBox()).height, width <= 520 ? 101 : 53, 'record header keeps its legacy rhythm');
    const success = await status.boundingBox();
    assert.deepEqual(edges(success), noticeEdges);
    assert.equal(success.height, 30);
    await capture('loaded');
    const search = await recordSearchStyle(page, { inline: width > 520, dark: colorScheme === 'dark' });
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
      await page.mouse.click(opened.x + 80, opened.y + 36);
      assert.ok(await add.evaluate(node => node.contains(document.activeElement)),
        'pointer selection does not steal focus from the add-file button');
      await page.keyboard.press('Tab');
      assert.ok(await search.evaluate(node => document.activeElement === node),
        'a pointer-selected record does not consume Tab on an unrelated control');
    }
    await page.keyboard.press('Tab');
    await page.waitForFunction(() => getComputedStyle(document.querySelector('[data-testid="rsb-patch-search"]')).outlineStyle === 'none');

    await host.getByRole('tab', { name: 'after.rsbpatch', exact: true }).click();
    await status.waitFor({ state: 'hidden' });
    assert.deepEqual(await table.boundingBox(), opened, 'clearing the notice does not move or resize the table');
    await drop('invalid.rsbpatch', Buffer.from('invalid-fixture'));
    await getError().waitFor();
    assert.deepEqual(await table.boundingBox(), opened, 'an error does not reduce the record viewport');
    const failed = await status.boundingBox();
    assert.deepEqual(edges(failed), noticeEdges);
    assert.ok(failed.height >= 30, 'the multiline error remains readable');

    if (height === 460) {
      // On a short screen the notice overlaps a visible record. The pointer
      // must still reach that record, not the transparent notice above it.
      const point = { x: opened.x + 80, y: Math.min(opened.y + opened.height, failed.y + failed.height) - 3 };
      assert.ok(point.y >= failed.y);
      assert.ok(await table.evaluate((node, { x, y }) => node.contains(document.elementFromPoint(x, y)), point),
        'the error is visually present but does not catch record pointer input');
      await page.mouse.click(point.x, point.y);
    }
    await capture('error');
    if (width === 650) {
      await search.fill('no-such-record');
      await header.getByText('0 / 3', { exact: true }).waitFor();
      await page.setViewportSize({ width: 720, height });
      await page.waitForFunction(() => document.querySelector('[data-testid="rsb-patch-board"]')?.getBoundingClientRect().width === 716);
      await id('details').waitFor({ state: 'hidden' });
      await page.setViewportSize({ width: 721, height });
      await emptyRecordDetail(page, { dark: colorScheme === 'dark', narrow: true });
      await page.setViewportSize({ width: 720, height });
      await id('details').waitFor({ state: 'hidden' });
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
  const handle = id('tool-drawer-handle');
  const settle = () => page.evaluate(() => new Promise(done => {
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done)));
  }));
  const near = (actual, expected, name) => {
    assert.ok(Math.abs(actual - expected) <= 1, `${name}: expected ${expected}, saw ${actual}`);
  };
  const verify = async (width, { empty = false, docked = false } = {}) => {
    const wide = width > 1200;
    const x = docked ? 346 : wide ? 22 : 2;
    const y = (empty ? 88 : 132) + (wide ? 4 : 0);
    const right = width - (wide ? 22 : 2);
    const bottom = height - (wide ? 22 : 14);
    const shellX = wide ? 12 : 0;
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
    // Each inner board edge is 10px padding + the 1px frame border.
    const expectedPane = width <= 980 ? 220 : Math.max(230, (outer.width - 32) * (0.3 / 1.3));
    near(pane.width, expectedPane, `detail split at ${width}`);
    near(pane.x + pane.width, right - 11, `detail right edge at ${width}`);
    near(records.x, x + 12, `first column leading edge at ${width}`);
    near(records.y + records.height, bottom - 12, `record viewport bottom at ${width}`);
    const metrics = id('rsb-patch-metrics');
    const [first, third] = await Promise.all(['补丁大小', 'RSG 记录'].map(name =>
      metrics.getByText(name, { exact: true }).boundingBox()));
    near(third.y - first.y, width <= 980 ? 78 : 0, `metric rows at ${width}`);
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
      near(notice.x, width <= 1200 ? 17 : 37, `notice left at ${width}`);
      near(notice.y + notice.height, height - (width <= 1200 ? 29 : 37), `notice baseline at ${width}`);
      if ([1023, 1024, 1200].includes(width)) {
        await handle.click();
        await id('tool-drawer-panel').waitFor();
        await verify(width, { docked: width >= 1024 });
        await id('tool-drawer-close').click();
        await id('tool-drawer-panel').waitFor({ state: 'hidden' });
        await verify(width);
      }
    }
    console.log(engine.name(), 'RSBP 721–1201 viewport, 980/981 board split, 1023/1024 drawer: OK');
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
    const workspace = id('rsb-patch-workspace');
    const handle = workspace.getByTestId('tool-drawer-handle');
    const panel = id('tool-drawer-panel').filter({ visible: true });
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
    const drawer = async name => {
      if (await handle.getAttribute('aria-expanded') !== 'true') await handle.click();
      await button(name, panel).click();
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
    await pick(button('Before archive', dialog), 'before.rsb');
    await dialog.getByText('before.rsb', { exact: true }).waitFor();
    assert.equal(await slotOutline(dialog.getByTestId('rsb-patch-workflow-before')), 'solid');
    await pick(button('After archive', dialog), 'after.rsb');
    await dialog.getByText('after.rsb', { exact: true }).waitFor();
    await button('创建补丁', dialog).click();
    await tab('after.rsbpatch').waitFor();
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(await table.getAttribute('role'), 'grid');
    const deltaHeader = table.getByRole('columnheader', { name: 'Delta', exact: true });
    await deltaHeader.waitFor();
    await recordBadge(record, 'Changed');
    await recordBadge(textures, 'Reused');
    const emptyLayout = await emptyRecordDetail(page, { dark: true });
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-detail-empty.png`) });
    }
    await recordSearchStyle(page, { inline: true, dark: true });
    const headerBounds = await deltaHeader.boundingBox();
    const cellBounds = await record.locator('xpath=ancestor::*[@role="cell"][1]').boundingBox();
    assert.equal(Math.round(headerBounds.height), 31, 'records title row keeps its original height');
    assert.equal(Math.round(cellBounds.height), 37, 'records body row keeps its original height');
    const add = id('rsb-patch-open-tab');
    await add.focus();
    await pressRecord(record);
    await details.getByText('Before MD5', { exact: true }).waitFor();
    await id('detail-empty').waitFor({ state: 'hidden' });
    await details.getByText(/^[\da-f]{32}$/).waitFor();
    assert.ok(await add.evaluate(node => node.contains(document.activeElement)));
    await page.keyboard.press('Tab');
    assert.ok(await search.evaluate(node => node === document.activeElement),
      'mouse selection keeps the chosen record without taking Tab from add-file');
    await details.getByText('Data_Common', { exact: true }).waitFor();
    await add.focus();
    await table.click({ position: { x: 80, y: 15 } });
    assert.ok(await add.evaluate(node => node.contains(document.activeElement)));
    await page.keyboard.press('Tab');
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
      'clearing the selected row restores the same centered hint');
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
      'filtering away the selected row restores the same centered hint');
    await search.fill('textures');
    await pressRecord(textures);
    await details.getByText('Textures_768', { exact: true }).waitFor();
    await id('detail-empty').waitFor({ state: 'hidden' });
    await search.fill('data');
    await textures.waitFor({ state: 'hidden' });
    await record.waitFor();
    await route('SMF Container');
    await route('RSB Patch');
    assert.equal(await search.inputValue(), 'data');

    await handle.click();
    const stored = await download(button('导出补丁', panel), 'after.rsbpatch');
    assert.deepEqual(stored, await readFile(fixture('after.rsbpatch')));
    const privateSaveError = 'Synthetic write error in /private/test/rsbp-should-not-log/out.rsbpatch';
    await page.evaluate(message => {
      const create = URL.createObjectURL;
      URL.createObjectURL = () => {
        URL.createObjectURL = create;
        throw message;
      };
    }, privateSaveError);
    await button('导出补丁', panel).click();
    await status.getByText(privateSaveError).waitFor();
    await drawer('应用补丁');
    await dialog.getByText('after.rsbpatch', { exact: true }).waitFor();
    await pick(button('Before archive', dialog), 'after.rsb');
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
    // visible without covering the independently scrolling actions.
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
    await button('应用并导出', shortDialog).scrollIntoViewIfNeeded();
    const shortSubmit = await button('应用并导出', shortDialog).boundingBox();
    assert.ok(shortSubmit.y >= shortSheet.y && shortSubmit.y + shortSubmit.height <= shortTray.y + 1,
      'the submit action remains scroll-reachable above the fixed status tray');
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-apply-error-short.png`) });
    }
    await page.setViewportSize({ width: 1440, height: 960 });
    await page.waitForFunction(() => {
      const panels = document.querySelectorAll('[data-testid="rsb-patch-workflow"]');
      const notices = document.querySelectorAll('[data-testid="rsb-patch-workflow-status"]');
      return panels.length === 1 && notices.length === 1 && !panels[0].contains(notices[0])
        && Math.abs(panels[0].getBoundingClientRect().width - 610) <= 1;
    });
    await pick(button('Before archive', dialog), 'before.rsb');
    const after = await download(button('应用并导出', dialog), 'after.rsb');
    assert.deepEqual(after, await readFile(fixture('after.rsb')));
    await dialog.waitFor({ state: 'hidden' });

    await drop('invalid.rsbpatch', Buffer.from('not RSBP'));
    await status.getByRole('alert').waitFor();
    await tab('after.rsbpatch').waitFor();
    await drop('saved.rsbpatch', stored);
    await tab('saved.rsbpatch').waitFor();
    await drawer('创建补丁');
    await pick(button('Before archive', dialog), 'before.rsb');
    await pick(button('After archive', dialog), 'after.rsb');
    await button('Raw', dialog).click();
    await button('创建补丁', dialog).click();
    await dialog.waitFor({ state: 'hidden' });
    await status.getByText(/已创建 after.rsbpatch/).waitFor();
    await handle.click();
    const raw = await download(button('导出补丁', panel), 'after.rsbpatch');
    assert.deepEqual(raw, await readFile(fixture('raw.rsbpatch')));
    await drawer('应用补丁');
    assert.equal(await button('Raw', dialog).getAttribute('aria-selected'), 'true');
    await pick(button('Before archive', dialog), 'before.rsb');
    const normalized = await download(button('应用并导出', dialog), 'after.rsb');
    await dialog.waitFor({ state: 'hidden' });

    await page.setViewportSize({ width: 390, height: 844 });
    await details.waitFor({ state: 'hidden' });
    await table.getByRole('columnheader', { name: 'Delta', exact: true }).waitFor({ state: 'hidden' });
    await record.waitFor();
    await drawer('应用补丁');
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
