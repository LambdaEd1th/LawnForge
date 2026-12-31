// Exercise launch cards and loaded workspaces in the shipped NSH bundle.
// Rust checks catalog parity. Here we also check the rendered labels.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');
const { loadedFixtures, openLoadedFixture } = require('./loaded-fixtures.cjs');

const locales = ['zh-CN', 'zh-TW', 'en-US', 'fr-FR', 'es-ES', 'ru-RU'];

async function checkLabels(surface, locale, name) {
  const text = await surface.evaluate(el => [el.innerText,
    ...Array.from(el.querySelectorAll('[aria-label], [placeholder], [title]'),
      node => [node.getAttribute('aria-label'), node.placeholder, node.title].join(' ')),
  ].join('\n'));
  assert.doesNotMatch(text, /%\{|\b(?:zh|en|fr|es|ru)(?:-[A-Z]{2})?\.[a-z][\w.-]+/, name);
  if (!locale.startsWith('zh-')) assert.doesNotMatch(text, /\p{Script=Han}/u, name);
}

// A language change must invalidate the chunk index without losing either
// the open document or its current query.
async function checkBankIndex(page) {
  const id = key => page.getByTestId(key);
  const choose = async language => {
    await id('lawnforge-settings-open').click();
    await id('lawnforge-settings-language').getByRole('combobox').click();
    await page.getByRole('option', { name: language, exact: true }).click();
    await id('lawnforge-settings-close').click();
    await id('lawnforge-settings').waitFor({ state: 'hidden' });
  };
  await id('bnk-section').nth(1).click();
  const field = id('bnk-search').locator('input');
  const row = id('bnk-row').filter({ hasText: 'DIDX' });
  await field.fill('Index des médias');
  await row.waitFor();
  await choose('简体中文');
  await id('bnk-list-heading').getByText('数据块', { exact: true }).waitFor();
  assert.equal(await field.inputValue(), 'Index des médias');
  await row.waitFor({ state: 'hidden' });
  await field.fill('媒体索引');
  await row.click();
  const inspector = id('bnk-inspector');
  await inspector.getByText('块属性', { exact: true }).waitFor();
  await inspector.getByText('媒体索引', { exact: true }).waitFor();
  await choose('繁體中文');
  await id('bnk-list-heading').getByText('資料區塊', { exact: true }).waitFor();
  assert.equal(await field.inputValue(), '媒体索引');
  await row.waitFor({ state: 'hidden' });
  await field.fill('媒體索引');
  await row.waitFor();
  await choose('Français');
  await row.waitFor({ state: 'hidden' });
  await field.fill('Index des médias');
  await row.waitFor();
}

async function check(engine, fixtures) {
  const slugs = [...fixtures.keys()];
  const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
  const headings = new Map(slugs.map(slug => [slug, new Map()]));
  const guides = new Map(slugs.map(slug => [slug, new Set()]));
  try {
    for (const locale of locales) {
      const page = await browser.newPage({
        viewport: { width: 1440, height: 960 }, locale, reducedMotion: 'reduce',
      });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.on('console', message => {
        if (message.text().includes('no translation for')) errors.push(message.text());
      });
      page.setDefaultTimeout(15_000);
      const id = key => page.getByTestId(key);
      await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
      await id('lawnforge-welcome').waitFor();
      const toggle = id('lawnforge-nav-toggle');
      for (const slug of slugs) {
        const name = locale + ' ' + slug;
        if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
        await id('lawnforge-nav-' + slug).click();
        await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
        const launch = id('workspace-launch').filter({ visible: true });
        await launch.waitFor();
        const heading = await launch.getByRole('heading').first().innerText();
        assert.ok(heading.trim(), name);
        // Some headings (e.g. 加密或解密) are identical in both Chinese
        // scripts. Check the language for each heading and the guide per locale.
        const language = locale.split('-')[0];
        const titles = headings.get(slug);
        if (titles.has(heading)) assert.equal(titles.get(heading), language, name);
        titles.set(heading, language);
        if (locale.startsWith('zh-')) assert.match(heading, /\p{Script=Han}/u, name);
        const guide = await launch.getByTestId('workspace-guide-text').innerText();
        assert.ok(guide.trim(), name);
        guides.get(slug).add(guide);
        if (slug === 'bnk') {
          await launch.getByTestId('workspace-guide-2').click();
          await launch.getByTestId('workspace-guide-text').filter({ hasText: 'WEM Audio' }).waitFor();
        }
        await checkLabels(launch, locale, name);

        const fixture = fixtures.get(slug);
        await openLoadedFixture(page, slug, fixture);
        await checkLabels(id(fixture.testId), locale, name + ' with a document');
        if (slug === 'newton' && locale === 'en-US') {
          await id('newton-groups').getByText('1 resource', { exact: true }).waitFor();
          await id('newton-workspace').getByText(/· 1 group\./).waitFor();
        }
        if (slug === 'rsb') {
          await id('rsb-show-resources').click();
          await id('rsb-resource-search').locator('input').fill('ATLAS');
          await id('rsb-resource-row').and(page.getByRole('button', { name: 'ATLAS', exact: true })).click();
          const details = id('rsb-resource-details');
          await details.getByText('ATLAS', { exact: true }).waitFor();
          await checkLabels(id(fixture.testId), locale, name + ' resource details');
          if (locale === 'fr-FR') await details.getByText(/Chemin complet trouvé/).waitFor();
        }
        if (slug === 'bnk' && locale === 'fr-FR') await checkBankIndex(page);
      }
      assert.deepEqual(errors, [], locale);
      console.log(engine.name(), locale, '14 launch cards and loaded workspaces: OK');
      await page.close();
    }
    for (const [slug, texts] of guides) {
      assert.equal(texts.size, locales.length, slug + ' uses a localized guide in every locale');
    }
    console.log(engine.name(), 'localized headings, RSB details, NEWTON counts and BNK locale switch: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT || 'target');
  assert.equal(fixtures.size, 14);
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine, fixtures);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
