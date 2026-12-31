// Check the command buttons on a loaded Sunflower document.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./loaded-fixtures.cjs');

const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';

async function paint(control) {
  return control.evaluate(async el => {
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const css = getComputedStyle(el);
    const ctx = document.createElement('canvas').getContext('2d');
    const rgba = value => {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = value;
      ctx.fillRect(0, 0, 1, 1);
      return Array.from(ctx.getImageData(0, 0, 1, 1).data);
    };
    const border = el.querySelector(':scope > .nsh-border') || el;
    const rect = el.getBoundingClientRect();
    return { fill: rgba(css.backgroundColor),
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

async function exercise(browser, url, theme, width, fixture) {
  const page = await browser.newPage({ viewport: { width, height: 900 }, locale: 'en-US',
    colorScheme: theme, reducedMotion: 'reduce' });
  try {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(scheme => {
      localStorage.setItem('lawnforge-appearance', scheme);
      localStorage.setItem('lawnforge-locale', 'en-US');
    }, theme);
    await page.goto(url);
    const id = key => page.getByTestId(key);
    const nav = id('lawnforge-sidebar');
    if (!await nav.isVisible()) await id('lawnforge-nav-toggle').click();
    await id('lawnforge-nav-pam').click();
    await openLoadedFixture(page, 'pam', fixture);
    const find = key => id('pam-' + key);
    const save = find('save'), undo = find('undo');
    const exports = find('sprites-export'), dark = theme === 'dark';
    assert.ok(await undo.isDisabled(), 'a freshly loaded document has no undo step');
    const disabled = await paint(undo);
    assert.equal(disabled.opacity, 0.42);
    assert.equal(disabled.cursor, 'not-allowed');
    const box = await undo.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    const disabledHover = await paint(undo);
    color(disabledHover.fill, dark ? [39,41,43,255] : [233,234,236,255], 'disabled hover fill');
    assert.ok(Math.abs(disabledHover.y - disabled.y) <= 0.25, 'disabled command hover position');
    assert.equal(disabledHover.opacity, 0.42);
    await page.mouse.down();
    try {
      assert.equal((await paint(undo)).opacity, 0.42);
    } finally {
      await page.mouse.up();
    }
    assert.ok(await undo.isDisabled());
    assert.ok(await find('redo').isDisabled(), 'disabled Undo creates no history');
    for (const [control, primary] of [[save, true], [exports, false]]) {
      await page.mouse.move(10, 50);
      const normal = await paint(control);
      assert.equal(normal.opacity, 1);
      assert.equal(normal.height, 32);
      if (primary) {
        assert.deepEqual([normal.radius, normal.endRadius], [8, 16], 'Save completes the file action group');
      } else {
        const adjacent = await paint(id('pam-render-menu'));
        assert.deepEqual([normal.radius, normal.endRadius], [normal.height / 2, 8], 'ZIP begins the connected group');
        assert.deepEqual([adjacent.radius, adjacent.endRadius], [8, 8], 'render menu connects ZIP and Save');
      }
      assert.ok(primary || width > 480 || normal.width === 40, 'narrow export becomes an icon button');
      const surface = primary ? [51,204,187,255] : dark ? [32,66,64,255] : [224,247,245,255];
      const ink = primary ? [16,33,31,255] : dark ? [153,230,221,255] : [0,93,84,255];
      const tint = percent => surface.map((ch, i) => Math.round(ch + (ink[i] - ch) * percent / 100));
      color(normal.fill, surface, 'resting fill');
      assert.equal(normal.stroke, '0px');
      assert.equal(normal.shadow, 'none');
      await control.hover();
      const hovered = await paint(control);
      color(hovered.fill, tint(9), 'hover fill');
      assert.equal(hovered.opacity, 1);
      assert.ok(Math.abs(hovered.y - normal.y) <= 0.25, 'command hover position');
      assert.equal(hovered.shadow, 'none');
      await page.mouse.down();
      const down = await paint(control);
      assert.equal(down.opacity, 0.84);
      color(down.fill, tint(15), 'active fill');
      if (!primary) assert.deepEqual([down.radius, down.endRadius], [10, 4], 'pressed ZIP corners');
      // Release outside: exercising the visual state must not trigger a download.
      await page.mouse.move(10, 50); await page.mouse.up();
      await page.keyboard.press('Tab'); await control.focus();
      // The inset focus ring needs to contrast with the button's own fill.
      const focus = ink;
      assert.deepEqual((await paint(control)).outline, ['2px','solid','-2px', ...focus]);
    }
    assert.deepEqual(errors, []);
    console.log(`${browser.browserType().name()} nsh ${theme} ${width}: PAM save/export press, hover, focus and undo disabled passed`);
  } finally { await page.close(); }
}

(async () => {
  const fixture = (await loadedFixtures(process.env.NSH_FIXTURE_ROOT || 'target')).get('pam');
  for (const engine of [chromium, webkit].filter(e => !process.env.NSH_TEST_BROWSER || e.name() === process.env.NSH_TEST_BROWSER)) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const theme of ['light', 'dark']) for (const width of [850, 390]) await exercise(browser, nshUrl, theme, width, fixture);
    } finally { await browser.close(); }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
