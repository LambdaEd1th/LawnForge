// Validate resource sheets against the packaged NSH/WGPU application.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { deflateSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'resource-probe.pam.json';
const secondFilename = 'another-probe.pam.json';
const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const size = [64, 32];
const tile = 6;
const samples = [[7, 7], [23, 7], [43, 7]];
const red = [232, 25, 20, 255];
const green = [20, 221, 33, 255];
const labels = {
  images: ['red_tile|Image_Red', 'green_tile|Image_Green', 'missing_tile|Image_Missing'],
  sprites: ['petal', 'leafWing', 'custom_glow'],
};
const matrix = (x = 0, y = 0) => [1, 0, 0, 1, x, y];
const sprite = (name, rate, resource, frames) => ({
  name, frame_rate: rate, work_area: [0, frames],
  frame: [{ append: [{ index: 0, resource }] }, ...Array.from({ length: frames - 1 }, () => ({}))],
});
const fixture = {
  version: 6,
  frame_rate: 30,
  position: [0, 0],
  size,
  image: labels.images.map(name => ({ name, size: [tile, tile], transform: matrix() })),
  sprite: [
    sprite(labels.sprites[0], 30, 0, 1),
    sprite(labels.sprites[1], 18, 1, 2),
    sprite(labels.sprites[2], 30, 0, 1),
  ],
  main_sprite: {
    name: 'main', frame_rate: 30, work_area: [0, 3],
    frame: [{
      append: [0, 1, 2].map(resource => ({ index: resource, resource, sprite: true })),
      change: [4, 20, 40].map((x, index) => ({ index, transform: matrix(x, 4) })),
    }, {}, {}],
  },
};

function pngChunk(kind, body = Buffer.alloc(0)) {
  const chunk = Buffer.alloc(body.length + 12);
  chunk.writeUInt32BE(body.length);
  chunk.write(kind, 4, 'ascii');
  body.copy(chunk, 8);
  let crc = 0xffffffff;
  for (const value of chunk.subarray(4, body.length + 8)) {
    crc ^= value;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
  }
  chunk.writeUInt32BE((crc ^ 0xffffffff) >>> 0, body.length + 8);
  return chunk;
}

function solidTile(rgba) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(tile);
  header.writeUInt32BE(tile, 4);
  header[8] = 8;
  header[9] = 6;
  const stride = 1 + tile * 4;
  const rows = Buffer.alloc(stride * tile);
  for (let y = 0; y < tile; y++) {
    for (let x = 0; x < tile; x++) rows.set(rgba, y * stride + 1 + x * 4);
  }
  return Buffer.concat([signature, pngChunk('IHDR', header), pngChunk('IDAT', deflateSync(rows)), pngChunk('IEND')]);
}

function zipEntries(bytes) {
  const result = new Map();
  let offset = 0;
  while (offset + 30 <= bytes.length && bytes.readUInt32LE(offset) === 0x04034b50) {
    assert.equal(bytes.readUInt16LE(offset + 8), 0, 'source PNG entries are stored');
    const size = bytes.readUInt32LE(offset + 18);
    const length = bytes.readUInt16LE(offset + 26);
    const extra = bytes.readUInt16LE(offset + 28);
    const name = bytes.toString('utf8', offset + 30, offset + 30 + length);
    const start = offset + 30 + length + extra;
    assert.ok(!result.has(name) && start + size <= bytes.length);
    result.set(name, bytes.subarray(start, start + size));
    offset = start + size;
  }
  return result;
}

async function imageData(page, png, points) {
  return page.evaluate(async ({ bytes, points }) => {
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(bytes)], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    context.drawImage(bitmap, 0, 0);
    bitmap.close();
    const selected = points.map(([x, y]) => [...context.getImageData(x, y, 1, 1).data]);
    const all = context.getImageData(0, 0, canvas.width, canvas.height).data;
    let red = 0, green = 0;
    for (let index = 0; index < all.length; index += 4) {
      const [r, g, b] = [all[index], all[index + 1], all[index + 2]];
      if (r > 170 && g < 70 && b < 70) red++;
      if (g > 160 && r < 80 && b < 85) green++;
    }
    return { size: [canvas.width, canvas.height], selected, red, green };
  }, { bytes: [...png], points });
}

