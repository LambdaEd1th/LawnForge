// Use the bundled 165-frame Sunflower PAM for both versions. Set
// LEGACY_UI_TEST_URL to check the same interactions on the Dioxus reference.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const url = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const frames = 165;
const accent = 'rgb(51, 204, 187)';
const none = 'rgba(0, 0, 0, 0)';
const near = (a, b, message) => assert.ok(Math.abs(a - b) <= 0.5, `${message}: expected ${b}, got ${a}`);

function paint(node) {
  const css = getComputedStyle(node);
  const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
  // NSH can paint inset shadows below the contents of a bordered view.
  // Older runtimes and the Dioxus reference paint them on the view itself.
  const inset = node.querySelector(':scope > .nsh-inset');
  const { x, y, width, height } = node.getBoundingClientRect();
  return { x, y, width, height, background: css.backgroundColor, shadow: css.boxShadow,
    insetShadow: inset ? getComputedStyle(inset).boxShadow : css.boxShadow,
    filter: css.backdropFilter || css.webkitBackdropFilter,
    radius: [css.borderTopLeftRadius, css.borderTopRightRadius, css.borderBottomRightRadius, css.borderBottomLeftRadius],
    stroke: border.borderTopColor, widths: [border.borderTopWidth, border.borderRightWidth, border.borderBottomWidth, border.borderLeftWidth],
  };
}

function numberPaint(node) {
  const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
  let glyph;
  while ((glyph = walker.nextNode()) && !glyph.data.match(/\d/)) {}
  const css = getComputedStyle(glyph?.parentElement || node);
  return { color: css.color, font: css.fontSize, weight: css.fontWeight, variant: css.fontVariantNumeric };
}

async function mount(page, address, legacy, fixture) {
  const nav = legacy ? page.locator('.tk-appbar button').first() : page.getByTestId('lawnforge-nav-toggle');
  const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : page.getByTestId('lawnforge-sidebar');
  const button = sidebar.getByRole('button', { name: 'PAM Editor', exact: true });
  await page.goto(address);
  await nav.waitFor();
  if (!await button.isVisible()) await nav.click();
  await button.click();
  // NSH closes the sidebar on tool selection. Toggling mid-transition reopens it.
  if (legacy && await sidebar.isVisible()) await nav.click();
  await sidebar.waitFor({ state: 'hidden' });
  await openLoadedFixture(page, legacy, 'pam', fixture);
  const host = legacy ? page.locator('.tk-tool-slot--active') : page.getByTestId('pam-workspace');
  const rail = legacy ? host.locator('.pam-editor-frame-rail') : host.getByTestId('pam-timeline');
  const frame = n => legacy ? rail.locator('.pam-editor-frame').nth(n - 1) : rail.getByTestId(`pam-timeline-frame-${n}`);
  const part = (n, old, modern) => legacy ? frame(n).locator(old) : frame(n).getByTestId(modern);
  const heading = legacy ? host.locator('.pam-timeline-heading') : host.getByTestId('pam-timeline-heading');
  return { host, rail, frame, heading, cell: n => part(n, '.pam-frame-cell', 'pam-frame-cell'),
    number: n => part(n, '.pam-frame-number', 'pam-frame-number-area'),
    ink: n => part(n, '.pam-frame-number', 'pam-frame-number-ink'),
    key: n => part(n, '.pam-keyframe-dot', `pam-frame-keyframe-${n}`),
    event: n => part(n, '.pam-frame-event', `pam-frame-event-${n}`),
  };
}

