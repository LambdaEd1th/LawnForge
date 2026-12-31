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
    const initial = new Map(Object.values(selectors).map(key => [key, document.querySelector(key)]));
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
      return { x, y, width, height, opacity, visible, retained: initial.get(selector) === node };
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

// Layout follows the dock only on wide screens. A compact overlay, a
// breakpoint switch or reduced motion must never leave half a layout.
function checkLayout(frames, endpoints, keys, name, animate = false) {
  const positions = new Set();
  const direction = Math.sign(frames.at(-1).content.x - frames[0].content.x);
  let previous = frames[0].content.x;
  for (const frame of frames) {
    for (const key of keys) {
      assert.ok(painted(frame[key]) && frame[key].retained, name + ': keep ' + key + ' mounted');
    }
    if (!animate) {
      const complete = endpoints.some(end => keys.every(key =>
        ['x', 'y', 'width', 'height'].every(field => near(frame[key][field], end[key][field]))));
      assert.ok(complete, name + ': mixed or intermediate layout ' + JSON.stringify(frame));
      continue;
    }

    const { panel, content, customize } = frame;
    const right = content.x + content.width;
    const start = frames[0].content;
    assert.ok(near(right, start.x + start.width), name + ': fixed right edge');
    assert.ok(near(content.y, start.y) && near(content.height, start.height), name + ': fixed height');
    // Only the panel can spring past its destination.
    const x = Math.max(12, Math.min(280, panel.x + panel.width + 12));
    assert.ok(near(content.x, x), name + ': drawer and content out of sync ' + JSON.stringify(frame));
    if (between(content.x, 12, 280)) positions.add(content.x);
    assert.ok((content.x - previous) * direction >= -1, name + ': content bounced');
    previous = content.x;
    if (customize) {
      const board = Math.min(content.width - 40, 1312);
      const edge = content.x + (content.width + board) / 2 - 16;
      assert.ok(near(customize.x + customize.width, edge), name + ': Quick Access detached');
    }
  }
  if (animate && direction) {
    assert.ok(positions.size >= 3, name + ': expected continuous workspace movement');
  }
}

async function sidebar(page, compact, reduced) {
  const animate = !compact && !reduced;
  const toggle = page.getByTestId('lawnforge-nav-toggle');
  const panels = { panel: testId('lawnforge-sidebar'), content: testId('lawnforge-content') };
  if (compact) panels.scrim = testId('lawnforge-nav-backdrop');
  else panels.customize = testId('lawnforge-customize');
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
    const initial = await watch(page, panels, () => toggle.click(), closed, 'initial desktop sidebar close');
    checkLayout(initial, [initial[0], initial.at(-1)], ['content', 'customize'], 'initial sidebar close', animate);
  }
  const opening = await watch(page, panels, () => toggle.click(), opened, 'sidebar open');
  sliding(opening, opening.at(-1).panel, 'sidebar open', reduced);
  const endpoints = [opening[0], opening.at(-1)];
  const keys = compact ? ['content'] : ['content', 'customize'];
  checkLayout(opening, endpoints, keys, 'sidebar open', animate);
  if (compact) {
    fading(opening, 'scrim', 'narrow sidebar scrim open', reduced);
    await focus(page, 'lawnforge-nav-home');
  }

  const close = compact ? () => page.keyboard.press('Escape') : () => toggle.click();
  if (!reduced) {
    // Reopen before waiting for the exit animation to settle. The previous
    // completion must not hide the new panel or its compact backdrop.
    const reversed = await watch(page, panels, async () => {
      await close();
      await page.locator(`${testId('lawnforge-nav-toggle')}[aria-expanded="false"]`).waitFor();
      if (animate) {
        await page.waitForFunction(() =>
          document.querySelector('[data-testid="lawnforge-content"]').getBoundingClientRect().x < 245);
      }
      await toggle.click();
    }, opened, 'sidebar reopened during exit');
    checkLayout(reversed, endpoints, keys, 'sidebar reversal', animate);
    if (compact) await focus(page, 'lawnforge-nav-home');
  }
  const closing = await watch(page, panels, close, closed, 'sidebar close');
  sliding(closing, closing[0].panel, 'sidebar close', reduced);
  checkLayout(closing, endpoints, keys, 'sidebar close', animate);
  if (compact) {
    fading(closing, 'scrim', 'narrow sidebar scrim close', reduced);
    await focus(page, 'lawnforge-nav-toggle');
  }
}

