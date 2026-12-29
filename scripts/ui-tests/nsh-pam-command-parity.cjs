// Compare the command states of the same loaded sunflower document, not
// just the static toolbar. LEGACY_UI_TEST_URL optionally runs the Dioxus side.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);

async function paint(control) {
  return control.evaluate(async el => {
    // The reference still schedules its reduced-duration CSS transition;
    // sample after style resolution rather than in the pointer event's frame.
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const css = getComputedStyle(el);
    // Dioxus returns color(srgb ...) for mixed colors; NSH emits RGB.
    const ctx = document.createElement('canvas').getContext('2d');
    const rgba = value => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = value;
      ctx.fillRect(0, 0, 1, 1);
      return Array.from(ctx.getImageData(0, 0, 1, 1).data);
    };
    const border = el.querySelector(':scope > .nsh-border') || el;
    const rect = el.getBoundingClientRect();
    return { fill: rgba(css.backgroundColor), rim: rgba(getComputedStyle(border).borderTopColor),
      stroke: getComputedStyle(border).borderTopWidth,
      opacity: Number(css.opacity), shadow: css.boxShadow, radius: parseFloat(css.borderTopLeftRadius), endRadius: parseFloat(css.borderTopRightRadius),
      width: rect.width, height: rect.height, y: rect.top, cursor: css.cursor,
      outline: [css.outlineWidth, css.outlineStyle, css.outlineOffset, ...rgba(css.outlineColor)],
    };
  });
}

function color(actual, expected, label) {
  assert.ok(actual.every((value, index) => Math.abs(value - expected[index]) <= 2),
    `${label}: ${actual} should be ${expected}`);
}

