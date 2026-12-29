const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.NSH_NEWTON_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-newton-fixtures');
const snapshots = process.env.NSH_SCREENSHOT_DIR;
const sample = {
  slot_count: 2,
  groups: [
    { type: 'composite', id: 'PLAYERS', subgroups: [{ id: 'PLAYERS_COMMON' }] },
    { type: 'simple', id: 'PLAYERS_COMMON', parent: 'PLAYERS', resources: [
      { type: 'Image', slot: 0, id: 'IMAGE_ATLAS', path: 'images/atlas.ptx', width: 128, height: 128, atlas: true },
      { type: 'Image', slot: 1, id: 'IMAGE_SPROUT', path: 'images/sprout', parent: 'IMAGE_ATLAS',
        ax: 6, ay: 12, aw: 32, ah: 20, x: -2, y: 3, cols: 1, rows: 1 },
    ] },
  ],
};

function controls(page, engine) {
  const id = name => page.getByTestId(name);
  const app = id('newton-workspace');
  const button = (scope, name) => scope.getByRole('button', { name, exact: true });
  const tab = name => app.getByRole('tab', { name, exact: true });
  const inspector = app.getByTestId('newton-inspector');
  const field = name => inspector.getByRole('textbox', { name, exact: true });
  const group = name => id('newton-group-row').and(button(app, name));
  const record = name => id('newton-record-row').and(button(app, name));
  const dirty = value => id('newton-dirty').filter({ hasText: value }).waitFor();
  const status = message => id('newton-status').filter({ hasText: message }).waitFor();
  const capture = name => snapshots && page.screenshot({ path: resolve(snapshots, `${engine}-${name}.png`) });
  const route = async name => {
    const sidebar = id('lawnforge-sidebar');
    const toggle = id('lawnforge-nav-toggle');
    if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
    await button(sidebar, name).click();
  };
  const picker = async (trigger, name, buffer) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles({ name, buffer, mimeType: 'application/octet-stream' });
  };
  const open = async (name, bytes) => {
    const first = id('newton-open');
    await picker(await first.isVisible() ? first : id('newton-open-tab'), name, bytes);
    await tab(name).waitFor();
  };
  const validate = async (expected) => {
    await id('newton-quick-check').click();
    await status(expected);
  };
  const chooseExport = async format => {
    await id('newton-quick-export').click();
    const formatItem = id('newton-export-menu').getByRole('menuitem', { name: format, exact: true });
    await formatItem.scrollIntoViewIfNeeded();
    return formatItem;
  };
  const save = async (format, expectedName) => {
    const item = await chooseExport(format);
    const pending = page.waitForEvent('download');
    await item.click();
    const exportFile = await pending;
    assert.equal(exportFile.suggestedFilename(), expectedName);
    return readFile(await exportFile.path());
  };
  const rejectedSave = async message => {
    await (await chooseExport('NEWTON')).click();
    await status(message);
  };
  return { id, app, button, tab, inspector, field, group, record, dirty, status, capture,
    route, picker, open, validate, save, rejectedSave };
}

async function unsavedDialog(page, h, size) {
  const name = 'RESOURCES.NEWTON';
  const closeName = `关闭 ${name}`;
  const close = h.button(h.app, closeName);
  const dialog = h.id('newton-discard');
  const scrim = h.id('newton-discard-scrim');
  const cancel = h.button(dialog, '取消');
  const discard = h.button(dialog, '放弃修改');
  const focused = label => page.waitForFunction(expected =>
    document.activeElement?.getAttribute('aria-label') === expected, label);
  const read = locator => locator.evaluate(node => {
    const { x, y, width, height, right } = node.getBoundingClientRect();
    const { borderRadius, backgroundColor, color, fontSize, fontWeight } = getComputedStyle(node);
    return { x, y, width, height, right, borderRadius, backgroundColor, color, fontSize, fontWeight };
  });

  // Real keyboard activation provides the element a modal dismissal must restore.
  await close.focus();
  await page.keyboard.press('Enter');
  await page.getByRole('dialog', { name: '关闭已修改的清单？' }).waitFor();
  await focused('取消');
  const box = await read(dialog);
  const viewport = page.viewportSize();
  assert.equal(box.width, Math.min(360, viewport.width - 40));
  assert.ok(Math.abs(box.x * 2 + box.width - viewport.width) <= 1, JSON.stringify(box));
  assert.ok(Math.abs(box.y * 2 + box.height - viewport.height) <= 1, JSON.stringify(box));
  assert.ok(box.height >= 209 && box.height <= 215, JSON.stringify(box));
  assert.equal(box.borderRadius, '28px');
  const dark = await page.evaluate(() => matchMedia('(prefers-color-scheme: dark)').matches);
  assert.equal(box.backgroundColor, dark ? 'rgb(26, 27, 29)' : 'rgb(255, 255, 255)');

  const warning = await read(h.id('newton-discard-warning'));
  assert.equal(warning.width, 44);
  assert.equal(warning.height, 44);
  assert.equal(warning.borderRadius, '15px');
  assert.equal(warning.y - box.y, 23);
  assert.ok(Math.abs(warning.x * 2 + warning.width - viewport.width) <= 1);
  const title = dialog.getByText('关闭已修改的清单？', { exact: true });
  assert.equal((await read(title)).fontSize, '20px');
  assert.equal((await read(title)).fontWeight, '600');
  // Wait for the shared button's entrance transition before measuring paint.
  await page.waitForFunction(() => {
    const action = document.querySelector('[data-testid="newton-discard"] [aria-label="放弃修改"]');
    return action && getComputedStyle(action).backgroundColor.startsWith('rgb(');
  });
  const neutral = await read(cancel);
  const destructive = await read(discard);
  assert.equal(neutral.height, 40);
  assert.equal(destructive.height, 40);
  assert.equal(destructive.x - neutral.right, 8);
  assert.equal(destructive.backgroundColor, dark ? 'rgb(255, 137, 125)' : 'rgb(186, 26, 26)');
  const shade = await read(scrim);
  const topbar = await read(h.id('lawnforge-topbar'));
  assert.equal(shade.y, topbar.y + topbar.height, 'scrim begins below the toolbar');
  assert.match(shade.backgroundColor, /^rgba\(0, 0, 0, 0\.32\d?\)$/);
  assert.equal(await scrim.evaluate(node => getComputedStyle(node).backdropFilter), 'none');
  assert.equal(await h.id('lawnforge-shell').getAttribute('inert'), '', 'toolbar only stays visible');
  await h.capture(`newton-discard-${size}`);

  await page.keyboard.press('Tab');
  await focused('放弃修改');
  await page.keyboard.press('Shift+Tab');
  await focused('取消');
  await page.keyboard.press('Escape');
  await dialog.waitFor({ state: 'hidden' });
  await focused(closeName);
  await h.dirty('已修改');

  const toggle = h.id('lawnforge-nav-toggle');
  const navWasOpen = await toggle.getAttribute('aria-expanded');
  const nav = await read(toggle);
  await close.click();
  await dialog.waitFor();
  await page.mouse.click(nav.x + nav.width / 2, nav.y + nav.height / 2);
  await dialog.waitFor({ state: 'hidden' });
  assert.equal(await toggle.getAttribute('aria-expanded'), navWasOpen, 'backdrop consumes the input');
  await h.tab(name).waitFor();
  await close.click();
  await discard.click();
  await h.tab(name).waitFor({ state: 'hidden' });
  await h.id('newton-open').waitFor();
}