async function playbackMenu(page, host, legacy, width, dark, settle) {
  const get = (css, id) => legacy ? host.locator(css) : page.getByTestId('pam-' + id);
  const trigger = get('.pam-playback-settings > summary', 'playback-settings');
  const panel = get('.pam-playback-settings .pam-playback-options', 'playback-options');
  const range = await get('.pam-range-control input:first-child', 'frame-range-begin').evaluate(paint);
  assert.deepEqual([range.width, range.height, range.radius[0]], [54, 40, '12px']);
  assert.equal(range.stroke, legacy ? 'rgb(138, 142, 148)' : dark ? 'rgb(48, 50, 53)' : 'rgb(221, 223, 226)');
  await trigger.click();
  await panel.waitFor();
  await page.mouse.move(2, 2);
  await settle();
  const [anchor, box, fps, speed, loop, reverse] = await Promise.all([
    trigger, panel, get('.pam-speed-group input', 'playback-fps'),
    get('.pam-speed-group .pam-select', 'speed-select'),
    get('.pam-toggle-group .pam-switch:first-child', 'loop-toggle'),
    get('.pam-toggle-group .pam-switch:nth-child(2)', 'reverse-toggle'),
  ].map(loc => loc.evaluate(paint)));
  assert.equal(anchor.background, dark ? 'rgb(32, 66, 64)' : legacy ? 'rgb(226, 248, 245)' : 'rgb(224, 247, 245)');
  assert.equal(box.background, dark ? 'rgb(31, 32, 35)' : 'rgb(255, 255, 255)');
  assert.deepEqual([box.width, box.height, box.radius[0]], legacy ? [254, 258, '12px'] : [276, 274, '21px']);
  assert.match(box.shadow, legacy ? /0px 8px 30px/ : /0px 4px 12px -4px/);
  if (!legacy) {
    for (const surface of [box, speed, loop, reverse]) assert.equal(surface.filter, 'none');
    assert.equal(speed.background, dark ? 'rgb(31, 32, 35)' : 'rgb(239, 240, 241)');
  }
  near(box.x + box.width, anchor.x + anchor.width, 'playback panel right edge');
  near(anchor.y - box.y - box.height, 12, 'playback panel trigger clearance');
  assert.deepEqual([fps.width, fps.height, fps.radius[0]], [58, 40, '12px']);
  assert.equal(fps.stroke, range.stroke, 'FPS and frame range use the same number input border');
  near(fps.y - box.y, 13, 'playback panel top inset');
  assert.deepEqual([speed.height, speed.radius[0]], [32, '11px']);
  near(loop.y - fps.y - fps.height, 12, 'speed and toggle group gap');
  near(reverse.y - loop.y - loop.height, legacy ? 10 : 4, 'switch gap');
  near(loop.height, legacy ? 28 : 36, 'switch height');
  near(loop.x + loop.width, box.x + box.width - 13, 'switch end inset');
  if (!legacy || width <= 720) near(loop.width, legacy ? 228 : 250, 'compact switches fill the panel');
}

