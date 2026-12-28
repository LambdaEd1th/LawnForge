// Generate the fixture with:
// RSB_EDIT_FIXTURE_PATH="$PWD/target/resource-edit.rsb" cargo test -p rsb-tool --lib write_browser_fixture_when_requested
// Serve the packaged NSH Web build before running this script.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixture = process.env.RSB_EDIT_FIXTURE_PATH || path.join(__dirname, '../../target/resource-edit.rsb');
const navigationFixture = process.env.RSB_NAVIGATION_FIXTURE_PATH || path.join(__dirname, '../../target/rsb-long-navigation.rsb');
const widePtxFixture = process.env.RSB_PTX_PREVIEW_FIXTURE_PATH || path.join(__dirname, '../../target/rsb-ptx-preview.rsb');
const atlasFixture = process.env.RSB_IMAGE_WORKER_FIXTURE_PATH || path.join(__dirname, '../../target/rsb-large-atlas.rsb');
const zipSplitFixture = process.env.RSB_ZIP_SPLIT_FIXTURE_PATH || path.join(__dirname, '../../target/rsb-zip-split.rsb');
const replacementRsg = process.env.RSG_REPLACEMENT_FIXTURE_PATH || path.join(__dirname, '../../target/rsb-replacement.rsg');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const scope = process.env.RSB_TEST_SCOPE || 'all';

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
    const operations = window.rsbWorkerOperations = { definition_apply: 0, repack: 0, external_manifest: 0, save_plan: 0, encode: 0 };
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...transfer) {
      const kind = message?.request?.kind;
      if (Object.hasOwn(operations, kind)) operations[kind]++;
      return post.call(this, message, ...transfer);
    };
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
  await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RSB Archive', exact: true }).click();
  await page.getByTestId('rsb-workspace').waitFor();
}

function controls(page) {
  const id = name => page.getByTestId(name);
  const button = name => page.getByRole('button', { name, exact: true });
  const tab = name => page.getByRole('tab', { name, exact: true });
  const dialog = id('rsb-resource-editor');
  const search = id('rsb-resource-search').locator('input');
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
  const rowAction = async (entry, name) => {
    await entry.click({ button: 'right' });
    return page.getByRole('menuitem', { name, exact: true });
  };
  const extractPhysical = async (entry, name) => download(await rowAction(entry, '提取'), name);
  const select = async (name, { open = false } = {}) => {
    await search.fill(name);
    if (open) await row(name).dblclick();
    else await row(name).click();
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
  const save = (name, saveAs = false) => download(id(saveAs ? 'rsb-quick-save-as' : 'rsb-quick-save'), name);
  return { id, button, tab, dialog, search, ready, row, pick, select, rename, save, download, extractPhysical, rowAction };
}

async function png(page, width, rgba) {
  const encoded = await page.evaluate(({ width, rgba }) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = width;
    if (rgba) {
      const cx = canvas.getContext('2d');
      const image = cx.createImageData(width, width);
      for (let i = 0; i < image.data.length; i += 4) image.data.set(rgba, i);
      cx.putImageData(image, 0, 0);
    }
    return canvas.toDataURL('image/png').split(',')[1];
  }, { width, rgba });
  return Buffer.from(encoded, 'base64');
}

async function readPng(page, download) {
  return readPngBytes(page, fs.readFileSync(await download.path()));
}

async function readPngBytes(page, bytes) {
  const encoded = bytes.toString('base64');
  return page.evaluate(async encoded => {
    const image = new Image();
    image.src = `data:image/png;base64,${encoded}`;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;
    const cx = canvas.getContext('2d');
    cx.drawImage(image, 0, 0);
    return { size: [canvas.width, canvas.height], pixel: [...cx.getImageData(0, 0, 1, 1).data] };
  }, encoded);
}

