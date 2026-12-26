// Exercise the packaged browser export Worker and real downloads at UI_TEST_URL.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { deflateSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const xPositions = [3, 13, 23, 33];
const matrix = (x, y) => [1, 0, 0, 1, x, y];
const fps = 20;
const size = [48, 20];
const filename = 'shapes.pam.json';
const basename = 'shapes';
const editedLabel = 'exported from the live document';

const fixture = {
  version: 6,
  frame_rate: 30,
  position: [0, 0],
  size,
  image: [{ name: 'swatch', size: [4, 4], transform: matrix(0, 0) }],
  sprite: [],
  main_sprite: {
    name: 'main', frame_rate: 30, work_area: [0, 4],
    frame: xPositions.map((x, index) => ({
      ...(index === 0 ? { append: [{ index: 0, resource: 0 }] } : {}),
      change: [{
        index: 0,
        transform: matrix(x, 3),
        color: index === 2 ? [0, 0, 1, 1] : [1, 0, 0, index === 1 ? 0.5 : 1],
      }],
      label: `fixture ${index + 1}`,
    })),
  },
};

function pngChunk(kind, data = Buffer.alloc(0)) {
  const chunk = Buffer.alloc(data.length + 12);
  chunk.writeUInt32BE(data.length);
  chunk.write(kind, 4, 'ascii');
  data.copy(chunk, 8);
  let crc = 0xffffffff;
  for (const byte of chunk.subarray(4, 8 + data.length)) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
  }
  chunk.writeUInt32BE((crc ^ 0xffffffff) >>> 0, 8 + data.length);
  return chunk;
}

function swatch() {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(4);
  header.writeUInt32BE(4, 4);
  header[8] = 8;
  header[9] = 6; // RGBA8
  const rows = Buffer.alloc(4 * 17);
  for (let y = 0; y < 4; y++) {
    for (let x = 0; x < 4; x++) rows.set([255, 120, 230, 255], y * 17 + 1 + x * 4);
  }
  return Buffer.concat([
    signature, pngChunk('IHDR', header), pngChunk('IDAT', deflateSync(rows)), pngChunk('IEND'),
  ]);
}

function pngChunks(bytes) {
  assert.deepEqual(bytes.subarray(0, 8), signature);
  const chunks = [];
  let offset = 8;
  while (offset < bytes.length) {
    assert.ok(offset + 12 <= bytes.length, 'complete PNG chunk header');
    const length = bytes.readUInt32BE(offset);
    assert.ok(offset + length + 12 <= bytes.length, 'complete PNG chunk payload');
    chunks.push([bytes.toString('ascii', offset + 4, offset + 8), bytes.subarray(offset + 8, offset + 8 + length)]);
    offset += length + 12;
  }
  assert.equal(chunks[0]?.[0], 'IHDR');
  assert.equal(chunks.at(-1)?.[0], 'IEND');
  return chunks;
}

function apngFrames(bytes, expectedSize, expectedCount, fps) {
  const chunks = pngChunks(bytes);
  const header = chunks[0][1];
  assert.deepEqual([header.readUInt32BE(0), header.readUInt32BE(4)], expectedSize);
  const animation = chunks.find(([kind]) => kind === 'acTL')?.[1];
  assert.ok(animation, 'APNG animation control chunk');
  assert.equal(animation.readUInt32BE(0), expectedCount);
  const frames = [];
  for (const [kind, payload] of chunks) {
    if (kind === 'fcTL') {
      assert.deepEqual([payload.readUInt32BE(4), payload.readUInt32BE(8)], expectedSize);
      assert.deepEqual([payload.readUInt32BE(12), payload.readUInt32BE(16)], [0, 0]);
      assert.ok(Math.abs(payload.readUInt16BE(20) / (payload.readUInt16BE(22) || 100) - 1 / fps) < 0.0001,
        'APNG frame delay follows the selected FPS');
      frames.push([]);
    } else if (kind === 'IDAT' || kind === 'fdAT') {
      assert.ok(frames.length > 0, 'APNG data is associated with a frame');
      frames.at(-1).push(pngChunk('IDAT', kind === 'fdAT' ? payload.subarray(4) : payload));
    }
  }
  assert.equal(frames.length, expectedCount);
  return frames.map(frame => Buffer.concat([signature, pngChunk('IHDR', header), ...frame, pngChunk('IEND')]));
}

