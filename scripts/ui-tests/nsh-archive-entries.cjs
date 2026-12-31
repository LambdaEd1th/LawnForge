// The same payloads, from each archive browser, must reach the same editor.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');
const { readPng, readPngBytes } = require('./rsb/images.cjs');

const fixtures = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
// 3.5 s of silent mono audio from FFmpeg's anullsrc at 8 kHz, encoded
// with -c:a flac -metadata_header_padding 0. No external codec is needed in CI.
const flac = Buffer.from([
  'ZkxhQwAAACIEAAQAAAALAAANAfQA8AAAbWBb7kYd/vE9HqySVignfVfzhAAALAwAAABMYXZmNjMuMS4xMDIBAAAAFA',
  'AAAGVuY29kZXI9TGF2ZjYzLjEuMTAy//ikCADBAAAA2nb/+KQIAcYAAAC2Dv/4pAgCzwAAAAKG//ikCAPIAAAAbv7/',
  '+KQIBN0AAADrk//4pAgF2gAAAIfr//ikCAbTAAAAM2P/+KQIB9QAAABfG//4pAgI+QAAALm8//ikCAn+AAAA1cT/+K',
  'QICvcAAABhTP/4pAgL8AAAAA00//ikCAzlAAAAiFn/+KQIDeIAAADkIf/4pAgO6wAAAFCp//ikCA/sAAAAPNH/+KQI',
  'ELEAAAAd4v/4pAgRtgAAAHGa//ikCBK/AAAAxRL/+KQIE7gAAACpav/4pAgUrQAAACwH//ikCBWqAAAAQH//+KQIFq',
  'MAAAD09//4pAgXpAAAAJiP//ikCBiJAAAAfij/+KQIGY4AAAASUP/4pAgahwAAAKbY//h0CBsBX1QAAACCew==',
].join(''), 'base64');
const expected = { size: [4, 3], pixel: [23, 91, 140, 255] };
const sources = [
  ['PAK Archive', 'entries.pak'],
  ['DZip Archive', 'entries.dz'],
  ['RSB Archive', 'entries.rsb'],
  ['RSB Archive', 'entries.rsb', true],
];