async function exercise(browser, url, legacy, theme, width, fixture) {
  const page = await browser.newPage({ viewport: { width, height: 900 }, locale: 'en-US',
    colorScheme: theme, reducedMotion: 'reduce' });
  try {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(scheme => {
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', scheme);
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
    }, theme);
    await page.goto(url);
    if (legacy) {
      const ready = async () => {
        await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
        await page.waitForFunction(() => document.querySelector('.tk-appbar')?.getBoundingClientRect().x === 12,
          undefined, { timeout: 3500 });
      };
      try { await ready(); } catch (err) { if (err.name !== 'TimeoutError') throw err; await page.reload(); await ready(); }
    }
    const id = key => page.getByTestId(key);
    const nav = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    if (!await nav.isVisible()) await (legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle')).click();
    await (legacy ? nav.locator('[data-tool="pam"]') : id('lawnforge-nav-pam')).click();
    await openLoadedFixture(page, legacy, 'pam', fixture);
    const toolbar = legacy ? page.locator('.tk-tool-slot--active .pam-editor-command-group').filter({ has: page.locator('.pam-editor-save') })
      : id('pam-editor-toolbar');
    const find = (key, css) => legacy ? toolbar.locator(css) : id('pam-' + key);
    const save = find('save', '.pam-editor-save'), undo = find('undo', 'button[aria-label="Undo"]');
    const exports = find('sprites-export', '.pam-editor-export-sprites'), dark = theme === 'dark';
    assert.ok(await undo.isDisabled(), 'a freshly loaded document has no undo step');
    const disabled = await paint(undo);
    assert.equal(disabled.opacity, 0.42);
    assert.equal(disabled.cursor, 'not-allowed');
    const box = await undo.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    const disabledHover = await paint(undo);
    color(disabledHover.fill, dark ? [39,41,43,255] : [233,234,236,255], 'disabled hover fill');
    const lift = legacy ? 1 : 0;
    assert.ok(Math.abs(disabledHover.y - disabled.y + lift) <= 0.25, 'disabled command hover position');
    assert.equal(disabledHover.opacity, 0.42);
    await page.mouse.down();
    try {
      assert.equal((await paint(undo)).opacity, 0.42);
    } finally {
      await page.mouse.up();
    }
    assert.ok(await undo.isDisabled());
    assert.ok(await find('redo', 'button[aria-label="Redo"]').isDisabled(), 'disabled Undo creates no history');
    for (const [control, primary] of [[save, true], [exports, false]]) {
      await page.mouse.move(10, 50);
      const normal = await paint(control);
      assert.equal(normal.opacity, 1);
      assert.equal(normal.height, legacy ? 30 : 32);
      if (legacy) {
        assert.equal(normal.radius, 8);
      } else if (primary) {
        assert.deepEqual([normal.radius, normal.endRadius], [8, 16], 'Save completes the file action group');
      } else {
        const adjacent = await paint(id('pam-render-menu'));
        assert.deepEqual([normal.radius, normal.endRadius], [normal.height / 2, 8], 'ZIP begins the connected group');
        assert.deepEqual([adjacent.radius, adjacent.endRadius], [8, 8], 'render menu connects ZIP and Save');
      }
      assert.ok(primary || width > 480 || normal.width === (legacy ? 30 : 40), 'narrow export becomes an icon button');
      const surface = primary ? [51,204,187,255] : dark ? [32,66,64,255] : [224,247,245,255];
      const ink = primary ? [16,33,31,255] : dark ? [153,230,221,255] : [0,93,84,255];
      const tint = percent => surface.map((ch, i) => Math.round(ch + (ink[i] - ch) * percent / 100));
      const old = primary ? [80,211,197,255] : dark ? [31,32,35,255] : [239,240,241,255];
      color(normal.fill, legacy ? old : surface, 'resting fill');
      if (legacy) {
        color(normal.rim, primary ? [82,212,197,255] : dark ? [100,102,105,80] : [221,223,226,236], 'resting rim');
        assert.ok(normal.shadow.includes(primary ? '8px 24px' : '1px 2px'), 'visible resting shadow: ' + normal.shadow);
      } else {
        assert.equal(normal.stroke, '0px');
        assert.equal(normal.shadow, 'none');
      }
      await control.hover();
      const hovered = await paint(control);
      const oldHover = primary ? [51,204,187,255] : dark ? [39,41,43,255] : [233,234,236,255];
      color(hovered.fill, legacy ? oldHover : tint(9), 'hover fill');
      assert.equal(hovered.opacity, 1);
      assert.ok(Math.abs(hovered.y - (normal.y - lift)) <= 0.25, 'command hover position');
      if (legacy) assert.ok(hovered.shadow.includes(primary ? '12px 30px' : '8px 24px'), 'hover elevation: ' + hovered.shadow);
      else assert.equal(hovered.shadow, 'none');
      await page.mouse.down();
      const down = await paint(control);
      assert.equal(down.opacity, legacy ? 1 : 0.84);
      color(down.fill, legacy ? oldHover : tint(15), 'active fill');
      if (!legacy && !primary) assert.deepEqual([down.radius, down.endRadius], [10, 4], 'pressed ZIP corners');
      // Release outside: exercising the visual state must not trigger a download.
      await page.mouse.move(10, 50); await page.mouse.up();
      await page.keyboard.press('Tab'); await control.focus();
      // The inset focus ring needs to contrast with the button's own fill.
      const focus = legacy ? [51,204,187,255] : ink;
      assert.deepEqual((await paint(control)).outline, ['2px','solid',legacy ? '2px' : '-2px', ...focus]);
    }
    assert.deepEqual(errors, []);
    console.log(`${browser.browserType().name()} ${legacy ? 'legacy' : 'nsh'} ${theme} ${width}: PAM save/export press, hover, focus and undo disabled passed`);
  } finally { await page.close(); }
}

(async () => {
  const fixture = (await loadedFixtures(process.env.NSH_FIXTURE_ROOT || 'target')).get('pam');
  for (const engine of [chromium, webkit].filter(e => !process.env.NSH_TEST_BROWSER || e.name() === process.env.NSH_TEST_BROWSER)) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const [url, legacy] of [[legacyUrl, true], [nshUrl, false]]) {
        if (url) for (const theme of ['light', 'dark']) for (const width of [850, 390]) await exercise(browser, url, legacy, theme, width, fixture);
      }
    } finally { await browser.close(); }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