function webpFrames(bytes, expectedSize, expectedCount, fps) {
  assert.equal(bytes.toString('ascii', 0, 4), 'RIFF');
  assert.equal(bytes.readUInt32LE(4) + 8, bytes.length);
  assert.equal(bytes.toString('ascii', 8, 12), 'WEBP');
  const frames = [];
  let canvas, animated = false, offset = 12;
  while (offset < bytes.length) {
    assert.ok(offset + 8 <= bytes.length, 'complete WebP chunk header');
    const kind = bytes.toString('ascii', offset, offset + 4);
    const length = bytes.readUInt32LE(offset + 4);
    const start = offset + 8, end = start + length;
    assert.ok(end + (length & 1) <= bytes.length, 'complete WebP chunk payload');
    const payload = bytes.subarray(start, end);
    if (kind === 'VP8X') {
      canvas = [payload.readUIntLE(4, 3) + 1, payload.readUIntLE(7, 3) + 1];
    } else if (kind === 'ANIM') {
      animated = true;
    } else if (kind === 'ANMF') {
      assert.deepEqual([payload.readUIntLE(0, 3), payload.readUIntLE(3, 3)], [0, 0]);
      assert.deepEqual([payload.readUIntLE(6, 3) + 1, payload.readUIntLE(9, 3) + 1], expectedSize);
      assert.equal(payload.readUIntLE(12, 3), Math.round(1000 / fps), 'WebP frame delay follows the selected FPS');
      // The app writes independent full-canvas lossless payloads. Decode each
      // separately to establish order, motion, color and transparency.
      const still = Buffer.alloc(12);
      still.write('RIFF');
      still.writeUInt32LE(payload.length - 12, 4);
      still.write('WEBP', 8);
      frames.push(Buffer.concat([still, payload.subarray(16)]));
    }
    offset = end + (length & 1);
  }
  assert.ok(animated, 'WebP animation header');
  assert.deepEqual(canvas, expectedSize);
  assert.equal(frames.length, expectedCount);
  return frames;
}

async function sample(page, bytes, mime, points) {
  return page.evaluate(async ({ bytes, mime, points }) => {
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(bytes)], { type: mime }));
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d');
    context.drawImage(bitmap, 0, 0);
    bitmap.close();
    return {
      size: [canvas.width, canvas.height],
      pixels: points.map(([x, y]) => [...context.getImageData(x, y, 1, 1).data]),
    };
  }, { bytes: [...bytes], mime, points });
}

async function verifyFrame(page, bytes, mime, expectedSize, scale, frame) {
  const { size, pixels } = await sample(page, bytes, mime, [[0, 0], ...xPositions.map(x => [(x + 2) * scale, 5 * scale])]);
  assert.deepEqual(size, expectedSize);
  for (const [index, color] of pixels.entries()) {
    if (index !== frame + 1) assert.equal(color[3], 0, `frame ${frame + 1}: transparent background / absent sprite at sample ${index}`);
  }
  const [r, g, b, a] = pixels[frame + 1];
  if (frame === 2) {
    assert.ok(b > 200 && r < 12 && g < 12 && a === 255, `blue tint: ${pixels[frame + 1]}`);
  } else if (frame === 1) {
    // Check the independent alpha channel instead of assuming how a browser
    // reports RGB after rounding a partially transparent texel.
    assert.ok(r > 120 && g < 12 && b < 12 && a >= 125 && a <= 130, `half-alpha red tint: ${pixels[frame + 1]}`);
  } else {
    assert.ok(r > 240 && g < 12 && b < 12 && a === 255, `opaque red tint: ${pixels[frame + 1]}`);
  }
}

