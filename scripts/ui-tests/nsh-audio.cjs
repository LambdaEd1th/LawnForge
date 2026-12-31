const assert = require('node:assert/strict');
const { access, readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { png, readPng } = require('./rsb/images.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const sampleRate = 16_000;
const MOD = process.platform === 'darwin' ? 'Meta' : 'Control';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const fixtureDir = process.env.NSH_AUDIO_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-audio-fixtures');

function tone(frequency, seconds) {
  const frames = sampleRate * seconds;
  const wave = Buffer.alloc(44 + 2 * frames);
  wave.write('RIFF');
  wave.writeUInt32LE(wave.length - 8, 4);
  wave.write('WAVEfmt ', 8);
  wave.writeUInt32LE(16, 16);
  wave.writeUInt16LE(1, 20);
  wave.writeUInt16LE(1, 22);
  wave.writeUInt32LE(sampleRate, 24);
  wave.writeUInt32LE(2 * sampleRate, 28);
  wave.writeUInt16LE(2, 32);
  wave.writeUInt16LE(16, 34);
  wave.write('data', 36);
  wave.writeUInt32LE(wave.length - 44, 40);
  for (let i = 0; i < frames; i++) {
    wave.writeInt16LE(Math.trunc(5000 * Math.sin(i * 2 * Math.PI * frequency / sampleRate)), 44 + 2 * i);
  }
  return wave;
}

function controls(page, engine) {
  const id = name => page.getByTestId(name);
  const button = (scope, name) => scope.getByRole('button', { name, exact: true });
  const route = async name => {
    const sidebar = id('lawnforge-sidebar');
    const toggle = id('lawnforge-nav-toggle');
    // Wait for the Web shell before testing whether the sidebar opened
    // automatically at the current width.
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await button(sidebar, name).click();
  };
  const pick = async (trigger, name, buffer) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles({ name, buffer, mimeType: 'application/octet-stream' });
  };
  const download = async (trigger, name) => {
    const pending = page.waitForEvent('download');
    await trigger.click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    return readFile(await file.path());
  };
  const select = async (label, value) => {
    await page.getByRole('combobox', { name: label, exact: true }).click();
    await page.getByRole('option', { name: value, exact: true }).click();
  };
  const capture = async name => {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${engine}-${name}.png`) });
  };
  return { id, button, route, pick, download, select, capture };
}

async function wem(page, h) {
  await h.route('WEM Audio');
  await wemEmptyMotion(page, h);
  await wemEmptyLayout(page, h);
  const wav = tone(440, 5);
  await h.pick(h.id('wem-open'), 'tone.wav', wav);
  await h.id('wem-ready').waitFor();
  assert.equal(await h.id('wem-duration').innerText(), '0:05');
  const transport = page.getByRole('group', { name: '音频播放控制', exact: true });
  const sound = page.getByRole('slider', { name: '音量', exact: true });
  const mute = h.id('wem-mute');
  const play = h.id('wem-play');
  const volumeIs = async value => sound.and(page.locator('[aria-valuenow="' + value + '"]')).waitFor();
  const muteIs = async label => mute.and(page.getByRole('button', { name: label, exact: true })).waitFor();
  await transport.press('m');
  await muteIs('取消静音');
  await volumeIs(100); // A mute toggle doesn't move the volume slider.
  await transport.press('k');
  await h.id('wem-playing').waitFor();
  const position = h.id('wem-position');
  await position.filter({ hasText: '0:01' }).waitFor();
  await h.id('wem-rate').click();
  assert.match(await h.id('wem-rate').innerText(), /1\.25/);
  assert.equal(await h.id('wem-rate').getAttribute('aria-label'), '播放速度 1.25×');
  await h.route('PAK Archive');
  await h.route('WEM Audio');
  await h.id('wem-paused').waitFor();
  const at = text => position.filter({ hasText: new RegExp(`^${text}$`) }).waitFor();
  await transport.press('End');
  await at('0:05');
  await transport.press('ArrowLeft');
  await at('0:00');
  await transport.press('ArrowRight');
  await at('0:05');
  await transport.press('Home');
  await at('0:00');
  await h.id('wem-forward').click();
  await at('0:05');
  await h.id('wem-backward').click();
  await at('0:00');
  const seek = h.id('wem-seek');
  // Seek while paused, so the retained position is independent of clocks.
  // Use local track coordinates: returning from another tool can still be
  // animating the workspace, so a screen-space bounding box may be scaled.
  await seek.scrollIntoViewIfNeeded();
  const track = await seek.evaluate(element => ({ width: element.clientWidth, height: element.clientHeight }));
  assert.ok(track.width > 30);
  await seek.click({ position: { x: 0.74 * track.width, y: track.height / 2 } });
  await at('0:03');

  // Stock slider keys must not fall through to the transport. Zero mutes;
  // switching mute off restores the most recent nonzero level for this tab.
  await sound.press('End');
  await sound.press('ArrowLeft');
  await volumeIs(99);
  await sound.press('Home');
  await volumeIs(0);
  await muteIs('取消静音');
  await at('0:03');
  await transport.press('m');
  await muteIs('静音');
  await volumeIs(99);
  await mute.press('Space');
  await muteIs('取消静音');
  assert.equal(await play.getAttribute('aria-label'), '播放', 'Space on the mute button must not play audio');
  await volumeIs(99);

  const format = page.getByRole('combobox', { name: '输出格式', exact: true });
  const selectedFormat = name => format.getByText(name, { exact: true });
  await selectedFormat('自动（PCM WEM）').waitFor();
  await format.press('ArrowDown');
  await page.getByRole('option', { name: '自动（PCM WEM）', exact: true, selected: true }).waitFor();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await selectedFormat('PCM WEM').waitFor();

  // Pause only this conversion's worker dispatch so the busy state is
  // observable even when encoding this tiny fixture is nearly instant.
  await page.evaluate(() => {
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...args) {
      if (message?.request?.kind !== 'convert') return post.call(this, message, ...args);
      Worker.prototype.postMessage = post;
      window.releaseWemConversion = () => post.call(this, message, ...args);
    };
  });
  await h.id('wem-convert').click();
  await page.waitForFunction(() => typeof window.releaseWemConversion === 'function');
  assert.ok(await format.isDisabled(), 'output selection is unavailable while encoding');
  assert.equal(await format.getAttribute('aria-expanded'), 'false');
  await page.evaluate(() => { window.releaseWemConversion(); delete window.releaseWemConversion; });
  const wire = await h.download(h.id('wem-save'), 'tone.wem');
  assert.equal(wire.subarray(0, 4).toString(), 'RIFF');
  assert.equal(wire.subarray(8, 12).toString(), 'WAVE');
  assert.ok(await format.isEnabled(), 'output selection is restored after encoding');
  await format.press('Enter');
  const adpcm = page.getByRole('option', { name: 'PTADPCM WEM', exact: true });
  await adpcm.waitFor();
  await page.getByRole('option', { name: 'IMA ADPCM WEM', exact: true }).waitFor();
  await page.getByRole('option', { name: 'Opus WEM', exact: true }).waitFor();
  await h.capture('wem-codec-menu');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Escape');
  await adpcm.waitFor({ state: 'hidden' });
  assert.ok(await selectedFormat('PCM WEM').isVisible());
  assert.ok(await h.id('wem-save').isVisible(), 'cancelling the dropdown keeps the converted output');
  await h.select('输出格式', 'PTADPCM WEM');
  await selectedFormat('PTADPCM WEM').waitFor();
  await h.id('wem-save').waitFor({ state: 'hidden' });
  await h.pick(h.id('wem-open-tab'), 'tone.wem', wire);
  await h.id('wem-ready').waitFor();
  await volumeIs(100);
  await muteIs('静音');
  const workspace = h.id('wem-workspace');
  await workspace.getByRole('tab', { name: 'tone.wav', exact: true }).click();
  await volumeIs(99);
  await muteIs('取消静音');
  await workspace.getByRole('tab', { name: 'tone.wem', exact: true }).click();
  await h.select('输出格式', 'WAV 音频');
  await h.id('wem-convert').click();
  const restored = await h.download(h.id('wem-save'), 'tone.wav');
  assert.equal(restored.readUInt32LE(24), sampleRate);
  assert.deepEqual(restored.subarray(restored.indexOf('data') + 8), wav.subarray(44));
  await h.capture('wem-desktop');
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => {
    const box = name => document.querySelector('[data-testid="' + name + '"]')?.getBoundingClientRect();
    const source = box('wem-source'), player = box('wem-player');
    return source && player && source.top >= player.bottom;
  });
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
  await h.capture('wem-mobile');
  await page.setViewportSize({ width: 1440, height: 960 });
  await h.pick(h.id('wem-open-tab'), 'alternate.wav', tone(530, 2));
  await h.id('wem-ready').waitFor();
  await h.id('wem-convert').click();
  const alternate = await h.download(h.id('wem-save'), 'alternate.wem');
  return { wire, alternate };
}

async function wemEmptyMotion(page, h) {
  const recordPose = ({ from, centered } = {}) => {
    const record = document.querySelector('[data-testid="wem-record"]');
    if (!record) return false;
    const transform = getComputedStyle(record).transform;
    const matrix = new DOMMatrixReadOnly(transform === 'none' ? undefined : transform);
    const y = matrix.m42;
    const angle = Math.atan2(matrix.m12, matrix.m11) * 180 / Math.PI;
    if (centered) return Math.abs(y) < 0.05 && Math.abs(angle) < 0.05;
    if (from) return Math.abs(y - from.y) > 1.25 && Math.abs(angle - from.angle) > 0.2;
    return { y, angle };
  };
  await h.id('wem-record').waitFor();
  const from = await page.evaluate(recordPose);
  await page.waitForFunction(recordPose, { from });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.waitForFunction(recordPose, { centered: true });
  // The record also remains centered when the workspace is mounted with the
  // preference already in effect.
  await h.route('PAK Archive');
  await h.route('WEM Audio');
  await h.id('wem-record').waitFor();
  assert.deepEqual(await page.evaluate(recordPose), { y: 0, angle: 0 });

  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.waitForFunction(recordPose, { from: { y: 0, angle: 0 } });
}

async function wemEmptyLayout(page, h) {
  const bounds = async name => {
    const node = h.id(name);
    await node.waitFor();
    const box = await node.boundingBox();
    assert.ok(box, `${name} has a visible box`);
    return box;
  };
  const formats = h.id('wem-empty-copy');
  for (const name of ['WEM', 'WAV', 'OGG', 'OPUS', 'M4A / AAC']) {
    await formats.getByText(name, { exact: true }).waitFor();
  }
  assert.match(await formats.textContent(), /重新封装为 WEM/, 'the copy describes conversion back to WEM');
  const record = await bounds('wem-record');
  const wave = await bounds('wem-empty-wave');
  const copy = await bounds('wem-empty-copy');
  const button = await bounds('wem-open');
  assert.ok(copy.x + copy.width < record.x, 'desktop places the record beside the copy');
  assert.ok(wave.y < record.y + record.height && wave.width > record.width,
    'desktop waveform overlaps the vinyl and spans the artwork column');
  assert.ok(Math.abs(button.width - copy.width) < 2 && Math.abs(button.height - 52) < 2,
    'the audio picker uses the full-width 52px target');

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => {
    const box = name => document.querySelector('[data-testid="' + name + '"]')?.getBoundingClientRect();
    const record = box('wem-record'), copy = box('wem-empty-copy');
    return record && copy && copy.bottom < record.top;
  });
  const panel = await h.id('wem-empty').getByTestId('workspace-launch').boundingBox();
  const phoneButton = await bounds('wem-open');
  assert.ok(panel.height < 560 && panel.height > 400, 'the shared audio launcher fits a compact viewport');
  const art = await bounds('wem-empty-mark');
  assert.equal(art.height, 108, 'the phone record fits the same track as the other tools');
  assert.ok((await bounds('wem-record')).width <= art.height, 'the record fits inside the artwork');
  assert.ok(Math.abs(phoneButton.x + phoneButton.width / 2 - 195) < 2,
    'compact picker stays centered before the artwork');
  assert.ok(phoneButton.y + phoneButton.height < panel.y + panel.height);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
  await page.setViewportSize({ width: 1440, height: 960 });
}

function u32s(...values) {
  const bytes = Buffer.alloc(4 * values.length);
  values.forEach((value, index) => bytes.writeUInt32LE(value, index * 4));
  return bytes;
}

function chunk(id, data) {
  return Buffer.concat([Buffer.from(id), u32s(data.length), data]);
}

const unknown = Buffer.from([0x7b, 0xf1, 0, 0xde, 0xad]);
const malformedInit = Buffer.from([0xde]);
const headerExtra = Buffer.from([0x0b, 0x0a, 0x03, 0x00]);

function embeddedSound(size) {
  // Wwise 140 Sound 721, embedded PCM source 99 and an empty parameter node.
  const body = Buffer.concat([u32s(721, 0x10001), Buffer.of(0), u32s(99, size), Buffer.alloc(33)]);
  return Buffer.concat([u32s(1), Buffer.of(2), u32s(body.length), body]);
}

function soundBank(wire, alternate, lossless, hirc) {
  const event = Buffer.concat([u32s(1), Buffer.from([4]), u32s(9, 42), Buffer.from([1]), u32s(800)]);
  return Buffer.concat([
    chunk('BKHD', Buffer.concat([u32s(140, 7, 2), headerExtra])),
    chunk('DIDX', u32s(99, 0, wire.length, 123, wire.length, alternate.length)),
    chunk('DATA', Buffer.concat([wire, alternate])),
    chunk('HIRC', hirc ?? event),
    // An unknown fourCC is accepted even in the regular strict decoder.
    // A truncated known INIT payload actually triggers lossless fallback.
    ...(lossless ? [chunk('INIT', malformedInit), chunk('PVZ2', unknown)] : []),
  ]);
}

function contents(bank) {
  const parts = new Map();
  for (let at = 0; at < bank.length;) {
    const id = bank.subarray(at, at + 4).toString();
    const end = at + 8 + bank.readUInt32LE(at + 4);
    assert.ok(end <= bank.length, 'rebuilt chunk stays within the bank');
    parts.set(id, bank.subarray(at + 8, end));
    at = end;
  }
  return parts;
}

async function bnkEmptyLayout(page, h, app) {
  for (const [width, height, top, font] of [[390, 844, 90, '21px'], [1440, 960, 96, '27px']]) {
    await page.setViewportSize({ width, height });
    const skin = await page.waitForFunction(({ top, font }) => {
      const get = key => document.querySelector(`[data-testid="bnk-${key}"]`);
      const frame = get('document-frame'), heading = get('empty-heading'), mark = get('empty-mark');
      const tabs = get('workspace')?.querySelector('[data-testid="document-tab-strip"]');
      const pick = get('open'), caution = get('empty-warning');
      if (!(frame && heading && mark && !tabs && pick && caution)) return false;
      const box = e => e.getBoundingClientRect();
      const style = e => getComputedStyle(e);
      const headingInk = heading.querySelector('.nsh-run') || heading;
      return Math.abs(box(frame).y - top) <= 1 && style(headingInk).fontSize === font && {
        frameRadius: style(frame).borderTopLeftRadius,
        hasTabs: Boolean(tabs),
        markSize: [box(mark).width, box(mark).height, style(mark).borderTopLeftRadius],
        pickSkin: [box(pick).height, style(pick).borderTopLeftRadius, style(pick).backgroundColor],
        cautionRadius: style(caution).borderTopLeftRadius,
      };
    }, { top, font });
    assert.deepEqual(await skin.jsonValue(), {
      frameRadius: '0px',
      hasTabs: false,
      markSize: [320, width <= 560 ? 108 : 192, '0px'],
      pickSkin: [52, '18px', 'rgb(51, 204, 187)'],
      cautionRadius: '16px',
    });
    await skin.dispose();
    await h.id('bnk-empty-warning').getByText(/实验性功能.*保留原文件备份/).waitFor();
    assert.equal(await h.id('bnk-open-tab').count(), 0);
    for (const key of ['bnk-quick-check', 'bnk-quick-save']) {
      assert.equal(await app.getByTestId(key).count(), 0, 'document actions need an open bank');
    }
    await h.capture(`bnk-empty-${width}`);
  }
}

async function resizeBank(page, width, height) {
  await page.setViewportSize({ width, height });
  // The NSH window and its nested layout callbacks settle on separate frames.
  await page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(resolve)))));
}

async function bnkLayout(page, h) {
  const close = (got, want, label) =>
    assert.ok(Math.abs(got - want) <= 2, `${label}: got ${got}, expected ${want}`);
  for (const [width, height] of [[1440,960],[1000,900],[979,900],[720,850],[650,850],[390,844]]) {
    await resizeBank(page, width, height);
    const snapshot = await page.waitForFunction(width => {
      const box = id => document.querySelector('[data-testid="bnk-' + id + '"]')?.getBoundingClientRect();
      const host = box('workspace');
      if (!host || (width <= 1200 && Math.abs(host.width - width) > 1)) return false;
      const boxes = ['banner','navigation','section','panes','browser','inspector','document-frame','status-card'].map(box);
      if (boxes.some(b => !b?.width || !b.height)) return false;
      const [,nav,,panes,browser,inspector] = boxes;
      if (nav.bottom >= panes.y || (width <= 700 ? browser.bottom >= inspector.y : browser.right >= inspector.x)) return false;
      return boxes.map(b => b.toJSON());
    },width);
    const [banner,nav,section,panes,browser,inspector,frame,status] = await snapshot.jsonValue();
    await snapshot.dispose();
    const name = 'BNK ' + width;
    close(frame.y, width <= 720 ? 125 : 136, name + ': outer frame');
    assert.ok(banner.height >= 48 && banner.height < 80);
    close(nav.y, banner.bottom + 9, name + ': navigation follows warning');
    close(section.height, width <= 560 ? 44 : 56, name + ': navigation target');
    const columns = width <= 620 ? 2 : 4;
    close(section.width, (nav.width - 6 * (columns - 1)) / columns, name + ': navigation width');
    close(nav.height, columns === 4 ? section.height : 2 * section.height + 6, name + ': navigation rows');
    close(panes.y, nav.bottom + 9, name + ': no duplicate metrics');
    close(status.height, 34, name + ': status height');
    close(status.width, frame.width - 20, name + ': status spans board');
    close(status.bottom, frame.bottom - 10, name + ': bottom inset');
    if (width > 700) {
      close(browser.y, inspector.y, name + ': list and inspector share a row');
      close(browser.height, inspector.height, name + ': full height inspector');
      close(inspector.x, browser.right + 12, name + ': splitter');
      close(inspector.width, Math.min(580, Math.max(305, panes.width * 0.38)), name + ': detail column');
      assert.ok(panes.bottom < status.y);
    } else {
      close(browser.height, height * 0.58, name + ': compact browser height');
      close(inspector.y, browser.bottom + 9, name + ': inspector follows browser');
      close(inspector.width, panes.width, name + ': compact inspector width');
    }
  }
  await page.setViewportSize({ width: 1440, height: 960 });
  await h.id('bnk-bank-identity').waitFor();
}

async function bnkHircLayout(page, h) {
  const close = (actual, expected, description) =>
    assert.ok(Math.abs(actual - expected) <= 1, `${description}: got ${actual}, expected ${expected}`);
  for (const [width, height] of [[1440, 960], [900, 650], [390, 844]]) {
    await resizeBank(page, width, height);
    const snapshot = await page.waitForFunction(width => {
      const node = id => document.querySelector(`[data-testid="bnk-${id}"]`);
      const [panel, list, properties, section, editor, actions, reset, apply, note] =
        ['inspector', 'browser', 'hirc-properties', 'hirc-section', 'hirc-editor', 'hirc-actions',
          'hirc-reset', 'hirc-apply', 'hirc-note'].map(node);
      if (!(panel && list && properties && section && editor && actions && reset && apply && note)) return false;
      const rect = el => el.getBoundingClientRect();
      const equal = (a, b) => Math.abs(a - b) < 1;
      const panelBox = rect(panel), listBox = rect(list), propertyBox = rect(properties), sectionBox = rect(section);
      if (width <= 900 && !equal(rect(node('workspace')).width, width)) return false;
      // Measure after the app has actually adopted the new layout, not
      // just after the browser has changed innerWidth.
      const ready = width > 700
        ? panelBox.x > listBox.x && equal(panelBox.y, listBox.y) && sectionBox.y > propertyBox.y
        : panelBox.y > listBox.y && equal(panelBox.width, rect(node('panes')).width)
          && equal(sectionBox.x, propertyBox.x) && sectionBox.y > propertyBox.y;
      // A responsive remount can start each button's shape transition on a different frame.
      if (!ready || [reset, apply].some(button =>
        button.getAnimations().some(a => a.pending || a.playState === 'running'))) return false;
      const css = el => getComputedStyle(el);
      const border = editor.querySelector(':scope > .nsh-border') || editor;
      return {
        boxes: [section, editor, actions, reset, apply, note].map(el => rect(el).toJSON()),
        skin: [css(editor).borderTopLeftRadius, css(border).borderTopColor,
          css(reset).borderTopLeftRadius, css(apply).borderTopLeftRadius, css(apply).backgroundColor],
      };
    }, width);
    const { boxes: [section, editor, actions, reset, apply, note], skin } = await snapshot.jsonValue();
    await snapshot.dispose();
    const caption = `BNK HIRC ${width}px`;
    close(editor.height, Math.max(170, height * 0.26), `${caption}: compact editor`);
    close(editor.left - section.left, 12, `${caption}: editor starts within bordered card`);
    close(section.right - editor.right, 12, `${caption}: editor uses card width`);
    close(editor.top - section.top, 39, `${caption}: compact label above editor`);
    close(actions.top - editor.bottom, 8, `${caption}: editor/action gap`);
    close(reset.height, 40, `${caption}: Reset height`);
    close(apply.height, 40, `${caption}: Apply height`);
    close(reset.y, apply.y, `${caption}: Reset and Apply share a row`);
    close(apply.left - reset.right, 6, `${caption}: Reset/Apply gap`);
    close(editor.right - apply.right, 0, `${caption}: actions are right-aligned`);
    close(note.top - actions.bottom, 7, `${caption}: validation note gap`);
    assert.deepEqual(skin, ['12px', 'rgb(147, 151, 158)', '20px', '20px', 'rgb(51, 204, 187)']);
    if (width === 1440) await h.capture('bnk-hirc-desktop');
  }
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => {
    const sidebar = document.querySelector('[data-testid="lawnforge-sidebar"]');
    const browser = document.querySelector('[data-testid="bnk-browser"]');
    return sidebar?.getBoundingClientRect().width === 256 && browser?.getBoundingClientRect().height > 550;
  });
}

async function bnkMediaLayout(page, h) {
  const close = (actual, expected, description) =>
    assert.ok(Math.abs(actual - expected) <= 1, `${description}: got ${actual}, expected ${expected}`);
  await page.mouse.move(1, 1); // Compare resting action paint, not hover.
  for (const [width, height] of [[1440, 960], [1880, 960], [900, 650], [390, 844], [320, 844]]) {
    await resizeBank(page, width, height);
    const snapshot = await page.waitForFunction(width => {
      const node = id => document.querySelector(`[data-testid="bnk-${id}"]`);
      const rect = el => el.getBoundingClientRect();
      const [panel, browser, facts, actions, open, extract, replace, notice, copy] =
        ['inspector', 'browser', 'media-properties', 'media-actions', 'media-open',
          'media-export', 'media-replace', 'media-notice', 'media-notice-text'].map(node);
      if (!(panel && browser && facts && actions && open && extract && replace && notice && copy)) return false;
      const [p, b, f, a] = [panel, browser, facts, actions].map(rect);
      const equal = (x, y) => Math.abs(x - y) < 1;
      // The two phone layouts have the same orientation. Wait for NSH
      // to adopt the new width before measuring the notice again.
      if (width <= 900 && !equal(rect(node('workspace')).width, width)) return false;
      if (width > 1200 && !equal(rect(node('workspace')).right, width - 12)) return false;
      const ready = width > 700
        ? p.x > b.x && equal(p.y, b.y) && equal(f.x, a.x)
        : p.y > b.y && equal(p.width, rect(node('panes')).width)
          && equal(f.x, a.x) && a.y > f.y;
      if (!ready) return false;
      const runs = Array.from(copy.querySelectorAll(':scope > .nsh-run'));
      if (!runs.length) return false;
      const text = document.createRange();
      const ink = runs.flatMap(run => {
        text.selectNodeContents(run);
        return Array.from(text.getClientRects(), box => box.toJSON());
      });
      const content = copy.getAttribute('aria-label') || copy.textContent;
      const font = getComputedStyle(runs[0]);
      const measure = document.createElement('canvas').getContext('2d');
      measure.font = `${font.fontWeight} ${font.fontSize} ${font.fontFamily}`;
      const paint = el => [
        getComputedStyle(el).borderTopLeftRadius,
        getComputedStyle(el).backgroundColor,
      ];
      return {
        boxes: [facts, actions, open, extract, replace, notice, copy].map(el => rect(el).toJSON()),
        paint: [open, extract, replace, notice].map(paint),
        ink,
        content,
        naturalWidth: measure.measureText(content).width,
      };
    }, width);
    const { boxes: [facts, actions, open, extract, replace, notice, copy], paint, ink, content, naturalWidth } =
      await snapshot.jsonValue();
    await snapshot.dispose();
    const caption = `BNK Embedded WEM ${width}px`;
    close(actions.height, 132, `${caption}: three spaced actions`);
    for (const button of [open, extract, replace]) {
      close(button.height, 40, `${caption}: action height`);
      close(button.width, actions.width, `${caption}: action fills its column`);
    }
    close(extract.y - open.bottom, 6, `${caption}: Open/Extract gap`);
    close(replace.y - extract.bottom, 6, `${caption}: Extract/Replace gap`);
    close(notice.x, facts.x, `${caption}: notice begins in the facts column`);
    close(notice.width, Math.max(facts.right, actions.right) - facts.x, `${caption}: notice width`);
    close(notice.y - Math.max(facts.bottom, actions.bottom), 9, `${caption}: separate notice below first row`);
    close(copy.x - notice.x, 11, `${caption}: inset copy`);
    close(notice.right - copy.right, 11, `${caption}: constrained copy`);
    // The navigation can take a column even on desktop; comparison is
    // relative to the actual card, not merely the browser's window width.
    assert.ok(ink.length > 0 && ink.every(box => box.left >= copy.left - 1 && box.right <= copy.right + 1),
      `${caption}: rendered text must not spill outside the notice`);
    const lineTops = ink.map(box => box.top);
    const lineSpan = Math.max(...lineTops) - Math.min(...lineTops);
    const wraps = lineSpan > 1;
    // Canvas measures the whole string; NSH measures individual runs.
    // Within half a pixel of the boundary, check the actual rendered lines.
    if (Math.abs(naturalWidth - copy.width) > 0.5) {
      assert.equal(wraps, naturalWidth > copy.width, `${caption}: wrap at the available text width`);
    }
    if (width === 1880) assert.ok(!wraps, `${caption}: notice fits on a wide inspector`);
    if (width === 320) assert.ok(wraps, `${caption}: notice must allow more than one line`);
    close(notice.height, wraps ? 48 : 34, `${caption}: height follows available text width`);
    close(lineSpan, wraps ? 14 : 0,
      `${caption}: rendered line count matches the notice height`);
    assert.match(content, /16 字节对齐.*当前 BNK.*HIRC 引用/);
    assert.deepEqual(paint, [
      ['20px', 'rgb(51, 204, 187)'], ['20px', 'rgb(31, 32, 35)'],
      ['20px', 'rgb(31, 32, 35)'], ['13px', 'rgb(32, 66, 64)'],
    ]);
    if (width === 390) {
      await h.id('bnk-media-notice').scrollIntoViewIfNeeded();
      await h.capture('bnk-media-notice-mobile');
    }
  }
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => {
    const sidebar = document.querySelector('[data-testid="lawnforge-sidebar"]');
    const browser = document.querySelector('[data-testid="bnk-browser"]');
    return sidebar?.getBoundingClientRect().width === 256 && browser?.getBoundingClientRect().height > 550;
  });
}

async function bnkMediaActionStates(page, h, disabled) {
  const look = async (key, expected) => {
    const proof = await page.waitForFunction(({ key, expected }) => {
      const button = document.querySelector(`[data-testid="bnk-media-${key}"]`);
      const label = button?.querySelector('.nsh-run');
      const host = button?.querySelector('[data-testid="bnk-media-action-icon"]');
      const icon = host?.matches('img,canvas') ? host : host?.querySelector('img,canvas');
      if (!(label && icon) || (icon instanceof HTMLImageElement && (!icon.complete || !icon.naturalWidth))) return false;
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 24;
      const context = canvas.getContext('2d');
      context.drawImage(icon, 0, 0, 24, 24);
      // Read the most opaque stroke pixel, independent of antialiasing of
      // the rounded path edges and without the button's disabled opacity.
      const pixels = context.getImageData(0, 0, 24, 24).data;
      let at = 0;
      for (let i = 4; i < pixels.length; i += 4) {
        if (pixels[i + 3] > pixels[at + 3]) at = i;
      }
      const rgb = 'rgb(' + Array.from(pixels.slice(at, at + 3)).join(', ') + ')';
      const skin = getComputedStyle(button);
      return pixels[at + 3] > 245 && skin.backgroundColor === expected.background &&
        getComputedStyle(label).color === expected.ink && rgb === expected.ink &&
        Math.abs(Number(skin.opacity) - expected.opacity) < 0.01;
    }, { key, expected }, { polling: 50, timeout: 5000 }).catch(error => {
      throw new Error(`BNK ${key} text/icon did not adopt ${JSON.stringify(expected)}`, { cause: error });
    });
    await proof.dispose();
  };
  for (const key of ['open', 'export', 'replace']) {
    const action = h.id(`bnk-media-${key}`);
    await action.scrollIntoViewIfNeeded();
    assert.equal(await action.isDisabled(), disabled);
    const rest = {
      background: key === 'open' ? 'rgb(51, 204, 187)' : 'rgb(31, 32, 35)',
      ink: key === 'open' ? 'rgb(23, 24, 26)' : 'rgb(165, 168, 173)',
      opacity: disabled ? 0.36 : 1,
    };
    await page.mouse.move(1, 1);
    await look(key, rest);
    const box = await action.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await look(key, disabled ? rest : { ...rest, background: 'rgb(32, 66, 64)', ink: 'rgb(108, 248, 230)' });
    await page.mouse.move(1, 1);
    await look(key, rest);
  }
}

async function bnk(page, h, { wire, alternate }) {
  const app = h.id('bnk-workspace');
  const status = app.getByTestId('bnk-status');
  const pickSection = name => app.getByTestId('bnk-section').and(h.button(app, name)).click();
  const row = name => app.getByTestId('bnk-row').and(h.button(app, name));
  const inspector = app.getByTestId('bnk-inspector');
  const openTab = app.getByTestId('bnk-open-tab');
  const mode = app.getByTestId('bnk-parse-mode');
  const strict = soundBank(wire, alternate, false, embeddedSound(wire.length));
  const fallback = soundBank(wire, wire, true);
  const editor = inspector.getByTestId('bnk-hirc-editor');
  const typeJson = async text => {
    await editor.click({ position: { x: 44, y: 20 } });
    await page.keyboard.press(`${MOD}+a`);
    await page.keyboard.insertText(text);
  };

  await h.route('BNK Studio');
  await bnkEmptyLayout(page, h, app);
  await h.pick(app.getByTestId('bnk-open'), 'strict.bnk', strict);
  await mode.filter({ hasText: '严格模式' }).waitFor();
  await bnkLayout(page, h);
  await app.getByTestId('bnk-quick-check').click();
  await status.filter({ hasText: '通过基础校验与严格兼容性校验' }).waitFor();
  await pickSection('HIRC 对象');
  await typeJson('{pending');
  await pickSection('内嵌媒体');
  await h.pick(h.id('bnk-media-replace'), 'short.wem', alternate);
  await status.filter({ hasText: '请先应用或放弃相关 HIRC 对象的草稿' }).waitFor();
  assert.deepEqual(await h.download(h.id('bnk-media-export'), '99.wem'), wire);
  await pickSection('HIRC 对象');
  await h.id('bnk-hirc-reset').click();
  await pickSection('内嵌媒体');
  await h.pick(h.id('bnk-media-replace'), 'short.wem', alternate);
  await status.filter({ hasText: '99.wem 已替换为 short.wem' }).waitFor();
  await h.id('bnk-link-object').filter({ hasText: '#721' }).click();
  await h.id('bnk-link-media').click();
  assert.deepEqual(await h.download(h.id('bnk-media-export'), '99.wem'), alternate);
  const edited = contents(await h.download(h.id('bnk-quick-save'), 'strict.bnk'));
  assert.deepEqual(edited.get('HIRC'), embeddedSound(alternate.length));
  assert.equal(edited.get('DIDX').readUInt32LE(8), alternate.length);

  await h.pick(openTab, 'preserved.bnk', fallback);
  await mode.filter({ hasText: '保留模式' }).waitFor();
  await app.getByTestId('bnk-fallback').waitFor();
  await h.capture('bnk-desktop');
  await app.getByTestId('bnk-quick-check').click();
  await status.filter({ hasText: '基础校验通过，但未满足严格块顺序' }).waitFor();

  const bankId = inspector.getByTestId('bnk-bank-id').locator('input');
  const language = inspector.getByTestId('bnk-language').locator('input');
  const applyHeader = h.button(inspector, '应用 BKHD 更改');
  const overview = app.getByTestId('bnk-browser');
  for (const field of [bankId, language]) {
    assert.equal(await field.getAttribute('inputmode'), 'numeric');
    const outer = field.locator('..');
    const skin = await outer.evaluate(node => {
      const style = getComputedStyle(node);
      // NSH may paint the border on an internal overlay, rather than on the
      // frame that owns the input's accessibility/geometry.
      const border = node.querySelector(':scope > .nsh-border') || node;
      return [node.getBoundingClientRect().height, style.borderRadius, getComputedStyle(border).borderTopColor];
    });
    assert.deepEqual(skin, [40, '12px', 'rgb(48, 50, 53)']);
    assert.equal(await field.evaluate(node => getComputedStyle(node).textAlign), 'right');
  }
  assert.equal((await h.id('bnk-header-apply').boundingBox()).height, 40);
  const headerCard = await h.id('bnk-header-editor').boundingBox();
  const headerNote = await h.id('bnk-header-note').boundingBox();
  assert.equal(Math.round(headerNote.y - headerCard.y - headerCard.height), 9,
    'BKHD note is a separate surface below the form');
  await bankId.fill('4294967296');
  await applyHeader.click();
  await status.filter({ hasText: '必须是 0–4294967295 的整数' }).waitFor();
  const submitHeader = async (field, id, languageId) => {
    await bankId.fill(id);
    await language.fill(languageId);
    await field.press('Enter');
    await status.filter({ hasText: 'BKHD 更改已应用' }).waitFor();
    await overview.getByText(id, { exact: true }).waitFor();
    await overview.getByText(languageId, { exact: true }).waitFor();
    assert.ok(await field.evaluate(node => node === node.ownerDocument.activeElement),
      'submitting BKHD keeps the edited field focused');
  };
  await submitHeader(bankId, '26', '32');
  await submitHeader(language, '27', '33');
  await h.button(app, '关闭 preserved.bnk').click();
  const discard = h.id('bnk-discard');
  await discard.waitFor();
  await h.button(discard, '取消').click();
  await discard.waitFor({ state: 'hidden' });

  await pickSection('数据块');
  await row('PVZ2').click();
  await inspector.getByText('未知块会原样保留，实验性界面不会修改其内容。').waitFor();
  await pickSection('HIRC 对象');
  await bnkHircLayout(page, h);
  const applyJson = h.button(inspector, '应用 JSON');
  await typeJson('{garbled');
  await applyJson.click();
  await status.filter({ hasText: 'HIRC JSON 无法解析' }).waitFor();
  await h.button(inspector, '重置').click();
  await typeJson(JSON.stringify({ kind: 'event', type_code: 4, id: 84,
    body: { type: 'event', value: { actions: [801, 802] } } }));
  // An unapplied edit is retained when opening a different inspector.
  await pickSection('数据块');
  await pickSection('HIRC 对象');
  await applyJson.click();
  await status.filter({ hasText: 'HIRC 对象 #84 已更新' }).waitFor();

  await pickSection('内嵌媒体');
  const search = app.getByTestId('bnk-search').locator('input');
  await search.fill('99');
  await row('99.wem').click();
  await bnkMediaLayout(page, h);
  await bnkMediaActionStates(page, h, false);
  assert.deepEqual(await h.download(h.button(inspector, '提取 WEM'), '99.wem'), wire);
  const preview = h.id('rsb-preview-dialog');
  const item = name => page.getByRole('menuitem', { name, exact: true });
  await row('99.wem').click({ button: 'right' });
  await item('音频预览').click();
  await preview.getByTestId('wem-ready').waitFor();
  assert.deepEqual(await h.download(preview.getByTestId('rsb-preview-export'), '99.wem'), wire);
  // The preview owns a detached media element. Capture it before handing
  // the WEM to the editor so we can check that playback really stopped.
  await page.evaluate(() => {
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function (...args) {
      HTMLMediaElement.prototype.play = play;
      window.bankPreview = this;
      return play.apply(this, args);
    };
  });
  await preview.getByTestId('wem-mute').click();
  await preview.getByTestId('wem-play').click();
  await preview.getByTestId('wem-playing').waitFor();
  await h.button(preview, '在 WEM Audio 中打开').click();
  await preview.waitFor({ state: 'hidden' });
  await page.waitForFunction(() => window.bankPreview?.paused && !window.bankPreview.hasAttribute('src'));
  const wem = h.id('wem-workspace');
  const opened = wem.getByRole('tab', { name: '99.wem', exact: true });
  await opened.waitFor();
  await wem.getByTestId('wem-ready').waitFor();
  await h.route('BNK Studio');
  assert.equal(await search.inputValue(), '99');
  await h.button(inspector, '在 WEM Audio 中打开').click();
  await opened.nth(1).waitFor();
  await wem.getByTestId('wem-ready').waitFor();
  await h.route('BNK Studio');
  await row('99.wem').dblclick();
  await opened.nth(2).waitFor();
  assert.equal(await opened.count(), 3);
  await h.route('BNK Studio');
  assert.equal(await search.inputValue(), '99');
  const replace = h.button(inspector, '替换 WEM');
  await h.pick(replace, 'invalid.wem', Buffer.from('bad'));
  await status.filter({ hasText: '所选文件不是 RIFF/RIFX WEM 音频' }).waitFor();
  await h.pick(replace, 'alternate.wem', alternate);
  await status.filter({ hasText: '99.wem 已替换为 alternate.wem' }).waitFor();

  const rebuilt = await h.download(app.getByTestId('bnk-quick-save'), 'preserved.bnk');
  const parts = contents(rebuilt);
  assert.deepEqual([...parts.keys()], ['BKHD', 'DIDX', 'DATA', 'HIRC', 'INIT', 'PVZ2']);
  assert.deepEqual(parts.get('BKHD'), Buffer.concat([u32s(140, 27, 33), headerExtra]));
  assert.deepEqual(parts.get('PVZ2'), unknown);
  assert.deepEqual(parts.get('INIT'), malformedInit);
  const hirc = parts.get('HIRC');
  assert.deepEqual(hirc, Buffer.concat([u32s(1), Buffer.from([4]), u32s(13, 84), Buffer.from([2]), u32s(801, 802)]));
  const index = parts.get('DIDX');
  const second = index.readUInt32LE(16);
  assert.equal(second % 16, 0);
  assert.deepEqual(index, u32s(99, 0, alternate.length, 123, second, wire.length));
  assert.deepEqual(parts.get('DATA').subarray(0, alternate.length), alternate);
  assert.deepEqual(parts.get('DATA').subarray(second, second + wire.length), wire);

  await h.button(app, '关闭 preserved.bnk').click();
  await app.getByRole('tab', { name: 'preserved.bnk', exact: true }).waitFor({ state: 'hidden' });
  await h.pick(openTab, 'roundtrip.bnk', rebuilt);
  await mode.filter({ hasText: '保留模式' }).waitFor();
  assert.equal(await bankId.inputValue(), '27');
  await page.setViewportSize({ width: 390, height: 844 });
  await pickSection('内嵌媒体');
  await row('123.wem').click();
  await search.fill('123');
  await row('123.wem').click();
  const waitForBrowserHeight = height => page.waitForFunction(height => {
    const browser = document.querySelector('[data-testid="bnk-browser"]');
    return browser && Math.abs(browser.getBoundingClientRect().height - height) < 2;
  }, height);
  await waitForBrowserHeight(844 * 0.58);
  await search.focus();
  await page.setViewportSize({ width: 390, height: 720 });
  await waitForBrowserHeight(720 * 0.58);
  assert.ok(await search.evaluate(input => input === document.activeElement),
    'a height-only resize must not remount the active search field');
  assert.equal(await search.inputValue(), '123');
  await page.setViewportSize({ width: 390, height: 844 });
  await waitForBrowserHeight(844 * 0.58);
  await h.button(inspector, '提取 WEM').scrollIntoViewIfNeeded();
  assert.deepEqual(await h.download(h.button(inspector, '提取 WEM'), '123.wem'), wire);
  await h.capture('bnk-mobile');
  const searchRef = await search.elementHandle();
  await h.id('bnk-view-properties').click();
  await h.id('bnk-browser').waitFor({ state: 'hidden' });
  await h.button(inspector, '提取 WEM').waitFor();
  await h.id('bnk-view-browser').click();
  await inspector.waitFor({ state: 'hidden' });
  await row('123.wem').waitFor();
  assert.ok(await searchRef.evaluate(el => el.isConnected), 'BNK panes stay mounted while switching views');
  assert.equal(await search.inputValue(), '123');
  await h.id('bnk-view-all').click();
  await inspector.waitFor();
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
    'narrow SoundBank stays within the viewport');

  // Keep BNK visible across the actual breakpoint before leaving for another
  // tool. A mixed old width / new height used to rebuild its search DOM inside
  // WebKit's own ResizeObserver delivery (and reported a page error).
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => {
    const sidebar = document.querySelector('[data-testid="lawnforge-sidebar"]');
    const browser = document.querySelector('[data-testid="bnk-browser"]');
    return sidebar?.getBoundingClientRect().width === 256 && browser?.getBoundingClientRect().height > 550;
  });
  assert.equal(await search.inputValue(), '123');
  assert.deepEqual(await h.download(h.button(inspector, '提取 WEM'), '123.wem'), wire);

  await h.pick(openTab, 'empty-media.bnk', soundBank(wire, Buffer.alloc(0), false));
  await app.getByRole('tab', { name: 'empty-media.bnk', exact: true }).waitFor();
  await pickSection('内嵌媒体');
  await row('123.wem').click();
  await bnkMediaActionStates(page, h, true);

  // A DIDX ID carries no filename. Preserve the real format when possible,
  // and keep opaque bytes and nested banks in the original bank.
  const pixel = [9, 23, 83, 255];
  const image = await png(page, 3, pixel);
  await h.pick(openTab, 'mixed.bnk', soundBank(image, unknown, false));
  await app.getByRole('tab', { name: 'mixed.bnk', exact: true }).waitFor();
  await pickSection('内嵌媒体');
  // Target a different row from the one automatically selected when
  // entering this section. Changing selection must keep the menu mounted.
  const unselected = await row('123.bin').elementHandle();
  await row('123.bin').click({ button: 'right' });
  await item('文本预览').waitFor();
  assert.ok(await unselected.evaluate(el => el.isConnected));
  await item('Hex 预览').click();
  await h.id('archive-hex-preview').waitFor();
  assert.equal(await preview.getByTestId('archive-preview-open-tool').count(), 0);
  assert.deepEqual(await h.download(preview.getByTestId('rsb-preview-export'), '123.bin'), unknown);
  await h.id('rsb-preview-close').click();
  await h.id('rsb-preview-dialog').waitFor({ state: 'hidden' });
  assert.deepEqual(await h.download(inspector.getByTestId('bnk-media-export'), '123.bin'), unknown);
  await row('99.png').press('Enter');
  await h.id('rsb-image-preview').waitFor();
  const exported = page.waitForEvent('download');
  await h.id('rsb-preview-export').click();
  assert.deepEqual(await readPng(page, await exported), { size: [3, 3], pixel });
  await h.id('rsb-preview-close').click();
  assert.deepEqual(await h.download(inspector.getByTestId('bnk-media-export'), '99.png'), image);
  await h.pick(openTab, 'embedded.bnk', soundBank(strict, wire, false));
  await app.getByRole('tab', { name: 'embedded.bnk', exact: true }).waitFor();
  await pickSection('内嵌媒体');
  await row('99.bnk').dblclick();
  await status.filter({ hasText: '归档内的归档文件需要先导出才能打开。' }).waitFor();
  assert.equal(await app.getByRole('tab', { name: '99.bnk', exact: true }).count(), 0);
}

// Optional archive fixtures:
// NSH_AUDIO_FIXTURE_DIR="$PWD/target/nsh-audio-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test -p lawnforge --lib write_audio_fixtures_when_requested
async function archiveHandoffs(page, h, engine) {
  const dir = fixtureDir;
  const pakBytes = await readFile(resolve(dir, 'audio.pak')).catch(() => null);
  if (!pakBytes) return;
  let downloads = 0;
  page.on('download', () => downloads++);
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-sidebar"]')
    ?.getBoundingClientRect().width === 256);
  await h.route('PAK Archive');
  await h.pick(h.id('archive-open'), 'audio.pak', pakBytes);
  await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), 'preview.opus')).dblclick();
  const preview = h.id('rsb-preview-dialog');
  await preview.getByTestId('wem-ready').waitFor();
  await page.keyboard.press('Escape');
  await preview.waitFor({ state: 'hidden' });
  await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), 'pak-audio.wem')).dblclick();
  const wem = h.id('wem-workspace');
  await wem.getByRole('tab', { name: 'pak-audio.wem', exact: true }).waitFor();
  await wem.getByTestId('wem-ready').waitFor();
  await wem.getByTestId('wem-source-metadata').getByText('Wwise PTADPCM', { exact: true }).waitFor();
  if (await access(resolve(dir, 'audio.rsb')).then(() => true, () => false)) {
    await h.route('RSB Archive');
    await h.pick(h.id('rsb-open'), 'audio.rsb', await readFile(resolve(dir, 'audio.rsb')));
    await page.getByRole('tab', { name: 'audio.rsb', exact: true }).waitFor();
    await h.id('rsb-show-resources').click();
    await h.id('rsb-catalog-ready').waitFor();
    const search = h.id('rsb-resource-search').locator('input');
    await search.fill('rsb-audio.wem');
    await h.id('rsb-resource-row').filter({ hasText: 'rsb-audio.wem' }).dblclick();
    await wem.getByRole('tab', { name: 'rsb-audio.wem', exact: true }).waitFor();
    await wem.getByTestId('wem-ready').waitFor();
    await wem.getByTestId('wem-source-metadata').getByText('Wwise IMA ADPCM', { exact: true }).waitFor();
    await h.route('RSB Archive');
    await search.fill('rsb-bank.bnk');
    await h.id('rsb-resource-row').filter({ hasText: 'rsb-bank.bnk' }).click({ button: 'right' });
    await page.getByRole('menuitem', { name: '在 BNK Studio 中打开', exact: true }).click();
    const bank = h.id('bnk-workspace');
    await bank.getByRole('tab', { name: 'rsb-bank.bnk', exact: true }).waitFor();
    await bank.getByTestId('bnk-section').and(h.button(bank, '内嵌媒体')).click();
    await h.button(bank, '99.wem').press('Enter');
    await wem.getByTestId('wem-ready').waitFor();
    await wem.getByRole('tab', { name: '99.wem', exact: true }).last().waitFor();
    await wem.getByTestId('wem-source-metadata').getByText('Wwise Opus', { exact: true }).waitFor();
    await h.route('RSB Archive');
    assert.equal(await search.inputValue(), 'rsb-bank.bnk');
    console.log(`${engine}: RSB → WEM and RSB → BNK → WEM passed`);
  }
  assert.equal(downloads, 0, 'archive handoffs do not save temporary files');
  console.log(`${engine}: PAK → WEM in-memory handoff passed`);
}

async function opusRoundTrip(h) {
  await h.route('WEM Audio');
  const open = async (name, bytes) => {
    await h.pick(h.id('wem-open-tab'), name, bytes);
    await h.id('wem-workspace').getByRole('tab', { name, exact: true }).waitFor();
    await h.id('wem-ready').waitFor();
  };
  const convert = async name => {
    await h.id('wem-convert').click();
    return h.download(h.id('wem-save'), name);
  };
  await open('opus-test.wav', tone(650, 1));
  await h.select('输出格式', 'Opus WEM');
  const raw = await convert('opus-test.wem');
  assert.equal(raw.readUInt16LE(20), 0x3041);
  await open('opus-test.wem', raw);
  await h.id('wem-source-metadata').getByText('Wwise Opus', { exact: true }).waitFor();
  const ogg = await convert('opus-test.opus');
  assert.equal(ogg.subarray(0, 4).toString(), 'OggS');
  assert.ok(ogg.includes('OpusHead'));
  await h.capture('wem-opus');
  await open('wrapped.opus', ogg);
  const wrapped = await convert('wrapped.wem');
  assert.equal(wrapped.readUInt16LE(20), 0x3040);
  await h.select('输出格式', 'WAV 音频');
  const decoded = await convert('wrapped.wav');
  assert.equal(decoded.readUInt32LE(24), 48_000);
  assert.equal(decoded.readUInt32LE(decoded.indexOf('data') + 4), 48_000 * 2);
  await open('wrapped.wem', wrapped);
  await h.select('输出格式', 'Ogg Opus (.opus)');
  assert.deepEqual(await convert('wrapped.opus'), ogg);
}

async function wemExportCapabilities(page, h, wire) {
  const open = async (name, data) => {
    await h.pick(h.id('wem-open-tab'), name, data);
    await h.id('wem-workspace').getByRole('tab', { name, exact: true }).waitFor();
  };
  const convert = async name => {
    await h.id('wem-convert').click();
    return h.download(h.id('wem-save'), name);
  };

  // One second of float32 silence. This can play but cannot be encoded as integer PCM.
  const float = tone(0, 2);
  float.writeUInt16LE(3, 20);
  float.writeUInt32LE(sampleRate * 4, 28);
  float.writeUInt16LE(4, 32);
  float.writeUInt16LE(32, 34);
  await open('float.wav', float);
  await h.id('wem-source-metadata').getByText('Float PCM 32-bit', { exact: true }).waitFor();
  const format = page.getByRole('combobox', { name: '输出格式', exact: true });
  assert.ok(await format.isDisabled());
  assert.ok(await h.id('wem-convert').isDisabled());
  assert.equal(await h.id('wem-workspace').getByText(/此格式仅支持预览/).count(), 1);
  assert.equal(await h.id('wem-output-placeholder').count(), 0);

  // Retain the complete frames in a bank prefix and flag the missing tail.
  const prefix = wire.subarray(0, wire.length - 1001);
  await open('clip.prefetch.wem', prefix);
  await h.id('wem-player').getByText(/预览和导出均为片段/).waitFor();
  assert.ok(await format.isEnabled());
  const excerpt = await convert('clip.prefetch.wav');
  assert.deepEqual(excerpt.subarray(excerpt.indexOf('data') + 8), prefix.subarray(44, -1));

  // Synthetic silent ADTS AAC-LC frames need no system AAC encoder.
  const frame = Buffer.from('fff14c8001bffc211004608c1c', 'hex');
  const adts = Buffer.concat(Array(48).fill(frame));
  await open('silent.aac', adts);
  const wrapped = await convert('silent.wem');
  await open('silent.wem', wrapped);
  await h.id('wem-source-route').getByText('AAC', { exact: true }).waitFor();
  assert.deepEqual(await convert('silent.aac'), adts);
}

async function compressedInputs(h, engine) {
  for (const name of ['compressed.m4a', 'compressed.ogg']) {
    const file = await readFile(resolve(fixtureDir, name)).catch(() => null);
    if (!file) continue;
    await h.route('WEM Audio');
    await h.pick(h.id('wem-open-tab'), name, file);
    await h.id('wem-workspace').getByRole('tab', { name, exact: true }).waitFor();
    await h.id('wem-ready').waitFor();
    await h.id('wem-mute').click();
    await h.id('wem-play').click();
    await h.id('wem-playing').waitFor();
    console.log(`${engine}: ${name} playback passed`);
  }
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({
      locale: 'zh-CN',
      colorScheme: process.env.NSH_TEST_COLOR_SCHEME || 'dark',
      reducedMotion: 'no-preference',
      viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(20_000);
    const pageErrors = [];
    page.on('pageerror', error => pageErrors.push(error.message));
    await page.goto(url);
    const h = controls(page, engine.name());
    const audio = await wem(page, h);
    console.log(`${engine.name()}: WEM playback, seek, retained state and WAV round-trip passed`);
    if (!process.env.NSH_WEM_ONLY) {
      await bnk(page, h, audio);
      console.log(`${engine.name()}: BNK strict/fallback parse, validated edits, WEM handoff, rebuilt bytes, narrow UI and action ink states passed`);
      await archiveHandoffs(page, h, engine.name());
      await compressedInputs(h, engine.name());
    }
    await opusRoundTrip(h);
    console.log(`${engine.name()}: WAV to Wwise Opus, automatic Opus export and lossless Ogg rewrap passed`);
    await wemExportCapabilities(page, h, audio.wire);
    console.log(`${engine.name()}: preview-only WAV, partial PCM and ADTS export passed`);
    assert.deepEqual(pageErrors, [], `${engine.name()}: uncaught audio workspace errors`);
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_ENGINE || engine.name() === process.env.NSH_TEST_ENGINE) await check(engine);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
