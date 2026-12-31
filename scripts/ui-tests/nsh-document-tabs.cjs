// Generate synthetic inputs with build-nsh-fixtures.sh before running this suite.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { basename, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { loadedFixtures, openLoadedFixture } = require('./loaded-fixtures.cjs');

const url = process.env.UI_TEST_URL;
const tools = [
  ['rton', 'RTON Editor'], ['pam', 'PAM Editor'], ['rsb', 'RSB Archive'],
  ['crypt-data', 'Crypt-Data'], ['smf', 'SMF Container'], ['compiled-text', 'Compiled Text'],
  ['pak', 'PAK Archive'], ['dzip', 'DZip Archive'], ['rsb-patch', 'RSB Patch'],
  ['wem', 'WEM Audio'], ['bnk', 'BNK Studio'], ['newton', 'NEWTON Manifest'],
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
  await openLoadedFixture(page, 'crypt-data', {
    ...fixture, name: second, files: [{ ...source, name: second }],
  });
  const inactive = workspace.getByRole('tab', { name: first, exact: true, selected: false });
  const active = workspace.getByRole('tab', { name: second, exact: true, selected: true });
  await inactive.waitFor();
  await active.waitFor();
  for (const tab of [inactive, active]) {
    assert.equal(await tab.evaluate(node => node.tabIndex), 0, 'Crypt-Data files stay in the Tab order');
  }
  const close = inactive.locator('..').getByTestId('document-tab-close');
  await page.mouse.move(1, 1);
  assert.deepEqual(await close.evaluate(node => {
    const style = getComputedStyle(node);
    return [style.opacity, style.pointerEvents];
  }), ['0', 'none'], 'an invisible desktop Close cannot intercept clicks');
  await inactive.focus();
  await page.keyboard.press('Tab');
  assert.ok(await close.evaluate(node => node === document.activeElement && getComputedStyle(node).opacity === '1'),
    'keyboard navigation reveals the inactive file’s Close button');
  await active.focus();
  await inactive.hover();
  await close.click({ trial: true });
}

// Give the second document a distinct name without renaming its companion
// images or the volumes referenced inside a DZip header.
async function secondDocument(fixture) {
  const name = 'B-' + fixture.name;
  const files = await Promise.all(fixture.files.map(async file => {
    const source = typeof file === 'string'
      ? { name: basename(file), buffer: await readFile(file), mimeType: 'application/octet-stream' }
      : file;
    return source.name === fixture.name ? { ...source, name } : source;
  }));
  return { ...fixture, name, files };
}

