// Exercise application-level flows against the packaged Web app, including a subpath.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const snapshots = process.env.NSH_SCREENSHOT_DIR;
const repository = 'https://github.com/LambdaEd1th/ed1ths-pvz-toolkit';
const api = 'https://api.github.com/repos/LambdaEd1th/ed1ths-pvz-toolkit/releases/latest';

async function checkSunflower(page, expectedSize) {
  await page.waitForFunction(side => {
    const image = document.querySelector('[data-testid="toolkit-home-sunflower"]');
    const stage = document.querySelector('[data-testid="toolkit-home-preview-stage"]');
    const bitmap = image?.matches('img') ? image : image?.querySelector('img');
    if (!stage || !bitmap?.complete || bitmap.naturalWidth !== 390 || bitmap.naturalHeight !== 390) {
      return false;
    }
    const a = image.getBoundingClientRect(), b = stage.getBoundingClientRect();
    const near = (x, y) => Math.abs(x - y) <= 1;
    // Inspect the layout box, not just the projected size: a small image
    // scaled up to this size looks identical to getBoundingClientRect().
    return ['clip', 'hidden'].includes(getComputedStyle(stage).overflow)
      && near(image.offsetWidth, side) && near(image.offsetHeight, side)
      && near(a.x + a.width / 2, b.x + b.width / 2)
      && near(a.y + a.height / 2, b.y + b.height / 2);
  }, expectedSize);
}

