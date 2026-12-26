// RSB_TOOL_OPEN_FIXTURE_PATH="$PWD/target/resource-tool-open.rsb" cargo test -p rsb-tool --no-default-features write_tool_open_fixture_when_requested
const assert = require('node:assert/strict');
const { access, readFile } = require('node:fs/promises');
const { basename, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { selectRtonMode } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixture = process.env.RSB_TOOL_OPEN_FIXTURE_PATH || resolve(__dirname, '../../target/resource-tool-open.rsb');
const archiveFixtures = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');

async function additionalDestinations(page, { id, button, tab, rsb, search, route, download, downloadCount }) {
  const name = 'nested-handoffs.rsb';
  const path = resolve(archiveFixtures, name);
  if (!await access(path).then(() => true, () => false)) return false;
  const picker = page.waitForEvent('filechooser');
  await id('rsb-new-tab').click();
  await (await picker).setFiles(path);
  const source = tab(name);
  const ready = () => id('rsb-catalog-ready').waitFor();
  await source.waitFor();
  await ready();
  const openAs = rsb.getByRole('combobox', { name: '打开方式', exact: true });
  const handoff = async (entry, selection, expectedTab, automatic = true) => {
    await search.fill(entry);
    await rsb.getByTestId('rsb-resource-row').filter({ hasText: entry }).click();
    await openAs.getByText(automatic ? selection : '自动识别', { exact: true }).waitFor();
    if (!automatic) {
      await openAs.click();
      for (const target of ['RSB', 'RSB Patch', 'PAK', 'DZIP', 'SMF', 'Compiled Text',
        'CryptData', 'RTON', 'PAM', 'Particle', 'Reanim', 'WEM', 'BNK', 'NEWTON']) {
        await page.getByRole('option', { name: target, exact: true }).waitFor();
      }
      await page.getByRole('option', { name: selection, exact: true }).click();
    }
    const before = downloadCount();
    await id('rsb-open-resource').click();
    await tab(expectedTab).waitFor();
    assert.equal(downloadCount(), before, 'handoff never downloads a temporary file');
  };
  const returnToSource = async (query, otherTool) => {
    if (otherTool) await route('RSB Archive');
    await source.click();
    await ready();
    assert.equal(await search.inputValue(), query);
    assert.ok(await id('rsb-open-resource').isEnabled());
    assert.equal(await id('rsb-unsaved').count(), 0);
  };
  const drawer = async workspace => {
    await id(workspace).getByTestId('tool-drawer-handle').click();
    return id('tool-drawer-panel').filter({ visible: true });
  };

  const inner = 'nested-inner.rsb';
  await handoff(inner, '自动 · RSB', inner);
  await ready();
  assert.ok(await source.isVisible(), 'opening a nested RSB does not replace its parent');
  assert.equal(await search.inputValue(), '', 'each archive has its own search state');
  await search.fill('config');
  await rsb.getByTestId('rsb-resource-row').filter({ hasText: 'config.txt' }).waitFor();
  await drawer('rsb-workspace');
  assert.deepEqual(await download(id('rsb-save-as'), inner), await readFile(resolve(archiveFixtures, inner)));
  await returnToSource(inner, false);
  await tab(inner).click();
  await ready();
  assert.equal(await search.inputValue(), 'config');
  await returnToSource(inner, false);

  const patch = 'nested-change.rsbp';
  const patchName = patch + '.rsbpatch';
  await handoff(patch, '自动 · RSB Patch', patchName);
  await id('rsb-patch-records-table').getByText('Patch_Fixture_Common', { exact: true }).waitFor();
  assert.deepEqual(
    await download(button('导出补丁', await drawer('rsb-patch-workspace')), patchName),
    await readFile(resolve(archiveFixtures, patch)),
  );
  await returnToSource(patch, true);

  const secret = 'nested-secret.txt.cdat';
  await handoff(secret, '自动 · CryptData', secret);
  await button('256', id('crypt-workspace')).click();
  await button('开始解密', id('crypt-workspace')).click();
  assert.equal(
    (await download(id('crypt-export'), 'nested-secret.txt')).toString(),
    'nested Crypt-Data fixture\n'.repeat(12),
  );
  await returnToSource(secret, true);

  const smf = 'nested-payload.txt.smf';
  await handoff(smf, '自动 · SMF', smf);
  assert.equal((await download(id('smf-save-payload'), 'nested-payload.txt')).toString(), 'nested SMF payload\n');
  await returnToSource(smf, true);

  await handoff('nested-payload.bin', 'SMF', 'nested-payload.bin', false);
  assert.equal((await download(id('smf-save-payload'), 'decoded.bin')).toString(), 'nested SMF payload\n');
  assert.ok(await tab(smf).isVisible());
  await returnToSource('nested-payload.bin', true);
  await openAs.getByText('SMF', { exact: true }).waitFor();
  return true;
}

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
      const toggle = id('toolkit-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
      await button(name, id('toolkit-sidebar')).click();
    }
    async function download(trigger, name) {
      const pending = page.waitForEvent('download');
      await trigger.click();
      const file = await pending;
      assert.equal(file.suggestedFilename(), name);
      return readFile(await file.path());
    }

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
    await selectRtonMode(page, 'json');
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
    const openAs = rsb.getByRole('combobox', { name: '打开方式', exact: true });
    assert.equal(await openAs.evaluate(el => el.offsetHeight), 34, 'the resource toolbar uses the legacy 34px Select');
    await openAs.click();
    const options = page.getByRole('listbox');
    const otherDestination = options.getByRole('option', { name: 'RSB', exact: true });
    await otherDestination.waitFor();
    await page.getByPlaceholder('查找选项', { exact: true }).fill('compiled');
    await otherDestination.waitFor({ state: 'hidden' });
    await options.getByRole('option', { name: 'Compiled Text', exact: true }).click();
    await options.waitFor({ state: 'hidden' });
    await id('rsb-open-resource').click();
    const text = compiled.getByTestId(/^compiled-editor-\d+$/).filter({ visible: true });
    await text.waitFor();
    assert.equal(downloads, 2);
    assert.equal(
      (await download(compiled.getByTestId('compiled-save-text').filter({ visible: true }), 'config.txt')).toString(),
      'original config',
    );
    await restoredRsb('CONFIG');
    await openAs.getByText('Compiled Text', { exact: true }).waitFor();
    const expanded = await additionalDestinations(page, {
      id, button, tab, rsb, search, route, download, downloadCount: () => downloads,
    });
    await route('RTON Editor');
    await editor.waitFor();
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'RSB → RTON, PAM with cropped PNG, Compiled Text, retained source tab: OK');
    if (expanded) console.log(engine.name(), 'RSB → nested RSB, RSB Patch, Crypt-Data and SMF, automatic/explicit and exact exports: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