async function checkPhoneControls(page, workspace, slug, testId) {
  const id = name => workspace.getByTestId(name).filter({ visible: true });
  const menu = id('workspace-view-menu');
  const hasMenu = ['smf', 'compiled-text', 'crypt-data', 'particle', 'reanim', 'wem'].includes(slug);
  // A resize can remount the commands while the tab stays visible. Take one
  // layout snapshot so stale nodes cannot report zero-sized touch targets.
  const layout = await page.waitForFunction(({ testId, hasMenu }) => {
    const root = document.querySelector(`[data-testid="${testId}"]`);
    const lane = root?.querySelector('[data-testid=document-tab-lane]');
    const strip = lane?.querySelector('[role=tablist]');
    const frame = strip?.querySelector('[role=tab]')?.parentElement;
    if (innerWidth !== 320 || !frame || !frame.clientWidth || lane.getBoundingClientRect().right > innerWidth
      || frame.clientWidth > strip.clientWidth + 1) return false;
    const selector = hasMenu ? '[data-testid=workspace-view-menu]' : '[data-testid=workspace-commands] [role=button]';
    const sizes = Array.from(root.querySelectorAll(selector), node => {
      const { x, right, width, height } = node.getBoundingClientRect();
      return { x, right, width, height };
    }).filter(box => box.width && box.height);
    return sizes.length && sizes;
  }, { testId, hasMenu });
  const sizes = await layout.jsonValue();
  await layout.dispose();
  assert.ok(sizes.length && sizes.every(({ x, right, width, height }, i) =>
    width >= 48 && height >= 48 && x >= (sizes[i - 1]?.right ?? 0) && right <= page.viewportSize().width),
    'file and view actions have separate, fully visible targets');
  if (hasMenu) {
    await menu.tap();
    const choices = page.getByRole('option');
    await choices.nth(2).waitFor();
    const title = await choices.nth(1).innerText();
    assert.ok((await choices.nth(1).boundingBox()).height >= 48);
    await choices.nth(1).tap();
    await choices.first().waitFor({ state: 'hidden' });
    assert.equal(await menu.innerText(), title, 'the trigger names the selected view');
  }
  if (slug === 'pam') {
    const [insert, copy, remove] = await Promise.all(['insert', 'duplicate', 'delete'].map(
      action => id(`pam-${action}-frame`).boundingBox()));
    assert.ok([insert, copy, remove].every(box => box.width >= 48 && box.height >= 48));
    assert.ok(remove.x - copy.x > copy.x - insert.x, 'delete has extra separation');
  }
  if (['pak', 'dzip', 'rsb'].includes(slug)) {
    // On resize NSH can replace the table between a visibility check and
    // a separate boundingBox request. Resolve and read the same live node.
    const rect = control => control.evaluate(node => node.getBoundingClientRect().toJSON());
    const check = async name => {
      const box = id(name).first();
      await box.tap({ trial: true });
      const { width, height, y } = await rect(box);
      assert.ok(width >= 48 && height >= 48);
      for (const [x, checked] of [[width - 3, 'true'], [3, 'false']]) {
        await box.tap({ position: { x, y: 4 } });
        await box.and(page.locator(`[aria-checked="${checked}"]`)).waitFor();
        assert.ok(Math.abs((await rect(box)).y - y) <= 1, 'the selection count does not move the rows');
        if (checked === 'true') {
          const clear = await rect(id('archive-clear-selection'));
          assert.ok(clear.width >= 48 && clear.height >= 48);
          if (name === 'rsb-file-check') {
            const props = await rect(id('rsb-show-file-properties'));
            assert.ok(props.width >= 48 && props.height >= 48 && props.right <= page.viewportSize().width,
              'single selection leaves the physical file properties action reachable');
          }
          if (name === 'rsb-resource-check') {
            const edit = id('rsb-toggle-editor-actions');
            assert.ok((await rect(edit)).right <= page.viewportSize().width, 'selection leaves Edit fully visible');
            await edit.tap();
            const actions = id('rsb-definition-actions').getByRole('button');
            await actions.nth(3).waitFor();
            const fits = await actions.evaluateAll(nodes => nodes.every(node => {
              const { x, right, bottom, width, height } = node.getBoundingClientRect();
              return x >= 0 && right <= innerWidth && bottom <= innerHeight && width >= 48 && height >= 48;
            }));
            assert.ok(fits, 'all four resource editing actions fit beside the selection count');
            await edit.tap();
            await actions.first().waitFor({ state: 'hidden' });
          }
        }
      }
    };
    await check('archive-select-all');
    await check(slug === 'rsb' ? 'rsb-file-check' : 'archive-row-check');
    if (slug === 'rsb') {
      await id('rsb-show-resources').tap();
      await check('rsb-resource-check');
    }
  }
}

