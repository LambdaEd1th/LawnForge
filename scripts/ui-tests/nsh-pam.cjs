// Run against nsh package --target web served at UI_TEST_URL.
const assert = require('node:assert/strict');
const { mkdir, readdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const sample = join(__dirname, '..', '..', 'crates', 'formats', 'pam-codec', 'sample', 'sunflower');
const original = join(sample, 'SUNFLOWER.PAM');

function entries(zip) {
  const result = new Map();
  let offset = 0;
  while (offset + 30 <= zip.length && zip.readUInt32LE(offset) === 0x04034b50) {
    assert.equal(zip.readUInt16LE(offset + 8), 0, 'source PNGs are stored');
    const size = zip.readUInt32LE(offset + 18);
    const nameLength = zip.readUInt16LE(offset + 26);
    const extraLength = zip.readUInt16LE(offset + 28);
    const name = zip.subarray(offset + 30, offset + 30 + nameLength).toString();
    const start = offset + 30 + nameLength + extraLength;
    assert.ok(!result.has(name));
    result.set(name, zip.subarray(start, start + size));
    offset = start + size;
  }
  return result;
}

async function sunflowerPixels(page, png) {
  return page.evaluate(async data => {
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(data)], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d');
    context.drawImage(bitmap, 0, 0);
    const pixels = context.getImageData(0, 0, bitmap.width, bitmap.height).data;
    let yellow = 0;
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i] > 170 && pixels[i + 1] > 125 && pixels[i + 2] < 85) yellow++;
    }
    return yellow;
  }, [...png]);
}