async function checkResponsiveHome(page) {
  for (const [width, columns, stacked, side] of [
    [720, 1, true, 403.2], [721, 2, true, 403.2],
    [920, 2, true, 403.2], [921, 2, false, 362.88],
    [1120, 2, false, 362.88], [1121, 4, false, 403.2],
  ]) {
    await page.setViewportSize({ width, height: 960 });
    const frameWidth = Math.min(1040, width - (width <= 720 ? 12 : 32));
    await page.waitForFunction(({ columns, stacked, frameWidth }) => {
      const home = document.querySelector('[data-testid="toolkit-welcome"]')?.getBoundingClientRect();
      const actions = document.querySelector('[data-testid="toolkit-home-actions"]')?.getBoundingClientRect();
      const stage = document.querySelector('[data-testid="toolkit-home-preview-stage"]')?.getBoundingClientRect();
      const cards = Array.from(document.querySelectorAll('[data-testid^="toolkit-home-workspace-card-"]'),
        card => card.getBoundingClientRect());
      return home && actions && stage && cards.length === 14
        && Math.abs(home.width - frameWidth) <= 1
        && Math.abs(home.x + home.width / 2 - window.innerWidth / 2) <= 1
        && cards.filter(card => Math.abs(card.y - cards[0].y) <= 1).length === columns
        && (stacked ? stage.y > actions.bottom : stage.x > actions.right);
    }, { columns, stacked, frameWidth });
    await checkSunflower(page, side);
  }
  await page.setViewportSize({ width: 1440, height: 960 });
}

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
    let completeFirstCheck;
    const firstResponse = new Promise(resolve => { completeFirstCheck = resolve; });
    await context.route(api, async route => {
      assert.equal(route.request().method(), 'GET');
      const attempt = calls++;
      if (attempt === 0) await firstResponse;
      const version = ['v0.1.7', 'v99.1.10'][attempt - 1];
      return route.fulfill({
        headers: { 'Access-Control-Allow-Origin': '*' },
        status: attempt === 0 ? 503 : 200,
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
      // A retiring rail can still be visible while excluded from navigation.
      await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')?.offsetWidth
        === (innerWidth <= 1200 ? Math.min(280, innerWidth - 34) : 256));
      if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
      await toggle.and(page.locator('[aria-expanded="true"]')).waitFor();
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
    const near = (actual, expected, description) =>
      assert.ok(Math.abs(actual - expected) <= 1, `${description}: expected ${expected}, got ${actual}`);
    const settingsLayout = async (viewport, expectedWidth) => {
      const expected = { x: (viewport.width - expectedWidth) / 2, y: (viewport.height - 520) / 2,
        width: expectedWidth, height: 520 };
      const groups = [
        ['toolkit-settings-tabs', ['general', 'logs'].map(name => `toolkit-settings-${name}`)],
        ['toolkit-settings-appearance', ['system', 'light', 'dark'].map(name => `toolkit-appearance-${name}`)],
      ];
      // Near the end of the entrance the panel width already rounds to its
      // destination, but its translated y or scaled height may still differ.
      const measured = await page.waitForFunction(({ expected, groups }) => {
        const root = document.querySelector('[data-testid="toolkit-settings"]');
        const rect = el => el && el.getBoundingClientRect().toJSON();
        const find = name => rect(root?.querySelector(`[data-testid="${name}"]`));
        const panel = rect(root);
        const boxes = groups.map(([wrapper, names]) => [wrapper, find(wrapper), names.map(find)]);
        return panel && Object.entries(expected).every(([field, value]) => Math.abs(panel[field] - value) <= 1) &&
          boxes.every(([, group, items]) => group?.width && items.every(item => item?.width)) &&
          { panel, boxes };
      }, { expected, groups });
      const { panel, boxes: capturedGroups } = await measured.jsonValue();
      await measured.dispose();
      near(panel.width, expected.width, 'settings width');
      near(panel.height, expected.height, 'settings height');
      near(panel.x, expected.x, 'horizontal center');
      near(panel.y, expected.y, 'vertical center');
      for (const [wrapper, group, boxes] of capturedGroups) {
        near(group.x, panel.x + 21, `${wrapper} left gutter`);
        near(group.width, panel.width - 42, `${wrapper} available width`);
        near(group.height, 46, `${wrapper} height`);
        for (const box of boxes) near(box.width, boxes[0].width, `${wrapper} equal columns`);
      }
    };

    await page.goto(url);
    await checkSunflower(page, 403.2);
    await checkResponsiveHome(page);
    await navigate('About');
    const about = id('toolkit-about');
    await about.waitFor();
    assert.equal(await about.getByTestId('toolkit-about-format').count(), 14);
    assert.ok(await about.getByText('Native Shell 0.7.0', { exact: true }).isVisible());
    await capture('about-desktop');
    await popup(id('toolkit-repository'), repository);
    await popup(about.getByRole('link', { name: 'Twinning', exact: true }), 'https://github.com/twinstar6980/Twinning');

    await id('toolkit-settings-open').click();
    await settings.waitFor();
    await focus('toolkit-settings-close');
    await settingsLayout({ width: 1440, height: 960 }, 448);
    assert.equal(await id('toolkit-settings-general').getAttribute('aria-selected'), 'true');
    assert.equal(await id('toolkit-appearance-system').getAttribute('aria-pressed'), 'true');
    await page.keyboard.press('Tab');
    await focus('toolkit-settings-general');
    await page.keyboard.press('ArrowRight');
    await focus('toolkit-settings-logs');
    await id('toolkit-log-viewer').waitFor();
    await page.keyboard.press('ArrowLeft');
    await focus('toolkit-settings-general');
    await id('toolkit-settings-appearance').waitFor();
    await id('toolkit-settings-close').focus();
    await page.keyboard.press('Shift+Tab');
    await focus('toolkit-settings-update');
    await page.keyboard.press('Tab');
    await focus('toolkit-settings-close');
    assert.equal(calls, 0, 'checking for a release is user-triggered');
    await capture('settings-desktop');
    await id('toolkit-settings-update').click();
    await update('Checking for updates');
    try {
      assert.equal(await id('toolkit-settings-update').isDisabled(), true);
      await id('toolkit-settings-close').focus();
      await page.keyboard.press('Shift+Tab');
      await focus('toolkit-appearance-dark');
      await page.keyboard.press('Tab');
      await focus('toolkit-settings-close');
      assert.equal(await id('toolkit-appearance-system').getAttribute('aria-pressed'), 'true');
    } finally {
      completeFirstCheck();
    }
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
    const [logBox, refreshBox] = await Promise.all([
      logs.boundingBox(), id('toolkit-logs-refresh').boundingBox(),
    ]);
    assert.ok(logBox.height >= 250, 'logs fill the available modal height');
    near(refreshBox.y - (logBox.y + logBox.height), 21, 'log action separator spacing');
    // NSH lays out wrapped log lines as separate runs, including sometimes
    // splitting the version message just before “available”. Clipboard below
    // still verifies the underlying fully joined message.
    await logs.getByText(/Version 99\.1\.10/).first().waitFor();
    assert.match(await id('toolkit-log-summary').innerText(), /3\s+entries/);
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
    // Resizing an already open dialog should update its geometry without
    // leaving the page or losing the selected settings tab.
    for (const [width, height, panelWidth] of [[390, 844, 366], [1440, 960, 448]]) {
      await page.setViewportSize({ width, height });
      await settingsLayout({ width, height }, panelWidth);
      assert.equal(await id('toolkit-settings-general').getAttribute('aria-selected'), 'true');
    }
    const languages = id('toolkit-settings-language').getByRole('combobox');
    const chinese = page.getByRole('option', { name: '中文', exact: true });
    await languages.click();
    await chinese.waitFor();
    await page.keyboard.press('Escape');
    await chinese.waitFor({ state: 'hidden' });
    assert.equal(await settings.isVisible(), true, 'Escape first closes the open language list');
    await languages.click();
    await chinese.click();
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
    await page.locator('.nsh-root.nsh-scheme-light').waitFor();
    await navigate('关于');
    await about.waitFor();
    await id('toolkit-home').getByText('关于', { exact: true }).waitFor();
    await capture('about-mobile');
    await id('toolkit-settings-open').click();
    await settings.getByText('设置', { exact: true }).waitFor();
    await settingsLayout({ width: 390, height: 844 }, 366);
    assert.equal(await id('toolkit-appearance-light').getAttribute('aria-pressed'), 'true');
    await capture('settings-mobile');
    await id('toolkit-settings-close').click();
    await focus('toolkit-settings-open');
    assert.deepEqual(errors, []);

    // An override opposite to the system theme must also survive the
    // first render in a fresh context (where no settings dialog is mounted).
    const cold = await browser.newPage({ viewport: { width: 390, height: 844 }, colorScheme: 'light', deviceScaleFactor: 2 });
    try {
      const panics = [];
      cold.on('console', message => {
        if (message.text().includes('nsh panicked')) panics.push(message.text());
      });
      await cold.addInitScript(() => localStorage.setItem('ed1ths-pvz-toolkit-appearance', 'dark'));
      await cold.goto(url);
      await cold.getByTestId('toolkit-nav-toggle').waitFor();
      await cold.locator('.nsh-root.nsh-scheme-dark').waitFor();
      await checkSunflower(cold, 334.656);
      assert.deepEqual(panics, []);
    } finally {
      await cold.close();
    }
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