async function archiveActions(page, engine) {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await setup(page);
  const { id, pick, tab } = controls(page);
  const nav = id('lawnforge-nav-toggle');
  if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
  const near = (actual, expected, label, tolerance = 2) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}px, got ${actual}px`);
  };
  const box = async locator => {
    const result = await locator.boundingBox();
    assert.ok(result, `${locator} has a visible box`);
    return result;
  };
  const height = (bounds, size, label) => near(bounds.height, size, label, 0.5);
  const bottom = bounds => bounds.y + bounds.height;
  const right = bounds => bounds.x + bounds.width;
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 960 });
    await id('rsb-empty').waitFor();
    const launchBounds = await page.waitForFunction(expected => {
      const mark = document.querySelector('[data-testid="rsb-empty-mark"]');
      const box = name => document.querySelector('[data-testid="rsb-workspace"] [data-testid="' + name + '"]')?.getBoundingClientRect().toJSON();
      const card = box('rsb-workspace-card');
      const art = box('workspace-visual');
      if (!mark?.isConnected || mark.getBoundingClientRect().height !== expected || !art || !card
        || card.right > innerWidth || art.width > card.width || art.height < expected) return false;
      // Wait for the shell to resize as well as the illustration. The shared
      // 8px launch inset sits inside the desktop shell's 12px margin.
      const inset = 8 + (expected === 108 ? 0 : 12);
      if (Math.abs(card.width - (innerWidth - 2 * inset)) > 1) return false;
      return [card, box('rsb-empty-mark'), box('rsb-empty-title'), box('rsb-empty-caption'),
        box('rsb-open'), box('rsb-empty-formats'), art, box('workspace-launch')];
    }, width === 390 ? 108 : 192);
    const [card, mark, title, caption, open, formats, visual, panel] = await launchBounds.jsonValue();
    await launchBounds.dispose();
    near(mark.width, Math.min(320, visual.width), 'RSB illustration width', 0.5);
    height(mark, width === 390 ? 108 : 192, 'RSB illustration height');
    height(title, width === 390 ? 28 : 36, 'empty title line height');
    if (width === 390) {
      assert.ok(bottom(open) < visual.y, 'file action above the stacked guide');
      near(title.x, open.x, 'stacked launch controls share the leading inset');
    } else assert.ok(right(title) < visual.x, 'title precedes desktop artwork');
    near(caption.y - bottom(title), 11, 'empty caption spacing');
    near(open.y - bottom(formats), 21, 'empty button spacing');
    near(formats.y - bottom(caption), 13, 'empty format chips spacing');
    height(formats, 29, 'shared format chip height');
    height(open, 52, 'empty Open button height');
    near(open.x, title.x, 'Open aligns with the heading');
    assert.ok(open.width >= 290 && right(open) <= right(panel), 'open action fills the launch column');
    await id('rsb-open').getByText('打开', { exact: true }).waitFor();
    near(mark.x + mark.width / 2, visual.x + visual.width / 2, 'artwork horizontal center');
    near(panel.y + panel.height / 2, card.y + card.height / 2, 'empty hero vertical center');
    assert.equal(await id('rsb-open').getAttribute('aria-label'), '打开');
    for (const action of ['rsb-new-tab', 'rsb-quick-save', 'rsb-quick-save-as', 'rsb-new-item']) {
      assert.equal(await id(action).count(), 0, action + ' needs an archive');
    }
    if (screenshots) {
      fs.mkdirSync(screenshots, { recursive: true });
      await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-empty-${width}.png`) });
    }
  }

  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => document.querySelector('[data-testid="rsb-open"]')?.getBoundingClientRect().width > 60);
  await pick(id('rsb-open'), fixture);
  const filename = path.basename(fixture);
  await tab(filename).waitFor();
  await id('rsb-file-browser').waitFor();
  const strip = id('rsb-workspace').getByTestId('document-tab-strip');
  for (const action of ['rsb-new-tab', 'rsb-quick-save-as', 'rsb-quick-save']) {
    assert.equal(await id(action).count(), 1);
    await strip.getByTestId(action).waitFor();
  }
  assert.ok(await id('rsb-quick-save').isDisabled() && await id('rsb-quick-save-as').isEnabled());
  const [open, saveAs, save] = await Promise.all(['rsb-new-tab', 'rsb-quick-save-as', 'rsb-quick-save']
    .map(name => box(id(name))));
  assert.ok(right(open) <= saveAs.x && right(saveAs) <= save.x, 'tab controls have their own space');
  near(saveAs.y, save.y, 'save actions align');
  await id('rsb-new-item').click({ trial: true });
  assert.equal(await id('rsb-packet-add-files').count(), 0, 'the root only creates RSGs');
  if (screenshots) {
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-loaded-1440.png`) });
  }
  console.log(`${engine}: RSB empty hero, open picker, document actions passed`);
}

async function sortResources(page, engine) {
  await setup(page);
  const { id, button, search, ready, pick } = controls(page);
  const sample = path.join(__dirname, 'fixtures/rsb-sort.rsb');
  await pick(id('rsb-open'), sample);
  await id('rsb-show-files').and(page.locator('[aria-pressed=true]')).waitFor();
  await id('rsb-show-resources').click();
  await ready();
  assert.equal(await id('rsb-show-resources').getAttribute('aria-pressed'), 'true');
  assert.equal(await id('rsb-show-files').getAttribute('aria-pressed'), 'false');
  await search.fill('resources');
  const rows = id('rsb-resource-list').getByTestId('rsb-resource-row');
  await page.waitForFunction(() => {
    const rows = [...document.querySelectorAll('[data-testid="rsb-resource-row"]')];
    return rows.length === 2 && rows.every(row =>
      /^\d+(\.\d+)?\s+(B|KB|MB|GB|TB)$/.test(row.querySelector('[data-testid="rsb-resource-size"]')?.textContent.trim() || ''));
  });
  const read = () => rows.evaluateAll(nodes => nodes.map(node => {
    const [amount, unit] = node.querySelector('[data-testid="rsb-resource-size"]').textContent.trim().split(/\s+/);
    return {
      id: node.getAttribute('aria-label'),
      bytes: Number(amount) * 1024 ** ['B', 'KB', 'MB', 'GB', 'TB'].indexOf(unit),
    };
  }));
  const size = button('文件大小');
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

function* storedZipRecords(read) {
  const names = new Set();
  let offset = 0;
  while (true) {
    const signature = read(offset, 4).readUInt32LE();
    if (signature === 0x02014b50) return;
    assert.equal(signature, 0x04034b50, 'local ZIP header or central directory');
    const header = read(offset, 30);
    assert.equal(header.readUInt16LE(6) & 8, 0, 'seekable ZIP entries have sizes in their headers');
    assert.equal(header.readUInt16LE(8), 0, 'resources are stored without recompression');
    const crc = header.readUInt32LE(14);
    const size = header.readUInt32LE(18);
    const nameLength = header.readUInt16LE(26);
    const extraLength = header.readUInt16LE(28);
    const name = read(offset + 30, nameLength).toString();
    const start = offset + 30 + nameLength + extraLength;
    assert.ok(!names.has(name));
    names.add(name);
    yield { name, start, size, crc };
    offset = start + size;
  }
}

function storedZipEntries(zip) {
  const read = (start, length) => zip.subarray(start, start + length);
  return new Map([...storedZipRecords(read)].map(({ name, start, size }) =>
    [name, read(start, size)]));
}

async function pauseNextPacket(page) {
  await page.evaluate(() => {
    const post = Worker.prototype.postMessage;
    const gate = window.rsbExportGate = { resume: null };
    Worker.prototype.postMessage = function(message, ...transfer) {
      if (message?.request?.kind === 'unpack' && !gate.resume) {
        gate.resume = () => {
          Worker.prototype.postMessage = post;
          post.call(this, message, ...transfer);
        };
        return;
      }
      return post.call(this, message, ...transfer);
    };
  });
  return {
    wait: () => page.waitForFunction(() => !!window.rsbExportGate?.resume),
    resume: () => page.evaluate(() => window.rsbExportGate.resume()),
  };
}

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
  const mapping = page.getByRole('combobox', { name: '映射状态', exact: true });
  const query = id('lawnforge-select-search').getByPlaceholder('查找选项', { exact: true });
  await mapping.press('ArrowDown');
  await query.waitFor();
  assert.equal(await mapping.getAttribute('aria-expanded'), 'true');
  assert.ok((await query.boundingBox()).height >= 34, 'the option search has its own input row');
  const contrast = await query.evaluate(input => {
    const luminance = color => color.match(/[\d.]+/g).slice(0, 3)
      .map(channel => channel / 255)
      .map(c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
      .reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i], 0);
    const bg = luminance(getComputedStyle(input.parentElement).backgroundColor);
    return [getComputedStyle(input).color, getComputedStyle(input, '::placeholder').color]
      .map(luminance).map(fg => (Math.max(fg, bg) + 0.05) / (Math.min(fg, bg) + 0.05));
  });
  assert.ok(Math.min(...contrast) >= 4.5, `option search text and hint contrast: ${contrast}`);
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

  // Freeze only the next packet request, so cancellation is a visible UI
  // action during a real read. Resume it and prove no second ZIP downloads.
  const pendingExport = await pauseNextPacket(page);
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
  const pendingLocate = await pauseNextPacket(page);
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
  const [toolbar, operations] = await Promise.all([
    id('rsb-resource-toolbar').boundingBox(),
    id('rsb-resource-operations').boundingBox(),
  ]);
  assert.ok(operations.x >= toolbar.x && operations.x + operations.width <= toolbar.x + toolbar.width,
    'selection actions stay inside the compact toolbar');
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
  const [head, body, detailsBox] = await Promise.all([
    headers.boundingBox(),
    row('LEAF').boundingBox(),
    id('rsb-resource-details').boundingBox(),
  ]);
  assert.equal(head.height, 38);
  assert.equal(body.height, 56);
  assert.ok(detailsBox.y > head.y + head.height, 'narrow resource details follow the list');
  await row('LEAF').getByTestId('rsb-resource-size').waitFor();
  await row('LEAF').click();
  await batchButton(1).waitFor();
  assert.equal(await preview.count(), 0, 'changing views does not carry a press into the new layout');
  assert.ok(operations.y >= detailsBox.y + detailsBox.height,
    'selection actions follow the inspector without covering a record');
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

async function resourceEditorLayout(page, engine) {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await setup(page);
  const { id, button, dialog, ready, pick, select } = controls(page);
  const part = name => id(`rsb-resource-editor-${name}`);
  const close = part('close');
  const body = part('body');
  const box = async locator => {
    const result = await locator.boundingBox();
    assert.ok(result, `${locator} has a layout box`);
    return result;
  };
  const near = (actual, expected, label, tolerance = 1) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, observed ${actual}`);
  };
  const bottom = bounds => bounds.y + bounds.height;
  const right = bounds => bounds.x + bounds.width;
  const resourceId = dialog.getByRole('textbox', { name: '资源 ID', exact: true });
  const opened = async () => {
    await dialog.waitFor();
    await page.waitForFunction(() => document.activeElement?.dataset.testid === 'rsb-resource-editor-close');
  };
  const closed = () => dialog.waitFor({ state: 'hidden' });
  await pick(id('rsb-open'), fixture);
  await id('rsb-show-resources').click();
  await ready();
  await select('LEAF');

  // Reference the legacy HTML's intrinsic line heights instead of baking in
  // one browser/OS's CJK metrics. This intentionally does not read NSH state.
  const legacy = await page.evaluate(() => {
    const sample = document.createElement('div');
    sample.style.cssText = 'position:fixed;visibility:hidden;width:max-content;white-space:nowrap;line-height:normal';
    sample.style.fontFamily = '"Roboto Flex", -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans", "Liberation Sans", Arial, sans-serif';
    const field = Object.assign(document.createElement('div'), { textContent: '资源 ID' });
    field.style.fontSize = '12px';
    const prose = Object.assign(document.createElement('div'), { textContent: '写入清单来源' });
    prose.style.fontSize = '16px';
    const check = document.createElement('label');
    check.style.cssText = 'display:flex;align-items:center;font-size:12px';
    const input = Object.assign(document.createElement('input'), { type: 'checkbox' });
    input.style.font = 'inherit';
    check.append(input, '这是父图集');
    sample.append(field, prose, check);
    document.body.append(sample);
    const result = { field: field.offsetHeight, prose: prose.offsetHeight, check: check.offsetHeight };
    sample.remove();
    return result;
  });
  const fieldDelta = legacy.field - 17;
  const proseDelta = legacy.prose - 22;
  const checkDelta = legacy.check - 19;
  const desktopEdit = 749 + 7 * fieldDelta + proseDelta;

  await button('编辑定义').click();
  await opened();
  await page.keyboard.press('Shift+Tab');
  // A browser can hand reverse Tab to its own chrome when focus is on the
  // first modal action (legacy does this too); it must never activate the page below.
  assert.ok(await dialog.evaluate(el => document.activeElement === document.body || el.contains(document.activeElement)));
  await close.focus();
  await opened();
  await page.keyboard.press('Tab');
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === '资源 ID');
  await page.keyboard.press('Shift+Tab');
  await opened();
  await resourceId.fill('UNCOMMITTED');
  await close.click();
  await closed();
  await button('编辑定义').click();
  await opened();
  assert.equal(await resourceId.inputValue(), 'LEAF');
  await page.mouse.click(2, 2);
  assert.equal(await dialog.isVisible(), true, 'clicking the visual scrim does not discard the draft');
  assert.equal(await part('context').textContent(), 'LEAF');
  const disclosure = part('source');
  assert.equal(await disclosure.getAttribute('aria-expanded'), 'false');
  await disclosure.click();
  await part('source-path').waitFor();
  assert.equal(await disclosure.getAttribute('aria-expanded'), 'true');
  await disclosure.click();
  await part('source-path').waitFor({ state: 'hidden' });

  // The old resource editor changes columns at exactly 540px, independent of
  // how much horizontal room the underlying workspace has available.
  for (const [width, height, panelHeight] of [[1440, 960, desktopEdit], [541, 960, desktopEdit], [540, 960, 928], [390, 844, 812]]) {
    await page.setViewportSize({ width, height });
    const panelWidth = Math.min(700, width - 24);
    const layout = await page.waitForFunction(({ panelWidth, phone }) => {
      const retry = () => {
        delete window.__rsbEditorLayoutProbe;
        return false;
      };
      // The new portal can coexist with a retiring one for a layout frame.
      const panels = document.querySelectorAll('[data-testid="rsb-resource-editor"]');
      if (panels.length !== 1) return retry();
      const [panel] = panels;
      const [first, second] = panel.querySelectorAll('[data-testid="rsb-resource-editor-field"]');
      if (!first || !second || panel.getBoundingClientRect().width !== panelWidth) return retry();
      const a = first.getBoundingClientRect(), b = second.getBoundingClientRect();
      if (phone ? Math.abs(a.x - b.x) > 1 || b.y <= a.y : Math.abs(a.y - b.y) > 1 || b.x <= a.x) return retry();
      const previous = window.__rsbEditorLayoutProbe;
      if (previous?.panel !== panel || previous.width !== panelWidth) {
        window.__rsbEditorLayoutProbe = { panel, width: panelWidth, frames: 1 };
        return false;
      }
      if (++previous.frames < 4) return false;
      delete window.__rsbEditorLayoutProbe;
      const box = el => el.getBoundingClientRect().toJSON();
      const part = name => box(panel.querySelector(`[data-testid="rsb-resource-editor-${name}"]`));
      return {
        panel: box(panel), header: part('header'), dismiss: part('close'), content: part('body'),
        footer: part('footer'), cancel: part('cancel'), apply: part('apply'),
        source: part('source'), scrollHeight: panel.querySelector('[data-testid="rsb-resource-editor-body"]').scrollHeight,
        fields: Array.from(panel.querySelectorAll('[data-testid="rsb-resource-editor-field"]'), box),
        radius: getComputedStyle(panel).borderTopLeftRadius,
      };
    }, { panelWidth, phone: width <= 540 });
    const { panel, header, dismiss, content, footer, cancel, apply, source, scrollHeight, fields, radius } = await layout.jsonValue();
    await layout.dispose();
    assert.equal(fields.length, 13, 'child resource shows the eight definitions, atlas checkbox and four coordinates');
    const [first, second] = fields;
    near(panel.width, panelWidth, 'editor width');
    near(panel.x, (width - panelWidth) / 2, 'centered editor');
    near(panel.height, panelHeight, 'legacy editor height', width <= 540 ? 1 : 4);
    near(panel.y + panel.height / 2, height / 2, 'editor vertical center');
    near(header.height, 62, 'pinned header');
    near(footer.height, 60, 'pinned footer');
    near(dismiss.width, 30, 'close width');
    near(dismiss.height, 40, 'close height');
    near(cancel.height, 40, 'footer action height');
    near(apply.x - right(cancel), 8, 'footer action gap');
    near(content.y, bottom(header), 'scroll viewport starts at header');
    near(bottom(content), footer.y, 'scroll viewport ends at footer');
    near(first.x, panel.x + 19, 'form horizontal inset');
    near(first.height, 45 + legacy.field, 'field row uses the local browser normal line height');
    near(source.height, legacy.prose, 'manifest disclosure uses the same original normal line height');
    near(width <= 540 ? second.y - bottom(first) : second.x - right(first), 12, 'field grid gap');
    if (width <= 540) {
      near(fields[8].height, legacy.check, 'checkbox retains its native reference height in a single-column row');
      near(scrollHeight, (width === 390 ? 1043 : 1026) + 12 * fieldDelta + checkDelta + proseDelta,
        'measured text spacing translates to the natural scrolling range');
    }
    assert.equal(radius, '28px');
  }

  const [headerBefore, footerBefore, firstBefore] = await Promise.all([box(part('header')), box(part('footer')), box(part('field').first())]);
  await body.hover();
  await page.mouse.wheel(0, 1250);
  // WebKit can deliver this wheel gesture over several animation frames.
  await page.waitForFunction(previous => {
    const viewport = document.querySelector('[data-testid="rsb-resource-editor-body"]');
    return viewport && viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop <= 1
      && viewport.querySelector('[data-testid="rsb-resource-editor-field"]').getBoundingClientRect().y < previous - 100;
  }, firstBefore.y);
  near((await box(part('header'))).y, headerBefore.y, 'header remains pinned during a real wheel scroll');
  near((await box(part('footer'))).y, footerBefore.y, 'footer remains pinned during a real wheel scroll');
  const last = await box(part('field').last());
  assert.ok(last.y >= bottom(headerBefore) && bottom(last) <= footerBefore.y, 'last crop field is visible inside the modal viewport');
  await page.keyboard.press('Escape');
  await closed();
  assert.equal(await id('rsb-unsaved').count(), 0);

  await page.setViewportSize({ width: 1440, height: 960 });
  await select('LEAF');
  for (const [action, caption, height, commit] of [
    ['替换内容', '替换资源内容', 243, '应用修改'],
    ['新增定义', '新增资源定义', 655 + 4 * fieldDelta + checkDelta + proseDelta, '应用修改'],
    ['删除定义', '删除资源定义', 244.5 + proseDelta, '确认删除定义'],
  ]) {
    await button(action).click();
    await opened();
    await dialog.getByText(caption, { exact: true }).waitFor();
    await dialog.getByRole('button', { name: commit, exact: true }).waitFor();
    near((await box(dialog)).height, height, `${caption} sheet height`, 4);
    if (action === '删除定义') await dialog.getByText('确定删除 LEAF 的资源定义吗？', { exact: true }).waitFor();
    else await id('rsb-pick-replacement').waitFor();
    await part('cancel').click();
    await closed();
  }
  assert.equal(await id('rsb-unsaved').count(), 0, 'modal dismissal never applies a mutation');
  console.log(engine, 'resource editor layout, 540px breakpoint, pinned scroll, close/focus and variants: OK');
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

async function compactFileSearch(page) {
  const id = name => page.getByTestId(name);
  const field = id('rsb-file-search').locator('input');
  const activeSearch = id('rsb-file-search-open');
  const items = id('rsb-packet-row');
  await page.setViewportSize({ width: 390, height: 844 });
  await field.waitFor({ state: 'hidden' });
  await activeSearch.waitFor();
  const focused = name => page.evaluate(name => {
    return !!document.activeElement?.closest(`[data-testid="${name}"]`);
  }, name);
  await id('rsb-file-archive-root').focus();
  const trigger = 'rsb-file-search-open';
  await page.keyboard.press('Tab');
  assert.ok(await focused(trigger), 'the compact file search is reachable with Tab');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.activeElement?.closest('[data-testid="rsb-file-search"]'));
  await page.keyboard.insertText('Textures_768');
  await items.filter({ hasText: 'Textures_768' }).waitFor();
  await items.filter({ hasText: 'Data_Common' }).waitFor({ state: 'hidden' });
  assert.equal(await items.count(), 1);
  await field.press('Escape');
  await field.waitFor({ state: 'hidden' });
  await activeSearch.press('Enter');
  await field.waitFor();
  assert.equal(await field.inputValue(), 'Textures_768');
  await page.getByRole('button', { name: '清除搜索', exact: true }).click();
  await activeSearch.waitFor();
  await items.filter({ hasText: 'Data_Common' }).waitFor();
  assert.equal(await items.count(), 3);
  await page.setViewportSize({ width: 1440, height: 960 });
  await id('rsb-file-tree').waitFor();
}