async function check(engine, options) {
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      locale: 'zh-CN',
      colorScheme: 'dark',
      viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(30_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const button = name => page.getByRole('button', { name, exact: true });
    const id = name => page.getByTestId(name);
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await id('pam-load-folder').waitFor();
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-empty-dark.png`) });
    }

    // Load the corpus through the actual browser folder picker.
    const choosing = page.waitForEvent('filechooser');
    await id('pam-load-folder').click();
    await (await choosing).setFiles(sample);
    const tab = page.getByRole('tab', { name: 'SUNFLOWER.PAM', exact: true });
    await tab.waitFor();
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
    const stage = id('pam-stage');
    const properties = id('pam-properties-panel');
    const propertiesToggle = id('pam-properties-toggle');
    const canvas = stage.locator('canvas[data-renderer="pam-wgpu"]');
    assert.equal(await canvas.count(), 1);
    await properties.waitFor();
    assert.equal(await propertiesToggle.count(), 0, 'desktop Properties is docked without a toggle');
    const [stageRect, panelRect] = await Promise.all([stage.boundingBox(), properties.boundingBox()]);
    assert.ok(stageRect && panelRect);
    assert.equal(Math.round(panelRect.width), 292);
    assert.ok(Math.abs(panelRect.x - stageRect.x - stageRect.width - 11) <= 1,
      'desktop Properties leaves the original gap beside the WGPU stage');
    const documentFps = properties.getByTestId('pam-document-fps').getByRole('textbox');
    assert.equal(await documentFps.inputValue(), '30');
    await documentFps.fill('27');
    await documentFps.press('Enter');
    await id('pam-workspace').getByText('390 × 390 · 27 FPS', { exact: true }).waitFor();
    await button('撤销').click();
    await id('pam-workspace').getByText('390 × 390 · 30 FPS', { exact: true }).waitFor();
    const frame = id('pam-frame-number');
    const initial = await frame.innerText();
    const total = Number(initial.split('/')[1]);
    assert.ok(total > 2, initial);
    const first = await stage.screenshot();
    assert.ok(await sunflowerPixels(page, first) > 100, 'WGPU presented sunflower pixels');
    const reverse = page.getByRole('switch', { name: '反向', exact: true });
    assert.equal(await reverse.getAttribute('aria-checked'), 'false');
    await reverse.focus();
    await page.keyboard.press('Space');
    await reverse.and(page.locator('[aria-checked=true]')).waitFor();
    await reverse.click();
    await reverse.and(page.locator('[aria-checked=false]')).waitFor();
    await button('下一帧').click();
    await frame.getByText(`2/${total}`, { exact: true }).waitFor();
    assert.notDeepEqual(await stage.screenshot(), first, 'rendered frame changed');
    assert.equal(await canvas.count(), 1, 'playback keeps a single stage canvas');
    const scrub = page.getByRole('slider', { name: '时间轴' });
    await scrub.waitFor();
    assert.ok((await scrub.boundingBox()).width >= 10, 'the scrubber has a visible thumb');
    await scrub.press('ArrowRight');
    await frame.getByText(`3/${total}`, { exact: true }).waitFor();
    await id('pam-play').click();
    await page.waitForFunction(total => {
      const current = document.querySelector('[data-testid="pam-frame-number"]').textContent;
      return current !== `3/${total}`;
    }, total);
    await id('pam-play').click();

    const handle = id('pam-workspace').getByTestId('tool-drawer-handle');
    const drawer = id('pam-workspace').getByTestId('tool-drawer-panel');
    await handle.click();
    await drawer.waitFor();
    await button('放大').click();
    await id('pam-zoom-percentage').getByText('125%', { exact: true }).waitFor();
    await button('重置视图').click();
    await id('pam-zoom-percentage').getByText('100%', { exact: true }).waitFor();
    await handle.click();
    await drawer.waitFor({ state: 'detached' });

    const zipButton = id('pam-sprites-export');
    const saveButton = id('pam-save');
    async function download(control, filename) {
      const pending = page.waitForEvent('download');
      await control.click();
      const download = await pending;
      assert.equal(download.suggestedFilename(), filename);
      return readFile(await download.path());
    }
    const zipBox = await zipButton.boundingBox();
    const saveBox = await saveButton.boundingBox();
    assert.ok(zipBox.x + zipBox.width <= saveBox.x && Math.abs(zipBox.y - saveBox.y) < 1);
    const raw = await readFile(original);
    assert.deepEqual(await download(saveButton, 'SUNFLOWER.pam'), raw, 'byte-exact untouched save');

    await id('pam-insert-frame').click();
    await page.waitForFunction(total =>
      document.querySelector('[data-testid="pam-frame-number"]').textContent.endsWith(`/${total + 1}`), total);
    await button('撤销').click();
    assert.equal(Number((await frame.innerText()).split('/')[1]), total);
    await button('重做').click();
    assert.equal(Number((await frame.innerText()).split('/')[1]), total + 1);
    await button('关闭标签页 SUNFLOWER.PAM').click();
    await button('丢弃并关闭').waitFor();
    await button('取消').click();
    await tab.waitFor();
    const archive = entries(await download(zipButton, 'SUNFLOWER_sprites.zip'));
    const samplePngs = (await readdir(sample)).filter(name => name.endsWith('.png'));
    const exportedPngs = [...archive].filter(([name]) => name.endsWith('.png'));
    assert.ok(exportedPngs.length > 20);
    for (const [name, bytes] of exportedPngs) {
      // PAM can name the image "short_name|resource_id" and ship the
      // associated PNG under the resource ID. ZIP keeps the short name.
      const source = samplePngs.find(file => file === name) ??
        samplePngs.find(file => file.toLowerCase().endsWith(`_${name.toLowerCase()}`));
      assert.ok(source, name);
      const png = await readFile(join(sample, source));
      assert.deepEqual(bytes.subarray(0, 8), png.subarray(0, 8), name);
      assert.deepEqual(bytes.subarray(16, 24), png.subarray(16, 24), `${name} dimensions`);
    }
    const changed = await download(saveButton, 'SUNFLOWER.pam');
    assert.notDeepEqual(changed, raw, 'edited document was encoded');
    if (screenshots) {
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-loaded-dark.png`) });
    }

    // The saved output can be loaded again and the active document is not lost
    // when leaving the tool or changing the viewport.
    await stage.evaluate((target, bytes) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(bytes)], 'roundtrip.pam'));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, [...changed]);
    const reopened = page.getByRole('tab', { name: 'roundtrip.pam', exact: true });
    await reopened.waitFor().catch(async error => {
      const status = await id('pam-status').innerText().catch(() => '');
      throw new Error(`Saved PAM failed to reopen by drop: ${status}`, { cause: error });
    });
    assert.equal(Number((await frame.innerText()).split('/')[1]), total + 1);
    await button("Ed1th's PvZ Toolkit").click();
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')
      ?.getBoundingClientRect().width === 280);
    const toggle = id('toolkit-nav-toggle');
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    await toggle.click();
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await reopened.waitFor();
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
    assert.ok(!await properties.isVisible(), 'compact Properties starts closed');
    const compactStage = await stage.boundingBox();
    await propertiesToggle.click();
    await properties.waitFor();
    assert.equal(await propertiesToggle.getAttribute('aria-pressed'), 'true');
    assert.equal(Math.round((await properties.boundingBox()).width), 300);
    assert.deepEqual(await stage.boundingBox(), compactStage, 'compact Properties overlays the stage without resizing it');
    await id('pam-close-properties').click();
    await properties.waitFor({ state: 'hidden' });
    assert.ok(await zipButton.isVisible());
    assert.ok(await saveButton.isVisible());
    if (screenshots) {
      await tab.click();
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-dark-390.png`) });
    }
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: PAM WGPU, playback, zoom, frame history, byte-exact save, PNG ZIP and compact navigation passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const selected = process.env.NSH_TEST_ENGINE;
  if (!selected || selected === 'chromium') {
    await check(chromium, {
      ...(process.env.PLAYWRIGHT_CHROMIUM_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
      args: ['--enable-unsafe-webgpu',
        ...(process.platform === 'linux' && process.env.LIBGL_ALWAYS_SOFTWARE === '1'
          ? ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] : []),
      ],
    });
  }
  if (!selected || selected === 'webkit') await check(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
