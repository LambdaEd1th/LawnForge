// Verify long timelines and persisted playback behavior against a packaged app.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const currentKey = 'lawnforge.pam-playback.v1';
const previousKey = 'ed1ths-pvz-toolkit.pam-playback.v1';
const legacyKey = 'pam-editor-settings-v2';
const legacy = {
  locale: 'ZhCn', theme: 'light', loop_playback: false, reverse: true,
  autoplay: false, keep_speed: true, boundary: false, speed_fps: 7,
};
const frameCount = 144;
const frame = Array.from({ length: frameCount }, () => ({}));
frame[0] = { label: 'intro', append: [{ index: 0, resource: 0, sprite: true }] };
frame[72] = { label: 'midpoint', stop: true, command: [['event', 'marker']] };
frame[frameCount - 1] = { remove: [{ index: 0 }] };
const fixture = {
  version: 6, frame_rate: 30, position: [0, 0], size: [128, 96], image: [],
  sprite: [{ name: 'child', frame_rate: 18, work_area: [0, 1], frame: [{}] }],
  main_sprite: { name: 'Long timeline', frame_rate: 30, work_area: [0, frameCount], frame },
};

async function checkTransportChrome(browser, width, theme) {
  const page = await browser.newPage({ viewport: { width, height: width === 390 ? 844 : 960 },
    locale: 'en-US', colorScheme: theme, reducedMotion: 'reduce' });
  const id = name => page.getByTestId(name);
  const previous = id('pam-previous-frame');
  const play = id('pam-play');
  const next = id('pam-next-frame');
  const counter = id('pam-frame-number');
  const controls = [previous, play, next];
  const dark = theme === 'dark';
  const tag = `PAM transport ${width}px ${theme}`;
  const near = (actual, expected, detail, tolerance = 1) =>
    assert.ok(Math.abs(actual - expected) <= tolerance, `${tag}: ${detail}: expected ${expected}, got ${actual}`);
  const frame = () => page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const read = button => button.evaluate(node => {
    const style = getComputedStyle(node);
    const box = node.getBoundingClientRect();
    const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
    const icon = node.querySelector('img, svg');
    return {
      x: box.x, y: box.y, right: box.right, width: box.width, height: box.height,
      radius: style.borderTopLeftRadius, bg: style.backgroundColor, opacity: Number(style.opacity),
      outline: [style.outlineStyle, style.outlineWidth, style.outlineColor, style.outlineOffset],
      border: border.borderTopWidth, shadow: style.boxShadow, focus: document.activeElement === node,
      hover: node.matches(':hover'), icon: icon?.getBoundingClientRect().width,
    };
  });
  const glyph = button => button.evaluate(async node => {
    const image = node.querySelector('img, svg');
    if (image instanceof HTMLImageElement) {
      // NSH's Web host wraps the Rust SVG data URI in a local Blob URL.
      await image.decode();
      const source = image.currentSrc || image.src;
      return /^(blob|data):/.test(source) ? (await fetch(source)).text() : '';
    }
    return image?.innerHTML || '';
  });
  const expectIdle = async () => {
    await page.mouse.move(2, 2);
    await frame();
    const paint = await Promise.all(controls.map(read));
    for (const [index, item] of paint.entries()) {
      assert.ok(await controls[index].isEnabled(), `${tag}: loaded transport is enabled`);
      const diameter = index === 1 ? 42 : 36;
      near(item.width, diameter, 'button width');
      near(item.height, diameter, 'button height');
      near(item.icon, index === 1 ? 19 : 18, 'glyph width');
      assert.equal(item.radius, '9999px', `${tag}: button radius`);
      assert.equal(item.border, '0px', `${tag}: borderless transport`);
      near(item.opacity, 1, 'idle opacity', 0.01);
      assert.equal(item.outline[0], 'none', `${tag}: no focus ring on unvisited controls`);
      if (index) near(item.x - paint[index - 1].right, 6, 'button gap');
    }
    assert.equal(paint[0].bg, dark ? 'rgb(31, 32, 35)' : 'rgb(239, 240, 241)', `${tag}: ordinary background`);
    assert.equal(paint[1].bg, 'rgb(51, 204, 187)', `${tag}: primary idle background in both themes`);
    assert.equal(paint[1].shadow, 'none', `${tag}: primary is flat at rest`);
    assert.match(await glyph(play), /stroke="#10211f"/, `${tag}: play uses the dark on-accent glyph`);
    return paint;
  };

  try {
    await page.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', theme);
    }, theme);
    await page.goto(url);
    const nav = id('lawnforge-nav-toggle');
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await id('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
    await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
    await id('pam-empty').waitFor();
    assert.equal(await play.count(), 0, `${tag}: no playback without a document`);

    await id('pam-workspace').evaluate((target, value) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([JSON.stringify(value)], 'transport-chrome.pam.json', { type: 'application/json' }));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, fixture);
    await id('pam-workspace').getByRole('tab', { name: 'transport-chrome.pam.json', exact: true }).waitFor();
    await id('pam-timeline').waitFor();
    const idle = await expectIdle();
    await previous.hover();
    await frame();
    const hover = await read(previous);
    assert.equal(hover.bg, dark ? 'rgb(39, 41, 43)' : 'rgb(233, 234, 236)', `${tag}: hover paints the control fill`);
    near(hover.y, idle[0].y, 'hover keeps the button in place', 0.3);
    near(hover.opacity, 1, 'hover does not dim the control', 0.01);
    await page.mouse.down();
    try {
      await frame();
      const held = await read(previous);
      assert.equal(held.bg, hover.bg, `${tag}: pointer press retains hover color`);
      near(held.opacity, 0.8, 'pointer press dims the control', 0.01);
    } finally {
      await page.mouse.up();
    }
    await play.hover();
    await frame();
    const primaryHover = await read(play);
    assert.equal(primaryHover.bg, 'rgb(48, 189, 173)', `${tag}: play hover accent`);
    assert.equal(primaryHover.shadow, idle[1].shadow, `${tag}: play hover remains flat`);
    await page.mouse.move(2, 2);

    await id('pam-timeline').press('Home');
    await counter.getByText(`1/${frameCount}`, { exact: true }).waitFor();
    await next.press('Enter');
    await counter.getByText(`2/${frameCount}`, { exact: true }).waitFor();
    await previous.press('Enter');
    await counter.getByText(`1/${frameCount}`, { exact: true }).waitFor();
    // The next natural Tab stop after Previous is Play.
    await page.keyboard.press('Tab');
    await frame();
    assert.equal((await read(play)).focus, true, `${tag}: Tab reaches play`);
    assert.deepEqual((await read(play)).outline, ['solid', '2px', dark ? 'rgb(108, 248, 230)' : 'rgb(0, 117, 104)', '2px'], `${tag}: visible keyboard focus outline`);
    const original = await play.elementHandle();
    try {
      const playGlyph = await glyph(play);
      assert.ok(playGlyph, `${tag}: play glyph is rendered`);
      await page.keyboard.down('Space');
      try {
        await frame();
        const held = await read(play);
        near(held.width, 42, 'Space-held keeps the same target size', 0.12);
        near(held.opacity, 0.8, 'Space-held uses the same pressed state', 0.01);
        assert.ok(held.focus, `${tag}: Space-held does not lose focus`);
      } finally {
        await page.keyboard.up('Space');
      }
      await play.and(page.locator('[aria-pressed="true"]')).waitFor();
      await frame();
      assert.equal(await play.evaluate((node, before) => node === before && document.activeElement === node, original), true,
        `${tag}: play-to-pause retains the focused button`);
      assert.notEqual(await glyph(play), playGlyph, `${tag}: playing uses a different pause glyph`);
      await page.keyboard.press('Enter');
      await play.and(page.locator('[aria-pressed="false"]')).waitFor();
      await frame();
      assert.equal(await glyph(play), playGlyph, `${tag}: pausing restores the play glyph`);
    } finally {
      await original.dispose();
    }
  } finally {
    await page.close();
  }
}

