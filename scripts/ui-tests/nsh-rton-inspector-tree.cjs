// Exercise the Inspector's own modal, properties and per-document tree.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
// Same-line non-BMP text before duplicate keys makes the jump sensitive to
// both duplicate identity and the code editor's UTF-16 columns.
const source = '{"nested":{"leaves":[{"leaf":"deep_value"},"array_sibling"]},"emoji":"😀",'
  + '"dup":{"leaf":"first_duplicate"},"dup":{"leaf":"second_duplicate"},"kept":"root_sibling"}';
const other = source.replace('deep_value', 'other_deep').replace(/(first|second)_duplicate/g, 'other_$1');

async function controls(page) {
  const id = name => page.getByTestId(name);
  const app = id('rton-workspace');
  const toolbar = id('tool-drawer-panel').filter({ visible: true });
  const action = name => toolbar.getByTestId(name);
  const sheet = id('rton-inspector-sheet');
  const index = sheet.getByTestId('rton-index-panel');
  const list = index.getByTestId('rton-index-rows');
  const properties = sheet.getByTestId('rton-inspector-properties');
  const propertiesTab = sheet.getByTestId('rton-inspector-properties-tab');
  const indexTab = sheet.getByTestId('rton-inspector-index-tab');
  const tab = name => app.getByRole('tab', { name, exact: true });
  const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
  const query = index.getByRole('textbox', { name: 'Search', exact: true });
  const row = label => list.getByTestId('rton-index-row').filter({ has: page.getByText(label, { exact: true }) });
  const preview = text => list.getByTestId('rton-index-row').filter({ hasText: text });
  const drawer = async () => {
    if (!await toolbar.isVisible()) await app.getByTestId('tool-drawer-handle').click();
    await toolbar.waitFor();
  };
  const load = async (name, value) => {
    const empty = app.getByTestId('rton-open-empty');
    const first = await empty.isVisible();
    if (!first) await drawer();
    const pending = page.waitForEvent('filechooser');
    await (first ? empty : action('rton-open')).click();
    await (await pending).setFiles({ name, mimeType: 'application/json', buffer: Buffer.from(value) });
    const files = id('rton-file-sheet');
    await files.getByRole('button', { name, exact: true }).click();
    await files.getByTestId('rton-close-files').click();
    await tab(name).waitFor();
    await editor.waitFor();
  };
  const open = async (validate = false) => {
    await drawer();
    await (validate ? toolbar.getByRole('button', { name: 'Validate', exact: true }) : action('rton-inspector')).click();
    await sheet.waitFor();
    await properties.waitFor();
    assert.equal(await propertiesTab.getAttribute('aria-selected'), 'true', 'File Properties is the default section');
  };
  const showIndex = async () => {
    await indexTab.click();
    await index.waitFor();
    assert.equal(await indexTab.getAttribute('aria-selected'), 'true');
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
    await drawer();
    const pending = page.waitForEvent('download');
    await action('rton-save').click();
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

  await page.goto(url);
  const nav = id('toolkit-nav-toggle');
  await nav.waitFor();
  if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
  await id('toolkit-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
  return { sheet, index, properties, row, preview, tab, editor, query, load, open, showIndex, close, toggle, save, replace };
}

async function gateTree(page) {
  await page.addInitScript(() => {
    const gate = window.inspectorTreeGate = { pause: false, held: null };
    const post = Worker.prototype.postMessage;
    const terminate = Worker.prototype.terminate;
    Worker.prototype.postMessage = function (message, ...args) {
      const request = message.request;
      const tree = request instanceof Map ? request.has('Tree') : Object.hasOwn(request ?? {}, 'Tree');
      if (!gate.pause || gate.held || message.kind !== 'inspect' || !tree) return post.call(this, message, ...args);
      const hold = gate.held = { worker: this, send: () => post.call(this, message, ...args), settled: false };
      this.addEventListener('message', () => { hold.settled = true; }, { once: true });
    };
    Worker.prototype.terminate = function () {
      if (gate.held?.worker === this) gate.held.settled = true;
      return terminate.call(this);
    };
  });
}

async function treeAfterEdit(page, h) {
  await h.load('stale-tree.json', '{"branch":{"leaf":"stale_tree_value"}}');
  await h.open();
  await h.showIndex();
  const disclosure = h.row('branch').getByTestId('rton-index-disclosure');
  await disclosure.waitFor();
  await page.evaluate(() => { window.inspectorTreeGate.pause = true; });
  await disclosure.click();
  await page.waitForFunction(() => window.inspectorTreeGate.held !== null);
  await h.close();
  await h.replace('{"branch":{"leaf":"fresh_tree_value"}}');
  await h.editor.getByText(/fresh_tree_value/).waitFor();
  await page.evaluate(() => {
    const gate = window.inspectorTreeGate;
    gate.pause = false;
    if (!gate.held.settled) gate.held.send();
  });
  await page.waitForFunction(() => window.inspectorTreeGate.held.settled);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));

  await h.open();
  await h.showIndex();
  await h.index.getByText('No RTON value', { exact: true }).waitFor();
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

async function testTree(page) {
  const h = await controls(page);
  const first = 'tree-primary.json';
  await h.load(first, source);
  const mountedEditor = await h.editor.elementHandle();
  await h.open();
  const desktop = await h.sheet.boundingBox();
  assert.ok(Math.abs(desktop.x - 1038) <= 2 && Math.abs(desktop.width - 390) <= 2
    && Math.abs(desktop.y - 88) <= 4 && Math.abs(desktop.y + desktop.height - 948) <= 4,
  `Inspector uses the right desktop sheet: ${JSON.stringify(desktop)}`);
  assert.equal(await h.index.isVisible(), false, 'tree/search are not the default section');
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
  const dup = h.row('dup');
  assert.equal(await dup.count(), 2, 'duplicate keys remain separate tree nodes');
  assert.equal(await h.row('leaves').count(), 0, 'only the root starts expanded');
  await h.toggle(h.row('nested'), true);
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
  await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')?.getBoundingClientRect().width === 280);
  await h.open();
  await h.sheet.getByTestId('rton-inspector-grabber').waitFor();
  assert.ok(await h.sheet.evaluate(el => el.closest('[aria-modal="true"]') !== null), 'compact Inspector is an accessible modal');
  const compactHeight = async height => {
    await page.waitForFunction(height => {
      const box = document.querySelector('[data-testid="rton-inspector-sheet"]')?.getBoundingClientRect();
      return box && Math.abs(box.height - height) <= 10;
    }, height);
    const box = await h.sheet.boundingBox();
    const gap = 844 - box.y - box.height;
    assert.ok(Math.abs(box.x) <= 2 && Math.abs(box.width - 390) <= 2, `Inspector spans compact viewport: ${JSON.stringify(box)}`);
    assert.ok(gap >= 6 && gap <= 16 && box.height <= (844 - 82 - gap) * 0.78 + 2,
      `Inspector is bottom-aligned and capped at 78% of the workspace: ${JSON.stringify(box)}`);
  };
  await compactHeight(492); // legacy Properties size with parsed statistics
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-inspector-properties-tab');
  for (const key of ['Shift+Tab', 'Tab', 'Tab', 'Tab', 'Tab']) {
    await page.keyboard.press(key);
    assert.ok(await h.sheet.evaluate(sheet => sheet.contains(document.activeElement)), `${key} retains focus within Inspector`);
  }
  await page.keyboard.press('Escape');
  await h.sheet.waitFor({ state: 'hidden' });

  await h.open();
  await h.showIndex();
  // The first tab had 11 projected rows; closing the root hides descendants
  // but not their remembered disclosure. The compact sheet shrinks/grows too.
  await compactHeight(247 + 28 * 11);
  await h.toggle(h.row('$'), false);
  await h.row('nested').waitFor({ state: 'hidden' });
  await compactHeight(247 + 28);
  await h.toggle(h.row('$'), true);
  await h.row('nested').waitFor();
  await compactHeight(247 + 28 * 11);
  await h.query.fill('.');
  const longResults = h.index.getByTestId('rton-index-matches');
  await longResults.waitFor();
  await compactHeight((844 - 82 - 12) * 0.78); // long results meet the cap
  assert.ok(await longResults.evaluate(node => node.scrollHeight > node.clientHeight), 'extra results scroll inside the capped sheet');
  await h.query.fill('second_duplicate');
  const match = h.index.getByTestId('rton-index-match').and(h.index.getByRole('button', { name: '$.dup.leaf', exact: true }));
  await match.getByText('second_duplicate', { exact: false }).waitFor();
  await match.click();
  await h.sheet.waitFor({ state: 'hidden' });
  await page.waitForFunction(() => document.activeElement?.closest('[data-testid^="rton-code-editor-"]'));
  assert.ok(await h.editor.evaluate((node, previous) => node === previous, mountedEditor), 'Inspector jump retains the original Editor');
  await page.keyboard.insertText(' ');
  const offset = source.lastIndexOf('"leaf"');
  assert.equal(await h.save(first), source.slice(0, offset) + ' ' + source.slice(offset),
    'the exact caret target lies in the second duplicate branch, after the UTF-16 character');
}

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, acceptDownloads: true });
    page.setDefaultTimeout(15_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await gateTree(page);
    await testTree(page);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()} RTON Inspector: default properties/stats, nested and duplicate disclosure, tab-local tree, stale edit guard, compact focus and exact source jump passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
