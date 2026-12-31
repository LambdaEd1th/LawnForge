const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const fixtures = require('./fixtures/wem-live-tones.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const audioDir = process.env.NSH_AUDIO_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-audio-fixtures');

function installProbes() {
  // A read advances AnalyserNode's smoothing. Reactive progress updates
  // must not take a second sample of a frame already read by the meter.
  const frames = new WeakMap();
  const samples = window.__wemTestSamples = { reads: 0, duplicates: 0 };
  const read = AnalyserNode.prototype.getByteFrequencyData;
  AnalyserNode.prototype.getByteFrequencyData = function (...args) {
    const frame = document.timeline.currentTime;
    if (frame != null && frames.get(this) === frame) samples.duplicates++;
    frames.set(this, frame);
    samples.reads++;
    return Reflect.apply(read, this, args);
  };

  // These media elements are detached. Observe their native state without
  // keeping any of them (or their Blob URLs) alive after a tab closes.
  const playheads = new WeakMap();
  const media = [];
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function (...args) {
    if (!playheads.has(this)) media.push(new WeakRef(this));
    playheads.set(this, this.currentTime);
    return Reflect.apply(play, this, args);
  };
  window.__wemTestMedia = () => {
    let running = 0;
    let clock = null;
    for (const ref of media) {
      const element = ref.deref();
      if (!element || element.paused || element.ended) continue;
      running++;
      clock = { from: playheads.get(element), now: element.currentTime, seeking: element.seeking };
    }
    return { running, starts: media.length, clock };
  };

  // Only read the player's actual transparent Canvas. Its CSS glow sits on
  // a separate layer, so it cannot make an idle spectrum look live.
  window.__wemTestWave = () => {
    const host = document.querySelector('[data-testid="wem-waveform-canvas"]');
    const canvas = host instanceof HTMLCanvasElement ? host : host?.querySelector('canvas');
    if (!canvas || !canvas.width || !canvas.height) return null;
    const { width, height } = canvas.getBoundingClientRect();
    if (width < 300 || height < 100) return null;
    const context = canvas.getContext('2d');
    if (!context) return null;
    const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
    const count = 56;
    const gap = Math.min(8, Math.max(1.5, width / 185));
    const bar = Math.min(10, Math.max(1.5, (width - (count - 1) * gap) / count));
    const origin = (width - (count * bar + (count - 1) * gap)) / 2;
    const bands = Array.from({ length: count }, (_, index) => {
      const sample = origin + index * (bar + gap) + bar / 2;
      const x = Math.floor(sample * canvas.width / width);
      let span = 0;
      for (let y = 0; y < canvas.height; y++) {
        if (pixels[(y * canvas.width + x) * 4 + 3] > 95) span++;
      }
      return Math.round(span * height / canvas.height);
    });
    const peak = Math.max(...bands);
    if (peak < 4 || bands.filter(height => height >= 4).length < 8) return null;
    return { bands, peak, band: bands.indexOf(peak) };
  };
}

