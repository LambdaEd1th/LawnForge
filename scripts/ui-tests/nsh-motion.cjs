// Observe painted poses, not just whether a component declares a transition.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { withMotionPage } = require('./motion-page.cjs');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the served NSH Web package');

const testId = name => `[data-testid="${name}"]`;
const near = (a, b, tolerance = 1) => Math.abs(a - b) <= tolerance;
const painted = pose => pose?.visible && pose.opacity > .005;
const partial = pose => painted(pose) && pose.opacity < .98;
const between = (value, a, b) => value > Math.min(a, b) + 2 && value < Math.max(a, b) - 2;

// Record before acting, so a fast first frame is observable. End on stable
// visual poses instead of asserting on fixed millisecond offsets.
async function watch(page, selectors, action, target, name) {
  await page.evaluate(selectors => {
    function sample(selector) {
      const node = document.querySelector(selector);
      if (!node) return null;
      const rect = node.getBoundingClientRect();
      let opacity = 1;
      let visible = rect.width > 0 && rect.height > 0;
      for (let current = node; current; current = current.parentElement) {
        const css = getComputedStyle(current);
        visible &&= css.visibility === 'visible' && css.display !== 'none';
        opacity *= Number(css.opacity);
      }
      const { x, y, width, height } = rect;
      return { x, y, width, height, opacity, visible };
    }

    const frames = [];
    let frame;
    const record = () => {
      frames.push(Object.fromEntries(Object.entries(selectors).map(([key, selector]) => [key, sample(selector)])));
      frame = requestAnimationFrame(record);
    };
    window.__lawnforgeMotionProbe = { frames, stop: () => cancelAnimationFrame(frame) };
    record();
  }, selectors);

  try {
    await action();
    await page.waitForFunction(target => {
      const close = (a, b, tolerance) => Math.abs(a - b) <= tolerance;
      const frames = window.__lawnforgeMotionProbe.frames.slice(-4);
      if (frames.length !== 4) return false;
      return Object.entries(target).every(([key, expected]) => frames.every(frame => {
        const pose = frame[key];
        const shown = pose?.visible && pose.opacity > .005;
        if (expected === 'gone') return !shown;
        if (!shown || pose.opacity < .995) return false;
        if (expected.x !== undefined && !close(pose.x, expected.x, 1)) return false;
        if (expected.width !== undefined && !close(pose.width, expected.width, 1)) return false;
        const first = frames[0][key];
        return ['x', 'y', 'width', 'height'].every(field => close(pose[field], first[field], .1));
      }));
    }, target);
  } catch (error) {
    const recent = await page.evaluate(() => window.__lawnforgeMotionProbe.frames.slice(-2));
    throw new Error(`${name} did not reach its expected visual state: ${JSON.stringify(recent)}`, { cause: error });
  } finally {
    await page.evaluate(() => window.__lawnforgeMotionProbe.stop());
  }
  return page.evaluate(() => window.__lawnforgeMotionProbe.frames);
}

function sliding(frames, open, name, reduced) {
  const shown = frames.map(frame => frame.panel).filter(painted);
  if (reduced) {
    assert.ok(shown.every(pose => near(pose.x, open.x) && !partial(pose)),
      `${name}: reduced motion must not interpolate position or opacity`);
  } else {
    assert.ok(shown.some(pose => partial(pose) && between(pose.x, open.x - open.width - 24, open.x)),
      `${name}: expected an actual intermediate slide-and-fade frame`);
  }
}

function fading(frames, key, name, reduced) {
  const inBetween = frames.some(frame => partial(frame[key]));
  assert.equal(inBetween, !reduced, `${name}: ${reduced ? 'no' : 'a real'} opacity transition`);
}

async function focus(page, id) {
  await page.waitForFunction(id => document.activeElement?.getAttribute('data-testid') === id, id);
}

async function sidebar(page, compact, reduced) {
  const toggle = page.getByTestId('lawnforge-nav-toggle');
  const panels = { panel: testId('lawnforge-sidebar') };
  if (compact) panels.scrim = testId('lawnforge-nav-backdrop');
  else panels.content = testId('lawnforge-content');
  const closed = { panel: 'gone', ...(compact ? { scrim: 'gone' } : { content: { x: 12 } }) };
  const opened = {
    panel: { x: 12, width: compact ? 280 : 256 },
    ...(compact ? { scrim: {} } : { content: { x: 280 } }),
  };

  // Desktop opens the dock initially, whereas compact navigation is a modal.
  await page.waitForFunction(({ selector, compact }) =>
    document.querySelector(selector)?.getAttribute('aria-expanded') === String(!compact),
  { selector: testId('lawnforge-nav-toggle'), compact });
  if (!compact) {
    await watch(page, panels, () => toggle.click(), closed, 'initial desktop sidebar close');
  }
  const opening = await watch(page, panels, () => toggle.click(), opened, 'sidebar open');
  sliding(opening, opening.at(-1).panel, 'sidebar open', reduced);
  if (compact) {
    fading(opening, 'scrim', 'narrow sidebar scrim open', reduced);
    await focus(page, 'lawnforge-nav-home');
  } else {
    assert.equal(opening.some(f => painted(f.content) && between(f.content.x, 12, 280)), !reduced,
      'desktop content makes room for the sidebar only with intermediate poses when motion is enabled');
  }

  const close = compact ? () => page.keyboard.press('Escape') : () => toggle.click();
  if (!reduced) {
    // Reopen before waiting for the exit animation to settle. The previous
    // completion must not hide the new panel or its compact backdrop.
    await watch(page, panels, async () => {
      await close();
      await page.locator(`${testId('lawnforge-nav-toggle')}[aria-expanded="false"]`).waitFor();
      await toggle.click();
    }, opened, 'sidebar reopened during exit');
    if (compact) await focus(page, 'lawnforge-nav-home');
  }
  const closing = await watch(page, panels, close, closed, 'sidebar close');
  sliding(closing, closing[0].panel, 'sidebar close', reduced);
  if (compact) {
    fading(closing, 'scrim', 'narrow sidebar scrim close', reduced);
    await focus(page, 'lawnforge-nav-toggle');
  }
}

