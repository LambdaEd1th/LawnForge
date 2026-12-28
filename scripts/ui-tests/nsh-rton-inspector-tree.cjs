// Exercise the Inspector's own modal, properties and per-document tree.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { chromium, webkit } = require('playwright');
const { rtonPicker, openRtonFile } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
// Same-line non-BMP text before duplicate keys makes the jump sensitive to
// both duplicate identity and the code editor's UTF-16 columns.
const source = '{"nested":{"leaves":[{"leaf":"deep_value"},"array_sibling"]},"emoji":"😀",'
  + '"dup":{"leaf":"first_duplicate"},"dup":{"leaf":"second_duplicate"},"kept":"root_sibling"}';
const other = source.replace('deep_value', 'other_deep').replace(/(first|second)_duplicate/g, 'other_$1');

async function controls(page) {
  const id = name => page.getByTestId(name);
  const app = id('rton-workspace');
  const sheet = id('rton-inspector-sheet');
  const index = sheet.getByTestId('rton-index-panel');
  const list = index.getByTestId('rton-index-rows');
  const properties = sheet.getByTestId('rton-inspector-properties');
  const propertiesTab = sheet.getByTestId('rton-inspector-properties-tab');
  const indexTab = sheet.getByTestId('rton-inspector-index-tab');
  const tab = name => app.getByRole('tab', { name, exact: true });
  const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
  const sink = editor.locator('textarea');
  const query = index.getByRole('textbox', { name: 'Search keys, paths or values', exact: true });
  const row = label => list.getByTestId('rton-index-row').filter({ has: page.getByText(label, { exact: true }) });
  const preview = text => list.getByTestId('rton-index-row').filter({ hasText: text });
  const load = async (name, value) => {
    const picker = await rtonPicker(page);
    const pending = page.waitForEvent('filechooser');
    await picker.click();
    await (await pending).setFiles({ name, mimeType: 'application/json', buffer: Buffer.from(value) });
    await openRtonFile(page, name);
    await tab(name).waitFor();
    await editor.waitFor();
  };
  const open = async (validate = false) => {
    if (validate) {
      await id('rton-quick-check').click();
      await id('rton-feedback').filter({ hasText: 'Document parsed successfully' }).waitFor();
      assert.equal(await sheet.count(), 0, 'validation keeps a closed inspector closed');
    }
    await id('rton-toggle-outline').click();
    await sheet.waitFor();
    await index.waitFor();
    assert.equal(await indexTab.getAttribute('aria-selected'), 'true', 'Outline is the default section');
  };
  const showIndex = async () => {
    await indexTab.click();
    await index.waitFor();
    assert.equal(await indexTab.getAttribute('aria-selected'), 'true');
    await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-index-tab');
    assert.ok(await indexTab.evaluate(node => node === document.activeElement), 'click focuses the Index tab');
  };
  const close = async () => {
    await sheet.getByTestId('rton-close-index').click();
    await sheet.waitFor({ state: 'hidden' });
  };
  const toggle = async (container, expanded) => {
    const button = container.getByTestId('rton-index-disclosure');
    assert.equal(await button.getAttribute('aria-expanded'), String(!expanded));
    await button.click();
    await button.and(container.locator(`[aria-expanded="${expanded}"]`)).waitFor();
  };
  const save = async name => {
    const pending = page.waitForEvent('download');
    await id('rton-quick-save').click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    return readFile(await file.path(), 'utf8');
  };
  const replace = async source => {
    await editor.click({ position: { x: 120, y: 13 } });
    const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${modifier}+a`);
    await page.keyboard.insertText(source);
  };
  const caret = async () => {
    const at = await sink.boundingBox();
    assert.ok(at, 'the native Editor input is mounted');
    return { x: at.x, y: at.y };
  };
  const jump = async target => {
    const input = await sink.elementHandle();
    const { x, y } = await caret();
    await target.click();
    await page.waitForFunction(({ input, x, y }) => {
      const at = input.getBoundingClientRect();
      return Math.hypot(at.x - x, at.y - y) > 4;
    }, { input, x, y });
    assert.ok(await sheet.isVisible(), 'source navigation leaves the Inspector open');
    assert.ok(await target.evaluate(node => node === document.activeElement), 'focus remains on the clicked row');
    if (await target.getAttribute('data-testid') === 'rton-index-select-path') {
      assert.equal(await target.evaluate(node =>
        node.closest('[role="treeitem"]')?.getAttribute('aria-selected')), 'true', 'the chosen NSH Tree item is selected');
    }
  };

  await page.goto(url);
  const nav = id('lawnforge-nav-toggle');
  await nav.waitFor();
  if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
  await id('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
  return {
    sheet, index, list, properties, row, preview, tab, editor, query, load, open, showIndex, close, toggle, save, replace,
    caret, jump, focusEditor: () => sink.focus(),
  };
}

async function gateInspector(page) {
  await page.addInitScript(() => {
    const gate = window.inspectorGate = { requestKind: null, held: null };
    const post = Worker.prototype.postMessage;
    const terminate = Worker.prototype.terminate;
    Worker.prototype.postMessage = function (message, ...args) {
      const request = message.request;
      const matches = request instanceof Map ? request.has(gate.requestKind) : Object.hasOwn(request ?? {}, gate.requestKind);
      if (!gate.requestKind || gate.held || message.kind !== 'inspect' || !matches) return post.call(this, message, ...args);
      const hold = gate.held = { worker: this, send: () => post.call(this, message, ...args), settled: false };
      this.addEventListener('message', () => { hold.settled = true; }, { once: true });
    };
    Worker.prototype.terminate = function () {
      if (gate.held?.worker === this) gate.held.settled = true;
      return terminate.call(this);
    };
  });
}

async function releaseInspector(page) {
  await page.evaluate(() => {
    const gate = window.inspectorGate;
    gate.requestKind = null;
    if (!gate.held.settled) gate.held.send();
  });
  await page.waitForFunction(() => window.inspectorGate.held.settled);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

async function treeAfterEdit(page, h) {
  await h.load('stale-tree.json', '{"branch":{"leaf":"stale_tree_value"}}');
  await h.open();
  await h.showIndex();
  const disclosure = h.row('branch').getByTestId('rton-index-disclosure');
  await disclosure.waitFor();
  await page.evaluate(() => { window.inspectorGate.requestKind = 'Tree'; });
  await disclosure.click();
  await page.waitForFunction(() => window.inspectorGate.held !== null);
  await h.close();
  await h.replace('{"branch":{"leaf":"fresh_tree_value"}}');
  await h.editor.getByText(/fresh_tree_value/).waitFor();
  await releaseInspector(page);

  await h.open();
  await h.showIndex();
  await h.index.getByTestId('rton-refresh-index').waitFor();
  assert.equal(await h.preview('stale_tree_value').count(), 0, 'a late expansion cannot repopulate an edited document');
  await h.close();
  await h.open(true);
  await h.showIndex();
  await disclosure.waitFor();
  if (await disclosure.getAttribute('aria-expanded') === 'false') await h.toggle(h.row('branch'), true);
  await h.preview('fresh_tree_value').waitFor();
  assert.equal(await h.preview('stale_tree_value').count(), 0);
  await h.close();
}

async function jumpAfterReopen(page) {
  const h = await controls(page);
  const name = 'stale-jump.json';
  const text = '{\n  "old": "closed_request",\n' + '\n'.repeat(100) + '  "fresh": "current_request"\n}';
  await h.load(name, text);
  const freshText = h.editor.getByText(/current_request/);
  assert.equal(await freshText.count(), 0, 'the new source target starts outside the virtual editor rows');
  await h.open();
  await h.showIndex();
  const sourcePath = name => h.row(name).getByTestId('rton-index-select-path');
  const origin = await h.caret();
  await page.evaluate(() => { window.inspectorGate.requestKind = 'LocateText'; });
  await sourcePath('old').click();
  await page.waitForFunction(() => window.inspectorGate.held !== null);
  await h.close();
  await h.open();
  await h.showIndex();
  await releaseInspector(page);
  const after = await h.caret();
  assert.ok(await h.sheet.isVisible(), 'the old modal session cannot dismiss the newly opened Inspector');
  assert.ok(Math.hypot(after.x - origin.x, after.y - origin.y) <= 1, 'the old session cannot move the caret after reopening');

  await h.jump(sourcePath('fresh'));
  await freshText.waitFor();
  assert.ok(await h.sheet.isVisible(), 'the fresh source line scrolls into view under the reopened sheet');
  assert.ok(await sourcePath('fresh').evaluate(node => node === document.activeElement), 'source reveal does not take focus back');
  await h.close();
  await h.focusEditor();
  await page.keyboard.insertText(' ');
  const target = text.indexOf('"fresh"');
  assert.equal(await h.save(name), text.slice(0, target) + ' ' + text.slice(target), 'a new row jump still targets its exact source');
}

async function testTree(page) {
  const h = await controls(page);
  const first = 'tree-primary.json';
  await h.load(first, source);
  const mountedEditor = await h.editor.elementHandle();
  await h.open();
  // Opening mounts the sheet before its slide and scale are finished.
  await page.waitForFunction(() => {
    const box = document.querySelector('[data-testid="rton-inspector-sheet"]')?.getBoundingClientRect();
    return box && Math.abs(box.left - (innerWidth - 402)) <= 2 && Math.abs(box.width - 390) <= 2
      && Math.abs(box.top - 88) <= 4 && Math.abs(box.bottom - 948) <= 4;
  });
  const desktop = await h.sheet.boundingBox();
  assert.ok(Math.abs(desktop.x - 558) <= 2 && Math.abs(desktop.width - 390) <= 2
    && Math.abs(desktop.y - 88) <= 4 && Math.abs(desktop.y + desktop.height - 948) <= 4,
  `Inspector uses the right tablet sheet: ${JSON.stringify(desktop)}`);
  await h.sheet.getByTestId('rton-inspector-properties-tab').click();
  await h.properties.waitFor();
  assert.equal(await h.index.count(), 0, 'switching to Properties releases the tree and search');
  const property = name => h.properties.getByTestId(`rton-inspector-property-${name}`);
  await property('name').filter({ hasText: first }).waitFor();
  assert.equal((await property('name').innerText()).trim(), first);
  await property('input').filter({ hasText: /^Text$/ }).waitFor();
  await property('output').filter({ hasText: new RegExp(`${Buffer.byteLength(source)}\\s*B.*JSON`) }).waitFor();
  for (const [name, value] of [['nodes', 12], ['objects', 5], ['arrays', 1], ['depth', 4]]) {
    await h.properties.getByTestId(`rton-inspector-stat-${name}`).filter({ hasText: new RegExp(`^${value}$`) }).waitFor();
  }

  await h.showIndex();
  await h.preview('root_sibling').waitFor();
  assert.equal(await h.list.getAttribute('role'), 'tree');
  const dup = h.row('dup');
  assert.equal(await dup.count(), 2, 'duplicate keys remain separate tree nodes');
  assert.equal(await h.row('leaves').count(), 0, 'only the root starts expanded');
  const mountedTree = await h.list.elementHandle();
  await h.toggle(h.row('nested'), true);
  assert.ok(await h.list.evaluate((node, original) => node === original, mountedTree),
    'an expansion response updates the rows without remounting the native Tree');
  await mountedTree.dispose();
  await h.toggle(h.row('leaves'), true);
  await h.preview('array_sibling').waitFor();
  await h.toggle(h.row('[0]'), true);
  await h.preview('deep_value').waitFor();
  await h.toggle(dup.nth(0), true);
  await h.preview('first_duplicate').waitFor();
  assert.equal(await h.preview('second_duplicate').count(), 0, 'disclosure is keyed by duplicate instance, not just by label');
  await h.toggle(dup.nth(1), true);
  await h.preview('second_duplicate').waitFor();
  await h.preview('first_duplicate').waitFor();
  await h.toggle(dup.nth(0), false);
  await h.preview('first_duplicate').waitFor({ state: 'hidden' });
  await h.preview('second_duplicate').waitFor();
  await h.toggle(h.row('nested'), false);
  await h.preview('deep_value').waitFor({ state: 'hidden' });
  await h.preview('root_sibling').waitFor();
  await h.preview('second_duplicate').waitFor();
  await h.toggle(h.row('nested'), true);
  await h.preview('deep_value').waitFor();
  await h.close();

  await h.load('tree-other.json', other);
  await h.open();
  await h.showIndex();
  await h.row('nested').waitFor();
  assert.equal(await h.preview('other_deep').count(), 0, 'another tab starts with independent disclosure');
  assert.equal(await h.preview('other_second').count(), 0);
  await h.toggle(dup.nth(0), true);
  await h.preview('other_first').waitFor();
  await h.close();

  await h.tab(first).click();
  await h.open();
  await h.showIndex();
  await h.preview('deep_value').waitFor();
  await h.preview('second_duplicate').waitFor();
  assert.equal(await h.preview('first_duplicate').count(), 0, 'the first tab restores only its own expansion');
  await h.close();

  await treeAfterEdit(page, h);
  await h.tab(first).click();

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-sidebar"]')?.getBoundingClientRect().width === 280);
  await h.open();
  await h.sheet.getByTestId('rton-inspector-grabber').waitFor();
  assert.ok(await h.sheet.evaluate(el => el.closest('[aria-modal="true"]') !== null), 'compact Inspector is an accessible modal');
  const compactHeight = async height => {
    await page.waitForFunction(height => {
      const box = document.querySelector('[data-testid="rton-inspector-sheet"]')?.getBoundingClientRect();
      const gap = innerHeight - box?.bottom;
      return box && Math.abs(box.height - height) <= 10 && Math.abs(box.left) <= 2
        && Math.abs(box.width - innerWidth) <= 2 && gap >= 6 && gap <= 16;
    }, height);
    const box = await h.sheet.boundingBox();
    const gap = 844 - box.y - box.height;
    assert.ok(Math.abs(box.x) <= 2 && Math.abs(box.width - 390) <= 2, `Inspector spans compact viewport: ${JSON.stringify(box)}`);
    assert.ok(gap >= 6 && gap <= 16 && box.height <= (844 - 82 - gap) * 0.78 + 2,
      `Inspector is bottom-aligned and capped at 78% of the workspace: ${JSON.stringify(box)}`);
  };
  await compactHeight(166 + 36 * 11);
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-index-tab');
  await page.keyboard.press('ArrowRight');
  await h.properties.waitFor();
  await compactHeight(490); // Properties with one category of scalar values
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-properties-tab');
  await page.keyboard.press('ArrowLeft');
  await h.index.waitFor();
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-index-tab');
  await page.keyboard.press('ArrowRight');
  await h.properties.waitFor();
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-properties-tab');
  for (const key of ['Shift+Tab', 'Tab', 'Tab', 'Tab', 'Tab']) {
    await page.keyboard.press(key);
    assert.ok(await h.sheet.evaluate(sheet => sheet.contains(document.activeElement)), `${key} retains focus within Inspector`);
  }
  await page.keyboard.press('Escape');
  await h.sheet.waitFor({ state: 'hidden' });

  await page.getByTestId('rton-toggle-outline').click();
  await h.properties.waitFor(); // Opening the same document restores its section.
  await h.showIndex();
  // The first tab had 11 projected rows; closing the root hides descendants
  // but not their remembered disclosure. The compact sheet shrinks/grows too.
  await compactHeight(166 + 36 * 11);
  await h.toggle(h.row('$'), false);
  await h.row('nested').waitFor({ state: 'hidden' });
  await compactHeight(166 + 36);
  await h.toggle(h.row('$'), true);
  await h.row('nested').waitFor();
  await compactHeight(166 + 36 * 11);
  await h.query.fill('.');
  const longResults = h.index.getByTestId('rton-index-matches');
  await longResults.waitFor();
  await compactHeight((844 - 82 - 12) * 0.78); // long results meet the cap
  assert.ok(await longResults.evaluate(node => node.scrollHeight > node.clientHeight), 'extra results scroll inside the capped sheet');
  await h.query.fill('second_duplicate');
  const match = h.index.getByTestId('rton-index-match').and(h.index.getByRole('button', { name: '$.dup.leaf', exact: true }));
  await match.getByText('second_duplicate', { exact: false }).waitFor();
  await h.jump(match);
  await h.close();
  await h.focusEditor();
  assert.ok(await h.editor.evaluate((node, previous) => node === previous, mountedEditor), 'Inspector jump retains the original Editor');
  await page.keyboard.insertText(' ');
  const offset = source.lastIndexOf('"leaf"');
  assert.equal(await h.save(first), source.slice(0, offset) + ' ' + source.slice(offset),
    'the exact caret target lies in the second duplicate branch, after the UTF-16 character');
}

async function treeKeyboard(page) {
  const h = await controls(page);
  await h.load('keyboard-tree.json', '{\n  "branch": {\n    "leaf": "keyboard_target"\n  }\n}');
  await h.open();
  await h.sheet.getByTestId('rton-inspector-index-tab').click();
  // Do not wait for the tab's pointer-focus handoff before entering the
  // search box: a delayed Tab focus must not interrupt live editing.
  await h.query.fill('keyboard_target');
  await h.index.getByTestId('rton-index-match').getByText('keyboard_target', { exact: false }).waitFor();
  assert.ok(await h.query.evaluate(node => node === document.activeElement), 'typing immediately after clicking Index retains search focus');
  await h.query.fill('');
  await h.showIndex();
  await page.keyboard.press('End');
  await h.properties.waitFor();
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-properties-tab');
  await page.keyboard.press('Home');
  await h.index.waitFor();
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-index-tab');
  const branch = h.row('branch');
  await branch.waitFor();
  assert.equal(await h.list.getByRole('treeitem').count(), 2, 'unprojected children are not visible Tree items');
  const item = row => row.locator('xpath=ancestor::*[@role="treeitem"][1]');
  await h.query.click();
  await page.keyboard.press('Tab');
  assert.ok(await h.list.evaluate(node => node === document.activeElement), 'Tab enters the native Tree');
  await page.keyboard.press('ArrowDown');
  await item(branch).and(h.list.locator('[aria-selected="true"]')).waitFor();
  assert.equal(await item(branch).getAttribute('aria-expanded'), 'false');
  await page.keyboard.press('ArrowRight');
  const leaf = h.row('leaf');
  await leaf.waitFor();
  assert.equal(await h.list.getByRole('treeitem').count(), 3, 'expanding adds only the projected value');
  assert.equal(await item(branch).getAttribute('aria-expanded'), 'true');
  assert.ok(await h.list.evaluate(node => node === document.activeElement), 'expansion keeps the native Tree focused');
  await page.keyboard.press('ArrowRight');
  await item(leaf).and(h.list.locator('[aria-selected="true"]')).waitFor();
  const input = await h.editor.locator('textarea').elementHandle();
  const { x, y } = await h.caret();
  await page.keyboard.press('Enter');
  await page.waitForFunction(({ input, x, y }) => {
    const at = input.getBoundingClientRect();
    return Math.hypot(at.x - x, at.y - y) > 4;
  }, { input, x, y });
  assert.ok(await h.sheet.isVisible(), 'keyboard activation keeps the Inspector open');
  assert.ok(await h.list.evaluate(node => node === document.activeElement), 'source jump leaves keyboard focus in the native Tree');
}

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    // Each case boots the app. Close its inspector and workers before
    // starting the next case in a fresh browsing context.
    for (const check of [treeKeyboard, testTree, jumpAfterReopen]) {
      const page = await browser.newPage({
        locale: 'en-US', colorScheme: 'dark', viewport: { width: 960, height: 960 }, acceptDownloads: true,
      });
      page.setDefaultTimeout(15_000);
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      try {
        await gateInspector(page);
        await check(page);
        assert.deepEqual(errors, []);
      } finally {
        await page.close();
      }
    }
    console.log(`${engine.name()} RTON Inspector: native Tree keyboard navigation, properties/stats, nested and duplicate disclosure, tab-local tree, stale edit/jump guards and exact source navigation with retained focus passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
