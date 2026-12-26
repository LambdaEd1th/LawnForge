// Exercise the legacy docked/modal behavior in the packaged NSH app.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const positionKey = 'lawnforge.tool-drawer-handle-ratio.v1';
const screenshots = process.env.NSH_SCREENSHOT_DIR;

async function openTool(page, name) {
  const sidebar = page.getByTestId('lawnforge-sidebar');
  const toggle = page.getByTestId('lawnforge-nav-toggle');
  await toggle.waitFor();
  // The node stays mounted while closed. After a breakpoint crossing, wait
  // for the deferred shell layout before deciding whether it needs opening.
  await page.waitForFunction(() => Math.round(document.querySelector('[data-testid="lawnforge-sidebar"]')
    ?.getBoundingClientRect().width) === (innerWidth <= 1200 ? Math.min(280, innerWidth - 34) : 256));
  if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
  await sidebar.getByRole('button', { name, exact: true }).click();
}

async function checkAppearance(browser) {
  const engine = browser.browserType().name();
  const near = (actual, expected, name, tolerance = 0.5) =>
    assert.ok(Math.abs(actual - expected) <= tolerance, `${name}: got ${actual}, expected ${expected}`);
  for (const [locale, colorScheme, viewport, caption] of [
    ['en-US', 'light', { width: 1440, height: 960 }, 'Tools'],
    ['en-US', 'dark', { width: 1440, height: 960 }, 'Tools'],
    ['zh-CN', 'light', { width: 390, height: 844 }, '工具'],
    ['es-ES', 'light', { width: 390, height: 844 }, 'Herramientas'],
  ]) {
    const page = await browser.newPage({ locale, colorScheme, viewport });
    try {
      page.setDefaultTimeout(12_000);
      await page.addInitScript(({ locale, colorScheme }) => {
        localStorage.setItem('lawnforge-locale', locale);
        localStorage.setItem('lawnforge-appearance', colorScheme);
      }, { locale, colorScheme });
      await page.goto(url);
      await openTool(page, 'RSB Archive');
      const handle = page.getByTestId('rsb-workspace').getByTestId('tool-drawer-handle');
      const icon = handle.getByTestId('tool-drawer-handle-icon');
      const label = handle.getByTestId('tool-drawer-handle-label');
      const chevron = handle.getByTestId('tool-drawer-handle-chevron');
      await label.waitFor();
      await page.mouse.move(viewport.width - 1, 1);
      await page.evaluate(() => document.fonts.ready);

      // Measure the complete translation with the legacy vertical CSS, not
      // the rendered label (which could already have been ellipsized).
      const labelHeight = locale === 'zh-CN' ? 2 * (11 + 1.32) : await page.evaluate(text => {
        const probe = document.createElement('span');
        probe.style.cssText = 'position:fixed;visibility:hidden;white-space:nowrap;writing-mode:vertical-rl;'
          + 'font:650 11px/1 system-ui,sans-serif;letter-spacing:0.12em';
        probe.textContent = text;
        document.body.append(probe);
        const height = probe.getBoundingClientRect().height;
        probe.remove();
        return height;
      }, caption);
      const groupHeight = 15 + 7 + labelHeight + 7 + 13;
      const handleHeight = Math.max(120, groupHeight + 2 * (13 + 1));
      const firstIconTop = (handleHeight - groupHeight) / 2;

      const [outer, glyph, title, arrow] = await Promise.all(
        [handle, icon, label, chevron].map(part => part.boundingBox()),
      );
      assert.ok(outer && glyph && title && arrow, 'all handle parts are visible');
      near(outer.width, 44, 'handle width');
      near(outer.height, handleHeight, 'legacy minimum or localized handle height', handleHeight > 120 ? 1.5 : 0.5);
      near(glyph.width, 15, 'toolbar glyph width');
      near(glyph.height, 15, 'toolbar glyph height');
      near(arrow.width, 13, 'chevron width');
      near(arrow.height, 13, 'chevron height');
      near(title.width, 11, 'one vertical text line');
      // NSH snaps layout boxes to native pixels, unlike the legacy CSS rects.
      near(title.height, labelHeight, 'localized label has intrinsic height', 1.5);
      near(glyph.y - outer.y, firstIconTop, 'toolbar glyph placement', 1.5);
      near(title.y - (glyph.y + glyph.height), 7, 'spacing below the toolbar glyph');
      near(arrow.y - (title.y + title.height), 7, 'spacing above the chevron');
      near((glyph.y + arrow.y + arrow.height) / 2, outer.y + outer.height / 2, 'vertical group is centered');
      assert.equal(await label.textContent(), caption);

      const glyphPaint = await icon.evaluate(async el => {
        const image = el.matches('img') ? el : el.querySelector('img');
        return (await fetch(image.src)).text();
      });
      assert.ok(glyphPaint.includes(colorScheme === 'dark' ? 'stroke="#33ccbb"' : 'stroke="#007e72"'),
        'toolbar icon uses the original themed accent');
      assert.ok(glyphPaint.includes('stroke-width="2"'), 'toolbar icon retains the legacy stroke width');
      assert.ok(['row-resize', 'ns-resize'].includes(await handle.evaluate(el => getComputedStyle(el).cursor)),
        'handle advertises vertical dragging');

      if (locale === 'en-US') {
        await handle.hover({ position: { x: 10, y: 8 } });
        await page.waitForFunction(() => document.querySelector('[data-testid="tool-drawer-handle-icon"]')
          ?.getBoundingClientRect().height > 16);
        await page.mouse.move(viewport.width - 1, 1);
        await page.waitForFunction(() => document.querySelector('[data-testid="tool-drawer-handle-icon"]')
          ?.getBoundingClientRect().height < 15.1);
      }
      if (locale === 'zh-CN') {
        const chars = await Promise.all(['工', '具'].map(ch => label.getByText(ch, { exact: true }).boundingBox()));
        assert.ok(chars[0] && chars[1], 'CJK glyphs stay upright in separate rows');
        near(chars[1].y - chars[0].y, 12.32, 'upright glyphs retain the original tracking');
      }
      if (locale === 'es-ES') {
        await handle.focus();
        await page.keyboard.press('End');
        await page.waitForFunction(key => localStorage.getItem(key) === '1', positionKey);
        const bottom = await handle.boundingBox();
        assert.ok(bottom.y > outer.y && bottom.y + bottom.height < viewport.height,
          'End keeps even the taller translated handle fully inside the viewport');
      }
      if (screenshots) {
        await mkdir(screenshots, { recursive: true });
        await handle.screenshot({ path: join(screenshots, `nsh-${engine}-tool-handle-${locale}-${colorScheme}.png`), animations: 'disabled' });
      }
    } finally {
      await page.close();
    }
  }
  console.log(engine, 'legacy tool handle proportions, theme accents and localized vertical labels: OK');
}

