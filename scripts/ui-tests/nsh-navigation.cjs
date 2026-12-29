// The sidebar and app bar navigate the same workspaces.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const snapshots = process.env.NSH_SCREENSHOT_DIR;

async function breadcrumbs(page) {
  const id = key => page.getByTestId('lawnforge-' + key);
  const directory = id('breadcrumb-groups');
  const siblings = id('breadcrumb-pages');
  const key = name => page.keyboard.press(name);
  const focused = name => id(name).and(page.locator(':focus')).waitFor();
  await page.setViewportSize({ width: 1024, height: 680 });
  await page.mouse.move(1, 1);
  await page.goto(url);
  await directory.press('Enter');
  await focused('go-home');
  await key('ArrowDown');
  await key('ArrowDown');
  await focused('go-tools-data');
  await key('ArrowRight');
  await focused('go-smf');
  await key('Escape');
  await focused('go-tools-data');
  await key('Escape');
  await focused('breadcrumb-groups');

  // A global shortcut should replace the open menu and leave it closed.
  await key('Enter');
  await focused('go-home');
  const search = (await id('search-open').textContent()).includes('⌘') ? 'Meta+k' : 'Control+k';
  await key(search);
  await id('search-input').locator('input:focus').waitFor();
  await id('go-home').waitFor({ state: 'hidden' });
  await key('Escape');
  await id('search').waitFor({ state: 'hidden' });
  await focused('breadcrumb-groups');
  assert.equal(await directory.getAttribute('aria-expanded'), 'false');

  await directory.click();
  await id('go-tools-data').click();
  await id('go-rton').click();
  await page.getByTestId('rton-new-menu').click();
  await page.getByTestId('rton-new-yaml').click();
  const editor = page.getByTestId('rton-code-editor-1');
  await editor.waitFor();
  await page.keyboard.insertText('keep me');
  await editor.getByText('keep me', { exact: true }).waitFor();
  const original = await editor.elementHandle();
  await siblings.press('ArrowUp');
  await focused('go-newton');
  assert.equal(await id('go-rton').getAttribute('aria-checked'), 'true');
  assert.equal(await page.getByRole('menuitemradio').count(), 5);
  await key('Enter');
  await page.getByTestId('newton-workspace').waitFor();
  await focused('breadcrumb-pages');
  await id('breadcrumb-parent').click();
  await id('filter-data').and(page.locator('[aria-pressed=true]')).waitFor();
  await id('catalog').getByTestId('lawnforge-home-workspace-card-rton').waitFor();
  await page.waitForFunction(() => document.querySelector('[data-testid=lawnforge-catalog]')
    .getBoundingClientRect().y < innerHeight - 120);

  // Narrow desktops still support the full keyboard menu, without overlapping columns.
  await page.setViewportSize({ width: 320, height: 568 });
  // Home has no siblings at either width. Wait for the compact trigger itself.
  await directory.and(page.getByLabel('Switch page, currently Home', { exact: true })).press('Enter');
  await focused('go-home');
  assert.equal(await page.getByRole('menuitemradio').count(), 17);
  await key('End');
  await focused('go-about');
  await key('Enter');
  await id('about').waitFor();
  await directory.click();
  await id('go-rton').click();
  await editor.getByText('keep me', { exact: true }).waitFor();
  assert.ok(await original.evaluate(node => node.isConnected), 'the original editor stays mounted');
}

