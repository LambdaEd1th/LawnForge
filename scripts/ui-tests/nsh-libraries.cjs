// Libraries layout, accessibility and local link fixtures on the packaged Web app.
const assert = require('node:assert/strict');
const { mkdir, writeFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { assertInputContrast } = require('./input-contrast.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const github = 'https://github.com/LambdaEd1th/';
const catalogTitle = 'Independent Rust libraries designed around each format';

async function test(browser) {
  const engine = browser.browserType().name();
  const pageFor = async (viewport, locale, appearance, { nav = 'Libraries', title = catalogTitle } = {}) => {
    const context = await browser.newContext({ viewport, locale, colorScheme: appearance });
    await context.addInitScript(({ locale, appearance }) => {
      localStorage.setItem('lawnforge-locale', locale);
      localStorage.setItem('lawnforge-appearance', appearance);
    }, { locale, appearance });
    await context.route('https://github.com/**', route => route.fulfill({ status: 200, body: 'Local link fixture' }));
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const toolbar = id('lawnforge-topbar');
    await toolbar.waitFor();
    const sidebar = id('lawnforge-sidebar');
    const toggle = id('lawnforge-nav-toggle');
    if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
    await sidebar.getByRole('button', { name: nav, exact: true }).click();
    const libraries = id('lawnforge-libraries');
    await libraries.getByRole('heading', {
      level: 1, exact: true, name: title,
    }).waitFor();
    return { context, page, id, libraries, errors };
  };

  async function layout({ page, id }, cardsBeside, statsBeside, columnsBeside) {
    await page.waitForFunction(({ cardsBeside, statsBeside, columnsBeside }) => {
      const rects = name => [...document.querySelectorAll(`[data-testid="${name}"]`)]
        .map(node => node.getBoundingClientRect());
      const cards = rects('lawnforge-library-card');
      const stats = rects('lawnforge-libraries-stat');
      const hero = rects('lawnforge-libraries-hero')[0];
      const title = document.querySelector('[data-testid="lawnforge-libraries-hero"] [aria-level="1"]')
        ?.getBoundingClientRect();
      const beside = ([first, second]) => Math.abs(first.top - second.top) < 3 && second.left > first.left;
      return cards.length === 14 && stats.length === 3 && title && hero && hero.width > 0
        && cardsBeside === beside(cards) && statsBeside === beside(stats)
        && columnsBeside === (stats[0].left > title.left + title.width - 3)
        && cards.every(card => card.width > 0 && card.left >= hero.left - 1 && card.right <= hero.right + 1);
    }, { cardsBeside, statsBeside, columnsBeside });
    return (await id('lawnforge-libraries-hero').boundingBox()).width;
  }

  async function screenshot({ page, id }, state) {
    if (!screenshots) return;
    await mkdir(screenshots, { recursive: true });
    await id('lawnforge-libraries-hero').scrollIntoViewIfNeeded();
    await page.mouse.move(page.viewportSize().width - 1, 1);
    const path = resolve(screenshots, `nsh-${engine}-libraries-${state}`);
    await page.screenshot({ path: path + '.png', animations: 'disabled' });
    const entries = await Promise.all(['hero', 'summary', 'stat', 'catalog', 'grid', 'principles', 'footer'].map(async key =>
      [key, await id(`lawnforge-libraries-${key}`).first().boundingBox()]));
    entries.push(['firstCard', await id('lawnforge-library-card').first().boundingBox()]);
    await writeFile(path + '.json', JSON.stringify(Object.fromEntries(entries), null, 2) + '\n');
  }

  async function checkAppearance({ page, id }, narrow, dark) {
    await page.mouse.move(page.viewportSize().width - 1, 1);
    const state = await page.evaluate(async () => {
      await document.fonts.ready;
      for (const animation of document.getAnimations()) {
        if (Number.isFinite(animation.effect?.getComputedTiming().endTime)) animation.finish();
      }
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      const el = key => document.querySelector('[data-testid="lawnforge-' + key + '"]');
      const hero = el('libraries-hero');
      const title = hero.querySelector('[aria-level="1"]');
      const grid = el('libraries-grid');
      const read = node => {
        const css = getComputedStyle(node);
        return { ...node.getBoundingClientRect().toJSON(), radius: css.borderTopLeftRadius,
          fill: css.backgroundColor, shadow: css.boxShadow,
          size: getComputedStyle(node.querySelector('.nsh-run') || node).fontSize };
      };
      return [hero, title, el('libraries-summary'), el('libraries-stat'), el('libraries-catalog'),
        el('library-search'), grid, el('library-card'), el('library-tag'),
        el('libraries-principles'), el('libraries-footer')].map(read);
    });
    const [hero, title, summary, stat, catalog, search, grid, card, tag, principles, footer] = state;
    const near = (actual, expected, label) =>
      assert.ok(Math.abs(actual - expected) <= 1, label + ': expected ' + expected + ', got ' + actual);
    assert.equal(hero.fill, dark ? 'rgb(32, 66, 64)' : 'rgb(224, 247, 245)');
    assert.equal(hero.radius, narrow ? '24px' : '30px');
    assert.equal(title.size, narrow ? '27px' : '36px');
    assert.equal(stat.fill, dark ? 'rgb(26, 27, 29)' : 'rgb(255, 255, 255)');
    assert.equal(card.fill, stat.fill);
    assert.equal(card.radius, '20px');
    assert.equal(stat.radius, '16px');
    assert.equal(tag.radius, '9px');
    assert.equal(tag.fill, dark ? 'rgb(31, 32, 35)' : 'rgb(239, 240, 241)');
    for (const surface of [hero, summary, card]) assert.equal(surface.shadow, 'none');
    near(title.x - hero.x, narrow ? 20 : 32, 'headline left inset');
    near(title.y - hero.y, narrow ? 51 : 63, 'headline follows the section label');
    near(stat.height, 48, 'summary tile height');
    near(summary.right, hero.right - (narrow ? 20 : 32), 'summary right inset');
    assert.ok(summary.bottom <= hero.bottom - (narrow ? 19 : 31), 'summary fits the hero');
    near(catalog.top - hero.bottom, 26, 'hero-to-catalog gap');
    near(search.height, 48, 'library filter height');
    near(grid.top - search.bottom, 16, 'filter-to-grid gap');
    near(card.top, grid.top, 'first card aligns with grid top');
    near(card.width, narrow ? grid.width : (grid.width - 12) / 2, 'repository card width');
    near(tag.height, 26, 'tag height');
    assert.ok(tag.bottom <= card.bottom - 18, 'the tags fit inside their card');
    near(principles.top - grid.bottom, 26, 'principles follow the last row');
    near(footer.top - principles.bottom, 26, 'footer separation');
    near(footer.width, hero.width, 'footer alignment');
  }

  const en = await pageFor({ width: 1440, height: 960 }, 'en-US', 'dark');
  try {
    assert.ok(await layout(en, true, false, true) >= 1070, 'wide hero uses the available content');
    assert.equal(await en.libraries.getByRole('link').count(), 15);
    assert.equal(await en.id('lawnforge-libraries-stat').count(), 3);
    await en.libraries.getByText('14 repositories', { exact: true }).waitFor();
    const versions = await en.id('lawnforge-library-version').allTextContents();
    assert.equal(versions.length, 14);
    for (const version of versions) assert.match(version.trim(), /^v\d+\.\d+\.\d+(?:[-+][\w.-]+)?$/);
    await en.libraries.getByText('Read, validate and rebuild RSB/RSG archives with zlib streams and PTX texture codecs.', { exact: true }).waitFor();
    await checkAppearance(en, false, true);
    await screenshot(en, 'desktop-dark');
    const color = node => getComputedStyle(node).backgroundColor;
    const dark = await en.id('lawnforge-libraries-hero').evaluate(color);
    const repository = en.libraries.getByRole('link', { name: 'LawnForge on GitHub', exact: true });
    const rsb = en.libraries.getByRole('link', { name: 'Open rsb-archive on GitHub', exact: true });
    const popup = async (trigger, target) => {
      const opening = en.context.waitForEvent('page', { timeout: 8_000 });
      await trigger();
      const tab = await opening;
      await tab.waitForURL(target);
      assert.equal(await tab.evaluate(() => window.opener === null), true, 'external tab has no opener');
      await tab.close();
    };
    await popup(() => repository.click(), github + 'LawnForge');
    await repository.focus();
    await en.page.keyboard.press('Tab');
    const query = en.id('lawnforge-library-search').locator('input');
    await assertInputContrast(query);
    assert.ok(await query.evaluate(node => node === document.activeElement), 'filter follows hero in tab order');
    await en.page.keyboard.press('Tab');
    assert.equal(await rsb.evaluate(node => node === document.activeElement), true, 'first link follows the empty filter');
    await popup(() => en.page.keyboard.press('Enter'), github + 'rsb-archive');
    await rsb.blur();
    await query.fill(' .pTx ');
    await en.id('lawnforge-library-count').getByText('1 / 14').waitFor();
    assert.equal(await en.id('lawnforge-library-card').count(), 1);
    assert.ok(await rsb.isVisible());
    for (const repo of ['wwise-bnk', 'wwise-wem']) {
      await query.fill(repo);
      const link = en.libraries.getByRole('link', { name: `Open ${repo} on GitHub`, exact: true });
      await popup(() => link.click(), github + repo);
    }
    await query.fill('unlikely-library-name');
    await en.libraries.getByText('No matches', { exact: true }).waitFor();
    await en.id('lawnforge-library-clear').click();
    await en.page.waitForFunction(() => document.activeElement?.closest('[data-testid="lawnforge-library-search"]'));
    assert.equal(await query.inputValue(), '');

    await en.page.setViewportSize({ width: 800, height: 960 });
    assert.ok(await layout(en, true, true, false) < 800, 'medium hero stacks above the 3-column summary');
    await screenshot(en, 'medium-dark');
    await en.page.setViewportSize({ width: 390, height: 844 });
    assert.ok(await layout(en, false, false, false) <= 390, 'narrow cards fit the page');
    await checkAppearance(en, true, true);
    await screenshot(en, 'mobile-dark');
    const principles = en.id('lawnforge-libraries-principles');
    assert.equal(await principles.getByRole('heading', { level: 2 }).count(), 3);
    const footer = en.id('lawnforge-libraries-footer');
    await footer.scrollIntoViewIfNeeded();
    await footer.getByText('AGPL-3.0-or-later', { exact: true }).waitFor();
    const footerBox = await footer.boundingBox();
    assert.ok(footerBox.y >= 0 && footerBox.y + footerBox.height <= 844, 'footer is reachable by scrolling');
    assert.equal(await footer.getByText('Independent histories · Focused APIs · Shared workspace', { exact: true }).count(), 0);
    await query.fill('opus');
    const audio = en.id('lawnforge-library-launch-wem');
    await audio.getByText('Open WEM Audio', { exact: true }).waitFor();
    await audio.click();
    await en.id('wem-workspace').waitFor();
    assert.deepEqual(en.errors, []);

    const light = await pageFor({ width: 1440, height: 960 }, 'en-US', 'light');
    try {
      await layout(light, true, false, true);
      await checkAppearance(light, false, false);
      assert.notEqual(await light.id('lawnforge-libraries-hero').evaluate(color), dark, 'light and dark hero backgrounds differ');
      await screenshot(light, 'desktop-light');
      await light.page.setViewportSize({ width: 390, height: 844 });
      await layout(light, false, false, false);
      await checkAppearance(light, true, false);
      await screenshot(light, 'mobile-light');
      const search = light.id('lawnforge-library-search').locator('input');
      await assertInputContrast(search);
      await search.fill('hirc');
      const studio = light.id('lawnforge-library-launch-bnk');
      await studio.getByText('Open BNK Studio (experimental)', { exact: true }).waitFor();
      await studio.click();
      await light.id('bnk-workspace').waitFor();
      assert.deepEqual(light.errors, []);
    } finally {
      await light.context.close();
    }

    for (const copy of [
      { locale: 'zh-CN', nav: '格式库', title: '为格式本身而设计的独立 Rust 库', kicker: '开发者格式库',
        link: '在 GitHub 上打开 rsb-archive', overview: '读取、校验和重建 RSB/RSG 归档，并提供 zlib 数据流与 PTX 纹理编解码能力。' },
      { locale: 'zh-TW', nav: '格式庫', title: '專為各種檔案格式設計的獨立 Rust 函式庫', kicker: '開發者格式庫',
        link: '在 GitHub 上開啟 rsb-archive', overview: '讀取、驗證及重建 RSB／RSG 封存檔，支援 zlib 資料流與 PTX 貼圖編解碼。' },
    ]) {
      const mobile = await pageFor({ width: 390, height: 844 }, copy.locale, 'light', copy);
      try {
        await layout(mobile, false, false, false);
        const kicker = mobile.libraries.getByText(copy.kicker, { exact: true });
        assert.equal(await kicker.evaluate(node => getComputedStyle(node).fontSize), '14px');
        const first = mobile.id('lawnforge-library-card').first();
        const lastTag = await first.getByTestId('lawnforge-library-tag').last().boundingBox();
        const box = await first.boundingBox();
        assert.ok(lastTag.y + lastTag.height <= box.y + box.height - 18, copy.locale + ' leaves room for tags');
        assert.equal(await mobile.libraries.getByRole('link', { name: copy.link, exact: true }).count(), 1);
        await mobile.libraries.getByText(copy.overview, { exact: true }).waitFor();
        await screenshot(mobile, 'mobile-light-' + copy.locale);
        const search = mobile.id('lawnforge-library-search').locator('input');
        await search.fill('serde-rton');
        await mobile.id('lawnforge-library-count').getByText('1 / 14').waitFor();
        await search.press('Enter');
        await mobile.id('rton-workspace').waitFor();
        assert.deepEqual(mobile.errors, []);
      } finally {
        await mobile.context.close();
      }
    }
  } finally {
    await en.context.close();
  }
  console.log(`Libraries ${engine}: responsive layout, themes, localization, external links and keyboard focus passed`);
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try { await test(browser); } finally { await browser.close(); }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
