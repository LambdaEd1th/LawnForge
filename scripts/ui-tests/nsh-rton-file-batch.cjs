// Validate the recycled file tree and the downloaded batch ZIP on both Web hosts.
const assert = require('node:assert/strict');
const { mkdir, mkdtemp, readFile, rm, writeFile } = require('node:fs/promises');
const { tmpdir } = require('node:os');
const { dirname, join } = require('node:path');
const { inflateRawSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');
const { activeRtonMode, closeRtonFiles, selectRtonMode } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';

function zipEntries(zip) {
  // Inspect the ZIP central directory and each corresponding local record,
  // so an overwritten duplicate cannot satisfy the assertions below.
  const end = zip.length - 22;
  assert.equal(zip.readUInt32LE(end), 0x06054b50);
  const count = zip.readUInt16LE(end + 10);
  let offset = zip.readUInt32LE(end + 16);
  const entries = new Map();
  for (let i = 0; i < count; i++) {
    assert.equal(zip.readUInt32LE(offset), 0x02014b50);
    const method = zip.readUInt16LE(offset + 10);
    const compressed = zip.readUInt32LE(offset + 20);
    const nameLength = zip.readUInt16LE(offset + 28);
    const extraLength = zip.readUInt16LE(offset + 30);
    const commentLength = zip.readUInt16LE(offset + 32);
    const local = zip.readUInt32LE(offset + 42);
    const name = zip.toString('utf8', offset + 46, offset + 46 + nameLength);
    offset += 46 + nameLength + extraLength + commentLength;
    assert.equal(zip.readUInt32LE(local), 0x04034b50);
    assert.ok(method === 0 || method === 8, `ZIP compression method ${method}`);
    const data = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28);
    const bytes = zip.subarray(data, data + compressed);
    assert.ok(!entries.has(name), `unique ZIP path: ${name}`);
    entries.set(name, method === 8 ? inflateRawSync(bytes) : bytes);
  }
  assert.equal(offset, end, 'the entries exactly fill the ZIP central directory');
  return entries;
}

const markers = ['dirty_in_memory_json', 'unopened_toml'];

