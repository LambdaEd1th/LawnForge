// Generate fixtures:
// NSH_ARCHIVE_FIXTURE_DIR="$PWD/target/nsh-archive-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test -p lawnforge --lib write_archive_fixtures_when_requested
const assert = require('node:assert/strict');
const { access, readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { inflateRawSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');
const { selectRtonMode } = require('./rton-mode.cjs');
const { copyConverterLogs } = require('./converter-logs.cjs');
const { readPngBytes } = require('./rsb/images.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const dir = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const path = name => resolve(dir, name);
const payload = (name, buffer) => ({ name, buffer: Buffer.from(buffer), mimeType: 'application/octet-stream' });
const changed = Buffer.from('updated data from NSH\n');
const privateSaveError = '/test-only/private/archives/pak-save-error';

function zipEntries(zip) {
  const result = new Map();
  let offset = 0;
  while (offset + 30 <= zip.length && zip.readUInt32LE(offset) === 0x04034b50) {
    const flags = zip.readUInt16LE(offset + 6);
    const method = zip.readUInt16LE(offset + 8);
    const compressed = zip.readUInt32LE(offset + 18);
    const nameLength = zip.readUInt16LE(offset + 26);
    const extraLength = zip.readUInt16LE(offset + 28);
    const name = zip.subarray(offset + 30, offset + 30 + nameLength).toString();
    offset += 30 + nameLength + extraLength;
    assert.equal(flags & 8, 0, 'exports use a seekable ZIP writer');
    assert.ok(method === 0 || method === 8, `ZIP method ${method}`);
    const bytes = zip.subarray(offset, offset + compressed);
    result.set(name, method === 8 ? inflateRawSync(bytes) : bytes);
    offset += compressed;
  }
  return result;
}

function controls(page, engine, workspace) {
  const app = page.getByTestId(workspace);
  const id = name => app.getByTestId(name);
  const button = (name, scope = app) => scope.getByRole('button', { name, exact: true });
  const tab = name => app.getByRole('tab', { name, exact: true });
  const inspector = id('archive-inspector');
  const search = id('archive-search').locator('input');
  const status = id('archive-status');
  const dialog = page.getByTestId('archive-edit-dialog').or(id('archive-settings-panel'));
  const blank = id('archive-list-blank');
  const menu = page.getByRole('menu');
  const item = name => menu.getByRole('menuitem', { name, exact: true });
  const row = (name, directory = false) => id(directory ? 'archive-directory-row' : 'archive-file-row').and(button(name));
  const enter = name => row(name, true).dblclick();
  const route = async name => {
    const sidebar = page.getByTestId('lawnforge-sidebar');
    const toggle = page.getByTestId('lawnforge-nav-toggle');
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await button(name, sidebar).click();
  };
  const pick = async (trigger, files) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles(files);
  };
  const download = async (trigger, name) => {
    const pending = page.waitForEvent('download');
    await trigger.click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    return readFile(await file.path());
  };
  const save = name => download(id('archive-quick-save'), name);
  const select = async (label, value, scope = dialog) => {
    await scope.getByRole('combobox', { name: label, exact: true }).click();
    await page.getByRole('option', { name: value, exact: true }).click();
  };
  const submit = async (name = '应用', closes = true) => {
    await button(name, dialog).click();
    if (closes) await dialog.waitFor({ state: 'hidden' });
  };
  const capture = async name => {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${engine}-${name}.png`), animations: 'disabled' });
  };
  const expectEmpty = async () => {
    const opener = id('archive-open');
    await opener.waitFor();
    assert.equal(await status.count(), 0, 'the initial card has no status bar');
    assert.equal(await id('archive-idle-status').count(), 0);
    const [add, card] = await Promise.all([opener.boundingBox(), id('archive-workspace-card').boundingBox()]);
    assert.ok(add && card && add.y >= card.y && add.y + add.height < card.y + card.height, 'the launcher contains the file picker');
    assert.equal(await id('archive-open-tab').count(), 0);
  };
  return { page, app, id, button, tab, inspector, search, status, dialog, blank, menu, item, row,
    enter, route, pick, download, save, select, submit, capture, expectEmpty };
}

async function directoryTree(h, name) {
  const tree = h.id('archive-native-tree').and(h.app.getByRole('tree', { name: '归档目录', exact: true }));
  const root = tree.getByRole('treeitem', { name: '归档根目录', exact: true });
  const folder = tree.getByRole('treeitem', { name, exact: true });
  const toggle = root.getByTestId('archive-directory-toggle');
  const crumb = h.id('archive-breadcrumb').getByRole('button', { name, exact: true });

  await folder.getByRole('button', { name, exact: true }).click();
  await crumb.waitFor();
  assert.equal(await root.getAttribute('aria-expanded'), 'true');
  assert.equal(await toggle.getAttribute('aria-expanded'), 'true');

  // Collapsing and reopening a directory never changes the active path.
  await toggle.click();
  await folder.waitFor({ state: 'hidden' });
  assert.equal(await root.getAttribute('aria-expanded'), 'false');
  assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
  await crumb.waitFor();
  await toggle.click();
  await folder.waitFor();
  assert.equal(await root.getAttribute('aria-expanded'), 'true');
  assert.equal(await toggle.getAttribute('aria-expanded'), 'true');
  await crumb.waitFor();

  await root.getByRole('button', { name: '归档根目录', exact: true }).click();
  await crumb.waitFor({ state: 'hidden' });
}

async function checkActions(h, kind, narrow = false) {
  for (const key of ['open-tab', 'quick-check', 'quick-save', 'quick-properties', 'add-files', 'extract']) {
    const action = h.id('archive-' + key);
    assert.equal(await action.count(), 1, kind + ' has one ' + key);
    await action.click({ trial: true });
  }
  assert.equal(await h.id('archive-create-folder').count(), 0);
  for (const key of ['folders', 'details']) {
    const toggle = h.id('archive-toggle-' + key);
    if (narrow) assert.equal(await toggle.count(), 0);
    else assert.equal(await toggle.getAttribute('aria-pressed'), 'true');
  }
  if (narrow) {
    for (const [key, pane] of [['folders', 'directories'], ['properties', 'inspector'], ['entries', 'file-table']]) {
      await h.id('archive-show-' + key).click();
      await h.id('archive-' + pane).waitFor();
    }
  }
}

async function workspaceLayout(h, kind, { widths = [], tree = true, inspector = true } = {}) {
  const grid = h.id('archive-browser-grid');
  await grid.waitFor();
  await h.id('archive-file-table').waitFor();
  await h.id('archive-directories').waitFor({ state: tree ? 'visible' : 'hidden' });
  await h.inspector.waitFor({ state: inspector ? 'visible' : 'hidden' });
  await h.id('archive-summary').waitFor();
  if (widths[0] != null) {
    // Wait for the workspace width to settle after resizing.
    await h.page.waitForFunction(expected => {
      const node = document.querySelector('[data-testid="archive-browser-grid"]');
      if (!node) return false;
      const width = node.getBoundingClientRect().width;
      const previous = node.archiveTestFrame;
      const stable = Math.abs(width - expected) <= 0.5 && previous?.expected === expected && Math.abs(width - previous.width) <= 0.1;
      node.archiveTestFrame = { expected, width, frames: stable ? previous.frames + 1 : 0 };
      return node.archiveTestFrame.frames >= 3;
    }, widths[0]);
  }
  const [outer, directory, fileTable, properties, summary] = await h.id('archive-workspace-card').evaluate(card => {
    const rect = node => node?.getBoundingClientRect().toJSON();
    const box = id => rect(card.querySelector(`[data-testid="${id}"]`));
    return [box('archive-browser-grid'), box('archive-directories'), box('archive-file-table'),
      box('archive-inspector'), box('archive-summary')];
  });
  const near = (actual, expected, name) => assert.ok(Math.abs(actual - expected) <= 2,
    `${kind} ${name}: got ${actual}, expected ${expected}`);
  for (const [index, rect] of [outer, directory, fileTable, properties].entries()) {
    if (widths[index] != null) near(rect.width, widths[index], `pane ${index} width`);
  }
  const panes = [directory, fileTable, properties].filter(Boolean);
  for (const [index, pane] of panes.entries()) {
    near(pane.y, outer.y, 'panes form one row');
    if (index) near(pane.x - (panes[index - 1].x + panes[index - 1].width), 12, 'pane divider');
  }
  near(summary.width, outer.width, 'archive commands span the full board');
  near(summary.height, tree ? 68 : 62, 'document header adapts to available width');
  near(outer.y - summary.bottom, tree ? 9 : 60, 'compact pane switcher space');
  if (tree && inspector) {
    assert.ok(directory.width >= 174 && properties.width >= 238 && fileTable.width >= 316);
    near(properties.x + properties.width, outer.x + outer.width, 'last pane ends inside the frame');
  }
}

async function renameSearchResult(h, from, to) {
  await h.search.fill(from);
  await h.row(from).click({ button: 'right' });
  await h.item('重命名').click();
  await h.dialog.getByRole('textbox', { name: '新名称', exact: true }).fill(to);
  await h.submit();
  await h.row(to).waitFor();
  assert.equal(await h.search.inputValue(), '');
  assert.equal(await h.row(to).getAttribute('aria-pressed'), 'true');
}

async function pakSelection(h) {
  assert.equal(await h.id('archive-grid-mode').or(h.id('archive-list-mode')).count(), 0);
  const master = h.id('archive-select-all');
  const folder = h.row('assets', true);
  const check = folder.getByTestId('archive-row-check');
  assert.equal(await check.getAttribute('aria-label'), '选择 assets');
  await check.press('Enter');
  assert.equal(await check.getAttribute('aria-checked'), 'true');
  assert.equal(await master.getAttribute('aria-checked'), 'mixed');
  await check.press('Space');
  assert.equal(await master.getAttribute('aria-checked'), 'false');
  await folder.press('Enter');
  await h.row('config.txt').waitFor();
  await h.id('archive-breadcrumb').getByRole('button', { name: 'sample.pak' }).click();

  await h.search.fill('.');
  await h.row('config.txt').click();
  await h.row('sample.rton').click({ modifiers: ['Shift'] });
  assert.equal(await master.getAttribute('aria-checked'), 'true');
  await h.row('sample.rton').click({ modifiers: ['ControlOrMeta'] });
  await h.id('archive-selection-count').getByText('已选 2 项').waitFor();
  await h.row('config.txt').click({ button: 'right' });
  assert.ok(await h.item('重命名').isDisabled());
  assert.ok(await h.item('文本预览').isDisabled());
  assert.ok(await h.item('Hex 预览').isDisabled());
  const files = zipEntries(await h.download(h.item('提取'), 'sample-extracted.zip'));
  assert.deepEqual([...files], [
    ['assets/config.txt', Buffer.from('original config')],
    ['assets_extra/keep.txt', Buffer.from('separate directory')],
  ]);
  await h.id('archive-delete-selected').click();
  await h.dialog.getByText(/所选的 2 项/).waitFor();
  await h.submit('取消');
  await h.id('archive-multi-inspector').waitFor();
  await h.row('keep.txt').press('Control+a');
  assert.equal(await master.getAttribute('aria-checked'), 'true');
  await h.row('keep.txt').press('Escape');
  assert.equal(await master.getAttribute('aria-checked'), 'false');
  await h.id('archive-clear-search').click();
  assert.equal(await h.search.inputValue(), '');

  // Save and reopen a copy to verify a filtered, non-contiguous deletion.
  await h.pick(h.id('archive-open-tab'), payload('batch.pak', await readFile(path('sample.pak'))));
  await h.tab('batch.pak').waitFor();
  await renameSearchResult(h, 'config.txt', 'draft.txt');
  const renamed = zipEntries(await h.download(h.id('archive-extract'), 'batch-extracted.zip'));
  assert.deepEqual([...renamed.keys()], ['assets/draft.txt']);
  await h.search.fill('.txt');
  await h.row('keep.txt').waitFor();
  await master.click();
  await h.id('archive-delete-selected').click();
  await h.submit('删除');
  const saved = await h.save('batch.pak');
  await h.button('关闭 batch.pak').click();
  await h.pick(h.id('archive-open-tab'), payload('saved.pak', saved));
  await h.tab('saved.pak').waitFor();
  assert.deepEqual([...zipEntries(await h.download(h.id('archive-extract'), 'saved-extracted.zip')).keys()],
    ['assets/sample.rton']);
  await h.button('关闭 saved.pak').click();
}

async function checkEditedText(page, h, name) {
  await h.row(name).press('Enter');
  await page.getByTestId('archive-text-preview').getByText(changed.toString().trim()).waitFor();
  await page.getByTestId('rsb-preview-close').click();
  await page.getByTestId('rsb-preview-dialog').waitFor({ state: 'hidden' });
  await h.id('archive-dirty-tab').waitFor();
  assert.equal(await h.row(name).getAttribute('aria-pressed'), 'true');
}

async function pak(page, h) {
  await h.route('PAK Archive');
  await h.id('archive-open').waitFor();
  await h.expectEmpty();
  await h.capture('pak-empty');
  await h.pick(h.id('archive-open'), [path('sample.pak')]);
  await h.tab('sample.pak').waitFor();
  await pakSelection(h);
  const properties = h.id('pak-archive-properties');
  await properties.getByText('PC XOR · Raw', { exact: true }).waitFor();
  await properties.getByText('路径分隔符', { exact: true }).waitFor();
  assert.equal(await h.inspector.getByText(/^(最大的文件|文件|条目|输出格式|输出压缩级别)$/).count(), 0);
  assert.equal(await h.inspector.getByText(/sample\.rton|config\.txt|keep\.txt/).count(), 0);
  await h.capture('pak-properties');
  await workspaceLayout(h, 'PAK', { widths: [1396, 251, 786, 335] });
  await h.id('archive-quick-check').click();
  await h.status.getByText('sample.pak 已通过结构与元数据校验', { exact: true }).waitFor();
  await checkActions(h, 'PAK');
  const treeToggle = h.id('archive-toggle-folders');
  assert.equal(await treeToggle.getAttribute('aria-pressed'), 'true');
  await treeToggle.click();
  await h.id('archive-native-tree').waitFor({ state: 'hidden' });
  assert.equal(await treeToggle.getAttribute('aria-pressed'), 'false');
  await treeToggle.click();
  await h.id('archive-native-tree').waitFor();
  assert.equal(await treeToggle.getAttribute('aria-pressed'), 'true');
  const details = h.id('archive-toggle-details');
  await details.click();
  await h.inspector.waitFor({ state: 'hidden' });
  assert.equal(await details.getAttribute('aria-pressed'), 'false');
  await details.click();
  await h.inspector.waitFor();
  await page.setViewportSize({ width: 980, height: 844 });
  await page.waitForFunction(() => Math.abs(document.querySelector('[data-testid="pak-workspace"]').getBoundingClientRect().width - 980) <= 1);
  await workspaceLayout(h, 'PAK', {});
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="pak-workspace"]').getBoundingClientRect().width <= 390);
  await workspaceLayout(h, 'PAK', { widths: [386,null,386], tree:false, inspector:false });
  await checkActions(h, 'PAK', true);
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => document.querySelector('[data-testid="pak-workspace"]').getBoundingClientRect().width > 800);
  await directoryTree(h, 'assets');
  await h.enter('assets');
  await h.row('config.txt').click();
  await h.inspector.getByText('1970-01-01 00:00:00', { exact: true }).waitFor();
  await h.capture('pak-loaded');

  // The row menu must operate on the right-clicked file, not an old selection.
  await h.row('sample.rton').click();
  await h.inspector.getByText('assets/sample.rton', { exact: true }).waitFor();
  await h.row('config.txt').click({ button: 'right' });
  await h.inspector.getByText('assets/config.txt', { exact: true }).waitFor();
  assert.equal(await h.menu.count(), 1, 'context click on a row does not also open the blank menu');
  assert.equal(await h.item('新建文件夹').count(), 0);
  await h.item('重命名').click();
  await h.dialog.getByRole('textbox', { name: '新名称', exact: true }).fill('renamed.txt');
  await h.submit();
  await h.row('renamed.txt').waitFor();
  // Renaming keeps the selection and the summary extracts just that entry.
  assert.equal(await h.button('提取', h.inspector).count(), 0, 'one visible extraction action');
  const renamed = zipEntries(await h.download(h.id('archive-extract'), 'sample-extracted.zip'));
  assert.deepEqual([...renamed], [['assets/renamed.txt', Buffer.from('original config')]]);
  await h.inspector.getByText('assets/renamed.txt', { exact: true }).waitFor();
  await h.pick(h.button('替换', h.inspector), payload('replacement.txt', changed));
  await h.status.getByText('已使用 replacement.txt 替换条目 · 尚未保存', { exact: true }).waitFor();
  await h.id('archive-dirty-tab').waitFor();
  await checkEditedText(page, h, 'renamed.txt');

  await h.row('sample.rton').dblclick();
  const rton = page.getByTestId('rton-workspace');
  await rton.getByTestId('rton-hex').waitFor();
  await selectRtonMode(page, 'json');
  const json = await h.download(rton.getByTestId('rton-quick-save'), 'sample.json');
  assert.deepEqual(JSON.parse(json.toString()), { test: 'PAK → RTON', value: 42 });
  await h.route('PAK Archive');
  await h.id('archive-breadcrumb').getByText('assets', { exact: true }).waitFor();
  await h.row('renamed.txt').click();
  assert.deepEqual(zipEntries(await h.download(h.id('archive-extract'), 'sample-extracted.zip'))
    .get('assets/renamed.txt'), changed);
  await h.button('关闭 sample.pak').click();
  await h.dialog.getByText(/包含尚未保存/).waitFor();
  await h.submit('取消');

  await h.row('renamed.txt').press('Escape');
  await properties.waitFor();
  await h.id('archive-quick-properties').click();
  await h.dialog.getByRole('combobox', { name: '输出格式', exact: true }).click();
  const options = page.getByRole('option');
  const zlib = page.getByRole('option', { name: 'PC XOR · zlib', exact: true });
  await zlib.waitFor();
  assert.equal(await options.count(), 8, 'one choice per PAK output format');
  assert.equal(await options.filter({ hasText: /ZIP/i }).count(), 0);
  await zlib.click();
  const levels = h.dialog.getByRole('group', { name: '压缩级别' });
  const best = levels.getByRole('button', { name: '最佳', exact: true });
  await best.click();
  assert.equal(await best.getAttribute('aria-pressed'), 'true');
  assert.equal(await levels.locator('[aria-pressed=true]').count(), 1);
  const paths = h.dialog.getByRole('group', { name: '路径分隔符' });
  assert.equal(await paths.getByRole('button').count(), 3);
  assert.equal(await paths.locator('[aria-pressed=true]').count(), 1);
  await h.button('/', paths).click();
  await h.select('输出格式', 'PS3 · PvZ');
  await h.button('\\', paths).and(page.locator('[aria-pressed=true]')).waitFor();
  await h.select('输出格式', 'PC XOR · zlib');
  await h.button('/', paths).and(page.locator('[aria-pressed=true]')).waitFor();
  await h.submit();
  await properties.getByText('PC XOR · Raw', { exact: true }).waitFor();
  await properties.getByText('PC XOR · zlib', { exact: true }).waitFor();
  await properties.getByText('最佳', { exact: true }).waitFor();
  await page.evaluate(message => {
    const create = URL.createObjectURL;
    URL.createObjectURL = () => {
      URL.createObjectURL = create;
      throw message;
    };
  }, privateSaveError);
  await h.id('archive-quick-save').click();
  await h.status.getByRole('alert').getByText(`保存失败：${privateSaveError}`, { exact: true }).waitFor();
  await h.id('archive-dirty-tab').waitFor();
  const bytes = await h.save('sample.pak');
  await h.pick(h.id('archive-open-tab'), payload('roundtrip.pak', bytes));
  await h.tab('roundtrip.pak').waitFor();
  await properties.getByText('PC XOR · zlib', { exact: true }).waitFor();
  await properties.getByText('输出压缩级别', { exact: true }).waitFor();
  await h.enter('assets');
  await h.row('renamed.txt').click();
  const exported = await h.download(h.id('archive-extract'), 'roundtrip-extracted.zip');
  assert.deepEqual(zipEntries(exported).get('assets/renamed.txt'), changed);

  // Exported ZIPs stay outside the editor even if renamed to a PAK.
  await h.pick(h.id('archive-open-tab'), payload('renamed-zip.pak', exported));
  await h.status.getByRole('alert').filter({ hasText: /renamed-zip[.]pak.*invalid PAK magic/i }).waitFor();
  assert.equal(await h.tab('renamed-zip.pak').count(), 0);
  assert.equal(await h.row('renamed.txt').getAttribute('aria-pressed'), 'true');
  await h.blank.click({ button: 'right' });
  await h.item('重命名').waitFor();
  assert.ok(await h.item('重命名').isDisabled());
  assert.ok(await h.item('删除').isDisabled());
  assert.equal(await h.item('打开').count(), 0);
  assert.equal(await h.item('新建文件夹').count(), 0);
  await page.keyboard.press('Escape');
  await h.menu.waitFor({ state: 'hidden' });
}

async function ps3Pak(page, h) {
  await h.route('PAK Archive');
  await h.pick(h.id('archive-open-tab'), [path('ps3.pak')]);
  await h.tab('ps3.pak').waitFor();
  const properties = h.id('pak-archive-properties');
  await properties.getByText('PS3 · PvZ', { exact: true }).waitFor();
  await h.id('archive-quick-properties').click();
  const defaults = h.dialog.getByTestId('pak-ps3-default');
  await defaults.waitFor();
  assert.equal(await h.button('zlib', defaults).getAttribute('aria-pressed'), 'true');
  await h.select('输出格式', 'Plain · Raw');
  await defaults.waitFor({ state: 'hidden' });
  await h.select('输出格式', 'PS3 · PvZ');
  await h.button('Raw', defaults).click();
  await h.button('Raw', defaults).and(page.locator('[aria-pressed=true]')).waitFor();
  await h.capture('pak-ps3-default');
  await h.submit();
  await h.pick(h.id('archive-add-files'), payload('added.txt', 'added after changing the default'));
  await h.row('added.txt').waitFor();
  const storage = h.id('pak-ps3-storage');
  const method = async (name, expected) => {
    await h.row(name).click();
    await h.button(expected, storage).and(page.locator('[aria-pressed=true]')).waitFor();
  };
  await method('packed.txt', 'zlib');
  await method('raw.txt', 'Raw');
  await h.button('zlib', storage).click();
  await h.button('zlib', storage).and(page.locator('[aria-pressed=true]')).waitFor();
  await h.capture('pak-ps3-entry');
  await h.row('empty').click();
  await storage.waitFor({ state: 'hidden' });
  const saved = await h.save('ps3.pak');
  await h.pick(h.id('archive-open-tab'), payload('ps3-reopened.pak', saved));
  await h.tab('ps3-reopened.pak').waitFor();
  await method('added.txt', 'Raw');
  await method('raw.txt', 'zlib');
  await method('packed.txt', 'zlib');
  await h.enter('images');
  await h.row('edge.ptx').dblclick();
  await page.getByTestId('rsb-image-preview').waitFor();
  assert.equal(await page.getByTestId('rsb-preview-format').innerText(), 'DDS');
  const png = await h.download(page.getByTestId('rsb-preview-export'), 'edge.png');
  assert.deepEqual(await readPngBytes(page, png), { size: [3, 2], pixel: [255, 0, 0, 255] });
  await page.getByTestId('rsb-preview-close').click();
  await page.getByTestId('rsb-preview-dialog').waitFor({ state: 'hidden' });
}

async function xbox360Pak(page, h) {
  const format = 'Xbox 360 · XCTD (LZX)';
  await h.pick(h.id('archive-open-tab'), [path('xbox360.pak')]);
  await h.tab('xbox360.pak').waitFor();
  await h.id('pak-archive-properties').getByText(format, { exact: true }).waitFor();
  await h.id('archive-quick-properties').click();
  const levels = h.dialog.getByRole('group', { name: '压缩级别' });
  await h.button('默认', levels).and(page.locator('[aria-pressed=true]')).waitFor();
  assert.equal(await levels.getByRole('button').count(), 2);
  assert.equal(await h.dialog.getByTestId('pak-ps3-default').count(), 0);
  await h.button('快速', levels).click();
  await h.select('输出格式', 'Xbox 360 · Raw');
  await h.dialog.getByText(/PTX.*4 KiB/).waitFor();
  await levels.waitFor({ state: 'hidden' });
  await h.select('输出格式', format);
  await h.button('快速', levels).and(page.locator('[aria-pressed=true]')).waitFor();
  await h.capture('pak-xbox360-settings');
  await h.submit();
  await h.pick(h.id('archive-add-files'), payload('added.txt', 'Xbox 360'));
  await h.row('added.txt').waitFor();
  const saved = await h.save('xbox360.pak');
  assert.equal(saved.readUInt32BE(0), 0x0ff512ed);
  await h.pick(h.id('archive-open-tab'), payload('xbox-reopened.pak', saved));
  await h.tab('xbox-reopened.pak').waitFor();
  await h.row('added.txt').waitFor();
  await h.id('archive-quick-properties').click();
  await h.select('输出格式', 'Xbox 360 · Raw');
  await h.submit();
  const raw = await h.save('xbox-reopened.pak');
  assert.equal(raw.readUInt32LE(0), 0xbac04ac0);
  assert.equal(raw.readUInt16BE(4096 + 8), 0xf800);
  await h.pick(h.id('archive-open-tab'), payload('xbox-raw.pak', raw));
  await h.tab('xbox-raw.pak').waitFor();
  await h.id('pak-archive-properties').getByText('Xbox 360 · Raw', { exact: true }).waitFor();
  await h.enter('images');
  await h.row('grid.ptx').dblclick();
  await page.getByTestId('rsb-image-preview').waitFor();
  assert.equal(await page.getByTestId('rsb-preview-format').innerText(), 'PTX');
  await h.capture('pak-xbox360-ptx');
  const png = await h.download(page.getByTestId('rsb-preview-export'), 'grid.png');
  assert.deepEqual(await readPngBytes(page, png), { size: [5, 6], pixel: [255, 0, 0, 255] });
  await page.getByTestId('rsb-preview-close').click();
  await page.getByTestId('rsb-preview-dialog').waitFor({ state: 'hidden' });
}

async function dzip(page, h) {
  await h.route('DZip Archive');
  await h.expectEmpty();
  await h.capture('dzip-empty');
  await h.pick(h.id('archive-open'), [path('split.dz')]);
  await h.id('archive-volume-warning').waitFor();
  await h.enter('scene');
  await h.row('extra.txt').dblclick();
  await h.status.getByRole('alert').filter({ hasText: '当前只加载了部分分卷' }).waitFor();
  assert.ok(await h.tab('split.dz').isVisible());
  await h.id('archive-extract').click();
  await h.status.getByRole('alert').waitFor();
  await h.button('关闭 split.dz').click();

  await h.pick(h.id('archive-open'), [path('split.001'), path('split.dz')]);
  await h.tab('split.dz').waitFor();
  assert.equal(await h.id('archive-volume-warning').count(), 0);
  await workspaceLayout(h, 'DZip', { widths: [1396, 251, 786, 335] });
  const volumes = h.id('archive-volume-filter');
  await volumes.first().waitFor();
  assert.equal(await volumes.count(), 2, 'the size breakdown covers both volumes');
  await volumes.filter({ hasText: 'Volume 0' }).click();
  await h.id('archive-scope').getByText('Volume 0', { exact: true }).waitFor();
  assert.equal(await h.row('extra.txt').count(), 0, 'the main volume hides auxiliary entries');
  await h.id('archive-scope').getByRole('combobox').click();
  await page.getByRole('option', { name: 'Volume 1', exact:true }).click();
  await h.row('extra.txt').click();
  const volume = zipEntries(await h.download(h.id('archive-extract'), 'dzip-extracted.zip'));
  assert.deepEqual([...volume.keys()], ['scene/extra.txt']);
  assert.equal(volume.get('scene/extra.txt').toString(), 'auxiliary volume');
  await h.id('archive-breadcrumb').getByRole('button', { name: 'split.dz', exact:true }).click();
  await h.id('archive-quick-check').click();
  await h.status.getByText('split.dz 已通过路径、分卷和编辑状态检查', { exact: true }).waitFor();
  await checkActions(h, 'DZip');
  await directoryTree(h, 'scene');
  await h.enter('scene');
  await h.capture('dzip-loaded');
  const checks = h.id('archive-row-check');
  await h.row('extra.txt').getByTestId('archive-row-check').click();
  await h.id('archive-grid-mode').click();
  await h.row('local.txt').getByTestId('archive-row-check').click();
  await h.id('archive-list-mode').click();
  assert.deepEqual(await checks.evaluateAll(rows => rows.map(row => row.getAttribute('aria-checked'))),
    ['true', 'true']);
  const selected = zipEntries(await h.download(h.id('archive-extract'), 'dzip-extracted.zip'));
  assert.deepEqual([...selected.keys()].sort(), ['scene/extra.txt', 'scene/local.txt']);
  assert.equal(selected.get('scene/local.txt').toString(), 'base volume');
  assert.equal(selected.get('scene/extra.txt').toString(), 'auxiliary volume');
  await h.id('archive-clear-selection').click();
  assert.equal(await h.id('archive-select-all').getAttribute('aria-checked'), 'false');
  await h.row('extra.txt').click();
  assert.equal(zipEntries(await h.download(h.id('archive-extract'), 'dzip-extracted.zip'))
    .get('scene/extra.txt').toString(), 'auxiliary volume');
  await h.pick(h.button('替换', h.inspector), payload('replacement.txt', changed));
  await h.select('压缩算法', 'Copy', h.inspector);
  await h.select('分卷', 'Volume 0', h.inspector);
  await checkEditedText(page, h, 'extra.txt');

  await h.id('archive-quick-properties').click();
  await h.dialog.getByRole('textbox', { name: '归档文件名', exact: true }).fill('roundtrip.dzip');
  await h.select('数据对齐', '512 B');
  await h.select('新增文件默认算法', 'LZMA');
  const shared = h.dialog.getByRole('switch', { name: 'DZ Common Buffer' });
  const initial = await shared.getAttribute('aria-checked');
  await shared.click();
  assert.equal(await shared.getAttribute('aria-checked'), String(initial !== 'true'));
  await shared.press('Space');
  assert.equal(await shared.getAttribute('aria-checked'), initial);
  await h.submit();
  await h.pick(h.id('archive-add-files'), payload('added.txt', 'fresh LZMA entry'));
  await h.row('added.txt').waitFor();
  const group = zipEntries(await h.save('roundtrip-volumes.zip'));
  assert.deepEqual([...group.keys()], ['roundtrip.dzip', 'roundtrip.001']);
  await h.button('关闭 roundtrip.dzip').click();
  await h.pick(h.id('archive-open'), [...group].map(([name, bytes]) => payload(name, bytes)));
  await h.tab('roundtrip.dzip').waitFor();
  await h.row('scene', true).click();
  const checked = zipEntries(await h.download(h.id('archive-extract'), 'dzip-extracted.zip'));
  assert.deepEqual(checked.get('scene/extra.txt'), changed);
  assert.equal(checked.get('scene/local.txt').toString(), 'base volume');
  assert.equal(checked.get('scene/added.txt').toString(), 'fresh LZMA entry');
  await page.setViewportSize({ width: 1100, height: 844 });
  await page.waitForFunction(() => Math.abs(document.querySelector('[data-testid="dzip-workspace"]').getBoundingClientRect().width - 1100) <= 1);
  await workspaceLayout(h, 'DZip', {});
  await page.setViewportSize({ width: 860, height: 844 });
  await page.waitForFunction(() => Math.abs(document.querySelector('[data-testid="dzip-workspace"]').getBoundingClientRect().width - 860) <= 1);
  await workspaceLayout(h, 'DZip', {});
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="dzip-workspace"]').getBoundingClientRect().width <= 390);
  await workspaceLayout(h, 'DZip', { widths: [386,null,386], tree:false, inspector:false });
  await h.capture('dzip-narrow');
  await checkActions(h, 'DZip', true);
  await h.button('关闭 roundtrip.dzip').click();
  await h.id('archive-open').focus();
  await page.keyboard.press('Tab');
  assert.ok(await h.id('archive-new').evaluate(el => document.activeElement === el));
  await page.keyboard.press('Enter');
  await h.tab('archive.dz').waitFor();
  await h.blank.getByText('此目录为空', { exact: true }).waitFor();
  await h.blank.click({ button: 'right' });
  await h.item('提取').waitFor();
  assert.ok(await h.item('重命名').isDisabled());
  assert.ok(await h.item('删除').isDisabled());
  assert.equal(await h.item('新建文件夹').count(), 0);
  await page.keyboard.press('Escape');
  await h.menu.waitFor({ state: 'hidden' });
  await h.pick(h.id('archive-add-files'), [
    payload('a.bin', 'remove'), payload('before.txt', 'new DZip archive'), payload('z.bin', 'remove'),
  ]);
  await h.row('before.txt').waitFor();
  await renameSearchResult(h, 'before.txt', 'small.txt');
  const one = zipEntries(await h.download(h.id('archive-extract'), 'dzip-extracted.zip'));
  assert.deepEqual([...one.keys()], ['small.txt']);
  await h.id('archive-clear-selection').click();
  await h.row('a.bin').getByTestId('archive-row-check').click();
  await h.row('z.bin').getByTestId('archive-row-check').click();
  await h.row('a.bin').click({ button: 'right' });
  await h.item('删除').click();
  await h.dialog.getByText(/所选的 2 项/).waitFor();
  await h.submit('删除');
  await h.row('small.txt').waitFor();
  assert.equal(await h.id('archive-file-row').count(), 1);

  // The DZip list initially exposes at most 300 rows. Select all matches
  // beyond that limit while preserving the one unrelated entry.
  const many = Array.from({ length: 301 }, (_, i) => payload(`bulk-${1000 + i}.bin`, String(i)));
  await h.pick(h.id('archive-add-files'), many);
  await h.row('bulk-1000.bin').waitFor();
  await h.search.fill('bulk-');
  await h.id('archive-select-all').click();
  const bulk = zipEntries(await h.download(h.id('archive-extract'), 'dzip-extracted.zip'));
  assert.equal(bulk.size, many.length);
  assert.equal(bulk.get('bulk-1300.bin').toString(), '300');
  assert.ok(!bulk.has('small.txt'));
  await h.row('bulk-1000.bin').click({ button: 'right' });
  await h.item('删除').click();
  await h.dialog.getByText(/所选的 301 项/).waitFor();
  await h.submit('删除');
  await h.search.fill('');
  await h.row('small.txt').waitFor();
  assert.equal(await h.id('archive-file-row').count(), 1);
  await h.search.fill('wrong-name');
  await h.blank.getByText('没有匹配项', { exact: true }).waitFor();
  await h.blank.click({ button: 'right' });
  const archive = zipEntries(await h.download(h.item('提取'), 'dzip-extracted.zip'));
  assert.equal(archive.get('small.txt').toString(), 'new DZip archive');
  await h.search.fill('');
  const single = await h.save('archive.dz');
  assert.equal(single.subarray(0, 4).toString(), 'DTRZ');
}

async function archiveLogs(page) {
  await page.setViewportSize({ width: 1440, height: 960 });
  const lines = (await copyConverterLogs(page)).split('\n')
    .filter(line => /\[(PAK|DZIP)\] \[(INFO|WARN|ERROR)\] \[ARCHIVE\]/.test(line));
  for (const source of ['PAK', 'DZIP']) {
    for (const action of ['Open', 'Extract', 'Save']) {
      assert.ok(lines.some(line => line.endsWith(`[${source}] [INFO] [ARCHIVE] ${action}: started`)));
    }
    for (const action of ['Open', 'Validate', 'Extract', 'Save']) {
      assert.ok(lines.some(line => line.endsWith(`[${source}] [INFO] [ARCHIVE] ${action}: succeeded`)));
    }
    for (const action of ['Replace', 'Archive options']) {
      assert.ok(lines.some(line => line.endsWith(`[${source}] [WARN] [ARCHIVE] ${action}: succeeded`)));
    }
  }
  for (const event of [
    '[PAK] [WARN] [ARCHIVE] Rename: succeeded',
    '[PAK] [WARN] [ARCHIVE] Delete: succeeded',
    '[PAK] [ERROR] [ARCHIVE] Open: failed',
    '[DZIP] [INFO] [ARCHIVE] Create: succeeded',
    '[DZIP] [WARN] [ARCHIVE] Entry options: succeeded',
    '[DZIP] [WARN] [ARCHIVE] Import: succeeded',
    '[DZIP] [WARN] [ARCHIVE] Delete: succeeded',
    '[DZIP] [ERROR] [ARCHIVE] Extract: failed',
  ]) assert.ok(lines.some(line => line.endsWith(event)), `Missing Settings log: ${event}`);
  const pakSaveEvents = lines.filter(line => /\[PAK\].*\[ARCHIVE\] Save:/.test(line));
  assert.deepEqual(pakSaveEvents.map(line => line.split('[ARCHIVE] ')[1]), [
    'Save: started', 'Save: succeeded', // filtered batch deletion
    'Save: started', 'Save: failed', 'Save: started', 'Save: succeeded',
  ]);
  for (const privateData of [
    privateSaveError, 'sample.pak', 'batch.pak', 'split.dz', 'assets/renamed.txt', 'replacement.txt',
    'updated data from NSH', 'original config', 'fresh LZMA entry', 'renamed-zip.pak', 'invalid PAK magic',
  ]) assert.ok(lines.every(line => !line.includes(privateData)), 'Archive logs exclude file names, contents and raw errors');
}

async function nested(page, h) {
  if (!await access(path('nested.rsb')).then(() => true, () => false)) return;
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-sidebar"]')
    ?.getBoundingClientRect().width === 256);
  await h.route('RSB Archive');
  await h.pick(page.getByTestId('rsb-open'), [path('nested.rsb')]);
  await page.getByRole('tab', { name: 'nested.rsb', exact: true }).waitFor();
  await page.getByTestId('rsb-show-resources').click();
  await page.getByTestId('rsb-catalog-ready').waitFor();
  const search = page.getByTestId('rsb-resource-search').locator('input');
  for (const name of ['nested-example.pak', 'nested-example.dz']) {
    await search.fill(name);
    const row = page.getByTestId('rsb-resource-row').filter({ hasText: name });
    await row.dblclick();
    await page.getByTestId('rsb-status').getByText('归档内的归档文件需要先导出才能打开。').waitFor();
    assert.equal(await page.getByRole('tab', { name, exact: true }).count(), 0);
    assert.equal(await search.inputValue(), name);
    assert.equal(await row.getByTestId('rsb-resource-check').getAttribute('aria-checked'), 'true');
  }
  console.log('Nested PAK and DZip remain selected in RSB: OK');
}

// A long import label must still leave room for extraction.
async function narrowArchiveActions(browser) {
  const page = await browser.newPage({
    locale: 'fr-FR', viewport: { width: 320, height: 658 }, reducedMotion: 'reduce',
  });
  try {
    await page.goto(url);
    const id = key => page.getByTestId(key);
    await id('lawnforge-nav-toggle').click();
    await id('lawnforge-nav-pak').click();
    const picker = page.waitForEvent('filechooser');
    await id('archive-open').click();
    await (await picker).setFiles(path('sample.pak'));
    const add = id('archive-add-files');
    const extract = id('archive-extract');
    await add.click({ trial: true });
    assert.equal(await add.getAttribute('aria-label'), 'Ajouter des fichiers');
    const [left, right] = await Promise.all([add.boundingBox(), extract.boundingBox()]);
    assert.ok(left && right && left.x + left.width <= right.x);
    assert.equal(left.width, 40);
    await page.setViewportSize({ width: 600, height: 658 });
    await add.getByText('Ajouter des fichiers', { exact: true }).waitFor();
    await extract.click({ trial: true });
    assert.equal(await add.count(), 1);
    const header = id('archive-table-head');
    for (const name of ['Nom', 'Type', 'Taille']) {
      await header.getByRole('button', { name, exact: true }).waitFor();
    }
    const all = id('archive-select-all');
    assert.equal(await all.getAttribute('aria-label'), 'Sélectionner tous les résultats');
    await all.click();
    await page.setViewportSize({ width: 1440, height: 960 });
    await id('archive-selection-count').getByText('Sélection (2)', { exact: true }).waitFor();
    await id('archive-delete-selected').waitFor();
    assert.doesNotMatch(await id('pak-workspace').innerText(), /fr-FR\.|%\{/);
    await id('archive-delete-selected').click();
    const dialog = id('archive-edit-dialog');
    await dialog.getByRole('button', { name: 'Supprimer', exact: true }).waitFor();
    await dialog.getByRole('button', { name: 'Annuler', exact: true }).click();
    assert.equal(await all.getAttribute('aria-checked'), 'true');
  } finally {
    await page.close();
  }
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  let page;
  try {
    page = await browser.newPage({
      locale: 'zh-CN',
      colorScheme: process.env.NSH_TEST_COLOR_SCHEME || 'dark',
      viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(20_000);
    const errors = [];
    page.on('pageerror', error => { errors.push(error.message); console.error(error); });
    await page.goto(url);
    await page.getByTestId('lawnforge-sidebar').waitFor();
    const helpers = workspace => controls(page, engine.name(), workspace);
    await pak(page, helpers('pak-workspace'));
    console.log(engine.name(), 'PAK responsive actions, edits, ZIP export and rejection, save/reopen, RTON handoff: OK');
    await dzip(page, helpers('dzip-workspace'));
    console.log(engine.name(), 'DZip responsive actions and keyboard creation, partial/full volumes, edits and save: OK');
    await archiveLogs(page);
    console.log(engine.name(), 'PAK and DZip operation logs, failed Save As and redaction: OK');
    await ps3Pak(page, helpers('pak-workspace'));
    console.log(engine.name(), 'PS3 PAK storage, save/reopen and DDS preview: OK');
    await xbox360Pak(page, helpers('pak-workspace'));
    console.log(engine.name(), 'Xbox 360 PAK XCTD save, Raw conversion and PTX preview: OK');
    await nested(page, helpers('pak-workspace'));
    await narrowArchiveActions(browser);
    assert.deepEqual(errors, []);
  } catch (error) {
    if (screenshots && page) {
      await page.screenshot({ path: resolve(screenshots, `${engine.name()}-archives-failure.png`) }).catch(() => {});
    }
    throw error;
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
