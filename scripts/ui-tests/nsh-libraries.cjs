// Libraries layout, accessibility and local link fixtures on the packaged Web app.
const assert = require('node:assert/strict');
const { mkdir, writeFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const github = 'https://github.com/LambdaEd1th/';
const catalogTitle = 'Independent Rust libraries designed around each format';

async function test(browser) {
  const engine = browser.browserType().name();
  const pageFor = async (viewport, locale, appearance) => {
    const context = await browser.newContext({ viewport, locale, colorScheme: appearance });
    await context.addInitScript(({ locale, appearance }) => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', locale);
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', appearance);
    }, { locale, appearance });
    await context.route('https://github.com/**', route => route.fulfill({ status: 200, body: 'Local link fixture' }));
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const toolbar = id('toolkit-topbar');
    await toolbar.waitFor();
    const sidebar = id('toolkit-sidebar');
    const toggle = id('toolkit-nav-toggle');
    if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
    const translated = locale === 'zh-CN';
    await sidebar.getByRole('button', { name: translated ? '格式库' : 'Libraries', exact: true }).click();
    const libraries = id('toolkit-libraries');
    await libraries.getByRole('heading', {
      level: 1, exact: true, name: translated ? '为格式本身而设计的独立 Rust 库' : catalogTitle,
    }).waitFor();
    return { context, page, id, libraries, errors };
  };

  async function layout({ page, id }, cardsBeside, statsBeside, columnsBeside) {
    await page.waitForFunction(({ cardsBeside, statsBeside, columnsBeside }) => {
      const rects = name => [...document.querySelectorAll(`[data-testid="${name}"]`)]
        .map(node => node.getBoundingClientRect());
      const cards = rects('toolkit-library-card');
      const stats = rects('toolkit-libraries-stat');
      const hero = rects('toolkit-libraries-hero')[0];
      const title = document.querySelector('[data-testid="toolkit-libraries-hero"] [aria-level="1"]')
        ?.getBoundingClientRect();
      const beside = ([first, second]) => Math.abs(first.top - second.top) < 3 && second.left > first.left;
      return cards.length === 14 && stats.length === 3 && title && hero && hero.width > 0
        && cardsBeside === beside(cards) && statsBeside === beside(stats)
        && columnsBeside === (stats[0].left > title.left + title.width - 3)
        && cards.every(card => card.width > 0 && card.left >= hero.left - 1 && card.right <= hero.right + 1);
    }, { cardsBeside, statsBeside, columnsBeside });
    return (await id('toolkit-libraries-hero').boundingBox()).width;
  }

  async function screenshot({ page, id }, state) {
    if (!screenshots) return;
    await mkdir(screenshots, { recursive: true });
    await id('toolkit-libraries-hero').scrollIntoViewIfNeeded();
    await page.mouse.move(page.viewportSize().width - 1, 1);
    const path = resolve(screenshots, `nsh-${engine}-libraries-${state}`);
    await page.screenshot({ path: path + '.png', animations: 'disabled' });
    const entries = await Promise.all(['hero', 'summary', 'stat', 'grid', 'principles', 'footer'].map(async key =>
      [key, await id(`toolkit-libraries-${key}`).first().boundingBox()]));
    entries.push(['firstCard', await id('toolkit-library-card').first().boundingBox()]);
    await writeFile(path + '.json', JSON.stringify(Object.fromEntries(entries), null, 2) + '\n');
  }

  const en = await pageFor({ width: 1440, height: 960 }, 'en-US', 'dark');
  try {
    assert.ok(await layout(en, true, false, true) >= 1070, 'wide hero uses the available content');
    assert.equal(await en.libraries.getByRole('link').count(), 15);
    assert.equal(await en.id('toolkit-libraries-stat').count(), 3);
    await en.libraries.getByText('14 REPOSITORIES', { exact: true }).waitFor();
    await en.libraries.getByText('Read, validate and rebuild RSB/RSG archives with zlib streams and PTX texture codecs.', { exact: true }).waitFor();
    await screenshot(en, 'desktop-dark');
    const color = node => getComputedStyle(node).backgroundColor;
    const dark = await en.id('toolkit-libraries-hero').evaluate(color);
    const repository = en.libraries.getByRole('link', { name: 'Toolkit on GitHub', exact: true });
    const rsb = en.libraries.getByRole('link', { name: 'Open rsb-archive on GitHub', exact: true });
    const popup = async (trigger, target) => {
      const opening = en.context.waitForEvent('page', { timeout: 8_000 });
      await trigger();
      const tab = await opening;
      await tab.waitForURL(target);
      assert.equal(await tab.evaluate(() => window.opener === null), true, 'external tab has no opener');
      await tab.close();
    };
    await popup(() => repository.click(), github + 'ed1ths-pvz-toolkit');
    await repository.focus();
    await en.page.keyboard.press('Tab');
    assert.equal(await rsb.evaluate(node => node === document.activeElement), true, 'first card follows hero in tab order');
    await popup(() => en.page.keyboard.press('Enter'), github + 'rsb-archive');
    await rsb.blur();

    await en.page.setViewportSize({ width: 800, height: 960 });
    assert.ok(await layout(en, true, true, false) < 800, 'medium hero stacks above the 3-column summary');
    await screenshot(en, 'medium-dark');
    await en.page.setViewportSize({ width: 390, height: 844 });
    assert.ok(await layout(en, false, false, false) <= 390, 'narrow cards fit the page');
    await screenshot(en, 'mobile-dark');
    const principles = en.id('toolkit-libraries-principles');
    assert.equal(await principles.getByRole('heading', { level: 2 }).count(), 3);
    const footer = en.id('toolkit-libraries-footer');
    await footer.scrollIntoViewIfNeeded();
    await footer.getByText('AGPL-3.0-or-later', { exact: true }).waitFor();
    const footerBox = await footer.boundingBox();
    assert.ok(footerBox.y >= 0 && footerBox.y + footerBox.height <= 844, 'footer is reachable by scrolling');
    assert.equal(await footer.getByText('Independent histories · Focused APIs · Shared workspace', { exact: true }).count(), 0);
    assert.deepEqual(en.errors, []);

    const light = await pageFor({ width: 1440, height: 960 }, 'en-US', 'light');
    try {
      await layout(light, true, false, true);
      assert.notEqual(await light.id('toolkit-libraries-hero').evaluate(color), dark, 'light and dark hero backgrounds differ');
      await screenshot(light, 'desktop-light');
      await light.page.setViewportSize({ width: 390, height: 844 });
      await layout(light, false, false, false);
      await screenshot(light, 'mobile-light');
      assert.deepEqual(light.errors, []);
    } finally {
      await light.context.close();
    }

    const zh = await pageFor({ width: 390, height: 844 }, 'zh-CN', 'light');
    try {
      await layout(zh, false, false, false);
      assert.equal(await zh.libraries.getByRole('link', { name: '在 GitHub 上打开 rsb-archive', exact: true }).count(), 1);
      await zh.libraries.getByText('读取、校验和重建 RSB/RSG 归档，并提供 zlib 数据流与 PTX 纹理编解码能力。', { exact: true }).waitFor();
      await screenshot(zh, 'mobile-light-zh');
      assert.deepEqual(zh.errors, []);
    } finally {
      await zh.context.close();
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
