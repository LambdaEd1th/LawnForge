// Drive stage geometry through real mouse events against the packaged NSH Web app.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'geometry.pam.json';
const fixture = {
  version: 6, frame_rate: 30, position: [64, -24], size: [640, 480],
  image: [], sprite: [], main_sprite: { name: 'main', frame_rate: 30, work_area: [0, 1], frame: [{}] },
};

const add = (p, q) => p.map((axis, i) => axis + q[i]);
const sub = (p, q) => p.map((axis, i) => axis - q[i]);
const scaleBy = (p, scale) => p.map(axis => axis * scale);
function near(actual, expected, tolerance, description) {
  assert.equal(actual.length, expected.length, description);
  assert.ok(actual.every((axis, i) => Math.abs(axis - expected[i]) <= tolerance),
    `${description}: expected ${expected.join(', ')} ±${tolerance}, got ${actual.join(', ')}`);
}

async function exercise(page, engine) {
  const id = name => page.getByTestId(name);
  const button = name => page.getByRole('button', { name, exact: true });
  const nav = id('toolkit-sidebar');
  const stage = id('pam-stage');
  const input = id('pam-stage-input');
  const coordinate = id('pam-stage-coordinate');
  const dimensions = id('pam-export-dimensions');
  const undo = id('pam-undo');
  const redo = id('pam-redo');
  const handle = id('pam-workspace').getByTestId('tool-drawer-handle');
  const drawer = id('pam-workspace').getByTestId('tool-drawer-panel');
  const boundary = id('pam-stage-boundary-toggle').and(page.getByRole('switch'))
    .or(id('pam-stage-boundary-toggle').getByRole('switch'));
  const expectBoundary = async (checked, change = false) => {
    await id('pam-playback-settings').click();
    if (change) await boundary.click();
    await boundary.and(page.locator(`[aria-checked="${checked}"]`)).waitFor();
    await id('pam-playback-settings').click();
    await id('pam-playback-options').waitFor({ state: 'hidden' });
  };
  const heading = size => id('pam-workspace').getByText(`${size[0]} × ${size[1]} · 30 FPS`, { exact: true });
  const dims = async size => {
    const expected = size.map(Math.round).join(' x ');
    try {
      await dimensions.getByText(expected, { exact: true }).waitFor({ timeout: 6_000 });
    } catch (error) {
      const actual = await dimensions.textContent({ timeout: 1_000 }).catch(() => '<hidden>');
      const status = await id('pam-status').textContent({ timeout: 1_000 }).catch(() => '<hidden>');
      throw new Error(`Export dimensions expected ${expected}; got ${actual}; status: ${status}`, { cause: error });
    }
  };
  const cross = point => page.mouse.move(...point);
  const cursor = async value => {
    await page.waitForFunction(value => {
      const node = document.querySelector('[data-testid="pam-stage-input"]');
      return node && getComputedStyle(node).cursor === value;
    }, value, { timeout: 6_000 });
  };
  const readCoordinate = async expected => {
    try {
      await page.waitForFunction(expected => {
        const value = document.querySelector('[data-testid="pam-stage-coordinate"]')?.textContent;
        const match = value?.match(/^x\s+(-?\d+\.\d)\s+y\s+(-?\d+\.\d)$/);
        return match && expected.every((axis, index) => Math.abs(Number(match[index + 1]) - axis) <= 0.25);
      }, expected, { timeout: 6_000 });
    } catch (error) {
      const actual = await coordinate.first().textContent({ timeout: 1_000 }).catch(() => '<hidden>');
      throw new Error(`World coordinate expected x ${expected[0]}, y ${expected[1]}; got ${actual}`, { cause: error });
    }
  };

  await page.goto(url);
  await nav.getByRole('button', { name: 'PAM Editor', exact: true }).click();
  await nav.waitFor({ state: 'hidden' });
  await stage.evaluate((element, [document, filename]) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([JSON.stringify(document)], filename, { type: 'application/json' }));
    element.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
  }, [fixture, filename]);
  await page.getByRole('tab', { name: filename, exact: true }).waitFor();
  await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
  await input.waitFor();
  await heading(fixture.size).waitFor();

  await expectBoundary(true);
  await handle.click();
  await drawer.waitFor();
  await drawer.getByTestId('pam-export-scale').click();
  await page.getByRole('option', { name: '2x', exact: true }).click();
  await dims(scaleBy(fixture.size, 2));
  await handle.click();
  await drawer.waitFor({ state: 'hidden' });

  // Sidebar collapse and drawer dismissal can precede the browser's final
  // physical stage layout; don't derive pointer targets during that reflow.
  await input.evaluate(async element => {
    let previous = '';
    let stable = 0;
    for (let frame = 0; frame < 40; frame++) {
      await new Promise(requestAnimationFrame);
      const { x, y, width, height } = element.getBoundingClientRect();
      const current = `${x},${y},${width},${height}`;
      stable = current === previous ? stable + 1 : 0;
      if (stable === 3) return;
      previous = current;
    }
    throw new Error('Stage geometry did not settle after closing the drawer');
  });
  const [rect, hitRect] = await Promise.all([stage.boundingBox(), input.boundingBox()]);
  assert.ok(rect && hitRect && rect.width > 640, 'measurement uses the wide stage with a visible status bar');
  near([hitRect.x, hitRect.y, hitRect.width, hitRect.height], [rect.x, rect.y, rect.width, rect.height], 1,
    'gesture overlay and rendered stage share a CSS-pixel viewport');
  const center = [rect.x + rect.width / 2, rect.y + rect.height / 2];
  const fit = Math.min((rect.width - 72) / fixture.size[0], (rect.height - 72) / fixture.size[1]);
  const halfSize = scaleBy(fixture.size, 0.5);
  const cssToCanvas = point => add(halfSize, scaleBy(sub(point, center), 1 / fit));
  const topLeft = sub(center, scaleBy(halfSize, fit)).map(Math.round);
  const east = [center[0] + halfSize[0] * fit, center[1]].map(Math.round);
  const probe = add(center, [37, -26]).map(Math.round);

  await cross(probe);
  await readCoordinate(cssToCanvas(probe));
  await cross(topLeft);
  await cursor('nwse-resize');
  await cross(east);
  await cursor('col-resize');
  await readCoordinate(cssToCanvas(east));
  await cross([probe[0], rect.y - 10]);
  await coordinate.waitFor({ state: 'hidden' });

  // The same geometry is a pan, not a document edit, when handles are hidden.
  await expectBoundary(false, true);
  const pan = [27, -13];
  await cross(east);
  assert.notEqual(await input.evaluate(element => getComputedStyle(element).cursor), 'col-resize');
  await page.mouse.down();
  await page.mouse.move(...add(east, pan), { steps: 4 });
  await page.mouse.up();
  await cross(probe);
  await readCoordinate(cssToCanvas(sub(probe, pan)));
  await heading(fixture.size).waitFor();
  assert.ok(await undo.isDisabled(), 'panning never creates a document edit');
  await handle.click();
  await button('重置视图').click();
  await handle.click();
  await drawer.waitFor({ state: 'hidden' });
  await expectBoundary(true, true);

  // The last event lands above the stage. A genuine captured pointer must still
  // move both boundary sides, end the gesture, and coalesce history to one edit.
  await cross(topLeft);
  await cursor('nwse-resize');
  await page.mouse.down();
  await page.mouse.move(...add(topLeft, [-9, -11]), { steps: 3 });
  const outside = [topLeft[0] - 27, Math.round(rect.y - 14)];
  const increase = scaleBy(sub(topLeft, outside), 1 / fit);
  await page.mouse.move(...outside, { steps: 6 });
  await page.mouse.up();
  await coordinate.waitFor({ state: 'hidden' });
  const resized = add(fixture.size, increase);
  await dims(scaleBy(resized, 2));
  await cross(probe);
  // Keeping the screen-space camera stable means the new origin, not the
  // previous viewport projection, determines the coordinate after a resize.
  await readCoordinate(add(cssToCanvas(probe), increase));
  if (screenshots) await page.screenshot({ path: join(screenshots, `pam-stage-geometry-${engine}.png`) });

  await undo.click();
  await heading(fixture.size).waitFor();
  await dims(scaleBy(fixture.size, 2));
  assert.ok(await undo.isDisabled(), 'multi-event corner resize uses exactly one undo entry');
  await redo.click();
  await dims(scaleBy(resized, 2));

  // Read the actual downloaded PAM header, where geometry units are twips.
  const pending = page.waitForEvent('download');
  await id('pam-save').click();
  const download = await pending;
  assert.equal(download.suggestedFilename(), 'geometry.pam');
  const bytes = await readFile(await download.path());
  assert.equal(bytes.readUInt32LE(0), 0xBAF01954);
  assert.equal(bytes.readUInt32LE(4), fixture.version);
  near([bytes.readInt16LE(9) / 20, bytes.readInt16LE(11) / 20], add(fixture.position, increase), 0.075,
    'north-west resize updates saved PAM origin');
  near([bytes.readUInt16LE(13) / 20, bytes.readUInt16LE(15) / 20], resized, 0.075,
    'north-west resize updates saved PAM dimensions');

  // The responsive workspace rebuilds the stage, even without a drag. Its
  // cleanup must not prevent the compact workspace or toolbar from mounting.
  await page.setViewportSize({ width: 390, height: 844 });
  await id('pam-properties-toggle').waitFor({ timeout: 8_000 });
  await id('pam-properties-panel').waitFor({ state: 'hidden' });
  await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
  const compact = await stage.boundingBox();
  assert.ok(compact && compact.x >= 0 && compact.width > 350 && compact.x + compact.width <= 390,
    'the docked inspector releases the stage width on compact reflow');
  await handle.click();
  const compactDrawer = id('tool-drawer-panel').and(page.locator(':visible'));
  await compactDrawer.waitFor();
  await compactDrawer.getByTestId('tool-drawer-close').click();
  await compactDrawer.waitFor({ state: 'hidden' });
  assert.deepEqual(await stage.boundingBox(), compact, 'the compact drawer overlays the responsive stage');
}

