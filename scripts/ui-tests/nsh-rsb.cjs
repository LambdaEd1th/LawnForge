// Generate the fixture with:
// RSB_EDIT_FIXTURE_PATH="$PWD/target/resource-edit.rsb" cargo test -p rsb-tool --lib write_browser_fixture_when_requested
// Serve the packaged NSH Web build before running this script.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixture = process.env.RSB_EDIT_FIXTURE_PATH || path.join(__dirname, '../../target/resource-edit.rsb');
const screenshots = process.env.NSH_SCREENSHOT_DIR;

function sparseArchive(output, byteLength) {
  fs.copyFileSync(fixture, output);
  const fd = fs.openSync(output, 'r+');
  try {
    const header = Buffer.alloc(112);
    assert.equal(fs.readSync(fd, header, 0, header.length, 0), header.length);
    const count = header.readUInt32LE(40);
    const table = header.readUInt32LE(44);
    const stride = header.readUInt32LE(48);
    const record = Buffer.alloc(136);
    for (let i = 0; i < count; i++) {
      const position = table + i * stride;
      assert.equal(fs.readSync(fd, record, 0, record.length, position), record.length);
      const name = record.subarray(0, 128).toString().replace(/\0.*$/, '');
      if (name !== 'Data_Common') continue;
      // Keep the RSG valid and give it a sparse, >1 GiB/GB original range.
      // Test edits affect only the manifest and texture packets, not this range.
      const payload = Buffer.alloc(record.readUInt32LE(132));
      assert.equal(fs.readSync(fd, payload, 0, payload.length, record.readUInt32LE(128)), payload.length);
      const offset = Math.ceil(fs.fstatSync(fd).size / 4096) * 4096;
      const size = Math.ceil(byteLength / 4096) * 4096;
      fs.ftruncateSync(fd, size);
      assert.equal(fs.writeSync(fd, payload, 0, payload.length, offset), payload.length);
      record.writeUInt32LE(offset, 128);
      record.writeUInt32LE(size - offset, 132);
      fs.writeSync(fd, record, 0, record.length, position);
      return size;
    }
    throw new Error('Expected Data_Common in the resource edit fixture');
  } finally {
    fs.closeSync(fd);
  }
}

async function dropArchive(page, filename, onExplorer = false) {
  // Do not serialize a large file through Playwright or create a byte array.
  // On both engines setInputFiles(path) gives the DOM a real File handle.
  await page.evaluate(() => {
    const input = document.createElement('input');
    input.type = 'file';
    input.id = 'rsb-test-drag';
    input.hidden = true;
    document.body.append(input);
  });
  const input = page.locator('#rsb-test-drag');
  await input.setInputFiles(filename);
  await input.evaluate((element, explorer) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(element.files[0]);
    const selector = explorer ? 'rsb-resource-list' : 'rsb-workspace';
    const target = document.querySelector(`[data-testid="${selector}"]`);
    if (!target) throw new Error(`No drop target: ${selector}`);
    for (const type of ['dragenter', 'dragover', 'drop']) {
      target.dispatchEvent(new DragEvent(type, { dataTransfer, bubbles: true, cancelable: true }));
    }
    element.remove();
  }, onExplorer);
}

async function setup(page) {
  await page.addInitScript(() => {
    const stats = window.rsbReads = { calls: 0, bytes: 0, max: 0, rejected: 0, downloads: [] };
    const measure = blob => {
      stats.calls++;
      stats.bytes += blob.size;
      stats.max = Math.max(stats.max, blob.size);
      if (blob.size > 256 * 1024 * 1024) {
        stats.rejected++;
        throw new Error('A large RSB must not be read into Wasm as a single buffer');
      }
    };
    const arrayBuffer = Blob.prototype.arrayBuffer;
    Blob.prototype.arrayBuffer = function () { measure(this); return arrayBuffer.call(this); };
    const read = FileReader.prototype.readAsArrayBuffer;
    FileReader.prototype.readAsArrayBuffer = function (blob) { measure(blob); return read.call(this, blob); };
    const objectUrl = URL.createObjectURL;
    URL.createObjectURL = function (blob) {
      if (blob instanceof File && blob.name.endsWith('.rsb')) stats.downloads.push(blob.size);
      return objectUrl.call(this, blob);
    };
  });
  await page.goto(url);
  await page.getByTestId('toolkit-sidebar').getByRole('button', { name: 'RSB Archive', exact: true }).click();
  await page.getByTestId('rsb-workspace').waitFor();
}