async function fileNavigation(page, engine) {
  await setup(page);
  const { id, button, tab, pick, download } = controls(page);
  const physical = id('rsb-file-browser');
  const details = physical.getByTestId('rsb-file-inspector');
  const pathBar = id('rsb-file-path');
  const search = physical.getByPlaceholder('搜索当前位置');
  const packets = name => id('rsb-packet-row').and(page.getByRole('row', { name }));
  const directories = name => id('rsb-packet-directory-row').and(page.getByRole('row', { name }));
  const files = name => id('rsb-packet-file-row').and(page.getByRole('row', { name }));
  const tree = (testId, name) => id('rsb-file-tree').getByRole('treeitem', { name }).getByTestId(testId);
  const thumb = where => where.getByTestId('rsb-physical-ptx-thumbnail');
  const before = () => page.evaluate(() => window.rsbReads.calls);
  const checkGrid = async (row, narrow) => {
    const header = id('rsb-file-table-header');
    await row.waitFor();
    await page.waitForFunction(() => {
      const list = document.querySelector('[data-testid="rsb-file-table"]')?.getBoundingClientRect();
      return list && list.right <= innerWidth && list.x >= 0;
    });
    const [heading, entry, badge] = await Promise.all([
      header.boundingBox(), row.boundingBox(), row.getByTestId('rsb-file-badge').boundingBox(),
    ]);
    assert.equal(heading.height, 38, 'file table header height');
    assert.equal(entry.height, 56, 'physical virtual row height');
    assert.equal(badge.width, 36, 'file-type badge');
    assert.equal(badge.height, 36, 'file-type badge');
    assert.ok(entry.x + entry.width <= page.viewportSize().width, JSON.stringify({ heading, entry, viewport: page.viewportSize() }));
    for (const name of ['名称', '类型', '压缩率']) {
      await header.getByText(name, { exact: true }).waitFor();
    }
    for (const name of ['原始大小', '压缩后']) {
      assert.equal(await header.getByText(name, { exact: true }).count(), narrow ? 0 : 1);
    }
    assert.equal(await row.getByRole('button', { name: /导出|打开/ }).count(), 0,
      'row actions live above the list and in context menus');
  };
  assert.ok(fs.existsSync(widePtxFixture), 'Generate the wide PTX fixture with scripts/ui-tests/build-nsh-fixtures.sh');
  const waitPixel = async (where, colors, rootId = 'rsb-file-browser') => {
    await thumb(where).waitFor();
    await page.waitForFunction(({ rootId, colors }) => {
      const node = document.querySelector(`[data-testid="${rootId}"] [data-testid="rsb-physical-ptx-thumbnail"]`);
      const img = node instanceof HTMLImageElement ? node : node?.querySelector('img');
      if (!img?.complete || !img.naturalWidth) return false;
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 1;
      const context = canvas.getContext('2d');
      context.drawImage(img, 0, 0, 1, 1);
      return colors.every((value, i) => context.getImageData(0, 0, 1, 1).data[i] === value);
    }, { rootId, colors });
  };

  await pick(id('rsb-open'), fixture);
  await physical.waitFor();
  await id('rsb-file-tree').waitFor();
  await details.getByText('RSB 归档', { exact: true }).waitFor();
  await checkGrid(packets(/^Data_Common$/i), false);
  await compactFileSearch(page);
  await search.fill('Data');
  const opens = await before();
  const data = packets(/^Data_Common$/i);
  await data.click();
  await details.getByText('压缩方式', { exact: true }).waitFor();
  await id('rsb-enter-packet').waitFor();
  assert.equal(await id('rsb-packet-files').count(), 0, 'selecting a packet does not enter it');
  assert.equal(await before(), opens, 'reading attributes never unpacks the packet');
  await data.press('Enter');
  await tree('rsb-tree-packet', /^Data_Common$/i).waitFor();
  await directories(/^data$/i).click();
  await details.getByText('包内目录', { exact: true }).waitFor();
  assert.equal(await files(/^config\.txt$/i).count(), 0, 'first directory press only selects');
  await directories(/^data$/i).dblclick();
  await pathBar.getByRole('button', { name: /^data$/i }).waitFor();
  const config = files(/^config\.txt$/i);
  await config.click();
  await details.getByText(/^data\/config\.txt$/i).waitFor();
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-panes-dark.png`) });
  }
  await id('lawnforge-settings-open').click();
  await id('lawnforge-appearance-light').click();
  await id('lawnforge-settings-close').click();
  await id('lawnforge-settings').waitFor({ state: 'hidden' });
  await page.waitForFunction(() => {
    const brand = document.querySelector('[data-testid="lawnforge-brand-bar"]');
    return brand && getComputedStyle(brand).backgroundColor.startsWith('rgba(255, 255, 255');
  });
  await details.getByText(/^data\/config\.txt$/i).waitFor();
  assert.equal(await config.getAttribute('aria-selected'), 'true');
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-panes-light.png`) });
  await search.fill('config');
  await config.click();
  await id('rsb-file-back').click();
  await details.getByText('包内目录', { exact: true }).waitFor();
  await id('rsb-file-back').click();
  await data.waitFor();
  assert.equal(await search.inputValue(), 'Data');
  assert.equal(await data.getAttribute('aria-selected'), 'true');
  await id('rsb-file-forward').click();
  await directories(/^data$/i).waitFor();
  await id('rsb-file-forward').click();
  await config.waitFor();
  assert.equal(await search.inputValue(), 'config');
  assert.equal(await config.getAttribute('aria-selected'), 'true');
  await id('rsb-file-up').click();
  await directories(/^data$/i).waitFor();
  await id('rsb-file-back').click();
  await config.waitFor();
  assert.equal(await id('rsb-file-forward').isEnabled(), true);

  await tree('rsb-tree-packet', /^Textures_768$/i).click();
  await tree('rsb-tree-directory', /^atlases$/i).click();
  assert.equal(await id('rsb-file-forward').isDisabled(), true, 'a new route discards forward history');
  const atlas = files(/^test\.ptx$/i);
  await atlas.click();
  await waitPixel(details, [20, 40, 60, 255]);
  const order = details.getByTestId('rsb-file-channel-order');
  await order.getByRole('button', { name: 'Apple', exact: true }).click();
  await waitPixel(details, [60, 40, 20, 255]);
  assert.equal(await id('rsb-unsaved').count(), 0, 'channel order is a viewing preference');
  const decodePng = download => readPng(page, download);
  const exportPng = name => download(details.getByRole('button', { name: '导出 PNG', exact: true }), name);
  assert.deepEqual(await decodePng(await exportPng('test.png')), { size: [4, 4], pixel: [60, 40, 20, 255] });
  await atlas.press('Enter');
  await id('rsb-image-preview').waitFor();
  await id('rsb-preview-format').getByText(/Apple 通道顺序/).waitFor();
  await button('关闭预览').click();

  await pick(id('rsb-new-tab'), {
    name: 'another-archive.rsb', mimeType: 'application/octet-stream', buffer: fs.readFileSync(fixture),
  });
  await tab('another-archive.rsb').waitFor();
  assert.equal(await physical.getByRole('button', { name: '自动', exact: true }).getAttribute('aria-pressed'), 'true');
  await tab(path.basename(fixture)).click();
  await waitPixel(details, [60, 40, 20, 255]);

  await page.setViewportSize({ width: 390, height: 844 });
  await id('rsb-file-tree').waitFor({ state: 'hidden' });
  await details.waitFor({ state: 'hidden' });
  await checkGrid(atlas, true);
  await id('rsb-show-file-properties').click();
  const modal = id('rsb-file-properties');
  await modal.waitFor();
  await waitPixel(modal, [60, 40, 20, 255], 'rsb-file-properties');
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-compact-properties.png`) });
  await thumb(modal).click();
  await modal.waitFor({ state: 'hidden' });
  await id('rsb-image-preview').waitFor();
  await id('rsb-preview-close').click();
  await id('rsb-preview-dialog').waitFor({ state: 'hidden' });

  // A texture wider than the inspector's thumbnail cap proves that PNG export
  // actually decodes the source at full size instead of saving its thumbnail.
  await page.setViewportSize({ width: 1440, height: 960 });
  await id('rsb-file-tree').waitFor();
  await pick(id('rsb-new-tab'), widePtxFixture);
  await tree('rsb-tree-packet', /^Preview_Wide$/i).click();
  await files(/^wide\.ptx$/i).click();
  await waitPixel(details, [20, 40, 60, 255]);
  const thumbnailWidth = await thumb(details).evaluate(node => (node instanceof HTMLImageElement ? node : node.querySelector('img')).naturalWidth);
  assert.equal(thumbnailWidth, 512);
  await thumb(details).getByText('预览 512 × 2', { exact: true }).waitFor();
  assert.equal(await details.getByRole('button', { name: '放大预览', exact: true }).count(), 1);
  assert.equal(await details.getByText('1024 × 4', { exact: true }).count(), 1);
  assert.deepEqual(await decodePng(await exportPng('wide.png')), { size: [1024, 4], pixel: [20, 40, 60, 255] });
  console.log(engine, 'physical RSB tree, lazy selection, history, keyboard, channel pixels, original PNG size and compact properties: OK');
}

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
  const details = id('rsb-file-inspector');
  const rows = idName => name => id(idName).and(page.getByRole('row', { name, exact: true }));
  const packet = rows('rsb-packet-row');
  const folder = rows('rsb-packet-directory-row');
  const row = rows('rsb-packet-file-row');
  const at = name => id('rsb-file-path').getByRole('button', { name, exact: true }).waitFor();
  const button = (where, name) => where.getByRole('button', { name, exact: true });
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
  await button(details, 'Apple').click();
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
  await button(details, 'Apple').click();
  assert.deepEqual(await exportPng('paint.png'), { size: [2, 2], pixel: inputPixel });
  await page.setViewportSize({ width: 390, height: 844 });
  await id('rsb-show-file-properties').click();
  await id('rsb-edit-compact-properties').click();
  await attrs.waitFor();
  assert.equal(await field(attrs, '宽度').inputValue(), '2');
  await button(attrs, '取消').click();
  console.log(engine, 'folders, raw and raster Part 1 import, Worker encode, metadata, preserved pixels and compact editing after reopen: OK');
}

async function menusAndScroll(page, engine) {
  assert.ok(fs.existsSync(navigationFixture), 'Generate the long lists with scripts/ui-tests/build-nsh-fixtures.sh');
  await page.addInitScript(() => {
    Object.defineProperty(navigator.clipboard, 'write', {
      async value([item]) {
        if (window.rsbFailCopy) throw new Error('Test clipboard unavailable');
        const active = navigator.userActivation?.isActive ?? true;
        const blob = await item.getType('image/png');
        const png = new DataView(await blob.arrayBuffer());
        window.rsbCopiedImage = { active, type: blob.type, size: [png.getUint32(16), png.getUint32(20)] };
      },
    });
  });
  await setup(page);
  const { id, button, tab, pick, download } = controls(page);
  const menu = name => page.getByRole('menuitem', { name, exact: true });
  const allItems = () => page.getByRole('menuitem').evaluateAll(items => items.map(item => item.getAttribute('aria-label')));
  const row = (kind, name) => id(`rsb-${kind}-row`).and(page.getByRole('row', { name }));
  const openMenu = async (target, expected) => {
    await target.click({ button: 'right', position: { x: 18, y: 15 } });
    await menu(expected).waitFor();
  };
  // The first intersecting row's position captures the fractional-cell
  // offset as well as the row identity, independent of NSH's DOM internals.
  const firstVisible = list => {
    const box = list?.getBoundingClientRect();
    if (!box?.height) return null;
    for (const row of list.querySelectorAll('[role="row"]')) {
      const bounds = row.getBoundingClientRect();
      if (bounds.bottom > box.top + 0.5 && bounds.top <= box.top + 0.5) {
        return { name: row.getAttribute('aria-label'), offset: bounds.top - box.top };
      }
    }
    return null;
  };
  const scroll = async (list, delta, row) => {
    const box = await list.boundingBox();
    assert.ok(box?.height > 100, 'virtual list has a scrollable viewport');
    await page.mouse.move(box.x + 25, box.y + box.height / 2);
    await page.mouse.wheel(0, delta);
    await row.waitFor();
    const position = await list.evaluate(firstVisible);
    assert.ok(position && position.offset < -1, `expected a partly visible row: ${JSON.stringify(position)}`);
    return position;
  };
  const checkPosition = async (list, expected) => {
    await list.waitFor();
    // Recycled rows and scroll events are committed on animation frames.
    for (let frame = 0; frame < 60; frame++) {
      const position = await list.evaluate(firstVisible);
      if (position?.name === expected.name && Math.abs(position.offset - expected.offset) <= 1) return;
      await page.evaluate(() => new Promise(requestAnimationFrame));
    }
    assert.deepEqual(await list.evaluate(firstVisible), expected);
  };

  await pick(id('rsb-open'), navigationFixture);
  const search = page.getByPlaceholder('搜索当前位置');
  await search.fill('Nav_Packet');
  await button('名称').click();
  const packets = id('rsb-packets');
  const packet = row('packet', 'Nav_Packet_038');
  const archivePosition = await scroll(packets, 56 * 50 + 13, packet);
  await packet.focus();
  await page.keyboard.press('Shift+F10');
  await menu('打开').waitFor();
  assert.equal(await packet.getAttribute('aria-selected'), 'true');
  assert.deepEqual(await allItems(), ['打开', '替换 RSG', '重命名', '删除', '属性', '提取']);
  assert.ok(await menu('删除').isEnabled(), 'a visible RSG can be deleted');
  await page.keyboard.press('Escape');
  await menu('打开').waitFor({ state: 'hidden' });
  await openMenu(packet, '打开');
  await menu('打开').click();
  const folder = row('packet-directory', /^scroll$/i);
  await openMenu(folder, '新建文件夹');
  assert.ok(await menu('删除').isEnabled(), 'a folder containing packed files can be deleted');
  await menu('打开').click();

  const files = id('rsb-packet-files');
  await search.fill('item');
  const kind = id('rsb-file-kind').getByRole('combobox');
  await kind.click();
  await page.getByRole('option', { name: '文件', exact: true }).click();
  await button('名称').click();
  const file = row('packet-file', /^item051\.txt$/i);
  const insidePosition = await scroll(files, 50 * 50 + 17, file);
  await openMenu(file, '属性');
  assert.equal(await file.getAttribute('aria-selected'), 'true');
  assert.deepEqual(await allItems(), ['替换文件', '重命名', '删除', '属性', '提取']);
  await page.keyboard.press('Escape');
  await menu('属性').waitFor({ state: 'hidden' });

  await dropArchive(page, widePtxFixture);
  await tab(path.basename(widePtxFixture)).waitFor();
  await tab(path.basename(navigationFixture)).click();
  await checkPosition(files, insidePosition);
  assert.equal(await file.getAttribute('aria-selected'), 'true');
  await id('rsb-show-resources').click();
  await id('rsb-show-files').click();
  await checkPosition(files, insidePosition);
  await id('rsb-file-back').click();
  await folder.waitFor();
  await id('rsb-file-forward').click();
  await checkPosition(files, insidePosition);
  assert.equal(await search.inputValue(), 'item');
  assert.equal(await kind.innerText(), '文件');
  assert.equal(await file.getAttribute('aria-selected'), 'true');
  await id('rsb-file-up').click();
  await folder.waitFor();
  await id('rsb-file-up').click();
  await checkPosition(packets, archivePosition);
  assert.equal(await packet.getAttribute('aria-selected'), 'true');
  assert.equal(await search.inputValue(), 'Nav_Packet');

  // Right-clicking a child folder targets it, without first navigating into it.
  await openMenu(packet, '打开');
  await menu('打开').click();
  await openMenu(folder, '添加文件或纹理到此处');
  const importFile = { name: '00-menu.PTX', mimeType: 'application/octet-stream', buffer: Buffer.from('raw Part 0 data') };
  await pick(menu('添加文件或纹理到此处'), importFile);
  await id('rsb-packet-import-dialog').getByRole('button', { name: '添加', exact: true }).click();
  const rawPtx = row('packet-file', /^00-menu\.ptx$/i);
  await openMenu(rawPtx, '替换文件');
  assert.deepEqual(await allItems(), ['替换文件', '重命名', '删除', '属性', '提取'],
    'a raw Part 0 file named .PTX cannot be previewed or exported as PNG');
  assert.ok(await menu('删除').isEnabled());
  await page.keyboard.press('Escape');
  await menu('替换文件').waitFor({ state: 'hidden' });
  await id('rsb-file-path').getByRole('button', { name: /^scroll$/i }).waitFor();
  await id('rsb-file-up').click();
  await openMenu(folder, '打开');
  await page.keyboard.press('Escape');
  await menu('打开').waitFor({ state: 'hidden' });
  await openMenu(id('rsb-packet-blank'), '新建文件夹');
  assert.deepEqual(await allItems(), ['新建文件夹', '添加文件或纹理到此处']);
  assert.notEqual(await folder.getAttribute('aria-selected'), 'true');
  await page.keyboard.press('Escape');
  await menu('新建文件夹').waitFor({ state: 'hidden' });

  await openMenu(id('rsb-packet-blank'), '新建文件夹');
  await menu('新建文件夹').click();
  const folderDialog = id('rsb-packet-file-dialog');
  await folderDialog.getByRole('textbox', { name: '文件夹名称' }).fill('menu-only-folder');
  await folderDialog.getByRole('button', { name: '创建', exact: true }).click();
  const virtualFolder = row('packet-directory', /^menu-only-folder$/i);
  await openMenu(virtualFolder, '删除');
  assert.ok(await menu('删除').isEnabled(), 'a virtual folder needs no packed files to be deleted');
  await menu('删除').click();
  await folderDialog.getByRole('button', { name: '确认删除', exact: true }).click();
  await virtualFolder.waitFor({ state: 'hidden' });

  await folder.dblclick();
  await id('rsb-file-path').getByRole('button', { name: /^scroll$/i }).waitFor();

  await tab(path.basename(widePtxFixture)).click();
  await row('packet', 'Preview_Wide').dblclick();
  const ptx = row('packet-file', /^wide\.ptx$/i);
  await openMenu(ptx, '预览');
  assert.equal(await ptx.getAttribute('aria-selected'), 'true');
  assert.ok(await menu('导出为 PNG').isEnabled(), 'a Part 1 PTX still has both texture operations');
  await menu('预览').click();
  const image = id('rsb-image-preview');
  await image.waitFor();
  await id('rsb-preview-loading').waitFor({ state: 'hidden' });
  await openMenu(id('rsb-preview-canvas'), '复制图像');
  await menu('复制图像').click();
  await page.waitForFunction(() => window.rsbCopiedImage);
  assert.deepEqual(await page.evaluate(() => window.rsbCopiedImage), {
    active: true, type: 'image/png', size: [1024, 4],
  });
  const result = id('rsb-preview-result');
  await result.getByText('已复制预览图像').waitFor();
  await openMenu(id('rsb-preview-canvas'), '导出 PNG');
  assert.deepEqual(await readPng(page, await download(menu('导出 PNG'), 'wide.png')), {
    size: [1024, 4], pixel: [20, 40, 60, 255],
  });
  await result.getByText('已导出', { exact: true }).waitFor();
  await result.waitFor({ state: 'hidden' });
  await page.evaluate(() => { window.rsbFailCopy = true; });
  await id('rsb-preview-copy').click();
  await result.getByText(/复制图像失败/).waitFor();
  await button('关闭预览').click();
  await id('rsb-physical-ptx-thumbnail').click();
  await id('rsb-preview-copy').waitFor();
  assert.equal(await result.count(), 0, 'reopening a preview clears feedback for the previous action');
  await button('关闭预览').click();
  await openMenu(id('rsb-physical-ptx-thumbnail'), '复制图像');
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-texture-menu.png`) });
  }
  await page.keyboard.press('Escape');
  await menu('复制图像').waitFor({ state: 'hidden' });
  if (engine === 'chromium') {
    await page.setViewportSize({ width: 390, height: 844 });
    // The shell applies its responsive transition on the next frame.
    // Do not take touch coordinates from the still-mounted wide table.
    await page.waitForFunction(() => {
      const row = document.querySelector('[data-testid="rsb-packet-file-row"]');
      const bounds = row?.getBoundingClientRect();
      return bounds && bounds.x < 100 && bounds.width > 100 && bounds.width <= 390;
    });
    await ptx.waitFor();
    const touch = await page.context().newCDPSession(page);
    try {
      await touch.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      const bounds = await ptx.boundingBox();
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchStart', touchPoints: [{ x: bounds.x + 24, y: bounds.y + bounds.height / 2 }],
      });
      await menu('预览').waitFor();
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      const items = await allItems();
      assert.ok(items.includes('导出为 PNG') && !items.includes('新建文件夹'), `the row owns the long press: ${items}`);
      assert.equal(await image.count(), 0, 'lifting the finger must not activate the row');
    } finally {
      await touch.detach();
    }
  }
  console.log(engine, 'RSB context targeting, keyboard menu, texture clipboard/export and exact tab/history positions: OK');
}