async function checkPosition(browser) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US' });
  try {
    const id = name => page.getByTestId(name);
    const panel = id('tool-drawer-panel').filter({ visible: true });
    const settle = () => page.evaluate(() => new Promise(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(resolve))));
    const currentY = async handle => (await handle.boundingBox()).y;
    const stored = () => page.evaluate(key => localStorage.getItem(key), positionKey);
    const equalY = (actual, expected, label) =>
      assert.ok(Math.abs(actual - expected) <= 1, `${label}: got y=${actual}, expected ${expected}`);
    const go = async (name, workspace) => {
      await openTool(page, name);
      const handle = id(workspace).getByTestId('tool-drawer-handle');
      await handle.waitFor();
      // Route selection closes the docked navigation and moves the workspace.
      // A coordinate captured midway through that transition can miss the handle.
      await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
      await settle();
      return handle;
    };

    await page.goto(url);
    const rsb = await go('RSB Archive', 'rsb-workspace');
    equalY(await currentY(rsb), 164, 'fresh wide handle uses the legacy 76 px offset');
    const newton = await go('NEWTON Manifest', 'newton-workspace');
    equalY(await currentY(newton), 164, 'NEWTON uses the shared default');
    assert.equal(await stored(), null, 'layout alone does not write a preference');

    const box = await newton.boundingBox();
    const x = box.x + box.width / 2;
    const y = box.y + box.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    for (let dy = 10; dy <= 140; dy += 10) {
      await page.mouse.move(x, y + dy);
      await page.evaluate(() => new Promise(requestAnimationFrame));
    }
    const dragged = await currentY(newton);
    equalY(dragged, box.y + 140, 'handle follows a live drag before pointer-up');
    assert.equal(await stored(), null, 'the live drag has not been persisted');
    await page.mouse.up();
    await settle();
    assert.equal(await newton.getAttribute('aria-expanded'), 'false', 'drag does not open the panel');
    assert.equal(await panel.isVisible(), false);
    const dragRatio = Number(await stored());
    assert.ok(dragRatio > 0 && dragRatio < 1, 'pointer-up saves a normalized position');

    const pak = await go('PAK Archive', 'pak-workspace');
    equalY(await currentY(pak), dragged, 'other tools share the dragged position');
    await pak.focus();
    await page.keyboard.press('ArrowDown');
    await settle();
    equalY(await currentY(pak), dragged + 16, 'ArrowDown moves the handle by 16 px');
    await page.keyboard.press('Shift+ArrowDown');
    await settle();
    equalY(await currentY(pak), dragged + 56, 'Shift+ArrowDown moves the handle by 40 px');
    const wide = await currentY(pak);
    const keyboardRatio = await stored();
    assert.ok(Number(keyboardRatio) > dragRatio, 'keyboard movement updates storage immediately');

    await page.setViewportSize({ width: 390, height: 844 });
    await settle();
    const narrow = await currentY(pak);
    assert.ok(narrow < wide && narrow > 200, 'resizing maps the same ratio to a shorter rail');
    assert.equal(await stored(), keyboardRatio, 'resize does not rewrite the position');
    await page.reload();
    const reloaded = await go('RTON Editor', 'rton-workspace');
    equalY(await currentY(reloaded), narrow, 'reload restores the LawnForge handle position');

    const previousKey = 'ed1ths-pvz-toolkit.tool-drawer-handle-ratio.v1';
    await page.evaluate(([current, previous, ratio]) => {
      localStorage.setItem(previous, ratio);
      localStorage.removeItem(current);
    }, [positionKey, previousKey, keyboardRatio]);
    await page.reload();
    const upgraded = await go('RTON Editor', 'rton-workspace');
    equalY(await currentY(upgraded), narrow, 'the previous profile restores the same position');
    assert.equal(await stored(), null, 'restoring the old profile does not write a new position');
    await upgraded.focus();
    await page.keyboard.press('Home');
    await settle();
    assert.equal(await stored(), '0');
    await page.keyboard.press('End');
    await settle();
    assert.equal(await stored(), '1');
    assert.equal(await page.evaluate(key => localStorage.getItem(key), previousKey), keyboardRatio);
    assert.ok(await currentY(upgraded) + box.height < 844, 'End does not clip the handle at the bottom');
    console.log(browser.browserType().name(), 'shared handle default, live drag, ratio restore and keyboard stepping: OK');
  } finally {
    await page.close();
  }
}

