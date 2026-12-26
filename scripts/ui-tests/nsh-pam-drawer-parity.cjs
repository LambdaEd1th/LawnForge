const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');

const sample = join(__dirname, '../../crates/formats/pam-codec/sample/sunflower');
const groups = ['selectors', 'layers', 'view', 'size', 'export', 'convert'];
// Measured on the loaded legacy drawer, with the navigation sidebar closed.
const layouts = [
  [1440, 286, [92, 130, 58, 62, 58, 100]],
  [900, 286, [92, 130, 58, 62, 58, 100]],
  [390, 332, [54, 92, 58, 62, 58, 100]],
  [320, 262, [92, 130, 58, 62, 100, 100]],
];
const filename = 'SUNFLOWER.PAM';

async function check(engine) {
  const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 },
      locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(() => localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US'));
    await page.goto(process.env.UI_TEST_URL);
    const id = name => page.getByTestId(name);
    const nav = id('toolkit-nav-toggle');
    await nav.waitFor();
    const sidebar = id('toolkit-sidebar');
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await sidebar.getByRole('button', { name: 'PAM Editor', exact: true }).click();
    if (await sidebar.isVisible()) await nav.click();
    await sidebar.waitFor({ state: 'hidden' });
    const ws = id('pam-workspace');
    const panel = id('tool-drawer-panel').and(page.locator(':visible'));
    const handle = ws.getByTestId('tool-drawer-handle');
    const open = async () => {
      if (!await panel.isVisible()) await handle.click();
      await panel.waitFor();
    };
    const close = async () => {
      if (await panel.isVisible()) await panel.getByTestId('tool-drawer-close').click();
      await panel.waitFor({ state: 'hidden' });
    };
    const clear = panel.getByTestId('pam-clear-tabs');
    const doc = panel.getByTestId('pam-drawer-document');
    const tab = name => ws.getByRole('tab', { name, exact: true });
    // Count mounted documents even when the compact modal makes the
    // background tab strip inert (and thus absent from the accessible tree).
    const tabs = ws.getByTestId('pam-tab-strip').locator('[role="tab"]');
    const dialog = id('pam-close-confirmation');
    const pick = async (directory, file) => {
      const choosing = page.waitForEvent('filechooser');
      await panel.getByTestId(directory ? 'pam-load-folder' : 'pam-load-files').click();
      const picker = await choosing;
      assert.equal(await picker.element().evaluate(el => el.webkitdirectory), directory);
      assert.ok(directory || picker.isMultiple(), 'loose files can be selected together');
      await picker.setFiles(file);
    };

    await open();
    await doc.getByText('No animation', { exact: true }).waitFor();
    assert.ok(await clear.isDisabled());
    assert.equal(await panel.getByTestId('pam-drawer-layers').count(), 0);
    await pick(true, sample);
    await tab(filename).waitFor();
    await open();
    await doc.getByText(filename, { exact: true }).waitFor();
    await clear.click();
    await tabs.first().waitFor({ state: 'hidden' });
    assert.equal(await dialog.count(), 0, 'clean documents clear without a prompt');
    await doc.getByText('No animation', { exact: true }).waitFor();
    assert.ok(await clear.isDisabled());

    // Put an unsaved document in an inactive tab. Checking only the current
    // clean document would discard the user's work without confirmation.
    await close();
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
    await close();
    await scratch.click();
    assert.equal(await fps.inputValue(), '27', 'cancel preserved the unsaved model');
    await tab(filename).click();
    await open();
    await clear.click();
    await dialog.getByTestId('pam-close-discard').click();
    await dialog.waitFor({ state: 'hidden' });
    await tabs.first().waitFor({ state: 'hidden' });
    assert.equal(await tabs.count(), 0);
    await doc.getByText('No animation', { exact: true }).waitFor();
    assert.ok(await clear.isDisabled());
    assert.equal(await id('pam-stage-heading').count(), 0);
    console.log(engine.name() + ': both pickers, clean clear, cancel with inactive dirty tab, discard all and reuse passed');

    await pick(true, sample);
    await tab(filename).waitFor();
    for (const [width, innerWidth, heights] of layouts) {
      await close();
      await page.setViewportSize({ width, height: width === 1440 ? 960 : 844 });
      await open();
      const rects = await panel.evaluate((p, groups) => {
        const rect = id => {
          const b = p.querySelector('[data-testid="' + id + '"]').getBoundingClientRect();
          return [b.x, b.y, b.width, b.height].map(Math.round);
        };
        return [...['pam-images-open', 'pam-load-folder', 'pam-clear-tabs', 'pam-sprites-open'],
          ...groups.map(key => 'pam-drawer-' + key)].map(rect);
      }, groups);
      const [images, load, clearButton, sprites, ...cards] = rects;
      const near = (value, expected, what) => assert.ok(Math.abs(value - expected) <= 1,
        engine.name() + ' at ' + width + 'px: ' + what + ' expected ' + expected + 'px, got ' + value + 'px');
      near(load[1], images[1], 'Load on first row');
      near(clearButton[1], images[1], 'Clear on first row');
      // The legacy toolbar wraps at the intrinsic label widths. At 390px
      // the four controls fit in some host fonts; the document pill is hidden.
      const firstRow = images[2] + load[2] + clearButton[2] + sprites[2] + 3 * 8;
      const fits = width <= 920 && firstRow <= innerWidth;
      near(sprites[1] - images[1], fits ? 0 : 44, 'Sprites follows toolbar wrapping');
      if (fits) near(sprites[0] - clearButton[0] - clearButton[2], 8, 'Clear-to-Sprites gap');
      assert.equal(await doc.isVisible(), width > 920);
      if (width > 920) await doc.getByText(filename, { exact: true }).waitFor();
      for (const [i, card] of cards.entries()) {
        near(card[0], images[0], groups[i] + ' alignment');
        near(card[2], innerWidth, groups[i] + ' width');
        near(card[3], heights[i], groups[i] + ' height');
        if (i) near(card[1] - cards[i - 1][1] - cards[i - 1][3], 8, 'group gap');
      }
      await panel.getByTestId('pam-export-pam').scrollIntoViewIfNeeded();
      assert.ok(await panel.getByTestId('pam-export-pam').isEnabled());
    }
    // The narrow drawer is itself modal. Dismissing its nested confirmation
    // must restore its opener, not also close the drawer or focus the stage.
    await close();
    await id('pam-new').click();
    await scratch.waitFor();
    await open();
    await clear.focus();
    await page.keyboard.press('Enter');
    await dialog.getByTestId('pam-close-cancel').and(page.locator(':focus')).waitFor();
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'hidden' });
    await clear.and(page.locator(':focus')).waitFor();
    assert.equal(await tabs.count(), 2);
    await page.keyboard.press('Enter');
    await dialog.getByTestId('pam-close-discard').click();
    await dialog.waitFor({ state: 'hidden' });
    const emptySelectors = panel.getByTestId('pam-drawer-selectors');
    const emptyChoices = emptySelectors.getByRole('combobox');
    assert.equal(Math.round((await emptySelectors.boundingBox()).height), 54, 'empty selectors fit in one row');
    assert.equal(await emptyChoices.count(), 2);
    for (const choice of await emptyChoices.all()) {
      const bounds = await choice.boundingBox();
      assert.deepEqual([Math.round(bounds.width), Math.round(bounds.height)], [45, 32]);
      assert.ok(await choice.isDisabled());
    }
    await panel.getByTestId('pam-export-scale').getByText('Custom', { exact: true }).waitFor();
    await close();
    assert.equal(await tabs.count(), 0);
    assert.deepEqual(errors, []);
    console.log(engine.name() + ': PAM group order, wrapping, dimensions and reachability match at four widths');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
