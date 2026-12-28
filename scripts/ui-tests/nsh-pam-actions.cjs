const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');

const sample = join(__dirname, '../../crates/formats/pam-codec/sample/sunflower');
const filename = 'SUNFLOWER.PAM';

async function check(engine) {
  const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 },
      locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(() => localStorage.setItem('lawnforge-locale', 'en-US'));
    await page.goto(process.env.UI_TEST_URL);
    const id = name => page.getByTestId(name);
    const nav = id('lawnforge-nav-toggle');
    await nav.waitFor();
    const sidebar = id('lawnforge-sidebar');
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await sidebar.getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await sidebar.waitFor({ state: 'hidden' });
    const ws = id('pam-workspace');
    const files = id('pam-file-menu');
    const clear = id('pam-clear-tabs');
    const open = async () => {
      await files.click();
      await clear.waitFor();
    };
    const empty = async () => {
      await id('pam-start-open').waitFor();
      for (const key of ['file-menu', 'clear-tabs', 'clip-layers', 'render-menu', 'quick-images', 'quick-sprites',
        'stage', 'stage-card', 'stage-heading', 'status', 'playback-dock', 'timeline-card']) {
        assert.equal(await id('pam-' + key).count(), 0, key + ' is document-specific');
      }
    };
    const tab = name => ws.getByRole('tab', { name, exact: true });
    const tabs = ws.getByTestId('pam-tab-strip').locator('[role="tab"]');
    const dialog = id('pam-close-confirmation');
    const pick = async (directory, file) => {
      const choosing = page.waitForEvent('filechooser');
      await id(directory ? 'pam-load-folder' : 'pam-load-files').click();
      const picker = await choosing;
      assert.equal(await picker.element().evaluate(el => el.webkitdirectory), directory);
      assert.ok(directory || picker.isMultiple(), 'loose files can be selected together');
      await picker.setFiles(file);
    };

    await empty();
    const pending = page.waitForEvent('filechooser');
    await id('pam-start-open').click();
    await (await pending).setFiles({ name: 'broken.pam', mimeType: 'application/octet-stream', buffer: Buffer.from('bad') });
    const error = id('pam-launch-feedback');
    await error.and(page.getByRole('alert')).waitFor();
    assert.ok((await error.textContent()).trim(), 'failed imports explain the problem on the launch card');
    await empty();
    await pick(true, sample);
    await error.waitFor({ state: 'hidden' });
    await tab(filename).waitFor();
    await open();
    await clear.click();
    await tabs.first().waitFor({ state: 'hidden' });
    assert.equal(await dialog.count(), 0, 'clean documents clear without a prompt');
    await empty();

    // Put an unsaved document in an inactive tab. Checking only the current
    // clean document would discard the user's work without confirmation.
    await id('pam-new').click();
    const scratch = ws.getByRole('tab', { name: /^untitled-\d+\.pam$/i });
    await scratch.waitFor();
    const fps = id('pam-document-fps').getByRole('textbox');
    await fps.fill('27');
    await fps.press('Enter');
    await open();
    await pick(false, { name: filename, mimeType: 'application/octet-stream',
      buffer: await readFile(join(sample, filename)) });
    const selected = tab(filename).and(page.locator('[aria-selected="true"]'));
    await selected.waitFor();
    await open();
    await clear.click();
    await dialog.waitFor();
    await dialog.getByTestId('pam-close-cancel').click();
    await dialog.waitFor({ state: 'hidden' });
    assert.equal(await tabs.count(), 2);
    await selected.waitFor();
    await files.and(page.locator(':focus')).waitFor();
    await scratch.click();
    assert.equal(await fps.inputValue(), '27', 'cancel preserved the unsaved model');
    await tab(filename).click();
    await open();
    await clear.click();
    await dialog.getByTestId('pam-close-discard').click();
    await dialog.waitFor({ state: 'hidden' });
    await tabs.first().waitFor({ state: 'hidden' });
    assert.equal(await tabs.count(), 0);
    await empty();
    assert.equal(await error.count(), 0);
    console.log(engine.name() + ': both pickers, clean clear, cancel with inactive dirty tab, discard all and reuse passed');

    await pick(true, sample);
    await tab(filename).waitFor();
    for (const width of [1440, 900, 390, 320]) {
      await page.setViewportSize({ width, height: width === 1440 ? 960 : 844 });
      const assertReachable = async key => {
        const action = id('pam-' + key);
        await action.click({ trial: true });
        assert.equal(await action.count(), 1);
        const rect = await action.boundingBox();
        assert.ok(rect.x >= -1 && rect.x + rect.width <= width + 1, key + ' stays inside ' + width);
      };
      for (const key of ['quick-images', 'quick-sprites', 'file-menu', 'save', 'sprites-export']) {
        await assertReachable(key);
      }
      await open();
      for (const key of ['load-files', 'load-folder', 'clear-tabs']) await assertReachable(key);
      await page.keyboard.press('Escape');
      await clear.waitFor({ state: 'hidden' });
      await id('pam-render-menu').click();
      for (const key of ['width', 'height', 'scale', 'png', 'apng', 'webp', 'json', 'yaml', 'toml']) {
        await assertReachable('render-' + key);
      }
      assert.equal(await id('pam-render-pam').count(), 0, 'saving the document already writes PAM');
      await page.keyboard.press('Escape');
      await id('pam-render-options').waitFor({ state: 'hidden' });
      if (width !== 1440) await id('pam-choose-clip').click();
      for (const key of ['clip-list', 'clip-labels', 'clip-layers']) await assertReachable(key);
      if (width !== 1440) {
        await page.keyboard.press('Escape');
        await id('pam-scenes').waitFor({ state: 'hidden' });
      }
    }
    await id('pam-new').click();
    await scratch.waitFor();
    await open();
    await clear.press('Enter');
    await dialog.getByTestId('pam-close-cancel').and(page.locator(':focus')).waitFor();
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    await files.and(page.locator(':focus')).waitFor();
    assert.equal(await tabs.count(), 2);
    await page.keyboard.press('Enter');
    await clear.click();
    await dialog.getByTestId('pam-close-discard').click();
    await dialog.waitFor({ state: 'hidden' });
    await empty();
    assert.equal(await tabs.count(), 0);
    assert.deepEqual(errors, []);
    console.log(engine.name() + ': PAM file menu, clips, resources and render commands reachable at four widths');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
