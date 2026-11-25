const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const raw = Buffer.from(Array.from({ length: 600 }, (_, index) => (index * 17 + 3) % 256));
const key = 'synthetic-private-key-for-log-test';

async function roundTrip(engine, options) {
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      locale: 'zh-CN',
      colorScheme: 'dark',
      viewport: { width: 1440, height: 960 },
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const tool = page.getByRole('button', { name: 'Crypt-Data', exact: true });
    if (screenshots && engine === chromium) {
      await tool.waitFor();
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, 'home-dark-1440.png') });
    }
    await tool.click({ timeout: 20000 });
    await page.getByText('加密或解密 PopCap Crypt-Data', { exact: true }).waitFor();
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-data-dark-1440.png') });
    }

    async function open(caption, name, buffer) {
      const chooserPromise = page.waitForEvent('filechooser');
      await page.getByRole('button', { name: caption, exact: true }).click();
      const chooser = await chooserPromise;
      await chooser.setFiles({ name, mimeType: 'application/octet-stream', buffer });
      await page.getByRole('tab', { name, exact: true }).waitFor();
    }

    async function exportFile(expectedName) {
      const downloadPromise = page.waitForEvent('download');
      await page.getByRole('button', { name: '导出结果', exact: true }).click();
      const download = await downloadPromise;
      assert.equal(download.suggestedFilename(), expectedName);
      return readFile(await download.path());
    }

    await open('选择文件', 'synthetic.bin', raw);
    const exportButton = page.getByRole('button', { name: '导出结果', exact: true });
    assert.ok(await exportButton.isDisabled());
    await page.waitForFunction(() => Number(getComputedStyle(document.querySelector('[data-testid="crypt-export"]')).opacity) < 0.5);
    await page.getByLabel('密钥', { exact: true }).fill(key);
    await page.getByRole('button', { name: '128', exact: true }).click();
    await page.getByRole('button', { name: '开始加密', exact: true }).click();
    const encrypted = await exportFile('synthetic.bin.cdat');
    assert.deepEqual(encrypted.subarray(0, 11), Buffer.from('CRYPT_RES\n\0'));
    assert.equal(encrypted.readBigUInt64LE(11), BigInt(raw.length));
    assert.notDeepEqual(encrypted.subarray(19, 19 + 128), raw.subarray(0, 128));
    assert.deepEqual(encrypted.subarray(19 + 128), raw.subarray(128));

    await page.getByRole('button', { name: "Ed1th's PvZ Toolkit", exact: true }).click();
    await page.getByRole('button', { name: '打开加密工具', exact: true }).click();
    await page.getByRole('tab', { name: 'synthetic.bin', exact: true }).waitFor();
    assert.ok(await exportButton.isEnabled());

    await page.getByTestId('crypt-workspace').evaluate((workspace, bytes) => {
      const dataTransfer = new DataTransfer();
      const file = new File([new Uint8Array(bytes)], 'synthetic.bin.cdat');
      dataTransfer.items.add(file);
      workspace.dispatchEvent(new DragEvent('drop', {
        bubbles: true,
        cancelable: true,
        dataTransfer,
      }));
    }, [...encrypted]);
    await page.getByRole('tab', { name: 'synthetic.bin.cdat', exact: true }).waitFor();
    await page.getByLabel('密钥', { exact: true }).fill(key);
    await page.getByRole('button', { name: '128', exact: true }).click();
    await page.getByRole('button', { name: '开始解密', exact: true }).click();
    assert.deepEqual(await exportFile('synthetic.bin'), raw);

    const logs = await copyConverterLogs(page);
    for (const line of [
      '[CRYPT-DATA] [INFO] [OPEN] Opened synthetic.bin (原始文件)',
      '[CRYPT-DATA] [INFO] [ENCRYPT] Processed synthetic.bin (600 -> 619 bytes)',
      '[CRYPT-DATA] [INFO] [OPEN] Opened synthetic.bin.cdat (CRYPT_RES)',
      '[CRYPT-DATA] [INFO] [DECRYPT] Processed synthetic.bin.cdat (619 -> 600 bytes)',
      '[CRYPT-DATA] [INFO] [EXPORT] Exported synthetic.bin.cdat',
      '[CRYPT-DATA] [INFO] [EXPORT] Exported synthetic.bin',
    ]) assert.ok(logs.split('\n').some(entry => entry.endsWith(line)), 'Missing Settings log: ' + line);
    assert.ok(!logs.includes(key), 'logs never include the Crypt-Data key');

    await page.getByRole('button', { name: '关闭 synthetic.bin.cdat', exact: true }).click();
    assert.equal(await page.getByRole('tab').count(), 1);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')
      ?.getBoundingClientRect().width === 280);
    await page.getByRole('button', { name: "Ed1th's PvZ Toolkit", exact: true }).click();
    const sidebar = page.getByTestId('toolkit-sidebar');
    const toggle = page.getByTestId('toolkit-nav-toggle');
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    await toggle.click();
    const mounted = await sidebar.elementHandle();
    await sidebar.getByRole('button', { name: 'Crypt-Data', exact: true }).click();
    await page.getByRole('tab', { name: 'synthetic.bin', exact: true }).waitFor();
    await sidebar.waitFor({ state: 'hidden' });
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    assert.ok(await sidebar.evaluate((node, previous) => node === previous, mounted));
    const stats = await page.getByTestId('crypt-summary-card').evaluateAll(cards =>
      cards.map(card => card.getBoundingClientRect().toJSON()));
    assert.equal(stats.length, 4);
    assert.ok(Math.abs(stats[0].y - stats[1].y) <= 1 && stats[1].x > stats[0].x);
    assert.ok(Math.abs(stats[2].y - stats[3].y) <= 1 && stats[2].y > stats[0].y);
    const flow = await page.getByTestId('crypt-flow-step').evaluateAll(cards =>
      cards.map(card => card.getBoundingClientRect().toJSON()));
    assert.equal(flow.length, 3);
    assert.ok(flow[0].bottom < flow[1].top && flow[1].bottom < flow[2].top, 'the compact file flow stacks its stages');
    assert.equal((await exportButton.textContent()).trim(), '', 'the compact export is visually icon-only');
    assert.ok(await exportButton.isEnabled(), 'the icon control retains its accessible label and saved result');
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-data-dark-390.png') });
    }
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: Crypt-Data round trip, redacted tool logs and compact navigation passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const selected = process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_ENGINE;
  const channel = process.env.PLAYWRIGHT_CHROMIUM_CHANNEL;
  if (!selected || selected === 'chromium') await roundTrip(chromium, channel ? { channel } : {});
  if (!selected || selected === 'webkit') await roundTrip(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