// Check hit targets as well as geometry. A clipped button can have valid bounds.
async function checkPreviewLayout(page, width, height, { cold = false } = {}) {
  await page.mouse.move(0, 0);
  await page.setViewportSize({ width, height });
  await page.waitForFunction(({ width, height, cold }) => {
    const find = name => document.querySelector(`[data-testid="rsb-preview-${name}"]`);
    const box = name => find(name)?.getBoundingClientRect();
    const panel = box('dialog'), header = box('header');
    const bar = document.querySelector('[data-testid="lawnforge-topbar"]')?.getBoundingClientRect();
    if (!bar || !panel || !header || innerWidth !== width || innerHeight !== height) return false;
    if (width <= 640 || height <= 520) {
      if (panel.x || panel.y || panel.width !== width || panel.height !== height) return false;
    } else if (panel.top < bar.bottom || panel.bottom > height || Math.abs(box('scrim').top - bar.bottom) > 1) {
      return false;
    }
    const actions = cold ? ['close'] : ['close', 'copy', 'export', 'fit', 'actual', 'in', 'out'];
    for (const name of actions) {
      const el = find(name), rect = box(name);
      if (!rect || rect.width < 32 || rect.height < 32 || rect.left < 0 || rect.right > width
          || rect.top < 0 || rect.bottom > height
          || !el.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2))) return false;
    }
    if (cold) return box('loading')?.top >= header.bottom;
    const stage = box('canvas'), controls = box('controls'), summary = box('summary');
    if (!stage || !controls || !summary || !summary.height || stage.top < header.bottom - 1
        || stage.bottom > controls.top || stage.bottom > summary.top) return false;
    return width <= 640 ? summary.bottom <= controls.top : summary.right <= controls.left;
  }, { width, height, cold });
}