async function waveUntil(page, phase, idle, label) {
  let handle;
  try {
    await page.evaluate(() => {
      window.__wemTestPeakDuringPlayback = { samples: 0, peak: 0, band: null };
      window.__wemTestSettledIdle = { bands: null, count: 0 };
    });
    if (phase === 'low' || phase === 'high') {
      // WebKit can fire "playing" before the audio device starts. Start the
      // spectrum check once this playback has advanced past its seek point.
      await page.waitForFunction(() => {
        const { running, clock } = window.__wemTestMedia();
        return running === 1 && !clock.seeking && clock.now > clock.from;
      });
    }
    handle = await page.waitForFunction(({ phase, idle }) => {
      const sample = window.__wemTestWave();
      if (!sample) return false;
      if (phase === 'ready') return sample;
      if (phase === 'idle') {
        // Snapping the antialiased canvas to backing pixels can move a band
        // edge by a pixel on each side; match the idle envelope, not a hash.
        const nearIdle = Math.abs(sample.peak - idle.peak) <= 2
          && sample.bands.every((height, i) => Math.abs(height - idle.bands[i]) <= 3)
          && window.__wemTestMedia().running === 0;
        const settled = window.__wemTestSettledIdle;
        if (!nearIdle) {
          Object.assign(settled, { bands: null, count: 0 });
          return false;
        }
        const unchanged = settled.bands?.every((height, i) => Math.abs(height - sample.bands[i]) <= 1);
        Object.assign(settled, { bands: sample.bands, count: unchanged ? settled.count + 1 : 1 });
        return settled.count >= 3 && sample;
      }
      if (!document.querySelector('[data-testid="wem-playing"]') || window.__wemTestMedia().running !== 1) return false;
      const observed = window.__wemTestPeakDuringPlayback;
      observed.samples++;
      if (sample.peak > observed.peak) Object.assign(observed, { peak: sample.peak, band: sample.band });
      if (sample.peak < idle.peak + Math.max(8, idle.peak * 0.30)) return false;
      const low = Math.max(...sample.bands.slice(0, 12));
      const high = Math.max(...sample.bands.slice(12));
      return (phase === 'low' ? low >= high + 6 : high >= low + 6) && sample;
    }, { phase, idle }, { polling: 50, timeout: phase === 'ready' ? 6000 : 4200 });
    return await handle.jsonValue();
  } catch (error) {
    const observed = await page.evaluate(() => ({
      wave: window.__wemTestWave(), media: window.__wemTestMedia(),
      whilePlaying: window.__wemTestPeakDuringPlayback,
      time: document.querySelector('[data-testid="wem-position"]')?.textContent,
    }));
    throw new Error(`${label}: WEM canvas did not reach ${phase} state (idle peak: ${idle?.peak ?? 'n/a'}): ${JSON.stringify(observed)}`, { cause: error });
  } finally {
    await handle?.dispose();
  }
}

function transport(page) {
  const workspace = page.getByTestId('wem-workspace');
  const id = key => workspace.getByTestId(key);
  const named = (key, label) => id(key).and(workspace.getByRole('button', { name: label, exact: true }));
  const select = name => workspace.getByRole('tab', { name, exact: true });
  const chosen = name => workspace.getByRole('tab', { name, exact: true, selected: true });
  const close = name => workspace.getByRole('button', { name: `Close ${name}`, exact: true });
  return { workspace, id, named, select, chosen, close };
}

async function open(page, ui, fixture, first) {
  const pick = page.waitForEvent('filechooser');
  await ui.id(first ? 'wem-open' : 'wem-open-tab').click();
  await (await pick).setFiles({ name: fixture.name, mimeType: fixture.mimeType, buffer: fixture.buffer });
  await ui.chosen(fixture.name).waitFor();
  const ready = ui.id('wem-ready');
  await ready.or(ui.id('wem-unavailable')).waitFor();
  const advertised = await page.evaluate(codec => document.createElement('audio').canPlayType(codec), fixture.codec);
  if (await ready.isVisible()) {
    await ui.id('wem-duration').filter({ hasText: /^0:04$/ }).waitFor();
    return { ready: true, advertised };
  }
  assert.equal(advertised, '', `${fixture.label}: advertised support but the app could not preview the fixture`);
  await ui.close(fixture.name).click();
  await ui.select(fixture.name).waitFor({ state: 'detached' });
  return { ready: false, advertised };
}

async function seek(page, ui, portion, time) {
  const track = await ui.id('wem-seek').boundingBox();
  assert.ok(track && track.width > 80, 'seek track is visible and has a usable range');
  await page.mouse.click(track.x + track.width * portion, track.y + track.height / 2);
  await ui.id('wem-position').filter({ hasText: new RegExp(`^${time}$`) }).waitFor();
}

async function play(ui) {
  await ui.named('wem-play', 'Play').click();
  await ui.id('wem-playing').waitFor();
}

async function pause(ui) {
  await ui.named('wem-play', 'Pause').click();
  await ui.named('wem-play', 'Play').waitFor();
}

