const assert = require('node:assert/strict');
const { url } = require('./fixtures.cjs');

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
    const operations = window.rsbWorkerOperations = { definition_apply: 0, repack: 0, external_manifest: 0, check_manifest: 0, save_plan: 0, encode: 0 };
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

async function pauseNextPacket(page, operation) {
  await page.evaluate(operation => {
    const post = Worker.prototype.postMessage;
    const gate = window.rsbExportGate = { resume: null };
    Worker.prototype.postMessage = function(message, ...transfer) {
      if (message?.request?.kind === operation && !gate.resume) {
        gate.resume = () => {
          Worker.prototype.postMessage = post;
          post.call(this, message, ...transfer);
        };
        return;
      }
      return post.call(this, message, ...transfer);
    };
  }, operation);
  return {
    wait: () => page.waitForFunction(() => !!window.rsbExportGate?.resume),
    resume: () => page.evaluate(() => window.rsbExportGate.resume()),
  };
}

// The shell publishes both viewport axes after ResizeObserver. A new dialog
// can have the correct dimensions but lose focus, selection and scroll state.
async function resizeDialog(page, id, width, height, maxWidth) {
  const panel = await page.getByTestId(id).elementHandle();
  await page.setViewportSize({ width, height });
  const panelWidth = Math.min(maxWidth, width - 24);
  await page.waitForFunction(({ id, panelWidth, width, height }) => {
    if (innerWidth !== width || innerHeight !== height) return false;
    return document.querySelector('[data-testid="' + id + '"]')?.getBoundingClientRect().width === panelWidth;
  }, { id, panelWidth, width, height });
  const retained = await panel.evaluate(async node => {
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    return node.isConnected && document.querySelectorAll('[data-testid="' + node.dataset.testid + '"]').length === 1;
  });
  await panel.dispose();
  assert.ok(retained, id + ' must stay mounted on resize');
  return panelWidth;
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
    const actions = cold ? ['close'] : ['close', 'export', 'fit', 'actual', 'in', 'out'];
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

module.exports = {
  checkPreviewLayout,
  compactFileSearch,
  controls,
  dropArchive,
  pauseNextPacket,
  resizeDialog,
  setup,
};
