const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { chinaFixture, screenshots } = require('./fixtures.cjs');
const { png, readPng } = require('./images.cjs');
const { controls, setup } = require('./workspace.cjs');

// Inspect the bytes published for download independently of the editor.
function packet(bytes, index) {
  const row = bytes.readUInt32LE(44) + index * bytes.readUInt32LE(48);
  const start = bytes.readUInt32LE(row + 128);
  const payload = bytes.subarray(start, start + bytes.readUInt32LE(row + 132));
  assert.equal(payload.readUInt32LE(16), 2);
  assert.equal(bytes.readUInt32LE(row + 140), 2);
  return payload;
}

async function chinaPackets(page, engine) {
  await setup(page);
  const { id, button, tab, ready, pick, save, select, rename, download, rowAction } = controls(page);
  const capture = async name => {
    if (!screenshots) return;
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ animations: 'disabled', path: path.join(screenshots, `rsb-${engine}-${name}.png`) });
  };
  const file = path.basename(chinaFixture);
  const pixels = [221, 77, 33, 255];
  const exportLeaf = async () => {
    await select('LEAF');
    return readPng(page, await download(button('导出所选 (1)'), 'leaf.png'));
  };
  const showResources = async () => {
    if (await id('rsb-show-resources').getAttribute('aria-pressed') !== 'true') {
      await id('rsb-show-resources').click();
    }
    await ready();
  };

  await pick(id('rsb-open'), chinaFixture);
  await id('rsb-packet-row').and(page.getByRole('row', { name: 'Textures_768', exact: true })).click();
  await id('rsb-show-file-properties').click();
  const edit = id('rsb-packet-edit-dialog');
  await edit.getByRole('combobox', { name: '压缩方式' }).click();
  await page.getByRole('option', { name: 'Part 1 · Zstandard', exact: true }).waitFor();
  assert.equal(await page.getByRole('option', { name: /Part 0/ }).count(), 0);
  await page.keyboard.press('Escape');
  await edit.getByRole('button', { name: '取消', exact: true }).click();

  await showResources();
  assert.deepEqual(await exportLeaf(), { size: [2, 2], pixel: [20, 40, 60, 255] });
  await select('LEAF', { open: true });
  await id('rsb-image-preview').waitFor();
  await button('关闭预览').click();
  await button('替换内容').click();
  await pick(id('rsb-pick-replacement'), {
    name: 'leaf.png', mimeType: 'image/png', buffer: await png(page, 2, pixels),
  });
  const editor = id('rsb-resource-editor');
  await editor.getByRole('button', { name: '应用修改', exact: true }).click();
  await editor.waitFor({ state: 'hidden' });
  await ready();
  const baseline = await page.evaluate(() => window.rsbReads.bytes);
  await rename('CONFIG', 'CONFIG_EDIT');
  const extra = await page.evaluate(() => window.rsbReads.bytes) - baseline;
  assert.ok(extra < packet(fs.readFileSync(chinaFixture), 0).length, 'Do not reread the manifest packet to edit its definitions');

  const saved = await save(file);
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  const bytes = fs.readFileSync(await saved.path());
  const manifest = packet(bytes, 0);
  assert.equal(manifest.readUInt32LE(28), manifest.readUInt32LE(32));
  const texture = packet(bytes, 1);
  assert.equal(texture.readUInt32LE(44), texture.readUInt32LE(48));
  assert.equal(texture.readUInt32LE(texture.readUInt32LE(40)), 0xfd2fb528);
  assert.deepEqual(packet(bytes, 2), packet(fs.readFileSync(chinaFixture), 2));

  const name = 'reopened-china.rsb';
  await pick(id('rsb-new-tab'), { name, mimeType: 'application/octet-stream', buffer: bytes });
  await tab(name).waitFor();
  await showResources();
  assert.deepEqual(await exportLeaf(), { size: [2, 2], pixel: pixels });
  await select('CONFIG_EDIT');
  const text = await download(button('导出所选 (1)'), 'config.txt');
  assert.equal(fs.readFileSync(await text.path(), 'utf8'), 'original config');
  const operations = await page.evaluate(() => window.rsbWorkerOperations);
  assert.ok(operations.repack >= 2 && operations.save_plan === 1);
  assert.equal(operations.check_manifest, 2);

  // Removing both sources of profile evidence must warn before publishing.
  // Cancelling must keep the original changes pending for a second save.
  await id('rsb-show-files').click();
  const row = name => page.getByRole('row', { name, exact: true });
  const check = name => row(name).getByTestId('rsb-file-check');
  await id('rsb-file-archive-root').click();
  await check('Textures_768').click();
  await check('__MANIFESTGROUP__').click();
  if (await check('Data_Common').getAttribute('aria-checked') === 'true') await check('Data_Common').click();
  await id('archive-delete-selected').click();
  const dialog = id('rsb-delete-selected-dialog');
  await dialog.getByRole('button', { name: '删除', exact: true }).click();
  await dialog.waitFor({ state: 'hidden' });
  const review = id('rsb-save-review');
  await id('rsb-quick-save').click();
  await review.getByText(/国服版/).waitFor();
  await capture('china-save-review');
  await review.getByRole('button', { name: '取消', exact: true }).click();
  await review.waitFor({ state: 'hidden' });
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.save_plan), 1);
  await id('rsb-quick-save').click();
  const result = await download(review.getByRole('button', { name: '继续保存', exact: true }), name);
  const trimmed = fs.readFileSync(await result.path());
  assert.deepEqual(packet(trimmed, 0), packet(bytes, 2));

  // Reopening the download in a fresh tab cannot inherit the previous profile.
  await pick(id('rsb-new-tab'), { name: 'trimmed.rsb', mimeType: 'application/octet-stream', buffer: trimmed });
  await tab('trimmed.rsb').waitFor();
  const profile = id('rsb-file-profile').getByRole('button', { name: '国服版', exact: true });
  await profile.click();
  await id('rsb-file-profile').getByRole('button', { name: '国服版', pressed: true }).waitFor();
  await id('rsb-file-profile').getByText(/仅对当前标签页生效/).waitFor();
  assert.equal(await id('rsb-file-inspector').getByText('索引警告', { exact: true }).count(), 0);
  await capture('china-profile');
  await row('Data_Common').dblclick();
  await row(/^data$/i).dblclick();
  await row(/^config\.txt$/i).waitFor();

  // Physical-only changes must be checked even without opening the catalog.
  await pick(id('rsb-new-tab'), { name: 'single-manifest.rsb', mimeType: 'application/octet-stream', buffer: bytes });
  await tab('single-manifest.rsb').waitFor();
  await row('__MANIFESTGROUP__').dblclick();
  await row(/^properties$/i).dblclick();
  await (await rowAction(row(/^resources\.newton$/i), '删除')).click();
  const deletion = id('rsb-packet-file-dialog');
  await deletion.getByRole('button', { name: '确认删除', exact: true }).click();
  await deletion.waitFor({ state: 'hidden' });
  await id('rsb-quick-save').click();
  await review.getByText(/缺少原本配对的清单 .*RESOURCES\.NEWTON/).waitFor();
  await capture('manifest-review');
  await review.getByRole('button', { name: '取消', exact: true }).click();
  await review.waitFor({ state: 'hidden' });
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.save_plan), 2);
  await id('rsb-quick-save').click();
  const confirm = review.getByRole('button', { name: '继续保存', exact: true });
  const single = await download(confirm, 'single-manifest.rsb');
  const unpaired = fs.readFileSync(await single.path());
  assert.deepEqual(packet(unpaired, 1), texture);
  assert.deepEqual(packet(unpaired, 2), packet(bytes, 2));
  await pick(id('rsb-new-tab'), { name: 'confirmed.rsb', mimeType: 'application/octet-stream', buffer: unpaired });
  await tab('confirmed.rsb').waitFor();
  await row('__MANIFESTGROUP__').dblclick();
  await row(/^properties$/i).dblclick();
  await row(/^resources\.rton$/i).waitFor();
  assert.equal(await row(/^resources\.newton$/i).count(), 0);
  console.log(engine, 'China v4 PTX, dual manifests, bounded edits, save review and manual profile: OK');
}

module.exports = { chinaPackets };