async function check(browser, tool, file, logical = false) {
  const page = await browser.newPage({
    locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 },
  });
  try {
    const rsb = file.endsWith('.rsb');
    const id = key => page.getByTestId(key);
    const tab = page.getByRole('tab', { name: file, exact: true });
    const search = logical ? id('rsb-resource-search').locator('input')
      : rsb ? id('rsb-file-browser').getByPlaceholder('搜索当前位置')
      : id('archive-search').locator('input');
    const rows = id(logical ? 'rsb-resource-row' : rsb ? 'rsb-packet-file-row' : 'archive-file-row');
    const status = id(rsb ? 'rsb-status' : 'archive-status');
    const errors = [];
    let downloads = 0;
    page.on('pageerror', e => errors.push(e.message));
    page.on('download', () => downloads++);
    async function route(destination = tool) {
      const toggle = id('lawnforge-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
      await id('lawnforge-sidebar').getByRole('button', { name: destination, exact: true }).click();
    }
    async function download(trigger) {
      const pending = page.waitForEvent('download');
      await trigger.click();
      return pending;
    }
    async function locate(name) {
      await search.fill(name);
      const row = rows.filter({ hasText: name });
      await row.waitFor();
      return row;
    }
    async function retained(row, name) {
      await tab.waitFor();
      await row.waitFor();
      assert.equal(await search.inputValue(), name);
      if (rsb) {
        const check = row.getByTestId(logical ? 'rsb-resource-check' : 'rsb-file-check');
        assert.equal(await check.getAttribute('aria-checked'), 'true');
      } else {
        assert.equal(await row.getAttribute('aria-pressed'), 'true');
      }
    }

    await page.addInitScript(() => {
      // Keep copy assertions local to the test in both WebKit and Chromium.
      let clipboard = '';
      const revoke = URL.revokeObjectURL;
      window.releasedPreviews = new Set();
      URL.revokeObjectURL = function (url) {
        window.releasedPreviews.add(url);
        return revoke.call(this, url);
      };
      const exec = document.execCommand;
      document.execCommand = function(command, ...args) {
        return command === 'copy' ? false : exec.call(this, command, ...args);
      };
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText: async text => { clipboard = text; },
          readText: async () => clipboard,
          write: async ([item]) => {
            const png = await item.getType('image/png');
            window.copiedPreview = [...new Uint8Array(await png.arrayBuffer())];
          },
        },
      });
      // The player is a detached HTMLAudioElement. Check its actual lifetime
      // when closing a playing preview without using system audio.
      const play = HTMLMediaElement.prototype.play;
      HTMLMediaElement.prototype.play = function (...args) {
        window.lastPlayed = this;
        return play.apply(this, args);
      };
    });
    await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
    await route();
    const pending = page.waitForEvent('filechooser');
    await id(rsb ? 'rsb-open' : 'archive-open').click();
    await (await pending).setFiles(resolve(fixtures, file));
    await tab.waitFor();
    if (logical) {
      await id('rsb-show-resources').click();
      await id('rsb-catalog-ready').waitFor();
    } else if (rsb) {
      await id('rsb-packet-row').and(page.getByRole('row', { name: /^Entry_Previews_Common$/i })).dblclick();
      await id('rsb-packet-files').waitFor();
    }

    const dialog = id('rsb-preview-dialog');
    const inside = key => dialog.getByTestId(key);
    async function close() {
      await inside('rsb-preview-close').click();
      await dialog.waitFor({ state: 'hidden' });
    }
    async function capture(tag) {
      if (!process.env.NSH_SCREENSHOT_DIR) return;
      const label = logical ? 'logical' : file;
      await page.screenshot({ path: resolve(process.env.NSH_SCREENSHOT_DIR,
        `${browser.browserType().name()}-${label}-${tag}.png`) });
    }
    const item = name => page.getByRole('menuitem', { name, exact: true });
    async function exportOriginal(name, bytes) {
      const result = await download(inside('rsb-preview-export'));
      assert.equal(result.suggestedFilename(), name);
      assert.deepEqual(await readFile(await result.path()), bytes);
      await inside('rsb-preview-result').getByText('已导出', { exact: true }).waitFor();
    }
    async function menuPreview(name, mode) {
      const row = await locate(name);
      await row.click({ button: 'right' });
      await item('文本预览').waitFor();
      assert.equal(await item('Hex 预览').count(), 1);
      if (name === 'sample.txt') assert.equal(await item('预览').count(), 0);
      await item(mode).click();
      return row;
    }
    async function checkCopy(target, expected, position) {
      const open = async () => {
        await target.click({ button: 'right', position });
        await item('全选').waitFor();
        assert.equal(await item('剪切').count() + await item('粘贴').count(), 0);
      };
      await open();
      await item('全选').click();
      await item('全选').waitFor({ state: 'hidden' });
      await open();
      await item('复制').click();
      await page.waitForFunction(async text => await navigator.clipboard.readText() === text, expected);
    }
    async function play(name, format, original) {
      const row = await locate(name);
      await row.dblclick();
      await inside('archive-audio-preview').waitFor();
      await inside('wem-ready').waitFor();
      assert.equal(await inside('rsb-preview-format').innerText(), format);
      if (original) await exportOriginal(name, original);
      await inside('wem-mute').click();
      await inside('wem-play').click();
      await inside('wem-playing').waitFor();
      if (format === 'WAV') {
        await capture('audio');
        await inside('wem-play').click();
        await inside('wem-playing').waitFor({ state: 'hidden' });
        const seek = inside('wem-seek');
        const track = await seek.evaluate(node => ({ width: node.clientWidth, height: node.clientHeight }));
        await seek.click({ position: { x: 0.55 * track.width, y: track.height / 2 } });
        await inside('wem-position').filter({ hasText: '0:02' }).waitFor();
        await inside('wem-play').click();
        await inside('wem-playing').waitFor();
      }
      await close();
      await page.waitForFunction(() => window.lastPlayed?.paused && !window.lastPlayed.hasAttribute('src'));
      await retained(row, name);
    }
    for (const name of ['inner.rsb', 'hidden.json', 'hidden.png', 'hidden.ptx', 'hidden.bnk']) {
      const row = await locate(name);
      await row.dblclick();
      const message = '归档内的归档文件需要先导出才能打开。';
      await status.getByText(message, { exact: true }).waitFor();
      await retained(row, name);
      await dialog.waitFor({ state: 'hidden' });
    }
    for (const name of ['unknown.bin', 'malformed.png', 'broken.ogg']) {
      const row = await locate(name);
      await row.dblclick();
      await inside('archive-hex-preview').waitFor();
      if (name === 'unknown.bin') {
        const bytes = inside('rton-hex-byte');
        await bytes.first().waitFor();
        const first = async () => (await bytes.allInnerTexts()).slice(0, 4);
        assert.deepEqual(await first(), ['00', '02', '07', 'FF']);
        await inside('rton-hex-grid').press('ControlOrMeta+a');
        await page.keyboard.press('Delete');
        await page.keyboard.type('FF');
        assert.deepEqual(await first(), ['00', '02', '07', 'FF'], 'preview is read-only');
        await capture('hex');
      } else {
        await inside('archive-hex-fallback').waitFor();
      }
      await close();
      await retained(row, name);
    }

    for (const [name, content] of [
      ['sample.txt', 'text from archive'], ['sample.json', 'archive test'],
      ['sample.yaml', 'archive test'], ['sample.yml', 'archive test'],
      ['sample.toml', 'archive test'], ['settings.xml', 'archive test'],
      ['raw', '資料'], ['utf16.ini', '资料预览'],
    ]) {
      const row = await locate(name);
      await row.dblclick();
      const editor = inside('archive-text-preview');
      await editor.getByText(content).first().waitFor();
      assert.equal(await id('rton-workspace').filter({ visible: true }).count(), 0);
      if (name === 'sample.json') {
        await capture('text');
        await inside('archive-show-hex').click();
        await inside('archive-hex-preview').waitFor();
        assert.equal(await inside('rton-hex-byte').first().innerText(), '7B');
        await inside('archive-show-text').click();
        await editor.getByText(content).first().waitFor();
      }
      if (name === 'sample.txt') {
        await editor.click({ position: { x: 100, y: 22 } });
        await page.keyboard.press('ControlOrMeta+a');
        await page.keyboard.type('cannot change this');
        await editor.getByText(content).first().waitFor();
        await page.keyboard.press('Escape');
        await dialog.waitFor({ state: 'hidden' });
      } else {
        await close();
      }
      await retained(row, name);
    }
    if (!rsb) {
      // DZip/PAK learn that a renamed file is an archive only after reading it.
      const row = await menuPreview('hidden.json', 'Hex 预览');
      await status.getByText('归档内的归档文件需要先导出才能打开。', { exact: true }).waitFor();
      assert.equal(await dialog.count(), 0);
      await retained(row, 'hidden.json');
    }
    await play('sample.wav', 'WAV');
    assert.equal(downloads, 0, 'inline previews never save temporary files');

    // The file menu can override automatic routing without changing the
    // extracted bytes. Editors in the modal support only copy and select all.
    const textBytes = Buffer.from('text from archive');
    for (const mode of ['文本预览', 'Hex 预览']) {
      const row = await menuPreview('sample.txt', mode);
      if (mode === '文本预览') {
        const editor = inside('archive-text-preview');
        await editor.getByText('text from archive').first().waitFor();
        await checkCopy(editor, textBytes.toString(), { x: 108, y: 21 });
      } else {
        const first = inside('rton-hex-byte').first();
        assert.equal(await first.innerText(), '74');
        const hex = [...textBytes].map(n => n.toString(16).toUpperCase().padStart(2, '0')).join(' ');
        await checkCopy(first, hex);
      }
      await exportOriginal('sample.txt', textBytes);
      await close();
      await retained(row, 'sample.txt');
    }
    const utf16 = await locate('utf16.ini');
    await utf16.dblclick();
    await inside('archive-text-preview').getByText('资料预览').first().waitFor();
    await exportOriginal('utf16.ini', Buffer.from('\ufeff资料预览', 'utf16le'));
    await close();
    const binary = await menuPreview('sample.rton', 'Hex 预览');
    await inside('archive-hex-preview').waitFor();
    assert.deepEqual((await inside('rton-hex-byte').allInnerTexts()).slice(0, 4), ['52', '54', '4F', '4E']);
    await close();
    await retained(binary, 'sample.rton');

    for (const name of ['companion.png', 'no-extension']) {
      const row = await locate(name);
      if (file === 'entries.pak' && name === 'companion.png') {
        await row.click();
        await id('archive-open-entry').click();
      } else if (file === 'entries.dz' && name === 'companion.png') {
        await row.click({ button: 'right' });
        await page.getByRole('menuitem', { name: '预览', exact: true }).click();
      } else {
        await row.dblclick();
      }
      await id('rsb-image-preview').waitFor();
      const compact = file === 'entries.dz' && name === 'companion.png';
      if (compact) {
        await page.setViewportSize({ width: 390, height: 844 });
        await page.waitForFunction(() => document.querySelector('[data-testid="rsb-preview-canvas"]')?.clientWidth === 390);
        await id('rsb-image-preview').waitFor();
        assert.equal(await id('rsb-preview-copy').count(), 0);
        for (const control of ['close', 'export']) {
          const box = await id(`rsb-preview-${control}`).boundingBox();
          assert.ok(box && box.x >= 0 && box.x + box.width <= 391 && box.y + box.height <= 845);
        }
      }
      const previewUrl = await inside('rsb-image-preview').evaluate(node =>
        (node instanceof HTMLImageElement ? node : node.querySelector('img')).src);
      assert.match(previewUrl, /^blob:/);
      if (name === 'companion.png') {
        await capture('preview');
        await inside('rsb-preview-canvas').click({ button: 'right', position: { x: 18, y: 15 } });
        await page.getByRole('menuitem', { name: '复制图像', exact: true }).click();
        await inside('rsb-preview-result').getByText('已复制预览图像').waitFor();
        const bytes = Buffer.from(await page.evaluate(() => window.copiedPreview));
        assert.deepEqual(await readPngBytes(page, bytes), expected);
      }
      await id('rsb-preview-out').click();
      assert.deepEqual(await readPng(page, await download(id('rsb-preview-export'))), expected);
      await page.keyboard.press('Escape');
      await id('rsb-preview-dialog').waitFor({ state: 'hidden' });
      await page.waitForFunction(url => window.releasedPreviews.has(url), previewUrl);
      if (compact) await page.setViewportSize({ width: 1440, height: 960 });
      await retained(row, name);
    }

    for (const [name, ready] of [
      ['sample.rton', 'rton-hex'],
      ['message.compiled.txt', 'compiled-seed'],
      ['sample.xml', 'particle-emitter-row'],
      ['sample.reanim.json', 'reanim-workspace'],
      ['sample.newton', 'newton-group-row'],
      ['sample.cdat', 'crypt-workspace'],
      ['sample.smf', 'smf-save-payload'],
      ['sample.rsbp', 'rsb-patch-records-table'],
      ['sample.wem', 'wem-ready'],
      ['sample.bnk', 'bnk-section'],
      ['sample.pam', 'pam-gpu-ready'],
    ]) {
      const row = await locate(name);
      const before = downloads;
      await row.dblclick();
      await id(ready).filter({ visible: true }).first().waitFor({ timeout: 45_000 });
      if (name === 'sample.bnk') {
        const bank = id('bnk-workspace');
        await bank.getByRole('tab', { name, exact: true }).waitFor();
        await bank.getByTestId('bnk-section').and(bank.getByRole('button', { name: '内嵌媒体', exact: true })).click();
        const filter = bank.getByTestId('bnk-search').locator('input');
        await filter.fill('99');
        const media = bank.getByRole('button', { name: '99.wem', exact: true });
        await media.dblclick();
        const wem = id('wem-workspace');
        await wem.getByRole('tab', { name: '99.wem', exact: true }).waitFor();
        await wem.getByTestId('wem-ready').waitFor();
        await route('BNK Studio');
        await media.waitFor();
        assert.equal(await filter.inputValue(), '99');
      }
      assert.equal(downloads, before, 'opening an editor does not download a temporary file');
      if (name === 'sample.pam') {
        const zip = await readFile(await (await download(id('pam-sprites-export'))).path());
        const start = 30 + zip.readUInt16LE(26) + zip.readUInt16LE(28);
        assert.deepEqual(await readPngBytes(page, zip.subarray(start, start + zip.readUInt32LE(18))), expected);
      }
      await route();
      await retained(row, name);
    }
    if (file === 'entries.pak') {
      const add = async input => {
        const pending = page.waitForEvent('filechooser');
        await id('archive-add-files').click();
        await (await pending).setFiles(input);
      };
      // Export the complete BOM-prefixed document while reading a later page.
      const longText = Buffer.from('\ufeff' + 'One line · 資料 🍃\r\n'.repeat(7800));
      await add({ name: 'manual.txt', mimeType: 'text/plain', buffer: longText });
      await (await locate('manual.txt')).dblclick();
      await inside('archive-text-next').click();
      await inside('archive-preview-modes').getByText('2 / 2', { exact: true }).waitFor();
      await exportOriginal('manual.txt', longText);
      await close();
      await add(resolve(__dirname, '../../app/assets/home/sunflower-pam.webp'));
      await (await locate('sunflower-pam.webp')).dblclick();
      await inside('rsb-image-preview').waitFor();
      assert.equal(await inside('rsb-preview-format').innerText(), 'WebP');
      await close();
      await add({ name: 'sound.flac', mimeType: 'audio/flac', buffer: flac });
      await play('sound.flac', 'FLAC', flac);
      const ogg = require('./fixtures/wem-live-tones.cjs')[0];
      await add({ name: ogg.name, mimeType: ogg.mimeType, buffer: ogg.buffer });
      await play(ogg.name, 'Ogg', ogg.buffer);
    }
    assert.deepEqual(errors, []);
    console.log(browser.browserType().name(), file, logical ? 'logical' : 'physical',
      '11 handoffs including BNK → WEM, inline text, Hex, images, audio, blocked archives and restored selection: OK');
  } finally {
    await page.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
    try {
      for (const args of sources) await check(browser, ...args);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