async function check(engine, browser, address, legacy, fixture, width, height, theme) {
  const name = `${engine}-${legacy ? 'Dioxus' : 'NSH'}-pam-timeline-${width}-${theme}`;
  const page = await browser.newPage({ viewport: { width, height }, locale: 'en-US', colorScheme: theme, reducedMotion: 'reduce' });
  page.setDefaultTimeout(15000);
  try {
    await page.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('pam-editor-settings-v2', JSON.stringify({ theme, locale: 'EnUs', autoplay: false }));
    }, theme);
    const ui = await mount(page, address, legacy, fixture);
    const dark = theme === 'dark';
    const base = dark ? 'rgb(31, 32, 35)' : 'rgb(239, 240, 241)';
    const muted = dark ? 'rgb(165, 168, 173)' : 'rgb(90, 94, 100)';
    const activeDiamond = dark ? 'rgb(108, 248, 230)' : legacy ? 'rgb(0, 126, 114)' : 'rgb(0, 117, 104)';
    const soft = dark ? 'rgb(32, 66, 64)' : legacy ? 'rgb(226, 248, 245)' : 'rgb(224, 247, 245)';
    const warning = dark ? 'rgb(217, 164, 65)' : 'rgb(165, 105, 0)';
    const settle = () => page.evaluate(async () => {
      await document.fonts.ready;
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    });
    const capture = stage => screenshots && page.screenshot({ path: resolve(screenshots, `${name}-${stage}.png`) });
    const active = n => ui.frame(n).and(page.locator('[aria-pressed="true"]')).waitFor();
    const ink = (n, color, weight = '400') => ui.ink(n).evaluate(numberPaint).then(result =>
      assert.deepEqual(result, { color, font: legacy ? '9px' : '12px', weight, variant: 'tabular-nums' }));
    async function selected(n) {
      await active(n);
      await settle();
      const [header, cell, key] = await Promise.all([ui.number(n), ui.cell(n), ui.key(n)].map(locator => locator.evaluate(paint)));
      assert.deepEqual(header.radius, legacy ? ['4px', '4px', '0px', '0px'] : ['10px', '10px', '0px', '0px']);
      assert.equal(header.background, accent);
      assert.equal(cell.background, soft);
      assert.equal(cell.stroke, accent);
      const stroke = cell.insetShadow;
      assert.ok(stroke.includes(accent) && stroke.includes('2px 0px 0px 0px') && stroke.includes('inset'),
        `selected cell uses the left inset stroke, got ${stroke}`);
      assert.equal(key.background, activeDiamond);
      await ink(n, legacy ? 'rgb(255, 255, 255)' : 'rgb(16, 33, 31)', '700');
    }
    async function marker(n) {
      const [box, event] = await Promise.all([ui.cell(n), ui.event(n)].map(locator => locator.evaluate(paint)));
      assert.equal(event.background, warning);
      assert.deepEqual([event.width, event.height], legacy ? [3, 3] : [5, 5]);
      near(event.x - box.x, legacy ? 17 : 23, 'event marker horizontal inset');
      near(event.y - box.y, 4, 'event marker vertical inset');
    }

    await active(1);
    await page.mouse.move(2, 2);
    await selected(1);
    await marker(1);
    const insert = ui.heading.getByRole('button', { name: 'Insert hold frame', exact: true });
    const remove = ui.heading.getByRole('button', { name: 'Delete frame', exact: true });
    const [heading, plus, trash] = await Promise.all([ui.heading, insert, remove].map(l => l.evaluate(paint)));
    assert.equal(heading.height, legacy ? 37 : 48);
    assert.equal(await ui.heading.getByText('Keyframe', { exact: true }).isVisible(), width > 480);
    if (legacy) near(trash.x - plus.x - plus.width, width > 480 ? 4 : 1, 'timeline command gap');
    else {
      const copy = await ui.heading.getByTestId('pam-duplicate-frame').evaluate(paint);
      const gap = width > 520 ? 6 : 4;
      near(copy.x - plus.x - plus.width, gap, 'insert then duplicate');
      near(trash.x - copy.x - copy.width, gap + 8, 'delete has extra clearance from duplicate');
      assert.deepEqual([copy.width, copy.height], [34, 34]);
    }
    near(heading.x + heading.width - trash.x - trash.width, legacy ? 10 : 12, 'timeline command end inset');
    for (const item of [plus, trash]) {
      assert.deepEqual([item.width, item.height, item.radius[0]], legacy ? [26, 26, '8px'] : [34, 34, '9999px']);
      assert.equal(item.background, base);
      if (legacy) assert.notEqual(item.shadow, 'none');
      else assert.equal(item.shadow, 'none');
      near(item.y - heading.y, legacy ? 5 : 7, 'timeline command top inset');
    }
    const glyph = await remove.evaluate(async node => {
      const icon = node.querySelector('svg, img');
      const xml = icon instanceof HTMLImageElement ? await (await fetch(icon.src)).text() : icon.outerHTML;
      return { width: icon.getBoundingClientRect().width, xml };
    });
    assert.equal(glyph.width, legacy ? 14 : 17);
    assert.match(glyph.xml, /M3 6h18/, 'delete uses the bin lid, not a minus sign');
    await insert.hover();
    await settle();
    const hover = await insert.evaluate(paint);
    near(hover.y, plus.y - (legacy ? 1 : 0), 'timeline command hover position');
    assert.equal(hover.background, dark ? 'rgb(39, 41, 43)' : 'rgb(233, 234, 236)');
    await page.mouse.move(2, 2);
    await settle();
    const [rail, first, second, firstCell, secondCell, number, key] = await Promise.all([
      ui.rail, ui.frame(1), ui.frame(2), ui.cell(1), ui.cell(2), ui.number(1), ui.key(5),
    ].map(locator => locator.evaluate(paint)));
    assert.deepEqual([first.width, first.height], legacy ? [24, 45] : [32, 52]);
    assert.deepEqual([number.width, number.height, firstCell.width, firstCell.height], legacy ? [24, 23, 24, 22] : [32, 24, 32, 28]);
    near(first.x - rail.x, legacy ? 8 : 12, 'track starts after the gutter');
    near(second.x - first.x, legacy ? 24 : 32, 'button pitch');
    assert.deepEqual(firstCell.radius, legacy ? ['4px', '0px', '0px', '4px'] : ['9px', '0px', '0px', '9px']);
    assert.deepEqual(firstCell.widths, ['1px', '1px', '1px', '1px']);
    assert.deepEqual(secondCell.widths, ['1px', '1px', '1px', '0px']);
    assert.equal(secondCell.background, base);
    assert.equal(key.background, muted);
    near(key.width, Math.sqrt(legacy ? 50 : 98), 'keyframe square is rotated 45 degrees');
    near(key.height, Math.sqrt(legacy ? 50 : 98), 'rotated keyframe height');
    await ink(2, none);
    await ink(5, legacy ? 'rgb(138, 142, 148)' : dark ? 'rgb(147, 151, 158)' : 'rgb(100, 105, 112)');
    assert.equal(await ui.event(2).count(), 0, 'an unmarked keyframe does not get an event dot');
    await capture('start');

    // The frame body reacts to the whole button, including its number strip.
    for (const y of [10, 31]) {
      await page.mouse.move(second.x + second.width / 2, second.y + y);
      await settle();
      assert.equal((await ui.cell(2).evaluate(paint)).background, soft);
      assert.equal(await ui.frame(2).getAttribute('aria-pressed'), 'false');
    }
    await page.mouse.move(2, 2);
    await settle();
    assert.equal((await ui.cell(2).evaluate(paint)).background, base);
    await ui.frame(2).click();
    await selected(2);
    assert.equal(await ui.frame(1).getAttribute('aria-pressed'), 'false');
    assert.equal((await ui.cell(1).evaluate(paint)).insetShadow, 'none', 'the old frame loses its selection stroke');
    await capture('selected');

    const railNode = await ui.rail.elementHandle();
    try {
      await page.mouse.move(rail.x + 50, rail.y + 33);
      await page.mouse.wheel(12000, 0);
      // WebKit can still have a 1px scroll step pending on the penultimate frame.
      await page.waitForFunction(node => Math.abs(node.scrollWidth - node.clientWidth - node.scrollLeft) <= 0.5, railNode);
      assert.equal(await railNode.evaluate(node => node.scrollWidth), legacy ? frames * 24 + 16 : frames * 32 + 24);
      const last = await ui.cell(frames).evaluate(paint);
      assert.deepEqual(last.radius, legacy ? ['0px', '4px', '4px', '0px'] : ['0px', '9px', '9px', '0px']);
      near(rail.x + rail.width - last.x - last.width, legacy ? 8 : 12, 'track ends at its gutter');
      await ui.frame(frames).click();
      await selected(frames);
      await marker(frames);
      await capture('end');
      if (!legacy) {
        assert.ok(await ui.rail.evaluate((element, original) => element === original, railNode), 'scrolling reuses the native rail');
        assert.ok(await ui.rail.locator('[data-testid^="pam-timeline-frame-"]').count() < frames, 'the rail still virtualizes offscreen frames');
      }
    } finally {
      await railNode.dispose();
    }
    await playbackMenu(page, ui.host, legacy, width, dark, settle);
    await capture('playback');
    console.log(`${name}: 165-frame paint, key/event marks, whole-button hover, selection and both scroll ends passed`);
  } catch (error) {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${name}-failure.png`) }).catch(() => {});
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await page.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const fixture = (await loadedFixtures(__dirname)).get('pam');
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && engine.name() !== process.env.NSH_TEST_BROWSER) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const [address, legacy] of [[legacyUrl, true], [url, false]]) {
        if (!address) continue;
        for (const [width, height] of [[1440, 960], [390, 844]]) {
          for (const theme of ['dark', 'light']) await check(engine.name(), browser, address, legacy, fixture, width, height, theme);
        }
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