async function exerciseFormat(page, ui, fixture, name) {
  const label = `${name} ${fixture.label}`;
  const idle = await waveUntil(page, 'ready', null, label);
  // Silence the output, not the analyser. The soundtrack still has to
  // change the real spectrum when its output volume is zero.
  await ui.named('wem-mute', 'Mute').click();
  await ui.named('wem-mute', 'Unmute').waitFor();
  await play(ui);
  const low = await waveUntil(page, 'low', idle, label);
  await pause(ui);
  await waveUntil(page, 'idle', idle, `${label} after pause`);
  const pausedReads = await page.evaluate(() => window.__wemTestSamples.reads);

  // Seek into the second 2300 Hz tone while paused. A seek alone must not
  // restart playback or send the paused waveform into its playing state.
  await seek(page, ui, 0.60, '0:02');
  await waveUntil(page, 'idle', idle, `${label} after paused seek`);
  assert.equal(await page.evaluate(() => window.__wemTestSamples.reads), pausedReads,
    `${label}: a paused seek must not advance the analyser`);
  await play(ui);
  const high = await waveUntil(page, 'high', idle, `${label} after seek`);
  assert.ok(high.band > low.band + 3, `${label}: actual peak moves after seeking (${low.band} → ${high.band})`);
  await pause(ui);
  await waveUntil(page, 'idle', idle, `${label} after second pause`);
  console.log(`${label}: mute-safe live spectrum ${low.band} → ${high.band}, paused canvas stable`);
  return { ...fixture, idle };
}

async function checkIndependentTabs(page, ui, [first, second], name) {
  // Leave the two sessions with different time and mute values.
  await seek(page, ui, 0.60, '0:02');
  await ui.named('wem-mute', 'Unmute').click();
  await ui.named('wem-mute', 'Mute').waitFor();
  await ui.select(first.name).click();
  await ui.chosen(first.name).waitFor();
  await ui.named('wem-mute', 'Unmute').waitFor();
  await seek(page, ui, 0.05, '0:00');
  await play(ui);
  await waveUntil(page, 'low', first.idle, `${name} before switching active playback`);

  await ui.select(second.name).click();
  await ui.chosen(second.name).waitFor();
  await ui.named('wem-play', 'Play').waitFor();
  await ui.named('wem-mute', 'Mute').waitFor();
  await ui.id('wem-position').filter({ hasText: /^0:02$/ }).waitFor();
  await waveUntil(page, 'idle', second.idle, `${name} after switching away from playing tab`);

  // Save the first tab's actual paused position after the switch, not a
  // wall-clock estimate of how long the click took to complete.
  await ui.select(first.name).click();
  await ui.chosen(first.name).waitFor();
  await ui.named('wem-play', 'Play').waitFor();
  const previous = (await ui.id('wem-position').textContent()).trim();
  await ui.select(second.name).click();
  await ui.chosen(second.name).waitFor();
  await ui.named('wem-mute', 'Mute').click();
  await play(ui);
  await waveUntil(page, 'high', second.idle, `${name} before closing active playing tab`);
  await ui.close(second.name).click();
  await ui.select(second.name).waitFor({ state: 'detached' });
  await ui.chosen(first.name).waitFor();
  await ui.named('wem-mute', 'Unmute').waitFor();
  await ui.named('wem-play', 'Play').waitFor();
  assert.equal((await ui.id('wem-position').textContent()).trim(), previous, `${name}: closing another tab retains the paused playhead`);
  await waveUntil(page, 'idle', first.idle, `${name} after closing active tab`);
  await ui.close(first.name).click();
  await ui.id('wem-open').waitFor();
  assert.deepEqual(await page.evaluate(() => window.__wemTestMedia()), { running: 0, starts: 2, clock: null },
    `${name}: each tab reuses its playback element and none are playing after close`);
}

