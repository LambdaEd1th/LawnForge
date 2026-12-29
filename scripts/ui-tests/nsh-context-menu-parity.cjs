// Regressions for dismissing the RTON text editor's secondary-click menu.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { openRtonFile } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the served NSH Web package');

async function check(browser) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US' });
  try {
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    await page.goto(url);
    await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const app = page.getByTestId('rton-workspace');
    const picking = page.waitForEvent('filechooser');
    await app.getByTestId('rton-open-empty').click();
    const first = 'item0: alpha';
    await (await picking).setFiles({
      name: 'context-menu.yaml', mimeType: 'application/octet-stream',
      buffer: Buffer.from([first, ...Array.from({ length: 999 }, (_, i) => `item${i + 1}: alpha`)].join('\n')),
    });
    await openRtonFile(page, 'context-menu.yaml');
    const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
    const paste = page.getByTestId('rton-text-paste');
    const text = value => editor.getByText(value, { exact: true }).waitFor();
    const closed = () => paste.waitFor({ state: 'hidden' });
    const openAt = async (x, y) => {
      await editor.click({ button: 'right', position: { x, y } });
      await paste.waitFor();
    };
    const editorFocus = async () => {
      await page.waitForFunction(() => document.activeElement
        ?.closest('[data-testid^="rton-code-editor-"]') != null);
    };
    const menuFocus = async id => {
      await page.waitForFunction(id => document.activeElement?.getAttribute('data-testid') === id, id);
    };

    await text(first);
    await editor.click({ position: { x: 218, y: 12 } });
    await openAt(218, 12);
    await editorFocus(); // Pointer-opened menus leave the real text input in charge of typing.
    const entries = await page.getByRole('menuitem').evaluateAll(items => items.map(item => ({
      id: item.dataset.testid, height: item.getBoundingClientRect().height,
    })));
    assert.deepEqual(entries, ['copy', 'cut', 'paste', 'select-all'].map(action => ({
      id: 'rton-text-' + action, height: 48,
    })), 'the text menu uses the same desktop rows as Hex');
    await paste.hover(); // After moving into the popup, stock menu arrows still work.
    await menuFocus('rton-text-paste'); // Copy/Cut start disabled with a caret.
    await page.keyboard.press('ArrowDown');
    await menuFocus('rton-text-select-all');
    await page.keyboard.press('Escape');
    await closed();
    await editorFocus();

    // ArrowDown still acts on the editor when the new menu has not taken
    // keyboard focus. The menu closes and the next edit affects line two.
    await openAt(218, 12);
    await editorFocus();
    await page.keyboard.press('ArrowDown');
    await closed();
    await editorFocus();
    await page.keyboard.press('q');
    await text('item1: alphaq');
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(`${mod}+z`);
    await text('item1: alpha');

    // Rapid clicks at the original point can select the last word as
    // a double-click. Start the next case with a caret on the first line.
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('End');
    await openAt(218, 12);
    await editorFocus();
    assert.equal(await page.getByTestId('rton-text-copy').isDisabled(), true);
    await page.keyboard.press('q');
    await closed();
    await text(`${first}q`);
    await editorFocus();

    await openAt(218, 12);
    await editorFocus();
    await page.keyboard.press('Backspace');
    await closed();
    await text(first);
    await openAt(218, 12);
    await editorFocus();
    await page.keyboard.press(`${mod}+z`);
    await closed();
    await text(`${first}q`);

    const scroller = editor.locator('.nsh-scroll.nsh-oy');
    const scrollTop = () => scroller.evaluate(node => node.scrollTop);
    const box = await editor.boundingBox();
    await openAt(218, 113);
    const before = await scrollTop();
    await page.mouse.move(box.x + 580, box.y + 390);
    await page.mouse.wheel(0, 550);
    await closed();
    assert.ok(await scrollTop() > before, 'the wheel moved the editor, not just the popup');
    await editorFocus();

    await openAt(218, 113);
    const wheeled = await scrollTop();
    await scroller.evaluate(node => { node.scrollTop += 400; });
    await closed();
    assert.ok(await scrollTop() > wheeled, 'non-wheel scrolling dismisses the menu too');
    await editorFocus();

    // A printable key dismisses the menu and replaces the selection. The
    // next key must append to the replacement, including for a reversed range.
    await editor.click({ position: { x: 218, y: 113 } });
    await page.keyboard.press(`${mod}+a`);
    await openAt(180, 113);
    await editorFocus();
    await page.keyboard.press('q');
    await closed();
    await text('q');
    await page.keyboard.press('w');
    await text('qw');
    await page.keyboard.press(`${mod}+z`);
    await text('q');
    await page.keyboard.press('Shift+ArrowLeft');
    await openAt(140, 12);
    await editorFocus();
    await page.keyboard.press('x');
    await closed();
    await text('x');
    await page.keyboard.press('y');
    await text('xy');
    assert.deepEqual(errors, []);
    console.log(`${browser.browserType().name()}: RTON text context menu scroll, typing, undo and focus passed`);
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
