// Verify long timelines and persisted playback behavior against a packaged app.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const currentKey = 'ed1ths-pvz-toolkit.pam-playback.v1';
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
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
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
    localStorage.getItem('ed1ths-pvz-toolkit-locale'),
  ], [currentKey, legacyKey]);

  await page.addInitScript(([key, source]) => {
    if (!sessionStorage.getItem('pam-legacy-fixture')) {
      localStorage.setItem(key, JSON.stringify(source));
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      sessionStorage.setItem('pam-legacy-fixture', '1');
    }
  }, [legacyKey, legacy]);
  await page.goto(url);
  await ready();
  const filename = 'long-timeline.pam.json';
  await load(filename);
  await activeFrame(frameCount);
  await cardHeight(148);
  await text(id('pam-timeline-name'), fixture.main_sprite.name).waitFor();
  assert.equal(await options.isVisible(), false, 'playback options do not take up stage space');
  await openOptions();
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

  // The old workspace wraps transport only at the 480 px breakpoint:
  // 640 px gets one row, and 390 px keeps the visible Save PAM caption.
  for (const [width, timelineHeight, stageHeight] of [[640, 148, 436], [390, 182, 402]]) {
    await page.setViewportSize({ width, height: 844 });
    await cardHeight(timelineHeight);
    await page.waitForFunction(([width, h]) => {
      const stage = document.querySelector('[data-testid="pam-stage"]')?.getBoundingClientRect();
      const save = document.querySelector('[data-testid="pam-save"]');
      const sprites = document.querySelector('[data-testid="pam-sprites-export"]');
      return stage && Math.abs(stage.height - h) <= 2 && Math.abs(stage.x - 7) <= 1
        && Math.abs(stage.width - (width - 14)) <= 1
        && save?.textContent.trim() === 'Save PAM'
        && Boolean(sprites?.textContent.trim()) === (width > 480)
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
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_ENGINE && process.env.NSH_TEST_ENGINE !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium ? {
      ...(process.env.PLAYWRIGHT_CHROMIUM_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
      args: ['--enable-unsafe-webgpu', ...(process.platform === 'linux' && process.env.LIBGL_ALWAYS_SOFTWARE === '1'
        ? ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] : [])],
    } : {});
    try {
      const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US' });
      const errors = [];
      page.on('pageerror', error => errors.push(String(error)));
      page.on('console', message => { if (/panicked at/.test(message.text())) errors.push(message.text()); });
      await exercise(page);
      assert.deepEqual(errors, []);
      console.log(`${engine.name()}: PAM virtual timeline, tab drag and keyboard order, responsive stage, playback options and legacy preferences passed`);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