async function textureViewer(page, engine) {
  await page.addInitScript(() => {
    const send = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...transfer) {
      if (message?.request?.kind === 'preview' && message.request.payload?.spec?.max_dimension === 512
          && window.rsbHoldThumbnail) {
        // Exercise opening a texture before its inspector poster can finish.
        return;
      }
      if (message?.request?.kind === 'preview' && message.request.payload?.spec?.max_dimension === 2048) {
        const mode = window.rsbPreviewMode;
        window.rsbPreviewMode = null;
        if (mode === 'hold') {
          const settled = event => {
            if (event.data?.id === message.id) {
              this.removeEventListener('message', settled);
              window.rsbPreviewSettled = message.id;
            }
          };
          window.rsbResumePreview = () => {
            this.addEventListener('message', settled);
            send.call(this, message, ...transfer);
            window.rsbResumePreview = null;
            return message.id;
          };
          return;
        }
        if (mode === 'error') {
          queueMicrotask(() => this.dispatchEvent(new MessageEvent('message', {
            data: { id: message.id, ok: false, error: 'Fixture decode failed' },
          })));
          return;
        }
      }
      return send.call(this, message, ...transfer);
    };
  });
  await setup(page);
  const { id, button, pick, download, ready, select } = controls(page);
  const dialog = id('rsb-preview-dialog');
  const stage = id('rsb-preview-canvas');
  const image = id('rsb-image-preview');
  const loading = id('rsb-preview-loading');
  const zoom = id('rsb-preview-zoom');
  const header = id('rsb-preview-header');
  const footer = id('rsb-preview-footer');
  const topbar = id('lawnforge-topbar');
  const scrim = id('rsb-preview-scrim');
  const spinner = dialog.getByTestId('rsb-preview-spinner');
  const promote = id('rsb-preview-loading-badge');
  const copy = button('复制图像');
  const exportPng = button('导出原始尺寸 PNG');
  const fit = button('适应窗口');
  const actual = button('实际尺寸');
  const zoomOut = button('缩小');
  const thumb = id('rsb-physical-ptx-thumbnail');
  const checkHint = async (trigger, caption) => {
    await trigger.hover();
    const hint = id('lawnforge-tooltip').filter({ visible: true });
    await hint.waitFor();
    assert.deepEqual(await hint.allTextContents(), [caption], 'only one tooltip per control');
    await page.mouse.move(0, 0);
    await hint.waitFor({ state: 'hidden' });
  };
  const decodePixels = async (locator, expected) => {
    await locator.waitFor();
    for (let frame = 0; frame < 120; frame++) {
      const width = await locator.evaluate(el => (el instanceof HTMLImageElement ? el : el.querySelector('img'))?.naturalWidth);
      if (width === expected) return;
      await page.evaluate(() => new Promise(requestAnimationFrame));
    }
    assert.fail(`Preview never decoded to ${expected} pixels`);
  };
  const close = async () => {
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
  };
  const near = (value, expected, tolerance = 1) => {
    assert.ok(Math.abs(value - expected) <= tolerance, `${value} is not within ${tolerance} of ${expected}`);
  };
  const checkImagePlane = async mode => {
    // Resizing can change the fitted scale between two Playwright calls.
    const { assetWidth, assetHeight, bounds, stageBounds, zoomLabel } = await image.evaluate(node => {
      const img = node instanceof HTMLImageElement ? node : node.querySelector('img');
      return {
        assetWidth: img.naturalWidth, assetHeight: img.naturalHeight,
        bounds: node.getBoundingClientRect().toJSON(),
        stageBounds: document.querySelector('[data-testid="rsb-preview-canvas"]').getBoundingClientRect().toJSON(),
        zoomLabel: document.querySelector('[data-testid="rsb-preview-zoom"]').textContent,
      };
    });
    const scale = mode === 'fit' ? Math.min((stageBounds.width - 48) / assetWidth,
      (stageBounds.height - 48) / assetHeight, 16) : mode;
    const expectedWidth = assetWidth * scale;
    assert.equal(zoomLabel, `${Math.round(scale * 100)}%`);
    // The 1024×4 fixture is less than two CSS pixels tall on a phone.
    // Read the transformed bounds, not the integer layout box.
    near(bounds.width, expectedWidth, 0.02);
    near(bounds.height, assetHeight * expectedWidth / assetWidth, 0.02);
    near(bounds.x + bounds.width / 2, stageBounds.x + stageBounds.width / 2, 0.02);
    near(bounds.y + bounds.height / 2, stageBounds.y + stageBounds.height / 2, 0.02);
  };

  await pick(id('rsb-open'), widePtxFixture);
  await page.getByRole('row', { name: 'Preview_Wide', exact: true }).dblclick();
  await page.getByRole('row', { name: /^wide\.ptx$/i }).click();
  await decodePixels(thumb, 512);
  await checkHint(id('rsb-thumbnail-export'), '导出原始尺寸 PNG');
  await page.evaluate(() => { window.rsbPreviewMode = 'hold'; });
  await button('放大预览').click();
  await loading.getByText('正在加载高清预览').waitFor();
  await decodePixels(image, 512);
  await header.getByText('1024 × 4', { exact: true }).waitFor();
  await header.getByText('RGBA 8888', { exact: true }).waitFor();
  await promote.waitFor();
  await footer.waitFor();
  near(await spinner.evaluate(el => el.offsetWidth), 14);
  assert.ok((await promote.boundingBox()).y >= (await footer.boundingBox()).y);
  for (const surface of [dialog, promote, exportPng, id('rsb-preview-fit')]) {
    const style = await surface.evaluate(node => {
      const css = getComputedStyle(node);
      return [css.backgroundColor, css.backdropFilter];
    });
    assert.match(style[0], /^rgb\(/, 'preview surfaces use opaque theme colors');
    assert.equal(style[1], 'none');
  }
  for (const surface of [id('rsb-preview-controls'), scrim]) {
    assert.equal(await surface.evaluate(node => getComputedStyle(node).backdropFilter), 'none');
  }
  assert.equal(await copy.count(), 0, 'only ready previews display the original-image copy action');
  await exportPng.waitFor();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="rsb-preview-canvas"]')?.clientWidth === 390);
  await checkImagePlane('fit');
  await page.setViewportSize({ width: 1440, height: 960 });
  // The phone dialog may briefly occupy the whole desktop before NSH lays
  // out the bounded desktop dialog.
  await page.waitForFunction(() => {
    const width = document.querySelector('[data-testid="rsb-preview-canvas"]')?.clientWidth;
    return width > 1000 && width < window.innerWidth;
  });
  await checkImagePlane('fit');
  // Viewer fit reacts immediately, but the shell's toolbar animates to its
  // new height. Let it settle before testing the aligned scrim boundary.
  await page.waitForFunction(() => {
    const bar = document.querySelector('[data-testid="lawnforge-topbar"]')?.getBoundingClientRect();
    const shade = document.querySelector('[data-testid="rsb-preview-scrim"]')?.getBoundingClientRect();
    return bar && shade && Math.abs(bar.bottom - shade.y) <= 1;
  });
  await page.waitForFunction(() => window.rsbResumePreview);
  await page.evaluate(() => window.rsbResumePreview());
  await decodePixels(image, 1024);
  await loading.waitFor({ state: 'hidden' });
  await copy.waitFor();
  const full = await dialog.boundingBox();
  const canvas = await stage.boundingBox();
  await checkPreviewLayout(page, 1440, 960);
  assert.ok(full.width > 1000 && full.height > 720);
  const topbarBounds = await topbar.boundingBox();
  near((await scrim.boundingBox()).y, topbarBounds.y + topbarBounds.height);
  near((await image.boundingBox()).width, canvas.width - 48);
  await checkImagePlane('fit');
  assert.equal(await fit.getAttribute('aria-pressed'), 'true');
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-preview-fit.png`) });
  }

  await checkHint(exportPng, '导出原始尺寸 PNG');
  await checkHint(fit, '适应窗口');
  await checkHint(actual, '实际尺寸');
  await stage.focus();
  await page.keyboard.press('1');
  await checkImagePlane(1);
  await page.keyboard.press('=');
  await checkImagePlane(1.25);
  await page.keyboard.press('-');
  await checkImagePlane(1);
  await page.keyboard.press('0');
  await checkImagePlane('fit');
  await actual.click();
  await zoom.getByText('100%', { exact: true }).waitFor();
  const atActual = await image.boundingBox();
  near(atActual.width, 1024);
  await checkImagePlane(1);
  const x = canvas.x + canvas.width * 0.28;
  const y = canvas.y + canvas.height / 2;
  const anchor = (x - atActual.x) / atActual.width;
  await page.mouse.move(x, y);
  await page.mouse.wheel(0, -220);
  await zoom.getByText('125%', { exact: true }).waitFor();
  const zoomed = await image.boundingBox();
  near((x - zoomed.x) / zoomed.width, anchor, 0.003);
  const down = canvas.x + canvas.width / 2;
  await page.mouse.move(down, y);
  await page.mouse.down();
  // Pace the drag like a physical pointer: WebKit can deliver interpolated
  // moves faster than NSH updates the responder.
  for (let dx = 5; dx <= 70; dx += 5) {
    await page.mouse.move(down + dx, y);
    await page.evaluate(() => new Promise(requestAnimationFrame));
  }
  await page.mouse.up();
  const dragged = await image.boundingBox();
  assert.ok(dragged.x - zoomed.x > 55, `pointer drag did not move the image (${dragged.x - zoomed.x} px)`);
  near(dragged.width, zoomed.width);
  assert.deepEqual(await dialog.boundingBox(), full, 'the pan moves the image, not the dialog');

  await stage.dblclick({ position: { x: 140, y: 90 } });
  assert.equal(await fit.getAttribute('aria-pressed'), 'true');
  await stage.dblclick({ position: { x: 190, y: 90 } });
  await zoom.getByText('100%', { exact: true }).waitFor();
  await dialog.evaluate(el => { el.rsbResizeMarker = true; });
  await checkPreviewLayout(page, 390, 844);
  await zoom.getByText('100%', { exact: true }).waitFor();
  assert.equal(await dialog.evaluate(el => el.rsbResizeMarker), true, 'resize must keep the same modal');
  assert.equal(await dialog.count(), 1);
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-preview-mobile.png`) });
  if (engine === 'chromium') {
    const touch = await page.context().newCDPSession(page);
    try {
      await touch.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      const compact = await stage.boundingBox();
      const tx = compact.x + compact.width / 2;
      const ty = compact.y + compact.height / 2;
      const beforeTouch = await image.boundingBox();
      await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: tx, y: ty }] });
      for (let offset = 12; offset <= 60; offset += 12) {
        await touch.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: tx + offset, y: ty }] });
      }
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      assert.ok((await image.boundingBox()).x - beforeTouch.x > 38, 'a held finger pans the image');
      assert.equal(await page.getByRole('menuitem', { name: '复制图像' }).count(), 0);
    } finally {
      await touch.send('Emulation.setTouchEmulationEnabled', { enabled: false });
      await touch.detach();
    }
  }
  await fit.click();
  await checkImagePlane('fit');
  for (let i = 0; i < 11 && !await zoomOut.isDisabled(); i++) await zoomOut.click();
  await zoom.getByText('5%', { exact: true }).waitFor();
  await checkImagePlane(0.05);
  await fit.click();
  assert.deepEqual(await readPng(page, await download(button('导出原始尺寸 PNG'), 'wide.png')), {
    size: [1024, 4], pixel: [20, 40, 60, 255],
  });

  for (const [width, height] of [[390, 660], [320, 620], [390, 460], [844, 390],
    [1024, 768], [1280, 800], [1366, 768]]) {
    await checkPreviewLayout(page, width, height);
    await checkImagePlane('fit');
  }
  assert.equal(await dialog.evaluate(el => el.rsbResizeMarker), true);
  const gear = await id('lawnforge-settings-open').boundingBox();
  const gearX = gear.x + gear.width / 2, gearY = gear.y + gear.height / 2;
  assert.equal(await page.evaluate(({ x, y }) => document.elementFromPoint(x, y)
    ?.closest('[data-testid="rsb-preview-backdrop"]')?.dataset.testid, { x: gearX, y: gearY }),
  'rsb-preview-backdrop', 'the visible toolbar is still blocked by the modal');
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-preview-laptop.png`) });
  await page.mouse.click(gearX, gearY);
  await dialog.waitFor({ state: 'hidden' });
  assert.equal(await id('lawnforge-settings').isVisible(), false, 'backdrop dismisses only the viewer, not the underlying Settings button');

  // A detached panel must stay closed when a pending task completes.
  await page.setViewportSize({ width: 1440, height: 960 });
  await decodePixels(thumb, 512);
  await page.evaluate(() => { window.rsbPreviewMode = 'hold'; });
  await button('放大预览').click();
  await page.waitForFunction(() => window.rsbResumePreview);
  await close();
  const canceled = await page.evaluate(() => window.rsbResumePreview());
  await page.waitForFunction(id => window.rsbPreviewSettled === id, canceled);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  assert.equal(await dialog.count(), 0);

  await page.evaluate(() => { window.rsbPreviewMode = 'error'; });
  await button('放大预览').click();
  const error = id('rsb-preview-error');
  await error.getByText(/Fixture decode failed/).waitFor();
  await error.getByText('无法预览此纹理', { exact: true }).waitFor();
  await page.getByRole('alertdialog', { name: '无法预览此纹理', exact: true }).waitFor();
  await error.getByText(/^wide\.ptx$/i).waitFor();
  const dismiss = dialog.getByRole('button', { name: '关闭', exact: true });
  const errorBox = await dialog.boundingBox(), dismissBox = await dismiss.boundingBox();
  assert.ok(errorBox.width <= 460 && errorBox.height < 330 && errorBox.height > dismissBox.height);
  near(dismissBox.height, 40);
  assert.ok(dismissBox.y >= (await error.boundingBox()).y + (await error.boundingBox()).height);
  assert.equal(await header.count() + await footer.count() + await stage.count(), 0,
    'failed previews replace the viewer chrome rather than placing an error on the checkerboard');
  await page.waitForFunction(() => document.activeElement?.dataset.testid === 'rsb-preview-error-dismiss');
  await page.setViewportSize({ width: 320, height: 460 });
  await page.waitForFunction(() => {
    const button = document.querySelector('[data-testid="rsb-preview-error-dismiss"]');
    const rect = button?.getBoundingClientRect();
    return rect && button.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2));
  });
  await dismiss.click();
  await page.setViewportSize({ width: 1440, height: 960 });
  await dialog.waitFor({ state: 'hidden' });

  await id('rsb-show-resources').click();
  await ready();
  await select('LEAF', { open: true });
  await decodePixels(image, 2);
  await header.getByText('2 × 2', { exact: true }).waitFor();
  await header.getByText('PNG', { exact: true }).waitFor();
  await actual.click();
  near((await image.boundingBox()).width, 2);
  await stage.click({ button: 'right', position: { x: 100, y: 30 } });
  const exportItem = page.getByRole('menuitem', { name: '导出 PNG', exact: true });
  const cropped = await readPng(page, await download(exportItem, 'leaf.png'));
  assert.deepEqual(cropped, { size: [2, 2], pixel: [20, 40, 60, 255] });
  await close();

  // A fresh archive excludes a cached thumbnail from the cold-load scenario.
  await id('rsb-show-files').click();
  await pick(id('rsb-new-tab'), {
    name: 'cold-preview.rsb', mimeType: 'application/octet-stream', buffer: fs.readFileSync(widePtxFixture),
  });
  await page.getByRole('row', { name: 'Preview_Wide', exact: true }).dblclick();
  const coldEntry = page.getByRole('row', { name: /^wide\.ptx$/i });
  await page.evaluate(() => { window.rsbHoldThumbnail = true; window.rsbPreviewMode = 'hold'; });
  await coldEntry.click({ button: 'right' });
  await page.getByRole('menuitem', { name: '预览', exact: true }).click();
  await page.waitForFunction(() => window.rsbResumePreview);
  await header.getByText(/^wide\.ptx$/i).waitFor();
  await loading.getByText('正在解码 PTX', { exact: true }).waitFor();
  await loading.getByText('关闭预览即可停止加载', { exact: true }).waitFor();
  assert.equal(await footer.count() + await copy.count() + await exportPng.count() + await stage.count(), 0);
  near(await spinner.evaluate(el => el.offsetHeight), 32);
  await checkPreviewLayout(page, 390, 460, { cold: true });
  await id('rsb-preview-close').click();
  await dialog.waitFor({ state: 'hidden' });
  console.log(engine, 'RSB texture fit/actual, anchored wheel, pan, double click, compact original PNG, loading/cancel/error and resource PNG: OK');
}

async function resourceImageWorker(page, engine) {
  assert.ok(fs.existsSync(atlasFixture), 'Generate the large PTX atlas with scripts/ui-tests/build-nsh-fixtures.sh');
  await page.addInitScript(() => {
    const send = Worker.prototype.postMessage;
    const terminate = Worker.prototype.terminate;
    const workers = new WeakMap();
    let next = 0;
    window.rsbImageWork = [];
    window.rsbImageTerminated = [];
    Worker.prototype.terminate = function () {
      const id = workers.get(this);
      if (id) window.rsbImageTerminated.push(id);
      return terminate.call(this);
    };
    Worker.prototype.postMessage = function (message, ...args) {
      const { kind, payload } = message?.request || {};
      if (kind !== 'resource_image' && kind !== 'replace_resource_image') return send.call(this, message, ...args);
      if (!workers.has(this)) workers.set(this, ++next);
      const started = performance.now();
      const job = {
        worker: workers.get(this), kind, upload: payload.source?.data?.byteLength ?? 0,
        pitch: payload.source?.ptx?.pitch ?? null, crop: payload.region ?? null, frames: 0, elapsed: null,
      };
      window.rsbImageWork.push(job);
      if (window.rsbHoldImageWork) {
        // Leave exactly this request pending to test that closing the preview
        // terminates its own worker while the app remains interactive.
        window.rsbHoldImageWork = false;
        job.held = true;
        return;
      }
      const frame = () => {
        if (job.elapsed === null && !window.rsbImageTerminated.includes(job.worker)) {
          job.frames++;
          requestAnimationFrame(frame);
        }
      };
      requestAnimationFrame(frame);
      const received = event => {
        if (event.data?.id !== message.id) return;
        job.elapsed = Math.round(performance.now() - started);
        this.removeEventListener('message', received);
      };
      this.addEventListener('message', received);
      return send.call(this, message, ...args);
    };
  });
  await setup(page);
  const { id, button, tab, pick, ready, select, search, row, download, save } = controls(page);
  const filename = path.basename(atlasFixture);
  const expectedPitch = 3072 * 4 + 16;
  const expectedUpload = expectedPitch * 2048;
  const work = () => page.evaluate(() => window.rsbImageWork);
  const previewDialog = id('rsb-preview-dialog');
  const atlasImage = id('rsb-image-preview');
  const close = () => button('关闭预览').click();
  const extract = resource => download(button('导出所选 (1)'), resource);
  const leafPixel = [1, 1, 48, 255];
  const budPixel = [3070 % 251, 2046 % 241, (31 * 3070 + 17 * 2046) % 223, 255];

  await pick(id('rsb-open'), atlasFixture);
  await id('rsb-show-resources').click();
  await ready();
  await select('ATLAS');
  await page.evaluate(() => { window.rsbHoldImageWork = true; });
  await row('ATLAS').press('Enter');
  await page.waitForFunction(() => window.rsbImageWork.some(job => job.held));
  await id('rsb-preview-loading').getByText('正在读取图片').waitFor();
  const held = (await work()).find(job => job.held);
  assert.equal(held.upload, expectedUpload);
  await close();
  await previewDialog.waitFor({ state: 'hidden' });
  await page.waitForFunction(id => window.rsbImageTerminated.includes(id), held.worker);

  await row('ATLAS').dblclick();
  await atlasImage.waitFor();
  await page.waitForFunction(() => {
    const node = document.querySelector('[data-testid="rsb-image-preview"]');
    const image = node instanceof HTMLImageElement ? node : node?.querySelector('img');
    return image?.complete && image.naturalWidth === 3072 && image.naturalHeight === 2048;
  });
  await id('rsb-preview-format').getByText('PNG', { exact: true }).waitFor();
  await id('rsb-preview-dimensions').getByText('3072 × 2048').waitFor();
  const originalSize = page.viewportSize();
  for (const size of [{ width: 390, height: 660 }, { width: 844, height: 390 }, originalSize]) {
    await checkPreviewLayout(page, size.width, size.height);
    const canvas = await id('rsb-preview-canvas').boundingBox();
    const image = await atlasImage.boundingBox();
    assert.ok(image.y >= canvas.y + 23 && image.y + image.height <= canvas.y + canvas.height - 23);
    assert.ok(image.x >= canvas.x + 23 && image.x + image.width <= canvas.x + canvas.width - 23);
  }
  const rendered = (await work()).at(-1);
  assert.equal(rendered.kind, 'resource_image');
  assert.equal(rendered.upload, expectedUpload);
  assert.equal(rendered.pitch, expectedPitch);
  assert.ok(rendered.elapsed < 80 || rendered.frames >= 2, 'the UI keeps painting during the full-size worker render');
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-large-atlas-preview.png`) });
  }
  await close();

  await search.fill('');
  await id('rsb-resource-folder').and(button('images')).dblclick();
  await row('LEAF').click();
  await row('BUD').click({ modifiers: ['Control'] });
  const beginBatch = (await work()).length;
  const zipFile = await download(button('导出所选 (2)'), filename.replace(/\.rsb$/i, '-resources.zip'));
  const zip = storedZipEntries(fs.readFileSync(await zipFile.path()));
  assert.deepEqual([...zip.keys()].sort(), ['images/bud.png', 'images/leaf.png']);
  assert.deepEqual(await readPngBytes(page, zip.get('images/leaf.png')), { size: [2, 2], pixel: leafPixel });
  assert.deepEqual(await readPngBytes(page, zip.get('images/bud.png')), { size: [2, 2], pixel: budPixel });
  const batch = (await work()).slice(beginBatch);
  assert.deepEqual(batch.map(job => [job.kind, job.upload, !!job.crop]), [
    ['resource_image', expectedUpload, true], ['resource_image', 0, true],
  ]);
  assert.equal(batch[0].worker, batch[1].worker, 'two crops share one decoded worker atlas');

  const pixel = [230, 15, 92, 255];
  await select('LEAF');
  await button('替换内容').click();
  await pick(id('rsb-pick-replacement'), { name: 'new-leaf.png', mimeType: 'image/png', buffer: await png(page, 2, pixel) });
  await id('rsb-resource-editor').getByRole('button', { name: '应用修改', exact: true }).click();
  await id('rsb-resource-editor').waitFor({ state: 'hidden' });
  await ready();
  const replacement = (await work()).find(job => job.kind === 'replace_resource_image');
  assert.ok(replacement, 'image replacement ran in its own worker');
  assert.equal(replacement.upload, expectedUpload);
  assert.equal(replacement.pitch, expectedPitch);
  assert.deepEqual(replacement.crop, { x: 1, y: 1, width: 2, height: 2 });
  const saved = await save(filename);
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  // Reopen a fresh File object, not the editor's in-memory image or journal.
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'nsh-rsb-atlas-'));
  const reopened = path.join(directory, filename);
  try {
    fs.copyFileSync(await saved.path(), reopened);
    await button(`关闭 ${filename}`).click();
    await tab(filename).waitFor({ state: 'hidden' });
    await dropArchive(page, reopened);
    await tab(filename).waitFor();
    await page.waitForFunction(() => document.querySelector('[data-testid="rsb-show-files"], [data-testid="rsb-show-resources"]'));
    if (await id('rsb-show-resources').getAttribute('aria-pressed') !== 'true') await id('rsb-show-resources').click();
    await ready();
    await select('LEAF');
    assert.deepEqual(await readPng(page, await extract('leaf.png')), { size: [2, 2], pixel });
    await select('BUD');
    assert.deepEqual(await readPng(page, await extract('bud.png')), { size: [2, 2], pixel: budPixel });
    assert.equal((await work()).at(-1).pitch, expectedPitch, 'row stride survives saving and reopening');
  } finally {
    fs.rmSync(directory, { recursive: true });
  }
  const reads = await page.evaluate(() => window.rsbReads);
  assert.ok(reads.max <= expectedUpload + 8 * 4096);
  console.log(engine, '3072×2048 atlas worker render, cancelled preview, one upload for two crops, PTX edit and fresh reopen: OK', {
    renderMs: rendered.elapsed, renderFrames: rendered.frames, largestRead: reads.max,
  });
}