async function blank(page, h) {
  await h.route('NEWTON Manifest');
  await h.id('newton-new').click();
  await h.tab('RESOURCES.NEWTON').waitFor();
  await h.dirty('已修改');
  await emptyBoard(h);
  await h.button(h.id('newton-groups'), '简单组').click();
  await h.group('NEW_GROUP').waitFor();
  await h.id('newton-add-record').click();
  await h.record('NEW_RESOURCE_1').waitFor();
  assert.equal(await h.field('槽位总数').inputValue(), '1');
  assert.equal(await h.field('Slot').inputValue(), '0');
  await h.button(h.inspector, '删除资源').click();
  await h.record('NEW_RESOURCE_1').waitFor({ state: 'hidden' });
  await h.button(h.inspector, '删除资源组').click();
  await h.group('NEW_GROUP').waitFor({ state: 'hidden' });
  await unsavedDialog(page, h, 'wide');
}

async function emptyBoard(h) {
  const records = h.id('newton-records');
  const icon = h.id('newton-no-group-icon');
  await icon.waitFor();
  const pane = await records.boundingBox();
  const warning = await icon.boundingBox();
  assert.equal(warning.width, 38);
  assert.equal(warning.height, 38);
  assert.ok(warning.y > pane.y + pane.height * .2 && warning.y < pane.y + pane.height * .5, 'empty prompt is centered in the records pane');
  assert.ok(Math.abs(warning.x * 2 + warning.width - (pane.x * 2 + pane.width)) <= 2);
  await records.getByText('还没有资源组', { exact: true }).waitFor();
}

async function selectedBoard(h) {
  const groups = h.id('newton-groups');
  const group = await groups.getByTestId('newton-group-row').first().boundingBox();
  const groupSearch = await groups.getByTestId('newton-group-search').boundingBox();
  const pagination = await groups.getByTestId('newton-group-pagination').boundingBox();
  assert.equal(group.height, 56);
  assert.equal(groupSearch.height, 40);
  assert.equal(pagination.height, 42);
  const buttons = await groups.getByTestId('newton-add-group').all();
  assert.equal(buttons.length, 2);
  for (const add of buttons) {
    assert.equal((await add.boundingBox()).height, 40);
  }
  const heading = await h.id('newton-record-heading').boundingBox();
  const toolbar = await h.id('newton-record-toolbar').boundingBox();
  const add = await h.id('newton-add-record').boundingBox();
  const search = await h.id('newton-record-search').boundingBox();
  const row = await h.record('IMAGE_SPROUT').boundingBox();
  const footer = await h.id('newton-record-footer').boundingBox();
  assert.equal(heading.height, 56);
  assert.equal(toolbar.height, 50);
  assert.equal(add.height, 40);
  assert.equal(search.height, 40);
  assert.ok(Math.abs(add.y - search.y) <= 1, 'search and add share a row on every screen');
  assert.equal(row.height, 60);
  assert.equal(footer.height, 54);
  await h.record('IMAGE_SPROUT').getByText('Slot 1', { exact: true }).waitFor();
}