async function emptyStage(browser, width, theme, scale) {
  const page = await browser.newPage({ locale: 'en-US', colorScheme: theme, deviceScaleFactor: scale,
    viewport: { width, height: width < 500 ? 844 : 960 }, reducedMotion: 'reduce' });
  try {
    await page.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
    }, theme);
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const nav = id('toolkit-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    const stage = id('pam-stage');
    await stage.getByTestId('pam-empty-checkerboard').waitFor();
    // Read the Canvas itself, not the composited stage (which also has a
    // drawer grip, text and shadows). Coordinates are physical pixels.
    await page.waitForFunction(() => {
      const host = document.querySelector('[data-testid="pam-empty-checkerboard"]');
      const c = host instanceof HTMLCanvasElement ? host : host?.querySelector('canvas');
      return c?.width > 100 && c?.height > 100 && c.getContext('2d').getImageData(2, 2, 1, 1).data[3] === 255;
    });
    const { pixels, size, css, stageSize } = await stage.evaluate(el => {
      const host = el.querySelector('[data-testid="pam-empty-checkerboard"]');
      const c = host instanceof HTMLCanvasElement ? host : host.querySelector('canvas');
      const ctx = c.getContext('2d');
      const bounds = e => [e.getBoundingClientRect().width, e.getBoundingClientRect().height];
      return { size: [c.width, c.height], css: bounds(c), stageSize: bounds(el),
        pixels: [[2,2],[9,2],[10,2],[19,2],[20,2],[2,9],[2,10],[12,12],[22,12],
          [c.width-3, c.height-3]].map(([x,y]) => [x,y,[...ctx.getImageData(x,y,1,1).data]]) };
    });
    near(css, stageSize, 1, 'checkerboard fills the stage behind its inset content');
    near(size, css.map(n => n * scale), 1, 'checkerboard backing store follows the screen scale');
    const [base, alternate] = theme === 'dark' ? [[24,27,32],[33,35,39]] : [[250,250,250],[244,244,244]];
    for (const [x,y,rgba] of pixels) {
      const rgb = ((Math.floor(x/10) + Math.floor(y/10)) % 2) ? alternate : base;
      assert.deepEqual(rgba, [...rgb, 255], `${theme} ${scale}× checker tile at physical (${x}, ${y})`);
    }
    const badge = stage.getByTestId('pam-empty-stage-icon');
    const load = stage.getByTestId('pam-load-folder');
    assert.deepEqual(await badge.evaluate(el => [el.offsetWidth, el.offsetHeight, getComputedStyle(el).borderRadius]),
      [56, 56, '20px']);
    const primary = await load.evaluate(el => ({ w: el.offsetWidth, h: el.offsetHeight, bg: getComputedStyle(el).backgroundColor }));
    near([primary.w, primary.h], [93, 42], 1, 'legacy English Load button');
    assert.equal(primary.bg, 'rgb(80, 211, 197)');
    assert.equal(await stage.getByTestId('pam-empty-formats').isVisible(), width > 640);
  } finally { await page.close(); }
}

