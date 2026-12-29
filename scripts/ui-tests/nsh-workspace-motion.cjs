// Observe both compositor movement and the lifetime of the document below it.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');
const { withMotionPage } = require('./motion-page.cjs');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the served NSH Web package');

const intermediate = pose => pose && pose.opacity > .005 && pose.opacity < .98;

async function watch(page, ids, action, gone = false) {
  await page.evaluate(ids => {
    function pose(id) {
      const element = document.querySelector(`[data-testid="${id}"]`);
      if (!element) return null;
      const css = getComputedStyle(element);
      const transform = new DOMMatrixReadOnly(css.transform === 'none' ? undefined : css.transform);
      return { opacity: Number(css.opacity), x: transform.m41, y: transform.m42, scale: transform.m11 };
    }
    const frames = [];
    let raf;
    function record() {
      frames.push(Object.fromEntries(Object.entries(ids).map(([key, id]) => [key, pose(id)])));
      raf = requestAnimationFrame(record);
    }
    window.__workspaceMotion = { frames, stop: () => cancelAnimationFrame(raf) };
    record();
  }, ids);
  try {
    await action();
    await page.waitForFunction(gone => {
      const recent = window.__workspaceMotion.frames.slice(-4);
      return recent.length === 4 && recent.every(({ panel, scrim, layer }) => gone
        ? !panel && !scrim && !layer
        : panel?.opacity > .995 && (!scrim || scrim.opacity > .995) && (!layer || layer.opacity > .995)
          && Math.abs(panel.x) < .1 && Math.abs(panel.y) < .1 && Math.abs(panel.scale - 1) < .001);
    }, gone);
    return await page.evaluate(() => window.__workspaceMotion.frames);
  } catch (error) {
    const frames = await page.evaluate(() => window.__workspaceMotion.frames.slice(-4));
    throw new Error(`${ids.panel} did not ${gone ? 'close' : 'settle'}: ${JSON.stringify(frames)}`, { cause: error });
  } finally {
    await page.evaluate(() => window.__workspaceMotion.stop());
  }
}

function entrance(frames, axis, direction, reduced, name) {
  const fades = frames.some(({ panel }) => intermediate(panel));
  const visible = frames.map(frame => frame.panel).filter(panel => panel?.opacity > .005);
  const moves = visible.some(panel => panel[axis] * direction > 2 && panel.scale < .998);
  assert.equal(fades, !reduced, `${name}: intermediate panel opacity`);
  assert.equal(moves, !reduced, `${name}: visible ${axis} movement and scale ${JSON.stringify(visible.slice(0, 3))}`);
}