async function emptyLayout(page) {
  const id = name => page.getByTestId(name);
  await page.addInitScript(() => localStorage.setItem('lawnforge-locale', 'en-US'));
  await page.goto(url);
  const entry = id('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true });
  await id('lawnforge-nav-toggle').waitFor();
  if (!await entry.isVisible()) await id('lawnforge-nav-toggle').click();
  await entry.click();
  await id('pam-load-folder').waitFor();
  const nav = id('lawnforge-nav-toggle');
  if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
  await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
  const launch = id('pam-empty').getByTestId('workspace-launch');
  const fileActions = ['pam-load-folder', 'pam-start-open', 'pam-new'];
  const sizes = [
    ...[1440, 1201, 1200, 1051, 1050, 980, 979, 900, 780, 721].map(w => [w, 960]),
    [390, 950], [390, 1024], [320, 950], [640, 950], [641, 950], [720, 950],
    [320, 844], [390, 844], [640, 844], [720, 844], [568, 320], [390, 560],
  ];
  for (const [width, height] of sizes) {
    await page.setViewportSize({ width, height });
    await launch.waitFor();
    await page.waitForFunction(actions => actions.every(name => {
      const node = document.querySelector('[data-testid="' + name + '"]');
      const box = node?.getBoundingClientRect();
      return box && box.height === (innerHeight < 460 ? 44 : 52) && box.top >= 0 && box.bottom <= innerHeight
        && node.contains(document.elementFromPoint(box.left + box.width / 2, box.bottom - 4));
    }), fileActions);
    assert.equal(await launch.count(), 1);
    for (const key of ['stage', 'stage-card', 'status', 'playback-dock', 'timeline-card',
      'playback-settings', 'play', 'frame-range-begin', 'frame-range-end', 'loop-toggle']) {
      assert.equal(await id('pam-' + key).count(), 0, `${width}×${height} should not mount ${key}`);
    }
  }

  // Only an open animation owns the transport. Its settings must still
  // fit a short phone after transitioning from the launch screen.
  await id('pam-new').click();
  await id('pam-empty').waitFor({ state: 'hidden' });
  const opener = id('pam-playback-settings'), options = id('pam-playback-options');
  await opener.waitFor();
  await id('pam-play').waitFor();
  await opener.click();
  await options.waitFor();
  const panel = await options.boundingBox();
  assert.ok(panel.x >= 0 && panel.x + panel.width <= 390 && panel.y >= 0 && panel.y + panel.height <= 560);
  const toggles = options.getByRole('switch');
  assert.equal(await toggles.count(), 5);
  const positions = await toggles.evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().toJSON()));
  assert.equal(new Set(positions.map(box => box.top)).size, 5);
  for (const box of positions) {
    assert.ok(box.top >= panel.y && box.bottom <= panel.y + panel.height &&
      box.left >= panel.x && box.right <= panel.x + panel.width, 'compact switch fits in the popup');
  }
  await id('pam-playback-fps').waitFor();
  await page.keyboard.press('Escape');
  await options.waitFor({ state: 'hidden' });
  await page.setViewportSize({ width: 1440, height: 960 });
}

