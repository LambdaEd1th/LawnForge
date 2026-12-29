// Smoke coverage uses built-in templates so it can run without external fixtures.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

async function check(browser, width, locale, colorScheme) {
  const page = await browser.newPage({
    viewport: { width, height: 844 }, locale, colorScheme, reducedMotion: 'reduce',
  });
  const id = name => page.getByTestId(name);
  const shell = name => id('lawnforge-' + name);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.setDefaultTimeout(12_000);
  try {
    // Old profiles may still have a handle position. It must no longer affect layout.
    await page.addInitScript(() => localStorage.setItem('lawnforge.tool-drawer-handle-ratio.v1', '0.5'));
    await page.goto(process.env.UI_TEST_URL);
    await shell('welcome').waitFor();
    const go = async slug => {
      if (await shell('nav-toggle').getAttribute('aria-expanded') !== 'true') await shell('nav-toggle').click();
      await shell('nav-' + slug).click();
      await shell('sidebar').waitFor({ state: 'hidden' });
      await id('workspace-launch').filter({ visible: true }).waitFor();
      assert.equal(await page.locator('[data-testid^="tool-drawer-"]').count(), 0, slug);
      assert.equal(await id('workspace-commands').filter({ visible: true }).count(), 0, slug + ' has no document yet');
    };
    const reach = async (...names) => {
      for (const name of names) {
        const action = id(name);
        await action.click({ trial: true });
        assert.equal(await action.count(), 1, name + ' appears once');
        const box = await action.boundingBox();
        assert.ok(box.x >= -1 && box.x + box.width <= width + 1, name + ' fits at ' + width);
      }
    };
    const checkStrip = async key => {
      const commands = id('workspace-commands').filter({ visible: true });
      await commands.waitFor();
      assert.equal(await commands.getAttribute('role'), 'group');
      assert.ok(await commands.getAttribute('aria-label'));
      const buttons = commands.getByRole('button').filter({ visible: true });
      const controls = await buttons.evaluateAll(nodes => nodes.map(button => {
        const rect = button.getBoundingClientRect();
        const css = getComputedStyle(button);
        return {
          name: button.getAttribute('aria-label'), x: rect.left, end: rect.right,
          height: rect.height, startRadius: parseFloat(css.borderTopLeftRadius),
          endRadius: parseFloat(css.borderTopRightRadius), motion: css.transitionDuration,
        };
      }));
      assert.ok(controls.length >= 2);
      for (const [i, action] of controls.entries()) {
        assert.ok(action.name, 'compact actions must retain names');
        assert.equal(action.height, 32);
        assert.equal(action.startRadius, i === 0 ? 16 : 8, action.name);
        assert.equal(action.endRadius, i === controls.length - 1 ? 16 : 8, action.name);
        assert.equal(action.motion, '0s', 'reduced motion suppresses shape transitions');
        if (i > 0) assert.equal(action.x - controls[i - 1].end, 2, action.name);
      }
      const strip = await id(key).filter({ visible: true }).boundingBox();
      assert.ok(Math.abs(strip.x * 2 + strip.width - width) <= 2, key + ' has matching side insets');
      assert.equal(await page.locator('[data-testid^="tool-drawer-"]').count(), 0);
    };
    const create = async slug => {
      if (await shell('quick-new').isVisible()) await shell('quick-new').click();
      else {
        await shell('switch-files').click();
        await shell('sheet-new').click();
      }
      await shell('create-' + slug).click();
    };

    for (const slug of ['rsb', 'pak', 'bnk', 'pam', 'rsb-patch']) await go(slug);
    await go('rton');
    await reach('rton-open-empty', 'rton-open-folder-empty', 'rton-new', 'rton-new-menu');
    await id('rton-new-menu').click();
    await reach('rton-new-json', 'rton-new-yaml', 'rton-new-toml');
    assert.equal(await id('rton-folder-menu').count(), 0, 'the launcher already opens folders');
    await id('rton-new-json').click();
    await id('rton-code-editor-1').waitFor();
    await checkStrip('rton-tab-strip');
    await reach('rton-toggle-files', 'rton-quick-save', 'rton-toggle-outline', 'rton-toggle-wrap', 'rton-export-menu');
    assert.equal(await id('rton-quick-inspector').count(), 0);
    const editorTools = id('rton-editor-toolbar');
    const toggle = editorTools.getByTestId('rton-toggle-outline');
    const searchBox = await editorTools.getByTestId('rton-toggle-find').boundingBox();
    const fileBox = await editorTools.getByTestId('rton-toggle-files').boundingBox();
    const toggleBox = await toggle.boundingBox();
    assert.equal(await id('rton-quick-files').count(), 0, 'the tab strip has no file list command');
    assert.equal(fileBox.y, toggleBox.y, 'file list and inspector share the editor row');
    assert.ok(fileBox.x >= searchBox.x + searchBox.width && fileBox.x + fileBox.width <= toggleBox.x);
    assert.equal(toggleBox.y, searchBox.y, 'the inspector stays in the editor row');
    assert.ok(toggleBox.x >= searchBox.x + searchBox.width, 'the tree toggle follows Search');
    assert.equal(await toggle.getAttribute('aria-pressed'), String(await id('rton-inspector-dock').isVisible()));
    if (width === 1440) {
      const dock = id('rton-inspector-dock');
      await toggle.click();
      await dock.waitFor({ state: 'hidden' });
      await checkStrip('rton-tab-strip');
      await toggle.click();
      await dock.waitFor();
    }
    const validate = id('rton-tab-strip').getByTestId('rton-quick-check');
    assert.equal(await validate.count(), 1);
    assert.equal(await id('rton-mobile-validate').count(), 0);
    await validate.click({ trial: true });
    await validate.hover();
    await page.mouse.down();
    try {
      await page.waitForFunction(() => {
        const style = getComputedStyle(document.querySelector('[data-testid="rton-quick-check"]'));
        return style.borderTopLeftRadius === '10px' && style.borderTopRightRadius === '4px';
      });
    } finally {
      await page.mouse.move(0, 0);
      await page.mouse.up();
    }
    await id('rton-export-menu').click();
    await reach('rton-download-json', 'rton-download-yaml', 'rton-download-toml');
    await page.keyboard.press('Escape');
    await id('rton-export-options').waitFor({ state: 'hidden' });
    await id('rton-new-menu').click();
    await reach('rton-open-menu', 'rton-folder-menu');
    await page.keyboard.press('Escape');
    await id('rton-folder-menu').waitFor({ state: 'hidden' });

    await go('dzip');
    await id('archive-new').click();
    await checkStrip('document-tab-strip');
    await reach('archive-open-tab', 'archive-quick-properties', 'archive-quick-check');
    const details = id('archive-show-properties').or(id('archive-toggle-details'));
    assert.equal(await details.count(), 1, 'the details toggle and pane selector are mutually exclusive');
    const settingsLabel = await id('archive-quick-properties').getAttribute('aria-label');
    const detailsLabel = await details.getAttribute('aria-label');
    assert.ok(settingsLabel && detailsLabel && settingsLabel !== detailsLabel, 'archive settings and entry details have distinct names');
    const archivePriority = async dirty => {
      await page.mouse.move(1, 1);
      await page.waitForFunction(dirty => {
        const primary = key => getComputedStyle(document.querySelector('[data-testid="' + key + '"]'))
          .backgroundColor === 'rgb(51, 204, 187)';
        return primary('archive-quick-save') === dirty && primary('archive-extract') !== dirty;
      }, dirty);
    };
    assert.ok(await id('archive-quick-save').isDisabled(), 'empty DZip cannot be saved');
    await archivePriority(false);
    const picking = page.waitForEvent('filechooser');
    await id('archive-add-files').click();
    await (await picking).setFiles({ name: 'sample.txt', mimeType: 'text/plain', buffer: Buffer.from('sample') });
    await reach('archive-quick-save');
    await archivePriority(true);
    const extract = id('archive-extract');
    const caption = await extract.getAttribute('aria-label');
    const add = await id('archive-add-files').boundingBox();
    const before = await extract.boundingBox();
    await id('archive-row-check').first().click();
    await page.waitForFunction(previous => {
      const node = document.querySelector('[data-testid="archive-extract"]');
      return node && node.getAttribute('aria-label') !== previous;
    }, caption);
    const after = await extract.boundingBox();
    assert.ok(Math.abs(after.x - before.x) <= 1 && Math.abs(after.width - before.width) <= 1
      && Math.abs((await id('archive-add-files').boundingBox()).x - add.x) <= 1,
      'changing the extraction scope keeps the action group in place');
    await archivePriority(true);
    assert.equal(await id('archive-new').count(), 0);
    await create('dzip');
    await id('dzip-workspace').getByRole('tab').nth(1).waitFor();

    await go('newton');
    await id('newton-new').click();
    await checkStrip('document-tab-strip');
    await reach('newton-open-tab', 'newton-quick-check', 'newton-quick-export');
    assert.equal(await id('newton-new').count(), 0);
    await create('newton');
    await id('newton-workspace').getByRole('tab').nth(1).waitFor();
    await create('patch');
    await id('rsb-patch-workflow').waitFor();
    await page.setViewportSize({ width, height: 360 });
    await page.waitForFunction(() => document.querySelector('[data-testid=rsb-patch-workflow]')?.getBoundingClientRect().height <= 329);
    const footer = await id('rsb-patch-workflow-buttons').boundingBox();
    for (const key of ['cancel', 'submit']) {
      const box = await id('rsb-patch-workflow-' + key).boundingBox();
      assert.ok(box.y > 0 && box.y + box.height <= 360, key + ' is visible without scrolling');
      assert.ok(box.x >= footer.x - 1 && box.x + box.width <= footer.x + footer.width + 1,
        `${locale} patch ${key} fits the footer at ${width}px`);
    }
    assert.deepEqual(errors, []);
    console.log(browser.browserType().name(), width, 'workspace actions and shared creation flow passed');
  } finally {
    await page.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch();
    try {
      await check(browser, 1440, 'en-US', 'dark');
      await check(browser, 320, 'zh-CN', 'light');
      await check(browser, 320, 'fr-FR', 'dark');
      await check(browser, 320, 'ru-RU', 'light');
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