async function compactBoard(page, h, hasNotice = false) {
  const pan = h.id('newton-board-scroll');
  await h.id('newton-view-groups').and(page.locator('[aria-pressed=true]')).waitFor();
  await h.id('newton-groups').waitFor();
  assert.ok(!await h.id('newton-records').isVisible(), 'a phone starts with one full-width pane');
  assert.equal(await pan.evaluate(el => el.scrollWidth - el.clientWidth), 0, 'the focused group list needs no horizontal pan');
  const add = await h.id('newton-add-group').last().boundingBox();
  const bottom = hasNotice ? (await h.id('newton-status-card').boundingBox()).y : page.viewportSize().height;
  assert.ok(add.y + add.height <= bottom, 'the operation status leaves both group actions visible');
  await h.id('newton-view-all').click();
  await h.id('newton-records').waitFor();
  await h.inspector.waitFor();
  const { visible, content } = await pan.evaluate(node => ({ visible: node.clientWidth, content: node.scrollWidth }));
  assert.ok(visible >= page.viewportSize().width - 32 && visible === content, 'all panels fit the phone without panning');
  const groups = await h.id('newton-groups').boundingBox();
  const records = await h.id('newton-records').boundingBox();
  const inspector = await h.inspector.boundingBox();
  assert.equal(groups.width, visible);
  assert.equal(records.width, visible);
  assert.equal(inspector.width, visible);
  assert.equal(records.y - (groups.y + groups.height), 9);
  assert.equal(inspector.y - (records.y + records.height), 9);
  assert.ok(inspector.height >= 380 && groups.height >= 380);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
}

async function commandAppearance(h) {
  const strip = h.app.getByTestId('document-tab-strip');
  for (const key of ['newton-open-tab', 'newton-quick-check', 'newton-quick-export']) {
    const action = strip.getByTestId(key);
    assert.equal(await h.id(key).count(), 1, key);
    await action.click({ trial: true });
  }
  const [check, save] = await Promise.all(['newton-quick-check', 'newton-quick-export']
    .map(key => strip.getByTestId(key).boundingBox()));
  assert.equal(check.y, save.y);
  assert.equal(save.x - check.x - check.width, 2, 'the document actions form a connected group');
}

async function exportAppearance(page, h, size) {
  const options = h.id('newton-export-menu');
  await options.waitFor();
  const frame = await options.evaluate(node => {
    const outer = node.closest('[role="menu"]');
    const bounds = outer.getBoundingClientRect();
    return { x: bounds.x, y: bounds.y, w: bounds.width, h: bounds.height, r: getComputedStyle(outer).borderRadius };
  });
  assert.equal(frame.w, 276);
  assert.equal(frame.h, 268);
  assert.equal(frame.r, '22px');
  assert.ok(frame.x >= 11 && frame.x + frame.w <= page.viewportSize().width - 11, 'safe-area clamp keeps the menu intact');
  const trigger = await h.id('newton-quick-export').boundingBox();
  assert.ok(Math.abs(frame.y - trigger.y - trigger.height - 8) <= 1);
  const items = options.getByRole('menuitem');
  const marks = options.getByTestId('newton-export-format-mark');
  assert.equal(await items.count(), 4);
  for (let i = 0; i < 4; i++) {
    const item = await items.nth(i).boundingBox();
    const mark = await marks.nth(i).boundingBox();
    assert.equal(item.width, 260);
    assert.equal(item.height, 52);
    assert.equal(item.y - frame.y, 46 + i * 54);
    assert.equal(mark.width, 34);
    assert.equal(mark.height, 34);
    assert.equal(mark.x - item.x, 10);
  }
  await h.capture(`newton-export-${size}`);
}

async function inspectorAppearance(h, scheme) {
  const { cardHeight, ...style } = await h.field('槽位总数').evaluate(input => {
    const frame = input.closest('[data-testid="newton-inspector-input"]');
    const card = frame.closest('[data-testid="newton-inspector-section"]');
    const frameStyle = getComputedStyle(frame);
    const cardStyle = getComputedStyle(card);
    const inputStyle = getComputedStyle(input);
    const bounds = frame.getBoundingClientRect();
    const cardBounds = card.getBoundingClientRect();
    const border = frame.querySelector(':scope > .nsh-border') || frame;
    return {
      fieldHeight: bounds.height,
      fieldRadius: frameStyle.borderRadius,
      fieldFill: frameStyle.backgroundColor,
      fieldStroke: getComputedStyle(border).borderTopColor,
      fieldFont: inputStyle.fontSize,
      textInset: input.getBoundingClientRect().left - bounds.left,
      cardHeight: cardBounds.height,
      cardRadius: cardStyle.borderRadius,
      cardFill: cardStyle.backgroundColor,
      cardInset: bounds.left - cardBounds.left,
    };
  });
  const light = scheme === 'light';
  assert.deepEqual(style, {
    fieldHeight: 40, fieldRadius: '12px', fieldFill: light ? 'rgb(239, 240, 241)' : 'rgb(31, 32, 35)',
    fieldStroke: light ? 'rgb(221, 223, 226)' : 'rgb(48, 50, 53)', fieldFont: '13px', textInset: 10,
    cardRadius: '16px', cardFill: light ? 'rgb(255, 255, 255)' : 'rgb(26, 27, 29)', cardInset: 12,
  }, 'NEWTON uses shared filled property fields on the inspector surface');
  assert.ok(cardHeight >= 125 && cardHeight < 170, `manifest card height was ${cardHeight}`);

  const type = await h.inspector.getByRole('combobox', { name: '类型', exact: true }).boundingBox();
  assert.ok(type?.height === 32 && type.width > 0, 'the resource type remains a compact native Select');
}

