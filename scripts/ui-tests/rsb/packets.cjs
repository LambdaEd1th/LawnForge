const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { replacementRsg, screenshots, widePtxFixture } = require('./fixtures.cjs');
const { png, readPng } = require('./images.cjs');
const { controls, resizeDialog, setup } = require('./workspace.cjs');
const { storedZipEntries } = require('./zip.cjs');

async function packetOperations(page, engine) {
  await setup(page);
  const { id, pick, download, save, extractPhysical, rowAction } = controls(page);
  const edit = id('rsb-packet-edit-dialog');
  const extract = id('rsb-extract-selected');
  const status = id('rsb-status');
  const title = path.basename(widePtxFixture);
  const packet = name => id('rsb-packet-row').and(page.getByRole('row', { name, exact: true }));
  const choose = async (field, name) => {
    await page.getByRole('combobox', { name: field, exact: true }).click();
    await page.getByRole('option', { name, exact: true }).click();
  };
  const confirm = name => edit.getByRole('button', { name, exact: true }).click();
  const selected = async name => {
    await packet(name).waitFor();
    return packet(name).getAttribute('aria-selected');
  };

  await pick(id('rsb-open'), widePtxFixture);
  await packet('Data_Common').waitFor();
  await choose('项目类型筛选', '文件');
  await packet('Data_Common').waitFor({ state: 'hidden' });
  await choose('项目类型筛选', 'RSG 包');
  await pick(await rowAction(packet('Textures_768'), '替换 RSG'), replacementRsg);
  await status.getByText(/必须保持 1 个 Part 1/).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 0);

  await id('rsb-new-item').click();
  const name = edit.getByRole('textbox', { name: 'RSG 名称', exact: true });
  assert.equal(await name.inputValue(), 'NewRsg');
  await name.fill('DATA_COMMON');
  await confirm('创建');
  await edit.getByRole('alert').getByText(/已存在/).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 0);
  await name.fill('Inserted_Test');
  await confirm('创建');
  await edit.waitFor({ state: 'hidden' });
  assert.equal(await selected('Inserted_Test'), 'true');
  await pick(await rowAction(packet('Inserted_Test'), '替换 RSG'), replacementRsg);
  await status.getByText(/已替换 Inserted_Test · 1 个文件/).waitFor();

  await (await rowAction(packet('Inserted_Test'), '重命名')).click();
  await edit.getByRole('textbox', { name: '新名称', exact: true }).fill('Review_Packet');
  await confirm('应用');
  await edit.waitFor({ state: 'hidden' });
  assert.equal(await selected('Review_Packet'), 'true');
  await id('rsb-show-file-properties').click();
  await choose('压缩方式', 'Raw');
  await confirm('应用');
  await edit.waitFor({ state: 'hidden' });
  await status.getByText(/已修改 RSG Review_Packet 的属性/).waitFor();

  await choose('项目类型筛选', '全部项目');
  await packet('Data_Common').dblclick();
  const dataFolder = id('rsb-packet-directory-row').and(page.getByRole('row', { name: /^data$/i }));
  await dataFolder.waitFor();
  await choose('项目类型筛选', '文件');
  await dataFolder.waitFor({ state: 'hidden' });
  await choose('项目类型筛选', '文件夹');
  await dataFolder.click();
  const zip = await download(extract, 'Data_Common.zip');
  const entries = [...storedZipEntries(fs.readFileSync(await zip.path()))];
  assert.deepEqual(entries.map(([name, bytes]) => [name.toLowerCase(), bytes.toString()]), [['data/config.txt', 'original config']]);

  await id('rsb-file-archive-root').click();
  await choose('项目类型筛选', '全部项目');
  await packet('Preview_Wide').click();
  const originalWide = fs.readFileSync(await (await download(extract, 'Preview_Wide.rsg')).path());
  await (await rowAction(packet('Textures_768'), '删除')).click();
  await edit.getByText(/及其 1 个 PTX/).waitFor();
  await confirm('取消');
  await edit.waitFor({ state: 'hidden' });
  await packet('Textures_768').waitFor();
  await (await rowAction(packet('Textures_768'), '删除')).click();
  await confirm('确认删除');
  await edit.waitFor({ state: 'hidden' });
  await packet('Textures_768').waitFor({ state: 'hidden' });
  await packet('Preview_Wide').dblclick();
  await id('rsb-packet-file-row').filter({ hasText: /wide\.ptx/i }).click();
  const inspector = id('rsb-file-inspector');
  await inspector.getByText('#0', { exact: true }).waitFor();
  await inspector.getByTestId('rsb-physical-ptx-thumbnail').waitFor();
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-packet-edit.png`) });
  }

  const output = await save(title);
  await status.getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.save_plan), 1);
  const bytes = fs.readFileSync(await output.path());
  await pick(id('rsb-new-tab'), { name: 'rsg-confirmed.rsb', mimeType: 'application/octet-stream', buffer: bytes });
  await packet('Review_Packet').waitFor();
  assert.equal(await packet('Textures_768').count(), 0);
  assert.equal(await packet('Inserted_Test').count(), 0);
  await packet('Preview_Wide').click();
  const verifiedWide = await download(extract, 'Preview_Wide.rsg');
  assert.deepEqual(fs.readFileSync(await verifiedWide.path()), originalWide);
  await packet('Review_Packet').dblclick();
  await id('rsb-packet-directory-row').filter({ hasText: /^packet/i }).dblclick();
  const extracted = await extractPhysical(id('rsb-packet-file-row').filter({ hasText: /new\.txt/i }), 'new.txt');
  assert.equal(fs.readFileSync(await extracted.path()).toString(), 'imported packet content');
  console.log(engine, 'RSG add/rename/replace/properties/delete, filtering, directory ZIP, reindexed PTX and unchanged payload after reopen: OK');
}

async function packetContents(page, engine) {
  await setup(page);
  const { id, pick, download, save, tab, extractPhysical, rowAction } = controls(page);
  const dialog = id('rsb-packet-file-dialog');
  const importer = id('rsb-packet-import-dialog');
  const attrs = id('rsb-packet-attributes-dialog');
  const checkTextureFields = async () => {
    const [pathField, ...numbers] = await attrs.getByRole('textbox').evaluateAll(fields => fields.map(input => {
      const shell = input.parentElement;
      const { x, y, width, height } = shell.getBoundingClientRect();
      return { x, y, width, height, radius: getComputedStyle(shell).borderRadius };
    }));
    assert.equal(numbers.length, 6, 'the wide PTX fixture includes both extended fields');
    for (const item of [pathField, ...numbers]) {
      assert.deepEqual([item.height, item.radius], [40, '12px'], 'PTX uses shared property fields');
    }
    for (let i = 0; i < numbers.length; i += 2) {
      const a = numbers[i], b = numbers[i + 1];
      assert.ok(a.y > (numbers[i - 2] ?? pathField).y && a.y === b.y, 'each pair has its own row');
      assert.ok(a.x + a.width < b.x && b.x + b.width <= pathField.x + pathField.width + 1,
        'the paired inputs stay within the path field width');
    }
  };
  const details = id('rsb-file-inspector');
  const rows = idName => name => id(idName).and(page.getByRole('row', { name, exact: true }));
  const packet = rows('rsb-packet-row');
  const folder = rows('rsb-packet-directory-row');
  const row = rows('rsb-packet-file-row');
  const at = name => id('rsb-file-path').getByRole('button', { name, exact: true }).waitFor();
  const button = (where, name) => where.getByRole('button', { name, exact: true });
  const selectApple = async () => {
    const apple = button(details, 'Apple');
    await apple.click();
    await apple.and(page.locator('[aria-pressed="true"]')).waitFor();
  };
  const field = (where, name) => where.getByRole('textbox', { name, exact: true });
  const chooseFiles = async files => {
    await id('rsb-new-item').click();
    await pick(id('rsb-packet-add-files'), files);
  };
  const file = (name, bytes, type = 'application/octet-stream') => ({ name, mimeType: type, buffer: Buffer.from(bytes) });
  const importFile = async (file, mode) => {
    await chooseFiles(file);
    if (mode) await button(importer, mode).click();
    await button(importer, mode ? '继续' : '添加').click();
  };
  const enterPacket = async name => { await id('rsb-file-archive-root').click(); await packet(name).dblclick(); };
  const createFolder = async (name, collision) => {
    await id('rsb-new-item').click();
    await id('rsb-packet-new-folder').click();
    if (collision) {
      await field(dialog, '文件夹名称').fill(collision);
      await button(dialog, '创建').click();
      await dialog.getByRole('alert').getByText(/已存在/).waitFor();
      assert.equal(await id('rsb-unsaved').count(), 0);
    }
    await field(dialog, '文件夹名称').fill(name);
    await button(dialog, '创建').click();
    await dialog.waitFor({ state: 'hidden' });
  };

  await pick(id('rsb-open'), widePtxFixture);
  await packet('Data_Common').dblclick();
  await createFolder('draft', 'DATA');
  assert.equal(await id('rsb-unsaved').count(), 0, 'empty folders do not change the RSB');
  await folder('draft').dblclick();
  await at('draft');
  await importFile(file('memo.txt', 'saved in a folder'));
  await row(/^memo\.txt$/i).waitFor();
  await id('rsb-file-up').click();
  await (await rowAction(folder(/^draft$/i), '重命名')).click();
  await field(dialog, '文件夹名称').fill('reviewed');
  await button(dialog, '确认重命名').click();
  await dialog.waitFor({ state: 'hidden' });
  await folder(/^reviewed$/i).waitFor();
  await createFolder('not-persisted');
  await folder('not-persisted').waitFor();

  await enterPacket('Textures_768');
  await folder(/^atlases$/i).dblclick();
  const rawPixel = [15, 35, 55, 255];
  const rawBytes = Buffer.from(Array.from({ length: 64 }, (_, i) => rawPixel[i % 4]));
  await importFile(file('raw.ptx', rawBytes), '作为 PTX 纹理添加');
  assert.equal(await field(attrs, '宽度').inputValue(), '4', 'raw PTX takes defaults from the current packet');
  await checkTextureFields();
  await field(attrs, '宽度').fill('8');
  await button(attrs, '添加').click();
  await attrs.getByRole('alert').getByText(/PTX 数据与当前尺寸\/格式不匹配/).waitFor();
  assert.equal(await row(/^raw\.ptx$/i).count(), 0);
  await field(attrs, '宽度').fill('4');
  await button(attrs, '添加').click();
  await attrs.waitFor({ state: 'hidden' });
  await row(/^raw\.ptx$/i).click();
  await details.getByText('#1', { exact: true }).waitFor();

  await id('rsb-show-file-properties').click();
  await field(attrs, '归档路径').fill('reviews/flat.ptx');
  await field(attrs, '宽度').fill('2');
  await field(attrs, '高度').fill('8');
  await field(attrs, 'Pitch').fill('8');
  await field(attrs, '缩放').fill('100');
  await button(attrs, '应用').click();
  await attrs.waitFor({ state: 'hidden' });
  await at('reviews');
  assert.equal(await row(/^flat\.ptx$/i).getAttribute('aria-selected'), 'true');
  const exportPng = async (name, where = details) => readPng(page, await download(button(where, '导出 PNG'), name));
  assert.deepEqual(await exportPng('flat.png'), { size: [2, 8], pixel: rawPixel });

  const inputPixel = [30, 60, 100, 255];
  await selectApple();
  await importFile(file('paint.png', await png(page, 4, inputPixel), 'image/png'), '编码为 PTX 纹理');
  await attrs.getByRole('combobox', { name: '编码布局', exact: true }).waitFor();
  assert.equal(await field(attrs, '归档路径').inputValue(), 'reviews/paint.ptx');
  await field(attrs, '宽度').fill('2');
  await field(attrs, '高度').fill('2');
  await field(attrs, 'Pitch').fill('8');
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-texture-import.png`) });
  }
  await button(attrs, '添加').click();
  await attrs.waitFor({ state: 'hidden' });
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.encode), 1);
  assert.deepEqual(await exportPng('paint.png'), { size: [2, 2], pixel: inputPixel });

  await enterPacket('Preview_Wide');
  await row(/^wide\.ptx$/i).click();
  await details.getByText('#3', { exact: true }).waitFor();
  await enterPacket('Textures_768');
  await (await rowAction(folder(/^atlases$/i), '删除')).click();
  await button(dialog, '确认删除').click();
  await folder(/^atlases$/i).waitFor({ state: 'hidden' });
  await enterPacket('Preview_Wide');
  await row(/^wide\.ptx$/i).click();
  await details.getByText('#2', { exact: true }).waitFor();
  assert.deepEqual(await exportPng('wide.png'), { size: [1024, 4], pixel: [60, 40, 20, 255] });

  const output = await save(path.basename(widePtxFixture));
  const saved = fs.readFileSync(await output.path());
  await pick(id('rsb-new-tab'), file('contents-copy.rsb', saved));
  await tab('contents-copy.rsb').waitFor();
  await packet('Data_Common').dblclick();
  await folder(/^reviewed$/i).dblclick();
  const note = await extractPhysical(row(/^memo\.txt$/i), 'memo.txt');
  assert.equal(fs.readFileSync(await note.path()).toString(), 'saved in a folder');
  await id('rsb-file-up').click();
  await folder(/^reviewed$/i).waitFor();
  assert.equal(await folder('not-persisted').count(), 0);

  await enterPacket('Textures_768');
  await folder(/^reviews$/i).dblclick();
  assert.equal(await folder(/^atlases$/i).count(), 0);
  await row(/^flat\.ptx$/i).click();
  await details.getByText('#0', { exact: true }).waitFor();
  assert.deepEqual(await exportPng('flat.png'), { size: [2, 8], pixel: rawPixel });
  const raw = await extractPhysical(row(/^flat\.ptx$/i), 'flat.ptx');
  assert.deepEqual(fs.readFileSync(await raw.path()), rawBytes, 'editing texture attributes did not modify raw texels');
  await row(/^paint\.ptx$/i).click();
  await details.getByText('#1', { exact: true }).waitFor();
  await selectApple();
  assert.deepEqual(await exportPng('paint.png'), { size: [2, 2], pixel: inputPixel });
  await page.setViewportSize({ width: 390, height: 844 });
  await id('rsb-show-file-properties').click();
  await id('rsb-edit-compact-properties').click();
  await attrs.waitFor();
  assert.equal(await field(attrs, '宽度').inputValue(), '2');
  await field(attrs, '宽度').fill('3');
  const cancel = button(attrs, '取消');
  for (const [width, height] of [[320, 568], [844, 320]]) {
    await resizeDialog(page, 'rsb-packet-attributes-dialog', width, height, 520);
    await checkTextureFields();
    assert.equal(await field(attrs, '宽度').inputValue(), '3', 'resizing keeps pending changes');
    const before = await cancel.boundingBox();
    const last = field(attrs, '缩放');
    await last.scrollIntoViewIfNeeded();
    const end = await last.boundingBox();
    assert.ok(end.y >= 0 && end.y + end.height <= before.y && before.y + before.height <= height);
    assert.deepEqual(await cancel.boundingBox(), before, 'scrolling to the last property keeps the footer fixed');
  }
  await cancel.click();
  console.log(engine, 'folders, raw and raster Part 1 import, Worker encode, metadata, preserved pixels and compact editing after reopen: OK');
}

module.exports = { packetContents, packetOperations };
