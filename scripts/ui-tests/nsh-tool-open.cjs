// RSB_TOOL_OPEN_FIXTURE_PATH="$PWD/target/resource-tool-open.rsb" cargo test -p rsb-tool --no-default-features write_tool_open_fixture_when_requested
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { basename, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixture = process.env.RSB_TOOL_OPEN_FIXTURE_PATH || resolve(__dirname, '../../target/resource-tool-open.rsb');

async function check(engine) {
  const browser = await engine.launch(engine === chromium ? {
    ...(process.env.PLAYWRIGHT_CHROMIUM_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
    args: ['--enable-unsafe-webgpu'],
  } : {});
  try {
    const page = await browser.newPage({
      locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(30_000);
    let downloads = 0;
    const errors = [];
    page.on('download', () => downloads++);
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const rsb = id('rsb-resources');
    const rton = id('rton-workspace');
    const pam = id('pam-workspace');
    const compiled = id('compiled-workspace');
    const button = (name, scope = page) => scope.getByRole('button', { name, exact: true });
    const tab = name => page.getByRole('tab', { name, exact: true });
    const search = id('rsb-resource-search').locator('input');
    const row = name => rsb.getByTestId('rsb-resource-row').and(button(name, rsb));
    const restoredRsb = async query => {
      await route('RSB Archive');
      await id('rsb-catalog-ready').waitFor();
      assert.equal(await search.inputValue(), query);
      await tab(basename(fixture)).waitFor();
      assert.equal(await id('rsb-open-resource').isEnabled(), true);
      assert.equal(await id('rsb-unsaved').count(), 0);
    };

    async function route(name) {
      if (!await id('toolkit-sidebar').isVisible()) await id('toolkit-nav-toggle').click();
      await button(name, id('toolkit-sidebar')).click();
    }
    async function download(trigger, name) {
      const pending = page.waitForEvent('download');
      await trigger.click();
      const file = await pending;
      assert.equal(file.suggestedFilename(), name);
      return readFile(await file.path());
    }

    await id('toolkit-sidebar').waitFor();
    await route('RSB Archive');
    const pending = page.waitForEvent('filechooser');
    await id('rsb-open').click();
    await (await pending).setFiles(fixture);
    await tab(basename(fixture)).waitFor();
    await id('rsb-show-resources').click();
    await id('rsb-catalog-ready').waitFor();

    await search.fill('resources.rton');
    const rtonRow = rsb.getByTestId('rsb-resource-row').filter({ hasText: /resources\.rton/i });
    await rtonRow.click();
    await id('rsb-open-resource').click();
    await tab('resources.rton').waitFor();
    await rton.getByTestId('rton-hex').waitFor();
    assert.equal(downloads, 0, 'handoff does not download a temporary file');
    const handle = rton.getByTestId('tool-drawer-handle');
    await handle.click();
    await rton.getByTestId('rton-mode-json').click();
    await handle.click();
    const editor = rton.locator('[data-testid^="rton-code-editor-"]:visible');
    await editor.waitFor();
    await handle.click();
    const resources = JSON.parse((await download(rton.getByTestId('rton-save'), 'resources.json')).toString());
    assert.deepEqual(resources.unknown, { keep: true });
    assert.equal(resources.slot_count, 4);
    await handle.click();
    await restoredRsb('resources.rton');

    await search.fill('SPROUT');
    await row('SPROUT').dblclick();
    await tab('sprout.pam').waitFor();
    await pam.getByTestId('pam-gpu-ready').waitFor({ timeout: 45_000 });
    assert.equal(downloads, 1);
    const zip = await download(pam.getByTestId('pam-sprites-export'), 'sprout_sprites.zip');
    assert.equal(zip.readUInt32LE(0), 0x04034b50);
    const nameLength = zip.readUInt16LE(26);
    const start = 30 + nameLength + zip.readUInt16LE(28);
    assert.equal(zip.subarray(30, 30 + nameLength).toString(), 'leaf.png');
    const png = zip.subarray(start, start + zip.readUInt32LE(18));
    assert.equal(png.readUInt32BE(16), 2);
    assert.equal(png.readUInt32BE(20), 2);
    const pixels = await page.evaluate(async bytes => {
      const bitmap = await createImageBitmap(new Blob([new Uint8Array(bytes)], { type: 'image/png' }));
      const canvas = document.createElement('canvas');
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      const context = canvas.getContext('2d');
      context.drawImage(bitmap, 0, 0);
      return [...context.getImageData(0, 0, 2, 2).data];
    }, [...png]);
    assert.deepEqual(pixels, Array.from({ length: 4 }, () => [20, 40, 60, 255]).flat());
    await restoredRsb('SPROUT');

    await search.fill('CONFIG');
    await row('CONFIG').click();
    await rsb.getByRole('combobox', { name: '打开方式', exact: true }).click();
    await page.getByRole('option', { name: 'Compiled Text', exact: true }).click();
    await id('rsb-open-resource').click();
    const text = compiled.locator('[data-testid^="compiled-editor-"]:visible');
    await text.waitFor();
    assert.equal(downloads, 2);
    assert.equal(
      (await download(compiled.getByTestId('compiled-save-text').filter({ visible: true }), 'config.txt')).toString(),
      'original config',
    );
    await restoredRsb('CONFIG');
    await rsb.getByRole('combobox', { name: '打开方式', exact: true })
      .getByText('Compiled Text', { exact: true }).waitFor();
    await route('RTON Editor');
    await editor.waitFor();
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'RSB → RTON, PAM with cropped PNG, Compiled Text, retained source tab: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