function controls(page) {
  const id = name => page.getByTestId(name);
  const button = name => page.getByRole('button', { name, exact: true });
  const tab = name => page.getByRole('tab', { name, exact: true });
  const dialog = id('rsb-resource-editor');
  const search = id('rsb-resource-search').locator('input');
  const drawer = id('rsb-workspace').getByTestId('tool-drawer-handle');
  const ready = () => id('rsb-catalog-ready').waitFor();
  const row = name => page.getByTestId('rsb-resource-row').and(page.getByRole('button', { name, exact: true }));
  const pick = async (trigger, files) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles(files);
  };
  const download = async (trigger, name) => {
    const pending = page.waitForEvent('download', { timeout: 45_000 });
    await trigger.click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    return file;
  };
  const select = async name => {
    await search.fill(name);
    await row(name).click();
  };
  const rename = async (from, to) => {
    await select(from);
    await button('编辑定义').click();
    await dialog.getByRole('textbox', { name: '资源 ID', exact: true }).fill(to);
    await dialog.getByRole('button', { name: '应用修改', exact: true }).click();
    await dialog.waitFor({ state: 'hidden' });
    await ready();
    await select(to);
  };
  const save = async (name, saveAs = false) => {
    await drawer.click();
    return download(id(saveAs ? 'rsb-save-as' : 'rsb-save'), name);
  };
  return { id, button, tab, dialog, search, ready, row, pick, select, rename, save, download };
}

async function png(page, width) {
  const encoded = await page.evaluate(width => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = width;
    return canvas.toDataURL('image/png').split(',')[1];
  }, width);
  return Buffer.from(encoded, 'base64');
}

async function sortResources(page, engine) {
  await setup(page);
  const { id, button, search, ready, pick } = controls(page);
  const sample = path.join(__dirname, 'fixtures/rsb-sort.rsb');
  await pick(id('rsb-open'), sample);
  await id('rsb-show-resources').click();
  await ready();
  await search.fill('resources');
  const rows = id('rsb-resource-list').getByTestId('rsb-resource-row');
  await page.waitForFunction(() => {
    const rows = [...document.querySelectorAll('[data-testid="rsb-resource-row"]')];
    return rows.length === 2 && rows.every(row =>
      /^\d+(\.\d+)?\s+(B|KB|MB|GB|TB)$/.test(row.lastElementChild?.textContent.trim() || ''));
  });
  const read = () => rows.evaluateAll(nodes => nodes.map(node => {
    const [amount, unit] = node.lastElementChild.textContent.trim().split(/\s+/);
    return {
      id: node.getAttribute('aria-label'),
      bytes: Number(amount) * 1024 ** ['B', 'KB', 'MB', 'GB', 'TB'].indexOf(unit),
    };
  }));
  const size = button('大小');
  await size.click();
  await size.getByText(/↑/).waitFor();
  const ascending = await read();
  assert.ok(ascending[0].bytes < ascending[1].bytes, 'fixture must show distinct sizes in ascending order');
  await size.click();
  await size.getByText(/↓/).waitFor();
  assert.deepEqual(await read(), [...ascending].reverse(), 'descending size order');

  const name = button('名称');
  await name.click();
  await name.getByText(/↑/).waitFor();
  const names = await read();
  await name.click();
  await name.getByText(/↓/).waitFor();
  assert.deepEqual(await read(), [...names].reverse(), 'descending name order');
  console.log(engine, 'resource name and size sorting: OK');
}

async function alpha(page, bytes) {
  return page.evaluate(async encoded => {
    const bitmap = await new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = reject;
      img.src = 'data:image/png;base64,' + encoded;
    });
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d');
    context.drawImage(bitmap, 0, 0);
    return [...context.getImageData(0, 0, canvas.width, canvas.height).data].filter((_, i) => i % 4 === 3);
  }, bytes.toString('base64'));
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
  const before = await download(button('导出资源'), 'leaf.png');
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
  await select('LEAF');
  await button('预览').click();
  await id('rsb-image-preview').waitFor();
  await button('关闭预览').click();
  const after = await download(button('导出资源'), 'leaf.png');
  assert.deepEqual(await alpha(page, fs.readFileSync(await after.path())), [0, 0, 0, 0]);

  await button(`关闭 ${filename}`).click();
  await button('放弃修改').waitFor();
  await button('取消').click();
  await tab(filename).waitFor();
  assert.equal(await id('rsb-unsaved').count(), 1);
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
  const reopened = await download(button('导出资源'), 'leaf.png');
  assert.deepEqual(await alpha(page, fs.readFileSync(await reopened.path())), [0, 0, 0, 0]);
  await search.fill('');

  // The definition and content edits are available under the same state on a
  // narrow viewport, with the center list still usable.
  await page.setViewportSize({ width: 390, height: 844 });
  await ready();
  await select('LEAF');
  await button('编辑定义').click();
  await dialog.getByRole('textbox', { name: '资源 ID', exact: true }).waitFor();
  await button('取消').click();
  console.log(engine, 'definition + atlas pixels + failed edits + reopen + narrow layout: OK');
}