function outputMarker(format, bytes) {
  const text = bytes.toString('utf8');
  switch (format) {
    case 'json': return JSON.parse(text).source;
    case 'yaml': return /^source:\s*(?:"|')?(\w+)(?:"|')?\s*$/m.exec(text)?.[1];
    case 'toml': return /^source\s*=\s*(['"])(\w+)\1\s*$/m.exec(text)?.[2];
    case 'rton':
      assert.ok(bytes.length > 12, 'the RTON member contains more than just its header and footer');
      assert.equal(bytes.toString('ascii', 0, 4), 'RTON');
      assert.equal(bytes.toString('ascii', bytes.length - 4), 'DONE');
      return markers.find(marker => bytes.includes(marker));
    default: throw new Error(`Unknown format: ${format}`);
  }
}

async function fixture(root) {
  const folder = join(root, 'bundle');
  for (const [relative, contents] of [
    ['nested/level.json', '{"source":"stale_disk_json"}'],
    ['nested/level.toml', 'source = "unopened_toml"\n'],
    ['nested/bad.json', '{"unclosed":'],
    ['nested/deep/keep.yaml', 'source: nested_not_exported\n'],
    ['other/untouched.json', '{"source":"outside_not_exported"}'],
  ]) {
    const filename = join(folder, relative);
    await mkdir(dirname(filename), { recursive: true });
    await writeFile(filename, contents);
  }
  return folder;
}

async function controls(page) {
  const id = name => page.getByTestId(name);
  const app = id('rton-workspace');
  const list = id('rton-files');
  const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
  const button = (scope, name) => scope.getByRole('button', { name, exact: true });
  const file = name => list.getByTestId('rton-file-row').filter({ has: button(page, name) });
  const folder = path => list.getByTestId('rton-file-folder').filter({ has: button(page, path) });
  const strip = id('rton-tab-strip');
  const tab = name => strip.getByRole('tab', { name, exact: typeof name === 'string' });
  const editing = marker => editor.getByText(new RegExp(marker)).waitFor();
  const status = text => id('rton-files-batch-status').filter({ hasText: text }).waitFor();
  const replaceText = async text => {
    await editor.click({ position: { x: 120, y: 13 } });
    const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${modifier}+a`);
    await page.keyboard.insertText(text);
  };
  const pick = async (trigger, files) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles(files);
    await list.waitFor();
  };
  const reopen = async () => {
    await id('rton-toggle-files').click();
    await list.waitFor();
  };
  const close = () => closeRtonFiles(page);
  const selectCount = count => id('rton-files-selection').filter({ hasText: new RegExp(`selected ${count}\\b`, 'i') }).waitFor();
  await page.goto(url);
  const toggle = id('lawnforge-nav-toggle');
  await toggle.waitFor();
  if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
  await button(id('lawnforge-sidebar'), 'RTON Editor').click();
  return { id, app, list, editor, file, folder, strip, tab, editing, replaceText, status, pick, reopen, close, selectCount, button };
}

async function gateBatchWorker(page) {
  await page.addInitScript(() => {
    const gate = window.rtonBatchTest = { pause: false, pushes: 0, terminated: 0 };
    const heldWorkers = new WeakSet();
    const post = Worker.prototype.postMessage;
    const terminate = Worker.prototype.terminate;
    Worker.prototype.postMessage = function (message, ...transfer) {
      // Restrict the gate to this workflow; neither editor loading nor the
      // automatic Inspector worker should be blocked in the test.
      if (gate.pause && message.kind === 'batch-zip-push') {
        heldWorkers.add(this);
        gate.pushes++;
        return;
      }
      return post.call(this, message, ...transfer);
    };
    Worker.prototype.terminate = function () {
      if (heldWorkers.delete(this)) gate.terminated++;
      return terminate.call(this);
    };
  });
}

async function recycler(page) {
  const h = await controls(page);
  const name = i => `file-${String(i).padStart(3, '0')}.json`;
  const marker = i => `recycler_source_${i}`;
  const n = 112;
  const files = Array.from({ length: n }, (_, index) => {
    const i = n - 1 - index;
    return { name: name(i), mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({ marker: marker(i) })) };
  });
  await h.pick(h.app.getByTestId('rton-open-empty'), files);
  const first = h.file(name(0));
  const last = h.file(name(n - 1));
  await first.waitFor();
  assert.equal(await last.count(), 0, 'the last file starts outside the mounted window');
  const rows = h.list.getByTestId('rton-file-row');
  assert.ok(await rows.count() < n / 2, 'only a bounded virtual window is rendered');
  assert.ok(await h.list.evaluate(el => {
    const viewport = [...el.querySelectorAll('*')].find(node =>
      /^(auto|scroll)$/.test(getComputedStyle(node).overflowY) && node.scrollHeight > node.clientHeight);
    if (!viewport) return false;
    viewport.scrollTop = viewport.scrollHeight;
    return viewport.scrollTop > 0;
  }), 'the File List itself scrolls to offscreen files');
  await last.waitFor();
  await first.waitFor({ state: 'detached' });
  assert.ok(await rows.count() < n / 2, 'scrolling does not mount the rest of the tree');
  await last.getByTestId('rton-file-open-row').click();
  await h.close();
  await h.tab(name(n - 1)).waitFor();
  await h.editing(marker(n - 1));
  assert.equal(await h.strip.getByRole('tab').count(), 1, 'recycled selection opens only the file that was clicked');
  // The active file is far outside the initial window. Neither opening the
  // dock nor opening the mobile sheet should require another manual scroll.
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 844 });
    await h.reopen();
    await page.waitForFunction(name => {
      const rail = document.querySelector('[data-testid="rton-files-rail"]')?.getBoundingClientRect();
      const row = Array.from(document.querySelectorAll('[data-testid="rton-file-row"]'))
        .find(node => node.textContent.includes(name))?.getBoundingClientRect();
      return rail && row && row.top >= rail.top && row.bottom <= rail.bottom;
    }, name(n - 1));
    await h.close();
  }
}

async function resizablePanels(page) {
  const h = await controls(page);
  const file = 'garden.json';
  const files = h.id('rton-file-dock');
  const inspector = h.id('rton-inspector-dock');
  const middle = h.id('rton-workspace-card');
  const left = h.id('rton-files-splitter');
  const right = h.id('rton-inspector-splitter');
  const toggle = h.id('rton-toggle-files');
  const query = h.id('rton-file-search').getByRole('textbox');
  const sheet = h.id('rton-file-sheet');
  const checkWidth = (id, width) => page.waitForFunction(({ id, width }) => {
    const box = document.querySelector(`[data-testid="rton-${id}"]`)?.getBoundingClientRect();
    return box && Math.abs(box.width - width) < 1;
  }, { id, width });
  const drag = async (handle, dx) => {
    const box = await handle.boundingBox();
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y, { steps: 10 });
    await page.mouse.up();
  };
  await h.pick(h.id('rton-open-empty'), [file, 'plants.json'].map(name => ({
    name, mimeType: 'application/json', buffer: Buffer.from('{"title":"garden_marker"}'),
  })));
  await files.waitFor();
  assert.equal(await sheet.count(), 0);
  assert.equal(await files.evaluate(el => !!el.closest('[aria-modal="true"]')), false);
  const select = h.file(file).getByTestId('rton-file-select');
  await select.hover();
  const target = await select.boundingBox();
  assert.deepEqual([target.width, target.height], [18, 18], 'the visible mark stays compact');
  // Press in the padding outside the painted check, close to the open button.
  await page.mouse.click(target.x + target.width / 2 + 14, target.y + target.height / 2);
  await select.and(page.locator('[aria-checked="true"]')).waitFor();
  assert.equal(await h.editor.count(), 0, 'selection does not open the file');
  await h.file(file).getByTestId('rton-file-open-row').click();
  await h.editing('garden_marker');
  await inspector.waitFor();
  await query.fill('garden');
  await h.selectCount(1);
  await h.replaceText('{"title":"changed_marker"}');
  await h.editing('changed_marker');
  await h.id('rton-file-dirty-mark').waitFor();
  const original = await h.editor.elementHandle();
  const [a, center, b] = await Promise.all([files, middle, inspector].map(item => item.boundingBox()));
  assert.ok(a.x + a.width < center.x && center.x + center.width < b.x);
  await drag(left, 64);
  await checkWidth('file-dock', a.width + 64);
  await checkWidth('inspector-dock', b.width);
  await drag(right, -48);
  await checkWidth('inspector-dock', b.width + 48);
  await checkWidth('workspace-card', center.width - 112);
  assert.deepEqual(await page.evaluate(() => ['files', 'inspector'].map(
    name => Number(localStorage.getItem(`rton-editor-${name}-width`)),
  )), [a.width + 64, b.width + 48]);
  await toggle.click();
  await files.waitFor({ state: 'hidden' });
  assert.equal(await toggle.getAttribute('aria-pressed'), 'false');
  await h.reopen();
  await checkWidth('file-dock', a.width + 64);
  await page.setViewportSize({ width: 1040, height: 780 });
  // Both panels reach their space constraints at this width.
  await checkWidth('workspace-card', 360);
  await checkWidth('file-dock', 280);
  await page.setViewportSize({ width: 390, height: 844 });
  await files.waitFor({ state: 'hidden' });
  assert.equal(await sheet.count(), 0, 'shrinking the editor does not launch a modal');
  await toggle.click();
  await sheet.waitFor();
  assert.equal(await query.inputValue(), 'garden');
  await page.setViewportSize({ width: 1440, height: 960 });
  await sheet.waitFor({ state: 'hidden' });
  // Returning to a desktop viewport reopens the app navigation. Restore
  // the initial workspace width before checking the saved panel sizes.
  const nav = h.id('lawnforge-nav-toggle');
  if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
  await h.id('lawnforge-sidebar').waitFor({ state: 'hidden' });
  await checkWidth('file-dock', a.width + 64);
  await checkWidth('inspector-dock', b.width + 48);
  assert.equal(await h.list.count(), 1);
  assert.equal(await query.inputValue(), 'garden');
  assert.ok(await h.file(file).getByTestId('rton-file-select').isChecked());
  assert.ok(await h.editor.evaluate((node, prev) => node === prev, original), 'the editor stays mounted');
  await original.dispose();
  await h.editing('changed_marker');
  await h.id('rton-history-undo').click();
  await h.editing('garden_marker');
  await left.press('ArrowRight');
  await checkWidth('file-dock', a.width + 80);
  await right.press('ArrowRight');
  await checkWidth('inspector-dock', b.width + 32);
  await left.press('Enter');
  await right.press('Enter');
  await checkWidth('file-dock', a.width);
  await checkWidth('inspector-dock', b.width);
}

async function responsiveFileSheet(page) {
  await page.setViewportSize({ width: 960, height: 960 });
  const h = await controls(page);
  const sheet = h.id('rton-file-sheet');
  const grabber = h.id('rton-file-sheet-grabber');
  const backdrop = h.id('rton-file-sheet-backdrop');
  const first = 'compact-first.json';
  const second = 'compact-second.json';
  // A short list can be smaller than the sheet height cap. Use enough
  // entries to exercise the capped sheet as well as real list filtering.
  const files = [first, second, ...Array.from({ length: 22 }, (_, i) => `compact-z-${i}.json`)];
  await h.pick(h.app.getByTestId('rton-open-empty'), files.map((name, i) => ({
    name, mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({ source: `compact_marker_${i}` })),
  })));
  await h.file(first).waitFor();
  await h.file(second).waitFor();
  await sheet.waitFor();
  assert.ok(await sheet.evaluate(el => el.closest('[aria-modal="true"]') !== null), 'File List is an accessible modal');

  const near = (actual, expected, tolerance, message) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${message}: expected ${expected}±${tolerance}, got ${actual}`);
  };
  const geometry = async compact => {
    // The window width signal updates on the next frame; wait for the sheet
    // to reach its final in-viewport position before measuring tolerances.
    await page.waitForFunction(compact => {
      const sheet = document.querySelector('[data-testid="rton-file-sheet"]');
      const box = sheet?.getBoundingClientRect();
      const gap = innerHeight - box?.bottom;
      return box && Math.abs(box.width - (compact ? innerWidth : 390)) <= 2
        && Math.abs(box.left) <= 2 && gap >= 6 && gap <= 16
        && (compact ? box.top > 200 : box.top < 120);
    }, compact);
    const box = await sheet.boundingBox();
    const viewport = page.viewportSize();
    near(box.x, 0, 2, 'sheet reaches the left edge');
    near(box.width, compact ? viewport.width : 390, 2, 'sheet width');
    const gap = viewport.height - box.y - box.height;
    assert.ok(gap >= 6 && gap <= 16, `sheet follows the bottom workspace edge; gap ${gap}`);
    if (compact) {
      // The compact file sheet is capped at min(78% of its workspace, 640px).
      near(box.height, Math.min((viewport.height - 82 - gap) * 0.78, 640), 8, 'compact bottom sheet height');
    } else {
      near(box.y, 88, 4, 'desktop side sheet begins below the topbar');
    }
  };
  await geometry(false);
  assert.equal(await grabber.count(), 0, 'desktop side sheet has no bottom grabber');
  await page.setViewportSize({ width: 390, height: 844 });
  await grabber.waitFor();
  await geometry(true);

  const search = h.id('rton-file-search').getByRole('textbox');
  await search.fill(second.toUpperCase());
  await h.file(first).waitFor({ state: 'hidden' });
  await h.file(second).getByTestId('rton-file-open-row').click();
  await backdrop.click({ position: { x: 20, y: 20 } });
  await sheet.waitFor({ state: 'hidden' });
  await h.tab(second).waitFor();
  await h.editing('compact_marker_1');
  assert.equal(await h.strip.getByRole('tab').count(), 1, 'compact filtering opens only the chosen row');

  await h.reopen();
  assert.equal(await search.inputValue(), second.toUpperCase(), 'reopening does not clear the search');
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'rton-files-select-all');
  await search.click();
  assert.ok(await search.evaluate(el => document.activeElement === el), 'Escape is tested from the search field');
  await page.keyboard.press('Escape');
  await sheet.waitFor({ state: 'hidden' });
  await h.editing('compact_marker_1');
}

async function dirtyRemoval(page) {
  const h = await controls(page);
  const name = 'untitled-1.json';
  const marker = 'kept_until_discard';
  const sheet = h.id('rton-file-sheet').or(h.id('rton-file-dock'));
  const row = h.file(name);
  const select = row.getByTestId('rton-file-select');
  const confirm = h.id('rton-files-remove-confirm');
  const close = 'rton-files-remove-close';
  const cancel = 'rton-files-remove-cancel';
  const discard = 'rton-files-remove-discard';
  const focus = async testId => {
    try {
      await page.waitForFunction(id => Boolean(document.activeElement?.closest(`[data-testid="${id}"]`)), testId);
    } catch (cause) {
      const active = await page.evaluate(() => document.activeElement?.closest('[data-testid]')?.getAttribute('data-testid'));
      throw new Error(`Expected confirmation focus on ${testId}, found ${active ?? 'no tested control'}`, { cause });
    }
  };

  await h.id('rton-new-menu').click();
  await h.id('rton-new-json').click();
  await h.tab(name).waitFor();
  await h.replaceText(`{"value":"${marker}"}`);
  await h.editing(marker);
  await h.reopen();
  await select.click();
  await h.selectCount(1);

  const openConfirm = async () => {
    await row.getByTestId('rton-file-remove').click();
    await confirm.waitFor();
    await focus(cancel);
  };
  await openConfirm();
  assert.ok(await confirm.evaluate(node => node.closest('[role="alertdialog"][aria-modal="true"]') !== null),
    'the nested removal warning is an accessible modal');

  // Test both wraps. Tab must never reach the parent File List controls
  // while the confirmation is open, and its first focused action is safe.
  for (const [key, target] of [['Tab', discard], ['Tab', close], ['Tab', cancel],
    ['Shift+Tab', close], ['Shift+Tab', discard], ['Shift+Tab', cancel]]) {
    await page.keyboard.press(key);
    await focus(target);
  }

  const dismissals = [
    ['Escape', () => page.keyboard.press('Escape')],
    ['X', () => h.id(close).click()],
    ['backdrop', () => h.id('rton-files-remove-backdrop').click({ position: { x: 20, y: 20 } })],
    ['Enter on initial Cancel', () => page.keyboard.press('Enter')],
  ];
  for (const [path, dismiss] of dismissals) {
    await dismiss();
    await confirm.waitFor({ state: 'hidden' });
    assert.ok(await sheet.isVisible(), `${path}: the parent File List stays open`);
    await row.waitFor();
    assert.ok(await select.isChecked(), `${path}: the row remains selected`);
    await h.selectCount(1);
    await h.id('rton-tab-1').waitFor();
    await h.editing(marker);
    await openConfirm();
  }

  await h.id(discard).click();
  await confirm.waitFor({ state: 'hidden' });
  await row.waitFor({ state: 'hidden' });
  await h.id('rton-tab-1').waitFor({ state: 'hidden' });
  await h.editor.waitFor({ state: 'hidden' });
  await h.selectCount(0);
  assert.ok(await sheet.isVisible(), 'discard removes the document without closing the File List');
}

async function batch(page, directory) {
  await gateBatchWorker(page);
  let downloads = 0;
  page.on('download', () => downloads++);
  const h = await controls(page);
  const active = /(?:^|\/)level\.json$/;
  const other = /(?:^|\/)level\.toml$/;
  const bad = /(?:^|\/)bad\.json$/;
  await h.pick(h.id('rton-open-folder-empty'), directory);

  const nested = h.folder('bundle/nested');
  const deep = h.folder('bundle/nested/deep');
  const keep = h.file('keep.yaml');
  const fileSelect = name => h.file(name).getByTestId('rton-file-select');
  const search = h.id('rton-file-search').getByRole('textbox');
  await h.folder('bundle').waitFor();
  await deep.waitFor();
  await keep.waitFor();
  assert.equal(await h.id('rton-files-batch-status').count(), 0, 'staging files does not add a batch footer');
  assert.equal(await h.id('rton-files').getAttribute('role'), 'tree');
  const selectedTabs = h.strip.locator('[role="tab"][aria-selected="true"]');
  const activeTabBeforeChecks = await selectedTabs.count();
  await nested.getByTestId('rton-file-collapse').click();
  await deep.waitFor({ state: 'hidden' });
  await keep.waitFor({ state: 'hidden' });
  assert.equal(await nested.evaluate(el => el.closest('[role="treeitem"]').getAttribute('aria-expanded')), 'false');
  await nested.getByTestId('rton-file-subtree-select').click();
  await h.selectCount(4);
  assert.equal(await selectedTabs.count(), activeTabBeforeChecks, 'selecting a branch does not open a file');
  await nested.getByTestId('rton-file-collapse').click();
  await keep.waitFor();
  assert.ok(await fileSelect('keep.yaml').isChecked(), 'a collapsed folder selects even its deeper descendants');
  assert.equal(await fileSelect('untouched.json').isChecked(), false, 'folder selection stays within its subtree');

  await search.fill('UNTOUCHED.JSON');
  await h.file('untouched.json').waitFor();
  await h.file('level.json').waitFor({ state: 'hidden' });
  await h.id('rton-files-select-all').click();
  await h.selectCount(5);
  await h.id('rton-files-select-none').click();
  await h.selectCount(4);
  await search.fill('keep.yaml');
  await keep.waitFor();
  await h.id('rton-files-select-none').click();
  await h.selectCount(3);
  await search.fill('');
  await h.file('level.json').waitFor();
  assert.ok(await fileSelect('level.json').isChecked());
  assert.ok(await fileSelect('level.toml').isChecked());
  assert.ok(await fileSelect('bad.json').isChecked());
  assert.equal(await fileSelect('keep.yaml').isChecked(), false, 'clearing the filter preserves the scoped exclusion');
  assert.equal(await nested.getByTestId('rton-file-subtree-select').getAttribute('aria-checked'), 'mixed');

  await h.file('level.json').getByTestId('rton-file-open-row').click();
  await h.close();
  await h.tab(active).waitFor();
  await h.editing('stale_disk_json');
  await h.replaceText('{"source":"dirty_in_memory_json"}');
  await h.editing('dirty_in_memory_json');
  await h.reopen();
  await h.selectCount(3);

  const exportButton = format => h.id(`rton-files-export-${format}`);
  const exportArchive = async format => {
    const pending = page.waitForEvent('download');
    await exportButton(format).click();
    const download = await pending;
    assert.match(download.suggestedFilename(), new RegExp(`^rton-editor-${format}-\\d+\\.zip$`));
    const entries = zipEntries(await readFile(await download.path()));
    assert.deepEqual([...entries.keys()].sort(), [`bundle/nested/level-2.${format}`, `bundle/nested/level.${format}`]);
    assert.deepEqual([...entries.values()].map(bytes => outputMarker(format, bytes)).sort(), markers);
    await h.status(`Exported 2 ${format.toUpperCase()} files, 1 failed`);
    return entries;
  };
  const entries = await exportArchive('json');

  await page.evaluate(() => { window.rtonBatchTest.pause = true; });
  await exportButton('json').click();
  await page.waitForFunction(() => window.rtonBatchTest.pushes > 0);
  await h.id('rton-files-cancel-export').click();
  await page.waitForFunction(() => window.rtonBatchTest.terminated === 1);
  await h.status('Export cancelled');
  await h.selectCount(3);
  assert.equal(downloads, 1, 'cancelling the in-flight export does not download a partial ZIP');

  await page.evaluate(() => { window.rtonBatchTest.pause = false; });
  const repeated = await exportArchive('json');
  assert.deepEqual(repeated, entries, 'cancelling leaves file sources and selection available for another export');
  for (const format of ['rton', 'yaml', 'toml']) await exportArchive(format);
  await h.close();
  assert.equal(await h.tab(other).count(), 0, 'unopened inputs are exported without creating tabs');
  assert.equal(await h.tab(bad).count(), 0, 'the invalid member is skipped without opening it');
}

async function editedBinary(page) {
  const h = await controls(page);
  // Standard RTON. Preserve i64(1), f32(0.1) and a parent-first raw RTID.
  // Only the last boolean should change during the trip through JSON.
  const source = Buffer.from(
    '52544f4e01000000' + '9001694401' + '90016622cdcccc3d' +
    '90017283030404426f6f6b04044c656166' + '90016200ff444f4e45', 'hex');
  const name = 'widths.rton';
  await h.pick(h.id('rton-open-empty'), { name, mimeType: 'application/octet-stream', buffer: source });
  await h.file(name).getByTestId('rton-file-open-row').click();
  await h.close();
  await selectRtonMode(page, 'json');
  await activeRtonMode(page, 'json');
  await h.editing('Leaf@Book');
  await h.replaceText('{"i":1,"f":0.1,"r":"RTID(Leaf@Book)","b":true}');
  await h.editing('true');

  const expected = Buffer.from(source);
  expected[expected.length - 6] = 1;
  const download = async control => {
    const pending = page.waitForEvent('download');
    await h.id(control).click();
    return readFile(await (await pending).path());
  };
  await h.id('rton-export-menu').click();
  assert.deepEqual(await download('rton-download-binary'), expected);
  await h.reopen();
  await h.id('rton-files-select-all').click();
  await h.selectCount(1);
  const files = zipEntries(await download('rton-files-export-rton'));
  assert.deepEqual([...files.values()], [expected]);
}

async function check(engine, directory) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    for (const [feature, verify] of [
      ['large recycled list', recycler], ['folder selection, four partial ZIP formats and cancellation', page => batch(page, directory)],
      ['binary field types through edited JSON, single and ZIP exports', editedBinary],
      ['non-modal resizable panels and responsive handoff', resizablePanels],
      ['side/bottom sheet and filtered opening', responsiveFileSheet],
      ['docked dirty-removal confirmation', dirtyRemoval],
      ['nested dirty-removal confirmation, safe dismissal and explicit discard', async page => {
        await page.setViewportSize({ width: 960, height: 960 });
        await dirtyRemoval(page);
      }],
    ]) {
      const page = await browser.newPage({
        locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, acceptDownloads: true,
      });
      page.setDefaultTimeout(15_000);
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      try {
        await verify(page);
        assert.deepEqual(errors, []);
        console.log(`${engine.name()} RTON File List: ${feature} passed`);
      } finally {
        await page.close();
      }
    }
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  const root = await mkdtemp(join(tmpdir(), 'nsh-rton-file-batch-'));
  try {
    const directory = await fixture(root);
    for (const engine of engines) await check(engine, directory);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