async function check(engine, options) {
  const browser = await engine.launch(options);
  try {
    for (const [width, theme, scale] of [[390,'light',1],[390,'dark',2],[1440,'dark',1],[1440,'light',2]]) {
      await emptyStage(browser, width, theme, scale);
    }
    const page = await browser.newPage({
      locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, deviceScaleFactor: 2,
    });
    page.setDefaultTimeout(20_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('console', message => {
      if (message.type() === 'error' && /\bpanicked at\b/.test(message.text())) errors.push(message.text());
    });
    try {
      await exercise(page, engine.name());
    } catch (error) {
      if (errors.length) error.message += `\nBrowser errors:\n${errors.join('\n')}`;
      if (screenshots) {
        await page.screenshot({ path: join(screenshots, `pam-stage-geometry-${engine.name()}-failure.png`) })
          .catch(() => {});
      }
      throw error;
    }
    assert.deepEqual(errors, [], 'no page exceptions while handling pointer gestures');
    console.log(`${engine.name()}: PAM cursors, pan, captured resize, coordinates, undo/redo, saved geometry and compact reflow passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const selected = process.env.NSH_TEST_ENGINE;
  if (!selected || selected === 'chromium') {
    await check(chromium, {
      ...(process.env.PLAYWRIGHT_CHROMIUM_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
      args: ['--enable-unsafe-webgpu',
        ...(process.platform === 'linux' && process.env.LIBGL_ALWAYS_SOFTWARE === '1'
          ? ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] : [])],
    });
  }
  if (!selected || selected === 'webkit') await check(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
