const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;

async function captureActiveTab(page, strip, engineName) {
  if (!screenshots) return;
  await page.mouse.move(2, 2);
  await page.waitForFunction(() => {
    const accent = document.querySelector('[data-testid="rton-tab-strip"] [data-testid="document-tab-accent"]');
    return accent && getComputedStyle(accent).opacity === '1';
  });
  const rail = await strip.boundingBox();
  const tab = await strip.getByTestId('document-tab-frame').first().boundingBox();
  assert.ok(rail && tab);
  const x = Math.floor(rail.x);
  await mkdir(screenshots, { recursive: true });
  await page.screenshot({
    path: join(screenshots, `rton-tabs-${engineName}-dark-active.png`),
    clip: { x, y: Math.floor(rail.y), width: Math.ceil(tab.x + tab.width - x + 3), height: Math.ceil(rail.height) },
    animations: 'disabled',
  });
}

async function checkTabRail(page, strip, engineName) {
  await page.mouse.move(2, 2);
  // Inactive fills and indicators fade, so wait for the resting state.
  await page.waitForFunction(() => {
    const frames = [...document.querySelectorAll('[data-testid="rton-tab-strip"] [data-testid="document-tab-frame"]')];
    const active = frames.find(frame => frame.querySelector('[role="tab"][aria-selected="true"]'));
    return frames.length === 3 && active && frames.every(frame => {
      const accent = frame.querySelector('[data-testid="document-tab-accent"]');
      const close = frame.querySelector('[role="button"]');
      const expected = Number(frame === active);
      return accent && close
        && Number(getComputedStyle(accent).opacity) === expected
        && Number(getComputedStyle(close).opacity) === expected;
    });
  });
  const geometry = await strip.evaluate(root => {
    const list = root.querySelector('[role="tablist"]');
    const rect = el => el.getBoundingClientRect().toJSON();
    const read = frame => {
      const accent = frame.querySelector('[data-testid="document-tab-accent"]');
      const dot = frame.querySelector('[data-testid="document-tab-dot"]');
      const close = frame.querySelector('[role="button"]');
      const style = getComputedStyle(frame);
      return {
        active: !!frame.querySelector('[role="tab"][aria-selected="true"]'),
        box: rect(frame),
        background: style.backgroundColor,
        border: [style.borderTopWidth, style.borderRightWidth, style.borderBottomWidth, style.borderLeftWidth],
        corners: [style.borderTopLeftRadius, style.borderTopRightRadius,
          style.borderBottomRightRadius, style.borderBottomLeftRadius],
        accent: rect(accent),
        accentOpacity: Number(getComputedStyle(accent).opacity),
        accentColor: getComputedStyle(accent).backgroundColor,
        dot: rect(dot),
        dotColor: getComputedStyle(dot).backgroundColor,
        close: rect(close),
        closeOpacity: Number(getComputedStyle(close).opacity),
      };
    };
    return {
      rail: rect(root),
      list: rect(list),
      tabs: [...list.querySelectorAll('[data-testid="document-tab-frame"]')].map(read),
    };
  });
  const near = (actual, expected, message) => {
    assert.ok(Math.abs(actual - expected) <= 1, `${message}: expected ${expected}, got ${actual}`);
  };
  const { rail, list, tabs } = geometry;
  near(rail.height, 34, 'document rail height');
  near(list.left - rail.left, 8, 'list inset');
  near(tabs[0].box.left, list.left, 'first tab and list share a left edge');
  near(rail.bottom - list.bottom, 1, 'list sits above the divider');
  for (const [index, tab] of tabs.entries()) {
    near(tab.box.height, 33, 'document tab height');
    near(tab.box.bottom, list.bottom, 'tab is bottom-aligned');
    if (index > 0) near(tab.box.left - tabs[index - 1].box.right, 1, 'gap between tabs');
    assert.deepEqual(tab.border, ['0px', '0px', '0px', '0px']);
    assert.deepEqual(tab.corners, ['12px', '12px', '12px', '12px']);
    near(tab.dot.left - tab.box.left, 13, 'dot inset');
    near(tab.dot.width, 6, 'dot width');
    near(tab.dot.height, 6, 'dot height');
    near(tab.close.width, 28, 'close hit width');
    near(tab.close.height, 28, 'close hit height');
    near(tab.box.right - tab.close.right, 3, 'close inset');
    assert.equal(tab.closeOpacity, Number(tab.active), 'close button is hidden on unhovered inactive tabs');
    if (tab.active) {
      assert.equal(tab.background, 'rgb(32, 66, 64)');
      assert.equal(tab.accentColor, 'rgb(51, 204, 187)');
      assert.equal(tab.dotColor, 'rgb(108, 248, 230)');
      near(tab.accent.left - tab.box.left, 15, 'accent start inset');
      near(tab.box.right - tab.accent.right, 15, 'accent end inset');
      near(tab.accent.height, 3, 'accent height');
      near(tab.accent.bottom - list.bottom, 0, 'accent stays within the tab');
    } else {
      assert.equal(tab.background, 'rgba(0, 0, 0, 0)', 'inactive tab has no card background');
      assert.equal(tab.accentOpacity, 0);
    }
  }
  if (screenshots) {
    await mkdir(screenshots, { recursive: true });
    await strip.screenshot({ path: join(screenshots, `rton-tabs-${engineName}-dark-rail.png`) });
  }
}

