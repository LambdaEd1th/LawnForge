// Exercise the legacy docked/modal behavior in the packaged NSH app.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US' });
    page.setDefaultTimeout(12_000);
    const failures = [];
    page.on('pageerror', error => failures.push(error.message));
    const id = name => page.getByTestId(name);
    const panel = id('tool-drawer-panel');
    const close = id('tool-drawer-close');
    const focus = name => page.waitForFunction(
      name => document.activeElement?.getAttribute('data-testid') === name, name,
    );
    const go = async name => {
      const sidebar = id('toolkit-sidebar');
      await id('toolkit-nav-toggle').waitFor();
      if (!(await sidebar.isVisible())) await id('toolkit-nav-toggle').click();
      await sidebar.getByRole('button', { name, exact: true }).click();
    };
    const handle = workspace => id(workspace).getByTestId('tool-drawer-handle');

    await page.goto(url);
    await go('PAK Archive');
    const pak = handle('pak-workspace');
    const picker = id('archive-open');
    const before = await picker.boundingBox();
    await pak.click();
    await panel.waitFor();
    assert.equal(await pak.getAttribute('aria-expanded'), 'true');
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
    assert.ok(Math.abs((await panel.boundingBox()).width - 366) <= 1, 'narrow drawer uses both gutters');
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
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