async function validationAppearance(h, scheme, failed) {
  const section = h.id('newton-validation');
  const dot = await h.id('newton-validation-dot').evaluate(node => {
    const { width, height } = node.getBoundingClientRect();
    return { width, height, fill: getComputedStyle(node).backgroundColor };
  });
  const danger = scheme === 'light' ? 'rgb(186, 26, 26)' : 'rgb(255, 137, 125)';
  assert.deepEqual(dot, { width: 8, height: 8, fill: failed ? danger : 'rgb(51, 204, 187)' });
  const box = await section.boundingBox();
  const issues = h.id('newton-validation-issue');
  let expectedHeight = 61; // Summary, padding and border.
  if (failed) {
    const rows = await issues.evaluateAll(nodes => nodes.map(node => {
      const { y, height } = node.getBoundingClientRect();
      const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
      return { y, height, edge: border.borderLeftWidth, color: border.borderLeftColor };
    }));
    assert.equal(rows.length, 2);
    assert.equal(rows[1].y - rows[0].y, rows[0].height + 6);
    // The slot_count message wraps on macOS but fits one line on Linux.
    // Keep the 9px summary gap and 6px row gap independent of wrapping.
    expectedHeight += 9 + rows[0].height + 6 + rows[1].height;
    for (const row of rows) {
      assert.ok([44, 58].includes(row.height), 'two or three 14px lines and vertical padding');
      assert.equal(row.edge, '2px');
      assert.equal(row.color, danger);
    }
  } else {
    assert.equal(await issues.count(), 0);
  }
  assert.ok(Math.abs(box.height - expectedHeight) <= 1,
    `validation card height ${box.height}, expected ${expectedHeight}`);
}

async function narrowInspector(page, h) {
  const resource = JSON.parse(JSON.stringify(sample));
  const longPath = `images/collections/${'mobile-animation-variant/'.repeat(5)}sprout`;
  resource.groups[1].resources[1].path = longPath;
  await h.open('long-image.json', Buffer.from(JSON.stringify(resource)));
  await h.id('newton-view-groups').click();
  const query = h.id('newton-group-search').locator('input');
  await query.fill('PLAYERS');
  const original = await query.elementHandle();
  await h.group('PLAYERS_COMMON').click();
  await h.id('newton-view-records').and(page.locator('[aria-pressed=true]')).waitFor();
  assert.ok(!await h.id('newton-groups').isVisible(), 'choosing a group shows only its records');
  await h.record('IMAGE_SPROUT').click();
  await h.id('newton-view-properties').and(page.locator('[aria-pressed=true]')).waitFor();
  assert.ok(!await h.id('newton-records').isVisible(), 'choosing a record opens its properties');
  const path = h.field('路径');
  await path.scrollIntoViewIfNeeded();
  await path.focus();
  await path.evaluate(node => node.setSelectionRange(node.value.length, node.value.length));
  await page.keyboard.insertText('-edited');
  assert.equal(await path.inputValue(), `${longPath}-edited`);
  assert.ok(await path.evaluate(node => document.activeElement === node && node.selectionStart === node.value.length));
  const rows = h.field('Rows');
  await rows.scrollIntoViewIfNeeded();
  assert.equal(await rows.inputValue(), '1');
  assert.ok(await h.id('newton-inspector-scroll').evaluate(node => node.scrollTop > 0));
  await h.field('Slot').fill('0');
  await h.id('newton-quick-check').click();
  await h.id('newton-validation-issue').first().waitFor();
  await h.id('newton-validation').scrollIntoViewIfNeeded();
  await validationAppearance(h, 'light', true);
  await h.capture('newton-validation-narrow');
  await h.id('newton-view-groups').click();
  assert.ok(await original.evaluate(el => el.isConnected));
  assert.equal(await query.inputValue(), 'PLAYERS');
  await h.id('newton-view-properties').click();
  assert.equal(await path.inputValue(), longPath + '-edited');
  await h.id('newton-view-all').click();
}

async function retainedBoardScroll(page, h) {
  // The original keeps the panes mounted when replacing a tab's document.
  // Use two equally tall image forms so a shorter form cannot clamp scroll.
  await page.setViewportSize({ width: 390, height: 460 });
  const names = ['pan-one.json', 'pan-two.json'];
  for (const name of names) {
    const doc = JSON.parse(JSON.stringify(sample));
    doc.groups[1].resources[1].path = 'images/' + name;
    await h.open(name, Buffer.from(JSON.stringify(doc)));
    await h.group('PLAYERS_COMMON').click();
    await h.record('IMAGE_SPROUT').click();
  }
  const set = await page.evaluate(() => {
    const refs = ['newton-board-scroll', 'newton-inspector-scroll']
      .map(id => document.querySelector('[data-testid="' + id + '"]'));
    refs[0].scrollTop = 30;
    refs[1].scrollTop = 400;
    return [refs[0].scrollLeft, refs[0].scrollTop, refs[1].scrollTop];
  });
  assert.deepEqual(set, [0, 30, 400], 'only the two vertical scroll positions can change');
  for (const name of names) {
    await h.tab(name).click();
    await h.tab(name).and(page.locator('[aria-selected="true"]')).waitFor();
    // Reading rather than focusing the field avoids scrolling it into view.
    assert.equal(await h.field('路径').inputValue(), 'images/' + name);
    const offsets = await page.evaluate(async () => {
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const el = id => document.querySelector('[data-testid="' + id + '"]');
      return [el('newton-board-scroll').scrollLeft, el('newton-board-scroll').scrollTop,
        el('newton-inspector-scroll').scrollTop];
    });
    assert.deepEqual(offsets, set, name + ': switching tabs preserves the board and inspector positions');
  }
}