async function toolDrawer(page, compact, reduced) {
  const handleSelector = `${testId('rsb-workspace')} ${testId('tool-drawer-handle')}`;
  const panels = { panel: testId('tool-drawer-panel'), handle: handleSelector };
  if (compact) panels.scrim = testId('tool-drawer-backdrop');
  const closed = { panel: 'gone', handle: { x: 0 }, ...(compact && { scrim: 'gone' }) };
  const opened = compact
    ? { panel: { x: 12, width: 366 }, scrim: {} }
    : { panel: { x: 12, width: 320 }, handle: { x: 332 } };

  await page.getByTestId('lawnforge-nav-toggle').click();
  await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RSB Archive', exact: true }).click();
  await watch(page, panels, async () => {}, closed, 'RSB starts with a closed tool drawer');

  const opening = await watch(page, panels, () => page.locator(handleSelector).click(), opened, 'tool drawer open');
  sliding(opening, opening.at(-1).panel, 'tool drawer open', reduced);
  if (!compact) {
    assert.equal(opening.some(f => painted(f.handle) && between(f.handle.x, 0, 332)), !reduced,
      'desktop handle moves with the drawer only when motion is enabled');
  } else {
    fading(opening, 'scrim', 'legacy tool drawer scrim opens immediately', true);
    await focus(page, 'tool-drawer-close');
  }

  await page.getByTestId('tool-drawer-close').focus();
  const closing = await watch(page, panels, () => page.keyboard.press('Escape'), closed, 'tool drawer close');
  sliding(closing, closing[0].panel, 'tool drawer close', reduced);
  if (compact) fading(closing, 'scrim', 'legacy tool drawer scrim closes immediately', true);
  await focus(page, 'tool-drawer-handle');
}

async function settings(page, reduced) {
  const panels = { panel: testId('lawnforge-settings'), scrim: testId('lawnforge-settings-backdrop') };
  const opening = await watch(page, panels, () => page.getByTestId('lawnforge-settings-open').click(),
    { panel: { x: 496, width: 448 }, scrim: {} }, 'settings open');
  const end = opening.at(-1).panel;
  fading(opening, 'panel', 'settings panel entry', reduced);
  fading(opening, 'scrim', 'settings scrim entry', reduced);
  assert.equal(opening.some(({ panel }) => painted(panel) && panel.y > end.y + 2
    && panel.width < end.width - 2), !reduced, 'settings enters with upward movement and scale');
  await focus(page, 'lawnforge-settings-close');
  const closing = await watch(page, panels, () => page.keyboard.press('Escape'),
    { panel: 'gone', scrim: 'gone' }, 'settings close');
  // The old Settings dialog only animates its entrance; it never fades out.
  fading(closing, 'panel', 'settings close', true);
  fading(closing, 'scrim', 'settings scrim close', true);
  await focus(page, 'lawnforge-settings-open');
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    for (const reduced of [false, true]) {
      for (const compact of [false, true]) {
        const scenario = `${engine.name()} ${compact ? 'narrow' : 'wide'}, ${reduced ? 'reduced' : 'normal'} motion`;
        const page = await browser.newPage({
          viewport: compact ? { width: 390, height: 844 } : { width: 1440, height: 960 },
          colorScheme: 'light', locale: 'en-US', reducedMotion: reduced ? 'reduce' : 'no-preference',
        });
        const errors = [];
        page.on('pageerror', error => errors.push(String(error)));
        try {
          page.setDefaultTimeout(10_000);
          await withMotionPage(page, url, async () => {
            await sidebar(page, compact, reduced);
            await toolDrawer(page, compact, reduced);
            if (!compact) await settings(page, reduced);
          });
          assert.deepEqual(errors, []);
          console.log(`${scenario}: shell and tool drawer passed`);
        } catch (error) {
          const report = errors.length ? ` (browser errors: ${errors.join('; ')})` : '';
          throw new Error(`Motion parity failed in ${scenario}${report}`, { cause: error });
        } finally {
          await page.close();
        }
      }
    }
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name());
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await check(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
