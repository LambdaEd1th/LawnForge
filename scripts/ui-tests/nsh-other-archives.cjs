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
  const panel = page.getByTestId('tool-drawer-panel').filter({ visible: true });
  const handle = id('tool-drawer-handle');
  const inspector = id('archive-inspector');
  const search = id('archive-search').locator('input');
  const status = id('archive-status');
  const dialog = page.getByTestId('archive-edit-dialog');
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
  const drawer = async open => {
    if (open !== await panel.isVisible()) {
      await (open ? handle : panel.getByTestId('tool-drawer-close')).click();
    }
    await panel.waitFor({ state: open ? 'visible' : 'hidden' });
  };
  const run = async name => {
    await drawer(true);
    await button(name, panel).click();
    if (await panel.isVisible()) await drawer(false);
  };
  const download = async (trigger, name) => {
    const pending = page.waitForEvent('download');
    await trigger.click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    return readFile(await file.path());
  };
  const save = async (action, name) => {
    await drawer(true);
    const data = await download(button(action, panel), name);
    await drawer(false);
    return data;
  };
  const select = async (label, value, scope = dialog) => {
    await scope.getByRole('combobox', { name: label, exact: true }).click();
    await page.getByRole('option', { name: value, exact: true }).click();
  };
  const submit = async (name = '应用', closes = true) => {
    await button(name, dialog).click();
    if (closes) await dialog.waitFor({ state: 'hidden' });
  };
  const capture = async name => {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${engine}-${name}.png`) });
  };
  const expectEmpty = async message => {
    const opener = id('archive-open-tab');
    const notice = id('archive-idle-status');
    await opener.waitFor();
    assert.equal(await notice.innerText(), message);
    const [add, card] = await Promise.all([opener.boundingBox(), id('archive-workspace-card').boundingBox()]);
    assert.ok(add && card && add.y + add.height <= card.y, 'the empty archive tab opener sits above the workspace');
  };
  return { page, app, id, button, tab, panel, inspector, search, status, dialog, blank, menu, item, row,
    enter, route, pick, drawer, run, download, save, select, submit, capture, expectEmpty };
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

  // Collapsing and reopening a directory never changes the active path.
  await toggle.click();
  await folder.waitFor({ state: 'hidden' });
  assert.equal(await root.getAttribute('aria-expanded'), 'false');
  await crumb.waitFor();
  await toggle.click();
  await folder.waitFor();
  assert.equal(await root.getAttribute('aria-expanded'), 'true');
  await crumb.waitFor();

  await root.getByRole('button', { name: '归档根目录', exact: true }).click();
  await crumb.waitFor({ state: 'hidden' });
}

async function drawerLayout(h, kind, { narrow = false, format = true } = {}) {
  const pak = kind === 'PAK';
  const actions = h.panel.getByTestId('archive-drawer-actions');
  const divider = actions.getByTestId('archive-drawer-divider');
  const pill = actions.getByTestId('archive-drawer-format');
  await actions.waitFor();
  await pill.waitFor({ state: format ? 'visible' : 'hidden' });
  await divider.waitFor({ state: pak && narrow ? 'hidden' : 'visible' });
  // Sample all boxes in one frame; the enclosing drawer can still be sliding.
  const [bounds, rule, tree, open, up, extract, add] = await actions.evaluate((element, names) => {
    const rect = node => node?.getBoundingClientRect().toJSON();
    const buttons = [...element.querySelectorAll('button, [role="button"]')];
    return [rect(element), rect(element.querySelector('[data-testid="archive-drawer-divider"]')),
      ...names.map(name => rect(buttons.find(button => button.getAttribute('aria-label') === name)))];
  }, [
    '显示或隐藏目录', `打开 ${kind}`, '返回上级', '提取', '添加文件',
  ]);
  assert.ok([bounds, tree, open, up, extract, add].every(Boolean), `${kind} drawer and its opening actions are visible`);
  const near = (actual, expected, what) => assert.ok(Math.abs(actual - expected) <= 1,
    `${kind} ${narrow ? 'narrow' : 'wide'} ${what}: got ${actual}, expected ${expected}`);
  for (const rect of [tree, open, up, extract, add]) {
    near(rect.height, 36, 'compact button height');
    assert.ok(rect.width < bounds.width / 2, `${kind} action does not fill the row`);
  }
  near(tree.y, open.y, 'tree and open share one row');
  near(tree.y, up.y, 'up stays in the opening row');
  near(open.x - tree.x - tree.width, 8, 'gap before open');
  near(up.x - open.x - open.width, 8, 'gap before up');
  near(extract.y - tree.y, 44, 'extract wraps to the next row');
  if (pak && narrow) {
    near(extract.y, add.y, 'without a divider, add shares the extract row');
  } else {
    assert.ok(rule, `${kind} divider is visible`);
    near(rule.width, bounds.width, 'divider spans the action group');
    near(rule.y - extract.y - extract.height, 8, 'gap above divider');
    near(add.y - rule.y - rule.height, 8, 'gap below divider');
  }
}

async function workspaceLayout(h, kind, { widths = [], tree = true, inspector = true, summary = [4, 1] } = {}) {
  const grid = h.id('archive-browser-grid');
  await grid.waitFor();
  await h.id('archive-file-table').waitFor();
  await h.id('archive-directories').waitFor({ state: tree ? 'visible' : 'hidden' });
  await h.inspector.waitFor({ state: inspector ? 'visible' : 'hidden' });
  await h.id('archive-summary').waitFor({ state: summary[0] ? 'visible' : 'hidden' });
  if (widths[0] != null) {
    // Docking animates the available width as well as translating the drawer.
    // A spring can cross its destination before it actually settles.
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
  const [outer, directory, fileTable, properties, cards] = await h.id('archive-workspace-card').evaluate(card => {
    const rect = node => node?.getBoundingClientRect().toJSON();
    const box = id => rect(card.querySelector(`[data-testid="${id}"]`));
    return [box('archive-browser-grid'), box('archive-directories'), box('archive-file-table'),
      box('archive-inspector'), [...card.querySelectorAll('[data-testid="archive-summary-card"]')].map(rect)];
  });
  const near = (actual, expected, name) => assert.ok(Math.abs(actual - expected) <= 2,
    `${kind} ${name}: got ${actual}, expected ${expected}`);
  for (const [index, rect] of [outer, directory, fileTable, properties].entries()) {
    if (widths[index] != null) near(rect.width, widths[index], `pane ${index} width`);
  }
  const panes = [directory, fileTable, properties].filter(Boolean);
  for (const [index, pane] of panes.entries()) {
    near(pane.y, outer.y, 'panes form one row');
    if (index) near(pane.x - (panes[index - 1].x + panes[index - 1].width), 9, 'pane gap');
  }
  assert.equal(cards.length, summary[0], `${kind} summary card count`);
  assert.equal(new Set(cards.map(card => Math.round(card.y))).size, summary[1], `${kind} summary row count`);
  for (const card of cards) near(card.height, kind === 'PAK' ? 54 : 52, 'summary card height');
}

async function pak(page, h) {
  await h.route('PAK Archive');
  await h.id('archive-open').waitFor();
  await h.expectEmpty('打开或拖入一个 PAK 归档');
  await h.capture('pak-empty');
  await h.pick(h.id('archive-open-tab'), [path('sample.pak')]);
  await h.tab('sample.pak').waitFor();
  await workspaceLayout(h, 'PAK', { widths: [1370, 203, 884, 265] });
  await h.run('校验归档');
  await h.status.getByText('sample.pak 已通过结构与元数据校验', { exact: true }).waitFor();
  await h.drawer(true);
  await drawerLayout(h, 'PAK');
  await workspaceLayout(h, 'PAK', { widths: [1046, 170, 648, 210] });
  const treeToggle = h.button('显示或隐藏目录', h.panel);
  assert.equal(await treeToggle.getAttribute('aria-pressed'), 'true');
  await treeToggle.click();
  await h.id('archive-native-tree').waitFor({ state: 'hidden' });
  assert.equal(await treeToggle.getAttribute('aria-pressed'), 'false');
  await treeToggle.click();
  await h.id('archive-native-tree').waitFor();
  assert.equal(await treeToggle.getAttribute('aria-pressed'), 'true');
  await h.drawer(false);
  await page.setViewportSize({ width: 980, height: 844 });
  await page.waitForFunction(() => Math.abs(document.querySelector('[data-testid="pak-workspace"]').getBoundingClientRect().width - 980) <= 1);
  await workspaceLayout(h, 'PAK', { inspector: false, summary: [4, 2] });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="pak-workspace"]').getBoundingClientRect().width <= 390);
  await workspaceLayout(h, 'PAK', { widths: [368, null, 368], tree: false, inspector: false, summary: [0, 0] });
  await h.drawer(true);
  await drawerLayout(h, 'PAK', { narrow: true, format: false });
  await h.drawer(false);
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
  await h.item('重命名').click();
  await h.dialog.getByRole('textbox', { name: '新名称', exact: true }).fill('renamed.txt');
  await h.submit();
  await h.row('renamed.txt').waitFor();
  // Without reselecting the renamed entry, toolbar Extract must not fall back
  // to the whole archive, and the inspector must still target the same file.
  await h.drawer(true);
  const renamed = zipEntries(await h.download(h.button('提取', h.panel), 'sample-extracted.zip'));
  assert.deepEqual([...renamed], [['assets/renamed.txt', Buffer.from('original config')]]);
  await h.drawer(false);
  await h.inspector.getByText('assets/renamed.txt', { exact: true }).waitFor();
  await h.pick(h.button('替换', h.inspector), payload('replacement.txt', changed));
  await h.status.getByText('已使用 replacement.txt 替换条目 · 尚未保存', { exact: true }).waitFor();
  await h.id('archive-dirty-tab').waitFor();

  await h.row('sample.rton').dblclick();
  const rton = page.getByTestId('rton-workspace');
  await rton.getByTestId('rton-hex').waitFor();
  await selectRtonMode(page, 'json');
  await rton.getByTestId('tool-drawer-handle').click();
  const json = await h.download(rton.getByTestId('rton-save'), 'sample.json');
  assert.deepEqual(JSON.parse(json.toString()), { test: 'PAK → RTON', value: 42 });
  await h.route('PAK Archive');
  await h.id('archive-breadcrumb').getByText('assets', { exact: true }).waitFor();
  await h.row('renamed.txt').click();
  assert.deepEqual(zipEntries(await h.download(h.button('提取', h.inspector), 'sample-extracted.zip'))
    .get('assets/renamed.txt'), changed);
  await h.button('关闭 sample.pak').click();
  await h.dialog.getByText(/包含尚未保存/).waitFor();
  await h.submit('取消');

  await h.run('归档属性');
  await h.select('输出格式', 'PC XOR · zlib');
  await h.select('压缩级别', '最佳');
  await h.submit();
  await h.drawer(true);
  await page.evaluate(message => {
    const create = URL.createObjectURL;
    URL.createObjectURL = () => {
      URL.createObjectURL = create;
      throw message;
    };
  }, privateSaveError);
  await h.button('另存为', h.panel).click();
  await h.status.getByRole('alert').getByText(`保存失败：${privateSaveError}`, { exact: true }).waitFor();
  await h.id('archive-dirty-tab').waitFor();
  const bytes = await h.save('另存为', 'sample.pak');
  await h.pick(h.id('archive-open-tab'), payload('roundtrip.pak', bytes));
  await h.tab('roundtrip.pak').waitFor();
  await h.inspector.getByText('PC XOR · zlib', { exact: true }).first().waitFor();
  await h.enter('assets');
  await h.row('renamed.txt').click();
  assert.deepEqual(zipEntries(await h.download(h.button('提取', h.inspector), 'roundtrip-extracted.zip'))
    .get('assets/renamed.txt'), changed);

  await h.pick(h.id('archive-open-tab'), [path('tvsample.zip')]);
  await h.tab('tvsample.zip').waitFor();
  await h.run('归档属性');
  await h.select('输出格式', 'Plain · Raw');
  await h.submit('应用', false);
  await h.dialog.getByRole('alert').filter({ hasText: /无法无损转换/ }).waitFor();
  await h.submit('取消');
  assert.equal(await h.id('archive-dirty-tab').count(), 0);
  // The space below the rows has its own context menu, including in an
  // empty directory. New Folder uses the current path, not a selected row.
  await h.blank.click({ button: 'right' });
  await h.item('重命名').waitFor();
  assert.ok(await h.item('重命名').isDisabled());
  assert.ok(await h.item('删除').isDisabled());
  assert.equal(await h.item('打开').count(), 0);
  await h.item('新建文件夹').click();
  await h.dialog.getByRole('textbox', { name: '文件夹名称', exact: true }).fill('new-dir');
  await h.submit('创建');
  await h.row('new-dir', true).waitFor();
  await h.enter('new-dir');
  await h.blank.getByText('此目录为空', { exact: true }).waitFor();
  await h.blank.click({ button: 'right' });
  await h.item('新建文件夹').click();
  await h.dialog.getByRole('textbox', { name: '文件夹名称', exact: true }).fill('sub-dir');
  await h.submit('创建');
  await h.row('sub-dir', true).waitFor();
  await h.id('archive-breadcrumb').getByRole('button', { name: 'tvsample.zip', exact: true }).click();
  const zip = await h.save('另存为', 'tvsample.zip');
  assert.ok(zip.includes(Buffer.from('keep the archive comment')));
  assert.ok(zip.includes(Buffer.from('keep this entry comment')));
  assert.equal(zipEntries(zip).get('stored.txt').toString(), 'TV metadata');
  await h.row('new-dir', true).click();
  await h.button('删除', h.inspector).click();
  await h.submit('删除');
  await h.row('new-dir', true).waitFor({ state: 'hidden' });
  await h.button('关闭 tvsample.zip').click();
  await h.submit('放弃更改');
  await h.tab('tvsample.zip').waitFor({ state: 'hidden' });
}

async function dzip(page, h) {
  await h.route('DZip Archive');
  await h.expectEmpty('打开、拖入或新建一个 DZip 归档');
  await h.capture('dzip-empty');
  await h.pick(h.id('archive-open'), [path('split.dz')]);
  await h.id('archive-volume-warning').waitFor();
  await h.enter('scene');
  await h.row('extra.txt').click();
  await h.button('提取', h.inspector).click();
  await h.status.getByRole('alert').waitFor();
  await h.button('关闭 split.dz').click();

  await h.pick(h.id('archive-open'), [path('split.001'), path('split.dz')]);
  await h.tab('split.dz').waitFor();
  assert.equal(await h.id('archive-volume-warning').count(), 0);
  await workspaceLayout(h, 'DZip', { widths: [1374, 218, 860, 278] });
  await h.run('检查归档');
  await h.status.getByText('split.dz 已通过路径、分卷和编辑状态检查', { exact: true }).waitFor();
  await h.drawer(true);
  await drawerLayout(h, 'DZip');
  await workspaceLayout(h, 'DZip', { widths: [1050, 218, 536, 278] });
  await h.drawer(false);
  await directoryTree(h, 'scene');
  await h.enter('scene');
  await h.capture('dzip-loaded');
  await h.row('extra.txt').click();
  assert.equal(zipEntries(await h.download(h.button('提取', h.inspector), 'dzip-extracted.zip'))
    .get('scene/extra.txt').toString(), 'auxiliary volume');
  await h.pick(h.button('替换', h.inspector), payload('replacement.txt', changed));
  await h.select('压缩算法', 'Copy', h.inspector);
  await h.select('分卷', 'Volume 0', h.inspector);

  await h.run('归档设置');
  await h.dialog.getByRole('textbox', { name: '归档文件名', exact: true }).fill('roundtrip.dzip');
  await h.select('数据对齐', '512 B');
  await h.select('新增文件默认算法', 'LZMA');
  await h.submit();
  await h.drawer(true);
  await h.pick(h.button('添加文件', h.panel), payload('added.txt', 'fresh LZMA entry'));
  await h.drawer(false);
  await h.row('added.txt').waitFor();
  const group = zipEntries(await h.save('保存', 'roundtrip-volumes.zip'));
  assert.deepEqual([...group.keys()], ['roundtrip.dzip', 'roundtrip.001']);
  await h.button('关闭 roundtrip.dzip').click();
  await h.pick(h.id('archive-open'), [...group].map(([name, bytes]) => payload(name, bytes)));
  await h.tab('roundtrip.dzip').waitFor();
  await h.row('scene', true).click();
  const checked = zipEntries(await h.download(h.button('提取', h.inspector), 'dzip-extracted.zip'));
  assert.deepEqual(checked.get('scene/extra.txt'), changed);
  assert.equal(checked.get('scene/local.txt').toString(), 'base volume');
  assert.equal(checked.get('scene/added.txt').toString(), 'fresh LZMA entry');
  await page.setViewportSize({ width: 1100, height: 844 });
  await page.waitForFunction(() => Math.abs(document.querySelector('[data-testid="dzip-workspace"]').getBoundingClientRect().width - 1100) <= 1);
  await workspaceLayout(h, 'DZip', { widths: [null, 188, null, 240] });
  await page.setViewportSize({ width: 860, height: 844 });
  await page.waitForFunction(() => Math.abs(document.querySelector('[data-testid="dzip-workspace"]').getBoundingClientRect().width - 860) <= 1);
  await workspaceLayout(h, 'DZip', { tree: false, inspector: false, summary: [4, 2] });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="dzip-workspace"]').getBoundingClientRect().width <= 390);
  await workspaceLayout(h, 'DZip', { widths: [370, null, 370], tree: false, inspector: false, summary: [2, 2] });
  await h.capture('dzip-narrow');
  await h.drawer(true);
  await drawerLayout(h, 'DZip', { narrow: true, format: false });
  await h.drawer(false);
  await h.button('关闭 roundtrip.dzip').click();
  await h.drawer(true);
  // A modal first focuses its close button on the next render. After that
  // the two enabled actions on an empty DZip are Open and New Archive.
  await page.waitForFunction(() => document.activeElement?.getAttribute('data-testid') === 'tool-drawer-close');
  await page.keyboard.press('Tab');
  assert.ok(await h.button('打开 DZip', h.panel).evaluate(el => document.activeElement === el));
  await page.keyboard.press('Tab');
  assert.ok(await h.button('新建归档', h.panel).evaluate(el => document.activeElement === el));
  await page.keyboard.press('Enter');
  await h.panel.waitFor({ state: 'hidden' });
  await h.tab('archive.dz').waitFor();
  await h.blank.getByText('此目录为空', { exact: true }).waitFor();
  await h.blank.click({ button: 'right' });
  await h.item('提取').waitFor();
  assert.ok(await h.item('重命名').isDisabled());
  assert.ok(await h.item('删除').isDisabled());
  assert.equal(await h.item('新建文件夹').count(), 0);
  await page.keyboard.press('Escape');
  await h.menu.waitFor({ state: 'hidden' });
  await h.drawer(true);
  await h.pick(h.button('添加文件', h.panel), payload('small.txt', 'new DZip archive'));
  await h.drawer(false);
  await h.row('small.txt').waitFor();
  await h.search.fill('wrong-name');
  await h.blank.getByText('没有匹配项', { exact: true }).waitFor();
  await h.blank.click({ button: 'right' });
  const archive = zipEntries(await h.download(h.item('提取'), 'dzip-extracted.zip'));
  assert.equal(archive.get('small.txt').toString(), 'new DZip archive');
  await h.search.fill('');
  const single = await h.save('保存', 'archive.dz');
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
    '[PAK] [WARN] [ARCHIVE] New folder: succeeded',
    '[PAK] [WARN] [ARCHIVE] Delete: succeeded',
    '[PAK] [ERROR] [ARCHIVE] Archive options: failed',
    '[DZIP] [INFO] [ARCHIVE] Create: succeeded',
    '[DZIP] [WARN] [ARCHIVE] Entry options: succeeded',
    '[DZIP] [WARN] [ARCHIVE] Import: succeeded',
    '[DZIP] [ERROR] [ARCHIVE] Extract: failed',
  ]) assert.ok(lines.some(line => line.endsWith(event)), `Missing Settings log: ${event}`);
  const pakSaveEvents = lines.filter(line => /\[PAK\].*\[ARCHIVE\] Save:/.test(line));
  assert.deepEqual(pakSaveEvents.map(line => line.split('[ARCHIVE] ')[1]), [
    'Save: started', 'Save: failed', 'Save: started', 'Save: succeeded', 'Save: started', 'Save: succeeded',
  ]);
  for (const privateData of [
    privateSaveError, 'sample.pak', 'split.dz', 'assets/renamed.txt', 'replacement.txt',
    'updated data from NSH', 'original config', 'fresh LZMA entry', '无法无损转换',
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
  for (const [name, target] of [['nested-example.pak', 'pak-workspace'], ['nested-example.dz', 'dzip-workspace']]) {
    await search.fill(name);
    await page.getByTestId('rsb-resource-row').filter({ hasText: name }).click();
    await page.getByTestId('rsb-open-resource').click();
    await page.getByTestId(target).getByRole('tab', { name, exact: true }).waitFor();
    await h.route('RSB Archive');
    assert.equal(await search.inputValue(), name);
  }
  console.log('RSB → PAK and DZip in-memory handoffs: OK');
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
    console.log(engine.name(), 'PAK responsive drawer, edits, ZIP metadata, validated save/reopen, RTON handoff: OK');
    await dzip(page, helpers('dzip-workspace'));
    console.log(engine.name(), 'DZip responsive drawer and keyboard creation, partial/full volumes, edits and save: OK');
    await archiveLogs(page);
    console.log(engine.name(), 'PAK and DZip operation logs, failed Save As and redaction: OK');
    await nested(page, helpers('pak-workspace'));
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