async function documentRail(browser, engine) {
  const page = await browser.newPage({
    locale: 'zh-CN', colorScheme: 'light', reducedMotion: 'reduce',
    viewport: { width: 850, height: 960 },
  });
  page.setDefaultTimeout(15_000);
  const h = controls(page, engine);
  try {
    await page.goto(url);
    await h.route('NEWTON Manifest');
    const first = 'rail-first.json';
    await h.open(first, Buffer.from(JSON.stringify(sample)));
    const strip = h.app.getByTestId('document-tab-strip');
    const rail = h.app.getByRole('tablist');
    const [outer, list, firstTab] = await Promise.all([strip, rail, h.tab(first)]
      .map(locator => locator.boundingBox()));
    assert.deepEqual([outer.x, outer.y, outer.width, outer.height], [12, 92, 826, 34]);
    const lane = h.app.getByTestId('document-tab-lane');
    const open = h.id('newton-open-tab');
    const [laneBox, add, commands] = await Promise.all([lane, open, h.app.getByTestId('workspace-commands')]
      .map(locator => locator.boundingBox()));
    assert.deepEqual([list.x, list.y, list.height], [20, 93, 33]);
    assert.equal(list.x + list.width + 3, add.x, 'open follows the last tab while space remains');
    assert.ok(add.x + add.width < commands.x);
    assert.equal(laneBox.x + laneBox.width + 6, commands.x);
    assert.equal(commands.x + commands.width, outer.x + outer.width - 8);
    assert.equal(firstTab.x, list.x, 'the first tab starts at the rail inset');

    await h.id('lawnforge-quick-new').click();
    await h.id('lawnforge-create-newton').click();
    const blank = 'RESOURCES.NEWTON';
    const selected = name => h.tab(name).and(page.locator('[aria-selected="true"]'));
    await selected(blank).waitFor();
    await h.id('newton-view-properties').click();
    await h.dirty('已修改');
    assert.ok(await h.id('newton-records').isVisible(), 'tablet keeps records next to the inspector');
    await h.id('newton-view-groups').click();

    const names = Array.from({ length: 5 }, (_, n) => `rail-${n + 2}.json`);
    await h.app.evaluate((workspace, { names, text }) => {
      const dataTransfer = new DataTransfer();
      for (const name of names) dataTransfer.items.add(new File([text], name, { type: 'application/json' }));
      workspace.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer }));
    }, { names, text: JSON.stringify(sample) });
    const last = names.at(-1);
    await h.tab(last).waitFor();
    assert.equal(await rail.getByRole('tab').count(), names.length + 2);

    const activate = async name => {
      await h.tab(name).focus();
      await page.keyboard.press('Enter');
      await selected(name).waitFor();
    };
    await activate(first);
    await rail.evaluate(node => { node.scrollLeft = 0; });
    assert.ok(await rail.evaluate(node => node.scrollWidth > node.clientWidth),
      'multiple files overflow only the document rail');
    const pinned = await open.boundingBox();
    assert.equal(pinned.x + pinned.width, laneBox.x + laneBox.width, 'open stays next to the commands on overflow');
    await rail.hover();
    await page.mouse.wheel(1300, 0);
    await page.waitForFunction(() =>
      document.querySelector('[data-testid="newton-workspace"] [role="tablist"]')?.scrollLeft > 0);
    assert.equal(await h.id('newton-board-scroll').evaluate(node => node.scrollLeft), 0,
      'scrolling the rail does not pan the editor');
    assert.deepEqual(await open.boundingBox(), pinned, 'horizontal scrolling leaves open in place');
    await activate(last);

    const closeWithKeyboard = async name => {
      await page.keyboard.press('Tab');
      const close = h.button(h.app, `关闭 ${name}`);
      assert.ok(await close.evaluate(node => document.activeElement === node),
        'Tab goes from the document label to its own close button');
      await page.keyboard.press('Enter');
    };
    await closeWithKeyboard(last);
    await h.tab(last).waitFor({ state: 'hidden' });
    await selected(names.at(-2)).waitFor();
    await h.tab(blank).scrollIntoViewIfNeeded();
    await activate(blank);
    await closeWithKeyboard(blank);
    await h.id('newton-discard').waitFor();
    await h.button(h.id('newton-discard'), '放弃修改').click();
    await h.tab(blank).waitFor({ state: 'hidden' });
    await selected(names[0]).waitFor();
    assert.equal(await rail.getByRole('tab').count(), names.length);
    console.log(`${engine}: NEWTON pinned file actions, new and multiple tabs, horizontal scroll and keyboard closing passed`);
  } finally {
    await page.close();
  }
}