async function checkCompletion(page, ui, fixture, name) {
  assert.ok((await open(page, ui, fixture, true)).ready);
  const idle = await waveUntil(page, 'ready', null, name);
  await ui.named('wem-mute', 'Mute').click();
  // Leave margin on both sides of the 3–4 s display bucket: the
  // thumb's insets can offset the pointer-to-time mapping slightly.
  await seek(page, ui, 0.80, '0:03');
  await play(ui);
  await ui.id('wem-ended').filter({ hasText: /^Ended$/ }).waitFor();
  await ui.id('wem-position').filter({ hasText: /^0:04$/ }).waitFor();
  await waveUntil(page, 'idle', idle, `${name} after natural completion`);

  await play(ui);
  await waveUntil(page, 'low', idle, `${name} replay from the beginning`);
  await pause(ui);
  await ui.id('wem-paused').waitFor();
  assert.equal(await ui.id('wem-ended').count(), 0, `${name}: replay clears the ended state`);
  await ui.close(fixture.name).click();
  await ui.id('wem-open').waitFor();
  console.log(`${name}: natural finish settles the meter and replay starts from the beginning`);
}

async function checkWemContainers(page, ui, name) {
  for (const [filename, codec] of [
    ['two-tone-pcm.wem', 'PCM'],
    ['two-tone-ptadpcm.wem', 'Wwise PTADPCM'],
    ['two-tone-ima.wem', 'Wwise IMA ADPCM'],
    ['two-tone-opus.wem', 'Wwise Opus'],
  ]) {
    const fixture = { name: filename, mimeType: 'application/octet-stream', label: codec + ' WEM',
      codec: 'audio/wav', buffer: await readFile(resolve(audioDir, filename)) };
    assert.ok((await open(page, ui, fixture, true)).ready, name + ': WEM must decode to playable PCM');
    await ui.id('wem-source-metadata').getByText(codec, { exact: true }).waitFor();
    await exerciseFormat(page, ui, fixture, name);
    await ui.close(filename).click();
    await ui.id('wem-open').waitFor();
  }
}

async function check(engine) {
  const name = engine.name();
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 },
      locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce', deviceScaleFactor: 1 });
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(installProbes);
    await page.addInitScript(() => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', 'dark');
    });
    await page.goto(url);
    const nav = page.getByTestId('lawnforge-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'WEM Audio', exact: true }).click();
    const ui = transport(page);
    const sessions = [];
    for (const fixture of fixtures) {
      const outcome = await open(page, ui, fixture, sessions.length === 0);
      if (!outcome.ready) {
        console.log(`${name} ${fixture.label}: system decoder unavailable; visible playback fallback confirmed`);
        continue;
      }
      await page.evaluate(async () => {
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      });
      sessions.push(await exerciseFormat(page, ui, fixture, name));
    }
    if (name === 'chromium' || process.platform === 'darwin') {
      assert.ok(sessions.length, `${name}: at least one compressed fixture must play on a capable browser`);
    }
    if (sessions.length === 1) {
      const repeat = { ...sessions[0], name: `independent-${sessions[0].name}` };
      assert.ok((await open(page, ui, repeat, false)).ready, `${name}: independent playback session`);
      sessions.push(await exerciseFormat(page, ui, repeat, `${name} independent`));
    }
    if (sessions.length === 2) {
      await checkIndependentTabs(page, ui, sessions, name);
      console.log(`${name}: switching and closing playing tabs preserves separate state and stops all playback`);
      await checkCompletion(page, ui, sessions[0], name);
    }
    await checkWemContainers(page, ui, name);
    const measured = await page.evaluate(() => window.__wemTestSamples);
    assert.ok(measured.reads > 0, `${name}: live Web Audio analyser was used`);
    assert.equal(measured.duplicates, 0, `${name}: at most one analyser read per display frame`);

    // Exercise the same trailing PCM windows as the desktop player. Keep
    // the real audio clock, but simulate a browser without analyser support.
    await page.evaluate(() => {
      AudioContext.prototype.createAnalyser = () => { throw new DOMException('Unavailable', 'NotSupportedError'); };
    });
    await checkWemContainers(page, ui, `${name} PCM fallback`);
    assert.equal(await page.evaluate(() => window.__wemTestSamples.reads), measured.reads,
      `${name}: decoded WEM follows playback without Web Audio analysis`);
    assert.deepEqual(errors, [], `${name}: no uncaught browser audio errors`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await check(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
