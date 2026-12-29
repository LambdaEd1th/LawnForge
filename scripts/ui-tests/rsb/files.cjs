const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { copyConverterLogs } = require('../converter-logs.cjs');
const { fixture, navigationFixture, screenshots } = require('./fixtures.cjs');
const { controls, setup } = require('./workspace.cjs');
const { storedZipEntries } = require('./zip.cjs');

async function physicalSelection(page, engine) {
  await setup(page);
  const { id, button, pick, download, save, rowAction } = controls(page);
  const row = name => page.getByRole('row', { name, exact: true });
  const check = name => row(name).getByTestId('rsb-file-check');
  const master = id('archive-select-all');
  const count = id('archive-selection-count');
  const search = page.getByPlaceholder('搜索当前位置');
  const dialog = id('rsb-delete-selected-dialog');
  const kind = id('rsb-file-kind').getByRole('combobox');
  const chooseKind = async name => {
    await kind.click();
    await page.getByRole('option', { name, exact: true }).click();
  };
  const zip = async (trigger, filename) =>
    storedZipEntries(fs.readFileSync(await (await download(trigger, filename)).path()));
  const confirm = async action => {
    await dialog.getByRole('button', { name: action, exact: true }).click();
    await dialog.waitFor({ state: 'hidden' });
  };
  const renameOutOfFilter = async (entry, query, name, packet) => {
    await search.fill(query);
    await (await rowAction(entry, '重命名')).click();
    const edit = id(packet ? 'rsb-packet-edit-dialog' : 'rsb-packet-file-dialog');
    await edit.getByRole('textbox', { name: packet ? '新名称' : '文件名', exact: true }).fill(name);
    await edit.getByRole('button', { name: packet ? '应用' : '确认重命名', exact: true }).click();
    await edit.waitFor({ state: 'hidden' });
    assert.equal(await search.inputValue(), query);
    assert.equal(await count.count(), 0, 'a hidden row cannot participate in later batch actions');
    assert.equal(await master.getAttribute('aria-checked'), 'false');
    assert.ok(await id('rsb-extract-selected').isDisabled());
    await search.fill('');
    await check(name).waitFor();
  };
  const screenshot = async name => {
    if (!screenshots) return;
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-selection-${name}.png`) });
  };

  await pick(id('rsb-open'), fixture);
  const data = 'Data_Common';
  let textures = 'Textures_768';
  const manifest = '__MANIFESTGROUP__';
  await check(data).waitFor();
  await chooseKind('RSG 包');
  assert.equal(await check(data).getAttribute('aria-label'), '选择 Data_Common');
  const reads = await page.evaluate(() => window.rsbReads.calls);
  await check(data).press('Enter');
  assert.equal(await master.getAttribute('aria-checked'), 'mixed');
  assert.equal(await row(data).getAttribute('aria-selected'), 'true');
  await check(data).press('Space');
  assert.equal(await master.getAttribute('aria-checked'), 'false');
  await id('rsb-packet-row').first().click();
  await id('rsb-packet-row').last().click({ modifiers: ['Shift'] });
  assert.equal(await master.getAttribute('aria-checked'), 'true');
  await row(manifest).click({ modifiers: ['ControlOrMeta'] });
  await count.getByText('已选 2 项').waitFor();
  assert.equal(await page.evaluate(() => window.rsbReads.calls), reads, 'multi-selection must not unpack RSG files');
  await button('名称').click();
  assert.equal(await check(data).getAttribute('aria-checked'), 'true');
  assert.equal(await check(textures).getAttribute('aria-checked'), 'true');
  await id('archive-multi-inspector').waitFor();
  await screenshot('packets');
  await row(data).click({ button: 'right' });
  for (const name of ['打开', '重命名', '属性', '替换 RSG']) {
    assert.ok(await page.getByRole('menuitem', { name, exact: true }).isDisabled(), name);
  }
  const packets = await zip(page.getByRole('menuitem', { name: '提取', exact: true }), path.basename(fixture).replace(/\.[^.]+$/, '-packets.zip'));
  assert.deepEqual([...packets.keys()].sort(), ['Data_Common.rsg', 'Textures_768.rsg']);
  const input = fs.readFileSync(fixture);
  for (const bytes of packets.values()) assert.ok(bytes.length > 0 && input.includes(bytes));

  // Hold the first raw slice, cancel, then release the read. No partial ZIP
  // should appear, and the same selection should be ready for another action.
  const downloads = [];
  const record = download => downloads.push(download.suggestedFilename());
  page.on('download', record);
  await page.evaluate(() => {
    const read = Blob.prototype.arrayBuffer;
    Blob.prototype.arrayBuffer = function () {
      Blob.prototype.arrayBuffer = read;
      return new Promise(resolve => { window.rsbResumeRaw = () => resolve(read.call(this)); });
    };
  });
  await id('rsb-extract-selected').click();
  await page.waitForFunction(() => window.rsbResumeRaw);
  assert.ok(await master.isDisabled());
  await id('rsb-cancel-extraction').click();
  await page.evaluate(() => window.rsbResumeRaw());
  await id('rsb-status').getByText('已取消导出，未保存文件', { exact: true }).waitFor();
  page.off('download', record);
  assert.deepEqual(downloads, []);
  await count.getByText('已选 2 项').waitFor();
  await id('archive-delete-selected').click();
  await dialog.getByText(/2 个 RSG 包.*1 个 PTX/).waitFor();
  await confirm('取消');
  assert.equal(await id('rsb-unsaved').count(), 0);
  await row(data).press('Enter');
  await check(/^data$/i).waitFor();
  assert.equal(await kind.innerText(), '全部项目');
  await id('rsb-file-back').click();
  await count.getByText('已选 2 项').waitFor();
  assert.equal(await kind.innerText(), 'RSG 包');
  await id('archive-clear-selection').click();
  assert.ok(await id('rsb-extract-selected').isDisabled());
  await renameOutOfFilter(row(textures), 'e', 'Atlas_768', true);
  textures = 'Atlas_768';
  await row(data).dblclick();
  await check(/^data$/i).waitFor();
  await chooseKind('文件夹');
  await master.click();
  await row(/^data$/i).press('Enter');
  await check(/^config\.txt$/i).waitFor();
  await id('rsb-file-up').click();
  await check(/^data$/i).waitFor();
  assert.equal(await kind.innerText(), '文件夹');
  assert.equal(await master.getAttribute('aria-checked'), 'true');
  await chooseKind('全部项目');

  // A directory, a file and an unselected sibling. Repacking must happen once.
  const file = (name, bytes) => ({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(bytes) });
  await id('rsb-new-item').click();
  await pick(id('rsb-packet-add-files'), [file('readme.txt', 'read me'), file('other.txt', 'keep')]);
  await id('rsb-packet-import-dialog').getByRole('button', { name: '添加', exact: true }).click();
  await check(/^readme\.txt$/i).waitFor();
  await renameOutOfFilter(row(/^other\.txt$/i), 'r', 'kept.txt', false);
  await row(/^data$/i).click();
  await check(/^readme\.txt$/i).click();
  await count.getByText('已选 2 项').waitFor();
  await screenshot('files');
  const files = await zip(id('rsb-extract-selected'), 'Data_Common-files.zip');
  assert.deepEqual([...files].map(([key, bytes]) => [key.toLowerCase(), bytes.toString()]).sort(),
    [['data/config.txt', 'original config'], ['readme.txt', 'read me']]);

  await page.setViewportSize({ width: 320, height: 640 });
  await id('rsb-file-inspector').waitFor({ state: 'hidden' });
  await count.getByText('2', { exact: true }).waitFor();
  await screenshot('compact');
  for (const name of ['archive-clear-selection', 'rsb-extract-selected', 'rsb-show-file-properties']) {
    const box = await id(name).boundingBox();
    assert.ok(box.x >= 0 && box.x + box.width <= 320, `${name} is clipped: ${JSON.stringify(box)}`);
  }
  await id('rsb-show-file-properties').click();
  await id('rsb-file-properties').getByTestId('archive-delete-selected').click();
  await confirm('取消');
  await page.setViewportSize({ width: 1440, height: 960 });
  await id('archive-multi-inspector').waitFor();
  const before = await page.evaluate(() => window.rsbWorkerOperations.repack);
  await (await rowAction(row(/^readme\.txt$/i), '删除')).click();
  await dialog.getByText(/所选的 2 项.*2 个条目/).waitFor();
  await confirm('删除');
  await check(/^kept\.txt$/i).waitFor();
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.repack), before + 1);
  assert.equal(await id('rsb-file-check').count(), 1);
  await id('rsb-file-archive-root').click();
  await check(textures).click();
  await check(manifest).click();
  if (await check(data).getAttribute('aria-checked') === 'true') await check(data).click();
  await id('archive-delete-selected').click();
  await confirm('删除');
  await check(data).waitFor();
  assert.equal(await id('rsb-file-check').count(), 1);
  const result = await save(path.basename(fixture));
  await pick(id('rsb-new-tab'), file('selected-copy.rsb', fs.readFileSync(await result.path())));
  await page.getByRole('tab', { name: 'selected-copy.rsb' }).waitFor();
  await row(data).dblclick();
  await check(/^kept\.txt$/i).waitFor();
  assert.equal(await id('rsb-file-check').count(), 1);

  // Virtualized rows, a filtered master checkbox and separate keyboard scopes.
  await pick(id('rsb-new-tab'), navigationFixture);
  await check('Nav_Packet_000').waitFor();
  await search.fill('Nav_Packet');
  await check(data).waitFor({ state: 'hidden' });
  await search.press('ControlOrMeta+a');
  assert.equal(await master.getAttribute('aria-checked'), 'false');
  await master.click();
  await count.getByText('已选 96 项').waitFor();
  assert.ok(await id('rsb-file-check').count() < 96);
  await search.fill('Nav_Packet_038');
  await count.waitFor({ state: 'hidden' });
  await row('Nav_Packet_038').dblclick();
  await row(/^scroll$/i).dblclick();
  const folder = row(/^aa_nested$/i);
  await folder.press('Control+a');
  await count.getByText('已选 129 项').waitFor();
  await folder.press('Escape');
  assert.equal(await master.getAttribute('aria-checked'), 'false');
  await search.fill('item0');
  await master.click();
  await count.getByText('已选 100 项').waitFor();
  const filtered = await zip(id('rsb-extract-selected'), 'Nav_Packet_038-files.zip');
  assert.equal(filtered.size, 100);
  for (const [name, bytes] of filtered) {
    assert.match(name, /^scroll\/item0\d\d\.txt$/i);
    assert.deepEqual(bytes, Buffer.from([Number(name.match(/\d+/)[0])]));
  }
  const logs = (await copyConverterLogs(page)).split('\n').filter(line => line.includes('[RSB] '));
  const extractions = logs.filter(line => line.endsWith('[INFO] [ARCHIVE] Extracted selected archive entries'));
  assert.equal(extractions.length, 3, 'the cancelled export must not count as a completed extraction');
  assert.doesNotMatch(logs.join('\n'), /selected-copy\.rsb|Nav_Packet_038|readme\.txt|Exported selected resources/);
  console.log(engine, 'physical RSG and folder/file multi-selection, filtered ZIP, compact inspector, delete and reopen: OK');
}

async function physicalFiles(page, engine) {
  await setup(page);
  const { id, button, tab, pick, download, save, ready, select, extractPhysical, rowAction } = controls(page);
  const status = id('rsb-status');
  const dialog = id('rsb-packet-file-dialog');
  const importer = id('rsb-packet-import-dialog');
  const original = path.basename(fixture);
  const file = (name, content) => ({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(content) });
  const row = name => id('rsb-packet-file-row').filter({ has: page.getByText(name, { exact: true }) });
  const packet = name => id('rsb-packet-row').filter({ hasText: name });
  const folder = name => id('rsb-packet-directory-row').and(page.getByRole('row', { name }));
  const replaceFile = async (row, files) => pick(await rowAction(row, '替换文件'), files);
  const addOrdinary = async files => {
    await id('rsb-new-item').click();
    await pick(id('rsb-packet-add-files'), files);
    await importer.getByRole('button', { name: '添加', exact: true }).click();
  };
  const config = () => row(/^config\.txt$/i);
  const atlas = () => row(/^test\.ptx$/i);
  const enterData = async () => {
    // Keep the two double-clicks consecutive, without waiting between views.
    await packet(/Data_Common/i).dblclick();
    await folder(/^data$/i).dblclick();
    await config().waitFor();
  };

  await pick(id('rsb-open'), fixture);
  await enterData();
  await addOrdinary(file('CONFIG.TXT', 'should not overwrite'));
  await status.getByText(/修改失败：.*已存在/).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 0);

  await addOrdinary([file('bonus.dat', 'new binary contents'), file('keep.txt', 'temporary')]);
  const bonus = row(/^bonus\.dat$/i);
  const keep = row(/^keep\.txt$/i);
  await bonus.waitFor();
  await keep.waitFor();
  assert.equal(await id('rsb-unsaved').count(), 1);
  await replaceFile(config(), file('unrelated-name.txt', 'changed config'));
  await status.getByText(/已替换 .*config\.txt/i).waitFor();
  const replaced = await extractPhysical(config(), 'config.txt');
  assert.equal(fs.readFileSync(await replaced.path()).toString(), 'changed config');

  await (await rowAction(bonus, '重命名')).click();
  await dialog.getByRole('textbox', { name: '文件名', exact: true }).fill('KEEP.txt');
  await dialog.getByRole('button', { name: '确认重命名' }).click();
  await dialog.getByRole('alert').getByText(/已存在/).waitFor();
  await dialog.getByRole('textbox', { name: '文件名', exact: true }).fill('reviewed.dat');
  await dialog.getByRole('button', { name: '确认重命名' }).click();
  await dialog.waitFor({ state: 'hidden' });
  await row(/^reviewed\.dat$/i).waitFor();
  assert.equal(await bonus.count(), 0);
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-file-edits.png`) });
  }

  await (await rowAction(keep, '删除')).click();
  await dialog.getByRole('button', { name: '取消', exact: true }).click();
  await keep.waitFor();
  await (await rowAction(keep, '删除')).click();
  await dialog.getByRole('button', { name: '确认删除', exact: true }).click();
  await dialog.waitFor({ state: 'hidden' });
  await keep.waitFor({ state: 'hidden' });

  await id('rsb-file-archive-root').click();
  await packet(/Textures_768/i).dblclick();
  await folder(/^atlases$/i).dblclick();
  await replaceFile(atlas(), file('invalid.ptx', [0]));
  await status.getByText(/替换 PTX 与当前尺寸\/格式不匹配/).waitFor();
  await replaceFile(atlas(), file('matching-size.ptx', Array.from({ length: 64 }, (_, i) => [10, 20, 30, 255][i % 4])));
  await status.getByText(/已替换 .*test\.ptx/i).waitFor();
  await (await rowAction(atlas(), '删除')).click();
  await dialog.getByRole('button', { name: '确认删除', exact: true }).click();
  await atlas().waitFor({ state: 'hidden' });

  const saved = await save(original);
  const bytes = fs.readFileSync(await saved.path());
  assert.notDeepEqual(bytes, fs.readFileSync(fixture));
  await status.getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 0);
  await pick(id('rsb-new-tab'), file('physical-roundtrip.rsb', bytes));
  await tab('physical-roundtrip.rsb').waitFor();
  await enterData();
  const reviewed = row(/^reviewed\.dat$/i);
  const exported = await extractPhysical(reviewed, 'reviewed.dat');
  assert.equal(fs.readFileSync(await exported.path()).toString(), 'new binary contents');
  assert.equal(await keep.count(), 0);

  // The logical configuration definition still maps to the replaced bytes;
  // removal of the physical PTX leaves its old atlas definition unmapped.
  await id('rsb-show-resources').click();
  await ready();
  await select('CONFIG');
  const mapped = await download(button('导出所选 (1)'), 'config.txt');
  assert.equal(fs.readFileSync(await mapped.path()).toString(), 'changed config');
  await select('ATLAS', { open: true });
  await id('rsb-resource-details').getByText('未找到', { exact: true }).waitFor();
  assert.equal(await id('rsb-preview-dialog').count(), 0, 'a missing atlas cannot open a preview');
  assert.ok(await page.evaluate(() => window.rsbWorkerOperations.repack >= 6), 'file edits repack in Workers');
  console.log(engine, 'physical RSG add, replace, rename, delete, collision protection, PTX validation and reopen: OK');
}

module.exports = { physicalFiles, physicalSelection };