function watchCatalogWorkers(page) {
  let count = 0;
  page.on('worker', worker => {
    if (worker.url().includes('/rsb-catalog-worker.js')) count++;
  });
  return () => count;
}

async function watchZipWorkers(page) {
  await page.addInitScript(() => {
    const send = Worker.prototype.postMessage;
    const terminate = Worker.prototype.terminate;
    const objectUrl = URL.createObjectURL;
    const revoke = URL.revokeObjectURL;
    const workers = new WeakMap();
    const urls = new Set();
    let next = 0;
    const trace = window.rsbZipTrace = { requests: [], terminated: [], downloads: [], released: 0, hold: null, skip: 0 };
    Worker.prototype.terminate = function () {
      const worker = workers.get(this);
      if (worker) trace.terminated.push(worker);
      return terminate.call(this);
    };
    Worker.prototype.postMessage = function (message, ...args) {
      const { kind, payload } = message?.request || {};
      if (!kind?.startsWith('zip_')) return send.call(this, message, ...args);
      if (!workers.has(this)) workers.set(this, ++next);
      const job = { worker: workers.get(this), kind };
      trace.requests.push(job);
      if (kind === 'zip_open') job.scratch = payload;
      if (kind === 'zip_begin') job.size = payload[1];
      if (kind === 'zip_chunk') {
        job.size = payload.byteLength;
        job.transferred = args[0]?.[0] === payload.buffer;
      }
      if (trace.hold === kind) {
        if (trace.skip > 0) trace.skip--;
        else {
          trace.hold = null;
          job.held = true;
          return;
        }
      }
      if (kind === 'zip_open' || kind === 'zip_finish') {
        const received = event => {
          if (event.data?.id !== message.id) return;
          const response = event.data?.response;
          if (kind === 'zip_open') job.staged = response === true;
          else job.result = response instanceof Blob ? { type: response.type, size: response.size } : null;
          this.removeEventListener('message', received, true);
        };
        this.addEventListener('message', received, true);
      }
      return send.call(this, message, ...args);
    };
    URL.createObjectURL = function (blob) {
      const url = objectUrl.call(this, blob);
      if (blob?.type === 'application/zip') {
        urls.add(url);
        trace.downloads.push(blob.size);
      }
      return url;
    };
    URL.revokeObjectURL = function (url) {
      if (urls.delete(url)) trace.released++;
      return revoke.call(this, url);
    };
  });
  return () => page.evaluate(() => window.rsbZipTrace);
}

