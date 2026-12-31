// Check WEM playback and conversion controls at four window sizes.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'tone.wav';
const cases = [
  { width: 1440, height: 960, frame: [24, 144, 1392], tab: 260, mode: 'wide' },
  { width: 1000, height: 900, frame: [12, 144, 976], tab: 220, mode: 'wide' },
  { width: 650, height: 900, frame: [12, 138, 626], tab: 150, mode: 'paired' },
  { width: 390, height: 844, frame: [12, 138, 366], tab: 150, mode: 'phone' },
];

function wavFixture() {
  const hz = 16000, frames = hz * 2;
  const wave = Buffer.alloc(44 + frames * 2);
  wave.write('RIFF');
  wave.writeUInt32LE(wave.length - 8, 4);
  wave.write('WAVEfmt ', 8);
  wave.writeUInt32LE(16, 16);
  wave.writeUInt16LE(1, 20); // PCM
  wave.writeUInt16LE(1, 22); // mono
  wave.writeUInt32LE(hz, 24);
  wave.writeUInt32LE(2 * hz, 28);
  wave.writeUInt16LE(2, 32);
  wave.writeUInt16LE(16, 34);
  wave.write('data', 36);
  wave.writeUInt32LE(2 * frames, 40);
  for (let i = 0; i < frames; i++) {
    wave.writeInt16LE(Math.trunc(5000 * Math.sin(i * 2 * Math.PI * 440 / hz)), 44 + 2 * i);
  }
  return { name: filename, mimeType: 'audio/wav', buffer: wave };
}

const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const clean = text => text.trim();