async function edit(page, h) {
  await h.open('resources.json', Buffer.from(JSON.stringify(sample)));
  await h.dirty('已保存');
  await commandAppearance(h);
  const exportButton = h.id('newton-quick-export');
  const exportMenu = h.id('newton-export-menu');
  const menuFocus = label => page.waitForFunction(label =>
    document.activeElement?.getAttribute('role') === 'menuitem'
      && document.activeElement?.getAttribute('aria-label') === label, label);
  // Tab to the trigger so NSH observes keyboard focus (pointer focus by
  // itself deliberately does not register the menu's ArrowDown binding).
  await h.id('newton-quick-check').focus();
  await page.keyboard.press('Tab');
  assert.ok(await exportButton.evaluate(node => node === document.activeElement));
  await page.keyboard.press('ArrowDown');
  await exportMenu.waitFor();
  await menuFocus('NEWTON');
  await exportAppearance(page, h, 'wide');
  await page.keyboard.press('ArrowDown');
  await menuFocus('JSON');
  await page.keyboard.press('Escape');
  await exportMenu.waitFor({ state: 'hidden' });
  await page.waitForFunction(() => document.activeElement?.dataset.testid === 'newton-quick-export');

  await h.id('newton-filter-simple').click();
  await h.group('PLAYERS').waitFor({state: 'hidden'});
  await h.group('PLAYERS_COMMON').waitFor();
  await h.id('newton-filter-composite').click();
  await h.group('PLAYERS_COMMON').waitFor({state: 'hidden'});
  await h.group('PLAYERS').click();
  await h.record('PLAYERS_COMMON').click();
  await h.id('newton-linked-group').click();
  await h.id('newton-filter-all').and(page.locator('[aria-pressed=true]')).waitFor();
  await h.record('IMAGE_SPROUT').click();
  await h.id('newton-edit-group').click();
  assert.equal(await h.field('ID').inputValue(), 'PLAYERS_COMMON');
  await h.dirty('已保存');
  await h.button(h.id('newton-groups'), '复合组').click();
  await h.group('NEW_COMPOSITE').waitFor();
  await h.button(h.inspector, '删除资源组').click();
  await h.group('PLAYERS').click();
  await h.id('newton-add-record').click();
  await h.record('NEW_SUBGROUP_2').waitFor();
  await h.button(h.inspector, '删除子组引用').click();
  await h.record('PLAYERS_COMMON').click();
  await h.field('分辨率').fill('1536');
  await h.group('PLAYERS_COMMON').click();
  await h.field('分辨率').fill('1536');
  await h.field('父组').fill('PLAYERS');

  await h.record('IMAGE_ATLAS').click();
  const toggle = h.inspector.getByRole('switch', { name: '图集资源' });
  assert.equal(await toggle.getAttribute('aria-checked'), 'true');
  await toggle.focus();
  await page.keyboard.press('Space');
  assert.equal(await toggle.getAttribute('aria-checked'), 'false');
  await toggle.click();
  await h.field('Width').fill('256');
  await h.field('Height').fill('256');

  const search = h.id('newton-record-search').locator('input');
  await search.fill('sprout');
  await h.record('IMAGE_SPROUT').click();
  await inspectorAppearance(h, process.env.NSH_TEST_COLOR_SCHEME || 'dark');
  await selectedBoard(h);
  await h.capture('desktop');
  const type = h.inspector.getByRole('combobox', { name: '类型', exact: true });
  const chooseType = async value => {
    await type.click();
    await page.getByRole('option', { name: value, exact: true }).click();
  };
  await chooseType('File');
  await h.field('Atlas W').waitFor({ state: 'hidden' });
  await chooseType('Image');
  assert.equal(await h.field('Atlas W').inputValue(), '32', 'changing type temporarily does not erase geometry');

  const path = h.field('路径');
  await path.focus();
  await path.evaluate(input => input.setSelectionRange(7, 7));
  await page.keyboard.insertText('v2-');
  assert.equal(await path.inputValue(), 'images/v2-sprout');
  assert.equal(await path.evaluate(input => document.activeElement === input && input.selectionStart), 10,
    'a live path edit keeps focus and caret');
  await h.field('父图集').fill('IMAGE_ATLAS');
  await h.field('Y').fill('4');
  await h.field('Atlas X').fill('7');
  await h.field('Atlas Y').fill('13');
  await h.field('Atlas W').fill('33');
  await h.field('Atlas H').fill('21');
  await h.field('Columns').fill('2');
  await h.field('Rows').fill('1');
  await h.field('X').fill('-');
  await h.id('newton-validation').filter({ hasText: '1 个数值字段需要修正' }).waitFor();
  assert.equal(await h.field('X').getAttribute('aria-invalid'), 'true');
  await h.route('PAK Archive');
  await h.route('NEWTON Manifest');
  assert.equal(await search.inputValue(), 'sprout');
  assert.equal(await path.inputValue(), 'images/v2-sprout');
  assert.equal(await h.field('X').inputValue(), '-');
  await h.rejectedSave('请先修正未填写正确的数值字段');
  await h.dirty('已修改');
  await h.field('X').fill('-6');
  await h.field('Slot').fill('0');
  assert.notEqual(await h.field('X').getAttribute('aria-invalid'), 'true');
  await h.validate('个错误');
  await h.id('newton-validation').getByText(/slot 0|slot_count/i).first().waitFor();
  await validationAppearance(h, process.env.NSH_TEST_COLOR_SCHEME || 'dark', true);
  await h.field('Slot').fill('1');
  await h.validate('清单校验通过');
  await validationAppearance(h, process.env.NSH_TEST_COLOR_SCHEME || 'dark', false);

  const expected = JSON.parse(JSON.stringify(sample));
  expected.groups[0].subgroups[0].res = 1536;
  expected.groups[1].res = 1536;
  Object.assign(expected.groups[1].resources[0], { width: 256, height: 256 });
  Object.assign(expected.groups[1].resources[1], {
    path: 'images/v2-sprout', x: -6, y: 4, ax: 7, ay: 13, aw: 33, ah: 21, cols: 2,
  });
  const json = await h.save('JSON', 'resources.json');
  assert.deepEqual(JSON.parse(json), expected);
  const yaml = await h.save('YAML', 'resources.yaml');
  const toml = await h.save('TOML', 'resources.toml');
  await h.dirty('已修改');
  await h.button(h.app, '关闭 resources.json').click();
  await h.button(h.id('newton-discard'), '取消').click();
  await h.id('newton-discard').waitFor({ state: 'hidden' });

  await h.field('槽位总数').fill('2147483648');
  await h.rejectedSave('无法编码 NEWTON');
  await h.dirty('已修改');
  await h.field('槽位总数').fill('2');
  const wire = await h.save('NEWTON', 'resources.NEWTON');
  assert.equal(wire.readUInt32LE(0), 2);
  assert.equal(wire.readUInt32LE(4), 2);
  await h.dirty('已保存');

  // Re-open each file generated by the real web application, not a test codec.
  for (const [name, bytes] of [['binary.NEWTON', wire], ['yaml.yml', yaml], ['toml.toml', toml]]) {
    await h.open(name, bytes);
    await h.dirty('已保存');
    const restored = JSON.parse(await h.save('JSON', name.replace(/\.[^.]+$/, '.json')));
    const canonical = JSON.parse(JSON.stringify(expected));
    // NEWTON uses 1 for the default grid dimension; the original semantic
    // decoder maps that wire value back to an absent (default) field.
    if (name.endsWith('.NEWTON')) delete canonical.groups[1].resources[1].rows;
    assert.deepEqual(restored, canonical);
  }

  await h.tab('resources.json').click();
  await page.setViewportSize({ width: 390, height: 844 });
  await compactBoard(page, h);
  await selectedBoard(h);
  await h.record('IMAGE_SPROUT').click();
  const inspectorScroll = h.inspector.locator('.nsh-scroll.nsh-oy').first();
  await inspectorScroll.waitFor();
  assert.ok(await inspectorScroll.evaluate(node => node.scrollHeight > node.clientHeight),
    'the fixed-height inspector retains its own native scroll viewport');
  await h.field('Atlas W').scrollIntoViewIfNeeded();
  assert.equal(await h.field('Atlas W').inputValue(), '33');
  await inspectorAppearance(h, process.env.NSH_TEST_COLOR_SCHEME || 'dark');
  await h.capture('mobile');
  await page.setViewportSize({ width: 1440, height: 960 });
  // The next scenario opens a real file chooser. Wait for the compact
  // board to be replaced so its outgoing tab strip cannot take the click.
  await h.id('newton-board-scroll').waitFor({ state: 'detached' });
}

