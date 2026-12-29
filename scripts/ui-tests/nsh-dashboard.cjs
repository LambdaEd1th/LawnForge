// Exercise the real packaged dashboard, including Web storage and keyboard focus.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { assertInputContrast } = require('./input-contrast.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const defaults = ['rsb', 'rton', 'pam', 'pak', 'wem', 'newton'];

async function check(engine) {
  const options = engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {};
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, locale: 'en-US', colorScheme: 'light', reducedMotion: 'reduce',
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(12_000);
    const id = key => page.getByTestId('lawnforge-' + key);
    const pressed = (key, value = true) => id(key).and(page.locator('[aria-pressed="' + value + '"]')).waitFor();
    const focused = node => node.and(page.locator(':focus')).waitFor();
    const stored = key => page.evaluate(key => localStorage.getItem('lawnforge-' + key), key);
    const slugs = prefix => page.locator('[data-testid^="lawnforge-' + prefix + '-"]')
      .evaluateAll((nodes, prefix) => nodes.map(node => node.dataset.testid.slice(prefix.length)), 'lawnforge-' + prefix + '-');
    const pins = async expected => assert.deepEqual(await slugs('shortcut'), expected);
    const filter = async (family, expected) => {
      await id('filter-' + family).click();
      await pressed('filter-' + family);
      assert.deepEqual(await slugs('home-workspace-card'), expected);
    };
    const ready = async () => {
      await id('welcome').waitFor();
      await id('customize').waitFor();
    };
    await page.goto(url);
    await ready();
    const all = await slugs('home-workspace-card');
    assert.equal(new Set(all).size, 14);
    await pins(defaults);
    await filter('archives', ['rsb', 'rsb-patch', 'pak', 'dzip']);
    await filter('data', ['smf', 'compiled-text', 'crypt-data', 'rton', 'newton']);
    await filter('motion', ['pam', 'particle', 'reanim']);
    await filter('audio', ['wem', 'bnk']);
    await id('home-workspace-card-bnk').click();
    await page.getByTestId('bnk-open').waitFor();
    await id('home').click();
    await ready();
    await pressed('filter-audio');
    assert.equal(await id('resume').getAttribute('aria-label'), 'Return to BNK Archive');
    await id('resume').click();
    await page.getByTestId('bnk-open').waitFor();
    await id('home').click();
    await filter('all', all);

    await id('customize').click();
    await id('shortcuts-reset').waitFor();
    await pins(all);
    await pressed('shortcut-rsb');
    await id('shortcut-rsb').press('Space');
    await pressed('shortcut-rsb', false);
    await id('shortcut-bnk').click();
    await pressed('shortcut-bnk');
    await id('customize').click();
    const changed = [...defaults.slice(1), 'bnk'];
    await pins(changed);
    assert.equal(await stored('shortcuts'), changed.join(','));
    await page.reload();
    await ready();
    await pins(changed);
    assert.equal(await id('resume').count(), 0, 'a fresh session has no previous workspace');
    await id('customize').click();
    for (const slug of changed) await id('shortcut-' + slug).click();
    await id('customize').click();
    await pins([]);
    await page.reload();
    await ready();
    await pins([]);
    await id('dashboard').getByText('Customize this section to pin your favorite tools.').waitFor();
    await id('customize').click();
    await id('shortcuts-reset').click();
    await id('customize').click();
    await pins(defaults);

    const shortcut = (await id('search-open').textContent()).includes('⌘') ? 'Meta+k' : 'Control+k';
    const help = id('shortcuts');
    const trigger = id('shortcuts-open');
    assert.equal(await id('appearance-toggle').count(), 0);
    await trigger.click();
    await focused(id('shortcuts-close'));
    await help.getByText('Switch files', { exact: true }).waitFor();
    assert.ok((await help.textContent()).includes(shortcut.startsWith('Meta') ? '⌘' : 'Ctrl'));
    assert.equal(await id('settings').count(), 0);
    await page.keyboard.press(shortcut);
    assert.equal(await id('search').count(), 0, 'the help dialog owns keyboard focus');
    await page.keyboard.press('Escape');
    await help.waitFor({ state: 'hidden' });
    await focused(trigger);
    await trigger.press('Enter');
    await id('shortcuts-close').click();
    await help.waitFor({ state: 'hidden' });
    await focused(trigger);
    for (const key of ['Slash', 'Shift+Slash']) {
      await page.keyboard.press(key);
      await help.waitFor();
      await page.mouse.click(8, 8);
      await help.waitFor({ state: 'hidden' });
    }
    await page.setViewportSize({ width: 767, height: 640 });
    await trigger.waitFor({ state: 'hidden' });
    await page.keyboard.press('Slash');
    assert.equal(await help.count(), 0);
    await page.setViewportSize({ width: 768, height: 640 });
    await trigger.click();
    await help.waitFor();
    await page.keyboard.press('Escape');
    await page.setViewportSize({ width: 1440, height: 960 });
    await help.waitFor({ state: 'hidden' });
    assert.equal(await stored('appearance'), null, 'help does not override the system appearance');
    const input = id('search-input').locator('input');
    const list = id('search-list');
    const selected = async key => {
      const row = id('search-' + key).and(page.locator('[role="option"][aria-selected="true"]'));
      await row.waitFor();
      await focused(input);
      assert.equal(await input.getAttribute('aria-controls'), await list.getAttribute('id'));
      assert.equal(await input.getAttribute('aria-activedescendant'), await row.getAttribute('id'));
    };
    await page.keyboard.press(shortcut);
    await selected('rsb');
    await assertInputContrast(input);
    await page.keyboard.press('ArrowUp');
    await selected('newton');
    await page.waitForFunction(() => {
      const list = document.querySelector('[data-testid="lawnforge-search-list"]');
      const row = list.querySelector('[aria-selected="true"]');
      return row && row.getBoundingClientRect().bottom <= list.getBoundingClientRect().bottom + 1;
    });
    await input.fill('unknown-format-xyz');
    await list.getByText('No matching tools', { exact: true }).waitFor();
    await input.press('Enter');
    await focused(input);
    assert.equal(await list.getByRole('option').count(), 0);
    await input.fill('  .RsB  ');
    await selected('rsb');
    await input.press('ArrowDown');
    await selected('rsb-patch');
    await input.press('Enter');
    await page.getByTestId('rsb-patch-board').waitFor();
    await id('search').waitFor({ state: 'hidden' });
    await id('search-open').click();
    await focused(input);
    assert.equal(await input.inputValue(), '');
    await input.press('Slash');
    await input.press('Shift+Slash');
    assert.equal(await input.inputValue(), '/?');
    assert.equal(await help.count(), 0);
    await input.fill('serde-rton');
    await selected('rton');
    await input.fill('.trail.compiled');
    await selected('particle');
    await input.fill('images/Spark.Trail.COMPILED');
    await selected('particle');
    await input.fill('Sunflower.pam.yml');
    await selected('pam');
    await input.fill('WAV');
    await selected('wem');
    await input.press('Escape');
    await focused(id('search-open'));
    await page.getByTestId('rsb-patch-board').waitFor();
    await id('home').click();

    await id('settings-open').click();
    await pressed('accent-mint');
    await page.keyboard.press('Slash');
    assert.equal(await help.count(), 0, 'help leaves the settings dialog in control');
    await page.keyboard.press(shortcut);
    assert.equal(await id('search').count(), 0, 'search leaves the settings dialog in control');
    for (const seed of ['sky', 'rose', 'mango', 'leaf', 'mint', 'iris']) {
      await id('accent-' + seed).click();
      await pressed('accent-' + seed);
      await focused(id('accent-' + seed));
      assert.equal(await stored('accent'), seed);
    }
    await id('appearance-dark').click();
    await id('settings-close').click();
    await id('settings').waitFor({ state: 'hidden' });
    await page.reload();
    await ready();
    const color = node => getComputedStyle(node).backgroundColor;
    assert.equal(await id('filter-all').evaluate(color), 'rgb(180, 161, 255)');
    assert.equal(await stored('appearance'), 'dark');

    await page.setViewportSize({ width: 320, height: 640 });
    await id('search-open').click();
    await focused(input);
    const popup = await id('search').boundingBox();
    assert.ok(popup.x >= 0 && popup.x + popup.width <= 320 && popup.y >= 0 && popup.y + popup.height <= 640);
    await input.fill('.rton');
    await selected('rton');
    await id('search-rton').click();
    await page.getByTestId('rton-open-empty').waitFor();
    assert.equal(await page.getByTestId('rton-open-empty').evaluate(color), 'rgb(180, 161, 255)');
    await id('home').click();
    await ready();
    assert.equal(await id('resume').getAttribute('aria-label'), 'Return to RTON Editor');
    assert.equal((await id('resume').innerText()).trim(), 'RTON Editor',
      'the compact action keeps the tool name readable');
    await id('resume').click();
    await page.getByTestId('rton-open-empty').waitFor();
    await page.getByTestId('rton-new-menu').click();
    await page.getByTestId('rton-new-yaml').click();
    const editor = page.getByTestId('rton-code-editor-1');
    await editor.waitFor();
    await page.keyboard.insertText('lawn');
    await editor.getByText('lawn', { exact: true }).waitFor();
    await page.keyboard.press(shortcut);
    await focused(input);
    await page.keyboard.press('Escape');
    await id('search').waitFor({ state: 'hidden' });
    await page.keyboard.insertText('s');
    await editor.getByText('lawns', { exact: true }).waitFor();
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'dashboard filters, shortcuts, resume, search, theme persistence and phone interaction passed');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
