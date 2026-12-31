// Exercise the same divider contract in each workspace with real documents.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');
const { assertInputContrast } = require('./input-contrast.cjs');
const { loadedFixtures, openLoadedFixture } = require('./loaded-fixtures.cjs');

const archives = ['archive-file-table',
  ['archive-toggle-folders', 'archive-folders-splitter', 'archive-directories'],
  ['archive-toggle-details', 'archive-inspector-splitter', 'archive-inspector']];
const searches = {
  pam: ['pam-clip-query'], rsb: ['rsb-file-search'],
  pak: ['archive-search'], dzip: ['archive-search'],
  newton: ['newton-group-search', 'newton-record-search'],
};
const workspaces = {
  pam: ['pam-stage-card',
    ['pam-toggle-scenes', 'pam-resources-splitter', 'pam-scenes'],
    ['pam-properties-toggle', 'pam-inspector-splitter', 'pam-properties-panel']],
  rsb: ['rsb-file-table',
    ['rsb-toggle-folders', 'rsb-folders-splitter', 'rsb-file-tree'],
    ['rsb-toggle-file-details', 'rsb-inspector-splitter', 'rsb-file-inspector']],
  pak: archives,
  dzip: archives,
  newton: ['newton-records',
    ['newton-toggle-groups', 'newton-groups-splitter', 'newton-groups'],
    ['newton-toggle-details', 'newton-inspector-splitter', 'newton-inspector']],
  bnk: ['bnk-browser', null, ['bnk-toggle-details', 'bnk-inspector-splitter', 'bnk-inspector']],
  'rsb-patch': ['rsb-patch-records-table', null,
    ['rsb-patch-toggle-details', 'rsb-patch-inspector-splitter', 'rsb-patch-details']],
};

