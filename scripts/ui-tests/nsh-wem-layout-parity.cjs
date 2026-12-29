// LEGACY_UI_TEST_URL adds the Dioxus reference, or runs it on its own.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'tone.wav';
const cases = [
  { width: 1440, height: 960, frame: [24, 144, 1392, 753], tab: 260, mode: 'wide', lanes: [270, 802, 300], sideInset: 17, playerInset: 35, wave: 210 },
  { width: 1000, height: 900, frame: [12, 144, 976, 693], tab: 220, mode: 'wide', lanes: [210, 511, 235], sideInset: 14, playerInset: 21, wave: 198 },
  { width: 650, height: 900, frame: [12, 138, 626, 704], tab: 150, mode: 'paired', lanes: [373.33, 626, 242.67], sideInset: 14, playerInset: 21, wave: 198 },
  { width: 390, height: 844, frame: [12, 138, 366, 648], tab: 150, mode: 'phone', lanes: [366, 366, 366], sideInset: 14, playerInset: 21, wave: 135.53 },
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
const clean = text => text.replace(/[\u2066-\u2069]/g, '').trim();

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
    // The reference sidebar's CSS spring can outlive its open class.
    for (const animation of document.getAnimations()) {
      if (animation.playbackRate > 0 && Number.isFinite(animation.effect?.getComputedTiming().endTime)) animation.finish();
    }
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function referenceShellReady(page) {
  const ready = async () => {
    await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    await page.waitForFunction(() => {
      const bar = document.querySelector('.tk-appbar')?.getBoundingClientRect();
      return bar && Math.abs(bar.x - 12) < 1 && Math.abs(bar.y - 12) < 1
        && Math.abs(bar.width - (window.innerWidth - 24)) < 2;
    }, undefined, { timeout: 3500 });
  };
  try {
    await ready();
  } catch (error) {
    if (error.name !== 'TimeoutError') throw error;
    // Retry only a missing reference shell stylesheet, never its assertions.
    await page.reload();
    await ready();
  }
}

async function loadedLayout(ui, spec, name, legacy) {
  const [grid, strip, tab, open, source, player, converter, status] = await Promise.all([
    ui.grid, ui.strip, ui.tab, ui.open, ui.source, ui.player, ui.converter, ui.status,
  ].map(box));
  const [x, y, width, legacyHeight] = spec.frame;
  rect(strip, [x, y - 44, width, 34], `${name}: tab strip`);
  rect(tab, [strip.x + 8, strip.y, spec.tab, 33], `${name}: selected tab`);
  rect(open, [right(tab) + 4, strip.y + 1, 30, 30], `${name}: Open icon`);
  near(grid.x, x, `${name}: loaded grid left edge`);
  near(grid.y, y, `${name}: loaded grid top`);
  near(grid.width, width, `${name}: loaded grid width`);
  if (legacy || spec.mode === 'wide') near(grid.height, legacyHeight, `${name}: loaded grid height`);
  near(source.width, spec.lanes[0], `${name}: source column width`);
  near(player.width, spec.lanes[1], `${name}: player column width`);
  near(converter.width, spec.lanes[2], `${name}: converter column width`);
  near(source.x, grid.x, `${name}: source starts at grid left`);

  if (spec.mode === 'wide') {
    rect(source, [grid.x, grid.y, spec.lanes[0], grid.height], `${name}: desktop source`);
    rect(player, [right(source) + 10, grid.y, spec.lanes[1], grid.height], `${name}: desktop player`);
    rect(converter, [right(player) + 10, grid.y, spec.lanes[2], grid.height], `${name}: desktop converter`);
  } else if (spec.mode === 'paired') {
    near(player.x, grid.x, `${name}: player spans top row`);
    near(player.y, grid.y, `${name}: player comes first at medium width`);
    near(player.height, 390, `${name}: player has a full medium-height viewport`, 2);
    near(source.y, bottom(player) + 10, `${name}: source follows player`);
    near(converter.x, right(source) + 10, `${name}: converter sits alongside source`);
    near(converter.y, source.y, `${name}: source and converter share a row`);
    near(converter.height, source.height, `${name}: lower cards share the same height`);
  } else {
    near(source.y, grid.y, `${name}: source comes first on phone`);
    near(player.x, grid.x, `${name}: full-width player on phone`);
    near(converter.x, grid.x, `${name}: full-width converter on phone`);
    near(player.y, bottom(source) + 10, `${name}: player follows source`);
    near(converter.y, bottom(player) + 10, `${name}: converter follows player`);
    near(player.height, 350, `${name}: phone player viewport`);
    assert.ok(source.height >= 329 && converter.height >= 329, `${name}: phone side panels remain usable`);
  }
  near(right(converter), right(grid), `${name}: converter meets right edge`);
  const statusY = legacy || spec.mode === 'wide' ? bottom(grid) + 10 : Math.max(bottom(source), bottom(player), bottom(converter)) + 10;
  rect(status, [grid.x, statusY, grid.width, 29], `${name}: real status footer`);

  const [identity, sourceMark, metadata, route, select, detail, encode, placeholder] = await Promise.all([
    ui.identity, ui.sourceMark, ui.metadata, ui.route, ui.format, ui.detail, ui.encode, ui.placeholder,
  ].map(box));
  near(identity.x, source.x + spec.sideInset, `${name}: source identity inset`);
  near(identity.y, source.y + 54 + spec.sideInset, `${name}: identity below source heading`);
  near(identity.width, source.width - 2 * spec.sideInset, `${name}: identity fills source interior`);
  near(identity.height, 61, `${name}: source identity card height`);
  near(sourceMark.width, 44, `${name}: source file badge width`);
  near(sourceMark.height, 44, `${name}: source file badge height`);
  near(metadata.x, identity.x, `${name}: metadata aligns to identity`);
  near(metadata.y, bottom(identity) + 14, `${name}: metadata follows identity`);
  near(metadata.height, 140, `${name}: four metadata rows`);
  near(route.x, identity.x, `${name}: route badge alignment`);
  near(route.width, identity.width, `${name}: route spans source panel`);
  assert.ok(route.y >= bottom(metadata) - 1, `${name}: route follows source metadata`);

  near(select.x, converter.x + spec.sideInset, `${name}: output select inset`);
  near(select.width, converter.width - 2 * spec.sideInset, `${name}: output select fills converter`);
  near(select.height, 42, `${name}: output select height`);
  // Legacy Chromium/WebKit captions differ by two pixels; the native layout
  // uses explicit font metrics, rather than carrying a browser branch.
  near(select.y, converter.y + 74 + spec.sideInset, `${name}: output format vertical placement`, 3);
  near(detail.y, bottom(select) + 10, `${name}: output detail follows the select`);
  assert.ok(detail.height >= 42, `${name}: output detail has its reserved space`);
  rect(encode, [select.x, bottom(detail) + 14, select.width, 40], `${name}: convert action`, 2);
  rect(placeholder, [encode.x, bottom(encode) + 13, encode.width, 72], `${name}: empty output card`, 2);

  if (screenshots) console.log(`${name}: ${JSON.stringify({ grid, source, player, converter, status, select })}`);
}

async function studioLayout(ui, spec, name) {
  const [grid, strip, tab, add, player, heading, now, wave, controls, timeline, play, seek, volume,
    mute, rate, source, identity, metadata, route, converter, select, detail, encode, placeholder, status] =
    await Promise.all([ui.grid, ui.strip, ui.tab, ui.open, ui.player, ui.playerHeading, ui.now, ui.wave, ui.controls,
      ui.timeline, ui.play, ui.seek, ui.volume, ui.mute, ui.rate, ui.source, ui.identity, ui.metadata, ui.route,
      ui.converter, ui.format, ui.detail, ui.encode, ui.placeholder, ui.status].map(box));
  const [x,y,w] = spec.frame;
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

async function playerLayout(ui, spec, name) {
  const [player, heading, wave, now, controls, timeline, play, seek, mute, rate] = await Promise.all([
    ui.player, ui.playerHeading, ui.wave, ui.now, ui.controls, ui.timeline, ui.play, ui.seek, ui.mute, ui.rate,
  ].map(box));
  const phone = spec.mode === 'phone';
  const width = player.width - 2 * spec.playerInset;
  near(heading.x, player.x + 21, `${name}: player heading inset`);
  near(heading.y, player.y + 19, `${name}: player heading top`);
  near(wave.x, player.x + spec.playerInset, `${name}: waveform inset`);
  near(wave.width, width, `${name}: waveform spans player`);
  near(wave.height, spec.wave, `${name}: waveform height`, 2);
  rect(now, [wave.x, bottom(wave) + 22, width, 36], `${name}: now-playing line`);
  rect(controls, [wave.x, bottom(now) + 11, width, phone ? 74 : 50], `${name}: player controls`, 2);
  rect(play, [controls.x + 9, play.y, 36, 36], `${name}: Play button`);
  rect(mute, [mute.x, play.y, 36, 36], `${name}: mute button`);
  rect(rate, [right(controls) - 51, play.y, 42, 36], `${name}: rate button`);
  near(timeline.height, 36, `${name}: timeline height`);
  if (phone) {
    rect(timeline, [controls.x + 9, controls.y + 9, controls.width - 18, 36], `${name}: phone seek row`, 2);
    near(play.y, bottom(timeline) + 4, `${name}: phone transport is the second row`, 2);
    near(rate.x - right(mute), 4, `${name}: phone mute and rate remain adjacent`);
    assert.equal(await ui.volume.isVisible(), false, `${name}: hide only the volume slider on phone`);
  } else {
    const gap = Math.max(10, Math.min(spec.width * 0.014, 18));
    near(timeline.x, right(play) + gap, `${name}: seek follows transport`);
    near(timeline.y, play.y, `${name}: wide transport shares one row`);
    near(mute.x - right(timeline), gap, `${name}: audio controls follow timeline`);
    const volume = await box(ui.volume);
    rect(volume, [right(mute) + 4, mute.y, 62, 36], `${name}: volume control`);
    near(rate.x - right(volume), 4, `${name}: rate follows volume`);
  }
  near(seek.x, timeline.x + (phone ? 40 : 46), `${name}: seek follows current time`);
  near(seek.width, timeline.width - (phone ? 80 : 92), `${name}: seek expands between time labels`);
  assert.ok(bottom(controls) < bottom(player), `${name}: transport is not clipped by player panel`);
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

async function smokeControls(page, ui, spec, name, legacy) {
  const play = legacy ? '播放' : 'Play';
  const pause = legacy ? '暂停' : 'Pause';
  const action = (locator, label) => locator.and(ui.controls.getByRole('button', { name: label, exact: true }));
  const activate = (locator, label) => legacy ? action(locator, label).press('Space') : action(locator, label).click();
  const time = value => ui.position.filter({ hasText: new RegExp(`^${value}$`) }).waitFor();
  if (!legacy) {
    await reachable(ui.route, ui.scroll, `${name}: source format route`, false);
    const [route, source] = await Promise.all([box(ui.route), box(ui.source)]);
    assert.ok(route.y >= source.y - 1 && bottom(route) <= bottom(source) + 1, `${name}: source route can scroll fully into its panel`);
    await reachable(ui.play, ui.scroll, `${name}: Play`);
    await reachable(ui.mute, ui.scroll, `${name}: mute`);
  }
  // Use the pointer in NSH, where the phone footer no longer occupies part
  // of the button row. Play silently during the test.
  await activate(ui.mute, legacy ? '静音' : 'Mute');
  await action(ui.mute, legacy ? '取消静音' : 'Unmute').waitFor();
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
    await ui.ended.filter({ hasText: legacy ? /^已结束$/ : /^Ended$/ }).waitFor();
    await time('0:02');
    await activate(ui.play, play);
    await action(ui.play, pause).waitFor();
    await time('0:00');
    await activate(ui.play, pause);
  }

  await reachable(ui.format, ui.scroll, `${name}: output selector`);
  if (!legacy) {
    const field = await ui.format.evaluate(node => {
      const css = getComputedStyle(node);
      return [node.offsetHeight, css.borderRadius, css.backgroundColor, css.boxShadow, css.backdropFilter];
    });
    assert.deepEqual(field, [42, '12px', 'rgb(31, 32, 35)', 'none', 'none'],
      `${name}: opaque format selector without inset lighting`);
  }
  await ui.format.click();
  const option = page.getByRole('option', { name: 'PCM WEM', exact: true });
  await option.waitFor();
  if (legacy) await ui.format.press('Escape'); // WebKit does not focus a button merely by clicking it.
  else {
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
  }
  await option.waitFor({ state: 'hidden' });
  await reachable(ui.encode, ui.scroll, `${name}: convert button`);
  if (!legacy) {
    await reachable(ui.status, ui.scroll, `${name}: footer status`, false);
    if (spec.mode === 'phone') assert.ok(await ui.scroll.evaluate(node => node.scrollTop > 0), `${name}: phone outer workspace actually scrolls`);
  }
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

async function run(browser, rawUrl, legacy, spec) {
  const url = new URL(rawUrl);
  const name = `${legacy ? 'legacy' : 'nsh'}-${browser.browserType().name()}-${spec.width}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(() => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', 'dark');
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = value => page.getByTestId(value);
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const nav = legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle');
    await page.goto(url.href);
    if (legacy) await referenceShellReady(page);
    await nav.waitFor();
    if (!await sidebar.isVisible()) await nav.click();
    await sidebar.getByRole('button', { name: 'WEM Audio', exact: true }).click();
    if (legacy && await sidebar.isVisible()) await nav.click();
    await sidebar.waitFor({ state: 'hidden' });
    const workspace = legacy ? page.locator('.wem-page-host') : id('wem-workspace');
    if (legacy) await workspace.locator('.wem-empty-workspace .wem-file-input').setInputFiles(wavFixture());
    else {
      const chooser = page.waitForEvent('filechooser');
      await workspace.getByTestId('wem-open').click();
      await (await chooser).setFiles(wavFixture());
    }

    const cell = (old, modern) => legacy ? workspace.locator(old) : workspace.getByTestId(modern);
    const ui = {
      scroll: cell('.wem-page', 'wem-scroll'), grid: cell('.wem-workspace', 'wem-loaded'),
      strip: cell('.wem-tab-strip', 'document-tab-strip'), tab: cell('.wem-tab', 'document-tab-frame'),
      open: cell('.wem-tab-add', 'wem-open-tab'), status: cell('.wem-status', 'wem-status'),
      source: cell('.wem-source-panel', 'wem-source'), identity: cell('.wem-source-identity', 'wem-source-identity'),
      sourceMark: cell('.wem-source-icon', 'wem-source-mark'), metadata: cell('.wem-metadata', 'wem-source-metadata'),
      route: cell('.wem-route-summary', 'wem-source-route'),
      player: cell('.wem-player-panel', 'wem-player'), playerHeading: cell('.wem-player-heading', 'wem-player-heading'),
      ended: cell('.wem-player-state-label', 'wem-ended'),
      wave: cell('.wem-waveform', 'wem-waveform'), now: cell('.wem-now-playing', 'wem-now-playing'),
      controls: cell('.wem-player-controls', 'wem-player-controls'), timeline: cell('.wem-player-timeline', 'wem-player-timeline'),
      play: cell('.wem-play-button', 'wem-play'), mute: cell('.wem-volume-button', 'wem-mute'),
      volume: cell('.wem-volume-control', 'wem-volume-control'), rate: cell('.wem-rate-button', 'wem-rate'),
      seek: cell('.wem-seek-input', 'wem-seek'), position: cell('.wem-current-time', 'wem-position'), duration: cell('.wem-duration-time', 'wem-duration'),
      converter: cell('.wem-convert-panel', 'wem-converter'),
      format: legacy ? workspace.locator('.wem-select-trigger')
        : workspace.getByTestId('wem-output-format').getByRole('combobox', { name: 'Output format', exact: true }),
      detail: cell('.wem-target-detail', 'wem-target-detail'), encode: cell('.wem-convert-button', 'wem-convert'),
      placeholder: cell('.wem-output-placeholder', 'wem-output-placeholder'),
    };
    await ui.strip.getByRole('tab', { name: filename, exact: true, selected: true }).waitFor();
    await ui.duration.filter({ hasText: /^0:02$/ }).waitFor();
    await ui.identity.getByText(filename, { exact: true }).waitFor();
    await ui.metadata.getByText(legacy ? '单声道' : 'Mono', { exact: true }).waitFor();
    await ui.metadata.getByText('16 kHz', { exact: true }).waitFor();
    await ui.placeholder.getByText(legacy ? '输出将在这里出现' : 'Output will appear here', { exact: true }).waitFor();
    assert.equal(clean(await ui.status.textContent()), legacy ? '音频已就绪，可以播放或转换。' : 'Audio is ready to play or convert.', `${name}: loaded status`);
    if (legacy) assert.equal(await ui.open.getAttribute('aria-label'), '添加音频');
    else assert.ok(await ui.open.and(ui.strip.getByRole('button', { name: 'Open files', exact: true })).isVisible(), `${name}: icon Open remains named`);
    await settle(page);
    try {
      if (legacy) {
        await loadedLayout(ui, spec, name, legacy);
        await playerLayout(ui, spec, name);
      } else await studioLayout(ui, spec, name);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), `${name}: no page horizontal overflow`);
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `wem-layout-${name}.png`), animations: 'disabled' });
    }
    await smokeControls(page, ui, spec, name, legacy);
    if (screenshots && spec.mode === 'phone') {
      await page.screenshot({ path: join(screenshots, `wem-layout-end-${name}.png`), animations: 'disabled' });
    }
    if (!legacy && spec.width === 1440) await retainPlayerOnResize(page, ui, name);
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
      for (const [url, legacy] of [[legacyUrl, true], [nshUrl, false]]) {
        if (url) for (const spec of cases) await run(browser, url, legacy, spec);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
