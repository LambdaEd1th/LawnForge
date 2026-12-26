// Run against an NSH Web bundle served at UI_TEST_URL.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';

async function check(engine) {
  const browser = await engine.launch({
    headless: true,
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const page = await browser.newPage({
      colorScheme: 'dark', locale: 'fr-CA', viewport: { width: 1440, height: 960 },
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(20_000);
    const id = name => page.getByTestId(name);
    const text = name => page.getByText(name, { exact: true });
    const editor = id('rton-code-editor-1');
    const settings = id('lawnforge-settings');
    const languageSelect = id('lawnforge-settings-language').getByRole('combobox');
    const choose = async (language, title) => {
      await id('lawnforge-settings-open').click();
      await languageSelect.click();
      await page.getByRole('option', { name: language, exact: true }).click();
      await settings.getByText(title, { exact: true }).waitFor();
      await id('lawnforge-settings-close').click();
      await settings.waitFor({ state: 'hidden' });
    };

    // System French region fallback without an app preference.
    await page.goto(url);
    await text('Réunissez le traitement des ressources PvZ dans un seul espace.').waitFor();
    assert.equal(await page.title(), 'LawnForge');
    await page.getByRole('button', { name: 'LawnForge', exact: true }).waitFor();
    // Preserve the original Web app's localStorage values on upgrade.
    await page.evaluate(() => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'es-ES');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', 'light');
    });
    await page.reload();
    await text('Reúne el trabajo con recursos de PvZ en un solo espacio.').waitFor();
    const hero = id('lawnforge-topbar');
    await page.waitForFunction(() => getComputedStyle(document.querySelector('[data-testid="lawnforge-topbar"]')).backgroundColor.startsWith('rgba(255, 255, 255'));
    const lightBackground = await hero.evaluate(el => getComputedStyle(el).backgroundColor);

    await id('lawnforge-settings-open').click();
    await languageSelect.press('ArrowDown');
    const list = page.getByRole('listbox');
    const selected = list.getByRole('option', { name: 'Español', exact: true, selected: true });
    await selected.waitFor();
    assert.ok(await selected.evaluate(el => el.offsetHeight >= 34), 'shared menu row is at least 34px high');
    const markOpacity = option => option.getByTestId('lawnforge-select-check')
      .evaluate(el => Number(getComputedStyle(el).opacity));
    assert.equal(await markOpacity(selected), 1, 'the selected row shows the shared check');
    assert.equal(await markOpacity(list.getByRole('option', { name: 'English', exact: true })), 0,
      'an unselected row reserves the check space without showing it');
    await page.keyboard.press('Escape');
    await list.waitFor({ state: 'hidden' });
    assert.ok(await settings.isVisible(), 'Escape dismisses the Select without closing Settings');
    await page.waitForFunction(() => {
      const trigger = document.querySelector('[data-testid="lawnforge-settings-language"] [role="combobox"]');
      return trigger?.contains(document.activeElement) && trigger.getAttribute('aria-expanded') === 'false';
    });
    await languageSelect.getByText('Español', { exact: true }).waitFor();
    await id('lawnforge-settings-close').click();
    await settings.waitFor({ state: 'hidden' });

    await choose('中文', '设置');
    await text('让 PvZ 资源处理回到一个工作区。').waitFor();
    await id('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    await id('rton-new-menu').click();
    await page.getByRole('menuitem', { name: '新建空白 YAML 文件', exact: true }).click();
    await editor.waitFor();
    await editor.evaluate(el => { el.localeTestInstance = true; });

    for (const [language, title, editorLabel] of [
      ['Русский', 'Настройки', 'Редактор кода RTON'],
      ['English', 'Settings', 'RTON code editor'],
      ['Français', 'Paramètres', 'Éditeur de code RTON'],
    ]) {
      await choose(language, title);
      await page.getByLabel(editorLabel, { exact: true }).waitFor();
      assert.equal(await editor.evaluate(el => el.localeTestInstance), true, 'keep the native editor instance');
    }
    const drawer = id('rton-workspace').getByTestId('tool-drawer-handle');
    await drawer.waitFor();
    assert.equal(await drawer.getAttribute('aria-label'), 'Développer la barre d’outils');
    await id('lawnforge-settings-open').click();
    await id('lawnforge-appearance-dark').click();
    await id('lawnforge-settings-close').click();
    // The NSH settings overlay traps navigation until its exit finishes.
    await id('lawnforge-settings').waitFor({ state: 'hidden' });
    await page.waitForFunction(light => {
      const node = document.querySelector('[data-testid="lawnforge-topbar"]');
      return getComputedStyle(node).backgroundColor !== light;
    }, lightBackground);
    assert.deepEqual(await page.evaluate(() => [
      localStorage.getItem('lawnforge-locale'),
      localStorage.getItem('lawnforge-appearance'),
      localStorage.getItem('ed1ths-pvz-toolkit-locale'),
      localStorage.getItem('ed1ths-pvz-toolkit-appearance'),
    ]), ['fr-FR', 'dark', 'es-ES', 'light'], 'new settings leave the previous profile untouched');
    await page.reload();
    await text('Réunissez le traitement des ressources PvZ dans un seul espace.').waitFor();
    await page.waitForFunction(light => {
      const node = document.querySelector('[data-testid="lawnforge-topbar"]');
      return getComputedStyle(node).backgroundColor !== light;
    }, lightBackground);
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'NSH locale catalog + legacy preferences + stable RTON editor: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
