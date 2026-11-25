// Run against the packaged NSH Web build served at UI_TEST_URL.
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { mkdir, readFile } = require('node:fs/promises');
const path = require('node:path');
const { inflateSync } = require('node:zlib');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshotDir = process.env.NSH_SCREENSHOT_DIR;
const fixture = Buffer.from('第一行 – Toolkit\nsecond line\n');
const seed = 'nsh-converter-test-seed';
const privateSaveError = '/test-only/private/location/smf-secret-error';

function helpers(page, label) {
  const id = name => page.getByTestId(name);
  const button = name => page.getByRole('button', { name, exact: true });
  const tab = name => page.getByRole('tab', { name, exact: true });
  const route = async name => {
    const toggle = id('toolkit-nav-toggle');
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('toolkit-sidebar').getByRole('button', { name, exact: true }).click();
  };
  const navSettled = (width, open) => page.waitForFunction(({ width, open }) => {
    const rail = document.querySelector('[data-testid="toolkit-sidebar"]');
    const toggle = document.querySelector('[data-testid="toolkit-nav-toggle"]');
    return rail?.getBoundingClientRect().width === width
      && (rail.getAttribute('aria-hidden') !== 'true') === open
      && toggle?.getAttribute('aria-expanded') === String(open);
  }, { width, open });
  const pick = async (trigger, ...files) => {
    const pending = page.waitForEvent('filechooser');
    await id(trigger).click();
    await (await pending).setFiles(files);
  };
  const drop = (target, name, contents) => page.evaluate(({target, name, contents}) => {
    const root = document.querySelector(`[data-testid="${target}"]`);
    const files = new DataTransfer();
    files.items.add(new File([new Uint8Array(contents)], name));
    for (const type of ['dragenter', 'dragover', 'drop']) {
      root.dispatchEvent(new DragEvent(type, { dataTransfer: files, bubbles: true, cancelable: true }));
    }
  }, { target, name, contents: [...contents] });
  const download = async (trigger, name) => {
    const pending = page.waitForEvent('download');
    await id(trigger).filter({ visible: true }).click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    return readFile(await file.path());
  };
  const capture = async name => {
    if (!screenshotDir) return;
    await mkdir(screenshotDir, { recursive: true });
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await page.screenshot({ path: path.join(screenshotDir, `${label}-${name}.png`) });
  };
  return { id, tab, button, route, navSettled, pick, drop, download, capture };
}

const file = (name, buffer) => ({ name, buffer, mimeType: 'application/octet-stream' });

async function smf(page, h) {
  await h.route('SMF Container');
  await h.id('smf-open').waitFor();
  await h.capture('smf-empty');
  await h.pick('smf-open', file('sample.txt', fixture), file('other.bin', Buffer.from([0x00, 0xbd, 0x44])));
  await h.tab('other.bin').waitFor();
  await h.tab('sample.txt').click();
  await h.id('smf-hex-preview').getByText('00000000', { exact: true }).waitFor();
  await h.capture('smf-loaded');

  const compact = await h.download('smf-save-container', 'sample.txt.smf');
  assert.equal(compact.readUInt32LE(0), 0xDEAD_FED4);
  assert.equal(compact.readUInt32LE(4), fixture.length);
  assert.deepEqual(inflateSync(compact.subarray(8)), fixture);

  await page.getByRole('combobox', { name: '头部布局', exact: true }).click();
  await page.getByRole('option', { name: '64-bit · 16-byte header', exact: true }).click();
  await h.button('快速').click();
  const level = page.getByRole('slider', { name: 'zlib 级别', exact: true });
  assert.ok((await level.boundingBox()).height >= 12);
  await level.press('ArrowRight');
  assert.equal(await level.getAttribute('aria-valuenow'), '2');
  assert.equal(await h.id('smf-save-container').isDisabled(), true);
  await h.id('smf-rebuild').click();
  await h.id('smf-status').getByText('SMF 已重新压缩，可以导出。', { exact: true }).waitFor();
  const extended = await h.download('smf-save-container', 'sample.txt.smf');
  assert.equal(extended.readBigUInt64LE(0), 0xDEAD_FED4n);
  assert.equal(extended.readBigUInt64LE(8), BigInt(fixture.length));
  assert.deepEqual(inflateSync(extended.subarray(16)), fixture);
  const expected = crypto.createHash('md5').update(extended).digest('hex').toUpperCase();
  assert.equal((await h.download('smf-save-tag', 'sample.txt.tag.smf')).toString(), expected + '\r\n');
  await h.drop('smf-workspace', 'sample.txt.smf', extended);
  await h.tab('sample.txt.smf').waitFor();
  assert.deepEqual(await h.download('smf-save-payload', 'sample.txt'), fixture);
  await page.evaluate(message => {
    const create = URL.createObjectURL;
    URL.createObjectURL = () => {
      URL.createObjectURL = create;
      throw message;
    };
  }, privateSaveError);
  await h.id('smf-save-container').click();
  await h.id('smf-status').getByRole('alert').getByText(privateSaveError, { exact: true }).waitFor();
  await h.drop('smf-workspace', 'broken.smf', Buffer.from('not an SMF container'));
  await h.id('smf-status').getByRole('alert').getByText(/broken\.smf/).waitFor();
  await h.route('Compiled Text');
  await h.route('SMF Container');
  await h.tab('sample.txt.smf').waitFor();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForFunction(() => document.querySelector('[data-testid="smf-workspace"]').getBoundingClientRect().width <= 390);
  await h.navSettled(280, false);
  await page.getByText('64-bit / 16-byte', { exact: true }).first().waitFor();
  await h.capture('smf-narrow');
}