async function touchScroll(browser) {
  const page = await browser.newPage({ locale: 'zh-CN', hasTouch: true, viewport: { width: 390, height: 844 } });
  page.setDefaultTimeout(12_000);
  try {
    await page.goto(url);
    const id = name => page.getByTestId(name);
    await id('lawnforge-nav-toggle').click();
    await id('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    for (let i = 1; i <= 3; i++) {
      await id('rton-new-menu').click();
      await id('rton-new-yaml').click();
      await id('rton-tab-' + i).waitFor();
      // On a touch viewport NSH presents Menu as a sheet. The tab already
      // exists while the sheet backdrop is finishing its exit animation.
      await id('rton-new-yaml').waitFor({ state: 'detached' });
    }
    const strip = id('rton-tab-strip');
    const list = strip.getByRole('tablist');
    assert.ok(await list.evaluate(el => el.scrollWidth > el.clientWidth), 'the tab strip overflows at 390 px');
    await page.waitForFunction(() => {
      const list = document.querySelector('[data-testid="rton-tab-strip"] [role=tablist]');
      const selected = list.querySelector('[aria-selected=true]')?.parentElement;
      const view = list.getBoundingClientRect(), tab = selected?.getBoundingClientRect();
      return list.scrollLeft > 0 && tab && tab.left >= view.left - 1 && tab.right <= view.right + 1;
    });
    const add = await id('rton-new').boundingBox();
    await list.evaluate(el => { el.scrollLeft = 0; });
    const initial = await strip.getByRole('tab').allTextContents();
    const box = await id('rton-tab-2').boundingBox();
    // The command buttons are fixed while the tab list scrolls. Start on
    // the visible part of tab two so the swipe belongs to the list.
    const viewport = await list.boundingBox();
    const x = Math.min(box.x + box.width * 0.8, viewport.x + viewport.width - 12);
    assert.ok(x > box.x && x - 132 > viewport.x, 'a full swipe fits on the visible tab rail');
    const y = box.y + box.height * 0.5;
    const cdp = await page.context().newCDPSession(page);
    try {
      const pointer = (type, point) => cdp.send('Input.dispatchTouchEvent', {
        type, touchPoints: point == null ? [] : [{ x: point, y, id: 1 }],
      });
      await pointer('touchStart', x);
      for (let moved = 12; moved <= 132; moved += 12) {
        await pointer('touchMove', x - moved);
        await page.evaluate(() => new Promise(requestAnimationFrame));
      }
      await pointer('touchEnd');
    } finally {
      await cdp.detach();
    }
    await page.waitForFunction(() => document.querySelector('[data-testid="rton-tab-strip"] [role="tablist"]')
      ?.scrollLeft > 10);
    assert.deepEqual(await id('rton-new').boundingBox(), add, 'new file stays pinned during a swipe');
    assert.deepEqual(await strip.getByRole('tab').allTextContents(), initial, 'a finger scrolls rather than reordering tabs');
    console.log('chromium RTON compact touch scroll keeps tab order: OK');
  } finally {
    await page.close();
  }
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(12_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const id = name => page.getByTestId(name);
    await page.goto(url);
    await id('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const app = id('rton-workspace');
    const strip = id('rton-tab-strip');
    const tab = name => strip.getByRole('tab', { name, exact: true });
    const editor = () => app.locator('[data-testid^="rton-code-editor-"]:visible');
    const marker = id('rton-tab-insertion-marker');
    const names = [1, 2, 3].map(i => 'untitled-' + i + '.yaml');
    const texts = ['sunflower', 'peashooter', 'wallnut'];
    const elements = [];
    for (const [i, name] of names.entries()) {
      await id('rton-new-menu').click();
      await id('rton-new-yaml').click();
      await tab(name).waitFor();
      await editor().waitFor();
      await page.keyboard.insertText(texts[i]);
      await editor().getByText(texts[i], { exact: true }).waitFor();
      elements.push(await editor().elementHandle());
      if (i === 0) await captureActiveTab(page, strip, engine.name());
    }
    await checkTabRail(page, strip, engine.name());

    // Tabs are already at their maximum width. Only the scroll viewport
    // shrinks when the drawer docks, so the last tab must be revealed again.
    await page.setViewportSize({ width: 1201, height: 960 });
    await id('lawnforge-nav-toggle').click();
    await page.waitForFunction(() => {
      const list = document.querySelector('[data-testid="rton-tab-strip"] [role="tablist"]');
      const tab = list?.querySelector('[aria-selected="true"]')?.closest('[data-testid="document-tab-frame"]');
      const content = document.querySelector('[data-testid="lawnforge-content"]').getBoundingClientRect();
      if (content.x !== 280 || !tab || !list.scrollLeft) return false;
      const bounds = list.getBoundingClientRect();
      const active = tab.getBoundingClientRect();
      return active.left >= bounds.left - 1 && active.right <= bounds.right + 1;
    });
    assert.equal(await tab(names[2]).getAttribute('aria-selected'), 'true');
    await id('lawnforge-nav-toggle').click();
    await page.setViewportSize({ width: 1440, height: 960 });
    await page.waitForFunction(() => {
      const list = document.querySelector('[data-testid="rton-tab-strip"] [role="tablist"]');
      // Tabs can fit while still sliding. Measure drag targets only once
      // both the viewport resize and the drawer's exit have taken effect.
      const content = document.querySelector('[data-testid="lawnforge-content"]').getBoundingClientRect();
      return content.x === 12 && content.right === innerWidth - 12
        && list && list.clientWidth >= list.scrollWidth && !list.scrollLeft;
    });

    async function order(indices) {
      const namesInOrder = indices.map(index => names[index]);
      await page.waitForFunction(expected => {
        const tabs = document.querySelectorAll('[data-testid="rton-tab-strip"] [role="tab"]');
        return tabs.length === expected.length && expected.every((name, index) =>
          (tabs[index].getAttribute('aria-label') || tabs[index].textContent).trim() === name);
      }, namesInOrder);
    }

    async function drag(source, target, fraction, cancel = false) {
      const a = await tab(names[source]).boundingBox();
      const b = await tab(names[target]).boundingBox();
      const x = a.x + a.width / 2;
      const y = a.y + a.height / 2;
      const destination = b.x + b.width * fraction;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + Math.sign(destination - x) * 13, y, { steps: 3 });
      await page.mouse.move(destination, b.y + b.height / 2, { steps: 16 });
      await marker.waitFor();
      if (cancel) await page.mouse.move(destination, y + 90, { steps: 7 });
      await page.mouse.up();
      await marker.waitFor({ state: 'hidden' });
    }

    await order([0, 1, 2]);
    await drag(0, 2, 0.90);
    await order([1, 2, 0]);
    assert.equal(await tab(names[2]).getAttribute('aria-selected'), 'true', 'dragging an inactive tab does not switch documents');
    assert.ok(await elements[2].evaluate(el => el.isConnected), 'the active editor was not remounted');
    await tab(names[2]).focus();
    await page.keyboard.press('Alt+Shift+ArrowLeft');
    await order([2, 1, 0]);

    await page.setViewportSize({ width: 640, height: 844 });
    await page.waitForFunction(() => (document.querySelector('[data-testid="rton-tab-strip"] [role="tab"]')
      ?.getBoundingClientRect().width ?? 900) < 165);
    await drag(0, 2, 0.10);
    await order([0, 2, 1]);
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, 'rton-tabs-' + engine.name() + '-compact.png') });
    }
    await drag(0, 1, 0.90, true);
    await order([0, 2, 1]);
    assert.equal(await tab(names[2]).getAttribute('aria-selected'), 'true');
    await tab(names[0]).click();
    await editor().getByText(texts[0], { exact: true }).waitFor();
    assert.equal(await elements[0].evaluate(el => el.isConnected), true, 'inactive editor history survived reorder');
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    await page.keyboard.press(mod + '+z');
    await editor().getByText(texts[0], { exact: true }).waitFor({ state: 'hidden' });
    await page.keyboard.press(mod + '+Shift+z');
    await editor().getByText(texts[0], { exact: true }).waitFor();
    await strip.getByRole('button', { name: '关闭标签 ' + names[0], exact: true }).click();
    await page.getByText('放弃未保存的更改？', { exact: true }).waitFor();
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'RTON document rail, stable-ID drag reorder, cancel, keyboard, compact layout and retained edits: OK');
    if (engine === chromium) await touchScroll(browser);
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
