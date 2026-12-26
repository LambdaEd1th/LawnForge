// Optional visual review, not a pixel-equality test. Serve the baseline
// (migration start commit 7eafbb4) at LEGACY_UI_TEST_URL, and an NSH Web
// package at UI_TEST_URL. Set NSH_SCREENSHOT_DIR to a new output directory.
// NSH_TEST_BROWSER can limit a run to chromium or webkit.
// NSH_PARITY_FIXTURES adds loaded views from build-nsh-fixtures.sh.
// NSH_PARITY_LAYOUT can limit captures to a single theme/viewport pair.
// NSH_PARITY_LOCALE selects the English (default) or Simplified Chinese shell.
// NSH_PARITY_DRAWER_RATIO seeds the same saved handle position in both apps.
// From scripts/ui-tests with Playwright and its browsers installed:
// LEGACY_UI_TEST_URL=http://127.0.0.1:8181/ \
// UI_TEST_URL=http://127.0.0.1:8182/LawnForge/ \
// NSH_SCREENSHOT_DIR=../../target/nsh-paired-review node capture-nsh-parity.cjs
const assert = require('node:assert/strict');
const { mkdir, writeFile } = require('node:fs/promises');
const { dirname, join, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const drawerRatioKey = 'ed1ths-pvz-toolkit.tool-drawer-handle-ratio.v1';
const drawerRatio = process.env.NSH_PARITY_DRAWER_RATIO;
const locale = process.env.NSH_PARITY_LOCALE || 'en-US';
assert.ok(['en-US', 'zh-CN'].includes(locale), 'NSH_PARITY_LOCALE must be en-US or zh-CN');
const labels = locale === 'zh-CN'
  ? { libraries: '格式库', about: '关于', logs: '日志', closeMenu: '关闭菜单' }
  : { libraries: 'Libraries', about: 'About', logs: 'Logs', closeMenu: 'Close menu' };

const tools = [
  ['rsb', 'RSB Archive'],
  ['rsb-patch', 'RSB Patch'],
  ['pak', 'PAK Archive'],
  ['dzip', 'DZip Archive'],
  ['smf', 'SMF Container'],
  ['compiled-text', 'Compiled Text'],
  ['crypt-data', 'Crypt-Data'],
  ['pam', 'PAM Editor'],
  ['particle', 'Particle Editor'],
  ['reanim', 'REANIM Editor'],
  ['wem', 'WEM Audio'],
  ['bnk', 'BNK Archive'],
  ['newton', 'NEWTON Manifest'],
  // Loading the legacy RTON stylesheet changes the document's inherited
  // line-height. Capture it last so other tools keep their first-open layout.
  ['rton', 'RTON Editor'],
];

const layouts = [
  { name: 'wide-dark', viewport: { width: 1440, height: 960 }, colorScheme: 'dark' },
  { name: 'wide-light', viewport: { width: 1440, height: 960 }, colorScheme: 'light' },
  { name: 'narrow-dark', viewport: { width: 390, height: 844 }, colorScheme: 'dark' },
  { name: 'narrow-light', viewport: { width: 390, height: 844 }, colorScheme: 'light' },
];

function required(name) {
  assert.ok(process.env[name], name + ' is required');
  return process.env[name];
}

async function record(browser, url, app, { name, viewport, colorScheme }, output, fixtures) {
  const context = await browser.newContext({
    viewport, colorScheme, locale, deviceScaleFactor: 1, reducedMotion: 'reduce',
  });
  const errors = [];
  const failedAssets = [];
  const directory = join(output, browser.browserType().name(), name, app);
  let activeState = 'startup';
  try {
    // Keep captures local and deterministic: no background update checks,
    // profile images or other third-party network dependencies.
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin
      ? route.continue() : route.abort());
    await context.addInitScript(({ appearance, locale, drawerRatio, drawerRatioKey }) => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', locale);
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', appearance);
      if (drawerRatio !== undefined) localStorage.setItem(drawerRatioKey, drawerRatio);
    }, { appearance: colorScheme, locale, drawerRatio, drawerRatioKey });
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
    const legacy = app === 'legacy';
    const id = value => page.getByTestId(value);
    const topbar = legacy ? page.locator('.tk-appbar') : id('lawnforge-topbar');
    const toggle = legacy ? topbar.locator('.tk-icon-button').first() : id('lawnforge-nav-toggle');
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const sideButton = (slug, label) => legacy
      ? slug ? sidebar.locator('button[data-tool="' + slug + '"]')
        : sidebar.locator('button').filter({ has: page.getByText(label, { exact: true }) })
      : sidebar.getByRole('button', { name: label, exact: true });
    await mkdir(directory, { recursive: true });
    const records = [];
    const shot = async (state, document) => {
      activeState = state;
      // Dioxus can expose a mounted workspace before its Stylesheet component
      // has applied the linked CSS. Wait for local styles before sampling.
      await page.waitForFunction(() => Array.from(document.querySelectorAll('link[rel="stylesheet"]'))
        .every(link => link.disabled || !matchMedia(link.media || 'all').matches || link.sheet));
      await page.evaluate(async () => {
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      });
      const filename = state + '.png';
      await page.screenshot({ path: join(directory, filename), animations: 'disabled' });
      const handle = (legacy
        ? page.locator('.tk-tool-slot--active .ui-tool-drawer-handle:visible')
        : page.locator('[data-testid="tool-drawer-handle"]:visible')).first();
      const drawerHandle = await handle.isVisible();
      records.push({
        state, filename, document,
        topbar: await topbar.boundingBox(),
        drawerHandle,
        drawerHandleBox: drawerHandle ? await handle.boundingBox() : null,
        drawerHandlePreference: drawerHandle ? await page.evaluate(key =>
          localStorage.getItem(key), drawerRatioKey) : null,
      });
    };
    const navigate = async (slug, label) => {
      activeState = slug || label.toLowerCase();
      if (!(await sidebar.isVisible())) await toggle.click();
      await sideButton(slug, label).click();
      if (legacy) {
        await page.waitForFunction(label =>
          document.querySelector('.tk-breadcrumb strong')?.textContent.trim() === label, label);
      } else {
        await topbar.getByText(label, { exact: true }).waitFor();
      }
    };

    await page.goto(url.href);
    await topbar.waitFor();
    if (legacy) {
      await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
      await page.waitForFunction(() => {
        const bar = document.querySelector('.tk-appbar');
        return bar && getComputedStyle(bar).position === 'fixed';
      });
    } else await id('lawnforge-welcome').waitFor();
    await shot('home');
    if (!(await sidebar.isVisible())) await toggle.click();
    await sidebar.waitFor();
    for (const [slug, label] of tools) assert.equal(await sideButton(slug, label).count(), 1, label);
    await shot('navigation');
    // Capture the shell before any tool stylesheets or fixture logs are loaded.
    await navigate(null, labels.libraries);
    await shot('libraries');
    await navigate(null, labels.about);
    await shot('about');

    await (legacy ? page.locator('.tk-settings-button') : id('lawnforge-settings-open')).click();
    const settings = legacy ? page.locator('.tk-settings-panel') : id('lawnforge-settings');
    await settings.waitFor();
    await shot('settings');
    await settings.getByRole('tab', { name: labels.logs, exact: true }).click();
    await (legacy ? page.locator('.tk-settings-log-viewer') : id('lawnforge-log-viewer')).waitFor();
    await shot('logs');
    await page.keyboard.press('Escape');
    await settings.waitFor({ state: 'hidden' });

    for (const [slug, label] of tools) {
      await navigate(slug, label);
      if (legacy) await page.locator('.tk-tool-slot--active').waitFor();
      if (legacy && slug === 'dzip') {
        await page.waitForFunction(() => {
          const workspace = document.querySelector('.tk-tool-slot--active .dzip-empty-workspace');
          return workspace && getComputedStyle(workspace).display === 'grid';
        });
      }
      if (legacy && slug === 'rton') {
        // Multiple legacy stylesheets set the initial icon size. A mounted
        // editor alone does not mean the final component styles have loaded.
        await page.waitForFunction(() =>
          document.querySelector('.tk-tool-slot--active .empty-editor-icon')?.offsetWidth === 56);
      }
      if (slug === 'pam') {
        // Before the first resize the 300x150 canvas shows the CSS fallback,
        // which uses different tiles than the rendered preview.
        await page.waitForFunction(legacy => {
          const canvas = document.querySelector(legacy ? '.tk-tool-slot--active .pam-stage-canvas'
            : 'canvas[data-testid="pam-empty-checkerboard"], [data-testid="pam-empty-checkerboard"] canvas');
          return canvas?.clientWidth > 0 && canvas.width > 0
            && (canvas.width !== 300 || canvas.height !== 150);
        }, legacy);
      }
      await shot(slug);
      if (fixtures) {
        activeState = slug + '-loaded';
        const document = await openLoadedFixture(page, legacy, slug, fixtures.get(slug), labels.closeMenu);
        await shot(activeState, document);
      }
    }
    await writeFile(join(directory, 'capture.json'), JSON.stringify({
      app, url: url.href, viewport, colorScheme, locale, pageErrors: errors, failedAssets, records,
    }, null, 2) + '\n');
    // The baseline package is immutable and may have its own startup errors.
    // Keep its evidence and flag them; the port must have no page errors.
    if (errors.length && legacy) console.warn('Baseline page errors:', name, errors);
    if (!legacy) assert.deepEqual(errors, [], app + ' page errors');
    console.log(browser.browserType().name(), name, app, records.length + ' captures');
  } catch (error) {
    console.error(app, name, activeState, { pageErrors: errors, failedAssets });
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
  const legacy = new URL(required('LEGACY_UI_TEST_URL'));
  const nsh = new URL(required('UI_TEST_URL'));
  assert.notEqual(legacy.href, nsh.href, 'serve two separate builds');
  if (drawerRatio !== undefined) assert.ok(drawerRatio.trim() && Number(drawerRatio) >= 0
    && Number(drawerRatio) <= 1, 'NSH_PARITY_DRAWER_RATIO must be a number from 0 to 1');
  const output = resolve(required('NSH_SCREENSHOT_DIR'));
  const engines = [chromium, webkit].filter(engine =>
    !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  const selectedLayouts = layouts.filter(layout =>
    !process.env.NSH_PARITY_LAYOUT || layout.name === process.env.NSH_PARITY_LAYOUT);
  assert.ok(selectedLayouts.length, 'Unknown NSH_PARITY_LAYOUT');
  const fixtures = process.env.NSH_PARITY_FIXTURES && await loadedFixtures(process.env.NSH_PARITY_FIXTURES);
  if (fixtures) {
    assert.deepEqual([...fixtures.keys()].sort(), tools.map(([slug]) => slug).sort(),
      'loaded comparisons must cover the same tools as the shell review');
  }
  await mkdir(dirname(output), { recursive: true });
  await mkdir(output); // Never mix evidence from different builds.
  for (const engine of engines) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const layout of selectedLayouts) {
        // Each app gets a clean context. Running sequentially avoids capture
        // races and GPU contention between the baseline and port.
        await record(browser, legacy, 'legacy', layout, output, fixtures);
        await record(browser, nsh, 'nsh', layout, output, fixtures);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