async function resourceZipWorker(page, engine) {
  assert.ok(fs.existsSync(atlasFixture), 'Generate the large PTX atlas with scripts/ui-tests/build-nsh-fixtures.sh');
  const trace = await watchZipWorkers(page);
  await setup(page);
  const { id, button, pick, ready, download } = controls(page);
  const filename = path.basename(atlasFixture);
  const pitch = 3072 * 4 + 16;
  const chunkSize = 4 * 1024 * 1024;
  const expectedSize = pitch * 2048;
  const expectedChunks = Array.from({ length: Math.ceil(expectedSize / chunkSize) },
    (_, i) => Math.min(chunkSize, expectedSize - i * chunkSize));
  const cancelled = id('rsb-status').getByText('已取消导出，未保存文件', { exact: true });
  const checkJob = async (after, downloadBytes, otherSizes = []) => {
    const { requests, terminated, downloads } = await trace();
    const job = requests.slice(after);
    const workers = new Set(job.map(entry => entry.worker));
    assert.equal(workers.size, 1, 'one background worker per ZIP');
    assert.ok(terminated.includes(job[0].worker), 'finished ZIP releases its worker');
    const chunks = job.filter(entry => entry.kind === 'zip_chunk');
    assert.ok(chunks.every(chunk => chunk.transferred));
    const sorted = values => [...values].sort((a, b) => a - b);
    assert.deepEqual(sorted(chunks.map(chunk => chunk.size)), sorted([...expectedChunks, ...otherSizes]));
    assert.deepEqual(sorted(job.filter(entry => entry.kind === 'zip_begin').map(entry => entry.size)),
      sorted([expectedSize, ...otherSizes]));
    assert.deepEqual(job.at(-1).result, { type: 'application/zip', size: downloadBytes });
    assert.equal(downloads.at(-1), downloadBytes, 'the Worker Blob is used as the actual download');
  };

  await pick(id('rsb-open'), atlasFixture);
  // The physical-browser tests cover pointer double clicks. Start this ZIP
  // test via the row's keyboard action so it doesn't depend on click timing.
  await page.getByRole('row', { name: 'Textures_768', exact: true }).press('Enter');
  await id('rsb-packet-files').waitFor();
  const directory = id('rsb-packet-directory-row').and(page.getByRole('row', { name: /^atlases$/i }));
  await directory.click();
  const physicalZip = await download(id('rsb-extract-selected'), 'Textures_768.zip');
  const physicalBytes = fs.readFileSync(await physicalZip.path());
  const physical = [...storedZipEntries(physicalBytes)];
  assert.equal(physical.length, 1);
  assert.equal(physical[0][0].toLowerCase(), 'atlases/test.ptx');
  const atlas = physical[0][1];
  assert.equal(atlas.length, expectedSize);
  assert.deepEqual([...atlas.subarray(0, 4)], [0, 0, 0, 255]);
  assert.deepEqual([...atlas.subarray(pitch - 16, pitch)], Array(16).fill(0xa5));
  assert.deepEqual([...atlas.subarray(pitch, pitch + 4)], [0, 1, 17, 255]);
  await checkJob(0, physicalBytes.length);
  await id('rsb-status').getByText('已提取 1 个文件', { exact: true }).waitFor();

  await id('rsb-show-resources').click();
  await ready();
  const folder = name => id('rsb-resource-folder').and(button(name));
  await folder('atlases').click();
  await folder('data').click({ modifiers: ['Control'] });
  const exportBatch = button('导出所选 (2)');
  const zipName = filename.replace(/\.rsb$/i, '-resources.zip');

  // Cancel one ZIP while awaiting a payload acknowledgement and another
  // just before finalization. Neither can publish a partial archive.
  for (const kind of ['zip_chunk', 'zip_finish']) {
    const { requests, downloads } = await trace();
    await page.evaluate(kind => { window.rsbZipTrace.hold = kind; }, kind);
    await exportBatch.click();
    const held = await page.waitForFunction(after =>
      window.rsbZipTrace.requests.slice(after).find(job => job.held), requests.length);
    const worker = (await held.jsonValue()).worker;
    await id('rsb-cancel-export').click();
    await cancelled.waitFor();
    await page.waitForFunction(worker => window.rsbZipTrace.terminated.includes(worker), worker);
    const afterCancel = await trace();
    assert.deepEqual(afterCancel.downloads, downloads);
    const opened = afterCancel.requests.find(job => job.worker === worker && job.kind === 'zip_open');
    assert.equal(typeof opened?.staged, 'boolean');
    if (opened.staged) {
      await page.waitForFunction(async ([directory, filename]) => {
        const root = await navigator.storage.getDirectory();
        const folder = await root.getDirectoryHandle(directory);
        try {
          await folder.getFileHandle(filename);
          return false;
        } catch (error) {
          return error.name === 'NotFoundError';
        }
      }, opened.scratch);
    }
  }

  const beginBatch = (await trace()).requests.length;
  const logicalZip = await download(exportBatch, zipName);
  const logicalBytes = fs.readFileSync(await logicalZip.path());
  const logical = storedZipEntries(logicalBytes);
  assert.deepEqual([...logical.keys()].sort(), ['atlases/test.ptx', 'data/config.txt']);
  assert.ok(logical.get('atlases/test.ptx').equals(atlas), 'both ZIPs contain the same raw PTX');
  assert.equal(logical.get('data/config.txt').toString(), 'original config');
  await checkJob(beginBatch, logicalBytes.length, [Buffer.byteLength('original config')]);
  assert.equal((await trace()).downloads.length, 2, 'only complete ZIPs are published');
  await page.waitForFunction(() => window.rsbZipTrace.released === 2, null, { timeout: 10_000 });
  console.log(engine, 'physical and logical ZIP workers use 4 MiB transfers; cancelled chunk and finish publish nothing: OK');
}

function inspectLargeZip(filename) {
  const { crc32 } = require('node:zlib');
  const fd = fs.openSync(filename, 'r');
  const chunk = Buffer.allocUnsafe(4 * 1024 * 1024);
  const read = (start, length, buffer = Buffer.allocUnsafe(length)) => {
    assert.equal(fs.readSync(fd, buffer, 0, length, start), length);
    return buffer.subarray(0, length);
  };
  try {
    return [...storedZipRecords(read)].map(({ name, start, size, crc }) => {
      let checksum = 0;
      for (let offset = 0; offset < size; offset += chunk.length) {
        checksum = crc32(read(start + offset, Math.min(size - offset, chunk.length), chunk), checksum);
      }
      assert.equal(checksum, crc, name);
      return { name, size, crc, text: size < 4096 ? read(start, size).toString() : null };
    });
  } finally {
    fs.closeSync(fd);
  }
}

async function resourceZipSplit(page, engine, cancelSecond = false) {
  assert.ok(fs.existsSync(zipSplitFixture), 'Generate an RSB_ZIP_SPLIT_FIXTURE_PATH with the write_zip_split_fixture_when_requested test');
  const trace = await watchZipWorkers(page);
  await setup(page);
  const { id, button, pick, ready } = controls(page);
  const stem = path.basename(zipSplitFixture, '.rsb');
  const partName = part => stem + '-resources' + (part === 1 ? '' : '-part02') + '.zip';
  const waitDownload = part => page.waitForEvent('download', {
    timeout: 90_000, predicate: file => file.suggestedFilename() === partName(part),
  });
  await pick(id('rsb-open'), zipSplitFixture);
  await id('rsb-show-resources').click();
  await ready();
  await id('rsb-resource-folder').and(button('split')).click();
  if (cancelSecond) {
    await page.evaluate(() => {
      window.rsbZipTrace.hold = 'zip_finish';
      window.rsbZipTrace.skip = 1;
    });
    const [first] = await Promise.all([waitDownload(1), button('导出所选 (6)').click()]);
    await page.waitForFunction(() => window.rsbZipTrace.requests.some(job => job.held));
    await id('rsb-cancel-export').click();
    await id('rsb-status').getByText('已取消导出，已保存前 1 个分卷', { exact: true }).waitFor();
    assert.equal((await trace()).downloads.length, 1);
    assert.equal(inspectLargeZip(await first.path()).length, 4);
    console.log(engine, 'cancelling the second ZIP leaves the first 512 MiB download intact: OK');
    return;
  }
  const [first, second] = await Promise.all([
    waitDownload(1), waitDownload(2), button('导出所选 (6)').click(),
  ]);
  await id('rsb-status').getByText('已导出 5 个资源 · 跳过 1 项 · 共 2 个 ZIP', { exact: true }).waitFor();
  for (const file of [first, second]) assert.equal(await file.failure(), null, file.suggestedFilename());

  const firstEntries = inspectLargeZip(await first.path());
  const secondEntries = inspectLargeZip(await second.path());
  const perFile = 128 * 1024 * 1024;
  const { crc32 } = require('node:zlib');
  const sample = Buffer.alloc(4 * 1024 * 1024, 0x69);
  let payloadCrc = 0;
  for (let count = 0; count < perFile; count += sample.length) payloadCrc = crc32(sample, payloadCrc);
  assert.deepEqual(firstEntries.map(entry => entry.name), [
    'split/payload.bin', 'split/payload (2).bin', 'split/payload (3).bin', 'split/payload (4).bin',
  ]);
  assert.equal(secondEntries[0].name, 'split/payload.bin');
  const dataEntries = [...firstEntries, secondEntries[0]];
  assert.ok(dataEntries.every(entry => entry.size === perFile && entry.crc === payloadCrc));
  assert.equal(secondEntries.length, 2);
  assert.equal(secondEntries[1].name, '_export-errors.txt');
  assert.match(secondEntries[1].text, /split\/missing\.bin/);
  const { requests, downloads } = await trace();
  assert.equal(downloads.length, 2);
  const chunks = requests.filter(job => job.kind === 'zip_chunk');
  assert.ok(chunks.every(job => job.transferred && job.size <= 4 * 1024 * 1024));
  assert.ok(downloads[0] > 512 * 1024 * 1024, 'exactly 512 MiB of payload plus ZIP headers');
  const backing = requests.filter(job => job.kind === 'zip_open').map(job => job.staged ? 'file' : 'Blob');
  console.log(engine, '640 MiB selected resources: actual 512+128 MiB ZIP downloads, CRCs and skipped-entry report: OK', backing);
}