async function compiled(page, h) {
  await page.setViewportSize({ width: 1440, height: 960 });
  // A width sampled alone can be the previous desktop rail, before the
  // resize reaches NSH and reopens the dock. Do not toggle a dock in flight.
  await h.navSettled(256, true);
  await h.route('Compiled Text');
  await h.id('compiled-open').waitFor();
  await h.capture('compiled-empty');
  await h.pick('compiled-open', file('sample.txt', fixture));
  const text = h.id('compiled-editor-1');
  await text.waitFor();
  await h.capture('compiled-loaded');
  assert.equal(await h.id('compiled-process').isDisabled(), true);
  const seedField = () => h.id('compiled-workspace').locator('[data-testid="compiled-seed"]:visible input');
  await seedField().fill(seed);
  await h.button('64-bit').click();
  const level = page.getByRole('slider', { name: 'zlib 压缩级别', exact: true });
  await level.press('ArrowLeft');
  assert.equal(await level.getAttribute('aria-valuenow'), '8');
  await h.id('compiled-process').click();
  await h.id('compiled-status').getByText('编码完成，可以导出编译文件。', { exact: true }).waitFor();
  const encoded = await h.download('compiled-save-encoded', 'sample.txt.compiled');
  assert.match(encoded.toString(), /^[A-Za-z0-9+/=]+\s*$/);

  await h.drop('compiled-workspace', 'sample.txt.compiled', encoded);
  await h.tab('sample.txt.compiled').waitFor();
  await page.getByText('输入 Seed 后解码', { exact: true }).waitFor();
  assert.equal(await seedField().inputValue(), '');
  await seedField().fill('incorrect-seed');
  await h.id('compiled-process').filter({ visible: true }).click();
  await h.id('compiled-status').getByRole('alert').waitFor();
  await seedField().fill(seed);
  await h.id('compiled-process').filter({ visible: true }).click();
  const decoded = h.id('compiled-editor-2');
  await decoded.waitFor();
  assert.deepEqual(await h.download('compiled-save-text', 'sample.txt'), fixture);

  await decoded.evaluate(el => { el.converterInstance = true; });
  await h.route('SMF Container');
  await h.route('Compiled Text');
  await decoded.waitFor();
  assert.equal(await decoded.evaluate(el => el.converterInstance), true);
  await decoded.click({ position: { x: 25, y: 12 } });
  await page.keyboard.insertText('新增');
  await h.button('关闭 sample.txt.compiled').click();
  await h.button('放弃并关闭').waitFor();
  await h.button('取消').click();
  assert.match((await h.download('compiled-save-text', 'sample.txt')).toString(), /新增/);
  await page.setViewportSize({ width: 390, height: 844 });
  await decoded.waitFor();
  await page.waitForFunction(() => document.querySelector('[data-testid="compiled-workspace"]').getBoundingClientRect().width <= 390);
  await h.capture('compiled-narrow');
}

async function check(engine) {
  const browser = await engine.launch({
    headless: true,
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const page = await browser.newPage({ locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(20_000);
    const errors = [], workers = [];
    page.on('pageerror', error => { errors.push(error.message); console.error(error.message); });
    page.on('worker', worker => workers.push(worker.url()));
    await page.goto(url);
    const h = helpers(page, engine.name());
    await h.id('toolkit-sidebar').waitFor();
    await smf(page, h);
    await compiled(page, h);
    await page.setViewportSize({ width: 1440, height: 960 });
    const logs = await copyConverterLogs(page);
    for (const line of [
      '[SMF] [INFO] [OPEN] Opened sample.txt',
      '[SMF] [ERROR] [OPEN] Open broken.smf failed',
      '[SMF] [INFO] [ENCODE] Rebuilt sample.txt.smf',
      '[SMF] [INFO] [EXPORT] Exported sample.txt.smf (SMF)',
      '[SMF] [INFO] [EXPORT] Exported sample.txt.tag.smf (TAG)',
      '[SMF] [INFO] [EXPORT] Exported sample.txt (PAYLOAD)',
      '[SMF] [ERROR] [EXPORT] Export sample.txt.smf failed',
      '[COMPILED-TEXT] [INFO] [OPEN] Opened sample.txt',
      '[COMPILED-TEXT] [INFO] [ENCODE] Encoded sample.txt',
      '[COMPILED-TEXT] [ERROR] [DECODE] Decode sample.txt.compiled failed',
      '[COMPILED-TEXT] [INFO] [DECODE] Decoded sample.txt.compiled',
      '[COMPILED-TEXT] [INFO] [EXPORT] Exported sample.txt.compiled',
      '[COMPILED-TEXT] [INFO] [EXPORT] Exported sample.txt',
    ]) assert.ok(logs.includes(line), 'Missing Settings log: ' + line);
    const smfExports = logs.match(/\[SMF\] \[INFO\] \[EXPORT\] Exported sample\.txt\.smf \(SMF\)/g);
    assert.equal(smfExports.length, 2, 'the failed third export must not log success');
    for (const privateData of [seed, 'incorrect-seed', 'second line', privateSaveError]) {
      assert.ok(!logs.includes(privateData), 'logs redact all private conversion data');
    }
    assert.ok(workers.some(url => /\/smf-worker\.js/.test(url)));
    assert.ok(workers.some(url => /\/compiled-text-worker\.js/.test(url)));
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'SMF 32/64-bit + MD5 + Compiled Text round trips, retained editor and redacted tool logs: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
