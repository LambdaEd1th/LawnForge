// Exercise application-level flows against the packaged Web app, including a subpath.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const snapshots = process.env.NSH_SCREENSHOT_DIR;
const repository = 'https://github.com/LambdaEd1th/ed1ths-pvz-toolkit';
const api = 'https://api.github.com/repos/LambdaEd1th/ed1ths-pvz-toolkit/releases/latest';

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 960 },
      colorScheme: 'dark', locale: 'en-US',
      ...(engine === chromium ? { permissions: ['clipboard-read', 'clipboard-write'] } : {}),
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    let calls = 0;
    await context.route(api, route => {
      assert.equal(route.request().method(), 'GET');
      const version = ['v0.1.7', 'v99.1.10'][calls - 1];
      return route.fulfill({
        headers: { 'Access-Control-Allow-Origin': '*' },
        status: calls++ === 0 ? 503 : 200,
        json: { tag_name: version },
      });
    });
    await context.route('https://github.com/**', route => route.fulfill({ status: 200, body: 'Local link fixture' }));
    await context.route('https://avatars.githubusercontent.com/**', route => route.abort());
    page.setDefaultTimeout(18_000);
    const id = name => page.getByTestId(name);
    const settings = id('toolkit-settings');
    const capture = name => snapshots && page.screenshot({ path: resolve(snapshots, `nsh-${engine.name()}-${name}.png`), animations: 'disabled' });
    const navigate = async name => {
      const toggle = id('toolkit-nav-toggle');
      const sidebar = id('toolkit-sidebar');
      await toggle.waitFor();
      if (!(await sidebar.isVisible())) await toggle.click();
      await sidebar.getByRole('button', { name, exact: true }).click();
    };
    const popup = async (trigger, target) => {
      const opening = context.waitForEvent('page', { timeout: 8_000 });
      await trigger.click();
      const newPage = await opening;
      await newPage.waitForURL(target);
      await newPage.close();
    };
    const update = (text) => id('toolkit-settings-update').filter({ hasText: text }).waitFor();
    const focus = testId => page.waitForFunction(
      testId => document.activeElement?.getAttribute('data-testid') === testId,
      testId,
      { timeout: 5_000 },
    );

    await page.goto(url);
    await navigate('About');
    const about = id('toolkit-about');
    await about.waitFor();
    assert.equal(await about.getByTestId('toolkit-about-format').count(), 14);
    assert.ok(await about.getByText('Native Shell 0.6', { exact: true }).isVisible());
    await capture('about-desktop');
    await popup(id('toolkit-repository'), repository);
    await popup(about.getByRole('link', { name: 'Twinning', exact: true }), 'https://github.com/twinstar6980/Twinning');

    await id('toolkit-settings-open').click();
    await settings.waitFor();
    await focus('toolkit-settings-close');
    await page.keyboard.press('Shift+Tab');
    await focus('toolkit-settings-update');
    await page.keyboard.press('Tab');
    await focus('toolkit-settings-close');
    assert.equal(calls, 0, 'checking for a release is user-triggered');
    await capture('settings-desktop');
    await id('toolkit-settings-update').click();
    await update('Check failed');
    await id('toolkit-settings-update').click();
    await update("You're up to date");
    await id('toolkit-settings-update').click();
    await update('Update to 99.1.10');
    assert.equal(calls, 3);
    await popup(id('toolkit-settings-update'), repository + '/releases/latest');

    await id('toolkit-settings-logs').click();
    const logs = id('toolkit-log-viewer');
    await logs.waitFor();
    await logs.getByText(/Version 99\.1\.10 is available/).first().waitFor();
    await capture('logs-desktop');
    await id('toolkit-logs-copy').click();
    await id('toolkit-logs-copy').filter({ hasText: 'Copied' }).waitFor();
    if (engine === chromium) {
      const copied = await page.evaluate(() => navigator.clipboard.readText());
      assert.match(copied, /Update check failed: GitHub returned HTTP 503/);
      assert.match(copied, /Version 99\.1\.10 is available/);
    }
    await id('toolkit-logs-clear').click();
    await logs.getByText('No logs yet', { exact: true }).waitFor();
    assert.equal(await id('toolkit-logs-copy').isDisabled(), true);
    await id('toolkit-settings-close').focus();
    await page.keyboard.press('Shift+Tab');
    await focus('toolkit-logs-refresh');
    await page.keyboard.press('Tab');
    await focus('toolkit-settings-close');

    await id('toolkit-settings-general').click();
    await id('toolkit-settings-language').getByRole('combobox').click();
    await page.getByRole('option', { name: '中文', exact: true }).click();
    await settings.getByText('设置', { exact: true }).waitFor();
    await id('toolkit-appearance-light').click();
    await page.keyboard.press('Escape');
    await settings.waitFor({ state: 'hidden' });
    await focus('toolkit-settings-open');
    assert.deepEqual(await page.evaluate(() => [
      localStorage.getItem('ed1ths-pvz-toolkit-locale'), localStorage.getItem('ed1ths-pvz-toolkit-appearance'),
    ]), ['zh-CN', 'light']);

    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload();
    await navigate('关于');
    await about.waitFor();
    await id('toolkit-home').getByText('关于', { exact: true }).waitFor();
    await capture('about-mobile');
    await id('toolkit-settings-open').click();
    await settings.getByText('设置', { exact: true }).waitFor();
    await capture('settings-mobile');
    await id('toolkit-settings-close').click();
    await focus('toolkit-settings-open');
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'About, settings, keyboard focus, release check, logs, clipboard and narrow layout: OK');
  } finally {
    await browser.close();
  }
}

(async () => {
  if (snapshots) await mkdir(snapshots, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