async function check(engine, fixtures) {
  const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
  try {
    const viewport = { width: 1440, height: 960 };
    const page = await browser.newPage({ viewport, locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(12_000);
    const id = name => page.getByTestId(name);
    const box = name => id(name).boundingBox();
    const width = async name => (await box(name)).width;
    const waitWidth = (name, expected) => page.waitForFunction(({ name, expected }) => {
      const rect = document.querySelector(`[data-testid="${name}"]`)?.getBoundingClientRect();
      return rect && Math.abs(rect.width - expected) < 1;
    }, { name, expected });
    const exercise = async (center, [button, divider, panel], direction) => {
      const handle = id(divider);
      await handle.waitFor();
      assert.equal(await id(button).count(), 1, button);
      assert.ok((await box(button)).y > (await box('workspace-commands')).y, button);
      assert.equal(await id(button).getAttribute('aria-pressed'), 'true', button);
      const original = await width(panel), middle = await width(center);
      await handle.focus();
      await page.keyboard.press(direction === 1 ? 'ArrowRight' : 'ArrowLeft');
      await waitWidth(panel, original + 16);
      const grip = await box(divider);
      assert.equal(grip.width, 12, divider);
      const x = grip.x + grip.width / 2, y = grip.y + grip.height / 2;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + direction * 24, y, { steps: 6 });
      await page.mouse.up();
      await waitWidth(panel, original + 40);
      await id(button).click();
      await handle.waitFor({ state: 'hidden' });
      await id(panel).waitFor({ state: 'hidden' });
      assert.equal(await id(button).getAttribute('aria-pressed'), 'false', button);
      assert.ok(await width(center) > middle, center);
      await id(button).click();
      await waitWidth(panel, original + 40);
      await handle.focus();
      const moveTo = async (key, limit) => {
        await page.keyboard.press(key);
        await page.waitForFunction(({ divider, limit }) => {
          const el = document.querySelector(`[data-testid="${divider}"]`);
          const value = el?.getAttribute('aria-valuenow');
          return value && value === el.getAttribute('aria-value' + limit);
        }, { divider, limit });
      };
      await moveTo('Home', 'min');
      assert.ok(await width(panel) < original, panel);
      await moveTo('End', 'max');
      assert.ok(await width(panel) > original && await width(center) >= 300, center);
      await page.keyboard.press('Enter');
      await waitWidth(panel, original);
    };

    await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
    await id('lawnforge-welcome').waitFor();
    for (const [slug, [center, left, right]] of Object.entries(workspaces)) {
      console.log(engine.name(), slug);
      await id('lawnforge-nav-' + slug).click();
      await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
      await openLoadedFixture(page, slug, fixtures.get(slug));
      for (const key of searches[slug] || []) await assertInputContrast(id(key).locator('input'));
      const canvas = id('pam-stage').locator('canvas[data-renderer="pam-wgpu"]');
      const renderer = slug === 'pam' && await canvas.elementHandle();
      if (slug === 'rsb') {
        // Exercise the physical browser before any manual splitter changes.
        // Docking at 1201px leaves room for the tree but not the inspector.
        const drawer = id('lawnforge-nav-toggle');
        await drawer.click();
        await waitWidth('lawnforge-content', 1148);
        await page.setViewportSize({ ...viewport, width: 1201 });
        await id(right[1]).waitFor({ state: 'hidden' });
        await id(left[1]).waitFor();
        await drawer.click();
        await id(right[1]).waitFor();
        await page.setViewportSize(viewport);
        await waitWidth('lawnforge-content', 1416);
      }
      if (left) await exercise(center, left, 1);
      await exercise(center, right, -1);
      if (slug === 'pam') {
        await id('pam-quick-images').click();
        await id('pam-images-dock').waitFor();
        await assertInputContrast(id('pam-images-filter').locator('input'));
        await id('pam-quick-sprites').click();
        await id('pam-sprites-dock').waitFor();
        await assertInputContrast(id('pam-sprites-regex').locator('input'));
        await id('pam-images-dock').waitFor({ state: 'hidden' });
        await id('pam-toggle-scenes').click();
        await id('pam-scenes').waitFor();
        assert.ok(await canvas.evaluate((current, old) => current === old, renderer), 'stage keeps its canvas');
        await id('pam-quick-images').click();
        await id('pam-images-dock').waitFor();
        await page.setViewportSize({ width: 920, height: 800 });
        await id('pam-images-dock').waitFor({ state: 'hidden' });
        await id('pam-quick-images').and(page.locator('[aria-expanded="false"]')).waitFor();
        assert.equal(await id('pam-images-sheet').isVisible(), false, 'resizing must not open a dialog');
        await page.setViewportSize({ width: 1640, height: 960 });
        await id('pam-images-dock').waitFor();
        await page.setViewportSize({ width: 660, height: 394 });
        await id('pam-tab-strip').waitFor({ state: 'hidden' });
        await id('pam-focus-stage').click();
        await id('pam-tab-strip').waitFor();
        const close = await box('document-tab-close');
        assert.ok(close.x + close.width <= (await box('pam-file-menu')).x, 'the whole tab fits beside the file menu');
      }
      if (slug === 'rsb') {
        const tree = await width(left[2]);
        await id(left[1]).focus();
        await page.keyboard.press('ArrowRight');
        await waitWidth(left[2], tree + 16);
        await id('rsb-show-resources').click();
        await waitWidth('rsb-resource-tree', tree + 16);
        await exercise('rsb-resource-list', ['rsb-toggle-details', right[1], 'rsb-resource-details'], -1);
      }
      if (slug === 'dzip') {
        const panel = id('archive-settings-panel');
        const name = panel.getByRole('textbox').first();
        await id('archive-quick-properties').click();
        const saved = await name.inputValue();
        await name.fill('draft-only.dz');
        await id('archive-toggle-details').click();
        await id('archive-inspector').waitFor();
        await id('archive-quick-properties').click();
        assert.equal(await name.inputValue(), 'draft-only.dz');
        await name.press('Escape');
        await panel.waitFor({ state: 'hidden' });
        await id('archive-quick-properties').click();
        assert.equal(await name.inputValue(), saved);
        await id('archive-settings-cancel').click();
      }
      if (slug === 'newton') {
        await page.setViewportSize({ width: 820, height: 840 });
        for (const [view, [, divider, panel], key] of [
          ['groups', left, 'ArrowRight'], ['properties', right, 'ArrowLeft'],
        ]) {
          await id('newton-view-' + view).click();
          await id(divider).waitFor();
          const start = await width(panel);
          await id(divider).focus();
          await page.keyboard.press(key);
          await waitWidth(panel, start + 16);
          await page.keyboard.press('Enter');
          await waitWidth(panel, start);
        }
        await id('newton-view-all').click();
        await id(left[1]).waitFor({ state: 'hidden' });
        await id(right[1]).waitFor({ state: 'hidden' });
        assert.ok((await box(left[2])).y < (await box(center)).y, 'all panels stack vertically');
      }
      await page.setViewportSize({ width: 390, height: 844 });
      for (const [, divider] of [left, right].filter(Boolean)) await id(divider).waitFor({ state: 'hidden' });
      await page.setViewportSize(viewport);
      await id('lawnforge-sidebar').waitFor();
      await id(right[1]).waitFor();
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}

(async () => {
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT || 'target');
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine, fixtures);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