async function large(page, engine, original, second, byteLengths) {
  await setup(page);
  const { id, tab, search, ready, row, rename, save } = controls(page);
  await dropArchive(page, original);
  await tab('first.rsb').waitFor();
  await id('rsb-show-resources').click();
  await ready();
  await id('rsb-resource-folder').filter({ hasText: /^data/ }).first().dblclick();
  await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
  await row('CONFIG').waitFor();

  await dropArchive(page, second, true);
  await tab('second.rsb').waitFor();
  await ready();
  assert.equal(await id('rsb-tab').count(), 2);
  assert.equal(await id('rsb-resource-path').getByText('data', { exact: true }).count(), 0);
  for (const current of ['first.rsb', 'second.rsb']) {
    await tab(current).click();
    await ready();
    if (current === 'first.rsb') await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
    await search.fill('rsb-regression-no-match');
    await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
    await search.fill('');
  }

  const reads = await page.evaluate(() => window.rsbReads.calls);
  const originalSave = await save('second.rsb', true);
  await originalSave.cancel().catch(() => {}); // Do not write a GB-sized test artifact.
  assert.equal(await page.evaluate(() => window.rsbReads.calls), reads, 'Save As did not read the original File');
  await rename('ATLAS', 'LARGE_ARCHIVE_ATLAS');
  const editedSave = await save('second.rsb');
  await editedSave.cancel().catch(() => {});
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  await ready();
  await row('LARGE_ARCHIVE_ATLAS').waitFor();
  const stats = await page.evaluate(() => window.rsbReads);
  assert.equal(stats.rejected, 0);
  assert.ok(stats.max < 1024 * 1024, JSON.stringify(stats));
  assert.ok(stats.bytes < 4 * 1024 * 1024, JSON.stringify(stats));
  assert.equal(stats.downloads[0], byteLengths[1]);
  assert.ok(stats.downloads[1] >= 990_000_000, 'composed file still contains the large unmodified packet');
  console.log(engine, 'sequential sparse RSBs + preserved folders + bounded save: OK', {
    sizes: byteLengths, largestRead: stats.max, totalRead: stats.bytes, savedSize: stats.downloads[1],
  });
}

async function check(engine, files, byteLengths) {
  const browser = await engine.launch({
    headless: true,
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const run = async task => {
      const page = await browser.newPage({ locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 } });
      page.setDefaultTimeout(20_000);
      const errors = [];
      page.on('pageerror', error => {
        errors.push(error.message);
        console.error(engine.name(), 'page error', error.message);
      });
      await task(page);
      assert.deepEqual(errors, []);
      await page.close();
    };
    if (process.env.RSB_TEST_SCOPE !== 'large') {
      await run(page => small(page, engine.name()));
      await run(page => sortResources(page, engine.name()));
    }
    if (process.env.RSB_TEST_SCOPE !== 'small') await run(page => large(page, engine.name(), ...files, byteLengths));
  } finally {
    await browser.close();
  }
}

(async () => {
  assert.ok(fs.existsSync(fixture), `Generate the RSB edit fixture first: ${fixture}`);
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'nsh-rsb-regression-'));
  const files = [path.join(temporary, 'first.rsb'), path.join(temporary, 'second.rsb')];
  const watchdog = setTimeout(() => {
    console.error('RSB browser regression timed out (possible UI freeze)');
    process.exit(1);
  }, 210_000).unref();
  try {
    const byteLengths = process.env.RSB_TEST_SCOPE === 'small' ? [] : files.map(
      (filename, i) => sparseArchive(filename, [1_270_000_000, 1_000_000_000][i]),
    );
    for (const engine of [chromium, webkit]) {
      if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) {
        await check(engine, files, byteLengths);
      }
    }
  } finally {
    clearTimeout(watchdog);
    for (const file of files) if (fs.existsSync(file)) fs.unlinkSync(file);
    fs.rmdirSync(temporary);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
