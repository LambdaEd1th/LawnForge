// RTON uses the stock Editor. Its scrollbars must stay at the viewport edges,
// not at the bottom of the editor's much taller horizontal scrolling layer.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the served NSH Web package');

// A stock Scrollbar renders track → rail → holder → thumb, and does not
// expose its thumb as a separately named control.
const thumbSelector = ':scope > .nsh-v > .nsh-v > .nsh-v > .nsh-v';
const barId = axis => `rton-editor-scrollbar-${axis}`;

function thumbPainted([id, selector, expected]) {
  const shown = Array.from(document.querySelectorAll(`[data-testid="${id}"]`)).some(wrapper => {
    const thumb = wrapper.querySelector(selector);
    const box = thumb?.getBoundingClientRect();
    if (!box?.width || !box.height) return false;
    for (let el = thumb; el; el = el.parentElement) {
      const style = getComputedStyle(el);
      if (style.visibility === 'hidden' || style.display === 'none' || Number(style.opacity) === 0) return false;
    }
    return true;
  });
  return shown === expected;
}

async function check(browser) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US' });
  try {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    await page.getByTestId('toolkit-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const app = page.getByTestId('rton-workspace');
    const first = 'item0: alpha';
    const long = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.repeat(38);
    const rows = [first, ...Array.from({ length: 159 }, (_, i) => `item${i + 1}: ${i % 8 === 0 ? long : 'alpha'}`)];
    const picking = page.waitForEvent('filechooser');
    await app.getByTestId('rton-open-empty').click();
    await (await picking).setFiles({
      name: 'scrollbars.yaml', mimeType: 'application/octet-stream', buffer: Buffer.from(rows.join('\n')),
    });
    const files = page.getByTestId('rton-file-sheet');
    await files.getByRole('button', { name: 'scrollbars.yaml', exact: true }).click();
    await files.getByTestId('rton-close-files').click();
    await files.waitFor({ state: 'hidden' });

    const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
    await editor.getByText(first, { exact: true }).waitFor();
    const thumb = axis => editor.getByTestId(barId(axis)).locator(thumbSelector);
    const scroller = axis => editor.locator(`.nsh-scroll.nsh-o${axis}`);
    const checkPaint = (axis, painted) => page.waitForFunction(thumbPainted, [barId(axis), thumbSelector, painted]);
    const drag = async (axis, distance) => {
      const bar = await thumb(axis).boundingBox();
      assert.ok(bar, `the ${axis} thumb has bounds`);
      const x = bar.x + bar.width / 2;
      const y = bar.y + bar.height / 2;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + (axis === 'x' ? distance : 0), y + (axis === 'y' ? distance : 0), { steps: 8 });
      await page.mouse.up();
    };
    const afterDrag = async axis => {
      const current = axis === 'x' ? 'scrollLeft' : 'scrollTop';
      const node = await scroller(axis).elementHandle();
      try {
        await page.waitForFunction(([node, direction]) => node[direction] > 100, [node, current]);
      } finally {
        await node.dispose();
      }
    };

    // Neither thumb requires a hover or scroll event to become visible.
    await checkPaint('x', true);
    await checkPaint('y', true);
    assert.equal(await scroller('y').evaluate(node => node.scrollTop), 0);
    const view = await editor.boundingBox();
    const horizontal = await thumb('x').boundingBox();
    const vertical = await thumb('y').boundingBox();
    const right = view.x + view.width;
    const bottom = view.y + view.height;
    assert.ok(horizontal.y >= bottom - 24 && horizontal.y + horizontal.height <= bottom + 1,
      'horizontal thumb is on the bottom of the viewport before scrolling, not at the end of the document');
    assert.ok(vertical.x >= right - 24 && vertical.x + vertical.width <= right + 1,
      'vertical thumb is on the right of the viewport');

    await drag('x', 180);
    await afterDrag('x');
    await drag('y', 130);
    await afterDrag('y');
    assert.ok(Math.abs((await thumb('x').boundingBox()).y - horizontal.y) <= 2,
      'the horizontal thumb stays in place as the document scrolls vertically');

    // Soft wrap removes horizontal overflow, without hiding the vertical bar.
    const toolbar = page.getByTestId('tool-drawer-panel').filter({ visible: true });
    const toggleWrap = async (from) => {
      await app.getByTestId('tool-drawer-handle').click();
      const wrap = toolbar.getByTestId('rton-wrap');
      assert.equal(await wrap.getAttribute('aria-pressed'), String(from));
      await wrap.click();
      await toolbar.getByTestId('tool-drawer-close').click();
      await toolbar.waitFor({ state: 'hidden' });
    };
    await toggleWrap(false);
    await scroller('x').waitFor({ state: 'detached' });
    await checkPaint('x', false);
    await checkPaint('y', true);

    // The new, unwrapped scroll view gets a bar connected to it again.
    await toggleWrap(true);
    await checkPaint('x', true);
    await checkPaint('y', true);

    // A new, empty tab must not inherit either bar from the populated tab.
    await app.getByTestId('rton-new-menu').click();
    await page.getByTestId('rton-new-yaml').click();
    await app.getByTestId('rton-code-editor-2').waitFor();
    await checkPaint('x', false);
    await checkPaint('y', false);
    await app.getByRole('tab', { name: 'scrollbars.yaml', exact: true }).click();
    await app.getByTestId('rton-code-editor-1').waitFor();
    await checkPaint('x', true);
    await checkPaint('y', true);

    // Replacing the document with a short line clears overflow on both axes.
    await editor.click({ position: { x: 130, y: 18 } });
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${mod}+a`);
    await page.keyboard.insertText('short: value');
    await editor.getByText('short: value', { exact: true }).waitFor();
    await checkPaint('x', false);
    await checkPaint('y', false);
    assert.deepEqual(errors, []);
    console.log(`${browser.browserType().name()}: RTON visible and draggable scrollbars, viewport anchoring and soft wrap passed`);
  } finally {
    await page.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const options = engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {};
    const browser = await engine.launch(options);
    try { await check(browser); } finally { await browser.close(); }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