async function exercise(page) {
  const id = name => page.getByTestId(name);
  const button = name => page.getByRole('button', { name, exact: true });
  const input = idName => id(idName).and(page.getByRole('textbox')).or(id(idName).getByRole('textbox'));
  const combo = idName => id(idName).and(page.getByRole('combobox')).or(id(idName).getByRole('combobox'));
  const tab = name => page.getByRole('tab', { name, exact: true });
  const work = id('pam-workspace');
  const drawer = id('tool-drawer-panel').and(page.locator(':visible'));
  const drawerHandle = work.getByTestId('tool-drawer-handle');
  const open = async () => {
    if (!await drawer.isVisible()) await drawerHandle.click();
    await drawer.waitFor();
  };
  const close = async () => {
    await drawer.getByTestId('tool-drawer-close').click();
    await drawer.waitFor({ state: 'hidden' });
  };
  const load = async (name, content) => {
    await work.evaluate((target, items) => {
      const transfer = new DataTransfer();
      for (const [name, data] of items) transfer.items.add(new File([new Uint8Array(data)], name));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, [[name, [...content]], ['swatch.png', [...swatch()]]]);
    await tab(name).waitFor();
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
    await id('pam-status').getByText(`${name}: 1/1 images, 0 sprites`, { exact: true }).waitFor();
  };
  const frame = async which => {
    await id('pam-timeline').getByRole('button', { name: String(which), exact: true }).click();
    await id('pam-frame-number').getByText(`${which}/4`, { exact: true }).waitFor();
  };
  const write = async (element, value) => {
    await element.fill(String(value));
    await element.press('Enter');
  };
  const scale = async value => {
    const scalePicker = combo('pam-export-scale');
    if (await scalePicker.getByText(value, { exact: true }).isVisible()) return;
    await scalePicker.click();
    await page.getByRole('option', { name: value, exact: true }).click();
    await scalePicker.getByText(value, { exact: true }).waitFor();
  };
  const dimensions = async (width, height) => {
    for (const [axis, size] of [['width', width], ['height', height]]) {
      const field = input(`pam-export-${axis}`);
      await field.waitFor();
      await page.waitForFunction(([name, expected]) => {
        const root = document.querySelector(`[data-testid="pam-export-${name}"]`);
        return (root?.matches('input') ? root : root?.querySelector('input'))?.value === expected;
      }, [axis, String(size)]);
    }
  };
  const download = async (format, name) => {
    await open();
    const pending = page.waitForEvent('download');
    await id(`pam-export-${format}`).click();
    const result = await pending;
    assert.equal(result.suggestedFilename(), name);
    return readFile(await result.path());
  };

  // Observe real worker lifecycle and keep one export request queued to
  // exercise cancellation deterministically even on a fast GPU.
  await page.addInitScript(() => {
    const workers = { records: [], holdNext: false };
    window.pamWorkers = workers;
    const BrowserWorker = window.Worker;
    window.Worker = class ObservedWorker extends BrowserWorker {
      constructor(url, options) {
        super(url, options);
        const path = new URL(String(url), document.baseURI);
        if (/\/assets\/pam\/worker\/[^/]+\.js$/.test(path.pathname)) {
          this.pamRecord = { url: path.href, requestHeld: false, terminated: false };
          workers.records.push(this.pamRecord);
        }
      }
      postMessage(message, ...options) {
        const wire = message?.request;
        const kind = wire instanceof Map ? wire.get('type') : wire?.type;
        if (this.pamRecord && workers.holdNext && kind === 'export') {
          workers.holdNext = false;
          this.pamRecord.requestHeld = true;
          return;
        }
        return super.postMessage(message, ...options);
      }
      terminate() {
        if (this.pamRecord) this.pamRecord.terminated = true;
        return super.terminate();
      }
    };
  });
  await page.goto(url);
  await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
  await load(filename, Buffer.from(JSON.stringify(fixture)));
  assert.ok(await work.getByText('Saved', { exact: true }).isVisible());
  await open();
  await dimensions(...size);
  await scale('2x');
  await dimensions(96, 40);
  await close();

  // The PNG export must use the selected non-first frame, not the playback
  // start, and the scale applies to both the output dimensions and content.
  await frame(4);
  await write(input('pam-frame-label'), editedLabel);
  await work.getByText('Unsaved', { exact: true }).waitFor();
  await verifyFrame(page, await download('png', `${basename}_main.png`), 'image/png', [96, 40], 2, 3);
  await work.getByText('Unsaved', { exact: true }).waitFor();

  await write(input('pam-export-width'), 63);
  await write(input('pam-export-height'), 31);
  await combo('pam-export-scale').getByText('Custom', { exact: true }).waitFor();
  await dimensions(63, 31);
  await verifyFrame(page, await download('png', `${basename}_main.png`), 'image/png', [63, 31], 1, 3);
  await close();

  // A different document has separate dimension/scale controls. Selecting
  // the original tab restores the edited custom canvas, not the latest tab.
  const second = 'other.pam.json';
  await load(second, Buffer.from(JSON.stringify({ ...fixture, size: [53, 25] })));
  await open();
  await dimensions(53, 25);
  await close();
  await tab(filename).click();
  await open();
  await dimensions(63, 31);
  await combo('pam-export-scale').getByText('Custom', { exact: true }).waitFor();
  await scale('1x');
  await close();
  await write(page.getByRole('textbox', { name: 'First frame', exact: true }), 1);
  await write(page.getByRole('textbox', { name: 'Last frame', exact: true }), 2);
  await id('pam-playback-settings').click();
  await write(input('pam-playback-fps'), fps);
  await id('pam-playback-settings').click();
  await id('pam-playback-options').waitFor({ state: 'hidden' });
  await frame(3);

  // Only the inclusive selected range is rendered, independent of the
  // current frame. Each runtime-produced frame is inspected, not the canned
  // asset or just the animated file header.
  const apng = await download('apng', `${basename}_main.apng`);
  for (const [index, bytes] of apngFrames(apng, size, 2, fps).entries()) {
    await verifyFrame(page, bytes, 'image/png', size, 1, index + 1);
  }
  const webp = await download('webp', `${basename}_main.webp`);
  for (const [index, bytes] of webpFrames(webp, size, 2, fps).entries()) {
    await verifyFrame(page, bytes, 'image/webp', size, 1, index + 1);
  }

  await page.waitForFunction(() => window.pamWorkers.records.length >= 4
    && window.pamWorkers.records.every(record => record.terminated));
  const workerUrls = await page.evaluate(() => window.pamWorkers.records.map(record => record.url));
  for (const workerUrl of workerUrls) {
    const packaged = new URL('assets/pam/worker/', url.endsWith('/') ? url : url + '/');
    assert.ok(workerUrl.startsWith(packaged.href), `PAM worker URL stays under the served base path: ${workerUrl}`);
  }

  let cancelledDownloads = 0;
  const observeDownload = () => cancelledDownloads++;
  page.on('download', observeDownload);
  const cancelHeldExport = async compact => {
    await open();
    const navigation = id('toolkit-nav-toggle');
    const navBox = await navigation.boundingBox();
    const navExpanded = await navigation.getAttribute('aria-expanded');
    const requestStart = await page.evaluate(() => {
      window.pamWorkers.holdNext = true;
      return window.pamWorkers.records.length;
    });
    await id('pam-export-png').click();
    await page.waitForFunction(start => window.pamWorkers.records.slice(start).some(record => record.requestHeld), requestStart);
    const modal = page.getByRole('dialog', { name: 'Png', exact: true });
    const panel = modal.getByTestId('pam-export-progress');
    const cancel = modal.getByRole('button', { name: 'Cancel', exact: true });
    const focusedCancel = cancel.and(page.locator(':focus'));
    await focusedCancel.waitFor();
    await page.waitForFunction(() => {
      const action = document.querySelector('[data-testid="pam-export-progress-cancel"]');
      const style = action && getComputedStyle(action);
      return style?.outlineWidth === '2px' && style.outlineOffset === '2px'
        && style.outlineColor === 'rgb(51, 204, 187)';
    });
    assert.equal(await modal.getAttribute('aria-modal'), 'true');
    assert.equal(await modal.getAttribute('aria-busy'), 'true');
    await modal.getByText('Exporting...', { exact: true }).waitFor();
    const { width, height } = page.viewportSize();
    const expected = compact ? [0, height - 164, width, 164] : [(width - 420) / 2, (height - 164) / 2, 420, 164];
    await page.waitForFunction(target => {
      const r = document.querySelector('[data-testid="pam-export-progress"]')?.getBoundingClientRect();
      return r && [r.x, r.y, r.width, r.height].every((n, i) => Math.abs(n - target[i]) <= 1);
    }, expected);
    assert.equal(await panel.evaluate(node => getComputedStyle(node).borderRadius), '28px');
    const track = modal.getByRole('progressbar');
    const bar = track.getByTestId('pam-export-progress-fill');
    const trackBox = await track.boundingBox();
    // Entrance scales the real 8px track until the final fractional frame.
    assert.ok(Math.abs(trackBox.height - 8) <= 0.05);
    assert.ok(Math.abs((await bar.boundingBox()).width - trackBox.width * 0.34) <= 1);
    if (!await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches)) {
      const initialX = (await bar.boundingBox()).x;
      await page.waitForFunction(x => {
        const fill = document.querySelector('[data-testid="pam-export-progress-fill"]');
        return fill && Math.abs(fill.getBoundingClientRect().x - x) >= 5;
      }, initialX);
    }
    await page.keyboard.press('Tab');
    await focusedCancel.waitFor();
    await page.keyboard.press('Escape');
    assert.ok(await modal.isVisible(), 'Escape does not silently cancel an export');
    await page.mouse.click(navBox.x + navBox.width / 2, navBox.y + navBox.height / 2);
    assert.equal(await navigation.getAttribute('aria-expanded'), navExpanded, 'background toolbar stays inert');
    if (compact) await cancel.press('Enter');
    else await cancel.click();
    await modal.waitFor({ state: 'hidden' });
    await page.waitForFunction(start => window.pamWorkers.records.slice(start)
      .some(record => record.requestHeld && record.terminated), requestStart);
    await drawer.waitFor();
  };
  await cancelHeldExport(false);
  await close();
  await page.setViewportSize({ width: 390, height: 844 });
  await cancelHeldExport(true);
  await close();
  await page.setViewportSize({ width: 1440, height: 960 });
  assert.equal(cancelledDownloads, 0, 'cancelled render did not download');
  page.off('download', observeDownload);

  const textual = [];
  for (const format of ['json', 'yaml', 'toml']) {
    const bytes = await download(format, `${basename}.pam.${format}`);
    assert.match(bytes.toString(), /exported from the live document/);
    textual.push([format, bytes]);
    await work.getByText('Unsaved', { exact: true }).waitFor();
  }
  assert.equal(JSON.parse(textual[0][1]).main_sprite.frame[3].label, editedLabel);
  await close();
  for (const [format, bytes] of textual) {
    await load(`roundtrip-${format}.pam.${format}`, bytes);
    await frame(4);
    assert.equal(await input('pam-frame-label').inputValue(), editedLabel, `${format} imports the updated frame label`);
  }
  await tab(filename).click();
  await work.getByText('Unsaved', { exact: true }).waitFor();
}

async function check(engine, options) {
  const browser = await engine.launch(options);
  const errors = [];
  try {
    const page = await browser.newPage({
      acceptDownloads: true, locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(25_000);
    page.on('pageerror', error => errors.push(error.message));
    await exercise(page);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: PAM current-frame PNG, 2× and custom alpha/pixels, APNG/WebP range and timing, cancellable Pages Worker and structured roundtrips passed`);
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