async function checkPanelPaint(panel, expected) {
  const surface = await panel.evaluate(el => {
    const style = getComputedStyle(el);
    const header = el.querySelector('[data-testid="tool-drawer-header"]');
    const title = el.querySelector('[data-testid="tool-drawer-title"]');
    const bounds = el.getBoundingClientRect();
    const rgba = style.backgroundColor.match(/[\d.]+/g).map(Number);
    return { width: bounds.width, top: bounds.y, bottom: bounds.bottom,
      radius: parseFloat(style.borderTopLeftRadius), rgb: rgba.slice(0, 3), alpha: rgba[3] ?? 1,
      shadow: style.boxShadow, header: header.getBoundingClientRect().height,
      titleTracking: parseFloat(getComputedStyle(title.querySelector('span') || title).letterSpacing),
      blur: style.backdropFilter || style.webkitBackdropFilter,
      supportsLegacyBlur: CSS.supports('-webkit-backdrop-filter', 'blur(1px)') };
  });
  for (const key of ['width', 'top', 'bottom', 'radius']) {
    assert.ok(Math.abs(surface[key] - expected[key]) <= 1,
      `drawer ${key}: expected ${expected[key]}, got ${surface[key]}`);
  }
  assert.deepEqual(surface.rgb, [255, 255, 255]);
  assert.ok(Math.abs(surface.alpha - 0.88) < 0.005, 'legacy 88% panel fill');
  assert.match(surface.shadow, /16px 32px -10px/, 'legacy high elevation ambient layer');
  assert.equal(surface.header, 52, 'legacy toolbar header has 11px top and 10px bottom padding');
  assert.equal(surface.titleTracking, 0.96);
  assert.equal(surface.blur, surface.supportsLegacyBlur ? 'blur(20px) saturate(1.7)' : 'none');
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    // Motion timing and intermediate poses are covered by nsh-motion.cjs.
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US',
      colorScheme: 'light', reducedMotion: 'reduce' });
    page.setDefaultTimeout(12_000);
    const failures = [];
    page.on('pageerror', error => failures.push(error.message));
    const id = name => page.getByTestId(name);
    const panel = id('tool-drawer-panel');
    const close = id('tool-drawer-close');
    const focus = name => page.waitForFunction(
      name => document.activeElement?.getAttribute('data-testid') === name, name,
    );
    const go = name => openTool(page, name);
    const handle = workspace => id(workspace).getByTestId('tool-drawer-handle');

    await page.goto(url);
    await go('PAK Archive');
    const pak = handle('pak-workspace');
    const picker = id('archive-open');
    const before = await picker.boundingBox();
    await pak.click();
    await panel.waitFor();
    assert.equal(await pak.getAttribute('aria-expanded'), 'true');
    await checkPanelPaint(panel, { width: 320, top: 88, bottom: 936, radius: 28 });
    const dock = await panel.boundingBox();
    const moved = await picker.boundingBox();
    assert.ok(dock.x + dock.width <= moved.x && moved.x > before.x + 120, 'the workspace makes room for the dock');
    assert.equal(await picker.evaluate(button => {
      const box = button.getBoundingClientRect();
      return button.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
    }), true, 'area beside the dock is not an invisible backdrop');
    await close.focus();
    await page.keyboard.press('Escape');
    await panel.waitFor({ state: 'hidden' });
    await focus('tool-drawer-handle');
    assert.equal(await pak.getAttribute('aria-expanded'), 'false');
    assert.ok(Math.abs((await picker.boundingBox()).x - before.x) <= 1, 'restore the undocked workspace');

    await page.setViewportSize({ width: 390, height: 844 });
    await pak.click();
    await panel.waitFor();
    await focus('tool-drawer-close');
    assert.equal(await pak.isVisible(), false, 'a modal drawer hides its drag handle');
    assert.equal(await panel.evaluate(el => !!el.closest('[aria-modal="true"]')), true);
    await checkPanelPaint(panel, { width: 366, top: 130, bottom: 827, radius: 16 });
    const backdrop = await id('tool-drawer-backdrop').boundingBox();
    assert.equal(backdrop.y + backdrop.height, 837, 'narrow scrim ends seven pixels above the window edge');
    for (const key of ['Shift+Tab', ...Array(6).fill('Tab'), ...Array(6).fill('Shift+Tab')]) {
      await page.keyboard.press(key);
      assert.equal(await panel.evaluate(el => el.contains(document.activeElement)), true, key + ' stays in the drawer');
    }
    await page.keyboard.press('Escape');
    await panel.waitFor({ state: 'hidden' });
    await focus('tool-drawer-handle');
    await pak.click();
    await id('tool-drawer-backdrop').click({ position: { x: 5, y: 20 } });
    await panel.waitFor({ state: 'hidden' });
    await focus('tool-drawer-handle');

    for (const [width, docked, panelTop] of [[721, false, 136], [1023, false, 136], [1024, true, 88]]) {
      await page.setViewportSize({ width, height: 960 });
      await page.waitForFunction(expected => document.querySelector('[data-testid="lawnforge-content"]')
        ?.getBoundingClientRect().width === expected, width);
      await pak.click();
      await panel.waitFor();
      await checkPanelPaint(panel, { width: 320, top: panelTop, bottom: 936, radius: 28 });
      assert.equal(await id('tool-drawer-backdrop').isVisible(), !docked, `dock breakpoint at ${width}px`);
      await close.click();
      await panel.waitFor({ state: 'hidden' });
    }

    // RTON keeps the editor and history mounted even off-route. Its portal
    // must not reappear on another workspace when the window narrows.
    await page.setViewportSize({ width: 1440, height: 960 });
    await go('RTON Editor');
    const rton = handle('rton-workspace');
    await rton.click();
    await panel.waitFor();
    await go('PAK Archive');
    await pak.waitFor();
    await page.setViewportSize({ width: 390, height: 844 });
    await panel.waitFor({ state: 'hidden' });
    await go('RTON Editor');
    await panel.waitFor();
    await focus('tool-drawer-close');
    await close.click();
    await panel.waitFor({ state: 'hidden' });
    await focus('tool-drawer-handle');
    assert.deepEqual(failures, []);
    console.log(engine.name(), 'desktop tool dock, compact modal, keyboard/backdrop focus and retained RTON route: OK');
    await checkPosition(browser);
    await checkAppearance(browser);
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
