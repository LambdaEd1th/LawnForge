const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { screenshots, widePtxFixture } = require('./fixtures.cjs');
const { readPng } = require('./images.cjs');
const { checkPreviewLayout, controls, setup } = require('./workspace.cjs');

async function textureViewer(page, engine) {
  await page.addInitScript(() => {
    const send = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...transfer) {
      if (message?.request?.kind === 'preview' && message.request.payload?.spec?.max_dimension === 512
          && window.rsbHoldThumbnail) {
        window.rsbResumeThumbnail = () => {
          window.rsbHoldThumbnail = false;
          window.rsbResumeThumbnail = null;
          send.call(this, message, ...transfer);
        };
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
  await page.evaluate(() => { window.rsbHoldThumbnail = true; });
  await page.getByRole('row', { name: /^wide\.ptx$/i }).click();
  await page.waitForFunction(() => !!window.rsbResumeThumbnail);
  const apple = id('rsb-file-channel-order').getByRole('button', { name: 'Apple', exact: true });
  await apple.scrollIntoViewIfNeeded();
  const before = await apple.boundingBox();
  await page.evaluate(() => window.rsbResumeThumbnail());
  await decodePixels(thumb, 512);
  const after = await apple.boundingBox();
  near(after.x, before.x);
  near(after.y, before.y);
  assert.ok(await apple.evaluate((node, box) =>
    node.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)), before),
    'loading the thumbnail leaves the channel selector under the pointer');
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
  assert.equal(await copy.count(), 0, 'the header omits copy even while decoding');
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
  assert.equal(await copy.count(), 0, 'image copy is available only from the context menu');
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
  await id('archive-error-hex').click();
  await id('archive-hex-preview').waitFor();
  await id('rton-hex-byte').first().waitFor();
  const raw = await download(id('rsb-preview-export'), 'wide.ptx');
  assert.equal(fs.readFileSync(await raw.path()).length, 1024 * 4 * 4);
  await id('rsb-preview-close').click();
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

module.exports = { textureViewer };
