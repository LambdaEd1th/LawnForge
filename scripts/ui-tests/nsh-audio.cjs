const assert = require('node:assert/strict');
const { access, readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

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
    const sidebar = id('toolkit-sidebar');
    const toggle = id('toolkit-nav-toggle');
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
  const drawer = async (workspace, open) => {
    const panel = workspace.getByTestId('tool-drawer-panel');
    if (await panel.isVisible() !== open) await workspace.getByTestId('tool-drawer-handle').click();
    await panel.waitFor({ state: open ? 'visible' : 'hidden' });
    return panel;
  };
  const capture = async name => {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${engine}-${name}.png`) });
  };
  return { id, button, route, pick, download, select, drawer, capture };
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
  const seek = h.id('wem-seek');
  await seek.waitFor();
  // Seek while paused, so the retained position is independent of clocks.
  const area = await seek.boundingBox();
  assert.ok(area?.width > 30);
  await page.mouse.click(area.x + 0.74 * area.width, area.y + area.height / 2);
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
  const adpcm = page.getByRole('option', { name: 'ADPCM WEM', exact: true });
  await adpcm.waitFor();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Escape');
  await adpcm.waitFor({ state: 'hidden' });
  assert.ok(await selectedFormat('PCM WEM').isVisible());
  assert.ok(await h.id('wem-save').isVisible(), 'cancelling the dropdown keeps the converted output');
  await h.select('输出格式', 'ADPCM WEM');
  await selectedFormat('ADPCM WEM').waitFor();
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
    return source && player && player.top >= source.bottom;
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
  await h.id('wem-empty-copy').getByText('↔', { exact: true }).waitFor();
  const record = await bounds('wem-record');
  const wave = await bounds('wem-empty-wave');
  const copy = await bounds('wem-empty-copy');
  const button = await bounds('wem-open');
  assert.ok(record.x + record.width < copy.x, 'desktop places the record beside the copy');
  assert.ok(wave.y < record.y + record.height && wave.width > record.width,
    'desktop waveform overlaps the vinyl and spans the artwork column');
  assert.ok(Math.abs(button.width - 132) < 2 && Math.abs(button.height - 42) < 2,
    'preserve the compact 132 × 42 audio picker');

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => {
    const box = name => document.querySelector('[data-testid="' + name + '"]')?.getBoundingClientRect();
    const record = box('wem-record'), copy = box('wem-empty-copy');
    return record && copy && record.bottom < copy.top;
  });
  const panel = await bounds('wem-empty');
  const phoneButton = await bounds('wem-open');
  assert.ok(Math.abs(panel.height - 610) < 2, 'compact panel restores the original 610-point layout');
  assert.ok(Math.abs(phoneButton.x + phoneButton.width / 2 - 195) < 2,
    'compact picker stays centered and below the artwork');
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

function soundBank(wire, alternate, lossless) {
  const hirc = Buffer.concat([u32s(1), Buffer.from([4]), u32s(9, 42), Buffer.from([1]), u32s(800)]);
  return Buffer.concat([
    chunk('BKHD', Buffer.concat([u32s(140, 7, 2), headerExtra])),
    chunk('DIDX', u32s(99, 0, wire.length, 123, wire.length, alternate.length)),
    chunk('DATA', Buffer.concat([wire, alternate])),
    chunk('HIRC', hirc),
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

async function bnk(page, h, { wire, alternate }) {
  const app = h.id('bnk-workspace');
  const status = app.getByTestId('bnk-status');
  const pickSection = name => app.getByTestId('bnk-section').and(h.button(app, name)).click();
  const row = name => app.getByTestId('bnk-row').and(h.button(app, name));
  const inspector = app.getByTestId('bnk-inspector');
  const openTab = app.getByTestId('bnk-open-tab');
  const mode = app.getByTestId('bnk-parse-mode');
  const strict = soundBank(wire, alternate, false);
  const fallback = soundBank(wire, wire, true);

  await h.route('BNK Archive');
  await h.pick(app.getByTestId('bnk-open'), 'strict.bnk', strict);
  await mode.filter({ hasText: '严格模式' }).waitFor();
  let panel = await h.drawer(app, true);
  await h.button(panel, '校验当前 BNK').click();
  await status.filter({ hasText: '通过基础校验与严格兼容性校验' }).waitFor();
  await h.drawer(app, false);
  await h.pick(openTab, 'preserved.bnk', fallback);
  await mode.filter({ hasText: '保留模式' }).waitFor();
  await app.getByTestId('bnk-fallback').waitFor();
  await h.capture('bnk-desktop');
  panel = await h.drawer(app, true);
  await h.button(panel, '校验当前 BNK').click();
  await status.filter({ hasText: '基础校验通过，但未满足严格块顺序' }).waitFor();
  await h.drawer(app, false);

  const bankId = inspector.getByTestId('bnk-bank-id').locator('input');
  const language = inspector.getByTestId('bnk-language').locator('input');
  const applyHeader = h.button(inspector, '应用 BKHD 更改');
  const overview = app.getByTestId('bnk-browser');
  for (const field of [bankId, language]) {
    assert.equal(await field.getAttribute('inputmode'), 'numeric');
    assert.equal(await field.evaluate(node => getComputedStyle(node).textAlign), 'right');
  }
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
  const editor = inspector.getByTestId('bnk-hirc-editor');
  const applyJson = h.button(inspector, '应用 JSON');
  const typeJson = async text => {
    await editor.click({ position: { x: 44, y: 20 } });
    await page.keyboard.press(`${MOD}+a`);
    await page.keyboard.insertText(text);
  };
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
  assert.deepEqual(await h.download(h.button(inspector, '提取 WEM'), '99.wem'), wire);
  await h.button(inspector, '在 WEM Audio 中打开').click();
  const wem = h.id('wem-workspace');
  await wem.getByRole('tab', { name: '99.wem', exact: true }).waitFor();
  await wem.getByTestId('wem-ready').waitFor();
  await h.route('BNK Archive');
  assert.equal(await search.inputValue(), '99');
  const replace = h.button(inspector, '替换 WEM');
  await h.pick(replace, 'invalid.wem', Buffer.from('bad'));
  await status.filter({ hasText: '所选文件不是 RIFF/RIFX WEM 音频' }).waitFor();
  await h.pick(replace, 'alternate.wem', alternate);
  await status.filter({ hasText: '99.wem 已替换为 alternate.wem' }).waitFor();

  panel = await h.drawer(app, true);
  const rebuilt = await h.download(h.button(panel, '重建并另存当前 BNK'), 'preserved.bnk');
  await h.drawer(app, false);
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
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
    'narrow SoundBank stays within the viewport');

  // Keep BNK visible across the actual breakpoint before leaving for another
  // tool. A mixed old width / new height used to rebuild its search DOM inside
  // WebKit's own ResizeObserver delivery (and reported a page error).
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => {
    const sidebar = document.querySelector('[data-testid="toolkit-sidebar"]');
    const browser = document.querySelector('[data-testid="bnk-browser"]');
    return sidebar?.getBoundingClientRect().width === 256 && browser?.getBoundingClientRect().height > 550;
  });
  assert.equal(await search.inputValue(), '123');
  assert.deepEqual(await h.download(h.button(inspector, '提取 WEM'), '123.wem'), wire);
}

// Optional archive fixtures:
// NSH_AUDIO_FIXTURE_DIR="$PWD/target/nsh-audio-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test -p toolkit-nsh --lib write_audio_fixtures_when_requested
async function archiveHandoffs(page, h, engine) {
  const dir = fixtureDir;
  const pakBytes = await readFile(resolve(dir, 'audio.pak')).catch(() => null);
  if (!pakBytes) return;
  let downloads = 0;
  page.on('download', () => downloads++);
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')
    ?.getBoundingClientRect().width === 256);
  await h.route('PAK Archive');
  await h.pick(h.id('archive-open'), 'audio.pak', pakBytes);
  await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), 'pak-audio.wem')).dblclick();
  const wem = h.id('wem-workspace');
  await wem.getByRole('tab', { name: 'pak-audio.wem', exact: true }).waitFor();
  await wem.getByTestId('wem-ready').waitFor();
  if (await access(resolve(dir, 'audio.rsb')).then(() => true, () => false)) {
    await h.route('RSB Archive');
    await h.pick(h.id('rsb-open'), 'audio.rsb', await readFile(resolve(dir, 'audio.rsb')));
    await page.getByRole('tab', { name: 'audio.rsb', exact: true }).waitFor();
    await h.id('rsb-show-resources').click();
    await h.id('rsb-catalog-ready').waitFor();
    const search = h.id('rsb-resource-search').locator('input');
    await search.fill('rsb-audio.wem');
    await h.id('rsb-resource-row').filter({ hasText: 'rsb-audio.wem' }).click();
    await h.id('rsb-open-resource').click();
    await wem.getByRole('tab', { name: 'rsb-audio.wem', exact: true }).waitFor();
    await wem.getByTestId('wem-ready').waitFor();
    await h.route('RSB Archive');
    await search.fill('rsb-bank.bnk');
    await h.id('rsb-resource-row').filter({ hasText: 'rsb-bank.bnk' }).click();
    await h.id('rsb-open-resource').click();
    const bnk = h.id('bnk-workspace');
    await bnk.getByRole('tab', { name: 'rsb-bank.bnk', exact: true }).waitFor();
    await bnk.getByTestId('bnk-parse-mode').filter({ hasText: '严格模式' }).waitFor();
    console.log(`${engine}: RSB → WEM and BNK in-memory handoffs passed`);
  }
  assert.equal(downloads, 0, 'archive handoffs do not save temporary files');
  console.log(`${engine}: PAK → WEM in-memory handoff passed`);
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
      console.log(`${engine.name()}: BNK strict/fallback parse, validated edits, WEM handoff, rebuilt bytes and narrow UI passed`);
      await archiveHandoffs(page, h, engine.name());
      await compressedInputs(h, engine.name());
    }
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
