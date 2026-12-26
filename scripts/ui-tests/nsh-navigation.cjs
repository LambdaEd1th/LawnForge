// The same sidebar must survive disclosure, breakpoint changes and Settings.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const snapshots = process.env.NSH_SCREENSHOT_DIR;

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
    const nav = id('toolkit-sidebar');
    const trigger = id('toolkit-nav-toggle');
    const settings = id('toolkit-settings');
    const gear = id('toolkit-settings-open');
    const backdrop = id('toolkit-nav-backdrop');
    const scroll = id('toolkit-sidebar-scroll');
    const focus = name => page.waitForFunction(name =>
      document.activeElement?.getAttribute('data-testid') === name, name);
    const focusRing = control => control.evaluate(el => {
      const s = getComputedStyle(el);
      return s.outlineStyle === 'solid' && s.outlineWidth === '2px'
        && s.outlineColor === 'rgb(51, 204, 187)' && s.outlineOffset === '2px';
    });
    const open = async show => {
      await nav.waitFor({ state: show ? 'visible' : 'hidden' });
      await page.waitForFunction(show => document.querySelector('[data-testid="toolkit-nav-toggle"]')
        ?.getAttribute('aria-expanded') === String(show), show);
    };
    const railWidth = width => page.waitForFunction(width => Math.round(document
      .querySelector('[data-testid="toolkit-sidebar"]')?.getBoundingClientRect().width) === width, width);
    const contentEdges = (left, right) => page.waitForFunction(([left, right]) => {
      const rect = document.querySelector('[data-testid="toolkit-content"]').getBoundingClientRect();
      return rect.left === left && rect.right === innerWidth - right;
    }, [left, right]);
    const rail = async width => {
      await railWidth(width);
      const box = await nav.boundingBox();
      assert.deepEqual([box.x, box.y, box.width], [12, 88, width], 'legacy rail position and width');
    };
    const photograph = async state => {
      if (!snapshots) return;
      await mkdir(snapshots, { recursive: true });
      await page.screenshot({ path: resolve(snapshots, `nsh-${engine.name()}-navigation-${state}.png`), animations: 'disabled' });
    };
    const navHome = id('toolkit-nav-home');
    const navAbout = id('toolkit-nav-about');
    const navRton = id('toolkit-nav-rton');
    const navRsb = id('toolkit-nav-rsb');

    const chrome = async dark => {
      const settled = () => page.evaluate(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(resolve))));
      const paint = control => control.evaluate(el => {
        const cs = getComputedStyle(el);
        return { fill: cs.backgroundColor, opacity: Number(cs.opacity), width: el.getBoundingClientRect().width };
      });
      await page.mouse.move(2, 2);
      await settled();
      // A few extra pixels per section add up to a clipped final entry.
      const list = await scroll.boundingBox();
      const offset = await scroll.evaluate(node => node.scrollTop);
      for (const [control, top] of [[navHome, 23], [navRsb, 108], [id('toolkit-nav-libraries'), 791], [navAbout, 837]]) {
        const rect = await control.boundingBox();
        assert.deepEqual([rect.x, rect.y + offset, rect.width, rect.height],
          [list.x, list.y + top, list.width, 42], (await control.getAttribute('aria-label')) + ' placement');
      }
      for (const surface of [nav, id('toolkit-topbar')]) {
        const shadow = await surface.evaluate(node => getComputedStyle(node).boxShadow);
        assert.match(shadow, /0px 0px 0px 1px/);
        assert.match(shadow, /0px 1px 2px 0px/);
        assert.match(shadow, /0px 4px 12px -4px/);
      }
      const gearBox = await gear.boundingBox();
      assert.deepEqual([gearBox.width, gearBox.height], [42, 36]);
      const accent = dark ? 'rgb(32, 66, 64)' : 'rgb(226, 248, 245)';
      const menuHover = dark ? 'rgb(39, 41, 43)' : 'rgb(233, 234, 236)';
      const menuPress = dark ? 'rgb(48, 50, 53)' : 'rgb(226, 228, 230)';
      for (const [control, hover, down] of [[navRsb, 'rgba(114, 145, 140, 0.08)'], [trigger, menuHover, menuPress], [gear, accent]]) {
        const idle = await paint(control);
        await control.hover();
        await settled();
        assert.equal((await paint(control)).fill, hover);
        await page.mouse.down();
        try {
          await settled();
          const held = await paint(control);
          assert.equal(held.fill, down ?? hover);
          assert.equal(held.opacity, 1, 'pressing does not dim the control');
          assert.ok(Math.abs(held.width - idle.width * (control === navRsb ? 0.985 : 1)) < 0.15, 'legacy press scale');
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
    assert.equal(await nav.getByText('WORKSPACES', { exact: true }).count(), 1);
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
    await id('toolkit-topbar').getByTestId('toolkit-home').getByText('Home', { exact: true }).waitFor();
    await trigger.click();
    await open(true);
    await rail(280);
    assert.equal(await nav.evaluate((node, previous) => node === previous, mounted), true, 'disclosure and resize do not remount the sidebar');
    await focus('toolkit-nav-home');
    await photograph('mobile-dark');
    await page.keyboard.press('Shift+Tab');
    await focus('toolkit-nav-about');
    await page.keyboard.press('Tab');
    await focus('toolkit-nav-home');
    await page.keyboard.press('Tab');
    await focus('toolkit-nav-rsb');
    await page.keyboard.press('Escape');
    await open(false);
    await focus('toolkit-nav-toggle');
    assert.ok(await focusRing(trigger), 'Escape restores the visible navigation focus ring');
    assert.equal(await focusRing(gear), false, 'unfocused header action has no ring');

    await trigger.click();
    await open(true);
    await gear.click();
    await settings.waitFor();
    await focus('toolkit-settings-close');
    assert.ok(await nav.isVisible(), 'Settings opens over the compact navigation');
    const dark = await nav.evaluate(node => getComputedStyle(node).backgroundColor);
    await id('toolkit-appearance-light').click();
    await page.waitForFunction(before => getComputedStyle(document.querySelector('[data-testid="toolkit-sidebar"]')).backgroundColor !== before, dark);
    await page.keyboard.press('Escape');
    await settings.waitFor({ state: 'hidden' });
    await open(true);
    await focus('toolkit-settings-open');
    await page.keyboard.press('Escape');
    await open(false);
    await focus('toolkit-nav-toggle');

    await trigger.click();
    await open(true);
    await photograph('mobile-light');
    await chrome(false);
    await navAbout.scrollIntoViewIfNeeded();
    const offset = await scroll.evaluate(node => node.scrollTop);
    assert.ok(offset > 0, 'About is reachable by scrolling the sidebar');
    await backdrop.click({ position: { x: 365, y: 120 } });
    await open(false);
    await focus('toolkit-nav-toggle');
    await trigger.click();
    await open(true);
    await page.waitForFunction(offset => document.querySelector('[data-testid="toolkit-sidebar-scroll"]').scrollTop >= offset - 2, offset);
    await navAbout.click();
    await open(false);
    await focus('toolkit-nav-toggle');
    await id('toolkit-about').waitFor();
    await id('toolkit-topbar').getByTestId('toolkit-home').getByText('About', { exact: true }).waitFor();

    await page.setViewportSize({ width: 300, height: 620 });
    await trigger.click();
    await open(true);
    await rail(266);
    assert.equal(await navAbout.getAttribute('aria-current'), 'page');
    await trigger.click();
    await open(false);
    await focus('toolkit-nav-toggle');
    assert.deepEqual(errors, []);
    for (let i = 0; i < 4 && !await gear.evaluate(el => el === document.activeElement); i++) {
      await page.keyboard.press('Tab');
    }
    await focus('toolkit-settings-open');
    assert.ok(await focusRing(gear), 'keyboard focus also outlines the settings action');
    assert.equal(await focusRing(trigger), false, 'navigation ring clears on blur');
    console.log(`${engine.name()} navigation: docked/compact geometry, persistent scroll, focus, Settings and routes passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await test(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
