const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { atlasFixture, screenshots } = require('./fixtures.cjs');
const { png, readPng, readPngBytes } = require('./images.cjs');
const { checkPreviewLayout, controls, dropArchive, setup } = require('./workspace.cjs');
const { storedZipEntries } = require('./zip.cjs');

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
  // Control-click opens the file context menu on macOS.
  await row('BUD').click({ modifiers: ['ControlOrMeta'] });
  await button('导出所选 (2)').waitFor();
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

module.exports = { resourceImageWorker };
