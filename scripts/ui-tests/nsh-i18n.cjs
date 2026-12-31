// Run against an NSH Web bundle served at UI_TEST_URL.
const assert = require('node:assert/strict');
const { basename, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { dropFiles } = require('./loaded-fixtures.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const audioDir = process.env.NSH_AUDIO_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-audio-fixtures');

async function documentErrors(browser) {
  for (const [locale, parse, xml, signature, audio] of [
    ['en-US', 'Could not parse', 'Unrecognized XML', 'invalid SMF signature', 'Unrecognized audio format'],
    ['fr-FR', 'Analyse de', 'XML non reconnu', 'signature SMF du fichier', 'Format audio non reconnu'],
    ['es-ES', 'No se pudo analizar', 'XML no reconocido', 'firma SMF válida', 'Formato de audio no reconocido'],
    ['ru-RU', 'Ошибка чтения', 'Формат XML не распознан', 'Неверная сигнатура SMF', 'Неизвестный аудиоформат'],
    ['zh-CN', '无法解析', '无法识别此 XML', '有效的 SMF 文件头', '无法识别该音频格式'],
    ['zh-TW', '無法解析', '無法辨識此 XML', '有效的 SMF 檔頭', '無法辨識此音訊格式'],
  ]) {
    const page = await browser.newPage({ locale, viewport: { width: 1440, height: 960 }, reducedMotion: 'reduce' });
    const id = name => page.getByTestId(name);
    try {
      await page.goto(url);
      await id('lawnforge-welcome').waitFor();
      for (const slug of ['newton', 'particle', 'reanim', 'smf', 'wem']) {
        const nav = id('lawnforge-nav-toggle');
        if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
        await id('lawnforge-nav-' + slug).click();
        await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
        const workspace = id(slug + '-workspace');
        await workspace.getByTestId('workspace-launch').filter({ visible: true }).waitFor();
        if (slug === 'smf' || slug === 'wem') {
          const valid = slug === 'smf'
            ? resolve(__dirname, '../../app/nsh.json')
            : resolve(audioDir, 'fixture.wav');
          await dropFiles(page, workspace, [resolve(__dirname, 'fixtures/invalid.smf'), valid]);
          const notice = id(slug + '-status').filter({ hasText: 'invalid.smf', visible: true });
          await notice.filter({ hasText: slug === 'smf' ? signature : audio }).waitFor();
          await workspace.getByText(basename(valid), { exact: true }).filter({ visible: true }).first().waitFor();
          continue;
        }
        const particle = slug === 'particle';
        const name = particle ? 'sample.particle.xml' : 'sample.json';
        const buffer = Buffer.from(particle ? '<Sample />' : '{"groups":');
        await dropFiles(page, workspace, [{ name, buffer, mimeType: 'application/octet-stream' }]);
        const notice = id(slug + '-status').filter({ hasText: name, visible: true });
        await notice.filter({ hasText: particle ? xml : parse }).waitFor();
        const message = await notice.innerText();
        assert.match(message, particle ? /Emitter.*Trail/ : /JSON.*line 1 column 10/s, locale);
        if (!locale.startsWith('zh-')) assert.doesNotMatch(message, /\p{Script=Han}/u, locale);
      }
    } finally {
      await page.close();
    }
  }
}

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
    const checkFooter = async (libraries, about) => {
      const footer = id('lawnforge-home-footer');
      await footer.getByRole('button', { name: libraries, exact: true }).waitFor();
      await footer.getByRole('button', { name: about, exact: true }).waitFor();
      assert.equal((await footer.textContent()).replace(/\s/g, ''), (libraries + about).replace(/\s/g, ''),
        'only the two navigation links remain in the footer');
    };
    const checkHint = async (trigger, caption, dark) => {
      await trigger.hover();
      const hint = id('lawnforge-tooltip').filter({ hasText: caption, visible: true });
      await hint.waitFor();
      const colors = await hint.evaluate(node => {
        const run = node.querySelector('.nsh-run') || node.firstElementChild;
        const style = getComputedStyle(node);
        return [getComputedStyle(run).color, style.backgroundColor, style.pointerEvents];
      });
      assert.deepEqual(colors, dark
        ? ['rgb(18, 19, 20)', 'rgb(236, 238, 240)', 'none']
        : ['rgb(244, 245, 246)', 'rgb(23, 24, 26)', 'none'],
        'the tooltip uses an opaque inverse surface and leaves the trigger clickable');
      await page.mouse.move(1, 1);
      await hint.waitFor({ state: 'hidden' });
    };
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
    await checkFooter('Bibliothèques', 'À propos');
    assert.equal(await page.title(), 'LawnForge');
    await page.getByRole('button', { name: 'LawnForge', exact: true }).waitFor();
    // Only canonical codes saved by LawnForge override the device language.
    await page.evaluate(() => {
      localStorage.setItem('lawnforge-appearance', 'light');
      localStorage.setItem('lawnforge-locale', 'zh');
    });
    await page.reload();
    await checkFooter('Bibliothèques', 'À propos');
    await choose('Español', 'Ajustes');
    await checkFooter('Bibliotecas', 'Acerca de');
    const hero = id('lawnforge-brand-bar');
    await page.waitForFunction(() => getComputedStyle(document.querySelector('[data-testid="lawnforge-brand-bar"]')).backgroundColor.startsWith('rgba(255, 255, 255'));
    const lightBackground = await hero.evaluate(el => getComputedStyle(el).backgroundColor);

    await id('lawnforge-settings-open').click();
    await languageSelect.press('ArrowDown');
    const list = page.getByRole('listbox');
    const selected = list.getByRole('option', { name: 'Español', exact: true, selected: true });
    await selected.waitFor();
    assert.ok(await selected.evaluate(el => el.offsetHeight >= 44), 'form selector has a 44px target');
    const colors = await selected.evaluate(node => {
      const panel = getComputedStyle(node.closest('[role="listbox"]').parentElement);
      return [panel.backgroundColor, panel.backdropFilter, getComputedStyle(node).backgroundColor];
    });
    assert.deepEqual(colors, ['rgb(255, 255, 255)', 'none', 'rgb(224, 247, 245)'],
      'light language menu has a solid surface and keeps the selected tone under keyboard focus');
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

    await choose('繁體中文', '設定');
    await checkFooter('格式庫', '關於');
    assert.equal(await page.locator('html').getAttribute('lang'), 'zh-TW');
    assert.equal(await page.evaluate(() => localStorage.getItem('lawnforge-locale')), 'zh-TW');
    await page.reload();
    await checkFooter('格式庫', '關於');
    assert.equal(await page.locator('html').getAttribute('lang'), 'zh-TW');
    await choose('简体中文', '设置');
    assert.equal(await page.locator('html').getAttribute('lang'), 'zh-CN');
    await checkFooter('格式库', '关于');
    const help = id('lawnforge-shortcuts-open');
    assert.equal(await help.getAttribute('aria-label'), '快捷键帮助');
    await checkHint(help, '快捷键帮助 (/)', false);
    await help.click();
    await id('lawnforge-shortcuts').getByText('键盘快捷键', { exact: true }).waitFor();
    await page.keyboard.press('Escape');
    await id('lawnforge-shortcuts').waitFor({ state: 'hidden' });
    await id('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    await id('rton-new-menu').click();
    await page.getByRole('menuitem', { name: '新建空白 YAML 文件', exact: true }).click();
    await editor.waitFor();
    await editor.evaluate(el => { el.localeTestInstance = true; });

    for (const [language, title, editorLabel] of [
      ['繁體中文', '設定', 'RTON 程式碼編輯器'],
      ['Русский', 'Настройки', 'Редактор кода RTON'],
      ['English', 'Settings', 'RTON code editor'],
      ['Français', 'Paramètres', 'Éditeur de code RTON'],
    ]) {
      await choose(language, title);
      await page.getByLabel(editorLabel, { exact: true }).waitFor();
      assert.equal(await editor.evaluate(el => el.localeTestInstance), true, 'keep the native editor instance');
    }
    const wrap = id('rton-toggle-wrap');
    await wrap.waitFor();
    assert.equal(await wrap.getAttribute('aria-label'), 'Retour ligne');
    assert.equal(await help.getAttribute('aria-label'), 'Raccourcis clavier');
    await id('lawnforge-settings-open').click();
    await id('lawnforge-accent-iris').click();
    await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-accent-iris"]')
      ?.getAttribute('aria-pressed') === 'true');
    assert.equal(await editor.evaluate(el => el.localeTestInstance), true, 'accent changes preserve the live editor');
    await id('lawnforge-appearance-dark').click();
    await id('lawnforge-settings-close').click();
    // The NSH settings overlay traps navigation until its exit finishes.
    await id('lawnforge-settings').waitFor({ state: 'hidden' });
    await page.waitForFunction(light => {
      const node = document.querySelector('[data-testid="lawnforge-brand-bar"]');
      return getComputedStyle(node).backgroundColor !== light;
    }, lightBackground);
    assert.equal(await editor.evaluate(el => el.localeTestInstance), true, 'dark mode preserves the live editor');
    await checkHint(help, 'Raccourcis clavier (/)', true);
    await checkHint(wrap, 'Retour ligne', true);
    assert.deepEqual(await page.evaluate(() => [
      localStorage.getItem('lawnforge-locale'),
      localStorage.getItem('lawnforge-appearance'),
    ]), ['fr-FR', 'dark'], 'language and appearance are persisted independently');
    await page.reload();
    await checkFooter('Bibliothèques', 'À propos');
    await page.waitForFunction(light => {
      const node = document.querySelector('[data-testid="lawnforge-brand-bar"]');
      return getComputedStyle(node).backgroundColor !== light;
    }, lightBackground);
    assert.deepEqual(errors, []);
    await documentErrors(browser);
    console.log(engine.name(), 'NSH locale catalog, document errors, language preferences and stable RTON editor OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