async function large(page, engine, original, second, byteLengths) {
  const catalogWorkers = watchCatalogWorkers(page);
  await setup(page);
  const { id, tab, search, ready, row, rename, save, download } = controls(page);
  await dropArchive(page, original);
  await tab('first.rsb').waitFor();
  await id('rsb-show-resources').click();
  await ready();
  assert.ok(catalogWorkers() >= 1, 'The first catalog must run in a Worker');
  await id('rsb-resource-folder').filter({ hasText: /^data/ }).first().dblclick();
  await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
  await row('CONFIG').waitFor();

  const workersBeforeDrop = catalogWorkers();
  // An invalid second drop must leave the first catalog interactive and must
  // not leave an opening state that prevents trying another file.
  await dropArchive(page, path.join(path.dirname(original), 'invalid.rsb'), true);
  await id('rsb-status').getByText(/打开 RSB 失败/).waitFor();
  assert.equal(await id('rsb-tab').count(), 1);
  assert.equal(catalogWorkers(), workersBeforeDrop, 'a rejected header does not start a catalog');
  await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
  await search.fill('rsb-regression-no-match');
  await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
  await search.fill('');
  await row('CONFIG').waitFor();

  await dropArchive(page, second, true);
  await tab('second.rsb').waitFor();
  await ready();
  assert.ok(catalogWorkers() > workersBeforeDrop, 'The second catalog must use a new Worker');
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
  const workersBeforeEdit = catalogWorkers();
  await rename('ATLAS', 'LARGE_ARCHIVE_ATLAS');
  const editedSave = await save('second.rsb');
  await editedSave.cancel().catch(() => {});
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  await ready();
  assert.ok(catalogWorkers() > workersBeforeEdit, 'Edited catalogs must also run in Workers');
  await row('LARGE_ARCHIVE_ATLAS').waitFor();
  const operations = await page.evaluate(() => window.rsbWorkerOperations);
  assert.ok(operations.definition_apply >= 1 && operations.repack >= 1 && operations.save_plan === 1, JSON.stringify(operations));

  await id('rsb-show-files').click();
  await id('rsb-new-item').click();
  await id('rsb-packet-edit-dialog').getByRole('button', { name: '创建', exact: true }).click();
  await id('rsb-packet-row').filter({ hasText: /NewRsg/ }).waitFor();
  const structural = await save('second.rsb');
  await structural.cancel().catch(() => {});
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  await id('rsb-packet-row').filter({ hasText: /NewRsg/ }).waitFor();
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.save_plan), 2);

  // Skip the oversized raw RSG before reading it. Its smaller sibling should
  // still be extractable, with a report explaining the missing packet.
  const textures = page.getByRole('row', { name: 'Textures_768', exact: true }).getByTestId('rsb-file-check');
  await page.getByRole('row', { name: 'Data_Common', exact: true }).click();
  await textures.click();
  const partial = await download(id('rsb-extract-selected'), 'second-packets.zip');
  const extracted = storedZipEntries(fs.readFileSync(await partial.path()));
  assert.deepEqual([...extracted.keys()], ['Textures_768.rsg', '_export-errors.txt']);
  assert.match(extracted.get('_export-errors.txt').toString(), /Data_Common\.rsg.*512 MiB/);
  await textures.click();
  const direct = await download(id('rsb-extract-selected'), 'Data_Common.rsg');
  await direct.cancel().catch(() => {}); // Single selection streams the original slice without a ZIP.

  const stats = await page.evaluate(() => window.rsbReads);
  assert.equal(stats.rejected, 0);
  assert.ok(stats.max < 1024 * 1024, JSON.stringify(stats));
  assert.ok(stats.bytes < 4 * 1024 * 1024, JSON.stringify(stats));
  assert.equal(stats.downloads[0], byteLengths[1]);
  assert.ok(stats.downloads[1] >= 990_000_000, 'composed file still contains the large unmodified packet');
  assert.ok(stats.downloads[2] >= 990_000_000, 'structural save also preserves the large original range');
  console.log(engine, 'sequential sparse RSBs + failed-drop recovery + bounded definition and structural saves: OK', {
    sizes: byteLengths, largestRead: stats.max, totalRead: stats.bytes, savedSizes: stats.downloads.slice(1),
  });
}

async function real(page, engine, files, byteLengths) {
  const catalogWorkers = watchCatalogWorkers(page);
  await setup(page);
  page.setDefaultTimeout(90_000);
  const { id, tab, search, ready, row, rename } = controls(page);
  const [firstName, secondName] = files.map(file => path.basename(file));
  await page.evaluate(() => {
    const frames = window.rsbFrames = { running: true, count: 0, longestGap: 0, phase: 'initial', gaps: {} };
    let previous;
    const heartbeat = now => {
      if (!frames.running) return;
      if (previous !== undefined) {
        const gap = now - previous;
        frames.longestGap = Math.max(frames.longestGap, gap);
        frames.gaps[frames.phase] = Math.max(frames.gaps[frames.phase] || 0, gap);
      }
      previous = now;
      frames.count++;
      requestAnimationFrame(heartbeat);
    };
    requestAnimationFrame(heartbeat);
    // Capture the File published for download without writing a second copy of
    // the game archive. The synthetic test covers the actual download event.
    const click = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function () {
      if (this.protocol === 'blob:' && this.download.endsWith('.rsb')) return;
      return click.call(this);
    };
  });
  const stage = phase => page.evaluate(name => { window.rsbFrames.phase = name; }, phase);
  let phase = 'first archive';
  try {
    await stage('first index');
    await dropArchive(page, files[0]);
    await tab(firstName).waitFor();
    await stage('first catalog');
    await id('rsb-show-resources').click();
    await ready();
    await stage('first folder navigation');
    const folder = id('rsb-resource-folder').first();
    await folder.waitFor();
    const folderName = await folder.getAttribute('aria-label');
    assert.ok(folderName, 'First archive must have a browsable resource folder');
    await folder.dblclick();
    const crumb = id('rsb-resource-path').getByText(folderName, { exact: true });
    await crumb.waitFor();

    phase = 'second archive dropped on the resource list';
    await stage('second index and catalog');
    await dropArchive(page, files[1], true);
    await tab(secondName).waitFor();
    await ready();
    assert.equal(await id('rsb-tab').count(), 2);
    assert.equal(await crumb.count(), 0, 'second archive has its own starting directory');
    await id('rsb-resource-folder').or(id('rsb-resource-row')).first().waitFor();

    phase = 'switching and filtering both resource catalogs';
    for (const name of [firstName, secondName]) {
      await stage(`switch to ${name}`);
      await tab(name).click();
      await ready();
      if (name === firstName) await crumb.waitFor();
      await stage(`filter ${name}`);
      await search.fill('nsh-rsb-real-test-no-matching-file');
      await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
      await search.fill('');
      await id('rsb-resource-folder').or(id('rsb-resource-row')).first().waitFor();
    }

    phase = 'saving the original without a full read';
    await stage('save original');
    const before = await page.evaluate(() => ({ ...window.rsbReads }));
    await id('rsb-quick-save-as').click();
    await page.waitForFunction(size => window.rsbReads.downloads[0] === size, byteLengths[1]);
    assert.equal(await page.evaluate(() => window.rsbReads.calls), before.calls,
      'Save As must reuse the original File');

    const from = process.env.RSB_REAL_EDIT_ID;
    if (from) {
      phase = 'renaming a definition in the first archive';
      const to = `${from}_NSH_BENCHMARK_ONLY`;
      await stage('select definition');
      await tab(firstName).click();
      await ready();
      await id('rsb-resource-path').getByRole('button').first().click();
      await search.fill(from);
      await row(from).waitFor();
      await stage('edit definition');
      await rename(from, to);
      const operations = await page.evaluate(() => window.rsbWorkerOperations);
      assert.ok(operations.definition_apply >= 1 && operations.repack >= 1, JSON.stringify(operations));

      phase = 'saving and reopening the modified archive';
      await stage('save edited');
      await id('rsb-quick-save').click();
      await page.waitForFunction(() => window.rsbReads.downloads.length === 2);
      await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
      await ready();
      await row(to).waitFor();
    }

    const { reads, frames } = await page.evaluate(() => {
      window.rsbFrames.running = false;
      return { reads: window.rsbReads, frames: window.rsbFrames };
    });
    assert.equal(reads.rejected, 0);
    assert.ok(catalogWorkers() >= 2, 'Both resource catalogs must run in Workers');
    assert.ok(reads.bytes < byteLengths.reduce((a, b) => a + b) / 10, JSON.stringify(reads));
    assert.ok(frames.count > 1 && frames.longestGap < 1_000, `UI stalled: ${JSON.stringify(frames)}`);
    console.log(engine, `real RSBs + independent catalogs + bounded Save As${from ? ' + edit and reopen' : ''}: OK`, {
      sizes: byteLengths, largestRead: reads.max, totalRead: reads.bytes,
      longestFrameGapMs: Math.round(frames.longestGap),
      frameGapsByPhase: frames.gaps,
    });
  } catch (error) {
    const status = await id('rsb-workspace').innerText({ timeout: 3_000 }).catch(() => '');
    throw new Error(`Real RSB phase failed: ${phase}\n${status.slice(0, 1000)}`, { cause: error });
  }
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
      try {
        await task(page);
      } catch (error) {
        if (screenshots) {
          fs.mkdirSync(screenshots, { recursive: true });
          await page.screenshot({ path: path.join(screenshots, `rsb-${engine.name()}-${scope}-failure.png`) }).catch(() => {});
        }
        throw error;
      }
      assert.deepEqual(errors, []);
      await page.close();
    };
    if (scope === 'real') {
      await run(page => real(page, engine.name(), files, byteLengths));
      return;
    }
    if (scope === 'interaction') {
      await run(page => interactions(page, engine.name()));
      return;
    }
    if (scope === 'import') {
      await run(page => manifestImport(page, engine.name()));
      return;
    }
    if (scope === 'selection') {
      await run(page => physicalSelection(page, engine.name()));
      return;
    }
    if (scope === 'physical') {
      await run(page => physicalFiles(page, engine.name()));
      return;
    }
    if (scope === 'action-layout') {
      await run(page => archiveActions(page, engine.name()));
      return;
    }
    if (scope === 'editor-layout') {
      await run(page => resourceEditorLayout(page, engine.name()));
      return;
    }
    if (scope === 'navigation') {
      await run(page => fileNavigation(page, engine.name()));
      return;
    }
    if (scope === 'packets') {
      await run(page => packetOperations(page, engine.name()));
      return;
    }
    if (scope === 'contents') {
      await run(page => packetContents(page, engine.name()));
      return;
    }
    if (scope === 'menus-scroll') {
      await run(page => menusAndScroll(page, engine.name()));
      return;
    }
    if (scope === 'viewer') {
      await run(page => textureViewer(page, engine.name()));
      return;
    }
    if (scope === 'images') {
      await run(page => resourceImageWorker(page, engine.name()));
      return;
    }
    if (scope === 'zip-worker') {
      await run(page => resourceZipWorker(page, engine.name()));
      return;
    }
    if (scope === 'zip-split') {
      await run(page => resourceZipSplit(page, engine.name()));
      await run(page => resourceZipSplit(page, engine.name(), true));
      return;
    }
    if (scope !== 'large') {
      await run(page => archiveActions(page, engine.name()));
      await run(page => resourceEditorLayout(page, engine.name()));
      await run(page => small(page, engine.name()));
      await run(page => sortResources(page, engine.name()));
      await run(page => interactions(page, engine.name()));
      await run(page => manifestImport(page, engine.name()));
      await run(page => physicalFiles(page, engine.name()));
      await run(page => physicalSelection(page, engine.name()));
      await run(page => fileNavigation(page, engine.name()));
      await run(page => packetOperations(page, engine.name()));
      await run(page => packetContents(page, engine.name()));
      await run(page => menusAndScroll(page, engine.name()));
      await run(page => textureViewer(page, engine.name()));
      await run(page => resourceImageWorker(page, engine.name()));
      await run(page => resourceZipWorker(page, engine.name()));
    }
    if (scope !== 'small') await run(page => large(page, engine.name(), ...files, byteLengths));
  } finally {
    await browser.close();
  }
}

(async () => {
  assert.ok(['all', 'large', 'small', 'interaction', 'import', 'physical', 'selection', 'action-layout', 'editor-layout', 'navigation', 'packets', 'contents', 'menus-scroll', 'viewer', 'images', 'zip-worker', 'zip-split', 'real'].includes(scope), `Unknown RSB_TEST_SCOPE: ${scope}`);
  if (scope !== 'real') assert.ok(fs.existsSync(fixture), `Generate the RSB edit fixture first: ${fixture}`);
  const realFiles = [process.env.RSB_REAL_FIRST, process.env.RSB_REAL_SECOND];
  if (scope === 'real') {
    assert.ok(realFiles.every(file => file && fs.existsSync(file) && fs.statSync(file).isFile()),
      'Set RSB_REAL_FIRST and RSB_REAL_SECOND to two existing local archives');
    assert.notEqual(path.basename(realFiles[0]), path.basename(realFiles[1]), 'Samples must have distinct file names');
  }
  const temporary = scope === 'large' || scope === 'all'
    ? fs.mkdtempSync(path.join(os.tmpdir(), 'nsh-rsb-regression-')) : null;
  const files = temporary ? ['first.rsb', 'second.rsb'].map(file => path.join(temporary, file))
    : scope === 'real' ? realFiles : [];
  const rejected = temporary && path.join(temporary, 'invalid.rsb');
  const watchdog = setTimeout(() => {
    console.error('RSB browser regression timed out (possible UI freeze)');
    process.exit(1);
  }, scope === 'real' ? 430_000 : 210_000).unref();
  try {
    if (rejected) {
      const fd = fs.openSync(rejected, 'wx');
      try {
        // A sparse all-zero file exercises header rejection without copying a GB.
        fs.ftruncateSync(fd, 1_000_000_000);
      } finally {
        fs.closeSync(fd);
      }
    }
    const byteLengths = scope === 'real' ? files.map(file => fs.statSync(file).size)
      : files.map((file, i) => sparseArchive(file, [1_270_000_000, 1_000_000_000][i]));
    for (const engine of [chromium, webkit]) {
      if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) {
        // Match the per-engine CI deadline when running both browsers locally.
        watchdog.refresh();
        await check(engine, files, byteLengths);
      }
    }
  } finally {
    clearTimeout(watchdog);
    if (temporary) {
      for (const file of [...files, rejected]) if (fs.existsSync(file)) fs.unlinkSync(file);
      fs.rmdirSync(temporary);
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