async function exercise(page) {
  const id = name => page.getByTestId(name);
  const text = (root, value) => root.getByText(String(value), { exact: true });
  const input = name => id(name).and(page.getByRole('textbox')).or(id(name).getByRole('textbox'));
  const toggle = name => id(name).and(page.getByRole('switch')).or(id(name).getByRole('switch'));
  const tab = name => page.getByRole('tab', { name, exact: true });
  const opener = id('pam-playback-settings');
  const options = id('pam-playback-options');
  const timeline = id('pam-timeline');
  const counter = id('pam-frame-number');
  const playing = on => id('pam-play').and(page.locator(`[aria-pressed="${on}"]`));
  const fps = input('pam-playback-fps');
  const ready = async () => {
    await id('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await id('pam-workspace').waitFor();
  };
  const openOptions = async () => {
    await opener.click();
    await options.waitFor();
  };
  const closeOptions = async () => {
    await opener.click();
    await options.waitFor({ state: 'hidden' });
  };
  const checked = async (name, on) => {
    await toggle(name).and(page.locator(`[aria-checked="${on}"]`)).waitFor();
  };
  const setNumber = async (locator, value) => {
    await locator.fill(String(value));
    await locator.press('Enter');
  };
  const activeFrame = async number => {
    const cell = id(`pam-timeline-frame-${number}`).and(page.locator('[aria-pressed="true"]'));
    await cell.waitFor();
    await text(counter, `${number}/${frameCount}`).waitFor();
    await page.waitForFunction(index => {
      const rail = document.querySelector('[data-testid="pam-timeline"]')?.getBoundingClientRect();
      const frame = document.querySelector(`[data-testid="pam-timeline-frame-${index}"]`)?.getBoundingClientRect();
      return rail && frame && frame.left >= rail.left - 1 && frame.right <= rail.right + 1;
    }, number);
  };
  const load = async name => {
    await id('pam-workspace').evaluate((target, [document, filename]) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([JSON.stringify(document)], filename, { type: 'application/json' }));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, [fixture, name]);
    await tab(name).waitFor();
  };
  const pressTimeline = async key => {
    await timeline.focus();
    await page.keyboard.press(key);
  };
  const cardHeight = expected => page.waitForFunction(height => {
    const rect = document.querySelector('[data-testid="pam-timeline-card"]')?.getBoundingClientRect();
    return rect && Math.abs(rect.height - height) <= 2;
  }, expected);
  const stored = () => page.evaluate(([key, oldKey]) => [
    JSON.parse(localStorage.getItem(key)), JSON.parse(localStorage.getItem(oldKey)),
    localStorage.getItem('lawnforge-locale'),
  ], [currentKey, legacyKey]);

  await page.addInitScript(([key, source]) => {
    if (!sessionStorage.getItem('pam-legacy-fixture')) {
      localStorage.setItem(key, JSON.stringify(source));
      localStorage.setItem('lawnforge-locale', 'en-US');
      sessionStorage.setItem('pam-legacy-fixture', '1');
    }
  }, [legacyKey, legacy]);
  await page.goto(url);
  await ready();
  const filename = 'long-timeline.pam.json';
  await load(filename);
  await activeFrame(frameCount);
  await cardHeight(167);
  await text(id('pam-timeline-name'), fixture.main_sprite.name).waitFor();
  assert.equal(await options.isVisible(), false, 'playback options do not take up stage space');
  const hint = id('lawnforge-tooltip');
  await opener.hover();
  await hint.waitFor();
  await openOptions();
  await hint.waitFor({ state: 'hidden' });
  await fps.hover();
  await opener.hover();
  // Re-entering the trigger used to draw its hint over the open settings.
  // Observe beyond the 500 ms hover delay, including under reduced motion.
  await page.waitForTimeout(750);
  assert.equal(await hint.count(), 0, 'playback settings suppress their own tooltip while open');
  await checked('pam-loop-toggle', false);
  await checked('pam-reverse-toggle', true);
  await checked('pam-autoplay-toggle', false);
  await checked('pam-keep-speed-toggle', true);
  await checked('pam-stage-boundary-toggle', false);
  assert.equal(await fps.inputValue(), '7');
  assert.deepEqual(await stored(), [null, legacy, 'en-US'], 'loading old settings does not rewrite them');
  await closeOptions();

  await pressTimeline('Home');
  await activeFrame(1);
  await id('pam-frame-keyframe-1').waitFor();
  await id('pam-frame-event-1').waitFor();
  const begin = input('pam-frame-range-begin');
  await setNumber(begin, 72);
  await activeFrame(73);
  await id('pam-frame-event-73').waitFor();
  assert.match(await id('pam-timeline-frame-73').getAttribute('aria-description'), /midpoint/);
  await setNumber(begin, 0);
  await pressTimeline('ArrowRight');
  await activeFrame(74);
  await id('pam-timeline-frame-73').click();
  await activeFrame(73);
  await pressTimeline('End');
  await activeFrame(frameCount);

  // The sibling has the same frame count; the virtual rail still needs
  // to change its scroll offset and slot contents when the tab changes.
  const sibling = 'sibling-timeline.pam.json';
  await load(sibling);
  await pressTimeline('Home');
  await activeFrame(1);
  await tab(filename).click();
  await activeFrame(frameCount);
  await tab(sibling).click();
  await activeFrame(1);

  // Dragging an inactive file is an ordering edit, not a document switch.
  const tabOrder = expected => page.waitForFunction(names => {
    const tabs = document.querySelectorAll('[data-testid="pam-tab-strip"] [role="tab"]');
    return tabs.length === names.length && names.every((name, index) =>
      tabs[index].getAttribute('aria-label') === name);
  }, expected);
  const activeTab = name => tab(name).and(page.locator('[aria-selected="true"]'));
  const [source, destination] = await Promise.all([tab(filename).boundingBox(), tab(sibling).boundingBox()]);
  assert.ok(source && destination);
  const x = source.x + source.width / 2;
  const y = source.y + source.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 13, y, { steps: 3 });
  await page.mouse.move(destination.x + destination.width * 0.85, y, { steps: 16 });
  await id('pam-tab-insertion-marker').waitFor();
  await page.mouse.up();
  await id('pam-tab-insertion-marker').waitFor({ state: 'hidden' });
  await tabOrder([sibling, filename]);
  await activeTab(sibling).waitFor();
  await activeFrame(1);
  await activeTab(sibling).press('Alt+Shift+ArrowRight');
  await tabOrder([filename, sibling]);
  await activeTab(sibling).waitFor();
  await tab(filename).click();
  await activeFrame(frameCount);
  await tab(sibling).click();
  await activeFrame(1);

  await openOptions();
  await toggle('pam-loop-toggle').click();
  await toggle('pam-autoplay-toggle').click();
  await toggle('pam-stage-boundary-toggle').click();
  await setNumber(fps, 9);
  await checked('pam-autoplay-toggle', true);
  await page.waitForFunction(key => JSON.parse(localStorage.getItem(key))?.speed_fps === 9, currentKey);
  const edited = { loop_playback: true, reverse: true, autoplay: true, keep_speed: true, boundary: true, speed_fps: 9 };
  assert.deepEqual(await stored(), [edited, legacy, 'en-US']);

  await page.reload();
  await ready();
  await id('pam-new').click();
  await playing(false).waitFor();
  await openOptions();
  assert.equal(await fps.inputValue(), '9');
  await checked('pam-autoplay-toggle', true);
  await checked('pam-stage-boundary-toggle', true);
  await closeOptions();
  await id('pam-insert-frame').click();
  await text(counter, '2/2').waitFor();
  // A blank document is paused even if real loads autoplay.
  await page.waitForTimeout(400);
  assert.equal(await counter.innerText(), '2/2');
  await load('autoplay.pam.json');
  await playing(true).waitFor();
  await page.waitForFunction(total => {
    const value = document.querySelector('[data-testid="pam-frame-number"]')?.textContent;
    const match = value?.match(/^(\d+)\/(\d+)$/);
    return Number(match?.[2]) === total && Number(match[1]) < total;
  }, frameCount);
  await id('pam-play').click();
  await playing(false).waitFor();

  // File actions stay pinned with accessible names when the transport wraps.
  for (const [width, timelineHeight, stageHeight] of [[640, 167, 372], [390, 210, 341]]) {
    await page.setViewportSize({ width, height: 844 });
    await cardHeight(timelineHeight);
    await page.waitForFunction(([width, h]) => {
      const stage = document.querySelector('[data-testid="pam-stage"]')?.getBoundingClientRect();
      const save = document.querySelector('[data-testid="pam-save"]');
      const sprites = document.querySelector('[data-testid="pam-sprites-export"]');
      return stage && Math.abs(stage.height - h) <= 2 && Math.abs(stage.x - 6) <= 1
        && Math.abs(stage.width - (width - 12)) <= 1
        && save?.getAttribute('aria-label') === 'Save PAM' && save.closest('[data-testid="pam-tab-strip"]')
        && save.getBoundingClientRect().right <= width - 6
        && sprites?.getAttribute('aria-label') && sprites.closest('[data-testid="pam-tab-strip"]')
        && sprites.getBoundingClientRect().right < save.getBoundingClientRect().left;
    }, [width, stageHeight]);
  }
  await openOptions();
  const [button, panel] = await Promise.all([opener.boundingBox(), options.boundingBox()]);
  assert.ok(button && panel && panel.y + panel.height <= button.y + 1 && panel.x >= 0 && panel.x + panel.width <= 391,
    'compact options open above the timeline within the viewport');
  assert.equal(await fps.inputValue(), '9');
  await toggle('pam-keep-speed-toggle').click();
  await checked('pam-keep-speed-toggle', false);
  assert.deepEqual(await stored(), [{ ...edited, keep_speed: false, speed_fps: null }, legacy, 'en-US']);
  await closeOptions();

  // The previous app takes priority over the standalone editor's 7 fps.
  const previous = { ...edited, speed_fps: 24 };
  await page.evaluate(([current, old, value]) => {
    localStorage.removeItem(current);
    localStorage.setItem(old, JSON.stringify(value));
  }, [currentKey, previousKey, previous]);
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.reload();
  await ready();
  await id('pam-new').click();
  await openOptions();
  assert.equal(await fps.inputValue(), '24');
  assert.deepEqual(await stored(), [null, legacy, 'en-US']);
  await setNumber(fps, 15);
  await page.waitForFunction(key => JSON.parse(localStorage.getItem(key))?.speed_fps === 15, currentKey);
  assert.deepEqual(await page.evaluate(key => JSON.parse(localStorage.getItem(key)), previousKey), previous);
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_ENGINE && process.env.NSH_TEST_ENGINE !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
    try {
      const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US' });
      const errors = [];
      page.on('pageerror', error => errors.push(String(error)));
      page.on('console', message => { if (/panicked at/.test(message.text())) errors.push(message.text()); });
      await emptyLayout(page);
      await exercise(page);
      assert.deepEqual(errors, []);
      console.log(`${engine.name()}: PAM responsive launch screen, virtual timeline, tab drag and keyboard order, playback options and legacy preferences passed`);
      await page.close();
      await checkTransportChrome(browser, 1440, 'dark');
      await checkTransportChrome(browser, 390, 'light');
      console.log(`${engine.name()}: PAM transport appearance, frame stepping, and focused keyboard play/pause passed`);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
