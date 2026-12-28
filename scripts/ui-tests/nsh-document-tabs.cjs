// Use the same documents as the Dioxus/NSH visual comparison. Generate the
// synthetic inputs once with build-nsh-fixtures.sh before running this suite.
const assert = require('node:assert/strict');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const url = process.env.UI_TEST_URL;
const tools = [
  ['rton', 'RTON Editor'], ['pam', 'PAM Editor'], ['rsb', 'RSB Archive'],
  ['crypt-data', 'Crypt-Data'], ['smf', 'SMF Container'], ['compiled-text', 'Compiled Text'],
  ['pak', 'PAK Archive'], ['dzip', 'DZip Archive'], ['rsb-patch', 'RSB Patch'],
  ['wem', 'WEM Audio'], ['bnk', 'BNK Archive'], ['newton', 'NEWTON Manifest'],
  ['particle', 'Particle Editor', 'particle-new', 'untitled.particle.xml'],
  ['reanim', 'REANIM Editor', 'reanim-new', 'untitled.reanim.json'],
];

// Only floating shell chrome and the image viewer's floating controls use
// a backdrop filter. Check the actual document controls after NSH mounts them.
async function assertControlSurfaces(workspace, tool) {
  const issues = await workspace.evaluate(async root => {
    // A narrow layout can mount a new selector after the tab is visible.
    // Let its color transition finish before checking its resting fill.
    const selector = '[role=combobox], [role=button], [role=switch], [role=textbox], input';
    const deadline = performance.now() + 2000;
    for (;;) {
      await new Promise(requestAnimationFrame);
      const invalid = [];
      for (const node of root.querySelectorAll(selector)) {
        if (!node.offsetWidth || !node.offsetHeight) continue;
        const css = getComputedStyle(node);
        const filter = css.backdropFilter || css.webkitBackdropFilter;
        const field = node.getAttribute('role') === 'combobox';
        const solid = css.backgroundColor.startsWith('rgb(') && !css.boxShadow.includes('inset');
        if (filter !== 'none' || (field && !solid)) {
          invalid.push({ name: node.dataset.testid || node.getAttribute('aria-label'), filter,
            background: css.backgroundColor, shadow: css.boxShadow });
        }
      }
      if (!invalid.length || performance.now() >= deadline) return invalid;
    }
  });
  assert.deepEqual(issues, [], tool + ' controls stay sharp and selectors have a solid fill');
}

async function assertDocumentTab(page, tab, tool) {
  // The archive tool keeps its own outer-frame ID for its unsaved badge.
  // Locate the frame by the shared indicator it owns in every workspace.
  const frame = tab.locator('xpath=ancestor::*[./*[@data-testid="document-tab-accent"]][1]');
  await frame.waitFor();
  const handle = await frame.elementHandle();
  try {
    await page.waitForFunction(node => {
      const indicator = node.querySelector('[data-testid="document-tab-accent"]');
      // The document can become selected just as its frame is mounted.
      // On that path the frame fill and accent begin their fades separately.
      return indicator && getComputedStyle(indicator).opacity === '1'
        && getComputedStyle(node).backgroundColor === 'rgb(32, 66, 64)';
    }, handle);
  } finally {
    await handle.dispose();
  }

  const geometry = await frame.evaluate(node => {
    const rect = el => el.getBoundingClientRect().toJSON();
    const style = getComputedStyle(node);
    const accent = node.querySelector('[data-testid="document-tab-accent"]');
    const dot = node.querySelector('[data-testid="document-tab-dot"]');
    const close = node.querySelector('[data-testid="document-tab-close"]');
    const rail = node.closest('[data-testid="document-tab-strip"], [data-testid="rton-tab-strip"], [data-testid="pam-tab-strip"]');
    const list = node.closest('[role="tablist"]');
    return {
      rail: rect(rail),
      list: rect(list),
      frame: rect(node),
      corners: [style.borderTopLeftRadius, style.borderTopRightRadius,
        style.borderBottomRightRadius, style.borderBottomLeftRadius],
      border: [style.borderTopWidth, style.borderRightWidth, style.borderBottomWidth, style.borderLeftWidth],
      background: style.backgroundColor,
      accent: rect(accent),
      accentColor: getComputedStyle(accent).backgroundColor,
      dot: rect(dot),
      close: rect(close),
    };
  });
  const near = (actual, expected, part) => assert.ok(
    Math.abs(actual - expected) <= 1, `${tool}: expected ${part} ${expected}px, got ${actual}px`,
  );
  assert.deepEqual(geometry.corners, ['12px', '12px', '12px', '12px'], `${tool}: rounded corners`);
  assert.deepEqual(geometry.border, ['0px', '0px', '0px', '0px'], `${tool}: no card border`);
  assert.equal(geometry.background, 'rgb(32, 66, 64)', `${tool}: active dark fill`);
  assert.equal(geometry.accentColor, 'rgb(51, 204, 187)', `${tool}: active dark accent`);
  near(geometry.rail.height, 34, 'rail height');
  near(geometry.list.left - geometry.rail.left, 8, 'rail inset');
  near(geometry.rail.bottom - geometry.list.bottom, 1, 'divider margin');
  near(geometry.frame.height, 33, 'tab height');
  near(geometry.frame.bottom, geometry.list.bottom, 'tab bottom');
  near(geometry.dot.width, 6, 'dot width');
  near(geometry.dot.left - geometry.frame.left, 13, 'dot position');
  near(geometry.accent.height, 3, 'accent height');
  near(geometry.accent.left - geometry.frame.left, 15, 'accent start inset');
  near(geometry.frame.right - geometry.accent.right, 15, 'accent end inset');
  near(geometry.close.width, 28, 'close hit width');
  near(geometry.close.height, 28, 'close hit height');
}

