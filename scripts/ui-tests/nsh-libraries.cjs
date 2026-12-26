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
    const translated = locale === 'zh-CN';
    await sidebar.getByRole('button', { name: translated ? '格式库' : 'Libraries', exact: true }).click();
    const libraries = id('lawnforge-libraries');
    await libraries.getByRole('heading', {
      level: 1, exact: true, name: translated ? '为格式本身而设计的独立 Rust 库' : catalogTitle,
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
    const entries = await Promise.all(['hero', 'hero-glow', 'summary', 'stat', 'catalog', 'grid', 'principles', 'footer'].map(async key =>
      [key, await id(`lawnforge-libraries-${key}`).first().boundingBox()]));
    entries.push(['firstCard', await id('lawnforge-library-card').first().boundingBox()]);
    await writeFile(path + '.json', JSON.stringify(Object.fromEntries(entries), null, 2) + '\n');
  }

  async function checkLegacyAppearance({ page, id }, narrow, dark) {
    await page.mouse.move(page.viewportSize().width - 1, 1);
    const paint = node => {
      const css = getComputedStyle(node);
      return {
        background: css.backgroundColor, gradient: css.backgroundImage,
        shadow: css.boxShadow, filter: css.filter, radius: css.borderRadius,
      };
    };
    const near = (actual, expected, tolerance, name) => {
      assert.ok(Math.abs(actual - expected) <= tolerance, `${name}: ${actual}, expected ${expected}±${tolerance}`);
    };
    const hero = id('lawnforge-libraries-hero');
    const glow = id('lawnforge-libraries-hero-glow');
    const summary = id('lawnforge-libraries-stat').first();
    const card = id('lawnforge-library-card').first();
    const [frame, glowBox, title, firstStat, catalog, grid, firstCard, principles, footer] = await page.evaluate(async () => {
      const id = key => document.querySelector(`[data-testid="${key}"]`);
      const hero = id('lawnforge-libraries-hero');
      const nodes = [hero, id('lawnforge-libraries-hero-glow'), hero.querySelector('[aria-level="1"]'),
        id('lawnforge-libraries-stat'), id('lawnforge-libraries-catalog'), id('lawnforge-libraries-grid'),
        id('lawnforge-library-card'), id('lawnforge-libraries-principles'), id('lawnforge-libraries-footer')];
      await document.fonts.ready;
      // Resizing also animates the shell's rail. Sample one frame at a time
      // so intermediate parent/child positions cannot be mixed together.
      let previous, consistent = 0;
      for (let attempt = 0; attempt < 90; attempt++) {
        await new Promise(resolve => requestAnimationFrame(resolve));
        const boxes = nodes.map(node => node.getBoundingClientRect().toJSON());
        const current = JSON.stringify(boxes);
        consistent = current === previous ? consistent + 1 : 0;
        if (consistent >= 3) return boxes;
        previous = current;
      }
      throw new Error('The Libraries layout did not settle');
    });
    const [heroPaint, glowPaint, summaryPaint, cardPaint, tag] = await Promise.all([
      hero.evaluate(paint), glow.evaluate(paint), summary.evaluate(paint), card.evaluate(paint),
      card.getByTestId('lawnforge-library-tag').first().evaluate(paint),
    ]);
    assert.equal(heroPaint.radius, narrow ? '24px' : '30px');
    assert.match(heroPaint.gradient, /^radial-gradient\(circle[^,]+82% 18%,/);
    assert.match(heroPaint.gradient, /35%\)$/);
    assert.match(heroPaint.gradient, dark ? /32, 66, 64/ : /226, 248, 245/);
    assert.equal(glowPaint.filter, 'blur(20px)');
    assert.match(glowPaint.background, dark ? /109, 190, 255/ : /0, 117, 177/);
    assert.deepEqual([glowBox.width, glowBox.height], [330, 330]);
    near(glowBox.x + glowBox.width - frame.x - frame.width, 89, 2, 'highlight right overhang');
    near(glowBox.y + glowBox.height - frame.y - frame.height, 149, 2, 'highlight bottom overhang');
    for (const shadow of [heroPaint.shadow, summaryPaint.shadow, cardPaint.shadow]) {
      assert.match(shadow, /0px 0px 0px 1px/);
      assert.match(shadow, /0px 1px 2px 0px/);
      assert.match(shadow, dark ? /rgba\(255, 255, 255,/ : /rgba\(20, 26, 38,/);
    }
    assert.match(heroPaint.shadow, /0px 4px 12px -4px/);
    assert.doesNotMatch(summaryPaint.shadow, /0px 4px 12px -4px/);
    assert.equal(tag.background, dark ? 'rgb(34, 45, 46)' : 'rgb(221, 233, 231)');
    near(title.x - frame.x, narrow ? 23 : 59, 1, 'headline left inset');
    near(title.y - frame.y, narrow ? 50 : 82, 1, 'headline top inset');
    near(frame.height, narrow ? 606 : 427, 2, 'hero height');
    near(firstStat.height, 68, 0.5, 'summary tile height');
    near(catalog.y - frame.y - frame.height, 34, 1, 'hero-to-catalog gap');
    // The legacy intro wraps to two lines on Linux and three on macOS at 390px.
    // Measure its CSS with the host font, keeping the surrounding gaps fixed.
    const [intro, legacyHeight] = await id('lawnforge-libraries-grid').evaluate(grid => {
      const paragraph = grid.previousElementSibling;
      const font = getComputedStyle(paragraph.firstElementChild ?? paragraph).fontFamily;
      const probe = document.createElement('p');
      probe.textContent = paragraph.textContent;
      probe.style.cssText = 'position:fixed;visibility:hidden;margin:0;padding:0;white-space:normal;'
        + `font:400 11px/1.7 ${font};max-width:760px;width:${grid.getBoundingClientRect().width - 14}px`;
      document.body.append(probe);
      const height = probe.getBoundingClientRect().height;
      probe.remove();
      return [paragraph.getBoundingClientRect().toJSON(), height];
    });
    near(intro.y - catalog.y, narrow ? 131 : 59, 3, 'catalog intro top');
    near(intro.height, legacyHeight, 1, 'legacy intro line wrapping');
    near(grid.y - intro.bottom, 21, 1, 'intro-to-grid gap');
    near(firstCard.y, grid.y, 1, 'first card aligns with grid top');
    near(firstCard.height, narrow ? 205 : 215, 1, 'repository card height');
    near(principles.height, narrow ? 467 : 158, 2, 'principles panel height');
    near(footer.height, 45, 1, 'footer height');
  }

  const en = await pageFor({ width: 1440, height: 960 }, 'en-US', 'dark');
  try {
    assert.ok(await layout(en, true, false, true) >= 1070, 'wide hero uses the available content');
    assert.equal(await en.libraries.getByRole('link').count(), 15);
    assert.equal(await en.id('lawnforge-libraries-stat').count(), 3);
    await en.libraries.getByText('14 REPOSITORIES', { exact: true }).waitFor();
    await en.libraries.getByText('Read, validate and rebuild RSB/RSG archives with zlib streams and PTX texture codecs.', { exact: true }).waitFor();
    await checkLegacyAppearance(en, false, true);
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
    assert.equal(await rsb.evaluate(node => node === document.activeElement), true, 'first card follows hero in tab order');
    await popup(() => en.page.keyboard.press('Enter'), github + 'rsb-archive');
    await rsb.blur();

    await en.page.setViewportSize({ width: 800, height: 960 });
    assert.ok(await layout(en, true, true, false) < 800, 'medium hero stacks above the 3-column summary');
    await screenshot(en, 'medium-dark');
    await en.page.setViewportSize({ width: 390, height: 844 });
    assert.ok(await layout(en, false, false, false) <= 390, 'narrow cards fit the page');
    await checkLegacyAppearance(en, true, true);
    await screenshot(en, 'mobile-dark');
    const principles = en.id('lawnforge-libraries-principles');
    assert.equal(await principles.getByRole('heading', { level: 2 }).count(), 3);
    const footer = en.id('lawnforge-libraries-footer');
    await footer.scrollIntoViewIfNeeded();
    await footer.getByText('AGPL-3.0-or-later', { exact: true }).waitFor();
    const footerBox = await footer.boundingBox();
    assert.ok(footerBox.y >= 0 && footerBox.y + footerBox.height <= 844, 'footer is reachable by scrolling');
    assert.equal(await footer.getByText('Independent histories · Focused APIs · Shared workspace', { exact: true }).count(), 0);
    assert.deepEqual(en.errors, []);

    const light = await pageFor({ width: 1440, height: 960 }, 'en-US', 'light');
    try {
      await layout(light, true, false, true);
      await checkLegacyAppearance(light, false, false);
      assert.notEqual(await light.id('lawnforge-libraries-hero').evaluate(color), dark, 'light and dark hero backgrounds differ');
      await screenshot(light, 'desktop-light');
      await light.page.setViewportSize({ width: 390, height: 844 });
      await layout(light, false, false, false);
      await checkLegacyAppearance(light, true, false);
      await screenshot(light, 'mobile-light');
      assert.deepEqual(light.errors, []);
    } finally {
      await light.context.close();
    }

    const zh = await pageFor({ width: 390, height: 844 }, 'zh-CN', 'light');
    try {
      await layout(zh, false, false, false);
      // The original uses the browser's natural line box here. Measure the
      // host font rather than assuming the same CJK fallback on every OS.
      const kicker = zh.libraries.getByText('开发者格式库', { exact: true });
      const [actual, expected] = await kicker.evaluate(node => {
        const probe = document.createElement('span');
        const style = getComputedStyle(node);
        probe.style.cssText = 'position:fixed;visibility:hidden;white-space:nowrap';
        probe.style.font = style.fontWeight + ' ' + style.fontSize + '/normal ' + style.fontFamily;
        probe.textContent = node.textContent;
        document.body.append(probe);
        const heights = [node.getBoundingClientRect().height, probe.getBoundingClientRect().height];
        probe.remove();
        return heights;
      });
      assert.ok(Math.abs(actual - expected) <= 1,
        `Chinese library caption uses fallback font metrics: ${actual} vs ${expected}`);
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
