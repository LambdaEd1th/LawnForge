// Drive stage geometry through real mouse events against the packaged NSH Web app.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');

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
  const nav = id('lawnforge-sidebar');
  const stage = id('pam-stage');
  const input = id('pam-stage-input');
  const coordinate = id('pam-stage-coordinate');
  const dimensions = id('pam-export-dimensions');
  const undo = id('pam-undo');
  const redo = id('pam-redo');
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
  await id('pam-empty').evaluate((element, [document, filename]) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([JSON.stringify(document)], filename, { type: 'application/json' }));
    element.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
  }, [fixture, filename]);
  await page.getByRole('tab', { name: filename, exact: true }).waitFor();
  await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
  await input.waitFor();
  await heading(fixture.size).waitFor();

  await expectBoundary(true);
  await id('pam-render-menu').click();
  await id('pam-render-scale').click();
  await page.getByRole('option', { name: '2x', exact: true }).click();
  await dims(scaleBy(fixture.size, 2));
  await page.keyboard.press('Escape');
  await id('pam-render-options').waitFor({ state: 'hidden' });

  // Sidebar collapse and export dismissal can precede the browser's final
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
    throw new Error('Stage geometry did not settle after closing export options');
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
  await id('pam-stage-fit').click();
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
  await id('pam-choose-clip').click();
  await id('pam-scenes').waitFor();
  await page.keyboard.press('Escape');
  await id('pam-scenes').waitFor({ state: 'hidden' });
  assert.deepEqual(await stage.boundingBox(), compact, 'the clip chooser leaves the stage in place');
}

async function launchScreen(browser, width, theme, scale) {
  const page = await browser.newPage({ locale: 'en-US', colorScheme: theme, deviceScaleFactor: scale,
    viewport: { width, height: width < 500 ? 844 : 960 }, reducedMotion: 'reduce' });
  try {
    await page.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', theme);
    }, theme);
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const nav = id('lawnforge-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await id('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    const landing = id('pam-empty');
    const card = landing.getByTestId('workspace-launch');
    await card.waitFor();
    assert.equal(await id('pam-stage').count(), 0, 'no editor canvas before a document is opened');
    assert.equal(await landing.locator('canvas').count(), 0, 'the empty background has no checkerboard');
    const appearance = await card.evaluate(el => {
      const style = getComputedStyle(el);
      return [style.borderTopLeftRadius, style.boxShadow, devicePixelRatio];
    });
    assert.deepEqual(appearance, ['32px', 'none', scale], 'PAM uses the shared flat launch card at both scales');
    const badge = landing.getByTestId('pam-empty-stage-icon');
    const load = landing.getByTestId('pam-load-folder');
    const art = await badge.boundingBox();
    near([art.width, art.height], [320, width <= 560 ? 108 : width < 980 ? 148 : 192], 1, 'PAM artwork');
    const primary = await load.evaluate(el => ({ w: el.offsetWidth, h: el.offsetHeight, bg: getComputedStyle(el).backgroundColor }));
    assert.ok(primary.w > 240 && primary.h === 52, 'English Open folder action fits both icon and label');
    assert.equal(await load.getAttribute('aria-label'), 'Open folder');
    assert.equal(primary.bg, 'rgb(51, 204, 187)');
    assert.match(await landing.getByTestId('pam-empty-formats').innerText(), /PAM.*JSON.*YAML.*TOML/);
  } finally { await page.close(); }
}

async function check(engine, options) {
  const browser = await engine.launch(options);
  try {
    for (const [width, theme, scale] of [[390,'light',1],[390,'dark',2],[1440,'dark',1],[1440,'light',2]]) {
      await launchScreen(browser, width, theme, scale);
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
    await check(chromium, chromiumGpuOptions());
  }
  if (!selected || selected === 'webkit') await check(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