async function exercise(page, compact, reduced) {
  const id = name => page.getByTestId(name);
  const button = (scope, name) => scope.getByRole('button', { name, exact: true });
  const openTool = async title => {
    const toggle = id('lawnforge-nav-toggle');
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await button(id('lawnforge-sidebar'), title).click();
  };
  const sheet = async (trigger, panel, scrim, dismiss, desktopDirection) => {
    const entering = await watch(page, { panel, scrim }, () => trigger.click());
    entrance(entering, compact ? 'y' : 'x', compact ? 1 : desktopDirection, reduced, panel);
    assert.equal(entering.some(frame => intermediate(frame.scrim)), !reduced, `${panel}: scrim entrance fade`);
    const exiting = await watch(page, { panel, scrim }, dismiss, true);
    assert.ok(!exiting.some(frame => intermediate(frame.panel) || intermediate(frame.scrim)),
      `${panel}: legacy context sheets dismiss without a fade-out`);
  };

  await openTool('PAM Editor');
  await id('pam-new').click();
  if (compact) await id('pam-properties-toggle').click();
  const segment = id('pam-fields-frame');
  const shape = (radius, pressed) => page.waitForFunction(({ radius, pressed }) => {
    const node = document.querySelector('[data-testid="pam-fields-frame"]');
    if (node?.getAttribute('aria-pressed') !== String(pressed)) return false;
    const style = getComputedStyle(node);
    return style.borderTopLeftRadius === radius && style.borderBottomRightRadius === radius;
  }, { radius, pressed });
  await segment.hover();
  await shape('8px', false);
  const duration = await segment.evaluate(el => parseFloat(getComputedStyle(el).transitionDuration));
  assert.equal(duration > 0, !reduced, 'reduced motion keeps the shape change instantaneous');
  await page.mouse.down();
  try {
    await shape('4px', false);
  } finally {
    await page.mouse.up();
  }
  await shape('17px', true);
  if (compact) await id('pam-close-properties').click();
  if (!compact) {
    // The side sheets take over when the desktop resource panel no longer fits.
    await page.setViewportSize({ width: 960, height: 960 });
    await id('pam-choose-clip').waitFor();
  }
  for (const [kind, direction] of [['images', -1], ['sprites', 1]]) {
    await sheet(id('pam-quick-' + kind), `pam-${kind}-sheet`, 'pam-resource-backdrop',
      () => id(`pam-${kind}-close`).click(), direction);
  }

  await openTool('RTON Editor');
  await id('rton-new-menu').click();
  await id('rton-new-json').click();
  await id('rton-new-json').waitFor({ state: 'detached' });
  if (!compact) {
    await page.setViewportSize({ width: 960, height: 960 });
    await id('rton-inspector-dock').waitFor({ state: 'hidden' });
  }
  await sheet(id('rton-toggle-files'), 'rton-file-sheet', 'rton-file-sheet-backdrop',
    () => page.keyboard.press('Escape'), -1);
  const tab = id('rton-tab-1');
  const editor = id('rton-code-editor-1');
  await editor.click({ position: { x: 48, y: 13 } });
  await page.keyboard.press('End');
  await page.keyboard.insertText(' ');
  await sheet(id('rton-toggle-outline'), 'rton-inspector-sheet', 'rton-inspector-backdrop',
    () => id('rton-close-index').click(), 1);

  if (!compact) await page.setViewportSize({ width: 1440, height: 960 });
  const dialog = { panel: 'rton-unsaved-dialog', layer: 'rton-unsaved-layer', tab: 'rton-tab-1' };
  const closeTab = button(id('rton-workspace'), 'Close tab untitled-1.json');
  const openConfirm = () => watch(page, dialog, () => closeTab.click());
  entrance(await openConfirm(), 'y', 1, reduced, 'RTON unsaved dialog');
  const cancel = await watch(page, dialog, async () => {
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
  }, true);
  assert.equal(cancel.some(frame => intermediate(frame.layer) && frame.tab), !reduced,
    'Escape fades out without closing the active document');
  await tab.waitFor();

  await openConfirm();
  const discard = await watch(page, dialog, () => button(id(dialog.panel), 'Discard and close').click(), true);
  assert.equal(discard.some(frame => intermediate(frame.layer) && frame.tab), !reduced,
    'Discard retains the pending document throughout the fade');
  await tab.waitFor({ state: 'detached' });
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    for (const [compact, reduced] of [[false, false], [true, false], [true, true]]) {
      const page = await browser.newPage({
        viewport: compact ? { width: 390, height: 844 } : { width: 1440, height: 960 },
        locale: 'en-US', reducedMotion: reduced ? 'reduce' : 'no-preference',
      });
      const errors = [];
      page.on('pageerror', error => errors.push(String(error)));
      try {
        page.setDefaultTimeout(12_000);
        await withMotionPage(page, url, () => exercise(page, compact, reduced));
        assert.deepEqual(errors, []);
        console.log(`${engine.name()}: ${compact ? 'narrow' : 'wide'} PAM/RTON sheets and unsaved dialog (${reduced ? 'reduced' : 'normal'} motion) passed`);
      } finally {
        await page.close();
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
