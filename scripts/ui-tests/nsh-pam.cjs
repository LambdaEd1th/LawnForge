// Run against nsh package --target web served at UI_TEST_URL.
const assert = require('node:assert/strict');
const { mkdir, readdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const sample = join(__dirname, '..', '..', 'crates', 'formats', 'pam-codec', 'sample', 'sunflower');
const original = join(sample, 'SUNFLOWER.PAM');
const privateSaveError = '/test-only/private/pam/save-error';
const privateSpritesError = '/test-only/private/pam/sprites-error';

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
    const speed = page.getByRole('combobox', { name: '速度', exact: true });
    const playbackFps = id('pam-playback-fps').getByRole('textbox');
    const option = name => page.getByRole('option', { name, exact: true });
    await id('pam-playback-settings').click();
    await speed.click();
    await option('2x').click();
    assert.equal(await playbackFps.inputValue(), '60');
    await speed.focus();
    await page.keyboard.press('ArrowDown');
    await option('1x').waitFor();
    await page.keyboard.press('Escape');
    await option('1x').waitFor({ state: 'hidden' });
    assert.equal(await playbackFps.inputValue(), '60', 'Escape does not change the bound FPS');
    await speed.click();
    await option('1x').click();
    assert.equal(await playbackFps.inputValue(), '30');
    const reverse = page.getByRole('switch', { name: '反向', exact: true });
    assert.equal(await reverse.getAttribute('aria-checked'), 'false');
    await reverse.focus();
    await page.keyboard.press('Space');
    await reverse.and(page.locator('[aria-checked=true]')).waitFor();
    await reverse.click();
    await reverse.and(page.locator('[aria-checked=false]')).waitFor();
    await id('pam-playback-settings').click();
    await id('pam-playback-options').waitFor({ state: 'hidden' });
    const first = await stage.screenshot();
    assert.ok(await sunflowerPixels(page, first) > 100, 'WGPU presented sunflower pixels');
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
    async function failedDownload(control, message) {
      await page.evaluate(error => {
        const create = URL.createObjectURL;
        URL.createObjectURL = () => {
          URL.createObjectURL = create;
          throw error;
        };
      }, message);
      await control.click();
      await id('pam-status').getByText(message, { exact: true }).waitFor();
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
    await failedDownload(zipButton, privateSpritesError);
    await failedDownload(saveButton, privateSaveError);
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

    // A compact fixture has known ranges and special layers, independent of
    // the corpus document. The same Selects must work inside the mobile drawer.
    await stage.evaluate(target => {
      const sprite = (name, frame, frame_rate = 30) => ({ name, frame, frame_rate });
      const model = {
        version: 6, frame_rate: 30, position: [0, 0], size: [100, 100], image: [],
        sprite: [
          sprite('aux', [{ label: 'child' }, { stop: true }, {}], 20),
          ...['custom_leaf', 'custom_root', 'butter', 'ink', 'ground_swatch'].map(name => sprite(name, [{}])),
        ],
        main_sprite: sprite('main', [{}, { label: 'second' }, { stop: true }, {}]),
      };
      const transfer = new DataTransfer();
      transfer.items.add(new File([JSON.stringify(model)], 'selectors.pam.json'));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    });
    await page.getByRole('tab', { name: 'selectors.pam.json', exact: true }).waitFor();
    await frame.getByText('1/4', { exact: true }).waitFor();
    await handle.click();
    // Unlike the desktop dock the compact drawer is portaled into an NSH modal.
    const compactDrawer = id('tool-drawer-panel').and(page.locator(':visible'));
    await compactDrawer.waitFor();
    if (screenshots) {
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-drawer-390.png`) });
    }
    const combo = name => compactDrawer.getByRole('combobox', { name, exact: true });
    await combo('Sprite').click();
    await option('aux').waitFor();
    if (screenshots) {
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-select-390.png`) });
    }
    await page.keyboard.press('Escape');
    await option('aux').waitFor({ state: 'hidden' });
    await compactDrawer.waitFor();
    async function choose(name, title) {
      const select = combo(name);
      await select.click();
      await option(title).click();
      await select.getByText(title, { exact: true }).waitFor();
    }
    await choose('标签', 'second');
    assert.equal(await frame.innerText(), '2/4');
    await choose('标签', '全部帧');
    assert.equal(await frame.innerText(), '1/4');
    await choose('Sprite', 'aux');
    await choose('标签', 'child');
    await choose('植物层', 'custom_leaf');
    await choose('植物层', 'custom_root');
    await choose('植物层', '无');
    await choose('僵尸状态', 'butter');
    await choose('僵尸状态', 'ink');
    await choose('僵尸状态', '无');
    const swatch = compactDrawer.getByRole('switch', { name: '地面色板', exact: true });
    assert.equal(await swatch.getAttribute('aria-checked'), 'true');
    await swatch.click();
    await swatch.and(page.locator('[aria-checked=false]')).waitFor();
    await compactDrawer.getByTestId('tool-drawer-close').click();
    await frame.getByText('1/3', { exact: true }).waitFor();
    await id('pam-playback-settings').click();
    assert.equal(await playbackFps.inputValue(), '20', 'sprite selection sets its playback FPS');
    await id('pam-playback-settings').click();
    await id('pam-playback-options').waitFor({ state: 'hidden' });
    await button('下一帧').click();
    await frame.getByText('2/3', { exact: true }).waitFor();
    await button('下一帧').click();
    await frame.getByText('1/3', { exact: true }).waitFor();
    const end = page.getByRole('textbox', { name: '结束帧', exact: true });
    await end.fill('0');
    await end.press('Enter');
    await handle.click();
    await combo('标签').getByText('自定', { exact: true }).waitFor();
    await choose('标签', '全部帧');
    await compactDrawer.getByTestId('tool-drawer-close').click();
    assert.equal(await end.inputValue(), '2', 'All frames resets a manually edited range');

    await page.setViewportSize({ width: 1440, height: 960 });
    const logs = (await copyConverterLogs(page)).split('\n')
      .filter(line => /\[PAM\] \[(INFO|ERROR)\] \[STATUS\]/.test(line));
    assert.deepEqual(logs.map(line => line.slice(line.indexOf('[PAM]'))), [
      '[PAM] [INFO] [STATUS] Open PAM: succeeded',
      '[PAM] [INFO] [STATUS] Save PAM: succeeded',
      '[PAM] [INFO] [STATUS] Export sprites: succeeded',
      '[PAM] [INFO] [STATUS] Save PAM: succeeded',
      '[PAM] [ERROR] [STATUS] Export sprites: failed',
      '[PAM] [ERROR] [STATUS] Save PAM: failed',
      '[PAM] [INFO] [STATUS] Open PAM: succeeded',
      '[PAM] [INFO] [STATUS] Open PAM: succeeded',
    ]);
    for (const privateData of [privateSaveError, privateSpritesError, 'SUNFLOWER', 'roundtrip.pam', 'custom_leaf']) {
      assert.ok(logs.every(line => !line.includes(privateData)), 'PAM logs exclude paths, asset data and raw errors');
    }
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: PAM WGPU, playback, zoom, NSH animation Selects, byte-exact save, PNG ZIP and compact navigation passed`);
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
