// Exercise application-level flows against the packaged Web app, including a subpath.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const snapshots = process.env.NSH_SCREENSHOT_DIR;
const repository = 'https://github.com/LambdaEd1th/LawnForge';
const api = 'https://api.github.com/repos/LambdaEd1th/LawnForge/releases/latest';

async function checkSunflower(page, expectedSize) {
  await page.waitForFunction(side => {
    const image = document.querySelector('[data-testid="lawnforge-home-sunflower"]');
    const stage = document.querySelector('[data-testid="lawnforge-home-preview-stage"]');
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
      const home = document.querySelector('[data-testid="lawnforge-welcome"]')?.getBoundingClientRect();
      const actions = document.querySelector('[data-testid="lawnforge-home-actions"]')?.getBoundingClientRect();
      const stage = document.querySelector('[data-testid="lawnforge-home-preview-stage"]')?.getBoundingClientRect();
      const cards = Array.from(document.querySelectorAll('[data-testid^="lawnforge-home-workspace-card-"]'),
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

async function checkResponsiveAbout(page, capture) {
  const nav = page.getByTestId('lawnforge-nav-toggle');
  const desktop = { width: 1440, height: 960 };
  // Measure against the legacy content-container thresholds rather than broad
  // browser media queries: 850px must still place Mission and Maintainer side by side.
  for (const [width, viewportHeight, gutter, contentWidth, columns] of [
    [1440, 960, 12, 1040, 3], [850, 960, 0, 806, 3],
    [800, 960, 0, 756, 2], [390, 844, 0, 376, 1],
  ]) {
    await page.setViewportSize({ width, height: viewportHeight });
    if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
    const result = await page.waitForFunction(({ gutter, contentWidth, columns }) => {
      const get = name => document.querySelector(`[data-testid="lawnforge-about-${name}"]`);
      const box = node => node?.getBoundingClientRect().toJSON();
      const root = box(document.querySelector('[data-testid="lawnforge-about"]'));
      const content = box(get('content'));
      const hero = box(get('hero'));
      const mission = box(get('mission'));
      const maintainer = box(get('maintainer-card'));
      const stack = box(get('stack'));
      const credits = box(get('credits'));
      const formats = Array.from(document.querySelectorAll('[data-testid="lawnforge-about-format"]'), box);
      const badge = box(get('format-badge'));
      const near = (a, b) => Math.abs(a - b) <= 1;
      if (!root || !content || !hero || !mission || !maintainer || !stack || !credits || !badge || formats.length !== 14
        || !near(root.x, gutter) || !near(content.width, contentWidth)) return false;
      const settledGrid = columns === 3 ? near(mission.y, maintainer.y)
        : columns === 2 ? near(maintainer.y, stack.y) && near(mission.bottom + 16, maintainer.y)
        : near(mission.bottom + 16, maintainer.y) && near(maintainer.bottom + 16, stack.y);
      if (!settledGrid) return false;
      const card = get('mission');
      const radius = parseFloat(getComputedStyle(card.querySelector(':scope > .nsh-border') ?? card).borderTopLeftRadius);
      return { root, content, hero, mission, maintainer, stack, credits, formats, badge, radius };
    }, { gutter, contentWidth, columns });
    const { root, content, hero, mission, maintainer, stack, credits, formats, badge, radius } = await result.jsonValue();
    await result.dispose();
    const near = (actual, expected, description) => assert.ok(Math.abs(actual - expected) <= 1,
      `${width}px ${description}: ${actual} vs ${expected}`);
    near(root.width, width - gutter * 2, 'utility viewport width');
    const viewport = await page.getByTestId('lawnforge-content').boundingBox();
    near(viewport.y, width <= 720 ? 82 : 88, 'content viewport origin');
    near(viewport.y + viewport.height, viewportHeight - (width <= 720 ? 7 : 12), 'content bottom');
    near(root.bottom, viewport.y + viewport.height, 'utility fills the content viewport');
    near(content.x, (width - contentWidth) / 2, 'centered content');
    near(hero.y, width <= 720 ? 90 : 110, 'hero top');
    near(hero.bottom, mission.y, 'hero meets the first grid row');
    near(radius, columns === 1 ? 21 : 16, 'outer panel radius');
    near(badge.width, 44, 'format badge width');
    near(badge.height, 38, 'format badge height');
    assert.equal(formats.filter(tile => Math.abs(tile.y - formats[0].y) <= 1).length, columns === 1 ? 1 : 3);
    if (columns === 3) {
      near(mission.right + 16, maintainer.x, 'first row gap');
      near(stack.right + 16, credits.x, 'second row gap');
      near(credits.y, stack.y, 'legacy second row');
      near(maintainer.height, mission.height, 'equal first row height');
    } else if (columns === 2) {
      near(mission.width, contentWidth, 'two-column mission span');
      near(maintainer.right + 16, stack.x, 'two-column second row gap');
      near(credits.width, contentWidth, 'two-column credits span');
    } else {
      near(maintainer.width, contentWidth, 'single-column maintainer');
      near(stack.bottom + 16, credits.y, 'single-column final row');
    }
    await capture(`about-${width}`);
  }
  await page.setViewportSize(desktop);
  await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-about-content"]')?.offsetWidth === 1040);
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
    const settings = id('lawnforge-settings');
    const capture = name => snapshots && page.screenshot({ path: resolve(snapshots, `nsh-${engine.name()}-${name}.png`), animations: 'disabled' });
    const navigate = async name => {
      const toggle = id('lawnforge-nav-toggle');
      const sidebar = id('lawnforge-sidebar');
      await toggle.waitFor();
      // A retiring rail can still be visible while excluded from navigation.
      await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-sidebar"]')?.offsetWidth
        === (innerWidth <= 1200 ? Math.min(280, innerWidth - 34) : 256));
      if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
      await toggle.and(page.locator('[aria-expanded="true"]')).waitFor();
      await sidebar.getByRole('button', { name, exact: true }).click();
    };
    const popup = async (trigger, target) => {
      await trigger.scrollIntoViewIfNeeded();
      const node = await trigger.elementHandle();
      try {
        await page.waitForFunction(element => {
          const { x, y, width, height } = element.getBoundingClientRect();
          return width && height && element.contains(document.elementFromPoint(x + width / 2, y + height / 2));
        }, node);
      } finally {
        await node.dispose();
      }
      const opening = context.waitForEvent('page', { timeout: 8_000 });
      await trigger.click();
      const newPage = await opening;
      await newPage.waitForURL(target);
      await newPage.close();
    };
    const update = (text) => id('lawnforge-settings-update').filter({ hasText: text }).waitFor();
    const focus = testId => page.waitForFunction(
      testId => document.activeElement?.getAttribute('data-testid') === testId,
      testId,
      { timeout: 5_000 },
    );
    const hasFocusRing = async testId => {
      const observed = await page.waitForFunction(testId => {
        const node = document.querySelector(`[data-testid="${testId}"]`);
        return node && [node, ...node.children].some(el => {
          const style = getComputedStyle(el);
          return testId === 'lawnforge-log-viewer'
            ? style.boxShadow.includes('51, 204, 187')
            : style.outlineColor === 'rgb(51, 204, 187)' && style.outlineWidth === '2px' && style.outlineOffset === '2px';
        });
      }, testId, { timeout: 5_000 });
      await observed.dispose();
    };
    const near = (actual, expected, description) =>
      assert.ok(Math.abs(actual - expected) <= 1, `${description}: expected ${expected}, got ${actual}`);
    const settingsLayout = async (viewport, expectedWidth) => {
      const expected = { x: (viewport.width - expectedWidth) / 2, y: (viewport.height - 520) / 2,
        width: expectedWidth, height: 520 };
      const groups = [
        ['lawnforge-settings-tabs', ['general', 'logs'].map(name => `lawnforge-settings-${name}`)],
        ['lawnforge-settings-appearance', ['system', 'light', 'dark'].map(name => `lawnforge-appearance-${name}`)],
      ];
      // Near the end of the entrance the panel width already rounds to its
      // destination, but its translated y or scaled height may still differ.
      const measured = await page.waitForFunction(({ expected, groups }) => {
        const root = document.querySelector('[data-testid="lawnforge-settings"]');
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
    const about = id('lawnforge-about');
    await about.waitFor();
    assert.equal(await about.getByTestId('lawnforge-about-format').count(), 14);
    assert.ok(await about.getByText('Native Shell 0.11.0', { exact: true }).isVisible());
    assert.ok(await about.getByText('WGPU 31', { exact: true }).isVisible());
    await capture('about-desktop');
    await popup(id('lawnforge-repository'), repository);
    await popup(about.getByRole('link', { name: 'Twinning', exact: true }), 'https://github.com/twinstar6980/Twinning');
    await checkResponsiveAbout(page, capture);

    await id('lawnforge-settings-open').click();
    await settings.waitFor();
    await focus('lawnforge-settings-close');
    await settingsLayout({ width: 1440, height: 960 }, 448);
    await hasFocusRing('lawnforge-settings-close');
    assert.equal(await id('lawnforge-settings-general').getAttribute('aria-selected'), 'true');
    assert.equal(await id('lawnforge-appearance-system').getAttribute('aria-pressed'), 'true');
    await page.keyboard.press('Tab');
    await focus('lawnforge-settings-general');
    await page.keyboard.press('ArrowRight');
    await focus('lawnforge-settings-logs');
    await hasFocusRing('lawnforge-settings-logs');
    await id('lawnforge-log-viewer').waitFor();
    await page.keyboard.press('ArrowLeft');
    await focus('lawnforge-settings-general');
    await id('lawnforge-settings-appearance').waitFor();

    await page.keyboard.press('End');
    await focus('lawnforge-settings-logs');
    await hasFocusRing('lawnforge-settings-logs');
    await page.keyboard.press('Space');
    assert.equal(await id('lawnforge-settings-logs').getAttribute('aria-selected'), 'true');
    await page.keyboard.press('Home');
    await focus('lawnforge-settings-general');
    await hasFocusRing('lawnforge-settings-general');
    await page.keyboard.press('Enter');
    assert.equal(await id('lawnforge-settings-general').getAttribute('aria-selected'), 'true');

    const noCloseRing = async () => {
      const unfocused = await page.waitForFunction(() => {
        const close = document.querySelector('[data-testid="lawnforge-settings-close"]');
        return close && [close, ...close.children].every(el => {
          const style = getComputedStyle(el);
          return style.outlineColor !== 'rgb(51, 204, 187)' || style.outlineWidth !== '2px';
        });
      }, undefined, { timeout: 5_000 });
      await unfocused.dispose();
    };
    await id('lawnforge-settings-close').focus();
    await id('lawnforge-settings-logs').click();
    await focus('lawnforge-settings-logs');
    await noCloseRing();
    // Chromium follows the old native-button order. WebKit intentionally
    // follows the selected NSH tab too, rather than going back to Close.
    await page.keyboard.press('Tab');
    await id('lawnforge-log-viewer').locator('textarea:focus').waitFor();
    await page.keyboard.press('Tab');
    await focus('lawnforge-logs-refresh');
    await page.keyboard.press('Shift+Tab');
    await id('lawnforge-log-viewer').locator('textarea:focus').waitFor();
    await page.keyboard.press('Shift+Tab');
    await focus('lawnforge-settings-logs');
    await hasFocusRing('lawnforge-settings-logs');
    await id('lawnforge-settings-general').click();
    await focus('lawnforge-settings-general');
    // Repeat from the other focused tab, not only from the Close button.
    await id('lawnforge-settings-logs').click();
    await focus('lawnforge-settings-logs');
    await id('lawnforge-settings-general').click();
    await focus('lawnforge-settings-general');
    await page.keyboard.press('Tab');
    await id('lawnforge-settings-language').getByRole('combobox').and(page.locator(':focus')).waitFor();

    await id('lawnforge-settings-close').focus();
    await page.keyboard.press('Shift+Tab');
    await focus('lawnforge-settings-update');
    await page.keyboard.press('Tab');
    await focus('lawnforge-settings-close');
    assert.equal(calls, 0, 'checking for a release is user-triggered');
    await capture('settings-desktop');
    await id('lawnforge-settings-update').click();
    await update('Checking for updates');
    try {
      assert.equal(await id('lawnforge-settings-update').isDisabled(), true);
      await id('lawnforge-settings-close').focus();
      await page.keyboard.press('Shift+Tab');
      await focus('lawnforge-appearance-dark');
      await page.keyboard.press('Tab');
      await focus('lawnforge-settings-close');
      assert.equal(await id('lawnforge-appearance-system').getAttribute('aria-pressed'), 'true');
    } finally {
      completeFirstCheck();
    }
    await update('Check failed');
    await id('lawnforge-settings-update').click();
    await update("You're up to date");
    await id('lawnforge-settings-update').click();
    await update('Update to 99.1.10');
    assert.equal(calls, 3);
    await popup(id('lawnforge-settings-update'), repository + '/releases/latest');

    await id('lawnforge-settings-logs').click();
    const logs = id('lawnforge-log-viewer');
    await logs.waitFor();
    const [logBox, refreshBox] = await Promise.all([
      logs.boundingBox(), id('lawnforge-logs-refresh').boundingBox(),
    ]);
    assert.ok(logBox.height >= 250, 'logs fill the available modal height');
    near(refreshBox.y - (logBox.y + logBox.height), 21, 'log action separator spacing');
    // NSH lays out wrapped log lines as separate runs, including sometimes
    // splitting the version message just before “available”. Clipboard below
    // still verifies the underlying fully joined message.
    await logs.getByText(/Version 99\.1\.10/).first().waitFor();
    assert.match(await id('lawnforge-log-summary').innerText(), /3\s+entries/);
    await capture('logs-desktop');
    const logInput = logs.locator('textarea');
    await logInput.focus();
    await hasFocusRing('lawnforge-log-viewer');
    await page.keyboard.type('not a log entry');
    assert.doesNotMatch(await logs.innerText(), /not a log entry/);
    await id('lawnforge-logs-copy').click();
    await id('lawnforge-logs-copy').filter({ hasText: 'Copied' }).waitFor();
    if (engine === chromium) {
      const copied = await page.evaluate(() => navigator.clipboard.readText());
      assert.match(copied, /Update check failed: GitHub returned HTTP 503/);
      assert.match(copied, /Version 99\.1\.10 is available/);
    }
    await id('lawnforge-logs-clear').click();
    await logs.getByText('No logs yet', { exact: true }).waitFor();
    assert.equal(await id('lawnforge-logs-copy').isDisabled(), true);
    await logInput.focus();
    await hasFocusRing('lawnforge-log-viewer');
    await page.keyboard.press('Tab');
    await focus('lawnforge-logs-refresh');
    await page.keyboard.press('Tab');
    await focus('lawnforge-settings-close');
    await page.keyboard.press('Shift+Tab');
    await focus('lawnforge-logs-refresh');
    await page.keyboard.press('Tab');
    await focus('lawnforge-settings-close');

    await page.setViewportSize({ width: 390, height: 460 });
    const shortLogLayout = await page.waitForFunction(() => {
      const box = suffix => document.querySelector(`[data-testid="lawnforge-${suffix}"]`)?.getBoundingClientRect().toJSON();
      const panel = box('settings');
      const viewer = box('log-viewer');
      const footer = box('logs-refresh');
      return panel?.height === 428 && viewer?.width === 324 && footer?.bottom <= 424 && { panel, viewer, footer };
    });
    const { panel: shortPanel, viewer: shortViewer, footer: shortFooter } = await shortLogLayout.jsonValue();
    await shortLogLayout.dispose();
    near(shortViewer.y - shortPanel.y, 182, 'short window log viewer starts below both wrapped summary lines');
    near(shortFooter.y - shortViewer.bottom, 21, 'short window pinned log actions');
    const titleRuns = await id('lawnforge-log-title').locator('.nsh-run').allTextContents();
    assert.deepEqual(titleRuns.map(run => run.trim()), ['Application', 'logs']);
    await capture('logs-short-mobile');

    await id('lawnforge-settings-general').click();
    // Resizing an already open dialog should update its geometry without
    // leaving the page or losing the selected settings tab.
    for (const [width, height, panelWidth] of [[390, 844, 366], [1440, 960, 448]]) {
      await page.setViewportSize({ width, height });
      await settingsLayout({ width, height }, panelWidth);
      assert.equal(await id('lawnforge-settings-general').getAttribute('aria-selected'), 'true');
    }
    const languages = id('lawnforge-settings-language').getByRole('combobox');
    const chinese = page.getByRole('option', { name: '中文', exact: true });
    await languages.click();
    await chinese.waitFor();
    const languagePopup = page.getByRole('listbox');
    const languageLayout = await page.waitForFunction(() => {
      const trigger = document.querySelector('[data-testid="lawnforge-settings-language"] [role="combobox"]')?.getBoundingClientRect();
      const list = document.querySelector('[role="listbox"]')?.getBoundingClientRect();
      return trigger && list && Math.abs(list.width + 2 - trigger.width) <= 1 && Math.abs(list.x - trigger.x - 1) <= 1;
    });
    await languageLayout.dispose();
    const languageNames = (await languagePopup.getByRole('option').allTextContents())
      .map(item => item.replace('✓', '').trim());
    assert.deepEqual(languageNames,
      ['English', 'Español', 'Français', 'Русский', '中文']);
    await capture('settings-language-menu');
    await page.keyboard.press('Escape');
    await chinese.waitFor({ state: 'hidden' });
    assert.equal(await settings.isVisible(), true, 'Escape first closes the open language list');
    await languages.click();
    await chinese.click();
    await settings.getByText('设置', { exact: true }).waitFor();
    await id('lawnforge-appearance-light').click();
    await page.keyboard.press('Escape');
    await settings.waitFor({ state: 'hidden' });
    await focus('lawnforge-settings-open');
    assert.deepEqual(await page.evaluate(() => [
      localStorage.getItem('lawnforge-locale'), localStorage.getItem('lawnforge-appearance'),
    ]), ['zh-CN', 'light']);

    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload();
    await page.locator('.nsh-root.nsh-scheme-light').waitFor();
    await navigate('关于');
    await about.waitFor();
    await id('lawnforge-home').getByText('关于', { exact: true }).waitFor();
    await capture('about-mobile');
    await id('lawnforge-settings-open').click();
    await settings.getByText('设置', { exact: true }).waitFor();
    await settingsLayout({ width: 390, height: 844 }, 366);
    assert.equal(await id('lawnforge-appearance-light').getAttribute('aria-pressed'), 'true');
    await capture('settings-mobile');
    await id('lawnforge-settings-close').click();
    await focus('lawnforge-settings-open');
    assert.deepEqual(errors, []);

    // An override opposite to the system theme must also survive the
    // first render in a fresh context (where no settings dialog is mounted).
    const cold = await browser.newPage({ viewport: { width: 390, height: 844 }, colorScheme: 'light', deviceScaleFactor: 2 });
    try {
      const panics = [];
      cold.on('console', message => {
        if (message.text().includes('nsh panicked')) panics.push(message.text());
      });
      await cold.addInitScript(() => localStorage.setItem('lawnforge-appearance', 'dark'));
      await cold.goto(url);
      await cold.getByTestId('lawnforge-nav-toggle').waitFor();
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
