const assert = require('node:assert/strict');
const { readFile, mkdtemp, mkdir, copyFile, rm } = require('node:fs/promises');
const { tmpdir } = require('node:os');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const fixtures = process.env.NSH_AUDIO_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-audio-fixtures');
const sample = name => resolve(fixtures, name);
const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';

async function check(browser, source) {
  const engine = browser.browserType().name();
  const page = await browser.newPage({
    locale: 'zh-CN', colorScheme: 'dark', reducedMotion: 'reduce', viewport: { width: 1440, height: 960 },
  });
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.setDefaultTimeout(15_000);
  const id = key => page.getByTestId(key);
  const button = (scope, name) => scope.getByRole('button', { name, exact: true });
  const section = name => id('bnk-section').and(button(id('bnk-workspace'), name)).click();
  const row = name => id('bnk-row').and(button(id('bnk-browser'), name));
  const inspector = id('bnk-inspector');
  async function route(name) {
    const nav = id('lawnforge-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') !== 'true') await nav.click();
    await button(id('lawnforge-sidebar'), name).click();
  }
  async function pick(trigger, paths) {
    const pending = page.waitForEvent('filechooser');
    await id(trigger).click();
    await (await pending).setFiles(paths);
  }
  async function download(key, name, bytes) {
    const pending = page.waitForEvent('download');
    await id(key).click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    assert.deepEqual(await readFile(await file.path()), bytes);
  }
  const full = await readFile(sample('99.wem'));
  const prefix = full.subarray(0, 512);
  const temp = await mkdtemp(resolve(tmpdir(), 'lawnforge-links-'));
  try {
    await page.goto(url);
    if (source === 'folder') {
      await route('BNK Studio');
      await pick('bnk-open', sample('media.bnk'));
      await section('内嵌媒体');
      await id('bnk-match-error').filter({ hasText: '未找到' }).waitFor();
      assert.equal(await id('bnk-media-replace').count(), 0);
      await download('bnk-media-export', '99.prefetch.wem', prefix);
      const wrong = Buffer.from(full);
      wrong[256] ^= 1;
      await pick('bnk-open-tab', { name: '99.wem', buffer: wrong, mimeType: 'application/octet-stream' });
      await id('bnk-match-error').filter({ hasText: '不匹配' }).waitFor();
      assert.equal(await id('bnk-media-export-full').count(), 0);
      await mkdir(resolve(temp, 'audio'));
      await copyFile(sample('sources.bnk'), resolve(temp, 'sources.bnk'));
      await copyFile(sample('media.bnk'), resolve(temp, 'media.bnk'));
      await copyFile(sample('99.wem'), resolve(temp, 'audio', '99.wem'));
      await copyFile(sample('99.wem'), resolve(temp, 'audio', '501.WEM'));
      await pick('bnk-link-folder', temp);
    } else {
      await route('RSB Archive');
      await pick('rsb-open', sample('linked.rsb'));
      await page.getByRole('tab', { name: 'linked.rsb', exact: true }).waitFor();
      if (source === 'logical') {
        await id('rsb-show-resources').click();
        await id('rsb-catalog-ready').waitFor();
        await id('rsb-resource-search').locator('input').fill('media.bnk');
        await id('rsb-resource-row').filter({ hasText: /media\.bnk/i }).dblclick();
      } else {
        await id('rsb-packet-row').and(page.getByRole('row', { name: /^Banks_Common$/i })).dblclick();
        await id('rsb-packet-file-row').filter({ hasText: /media\.bnk/i }).dblclick();
      }
      await section('内嵌媒体');
      if (source === 'physical') {
        // All later reads, including the full external WEM and other bank,
        // must work after releasing the originating RSB tab.
        await route('RSB Archive');
        await button(id('rsb-workspace'), '关闭 linked.rsb').click();
        await id('rsb-empty').waitFor();
        await route('BNK Studio');
      }
    }

    await id('bnk-match-verified').waitFor();
    await id('bnk-audio-info').filter({ hasText: 'PCM' }).filter({ hasText: '16000 Hz' }).waitFor();
    assert.equal(await id('bnk-media-replace').count(), 0);
    await download('bnk-media-export', '99.prefetch.wem', prefix);
    await download('bnk-media-export-full', '99.wem', full);
    await row('99.wem').click({ button: 'right' });
    await page.getByRole('menuitem', { name: 'Hex 预览' }).click();
    await id('archive-hex-preview').waitFor();
    await download('rsb-preview-export', '99.prefetch.wem', prefix);
    await id('rsb-preview-close').click();
    await id('rsb-preview-dialog').waitFor({ state: 'hidden' });
    await row('99.wem').click({ button: 'right' });
    await page.getByRole('menuitem', { name: '音频预览' }).click();
    await id('rsb-preview-dialog').getByTestId('wem-ready').waitFor();
    await download('rsb-preview-export', '99.wem', full);
    await id('rsb-preview-close').click();
    await id('rsb-preview-dialog').waitFor({ state: 'hidden' });
    await row('99.wem').dblclick();
    await id('wem-workspace').getByRole('tab', { name: '99.wem', exact: true }).waitFor();
    await id('wem-ready').waitFor();
    await route('BNK Studio');
    await id('bnk-link-object').filter({ hasText: '#721' }).click();
    await id('bnk-hirc-properties').filter({ hasText: '721' }).waitFor();
    await row('Sound #721').waitFor();
    assert.equal(await id('bnk-search').locator('input').inputValue(), '#721');
    assert.equal(await id('bnk-link-media').count(), 1, 'one target, including for a relinked open bank');
    if (source === 'physical' && process.env.NSH_SCREENSHOT_DIR) {
      await page.screenshot({ path: resolve(process.env.NSH_SCREENSHOT_DIR, engine + '-bnk-source.png') });
    }
    await id('bnk-link-media').click();
    await row('99.wem').waitFor();
    assert.equal(await id('bnk-search').locator('input').inputValue(), '#99');
    await id('bnk-match-verified').waitFor();
    assert.equal(await id('bnk-workspace').getByRole('tab', { name: /^media\.bnk$/i }).count(), 1);
    if (source === 'physical' && process.env.NSH_SCREENSHOT_DIR) {
      await page.screenshot({ path: resolve(process.env.NSH_SCREENSHOT_DIR, engine + '-bnk-prefetch.png') });
    }
    await id('bnk-link-object').click();
    await id('bnk-search').locator('input').fill('722');
    await row('Sound #722').click();
    await id('bnk-link-media').filter({ hasText: '501.wem' }).click();
    await row('501.wem').waitFor();
    await id('bnk-match-verified').waitFor();
    assert.equal(await inspector.getByTestId('bnk-media-replace').count(), 0);
    await download('bnk-media-export', '501.wem', full);
    await id('bnk-link-object').click();
    await row('Sound #722').waitFor();
    if (source === 'physical') {
      // The RSB companion set must never resolve a loose bank from another source.
      await pick('bnk-open-tab', {
        name: 'isolated.bnk', buffer: await readFile(sample('media.bnk')), mimeType: 'application/octet-stream',
      });
      await id('bnk-workspace').getByRole('tab', { name: 'isolated.bnk' }).waitFor();
      await section('内嵌媒体');
      await id('bnk-match-error').filter({ hasText: '未找到' }).waitFor();
      assert.equal(await id('bnk-link-object').count(), 0);
    } else if (source === 'folder') {
      await id('bnk-workspace').getByRole('tab', { name: 'media.bnk', exact: true }).click();
      await id('bnk-match-verified').waitFor();
      await pick('bnk-open-tab', [sample('99.wem'), sample('99.wem')]);
      await id('bnk-match-error').filter({ hasText: '多个候选' }).waitFor();
      assert.equal(await id('bnk-media-export-full').count(), 0);
      await download('bnk-media-export', '99.prefetch.wem', prefix);
    }
    assert.deepEqual(errors, []);
    console.log(engine, source, 'cross-bank HIRC, verified WEM handoff, preview, prefix and stream export passed');
  } catch (error) {
    console.error(engine, source, errors, (await page.locator('body').innerText()).slice(-1200));
    throw error;
  } finally {
    await page.close();
    await rm(temp, { recursive: true, force: true });
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_ENGINE && engine.name() !== process.env.NSH_TEST_ENGINE) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const source of ['physical', 'logical', 'folder']) await check(browser, source);
    } finally {
      await browser.close();
    }
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