async function paging(h) {
  const doc = {
    slot_count: 163,
    groups: [{ type: 'simple', id: 'PAGE_ROOT', resources: Array.from({ length: 163 }, (_, slot) => (
      { type: 'File', slot, id: `PAGE_${slot}`, path: `data/file-${slot}.dat` }
    )) }, ...Array.from({ length: 122 }, (_, index) => ({ type: 'simple', id: `TAIL_${index}`, resources: [] }))],
  };
  await h.app.evaluate((workspace, source) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File([source], 'paging.json', { type: 'application/json' }));
    workspace.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer }));
  }, JSON.stringify(doc));
  await h.tab('paging.json').waitFor();
  await h.group('PAGE_ROOT').waitFor();
  const groupPager = h.id('newton-groups').getByRole('navigation', { name: '资源组' });
  const prevPage = h.button(groupPager, '资源组上一页');
  const nextPage = h.button(groupPager, '资源组下一页');
  assert.equal(await prevPage.isDisabled(), true);
  await nextPage.press('Space');
  await h.group('TAIL_121').waitFor();
  assert.equal(await nextPage.isDisabled(), true);
  await h.id('newton-group-search').locator('input').fill('page_root');
  await h.group('PAGE_ROOT').click();
  await h.button(h.id('newton-records'), '资源记录下一页').click();
  await h.record('PAGE_162').click();
  assert.equal(await h.field('Slot').inputValue(), '162');
  await h.id('newton-record-search').locator('input').fill('file-15.dat');
  await h.record('PAGE_15').click();
  assert.equal(await h.field('Slot').inputValue(), '15');
}