async function assertCryptKeyboardStops(page, workspace, fixture, first) {
  // Crypt-Data has always let Tab reach every file, unlike the selected-only
  // focus behavior in the drag-reorder rails. The shared style must not
  // override that workspace's focus policy.
  const second = 'second-crypt.bin';
  const source = fixture.files[0];
  await openLoadedFixture(page, false, 'crypt-data', {
    ...fixture, name: second, files: [{ ...source, name: second }],
  });
  const inactive = workspace.getByRole('tab', { name: first, exact: true, selected: false });
  const active = workspace.getByRole('tab', { name: second, exact: true, selected: true });
  await inactive.waitFor();
  await active.waitFor();
  for (const tab of [inactive, active]) {
    assert.equal(await tab.evaluate(node => node.tabIndex), 0, 'Crypt-Data files stay in the Tab order');
  }
}

async function check(engine, fixtures) {
  const browser = await engine.launch({
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, colorScheme: 'dark', locale: 'en-US',
    });
    page.setDefaultTimeout(20_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const sidebar = page.getByTestId('lawnforge-sidebar');
    const toggle = page.getByTestId('lawnforge-nav-toggle');
    for (const [slug, tool, create, newName] of tools) {
      const fixture = fixtures.get(slug);
      const workspace = page.getByTestId(fixture.testId);
      try {
        if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
        await sidebar.getByRole('button', { name: tool, exact: true }).click();
        await workspace.waitFor();
        // Exercise the native New actions as well as opening files.
        let input = newName;
        if (create) await workspace.getByTestId(create).click();
        else ({ input } = await openLoadedFixture(page, false, slug, fixture));
        const tab = workspace.getByRole('tab', { name: input, exact: true, selected: true });
        await tab.waitFor();
        await page.mouse.move(1, 1);
        await assertDocumentTab(page, tab, tool);
        await assertControlSurfaces(workspace, tool);
        if (slug === 'crypt-data') await assertCryptKeyboardStops(page, workspace, fixture, input);
      } catch (error) {
        throw new Error(`${tool}: ${error.message}`, { cause: error });
      }
    }
    // Revisit the same live documents at a 320 px phone width.
    // The tabs scroll, but opening a file must never require scrolling past
    // the last document, and file actions cannot sit on top of Close.
    await page.setViewportSize({ width: 320, height: 640 });
    for (const [slug, tool] of tools) {
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
      await page.getByTestId('lawnforge-nav-' + slug).click();
      const workspace = page.getByTestId(fixtures.get(slug).testId);
      const lane = workspace.getByTestId('document-tab-lane');
      await lane.waitFor();
      await page.waitForFunction(testId => {
        const strip = document.querySelector('[data-testid="' + testId + '"] [data-testid="document-tab-lane"]');
        const closed = document.querySelector('[data-testid="lawnforge-nav-toggle"]')?.getAttribute('aria-expanded') === 'false';
        return closed && strip && strip.getBoundingClientRect().right <= innerWidth;
      }, fixtures.get(slug).testId);
      const { tabs, first, actions } = await lane.evaluate(root => {
        const list = root.querySelector('[role=tablist]');
        const box = node => node.getBoundingClientRect().toJSON();
        const actions = [...root.querySelectorAll('[role=button]')].filter(button => !list.contains(button));
        return { tabs: box(list), first: box(list.querySelector('[role=tab]').parentElement), actions: actions.map(box) };
      });
      assert.ok(tabs.width + 1 >= first.width, tool + ' fits one complete tab at 320px');
      assert.ok(actions.length && actions.every(r => r.left >= tabs.right - 1 && r.width >= 28 && r.right <= 320),
        tool + ' file actions remain visible beside the scrollable tabs');
      await assertControlSurfaces(workspace, tool);
    }
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: all ${tools.length} workspaces share desktop tab geometry and keep file actions accessible at 320px`);
  } finally {
    await browser.close();
  }
}

(async () => {
  assert.ok(url, 'Set UI_TEST_URL or pass --dist to test-nsh-web.sh.');
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT || resolve(__dirname, '../../target'));
  const browser = process.env.NSH_TEST_BROWSER;
  for (const engine of [chromium, webkit]) {
    if (!browser || browser === engine.name()) await check(engine, fixtures);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