async function checkStage(page, stage, expected) {
  // SwiftShader on a small Linux runner can take over 18 s just to read
  // back the composited frame. Do not extend UI actions or pixel retries.
  const software = process.platform === 'linux' && process.env.LIBGL_ALWAYS_SOFTWARE === '1';
  const deadline = Date.now() + 8_000;
  let counts;
  do {
    const png = await stage.screenshot(software ? { timeout: 60_000 } : {});
    counts = await imageData(page, png, []);
    if (expected.every((present, i) => {
      const count = i === 0 ? counts.red : counts.green;
      return present ? count > 25 : count === 0;
    })) return;
  } while (Date.now() < deadline);
  assert.fail(`stage texture visibility expected [${expected}], saw ${JSON.stringify(counts)}`);
}

function expectPixel(actual, expected) {
  if (!expected) {
    assert.equal(actual[3], 0, 'hidden resource must export as transparent');
  } else {
    assert.ok(actual.every((channel, i) => Math.abs(channel - expected[i]) <= 1),
      `expected pixel [${expected}], received [${actual}]`);
  }
}

async function exercise(page, engine) {
  const id = name => page.getByTestId(name);
  const tab = name => page.getByRole('tab', { name, exact: true });
  const input = name => id(name).and(page.getByRole('textbox')).or(id(name).getByRole('textbox'));
  const checkbox = name => id(name).and(page.getByRole('checkbox')).or(id(name).getByRole('checkbox'));
  const rows = kind => sheet(kind).locator(`[data-testid^="pam-${kind === 'images' ? 'image' : 'sprite'}-row-"]`);
  const dock = kind => id(`pam-${kind}-dock`);
  const sheet = kind => dock(kind).or(id(`pam-${kind}-sheet`));
  const trigger = kind => id(`pam-quick-${kind}`);
  const imagesFilter = input('pam-images-filter');
  const spritesFilter = input('pam-sprites-regex');
  const imageToggle = index => checkbox(`pam-image-visible-${index}`);
  const spriteToggle = index => checkbox(`pam-sprite-visible-${index}`);
  const stage = id('pam-stage');

  await page.goto(url);
  await id('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
  const load = async (name, documentBytes) => {
    await id('pam-workspace').evaluate((target, items) => {
      const dataTransfer = new DataTransfer();
      for (const [name, data] of items) dataTransfer.items.add(new File([new Uint8Array(data)], name));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer }));
    }, [[name, [...documentBytes]], ['red_tile.png', [...solidTile(red)]], ['green_tile.png', [...solidTile(green)]]]);
    await tab(name).waitFor();
    await id('pam-status').getByText(`${name}: 2/3 images, 3 sprites`, { exact: true }).waitFor();
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
  };
  const download = async (button, filename) => {
    const pending = page.waitForEvent('download');
    await button.click();
    const result = await pending;
    assert.equal(result.suggestedFilename(), filename);
    return readFile(await result.path());
  };
  const exportFrame = async expected => {
    await id('pam-render-menu').click();
    const png = await download(id('pam-render-png'), 'resource-probe_main.png');
    await id('pam-render-options').waitFor({ state: 'hidden' });
    const decoded = await imageData(page, png, samples);
    assert.deepEqual(decoded.size, size, 'resource visibility does not change export size');
    decoded.selected.forEach((pixel, index) => expectPixel(pixel, expected[index]));
  };
  const open = async kind => {
    await trigger(kind).click();
    await sheet(kind).waitFor();
    await sheet(kind === 'images' ? 'sprites' : 'images').waitFor({ state: 'hidden' });
    // The entrance spring briefly scales the sheet past its final width.
    // Wait for its resting transform before measuring or interacting with it.
    await page.waitForFunction(kind => {
      const panel = document.querySelector(`[data-testid="pam-${kind}-sheet"], [data-testid="pam-${kind}-dock"]`);
      if (!panel?.offsetWidth) return false;
      const { opacity, transform } = getComputedStyle(panel);
      return Number(opacity) === 1 && (transform === 'none' || new DOMMatrixReadOnly(transform).isIdentity);
    }, kind);
  };
  const keyboardStaysIn = async kind => {
    const inside = () => page.waitForFunction(id =>
      document.querySelector(`[data-testid="${id}"]`)?.contains(document.activeElement), `pam-${kind}-sheet`);
    await inside();
    // Both directions wrap without leaking focus to stage or workspace tabs.
    for (const key of ['Tab', 'Tab', 'Shift+Tab', 'Shift+Tab', 'Shift+Tab']) {
      await page.keyboard.press(key);
      await inside();
    }
  };
  const close = async (kind, escape = false) => {
    if (escape) await page.keyboard.press('Escape');
    else if (await dock(kind).isVisible()) await id(`pam-${kind}-close`).click();
    else {
      const backdrop = id(`pam-${kind}-close`);
      const { width } = await backdrop.boundingBox();
      // Use the exposed top corner opposite the sheet, also accessible
      // above a tall compact sheet. The old UI has no in-header X.
      await backdrop.click({ position: { x: kind === 'images' ? width - 6 : 6, y: 6 } });
    }
    await sheet(kind).waitFor({ state: 'hidden' });
    await page.waitForFunction(id => {
      const target = document.querySelector(`[data-testid="${id}"]`);
      return target === document.activeElement || target?.contains(document.activeElement);
    }, `pam-quick-${kind}`);
  };
  const resourceGeometry = async (kind, compact) => {
    const panel = sheet(kind);
    const [frame, track, a, b, lastAction] = await Promise.all([
      panel, id(`pam-${kind}-list`), rows(kind).nth(0), rows(kind).nth(1),
      id(kind === 'images' ? 'pam-images-select-none' : 'pam-sprites-default'),
    ].map(node => node.boundingBox()));
    const near = (actual, expected, label) => assert.ok(Math.abs(actual - expected) < 0.1,
      `${label}: expected ${expected}px, got ${actual}px`);
    near(a.height, 48, 'resource row');
    near(b.y - a.y, 48, 'virtual slot pitch');
    near(track.width - a.width, 3, 'right inset before the scrollbar');
    near(lastAction.height, 30, 'bulk action');
    const docked = await dock(kind).isVisible();
    if (docked) {
      const close = await id(`pam-${kind}-close`).boundingBox();
      near(close.x - lastAction.x - lastAction.width, 6, 'close follows the bulk actions');
      near(frame.x + frame.width - close.x - close.width, 12, 'close stays inside the panel');
      assert.equal(await id('pam-resource-backdrop').count(), 0, 'the stage stays interactive');
    } else {
      assert.ok(Math.abs(frame.x + frame.width - 18 - lastAction.x - lastAction.width) <= 1,
        'bulk actions anchor at the trailing edge');
    }
    if (compact || docked) near(lastAction.width, 36, 'compact icon button');
    const surface = await panel.evaluate(node => getComputedStyle(node).backgroundColor);
    assert.ok(['rgb(255, 255, 255)', 'rgb(26, 27, 29)'].includes(surface), `opaque resource sheet: ${surface}`);
    const gap = await panel.evaluate((node, kind) => {
      const rect = key => node.querySelector(`[data-testid="pam-${kind}-${key}"]`).getBoundingClientRect();
      const [first, last] = kind === 'images' ? ['select-all', 'select-none'] : ['none', 'default'];
      return rect(last).left - rect(first).right;
    }, kind);
    near(gap, 2, 'connected selection actions');
    assert.equal(await panel.getByTestId(`pam-${kind}-close`).count(), Number(docked));
  };
  const checkVisible = async (toggle, checked) => {
    await toggle.and(page.locator(`[aria-checked="${checked}"]`)).waitFor();
  };
  const invalid = async (field, kind, count) => {
    await field.fill('[');
    await rows(kind).nth(count - 1).waitFor();
    assert.equal(await rows(kind).count(), count, 'invalid regex falls back to the full list');
    assert.equal(await field.getAttribute('aria-invalid'), 'true', 'invalid regex is exposed to assistive tech');
    await sheet(kind).getByRole('alert', { name: /Invalid regular expression/ }).waitFor();
    assert.ok(await field.evaluate(input => input === document.activeElement),
      'showing the error keeps the editor ready for the next character');
  };
  const snapshot = async suffix => {
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, `pam-resources-${engine}-${suffix}.png`) });
      const pane = suffix.startsWith('images') ? 'images' : 'sprites';
      console.log(JSON.stringify({ engine, screen: suffix, sheet: await sheet(pane).boundingBox(),
        stage: await stage.boundingBox() }));
    }
  };

  await id('pam-new').waitFor();
  for (const kind of ['images', 'sprites']) {
    assert.equal(await trigger(kind).count(), 0, 'resource actions appear with a document');
  }
  await id('pam-new').click();
  await page.setViewportSize({ width: 1040, height: 960 });
  await id('pam-choose-clip').waitFor();
  for (const kind of ['images', 'sprites']) {
    await open(kind);
    assert.equal(await rows(kind).count(), kind === 'images' ? 0 : 1, 'new PAM contains only its main sprite');
    await keyboardStaysIn(kind);
    await close(kind, true);
  }
  await id('pam-file-menu').click();
  await id('pam-clear-tabs').click();
  await id('pam-close-discard').click();
  await id('pam-start-open').waitFor();
  await page.setViewportSize({ width: 1440, height: 960 });
  const doc = Buffer.from(JSON.stringify(fixture));
  await load(filename, doc);
  await checkStage(page, stage, [true, true]);
  const original = await download(id('pam-save'), 'resource-probe.pam');
  const renderer = stage.locator('canvas[data-renderer="pam-wgpu"]');
  const originalCanvas = await renderer.elementHandle();
  const nav = id('lawnforge-nav-toggle');
  if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
  await id('lawnforge-nav-home').click();
  await id('pam-workspace').waitFor({ state: 'hidden' });
  await id('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
  await id('pam-gpu-ready').waitFor();
  assert.ok(await renderer.evaluate((node, previous) => node === previous, originalCanvas),
    'reopening the workspace reuses the parked renderer canvas');
  await originalCanvas.dispose();
  await checkStage(page, stage, [true, true]);

  // Image names are shown normalized, but the filter matches the raw wire name.
  if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
  await id('pam-scenes').waitFor();
  const stageStart = await stage.boundingBox();
  await open('images');
  await dock('images').waitFor();
  assert.equal(await id('pam-scenes').count(), 0, 'images replace the clip list');
  assert.deepEqual(await stage.boundingBox(), stageStart);
  await id('pam-stage-zoom-in').click({ trial: true });
  await resourceGeometry('images', false);
  assert.ok((await sheet('images').boundingBox()).x < 1440 / 2);
  await id('pam-image-row-0').getByText('red_tile', { exact: true }).waitFor();
  await id('pam-image-row-0').getByText(/6\s*[x×]\s*6/).waitFor();
  const redThumbnail = id('pam-image-thumbnail-0');
  await redThumbnail.waitFor();
  await checkStage(page, redThumbnail, [true, false]);
  assert.equal(await id('pam-image-thumbnail-2').count(), 0, 'a missing texture does not have a loaded image');
  await snapshot('images-wide');
  const imageQuery = '  ^RED_TILE\\|image_red$  ';
  await imagesFilter.fill(imageQuery);
  await id('pam-image-row-1').waitFor({ state: 'hidden' });
  assert.equal(await rows('images').count(), 1);
  await close('images');
  await checkStage(page, stage, [true, true]); // A regex hides rows, not textures.
  await open('images');
  await id('pam-images-select-none').click();
  await checkVisible(imageToggle(0), false);
  await invalid(imagesFilter, 'images', 3);
  for (const index of [0, 1, 2]) await checkVisible(imageToggle(index), false);
  await id('pam-images-select-all').click();
  for (const index of [0, 1, 2]) await checkVisible(imageToggle(index), true);
  await imagesFilter.fill(imageQuery);
  await id('pam-image-row-1').waitFor({ state: 'hidden' });
  await sheet('images').getByRole('alert').waitFor({ state: 'hidden' });
  await imageToggle(0).click();
  await checkVisible(imageToggle(0), false);
  await close('images', true);
  await checkStage(page, stage, [false, true]);
  await exportFrame([null, green, null]);

  // Changing docs/closing the sheet retains view settings only in their tab.
  await load(secondFilename, doc);
  await open('images');
  assert.equal(await imagesFilter.inputValue(), '');
  await checkVisible(imageToggle(0), true);
  await close('images');
  await tab(filename).click();
  await open('images');
  assert.equal(await imagesFilter.inputValue(), imageQuery);
  await checkVisible(imageToggle(0), false);
  await id('pam-images-select-all').click();
  await close('images');
  await checkStage(page, stage, [true, true]);

  // Sprite visibility is independent of the image filter; default restores
  // the custom layer's original hidden state, not simply Select all.
  await open('sprites');
  const wideSprite = await sheet('sprites').boundingBox();
  await resourceGeometry('sprites', false);
  assert.ok(wideSprite.x + wideSprite.width < stageStart.x, 'sprites use the left panel');
  assert.deepEqual(await stage.boundingBox(), stageStart);
  await id('pam-sprite-row-main').getByText('MainSprite', { exact: true }).waitFor();
  await id('pam-sprite-row-1').getByText('2f', { exact: true }).waitFor();
  assert.equal(await id('pam-sprite-row-main').getByRole('checkbox').count(), 0);
  await checkStage(page, id('pam-sprite-thumb-0'), [true, false]);
  await checkVisible(spriteToggle(2), false);
  await snapshot('sprites-wide');
  const spriteQuery = '  ^leafWING$  ';
  await spritesFilter.fill(spriteQuery);
  await id('pam-sprite-row-main').waitFor({ state: 'hidden' });
  assert.equal(await rows('sprites').count(), 1);
  await id('pam-sprites-none').click();
  await invalid(spritesFilter, 'sprites', 4);
  for (const index of [0, 1, 2]) await checkVisible(spriteToggle(index), false);
  await id('pam-sprites-all').click();
  for (const index of [0, 1, 2]) await checkVisible(spriteToggle(index), true);
  await close('sprites');
  await checkStage(page, stage, [true, true]);
  await exportFrame([red, green, red]);

  await open('sprites');
  await id('pam-sprites-default').click();
  await checkVisible(spriteToggle(0), true);
  await checkVisible(spriteToggle(1), true);
  await checkVisible(spriteToggle(2), false);
  await spritesFilter.fill(spriteQuery);
  await sheet('sprites').getByRole('alert').waitFor({ state: 'hidden' });
  await spriteToggle(1).click();
  await checkVisible(spriteToggle(1), false);
  await close('sprites', true);
  await checkStage(page, stage, [true, false]);
  await exportFrame([red, null, null]);

  // Activating a Sprite updates the timeline and FPS without dismissing the sheet.
  await open('sprites');
  assert.equal(await spritesFilter.inputValue(), spriteQuery);
  await id('pam-sprite-activate-1').click();
  await id('pam-sprite-activate-1').and(page.locator('[aria-current="true"]')).waitFor();
  await id('pam-frame-number').getByText('1/2', { exact: true }).waitFor();
  assert.ok(await sheet('sprites').isVisible());
  await close('sprites');
  await id('pam-playback-settings').click();
  assert.equal(await input('pam-playback-fps').inputValue(), '18');
  await id('pam-playback-settings').click();
  await id('pam-playback-options').waitFor({ state: 'hidden' });
  await open('sprites');
  await spritesFilter.fill('  ^mainsprite$  ');
  await id('pam-sprite-row-main').waitFor();
  await id('pam-sprite-activate-main').click();
  await id('pam-frame-number').getByText('1/3', { exact: true }).waitFor();
  await close('sprites');
  await tab(secondFilename).click();
  await open('sprites');
  assert.equal(await spritesFilter.inputValue(), '');
  await checkVisible(spriteToggle(1), true);
  await close('sprites');
  await tab(filename).click();
  await open('sprites');
  assert.equal(await spritesFilter.inputValue(), '  ^mainsprite$  ');
  await spritesFilter.fill('');
  await checkVisible(spriteToggle(1), false);
  await close('sprites');

  // Both asset and native document exports ignore workspace visibility.
  await open('images');
  await id('pam-images-select-none').click();
  await close('images');
  await checkStage(page, stage, [false, false]);
  const zip = zipEntries(await download(id('pam-sprites-export'), 'resource-probe_sprites.zip'));
  assert.deepEqual([...zip.keys()].sort(), ['_missing-images.txt', 'green_tile.png', 'red_tile.png']);
  assert.match(zip.get('_missing-images.txt').toString(), /missing_tile\|Image_Missing/);
  for (const [name, color] of [['red_tile.png', red], ['green_tile.png', green]]) {
    const image = await imageData(page, zip.get(name), [[0, 0], [tile - 1, tile - 1]]);
    assert.deepEqual(image.size, [tile, tile]);
    image.selected.forEach(pixel => expectPixel(pixel, color));
  }
  assert.ok(await id('pam-workspace').getByText('Saved', { exact: true }).isVisible());
  assert.deepEqual(await download(id('pam-save'), 'resource-probe.pam'), original);

  await page.setViewportSize({ width: 390, height: 844 });
  await id('pam-choose-clip').waitFor();
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const before = await stage.boundingBox();
  await open('images');
  const compact = await sheet('images').boundingBox();
  assert.ok(compact && compact.width <= 390 && compact.x >= 0 && compact.x + compact.width <= 391);
  assert.deepEqual(await stage.boundingBox(), before, 'resource modal overlays the WGPU stage on compact layout');
  assert.equal(await imagesFilter.inputValue(), imageQuery);
  await checkVisible(imageToggle(0), false);
  await imagesFilter.fill('');
  await id('pam-image-row-2').waitFor();
  await resourceGeometry('images', true);
  await page.waitForFunction(() => Math.round(document.querySelector('[data-testid="pam-images-sheet"]')
    ?.getBoundingClientRect().height) === 285, null);
  assert.ok((await sheet('images').boundingBox()).height > compact.height,
    'compact sheet grows to the short unfiltered list rather than taking a fixed height');
  await snapshot('images-compact');
  await imagesFilter.focus();
  await close('images', true);
  await open('sprites');
  assert.deepEqual(await stage.boundingBox(), before);
  await keyboardStaysIn('sprites');
  await snapshot('sprites-compact');
  await close('sprites');
}

async function check(engine, launchOptions) {
  const browser = await engine.launch(launchOptions);
  const errors = [];
  try {
    const page = await browser.newPage({
      acceptDownloads: true, locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(18_000);
    page.on('pageerror', error => errors.push(error.message));
    try {
      await exercise(page, engine.name());
    } catch (error) {
      if (errors.length) error.message += `\nUncaught browser errors: ${errors.join('\n')}`;
      if (screenshots) {
        await mkdir(screenshots, { recursive: true });
        await page.screenshot({ path: join(screenshots, `pam-resources-${engine.name()}-failure.png`) }).catch(() => {});
      }
      throw error;
    }
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: PAM resource regex/defaults, retained tab visibility, WGPU and rendered export filters, unmodified PAM/Sprites ZIP, compact sheets/focus passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const selected = process.env.NSH_TEST_ENGINE;
  if (!selected || selected === 'chromium') {
    await check(chromium, chromiumGpuOptions());
  }
  if (!selected || selected === 'webkit') await check(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