async function pathHint(page, h) {
  const path = `images/collections/${'mobile-animation-variant/'.repeat(5)}sprite-atlas.ptx`;
  await h.open('path-hint.json', Buffer.from(JSON.stringify({
    slot_count: 1,
    groups: [{ type: 'simple', id: 'LONG_PATHS', resources: [
      { type: 'Image', slot: 0, id: 'DEEP_IMAGE', path },
    ] }],
  })));
  const row = h.record('DEEP_IMAGE');
  await row.waitFor();
  assert.equal(await row.getAttribute('aria-description'), path);
  const hint = h.id('newton-resource-path-tooltip');
  await row.hover();
  await hint.getByText(path, { exact: true }).waitFor();
  await page.mouse.move(0, 0);
  await hint.waitFor({ state: 'hidden' });
  await h.id('newton-add-record').focus();
  await page.keyboard.press('Tab');
  assert.ok(await row.evaluate(node => node === document.activeElement));
  await hint.getByText(path, { exact: true }).waitFor();
  await page.keyboard.press('Escape');
  await hint.waitFor({ state: 'hidden' });
  assert.ok(await row.evaluate(node => node === document.activeElement));
  await row.click();
  assert.equal(await h.field('路径').inputValue(), path);
  await h.button(h.app, '关闭 path-hint.json').click();
  await h.tab('path-hint.json').waitFor({ state: 'hidden' });
}

// Generate optional handoff fixtures with:
// NSH_NEWTON_FIXTURE_DIR="$PWD/target/nsh-newton-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test -p lawnforge --lib write_newton_fixtures_when_requested
async function archives(page, h, engine) {
  const read = name => readFile(resolve(fixtures, name)).catch(() => null);
  const pak = await read('newton.pak');
  if (!pak) return;
  let downloads = 0;
  page.on('download', () => downloads++);
  await h.route('PAK Archive');
  await h.picker(h.id('archive-open'), 'newton.pak', pak);
  await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), 'PAK_RESOURCES.NEWTON')).dblclick();
  await h.tab('PAK_RESOURCES.NEWTON').waitFor();
  await h.record('FIXTURE_FILE').waitFor();
  const rsb = await read('newton.rsb');
  if (rsb) {
    await h.route('RSB Archive');
    await h.picker(h.id('rsb-open'), 'newton.rsb', rsb);
    await h.id('rsb-packet-row').filter({ hasText: /Manifest_Newton_Common/i }).dblclick();
    await h.id('rsb-packet-file-row').filter({ hasText: /RSB_RESOURCES\.NEWTON/i }).dblclick();
    await h.tab('RSB_RESOURCES.NEWTON').waitFor();
    await h.record('FIXTURE_FILE').waitFor();
    await h.route('RSB Archive');
    await h.id('rsb-show-resources').click();
    await h.id('rsb-catalog-ready').waitFor();
    await h.id('rsb-resource-search').locator('input').fill('rsb_resources.newton');
    await h.id('rsb-resource-row').filter({ hasText: /RSB_RESOURCES\.NEWTON/i }).dblclick();
    // The same member can be opened twice; neither route writes a temp file.
    await h.tab('RSB_RESOURCES.NEWTON').nth(1).waitFor();
    console.log(`${engine}: RSB packet and Resource Manager handoffs to NEWTON passed`);
  }
  assert.equal(downloads, 0);
  console.log(`${engine}: PAK → NEWTON in-memory handoff passed`);
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    await documentRail(browser, engine.name());
    const page = await browser.newPage({ locale: 'zh-CN', colorScheme: process.env.NSH_TEST_COLOR_SCHEME || 'dark',
      viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(15_000);
    page.on('pageerror', err => console.error(`[${engine.name()}] ${err.message}`));
    await page.goto(url);
    const h = controls(page, engine.name());
    await blank(page, h);
    await edit(page, h);
    await pathHint(page, h);
    await paging(h);
    await archives(page, h, engine.name());
    const compact = await browser.newPage({ locale: 'zh-CN', colorScheme: 'light',
      viewport: { width: 390, height: 844 } });
    compact.setDefaultTimeout(15_000);
    await compact.goto(url);
    const narrow = controls(compact, engine.name());
    await narrow.route('NEWTON Manifest');
    await narrow.id('newton-new').click();
    await compactBoard(compact, narrow, true);
    await emptyBoard(narrow);
    await commandAppearance(narrow);
    await narrow.id('newton-quick-export').click();
    await exportAppearance(compact, narrow, 'narrow');
    const pending = compact.waitForEvent('download');
    await narrow.id('newton-export-menu').getByRole('menuitem', { name: 'JSON', exact: true }).click();
    const download = await pending;
    assert.equal(download.suggestedFilename(), 'RESOURCES.json');
    assert.deepEqual(JSON.parse(await readFile(await download.path())), { slot_count: 0, groups: [] });
    await narrow.id('newton-export-menu').waitFor({ state: 'hidden' });
    await narrow.dirty('已修改');
    await unsavedDialog(compact, narrow, 'narrow');
    await narrowInspector(compact, narrow);
    await retainedBoardScroll(compact, narrow);
    await compact.close();
    console.log(`${engine.name()}: NEWTON editing, four format round-trips, validation, unsaved protection, pagination and narrow layout passed`);
  } finally { await browser.close(); }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_ENGINE || process.env.NSH_TEST_ENGINE === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