async function checkTouch(browser, fixtures) {
  const page = await browser.newPage({
    viewport: { width: 600, height: 844 }, hasTouch: true, reducedMotion: 'reduce', locale: 'en-US',
  });
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  page.setDefaultTimeout(15_000);
  await page.goto(url);
  for (const [slug, tool] of tools) {
    const fixture = fixtures.get(slug);
    const workspace = page.getByTestId(fixture.testId);
    const list = workspace.getByRole('tablist').filter({ has: page.getByTestId('document-tab-accent') });
    const selected = name => list.getByRole('tab', { name, exact: true, selected: true });
    const close = list.getByTestId('document-tab-close').filter({ visible: true });
    try {
      const toggle = page.getByTestId('lawnforge-nav-toggle');
      if (await toggle.getAttribute('aria-expanded') !== 'true') await toggle.tap();
      await page.getByTestId('lawnforge-nav-' + slug).tap();
      await page.getByTestId('lawnforge-sidebar').waitFor({ state: 'hidden' });
      await openLoadedFixture(page, slug, fixture);
      if (slug === 'rton') {
        const editor = workspace.locator('[data-testid^="rton-code-editor-"]:visible');
        await editor.click({ position: { x: 90, y: 13 } });
        await page.keyboard.press('End');
        await page.keyboard.insertText(' ');
      }
      const next = await secondDocument(fixture);
      await openLoadedFixture(page, slug, next);
      await selected(next.name).waitFor();
      const inactive = list.getByRole('tab', { name: fixture.name, exact: true, selected: false });
      const box = await inactive.locator('..').boundingBox();
      assert.equal(await close.count(), 1, 'only the active file has a Close target');
      // Tap where the invisible close glyph used to intercept the gesture.
      await page.touchscreen.tap(box.x + box.width - 16, box.y + box.height / 2);
      await selected(fixture.name).waitFor();
      assert.equal(await list.getByRole('tab').count(), 2);
      const target = await close.boundingBox();
      assert.ok(target.width >= 48 && target.height >= 48, 'Close has a separate touch target');
      await close.tap();
      if (slug === 'rton') {
        const dialog = page.getByTestId('rton-unsaved-dialog');
        await dialog.getByTestId('rton-unsaved-cancel').tap();
        await dialog.waitFor({ state: 'hidden' });
        await selected(fixture.name).waitFor();
        assert.equal(await list.getByRole('tab').count(), 2, 'cancel preserves the dirty file');
        await close.tap();
        await dialog.getByTestId('rton-unsaved-discard').tap();
      }
      await selected(next.name).waitFor();
      assert.equal(await list.getByRole('tab').count(), 1);
      await page.setViewportSize({ width: 320, height: 844 });
      await checkPhoneControls(page, workspace, slug, fixture.testId);
      await page.setViewportSize({ width: 600, height: 844 });
    } catch (error) {
      throw new Error(`${tool} touch tabs: ${error.message}`, { cause: error });
    }
  }
  assert.deepEqual(errors, []);
  await page.close();
}

// Open the drawer for the next tool while the current document is still
// visible. A relayout must keep the tab list, Close buttons and commands.
async function openDrawerWithDocument(page, workspace, toggle, tool) {
  const controls = await workspace.evaluateHandle(root => {
    const lane = root.querySelector('[data-testid="document-tab-lane"]');
    const tabs = lane.querySelectorAll('[role="tab"]');
    const close = lane.querySelectorAll('[data-testid="document-tab-close"]');
    if (!tabs.length || tabs.length !== close.length) throw new Error('Expected a Close button per tab');
    return [lane, ...tabs, ...close, ...root.querySelectorAll('[data-testid="workspace-commands"]')];
  });
  try {
    await toggle.click();
    await page.waitForFunction(() =>
      document.querySelector('[data-testid="lawnforge-content"]').getBoundingClientRect().x === 280);
    await controls.evaluate(nodes => {
      for (const node of nodes) {
        if (!node.isConnected) throw new Error('Opening the drawer replaced ' + (node.dataset.testid || node.role));
      }
    });
    assert.equal(await toggle.getAttribute('aria-expanded'), 'true', tool + ' opened drawer');
  } finally {
    await controls.dispose();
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
        else ({ input } = await openLoadedFixture(page, slug, fixture));
        const tab = workspace.getByRole('tab', { name: input, exact: true, selected: true });
        await tab.waitFor();
        await page.mouse.move(1, 1);
        await assertDocumentTab(page, tab, tool);
        await assertControlSurfaces(workspace, tool);
        if (slug === 'crypt-data') await assertCryptKeyboardStops(page, workspace, fixture, input);
        await openDrawerWithDocument(page, workspace, toggle, tool);
      } catch (error) {
        throw new Error(`${tool}: ${error.message}`, { cause: error });
      }
    }
    // The last check leaves the desktop drawer open. Wait for the compact
    // breakpoint to close it before pressing the mobile toggle.
    await page.setViewportSize({ width: 320, height: 640 });
    await sidebar.waitFor({ state: 'hidden' });
    // Revisit the same live documents at a 320 px phone width.
    // The tabs scroll, but opening a file must never require scrolling past
    // the last document, and file actions cannot sit on top of Close.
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
    await page.close();
    await checkTouch(browser, fixtures);
    console.log(`${engine.name()}: ${tools.length} workspaces passed desktop, 320px and touch tab checks`);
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