async function touchDirectory(browser) {
  const page = await browser.newPage({
    viewport: { width: 390, height: 844 }, locale: 'zh-CN', hasTouch: true, reducedMotion: 'reduce',
  });
  page.setDefaultTimeout(15_000);
  const id = name => page.getByTestId('lawnforge-' + name);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(url);
    await id('breadcrumb-groups').tap();
    await id('go-tools-motion').tap();
    await id('go-pam').waitFor();
    await id('breadcrumb-back').tap();
    await id('go-tools-audio').tap();
    await id('go-wem').tap();
    await page.getByTestId('wem-workspace').waitFor();
    await id('breadcrumb-groups').tap();
    await id('go-nav-developer').tap();
    await id('go-libraries').tap();
    await id('libraries').waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

async function test(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const context = await browser.newContext({
      viewport: { width: 1440, height: 960 }, colorScheme: 'dark', locale: 'en-US', reducedMotion: 'reduce',
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    const id = name => page.getByTestId(name);
    const nav = id('lawnforge-sidebar');
    const trigger = id('lawnforge-nav-toggle');
    const settings = id('lawnforge-settings');
    const gear = id('lawnforge-settings-open');
    const backdrop = id('lawnforge-nav-backdrop');
    const scroll = id('lawnforge-sidebar-scroll');
    const focus = name => page.waitForFunction(name =>
      document.activeElement?.getAttribute('data-testid') === name, name);
    const focusRing = control => control.evaluate(el => {
      const s = getComputedStyle(el);
      return s.outlineStyle === 'solid' && s.outlineWidth === '2px' && s.outlineOffset === '2px'
        ? s.outlineColor : null;
    });
    const open = async show => {
      await nav.waitFor({ state: show ? 'visible' : 'hidden' });
      await page.waitForFunction(show => document.querySelector('[data-testid="lawnforge-nav-toggle"]')
        ?.getAttribute('aria-expanded') === String(show), show);
    };
    const railWidth = width => page.waitForFunction(width => Math.round(document
      .querySelector('[data-testid="lawnforge-sidebar"]')?.getBoundingClientRect().width) === width, width);
    const contentEdges = (left, right) => page.waitForFunction(([left, right]) => {
      const rect = document.querySelector('[data-testid="lawnforge-content"]').getBoundingClientRect();
      return rect.left === left && rect.right === innerWidth - right;
    }, [left, right]);
    const rail = async width => {
      await railWidth(width);
      const box = await nav.boundingBox();
      assert.deepEqual([box.x, box.y, box.width], [12, page.viewportSize().width <= 720 ? 82 : 88, width], 'rail position and width');
    };
    const photograph = async state => {
      if (!snapshots) return;
      await mkdir(snapshots, { recursive: true });
      await page.screenshot({ path: resolve(snapshots, `nsh-${engine.name()}-navigation-${state}.png`), animations: 'disabled' });
    };
    const navHome = id('lawnforge-nav-home');
    const navAbout = id('lawnforge-nav-about');
    const navRton = id('lawnforge-nav-rton');
    const navRsb = id('lawnforge-nav-rsb');

    const chrome = async dark => {
      const settled = () => page.evaluate(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(resolve))));
      const paint = control => control.evaluate(el => {
        const cs = getComputedStyle(el);
        return { fill: cs.backgroundColor, opacity: Number(cs.opacity), width: el.getBoundingClientRect().width };
      });
      await page.mouse.move(2, 2);
      await settled();
      const list = await scroll.boundingBox();
      const rows = await nav.getByRole('button').evaluateAll(nodes => nodes.map(node => ({
        slug: node.dataset.testid.slice('lawnforge-nav-'.length),
        rect: node.getBoundingClientRect().toJSON(),
        radius: parseFloat(getComputedStyle(node).borderTopLeftRadius),
      })));
      assert.deepEqual(rows.map(row => row.slug), [
        'home', 'rsb', 'rsb-patch', 'pak', 'dzip', 'smf', 'compiled-text', 'crypt-data', 'rton',
        'newton', 'pam', 'particle', 'reanim', 'wem', 'bnk', 'libraries', 'about',
      ]);
      for (const [i, row] of rows.entries()) {
        assert.deepEqual([row.rect.x, row.rect.width, row.rect.height], [list.x, list.width, 40], row.slug);
        assert.ok(row.radius >= 20, row.slug + ' pill corners');
        if (i) assert.ok(row.rect.top >= rows[i - 1].rect.bottom, row.slug + ' follows previous tool');
      }
      for (const surface of [nav, id('lawnforge-brand-bar')]) {
        const shadow = await surface.evaluate(node => getComputedStyle(node).boxShadow);
        assert.match(shadow, /0px 0px 0px 1px/);
        assert.match(shadow, /0px 1px 2px 0px/);
        assert.match(shadow, /0px 4px 12px -4px/);
      }
      const gearBox = await gear.boundingBox();
      assert.deepEqual([gearBox.width, gearBox.height], [40, 40]);
      const menuHover = dark ? 'rgb(39, 41, 43)' : 'rgb(233, 234, 236)';
      for (const control of [navRsb, trigger, gear]) {
        const idle = await paint(control);
        await control.hover();
        await settled();
        assert.equal((await paint(control)).fill, menuHover);
        await page.mouse.down();
        try {
          await settled();
          const held = await paint(control);
          assert.equal(held.fill, menuHover);
          assert.ok(held.opacity >= 0.8 && held.opacity < 1, 'pressing dims the control');
          assert.ok(Math.abs(held.width - idle.width) < 0.15, 'stable press target');
        } finally {
          await page.mouse.move(2, 2);
          await page.mouse.up();
        }
        await settled();
        assert.deepEqual(await paint(control), idle);
      }
      await open(true);
      assert.equal(await navHome.getAttribute('aria-current'), 'page');
    };

    await page.goto(url);
    await open(true);
    await rail(256);
    await contentEdges(280, 12);
    assert.equal(await nav.getByRole('button').count(), 17);
    for (const group of ['Archives', 'Data', 'Animation', 'Audio', 'Developer']) {
      assert.equal(await nav.getByText(group, { exact: true }).count(), 1);
    }
    assert.equal(await navHome.getAttribute('aria-current'), 'page');
    assert.equal(await backdrop.isVisible(), false);
    await photograph('desktop-dark');
    await chrome(true);
    const mounted = await nav.elementHandle();

    await navAbout.click();
    await open(true);
    assert.equal(await navAbout.getAttribute('aria-current'), 'page');
    await navRton.click();
    await open(false);
    await trigger.click();
    await open(true);
    assert.equal(await navRton.getAttribute('aria-current'), 'page');
    await navHome.click();

    // A user override persists while staying in a mode, but entering the
    // compact layout closes the drawer; re-entering the dock opens it.
    await trigger.click();
    await open(false);
    await page.setViewportSize({ width: 1300, height: 960 });
    await open(false);
    await contentEdges(12, 12);
    await page.setViewportSize({ width: 1200, height: 844 });
    await open(false);
    await railWidth(280);
    await contentEdges(0, 0);
    await trigger.click();
    await open(true);
    await contentEdges(0, 0); // A compact navigation overlay does not push content.
    await trigger.click();
    await open(false);
    await page.setViewportSize({ width: 721, height: 844 });
    await contentEdges(0, 0);
    await page.setViewportSize({ width: 1201, height: 844 });
    await open(true);
    await rail(256);
    await contentEdges(280, 12);
    await page.setViewportSize({ width: 390, height: 844 });
    await open(false);
    await contentEdges(0, 0);
    await id('lawnforge-topbar').getByTestId('lawnforge-home').getByText('Home', { exact: true }).waitFor();
    await trigger.click();
    await open(true);
    await rail(280);
    assert.equal(await nav.evaluate((node, previous) => node === previous, mounted), true, 'disclosure and resize do not remount the sidebar');
    await focus('lawnforge-nav-home');
    await photograph('mobile-dark');
    await page.keyboard.press('Shift+Tab');
    await focus('lawnforge-nav-about');
    await page.keyboard.press('Tab');
    await focus('lawnforge-nav-home');
    await page.keyboard.press('Tab');
    await focus('lawnforge-nav-rsb');
    await page.keyboard.press('Escape');
    await open(false);
    await focus('lawnforge-nav-toggle');
    assert.equal(await focusRing(trigger), 'rgb(51, 204, 187)', 'Escape restores the dark theme focus ring');
    assert.equal(await focusRing(gear), null, 'unfocused header action has no ring');

    await trigger.click();
    await open(true);
    await gear.click();
    await settings.waitFor();
    await focus('lawnforge-settings-close');
    assert.ok(await nav.isVisible(), 'Settings opens over the compact navigation');
    const dark = await nav.evaluate(node => getComputedStyle(node).backgroundColor);
    await id('lawnforge-appearance-light').click();
    await page.waitForFunction(before => getComputedStyle(document.querySelector('[data-testid="lawnforge-sidebar"]')).backgroundColor !== before, dark);
    await page.keyboard.press('Escape');
    await settings.waitFor({ state: 'hidden' });
    await open(true);
    await focus('lawnforge-settings-open');
    await page.keyboard.press('Escape');
    await open(false);
    await focus('lawnforge-nav-toggle');

    await trigger.click();
    await open(true);
    await photograph('mobile-light');
    await chrome(false);
    await navAbout.scrollIntoViewIfNeeded();
    const offset = await scroll.evaluate(node => node.scrollTop);
    assert.ok(offset > 0, 'About is reachable by scrolling the sidebar');
    await backdrop.click({ position: { x: 365, y: 120 } });
    await open(false);
    await focus('lawnforge-nav-toggle');
    await trigger.click();
    await open(true);
    await page.waitForFunction(offset => document.querySelector('[data-testid="lawnforge-sidebar-scroll"]').scrollTop >= offset - 2, offset);
    await navAbout.click();
    await open(false);
    await focus('lawnforge-nav-toggle');
    await id('lawnforge-about').waitFor();
    await id('lawnforge-topbar').getByTestId('lawnforge-home').getByText('About', { exact: true }).waitFor();

    await page.setViewportSize({ width: 300, height: 620 });
    await trigger.click();
    await open(true);
    await rail(266);
    assert.equal(await navAbout.getAttribute('aria-current'), 'page');
    await trigger.click();
    await open(false);
    await focus('lawnforge-nav-toggle');
    assert.deepEqual(errors, []);
    for (let i = 0; i < 4 && !await gear.evaluate(el => el === document.activeElement); i++) {
      await page.keyboard.press('Tab');
    }
    await focus('lawnforge-settings-open');
    assert.equal(await focusRing(gear), 'rgb(0, 117, 104)', 'settings uses the deeper light theme focus ring');
    assert.equal(await focusRing(trigger), null, 'navigation ring clears on blur');
    await breadcrumbs(page);
    await touchDirectory(browser);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()} navigation: sidebar, focus, settings and keyboard and touch breadcrumbs passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await test(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
