// Capture NSH shell and workspace states for visual review. See docs/testing.md.
const assert = require('node:assert/strict');
const { mkdir, writeFile } = require('node:fs/promises');
const { dirname, join, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./loaded-fixtures.cjs');
const { baseUrl, chromiumGpuOptions, testEnv } = require('./web-test-config.cjs');

const env = testEnv(process.env);
const locale = env.NSH_CAPTURE_LOCALE || 'en-US';
assert.ok(['en-US', 'zh-CN', 'zh-TW', 'fr-FR', 'es-ES', 'ru-RU'].includes(locale), 'Unknown NSH_CAPTURE_LOCALE');
const tools = [
  'rsb', 'rsb-patch', 'pak', 'dzip', 'smf', 'compiled-text', 'crypt-data', 'rton',
  'newton', 'pam', 'particle', 'reanim', 'wem', 'bnk',
];

const layouts = [
  { name: 'wide-dark', viewport: { width: 1440, height: 960 }, colorScheme: 'dark' },
  { name: 'wide-light', viewport: { width: 1440, height: 960 }, colorScheme: 'light' },
  { name: 'narrow-dark', viewport: { width: 390, height: 844 }, colorScheme: 'dark' },
  { name: 'narrow-light', viewport: { width: 390, height: 844 }, colorScheme: 'light' },
];

async function record(browser, url, { name, viewport, colorScheme }, output, fixtures) {
  const context = await browser.newContext({
    viewport, colorScheme, locale, deviceScaleFactor: 1, reducedMotion: 'reduce',
  });
  const errors = [];
  const failedAssets = [];
  const directory = join(output, browser.browserType().name(), name);
  let activeState = 'startup';
  try {
    // Avoid background requests to third parties during local captures.
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin
      ? route.continue() : route.abort());
    await context.addInitScript(({ appearance, locale }) => {
      localStorage.setItem('lawnforge-locale', locale);
      localStorage.setItem('lawnforge-appearance', appearance);
    }, { appearance: colorScheme, locale });
    const page = await context.newPage();
    page.on('pageerror', error => errors.push({ state: activeState, message: error.message }));
    const recordAssetFailure = (request, error) => {
      const asset = new URL(request.url());
      if (asset.origin === url.origin && ['stylesheet', 'script'].includes(request.resourceType())) {
        failedAssets.push({ state: activeState, path: asset.pathname, error });
      }
    };
    page.on('requestfailed', request => recordAssetFailure(request, request.failure()?.errorText));
    page.on('response', response => {
      if (response.status() >= 400) recordAssetFailure(response.request(), 'HTTP ' + response.status());
    });
    page.setDefaultTimeout(20_000);

    const id = value => page.getByTestId(value);
    const topbar = id('lawnforge-topbar');
    const toggle = id('lawnforge-nav-toggle');
    const sidebar = id('lawnforge-sidebar');
    const sideButton = slug => sidebar.getByTestId('lawnforge-nav-' + slug);
    await mkdir(directory, { recursive: true });
    const records = [];
    const shot = async (state, document) => {
      activeState = state;
      // A navigation click can leave the pointer over a newly mounted action.
      await page.mouse.move(1, 1);
      await page.waitForFunction(() => [...document.images].every(image =>
        image.complete || !image.getClientRects().length));
      await page.evaluate(async () => {
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      });
      const filename = state + '.png';
      await page.screenshot({ path: join(directory, filename), animations: 'disabled' });
      records.push({
        state, filename, document,
        topbar: await topbar.boundingBox(),
      });
    };
    const navigate = async slug => {
      activeState = slug;
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
      await sideButton(slug).click();
      if (tools.includes(slug)) {
        await id('workspace-launch').filter({ visible: true }).waitFor();
      } else {
        // Libraries and About keep the sidebar docked on wide screens.
        await id('lawnforge-' + slug).waitFor();
      }
      if (await toggle.getAttribute('aria-expanded') === 'false') {
        await sidebar.waitFor({ state: 'hidden' });
      }
    };

    await page.goto(url.href);
    await topbar.waitFor();
    await id('lawnforge-welcome').waitFor();
    await shot('home');
    if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
    await sidebar.waitFor();
    for (const slug of tools) assert.equal(await sideButton(slug).count(), 1, slug);
    await shot('navigation');
    for (const slug of ['libraries', 'about']) {
      await navigate(slug);
      await shot(slug);
    }

    await id('lawnforge-settings-open').click();
    const settings = id('lawnforge-settings');
    await settings.waitFor();
    await shot('settings');
    await id('lawnforge-settings-logs').click();
    await id('lawnforge-log-viewer').waitFor();
    await shot('logs');
    await page.keyboard.press('Escape');
    await settings.waitFor({ state: 'hidden' });

    for (const slug of tools) {
      await navigate(slug);
      await shot(slug);
      if (fixtures) {
        activeState = slug + '-loaded';
        const document = await openLoadedFixture(page, slug, fixtures.get(slug));
        if (slug === 'wem') await id('wem-ready').waitFor();
        await shot(activeState, document);
      }
    }
    await writeFile(join(directory, 'capture.json'), JSON.stringify({
      url: url.href, viewport, colorScheme, locale, pageErrors: errors, failedAssets, records,
    }, null, 2) + '\n');
    assert.deepEqual(errors, [], 'page errors');
    assert.deepEqual(failedAssets, [], 'asset errors');
    console.log(browser.browserType().name(), name, records.length + ' captures');
  } catch (error) {
    console.error(name, activeState, { pageErrors: errors, failedAssets });
    const page = context.pages().at(-1);
    if (page) {
      await page.screenshot({ path: join(directory, activeState + '-failed.png') }).catch(() => {});
      console.error((await page.locator('body').innerText({ timeout: 1000 }).catch(() => '')).slice(0, 1500));
    }
    throw error;
  } finally {
    await context.close();
  }
}

(async () => {
  const url = new URL(baseUrl(env.UI_TEST_URL));
  assert.ok(env.NSH_SCREENSHOT_DIR, 'NSH_SCREENSHOT_DIR is required');
  const output = resolve(env.NSH_SCREENSHOT_DIR);
  const engines = [chromium, webkit].filter(engine => !env.NSH_TEST_BROWSER || engine.name() === env.NSH_TEST_BROWSER);
  const selectedLayouts = layouts.filter(layout => !env.NSH_CAPTURE_LAYOUT || layout.name === env.NSH_CAPTURE_LAYOUT);
  assert.ok(selectedLayouts.length, 'Unknown NSH_CAPTURE_LAYOUT');
  const fixtures = process.env.NSH_FIXTURE_ROOT && await loadedFixtures(env.NSH_FIXTURE_ROOT);
  if (fixtures) assert.deepEqual([...fixtures.keys()].sort(), [...tools].sort(), 'every workspace needs a fixture');
  await mkdir(dirname(output), { recursive: true });
  await mkdir(output); // Never mix evidence from different builds.
  for (const engine of engines) {
    const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
    try {
      for (const layout of selectedLayouts) await record(browser, url, layout, output, fixtures);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