// Create a local document so this suite needs no external fixtures.
async function archiveDrawer(page, reduced) {
  const id = name => page.getByTestId(name);
  await id('lawnforge-home-workspace-card-dzip').click();
  await id('archive-new').click();
  await id('archive-inspector').waitFor();
  const controls = {
    content: testId('lawnforge-content'), save: testId('archive-quick-save'),
    folders: testId('archive-directories'), table: testId('archive-file-table'),
    inspector: testId('archive-inspector'), search: testId('archive-search'),
  };
  const selectors = { ...controls, panel: testId('lawnforge-sidebar') };
  const toggle = () => id('lawnforge-nav-toggle').click();
  const opening = await watch(page, selectors, toggle, { panel: { x: 12 }, content: { x: 280 } }, 'archive open');
  const closing = await watch(page, selectors, toggle, { panel: 'gone', content: { x: 12 } }, 'archive close');
  const endpoints = [opening[0], opening.at(-1)];
  sliding(opening, opening.at(-1).panel, 'archive open', reduced);
  checkLayout(opening, endpoints, Object.keys(controls), 'archive drawer open', !reduced);
  checkLayout(closing, endpoints, Object.keys(controls), 'archive drawer close', !reduced);
  for (const { save, folders, table, inspector } of [...opening, ...closing]) {
    assert.ok(near(save.x, endpoints[0].save.x), 'Save remains right aligned');
    assert.ok(near(folders.x + folders.width + 12, table.x), 'folders divider');
    assert.ok(near(table.x + table.width + 12, inspector.x), 'inspector divider');
    assert.ok(near(inspector.x + inspector.width, page.viewportSize().width - 22), 'inspector stays inside its card');
  }

  // Crossing the breakpoint restores the default for that layout.
  for (const width of [1200, 1201, 1200]) {
    const docked = width > 1200;
    const target = {
      content: { x: docked ? 280 : 0, width: docked ? width - 292 : width },
      panel: docked ? { x: 12 } : 'gone',
    };
    const resize = await watch(page, selectors, () => page.setViewportSize({ width, height: 960 }),
      target, 'archive resize ' + width);
    checkLayout(resize, [resize[0], resize.at(-1)], Object.keys(controls), 'archive resize ' + width);
  }
}

