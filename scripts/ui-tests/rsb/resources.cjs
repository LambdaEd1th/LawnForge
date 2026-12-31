const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { copyConverterLogs } = require('../converter-logs.cjs');
const { assertInputContrast } = require('../input-contrast.cjs');
const { fixture, screenshots } = require('./fixtures.cjs');
const { alpha, png } = require('./images.cjs');
const { controls, pauseNextPacket, setup } = require('./workspace.cjs');
const { storedZipEntries } = require('./zip.cjs');

async function interactions(page, engine) {
  await setup(page);
  const { id, button, tab, row, ready, pick, download } = controls(page);
  const list = id('rsb-resource-list');
  const folder = name => list.getByTestId('rsb-resource-folder').and(button(name));
  const batchButton = count => button(`导出所选 (${count})`);
  const preview = id('rsb-image-preview');
  const actions = id('rsb-resource-operations');
  await pick(id('rsb-open'), fixture);
  await id('rsb-show-resources').click();
  await ready();
  await id('rsb-resource-table').waitFor();
  assert.ok(await id('rsb-export-selected').isDisabled());
  await assertInputContrast(id('rsb-resource-search').locator('input'));
  const mapping = page.getByRole('combobox', { name: '映射状态', exact: true });
  const query = id('lawnforge-select-search').getByPlaceholder('查找选项', { exact: true });
  await mapping.press('ArrowDown');
  await query.waitFor();
  assert.equal(await mapping.getAttribute('aria-expanded'), 'true');
  assert.ok((await query.boundingBox()).height >= 34, 'the option search has its own input row');
  await assertInputContrast(query);
  await query.fill('missing-search-result');
  await page.getByText('没有匹配项', { exact: true }).waitFor();
  await query.fill('已映射');
  await page.getByRole('option', { name: /^已映射/ }).waitFor();
  assert.equal(await page.getByRole('option').count(), 1);
  await page.keyboard.press('Escape');
  await query.waitFor({ state: 'hidden' });
  assert.equal(await mapping.getAttribute('aria-expanded'), 'false');
  await mapping.click();
  await query.waitFor();
  assert.equal(await query.inputValue(), '', 'reopening starts with all mapping options');
  await page.getByRole('option', { name: /^全部状态/ }).click();
  await id('rsb-resource-status').getByText('4 个文件夹 · 0 个资源', { exact: true }).waitFor();
  await id('rsb-resource-status').getByText('3 已映射 · 0 未找到 · 4 个包内文件', { exact: true }).waitFor();
  const mapped = id('rsb-map-mapped');
  await mapped.click();
  assert.equal(await mapped.getAttribute('aria-pressed'), 'true');
  await id('rsb-resource-status').getByText('3 个文件夹 · 0 个资源', { exact: true }).waitFor();
  await mapped.click();
  await id('rsb-resource-status').getByText('4 个文件夹 · 0 个资源', { exact: true }).waitFor();
  const manifestSummary = id('rsb-status').getByRole('button', { name: /已合并 2 份清单/ });
  const ink = el => getComputedStyle(el.querySelector('span') || el).color;
  assert.equal(await manifestSummary.getByText(/已合并 2 份清单/).evaluate(ink),
    await id('rsb-resource-status').getByText('4 个文件夹 · 0 个资源').evaluate(ink),
    'a successful merge uses the same neutral text as the resource counts');
  await manifestSummary.press('Enter');
  assert.equal(await manifestSummary.getAttribute('aria-expanded'), 'true');
  await id('rsb-status').getByText(/properties\/resources\.newton/i).waitFor();
  await manifestSummary.press('Enter');
  assert.equal(await manifestSummary.getAttribute('aria-expanded'), 'false');
  await id('rsb-status').getByText(/properties\/resources\.newton/i).waitFor({ state: 'hidden' });

  const tree = id('rsb-resource-native-tree').and(page.getByRole('tree', { name: '资源目录树', exact: true }));
  const treeRoot = tree.getByRole('treeitem', { name: '逻辑资源', exact: true });
  const rootToggle = treeRoot.getByTestId('rsb-resource-directory-toggle');
  const treeAtlases = tree.getByRole('treeitem', { name: 'atlases', exact: true });
  const atlasCrumb = id('rsb-resource-path').getByRole('button', { name: 'atlases', exact: true });
  await treeAtlases.getByRole('button', { name: 'atlases', exact: true }).click();
  await atlasCrumb.waitFor();
  await rootToggle.click();
  await treeAtlases.waitFor({ state: 'hidden' });
  assert.equal(await treeRoot.getAttribute('aria-expanded'), 'false');
  await atlasCrumb.waitFor();
  await row('ATLAS').waitFor();
  await rootToggle.click();
  await treeAtlases.waitFor();
  assert.equal(await treeRoot.getAttribute('aria-expanded'), 'true');
  await atlasCrumb.waitFor();
  await treeRoot.getByRole('button', { name: '逻辑资源', exact: true }).click();
  await atlasCrumb.waitFor({ state: 'hidden' });

  // A browser may keep incrementing click detail at the old coordinates
  // even though navigation replaced the row. Select, don't open, on press 3.
  await folder('atlases').dblclick();
  await row('ATLAS').waitFor();
  const atlas = await row('ATLAS').boundingBox();
  await page.mouse.click(atlas.x + atlas.width / 2, atlas.y + atlas.height / 2, { clickCount: 3 });
  await id('rsb-resource-details').getByText('ATLAS', { exact: true }).waitFor();
  assert.equal(await preview.count(), 0, 'first press on a replacement row must not open it');
  await page.mouse.click(atlas.x + atlas.width / 2, atlas.y + atlas.height / 2, { clickCount: 4 });
  await preview.waitFor();
  await button('关闭预览').click();
  await button('上一级').click();

  // Keyboard shortcuts work with focus inside the list. Mouse modifiers
  // and a checkbox can each change the selection without opening folders.
  await folder('data').focus();
  await page.keyboard.press('Control+a');
  await page.waitForFunction(() => {
    const label = document.querySelector('[data-testid="rsb-export-selected"]')?.getAttribute('aria-label');
    return Number(label?.match(/\((\d+)\)$/)?.[1]) >= 3;
  });
  const master = list.getByTestId('archive-select-all');
  assert.equal(await master.getAttribute('aria-checked'), 'true');
  await id('archive-multi-inspector').getByText('已选 4 项').waitFor();
  await batchButton(5).waitFor(); // four folders expand to five resources
  await page.keyboard.press('Escape');
  await batchButton(0).waitFor();
  assert.equal(await master.getAttribute('aria-checked'), 'false');
  await folder('data').getByTestId('rsb-resource-check').press('Enter');
  await batchButton(1).waitFor();
  await folder('images').click({ modifiers: ['Shift'] });
  await batchButton(2).waitFor();
  await id('archive-clear-selection').click();
  await batchButton(0).waitFor();
  await folder('data').click();
  await folder('images').click({ modifiers: ['ControlOrMeta'] });
  await batchButton(2).waitFor();
  assert.equal(await master.getAttribute('aria-checked'), 'mixed');
  await id('archive-multi-inspector').getByText('已选 2 项').waitFor();
  const checkImages = folder('images').getByTestId('rsb-resource-check');
  assert.equal(await checkImages.getAttribute('aria-label'), '选择 images');
  await checkImages.click();
  await batchButton(1).waitFor();
  await id('rsb-resource-details').getByText('data', { exact: true }).waitFor();
  await checkImages.click();
  await batchButton(2).waitFor();

  await id('rsb-view-grid').click();
  await id('rsb-resource-grid').waitFor();
  assert.equal(await master.getAttribute('aria-checked'), 'mixed');
  const byName = id('rsb-resource-grid-header').getByRole('button', { name: '名称', exact: true });
  await byName.click();
  assert.equal(await checkImages.getAttribute('aria-checked'), 'true');
  await byName.click();
  await page.waitForFunction(() => {
    const tiles = Array.from(document.querySelectorAll('[data-testid="rsb-resource-grid"] [data-testid="rsb-resource-folder"]'));
    if (tiles.length < 2) return false;
    const [a, b] = tiles.map(tile => tile.getBoundingClientRect());
    return Math.abs(a.top - b.top) < 1 && Math.abs(b.left - a.right - 6) <= 1
      && Math.abs(a.width - b.width) <= 1;
  });
  await batchButton(2).waitFor();
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-resources-grid-dark.png`) });
  }
  const zipName = path.basename(fixture).replace(/\.[^.]+$/, '') + '-resources.zip';
  const file = await download(batchButton(2), zipName);
  const entries = storedZipEntries(fs.readFileSync(await file.path()));
  assert.deepEqual([...entries.keys()].sort(), ['data/config.txt', 'images/leaf.png']);
  assert.equal(entries.get('data/config.txt').toString(), 'original config');
  assert.deepEqual(await alpha(page, entries.get('images/leaf.png')), [255, 255, 255, 255]);

  // Freeze the next section decode, so cancellation is a visible UI
  // action during a real read. Resume it and prove no second ZIP downloads.
  const pendingExport = await pauseNextPacket(page, 'decode_section');
  const cancelledDownloads = [];
  page.on('download', file => cancelledDownloads.push(file.suggestedFilename()));
  await batchButton(2).click();
  await pendingExport.wait();
  await id('rsb-cancel-export').click();
  await pendingExport.resume();
  await id('rsb-status').getByText('已取消导出，未保存文件', { exact: true }).waitFor();
  assert.deepEqual(cancelledDownloads, []);

  // The detail pane opens a folder without a double click. For a child
  // sprite its physical location is the parent atlas, not a separate PNG.
  await id('rsb-show-files').click();
  await page.getByRole('combobox', { name: '项目类型筛选', exact: true }).click();
  await page.getByRole('option', { name: 'RSG 包', exact: true }).click();
  await id('rsb-show-resources').click();
  await ready();
  const details = id('rsb-resource-details');
  await folder('images').click();
  await details.getByText('包含资源（含子目录）', { exact: true }).waitFor();
  await details.getByRole('button', { name: '打开文件夹', exact: true }).click();
  await row('LEAF').dblclick();
  await preview.waitFor();
  await button('关闭预览').click();
  await preview.waitFor({ state: 'hidden' });
  assert.equal(await actions.getByRole('combobox').count(), 0);
  assert.equal(await actions.getByRole('button', { name: /^(打开|预览)$/ }).count(), 0);
  assert.ok(await batchButton(1).isEnabled());
  await details.getByTestId('rsb-locate-file').click();
  await id('rsb-file-path').getByRole('button', { name: /Textures_768/i }).waitFor();
  await id('rsb-file-path').getByRole('button', { name: /^atlases$/i }).waitFor();
  const selectedAtlas = id('rsb-packet-file-row').and(page.getByRole('row', { selected: true }));
  await selectedAtlas.getByText(/test\.ptx/i).waitFor();
  await id('rsb-show-resources').click();
  await ready();
  await row('LEAF').waitFor();

  // A background locate must never jump to the physical view of another
  // tab. The original tab's close button re-enables when the job completes.
  const sourceName = path.basename(fixture);
  const pendingLocate = await pauseNextPacket(page, 'unpack');
  await details.getByTestId('rsb-locate-file').click();
  await pendingLocate.wait();
  const sourceBusy = button(`关闭 ${sourceName}`).and(page.locator('[aria-disabled="true"], [disabled]'));
  await sourceBusy.waitFor();
  assert.ok(await id('rsb-export-selected').isDisabled(), 'export is unavailable while locating a file');
  await pick(id('rsb-new-tab'), {
    name: 'other-resource.rsb', mimeType: 'application/octet-stream', buffer: fs.readFileSync(fixture),
  });
  await tab('other-resource.rsb').waitFor();
  await pendingLocate.resume();
  await sourceBusy.waitFor({ state: 'hidden' });
  await ready();
  assert.equal(await id('rsb-file-browser').count(), 0);
  await tab(sourceName).click();
  await row('LEAF').waitFor();
  await button('上一级').click();

  await page.setViewportSize({ width: 390, height: 844 });
  await folder('images').dblclick();
  await row('LEAF').waitFor();
  await id('rsb-view-list').click();
  await id('rsb-resource-table').waitFor();
  const toolbar = await id('rsb-resource-toolbar').boundingBox();
  const table = id('rsb-resource-table');
  await actions.waitFor({ state: 'hidden' });
  const expectList = async minHeight => {
    await page.waitForFunction(min => {
      const list = document.querySelector('[data-testid="rsb-resource-table"]');
      const box = list?.getBoundingClientRect();
      return box && box.bottom <= innerHeight && box.height >= min;
    }, minHeight);
    assert.equal(await details.isVisible(), false, 'compact details stay closed until requested');
    return (await table.boundingBox()).height;
  };
  // Crossing 716px used to dock the inspector and reduce the list to one row.
  await page.setViewportSize({ width: 390, height: 715 });
  await page.waitForFunction(() => innerHeight === 715);
  const shorter = await expectList(4 * 56);
  await page.setViewportSize({ width: 390, height: 716 });
  await page.waitForFunction(() => innerHeight === 716);
  assert.ok(await expectList(4 * 56) >= shorter, 'a taller viewport preserves visible rows');
  await page.setViewportSize({ width: 390, height: 844 });
  await expectList(6 * 56);
  await id('rsb-toggle-details').click();
  await id('rsb-details-sheet').getByTestId('rsb-mapping-summary').waitFor();
  await page.keyboard.press('Escape');
  await id('rsb-details-sheet').waitFor({ state: 'hidden' });
  await id('rsb-toggle-filters').click();
  await page.getByRole('combobox', { name: '映射状态' }).waitFor();
  await id('rsb-toggle-filters').click();
  await id('rsb-toggle-editor-actions').click();
  for (const action of ['新增定义', '删除定义']) {
    const bounds = await id('rsb-resource-operations').getByRole('button', { name: action, exact: true }).boundingBox();
    assert.ok(bounds.x + bounds.width <= toolbar.x + toolbar.width,
      `${action} stays inside the narrow toolbar`);
  }
  await id('rsb-toggle-editor-actions').click();
  const headers = id('rsb-resource-table-header');
  for (const title of ['名称', '类型 / 子组', '文件大小', '映射状态']) {
    await headers.getByText(title, { exact: true }).waitFor();
  }
  const [head, body] = await Promise.all([headers.boundingBox(), row('LEAF').boundingBox()]);
  assert.equal(head.height, 38);
  assert.equal(body.height, 56);
  await actions.waitFor({ state: 'hidden' });
  await row('LEAF').getByTestId('rsb-resource-size').waitFor();
  await row('LEAF').click();
  await batchButton(1).waitFor();
  assert.equal(await preview.count(), 0, 'changing views does not carry a press into the new layout');
  const operations = await actions.boundingBox();
  assert.ok(operations.x >= toolbar.x && operations.x + operations.width <= toolbar.x + toolbar.width,
    'selection actions stay inside the compact toolbar');
  const listBox = await table.boundingBox();
  assert.ok(operations.y >= listBox.y + listBox.height, 'actions never cover a record');
  await id('rsb-toggle-details').click();
  await id('rsb-details-sheet').getByText('LEAF', { exact: true }).waitFor();
  await id('rsb-close-details').click();
  await batchButton(1).waitFor();
  await page.setViewportSize({ width: 390, height: 460 });
  await id('rsb-short-scroll').waitFor();
  await id('rsb-toggle-details').click();
  await id('rsb-details-sheet').getByText('LEAF', { exact: true }).waitFor();
  await id('rsb-close-details').click();
  await id('rsb-toggle-filters').click();
  await page.getByRole('combobox', { name: '映射状态' }).waitFor();
  assert.ok((await id('rsb-resource-table').boundingBox()).height >= 56, 'filters leave a full row on short phones');
  await row('LEAF').click();
  await batchButton(1).scrollIntoViewIfNeeded();
  console.log(engine, 'list + grid, option search, double-click preview, recursive ZIP, cancel and physical file location: OK');
}

async function small(page, engine) {
  await setup(page);
  const { id, button, tab, dialog, search, ready, pick, select, rename, save, download } = controls(page);
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-empty-dark.png`) });
  }
  await pick(id('rsb-open'), fixture);
  const filename = path.basename(fixture);
  await tab(filename).waitFor();
  await id('rsb-show-resources').click();
  await ready();
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-resources-dark.png`) });

  await select('LEAF');
  const before = await download(button('导出所选 (1)'), 'leaf.png');
  assert.deepEqual(await alpha(page, fs.readFileSync(await before.path())), [255, 255, 255, 255]);
  await button('编辑定义').click();
  await dialog.getByRole('textbox', { name: '裁剪 X', exact: true }).fill('9');
  await dialog.getByRole('button', { name: '应用修改', exact: true }).click();
  await dialog.getByRole('alert').waitFor();
  assert.equal(await id('rsb-unsaved').count(), 0, 'invalid geometry did not edit the archive');
  await dialog.getByRole('button', { name: '取消', exact: true }).click();

  await rename('ATLAS', 'RENAMED_ATLAS');
  await select('LEAF');
  await id('rsb-resource-details').getByText('RENAMED_ATLAS', { exact: true }).waitFor();
  await button('替换内容').click();
  const replace = async width => {
    await pick(id('rsb-pick-replacement'), {
      name: `replace-${width}.png`, mimeType: 'image/png', buffer: await png(page, width),
    });
    await dialog.getByText(new RegExp(`已选择：replace-${width}\\.png`)).waitFor();
    await dialog.getByRole('button', { name: '应用修改', exact: true }).click();
  };
  await replace(1);
  await dialog.getByRole('alert').waitFor();
  await replace(2);
  await dialog.waitFor({ state: 'hidden' });
  await ready();
  await select('LEAF', { open: true });
  await id('rsb-image-preview').waitFor();
  await button('关闭预览').click();
  const after = await download(button('导出所选 (1)'), 'leaf.png');
  assert.deepEqual(await alpha(page, fs.readFileSync(await after.path())), [0, 0, 0, 0]);

  await button(`关闭 ${filename}`).click();
  await button('放弃修改').waitFor();
  await button('取消').click();
  await tab(filename).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 1);
  const privateSaveError = 'Synthetic write error in /private/test/rsb-should-not-log/output.rsb';
  await page.evaluate(({ filename, privateSaveError }) => {
    const create = URL.createObjectURL;
    URL.createObjectURL = function (blob) {
      if (blob instanceof File && blob.name === filename) {
        URL.createObjectURL = create;
        throw privateSaveError;
      }
      return create.call(this, blob);
    };
  }, { filename, privateSaveError });
  await id('rsb-quick-save').click();
  await id('rsb-status').getByText(privateSaveError).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 1, 'a failed export leaves the live archive dirty');
  const saved = await save(filename);
  const bytes = fs.readFileSync(await saved.path());
  assert.notDeepEqual(bytes, fs.readFileSync(fixture));
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  await ready();
  assert.equal(await id('rsb-unsaved').count(), 0);
  await pick(id('rsb-new-tab'), { name: 'reopened.rsb', mimeType: 'application/octet-stream', buffer: bytes });
  await tab('reopened.rsb').waitFor();
  await ready();
  await select('RENAMED_ATLAS');
  await select('LEAF');
  const reopened = await download(button('导出所选 (1)'), 'leaf.png');
  assert.deepEqual(await alpha(page, fs.readFileSync(await reopened.path())), [0, 0, 0, 0]);
  await search.fill('');

  // The definition and content edits are available under the same state on a
  // narrow viewport, with the center list still usable.
  await page.setViewportSize({ width: 390, height: 844 });
  await ready();
  await select('LEAF');
  await id('rsb-toggle-editor-actions').click();
  await button('编辑定义').click();
  await dialog.getByRole('textbox', { name: '资源 ID', exact: true }).waitFor();
  await button('取消').click();
  await dialog.waitFor({ state: 'hidden' });
  await page.setViewportSize({ width: 1440, height: 960 });
  // The Web host defers resize by a frame. Wait for the desktop tab rail
  // before clicking +, which moves when the compact tabs grow to full size.
  await page.waitForFunction(() => document.querySelector(
    '[data-testid="rsb-workspace"] [data-testid="document-tab-frame"]'
  )?.getBoundingClientRect().width > 200);
  await pick(id('rsb-new-tab'), {
    name: 'rsb-should-not-log-file.rsb', mimeType: 'application/octet-stream', buffer: Buffer.from('not RSB'),
  });
  await id('rsb-status').getByText(/打开 RSB 失败/).waitFor();
  await tab('reopened.rsb').waitFor();
  const logs = (await copyConverterLogs(page)).split('\n').filter(line => line.includes('[RSB] '));
  for (const [message, count] of [
    ['[INFO] [ARCHIVE] Opened archive', 2],
    ['[ERROR] [ARCHIVE] Could not open archive', 1],
    ['[INFO] [ARCHIVE] Exported selected resources', 3],
    ['[ERROR] [ARCHIVE] Could not edit resource', 2],
    ['[INFO] [ARCHIVE] Edited resource; archive is not saved', 2],
    ['[ERROR] [ARCHIVE] Could not save archive', 1],
    ['[INFO] [ARCHIVE] Saved and verified archive', 1],
  ]) {
    assert.equal(logs.filter(line => line.endsWith(message)).length, count, message);
  }
  assert.ok(logs.some(line => line.endsWith('[INFO] [ARCHIVE] Indexed resources')));
  assert.doesNotMatch(logs.join('\n'), /rsb-should-not-log|reopened\.rsb|RENAMED_ATLAS|replace-\d|leaf\.png/);
  console.log(engine, 'definition + atlas pixels + failed edits + reopen + narrow layout + redacted logs: OK');
}

async function manifestImport(page, engine) {
  await setup(page);
  const { id, button, tab, dialog, row, ready, pick, select, search, save, download } = controls(page);
  await pick(id('rsb-open'), fixture);
  const original = path.basename(fixture);
  await id('rsb-show-resources').click();
  await ready();
  await select('CONFIG');
  const importManifest = file => pick(id('rsb-import-manifest'), file);
  const status = id('rsb-status');
  const json = (name, data) => ({ name, mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(data)) });

  await importManifest(json('not-a-manifest.json', {}));
  await status.getByText(/导入失败：.*缺少 groups/).waitFor();
  await ready();
  await row('CONFIG').waitFor();
  await id('rsb-resource-details').getByText('CONFIG', { exact: true }).waitFor();

  const external = 'EXTERNAL_CONFIG';
  await importManifest(json('extra.json', { slot_count: 1, groups: [{
    type: 'simple', id: 'Data_Common', resources: [
      { type: 'File', slot: 0, id: external, path: 'data/config.txt' },
    ],
  }] }));
  await status.getByText('已导入 extra.json · 1 个资源，仅用于映射', { exact: true }).waitFor();
  await ready();
  await select(external);
  await id('rsb-resource-details').getByText('外部清单 · extra.json', { exact: true }).waitFor();
  const exported = await download(button('导出所选 (1)'), 'config.txt');
  assert.equal(fs.readFileSync(await exported.path()).toString(), 'original config');

  await button('编辑定义').click();
  await dialog.getByRole('textbox', { name: '资源 ID', exact: true }).fill('EXTERNAL_RENAMED');
  await dialog.getByRole('button', { name: '应用修改', exact: true }).click();
  await dialog.getByRole('alert').waitFor();
  await button('取消').click();
  assert.equal(await id('rsb-unsaved').count(), 0, 'an external definition is not an archive edit');

  const imports = () => page.evaluate(() => window.rsbWorkerOperations.external_manifest);
  const beforeRescan = await imports();
  await id('rsb-rescan-catalog').click();
  await page.waitForFunction(count => window.rsbWorkerOperations.external_manifest > count, beforeRescan);
  await ready();
  await row(external).waitFor();
  assert.ok((await imports()) >= 3, 'including the rejected import, parsing ran off the UI thread');

  const saved = await save(original, true);
  const bytes = fs.readFileSync(await saved.path());
  assert.deepEqual(bytes, fs.readFileSync(fixture), 'external overlay is not saved inside the RSB');
  await pick(id('rsb-new-tab'), { name: 'mapping-check.rsb', mimeType: 'application/octet-stream', buffer: bytes });
  await tab('mapping-check.rsb').waitFor();
  await ready();
  await search.fill(external);
  await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
  await tab(original).click();
  await row(external).waitFor();
  console.log(engine, 'external RSB manifest, Worker validation, bounded read, read-only save and per-tab overlay: OK');
}

module.exports = { interactions, manifestImport, small };
