// RTON uses the stock Editor. Its scrollbars must stay at the viewport edges,
// and its legacy line-number gutter must not scroll with the text.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the served NSH Web package');

// A stock Scrollbar renders track → rail → holder → thumb, and does not
// expose its thumb as a separately named control.
const thumbSelector = ':scope > .nsh-v > .nsh-v > .nsh-v > .nsh-v';
const barId = axis => `rton-editor-scrollbar-${axis}`;
const gutterWidth = 76;
const textInset = 12;

function textBox(node) {
  const range = document.createRange();
  range.selectNodeContents(node);
  const rect = range.getBoundingClientRect();
  return { left: rect.left, right: rect.right, middle: Math.floor(rect.top + rect.height / 2) };
}

function almost(actual, expected, message, tolerance = 1) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${message}: got ${actual}, expected ${expected}`);
}

async function checkActiveLine(page, editor, textViewport, firstLine, otherLine) {
  const [first, other] = await Promise.all(
    [firstLine, editor.getByText(otherLine, { exact: true })].map(line => line.evaluate(textBox)),
  );
  // Sample both the left text padding and blank space to the right of these
  // short lines, well away from glyphs, the caret and the scrollbars.
  const x = Math.floor(textViewport.x + textInset / 2);
  const bodyX = Math.ceil(Math.max(first.right, other.right) + 24);
  const dy = other.middle - first.middle;
  const pixels = async () => {
    const clip = { x, y: first.middle, width: bodyX - x + 1, height: dy + 1 };
    const image = await page.screenshot({ clip, scale: 'css', animations: 'disabled' });
    return page.evaluate(async ([png, dx, dy]) => {
      const bytes = Uint8Array.from(atob(png), char => char.charCodeAt(0));
      const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
      const canvas = document.createElement('canvas');
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(bitmap, 0, 0);
      bitmap.close();
      return [0, dy].map(y => [0, dx].map(x => [...ctx.getImageData(x, y, 1, 1).data]));
    }, [image.toString('base64'), bodyX - x, dy]);
  };
  const [active, inactive] = await pixels();
  assert.notDeepEqual(active[0], inactive[0], 'the active line visibly reaches the left text padding');
  assert.notDeepEqual(active[1], inactive[1], 'the active line has a visible fill after the text');
  await page.mouse.click(other.left + 3, other.middle);
  let moved;
  for (let attempt = 0; attempt < 5; attempt++) {
    moved = await pixels();
    if (JSON.stringify(moved) === JSON.stringify([inactive, active])) break;
  }
  assert.deepEqual(moved, [inactive, active], 'the visible active fill follows the caret to the other line');
  await page.mouse.click(first.left + 3, first.middle);
}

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
    const firstLine = editor.getByText(first, { exact: true });
    const firstNumber = editor.getByText('1', { exact: true });
    await firstLine.waitFor();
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
    const viewport = await scroller('y').boundingBox();
    const textViewport = await scroller('x').boundingBox();
    const initialText = await firstLine.evaluate(textBox);
    const initialNumber = await firstNumber.evaluate(textBox);
    assert.ok(viewport && textViewport, 'both native editor scroll viewports have bounds');
    almost(textViewport.x - viewport.x, gutterWidth, 'the horizontal scroller starts after the 76px gutter');
    almost(initialText.left - textViewport.x, textInset, 'the first line has the legacy text inset');
    almost(textViewport.x - initialNumber.right, 11, 'the line number is right-aligned before the inset and divider');
    await checkActiveLine(page, editor, textViewport, firstLine, rows[2]);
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
    const line = await firstLine.elementHandle();
    try {
      // A browser scrolls native content immediately; NSH paints the text at
      // the new offset on the next commit. Wait for that paint to catch up.
      await page.waitForFunction(([node, origin]) => {
        const frame = node.closest('[data-testid^="rton-code-editor-"]');
        const x = frame?.querySelector('.nsh-scroll.nsh-ox');
        if (!x || x.scrollLeft <= 100) return false;
        const range = document.createRange();
        range.selectNodeContents(node);
        return Math.abs(range.getBoundingClientRect().left + x.scrollLeft - origin) <= 2;
      }, [line, initialText.left]);
    } finally {
      await line.dispose();
    }
    const scrolledNumber = await firstNumber.evaluate(textBox);
    almost(scrolledNumber.left, initialNumber.left, 'the line number stays fixed while the text scrolls');
    almost((await scroller('x').boundingBox()).x, textViewport.x, 'scrolling does not move the gutter boundary');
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
    await scroller('y').evaluate(node => { node.scrollTop = 0; });
    await firstLine.waitFor();
    const wrappedText = await firstLine.evaluate(textBox);
    const wrappedNumber = await firstNumber.evaluate(textBox);
    const wrappedViewport = await scroller('y').boundingBox();
    almost(wrappedText.left - wrappedViewport.x, gutterWidth + textInset,
      'soft wrap keeps the 76px gutter and text inset without a horizontal scroller');
    almost(wrappedNumber.right - wrappedViewport.x, initialNumber.right - viewport.x,
      'soft wrap keeps the line-number alignment');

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
    console.log(`${browser.browserType().name()}: RTON fixed 76px gutter, visible active line, draggable scrollbars and soft wrap passed`);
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