// A sliding drawer can also cross an editor's own dock breakpoint.
// The document area should interpolate between the two resting
// layouts even when a pane enters or leaves the row.
async function editorDocks(page) {
  const id = name => page.getByTestId(name);
  const toggle = () => id('lawnforge-nav-toggle').click();
  for (const [tool, width, documentId, panelId] of [
    ['pam', 1440, 'pam-stage-card', 'pam-scenes'],
    ['rton', 1201, 'rton-code-editor-1', 'rton-inspector-dock'],
    ['newton', 1201, 'newton-records', 'newton-inspector'],
  ]) {
    await page.setViewportSize({ width, height: 960 });
    await page.waitForFunction(width =>
      document.querySelector('[data-testid="lawnforge-content"]').getBoundingClientRect().right === width - 12, width);
    if (await id('lawnforge-nav-toggle').getAttribute('aria-expanded') === 'false') await toggle();
    await id('lawnforge-nav-' + tool).click();
    await id('lawnforge-sidebar').waitFor({ state: 'hidden' });
    if (tool === 'rton') await id('rton-view-json').click();
    await id(tool + '-new').click();
    await id(documentId).waitFor();
    await id(panelId).waitFor();
    if (tool === 'rton' && !await id('rton-file-dock').isVisible()) {
      await id('rton-toggle-files').click();
      await id('rton-file-dock').waitFor();
    }
    const selectors = {
      content: testId('lawnforge-content'), panel: testId('lawnforge-sidebar'),
      document: testId(documentId), dock: testId(panelId),
    };
    if (tool === 'rton') {
      selectors.formats = testId('rton-format-strip');
      selectors.undo = testId('rton-history-undo');
    }
    const open = { content: { x: 280 }, panel: { x: 12 }, dock: 'gone' };
    const closed = { content: { x: 12 }, panel: 'gone', dock: {} };
    const entering = await watch(page, selectors, toggle, open, tool + ' open');
    const leaving = await watch(page, selectors, toggle, closed, tool + ' close');
    const ends = [entering[0], entering.at(-1)];
    for (const frames of [entering, leaving]) {
      // NEWTON swaps the entire board for its scrollable tablet layout.
      const retained = tool === 'newton' ? ['content'] : ['content', 'document'];
      if (tool === 'rton') retained.push('formats', 'undo');
      checkLayout(frames, ends, retained, tool, true);
      if (tool === 'rton') {
        const start = ends[0].formats.x;
        const end = ends[1].formats.x;
        const positions = new Set(frames.map(frame => frame.formats.x).filter(x => between(x, start, end)));
        assert.ok(positions.size >= 3, 'format buttons should slide as the title disappears');
        assert.ok(frames.every(frame => near(frame.undo.x, ends[0].undo.x)), 'keep editing actions right aligned');
      }
      for (const frame of frames) {
        assert.ok(painted(frame.document), tool + ' document disappeared');
        const t = (frame.content.x - ends[0].content.x) / (ends[1].content.x - ends[0].content.x);
        for (const key of ['x', 'y', 'width', 'height']) {
          const expected = (1 - t) * ends[0].document[key] + t * ends[1].document[key];
          assert.ok(near(frame.document[key], expected, 2), tool + ' document ' + key + ' expected ' + expected + ' in ' + JSON.stringify(frame));
        }
      }
    }
  }
}

// The clock is paused after withMotionPage. Skip a few paints to reproduce
// an expensive first layout, then check both the catch-up and the deadline.
async function delayedFrame(page) {
  const content = page.getByTestId('lawnforge-content');
  const position = async () => (await content.boundingBox()).x;
  const toggle = await page.getByTestId('lawnforge-nav-toggle').boundingBox();
  assert.equal(await position(), 12);
  await page.mouse.click(toggle.x + toggle.width / 2, toggle.y + toggle.height / 2);
  await page.clock.runFor(16);
  const first = await position();
  await page.clock.fastForward(96);
  const late = await position();
  await page.clock.runFor(16);
  const next = await position();
  assert.ok(late >= first && next > late, 'continue moving after a delayed frame');
  assert.ok(Math.max(late - first, next - late) < 268 / 3, 'avoid jumping across most of the drawer');
  await page.clock.runFor(320);
  assert.equal(await position(), 280, 'catch up by the end of the slide');
}

async function settings(page, reduced) {
  const panels = { panel: testId('lawnforge-settings'), scrim: testId('lawnforge-settings-backdrop') };
  const opening = await watch(page, panels, () => page.getByTestId('lawnforge-settings-open').click(),
    { panel: { x: 340, width: 760 }, scrim: {} }, 'settings open');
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
            if (!compact) {
              await settings(page, reduced);
              await archiveDrawer(page, reduced);
              if (!reduced) await editorDocks(page);
            }
          });
          if (!compact && !reduced) await delayedFrame(page);
          assert.deepEqual(errors, []);
          console.log(`${scenario}: sidebar and shell motion passed`);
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