function near(actual, expected, label, tolerance = 1.5) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}px, got ${actual}px`);
}

function rect(actual, expected, label, tolerance) {
  ['x', 'y', 'width', 'height'].forEach((part, i) => near(actual[part], expected[i], `${label} ${part}`, tolerance));
}

async function box(locator) {
  const result = await locator.boundingBox();
  assert.ok(result, `${locator} has a box`);
  return result;
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function studioLayout(ui, spec, name) {
  const [grid, strip, tab, add, player, heading, now, wave, controls, timeline, play, seek, volume,
    mute, rate, source, identity, metadata, route, converter, select, detail, encode, placeholder, status] =
    await Promise.all([ui.grid, ui.strip, ui.tab, ui.open, ui.player, ui.playerHeading, ui.now, ui.wave, ui.controls,
      ui.timeline, ui.play, ui.seek, ui.volume, ui.mute, ui.rate, ui.source, ui.identity, ui.metadata, ui.route,
      ui.converter, ui.format, ui.detail, ui.encode, ui.placeholder, ui.status].map(box));
  const [x, y, w] = spec.frame;
  near(grid.x, x, name + ': main left');
  near(grid.y, y, name + ': main top');
  near(grid.width, w, name + ': main width');
  rect(strip, [x, y - 44, w, 34], name + ': tabs');
  near(tab.width, spec.tab, name + ': tab width');
  assert.ok(add.x >= right(tab) && right(add) <= right(strip));
  near(player.y, grid.y, name + ': listen first');
  near(player.width, grid.width, name + ': full player');
  const inset = spec.mode === 'phone' ? 13 : 18;
  near(heading.x, x + inset, name + ': heading inset');
  near(now.y, heading.y, name + ': track title and state share a row');
  near(wave.y, bottom(heading) + 13, name + ': waveform follows title');
  near(wave.width, w - 2 * inset, name + ': waveform width');
  near(controls.y, bottom(wave) + 13, name + ': transport below waveform');
  near(play.width, 52, name + ': transport target');
  near(play.height, 52, name + ': transport target height');
  assert.ok(seek.width > 100 && bottom(controls) <= bottom(player));
  assert.ok(right(mute) <= volume.x && right(volume) <= rate.x);
  if (spec.mode === 'wide') assert.ok(right(play) < timeline.x && right(timeline) < mute.x);
  else assert.ok(bottom(timeline) < play.y);
  if (spec.mode === 'phone') assert.ok(bottom(play) < volume.y);
  near(converter.y, bottom(player) + 10, name + ': output below playback');
  if (spec.mode === 'phone') {
    near(source.y, bottom(converter) + 10, name + ': phone stacks source after converter');
    near(converter.width, w, name + ': phone conversion width');
  } else {
    near(source.y, converter.y, name + ': metadata beside converter');
    near(source.x, right(converter) + 10, name + ': conversion gutter');
  }
  near(right(source), right(grid), name + ': source reaches edge');
  assert.ok(identity.y >= source.y && metadata.y > bottom(identity) && route.y >= bottom(metadata));
  assert.ok(select.y > converter.y && detail.y > bottom(select) && encode.y > bottom(detail));
  assert.ok(placeholder.y > bottom(encode) && bottom(placeholder) < bottom(converter));
  near(bottom(grid) + 10, status.y, name + ': feedback clear of the controls');
}

async function reachable(locator, scroll, name, hit = true) {
  await locator.scrollIntoViewIfNeeded();
  const [control, viewport] = await Promise.all([box(locator), box(scroll)]);
  const y = control.y + control.height / 2;
  assert.ok(y >= viewport.y && y <= bottom(viewport), `${name}: scrolls into the workspace viewport`);
  if (hit) {
    assert.ok(await locator.evaluate(node => {
      const r = node.getBoundingClientRect();
      return node.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
    }), `${name}: not covered or clipped`);
  }
}

async function smokeControls(page, ui, spec, name) {
  const play = 'Play';
  const pause = 'Pause';
  const action = (locator, label) => locator.and(ui.controls.getByRole('button', { name: label, exact: true }));
  const activate = (locator, label) => action(locator, label).click();
  const time = value => ui.position.filter({ hasText: new RegExp(`^${value}$`) }).waitFor();
  await reachable(ui.route, ui.scroll, `${name}: source format route`, false);
  const [route, source] = await Promise.all([box(ui.route), box(ui.source)]);
  assert.ok(route.y >= source.y - 1 && bottom(route) <= bottom(source) + 1, `${name}: source route can scroll fully into its panel`);
  await reachable(ui.play, ui.scroll, `${name}: Play`);
  await reachable(ui.mute, ui.scroll, `${name}: mute`);
  // Mute the player before exercising playback.
  await activate(ui.mute, 'Mute');
  await action(ui.mute, 'Unmute').waitFor();
  await activate(ui.play, play);
  await action(ui.play, pause).waitFor();
  await activate(ui.play, pause);
  await action(ui.play, play).waitFor();
  await ui.seek.scrollIntoViewIfNeeded();
  const seek = await box(ui.seek);
  await page.mouse.click(seek.x + seek.width * 0.65, seek.y + seek.height / 2);
  await time('0:01');
  await ui.controls.press('Home');
  await time('0:00');

  if (spec.width === 1440) {
    await page.mouse.click(seek.x + seek.width * 0.78, seek.y + seek.height / 2);
    await time('0:01');
    await activate(ui.play, play);
    await ui.ended.filter({ hasText: /^Ended$/ }).waitFor();
    await time('0:02');
    await activate(ui.play, play);
    await action(ui.play, pause).waitFor();
    await time('0:00');
    await activate(ui.play, pause);
  }

  await reachable(ui.format, ui.scroll, `${name}: output selector`);
  const field = await ui.format.evaluate(node => {
    const css = getComputedStyle(node);
    return [node.offsetHeight, css.borderRadius, css.backgroundColor, css.boxShadow, css.backdropFilter];
  });
  assert.deepEqual(field, [42, '12px', 'rgb(31, 32, 35)', 'none', 'none'],
    `${name}: opaque format selector without inset lighting`);
  await ui.format.click();
  const option = page.getByRole('option', { name: 'PCM WEM', exact: true });
  await option.waitFor();
  const list = page.getByRole('listbox');
  const current = list.getByRole('option', { selected: true });
  const paint = await current.evaluate(node => {
    const popup = node.closest('[role="listbox"]').parentElement;
    const css = getComputedStyle(popup);
    return [css.backgroundColor, css.backdropFilter, node.offsetHeight, getComputedStyle(node).backgroundColor];
  });
  assert.deepEqual(paint, ['rgb(31, 32, 35)', 'none', 44, 'rgb(32, 66, 64)'],
    `${name}: solid menu and selected tone even while focused`);
  assert.equal(await current.getByTestId('lawnforge-select-check')
    .evaluate(el => getComputedStyle(el).opacity), '1', `${name}: the current format is checked`);
  await page.keyboard.press('Escape');
  await option.waitFor({ state: 'hidden' });
  await reachable(ui.encode, ui.scroll, `${name}: convert button`);
  await reachable(ui.status, ui.scroll, `${name}: footer status`, false);
  if (spec.mode === 'phone') assert.ok(await ui.scroll.evaluate(node => node.scrollTop > 0), `${name}: phone outer workspace actually scrolls`);
}

async function retainPlayerOnResize(page, ui, name) {
  const [player, controls] = await Promise.all([ui.player.elementHandle(), ui.controls.elementHandle()]);
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => {
      const source = document.querySelector('[data-testid="wem-source"]')?.getBoundingClientRect();
      const player = document.querySelector('[data-testid="wem-player"]')?.getBoundingClientRect();
      return source && player && player.width < 390 && source.y >= player.bottom;
    });
    assert.ok(await ui.player.evaluate((node, original) => node === original, player), `${name}: player stays mounted across resize`);
    assert.ok(await ui.controls.evaluate((node, original) => node === original, controls), `${name}: playback controls stay mounted across resize`);
    await ui.strip.getByRole('tab', { name: filename, exact: true, selected: true }).waitFor();
    await ui.duration.filter({ hasText: /^0:02$/ }).waitFor();
  } finally {
    await Promise.all([player.dispose(), controls.dispose()]);
  }
}

async function run(browser, rawUrl, spec) {
  const url = new URL(rawUrl);
  const name = `nsh-${browser.browserType().name()}-${spec.width}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(() => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', 'dark');
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = value => page.getByTestId(value);
    const sidebar = id('lawnforge-sidebar');
    const nav = id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await nav.waitFor();
    if (!await sidebar.isVisible()) await nav.click();
    await sidebar.getByRole('button', { name: 'WEM Audio', exact: true }).click();
    await sidebar.waitFor({ state: 'hidden' });
    const workspace = id('wem-workspace');
    const chooser = page.waitForEvent('filechooser');
    await workspace.getByTestId('wem-open').click();
    await (await chooser).setFiles(wavFixture());

    const cell = testId => workspace.getByTestId(testId);
    const ui = {
      scroll: cell('wem-scroll'), grid: cell('wem-loaded'),
      strip: cell('document-tab-strip'), tab: cell('document-tab-frame'),
      open: cell('wem-open-tab'), status: cell('wem-status'),
      source: cell('wem-source'), identity: cell('wem-source-identity'),
      metadata: cell('wem-source-metadata'),
      route: cell('wem-source-route'),
      player: cell('wem-player'), playerHeading: cell('wem-player-heading'),
      ended: cell('wem-ended'),
      wave: cell('wem-waveform'), now: cell('wem-now-playing'),
      controls: cell('wem-player-controls'), timeline: cell('wem-player-timeline'),
      play: cell('wem-play'), mute: cell('wem-mute'),
      volume: cell('wem-volume-control'), rate: cell('wem-rate'),
      seek: cell('wem-seek'), position: cell('wem-position'), duration: cell('wem-duration'),
      converter: cell('wem-converter'),
      format: workspace.getByTestId('wem-output-format').getByRole('combobox', { name: 'Output format', exact: true }),
      detail: cell('wem-target-detail'), encode: cell('wem-convert'),
      placeholder: cell('wem-output-placeholder'),
    };
    await ui.strip.getByRole('tab', { name: filename, exact: true, selected: true }).waitFor();
    await ui.duration.filter({ hasText: /^0:02$/ }).waitFor();
    await ui.identity.getByText(filename, { exact: true }).waitFor();
    await ui.metadata.getByText('Mono', { exact: true }).waitFor();
    await ui.metadata.getByText('16 kHz', { exact: true }).waitFor();
    await ui.placeholder.getByText('Output will appear here', { exact: true }).waitFor();
    assert.equal(clean(await ui.status.textContent()), 'Audio is ready to play or convert.', `${name}: loaded status`);
    assert.ok(await ui.open.and(ui.strip.getByRole('button', { name: 'Open files', exact: true })).isVisible(), `${name}: icon Open remains named`);
    await settle(page);
    try {
      await studioLayout(ui, spec, name);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), `${name}: no page horizontal overflow`);
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `wem-layout-${name}.png`), animations: 'disabled' });
    }
    await smokeControls(page, ui, spec, name);
    if (screenshots && spec.mode === 'phone') {
      await page.screenshot({ path: join(screenshots, `wem-layout-end-${name}.png`), animations: 'disabled' });
    }
    if (spec.width === 1440) await retainPlayerOnResize(page, ui, name);
    assert.deepEqual(errors, [], `${name}: no browser exceptions`);
    console.log(`${name}: WEM layout, playback and converter controls passed`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const spec of cases) await run(browser, nshUrl, spec);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
