// Generate fixtures with:
// RSB_PATCH_FIXTURE_DIR="$PWD/target/rsb-patch-fixtures" cargo test -p rsb-tool --no-default-features write_patch_fixtures_when_requested
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const base = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.RSB_PATCH_FIXTURE_DIR || resolve(__dirname, '../../target/rsb-patch-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const fixture = name => resolve(fixtures, name);

async function check(engine) {
  const browser = await engine.launch({
    headless: true,
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const page = await browser.newPage({
      locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(20_000);
    const workers = [], errors = [];
    page.on('worker', worker => workers.push(worker.url()));
    page.on('pageerror', error => { errors.push(error.message); console.error(error); });
    await page.goto(base);
    const id = name => page.getByTestId(name);
    const button = (name, scope = page) => scope.getByRole('button', { name, exact: true });
    const tab = name => page.getByRole('tab', { name, exact: true });
    const workspace = id('rsb-patch-workspace');
    const handle = workspace.getByTestId('tool-drawer-handle');
    const panel = id('tool-drawer-panel').filter({ visible: true });
    const dialog = id('rsb-patch-workflow');
    const table = id('rsb-patch-records-table');
    const recordCell = name => table.locator('[data-testid^="rsb-patch-record-"]:not([data-testid^="rsb-patch-record-status-"])')
      .filter({ has: page.getByText(name, { exact: true }) });
    const record = recordCell('Data_Common');
    const textures = recordCell('Textures_768');
    const recordBadge = async (cell, value) => {
      const name = await cell.getAttribute('data-testid');
      const badge = name.replace('record-', 'record-status-');
      await table.getByTestId(badge).getByText(value, { exact: true }).waitFor();
    };
    const pressRecord = async cell => {
      await cell.waitFor();
      const [body, row] = await Promise.all([table.boundingBox(), cell.boundingBox()]);
      assert.ok(body && row, 'the grid and its rendered record are visible');
      // DataTable has a hit layer above its cells: send an actual press to
      // the record's coordinates through the grid, just as a user does.
      await table.click({ position: { x: row.x - body.x + row.width / 2, y: row.y - body.y + row.height / 2 } });
    };
    const details = id('rsb-patch-details');
    const status = id('rsb-patch-status');
    const search = id('rsb-patch-search').locator('input');

    const route = async name => {
      const toggle = id('toolkit-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
      await button(name, id('toolkit-sidebar')).click();
    };
    const drawer = async name => {
      if (await handle.getAttribute('aria-expanded') !== 'true') await handle.click();
      await button(name, panel).click();
    };
    const pick = async (trigger, file) => {
      const pending = page.waitForEvent('filechooser');
      await trigger.click();
      await (await pending).setFiles(typeof file === 'string' ? fixture(file) : file);
    };
    const download = async (trigger, name) => {
      const pending = page.waitForEvent('download');
      await trigger.click();
      const file = await pending;
      assert.equal(file.suggestedFilename(), name);
      return readFile(await file.path());
    };
    const drop = async (name, bytes) => {
      await id('rsb-patch-workspace').evaluate((el, { name, bytes }) => {
        const files = new DataTransfer();
        files.items.add(new File([new Uint8Array(bytes)], name));
        for (const type of ['dragenter', 'dragover', 'drop']) {
          el.dispatchEvent(new DragEvent(type, { dataTransfer: files, bubbles: true, cancelable: true }));
        }
      }, { name, bytes: [...bytes] });
    };

    await id('toolkit-sidebar').waitFor();
    await route('RSB Patch');
    await button('创建补丁').click();
    await dialog.waitFor();
    assert.equal(await button('创建补丁', dialog).isDisabled(), true);
    await pick(button('Before archive', dialog), 'before.rsb');
    await dialog.getByText('before.rsb', { exact: true }).waitFor();
    await pick(button('After archive', dialog), 'after.rsb');
    await dialog.getByText('after.rsb', { exact: true }).waitFor();
    await button('创建补丁', dialog).click();
    await tab('after.rsbpatch').waitFor();
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(await table.getAttribute('role'), 'grid');
    const deltaHeader = table.getByRole('columnheader', { name: 'Delta', exact: true });
    await deltaHeader.waitFor();
    await recordBadge(record, 'Changed');
    await recordBadge(textures, 'Reused');
    const headerBounds = await deltaHeader.boundingBox();
    const cellBounds = await record.locator('xpath=ancestor::*[@role="cell"][1]').boundingBox();
    assert.equal(Math.round(headerBounds.height), 31, 'records title row keeps its original height');
    assert.equal(Math.round(cellBounds.height), 37, 'records body row keeps its original height');
    await pressRecord(record);
    await details.getByText('Before MD5', { exact: true }).waitFor();
    await details.getByText(/^[\da-f]{32}$/).waitFor();
    await search.focus();
    await page.keyboard.press('Tab');
    assert.ok(await table.evaluate(node => node.contains(document.activeElement)), 'Tab enters the native records grid');
    await page.keyboard.press('ArrowUp');
    await details.getByText('Textures_768', { exact: true }).waitFor();
    await page.keyboard.press('ArrowDown');
    await details.getByText('Data_Common', { exact: true }).waitFor();
    if (screenshots) {
      await page.screenshot({ path: resolve(screenshots, `rsb-patch-${engine.name()}-loaded.png`) });
    }
    await search.fill('not-a-packet');
    await record.waitFor({ state: 'hidden' });
    await search.fill('textures');
    await pressRecord(textures);
    await details.getByText('Textures_768', { exact: true }).waitFor();
    await search.fill('data');
    await textures.waitFor({ state: 'hidden' });
    await record.waitFor();
    await route('SMF Container');
    await route('RSB Patch');
    assert.equal(await search.inputValue(), 'data');

    await handle.click();
    const stored = await download(button('导出补丁', panel), 'after.rsbpatch');
    assert.deepEqual(stored, await readFile(fixture('after.rsbpatch')));
    const privateSaveError = 'Synthetic write error in /private/test/rsbp-should-not-log/out.rsbpatch';
    await page.evaluate(message => {
      const create = URL.createObjectURL;
      URL.createObjectURL = () => {
        URL.createObjectURL = create;
        throw message;
      };
    }, privateSaveError);
    await button('导出补丁', panel).click();
    await status.getByText(privateSaveError).waitFor();
    await drawer('应用补丁');
    await dialog.getByText('after.rsbpatch', { exact: true }).waitFor();
    await pick(button('Before archive', dialog), 'after.rsb');
    await button('应用并导出', dialog).click();
    await id('rsb-patch-workflow-status').getByRole('alert').filter({ hasText: /MD5 mismatch/i }).waitFor();
    await pick(button('Before archive', dialog), 'before.rsb');
    const after = await download(button('应用并导出', dialog), 'after.rsb');
    assert.deepEqual(after, await readFile(fixture('after.rsb')));
    await dialog.waitFor({ state: 'hidden' });

    await drop('invalid.rsbpatch', Buffer.from('not RSBP'));
    await status.getByRole('alert').waitFor();
    await tab('after.rsbpatch').waitFor();
    await drop('saved.rsbpatch', stored);
    await tab('saved.rsbpatch').waitFor();
    await drawer('创建补丁');
    await pick(button('Before archive', dialog), 'before.rsb');
    await pick(button('After archive', dialog), 'after.rsb');
    await button('Raw', dialog).click();
    await button('创建补丁', dialog).click();
    await dialog.waitFor({ state: 'hidden' });
    await status.getByText(/已创建 after.rsbpatch/).waitFor();
    await handle.click();
    const raw = await download(button('导出补丁', panel), 'after.rsbpatch');
    assert.deepEqual(raw, await readFile(fixture('raw.rsbpatch')));
    await drawer('应用补丁');
    assert.equal(await button('Raw', dialog).getAttribute('aria-selected'), 'true');
    await pick(button('Before archive', dialog), 'before.rsb');
    const normalized = await download(button('应用并导出', dialog), 'after.rsb');
    await dialog.waitFor({ state: 'hidden' });

    await page.setViewportSize({ width: 390, height: 844 });
    await details.waitFor({ state: 'hidden' });
    await table.getByRole('columnheader', { name: 'Delta', exact: true }).waitFor({ state: 'hidden' });
    await record.waitFor();
    await drawer('应用补丁');
    await dialog.waitFor();
    await button('取消', dialog).click();
    await dialog.waitFor({ state: 'hidden' });

    // Raw re-compression is not byte-deterministic across native zlib and Wasm.
    // Reopen the actual download and verify the logical content it rebuilt.
    await route('RSB Archive');
    await pick(id('rsb-open'), {
      name: 'normalized.rsb', buffer: normalized, mimeType: 'application/octet-stream',
    });
    await tab('normalized.rsb').waitFor();
    await id('rsb-show-resources').click();
    await id('rsb-catalog-ready').waitFor();
    await id('rsb-resource-search').locator('input').fill('CONFIG');
    await button('CONFIG').click();
    assert.equal(
      (await download(button('导出所选 (1)'), 'config.txt')).toString(),
      'changed packet contents',
    );
    assert.ok(workers.some(url => /\/rsb-patch-worker\.js/.test(url)), workers);
    await page.setViewportSize({ width: 1440, height: 960 });
    const logs = (await copyConverterLogs(page))
      .split('\n').filter(line => line.includes('[RSBP] '))
      .map(line => line.replace(/^\[\d\d:\d\d:\d\d\] /, ''));
    assert.deepEqual(logs, [
      '[RSBP] [INFO] [CREATE] Created after.rsbpatch',
      '[RSBP] [INFO] [EXPORT] Exported after.rsbpatch',
      '[RSBP] [ERROR] [EXPORT] Could not export patch',
      '[RSBP] [ERROR] [APPLY] Could not rebuild or export archive',
      '[RSBP] [INFO] [APPLY] Rebuilt and exported after.rsb',
      '[RSBP] [ERROR] [OPEN] Could not open patch',
      '[RSBP] [INFO] [OPEN] Opened saved.rsbpatch',
      '[RSBP] [INFO] [CREATE] Created after.rsbpatch',
      '[RSBP] [INFO] [EXPORT] Exported after.rsbpatch',
      '[RSBP] [INFO] [APPLY] Rebuilt and exported after.rsb',
    ], 'copyable logs record completed attempts but no cancelled operation, raw path, or MD5');
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'RSBP Stored byte match and Raw rebuild, MD5, records, mobile dialog, redacted operation logs: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
