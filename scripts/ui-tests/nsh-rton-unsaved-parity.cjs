// Set LEGACY_UI_TEST_URL to compare the same interaction with Dioxus.
// With only that URL, verify the reference on its own.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const filename = 'warning.json';
const fixture = { name: filename, testId: 'rton-workspace', oldHost: '.rton-page-host', files: [{
  name: filename, mimeType: 'application/json', buffer: Buffer.from('{"value":"original-marker"}'),
}] };
const title = 'Discard unsaved changes?';
const description = `${filename} has changes that have not been exported.`;
const cases = [
  { width: 1440, height: 960, theme: 'dark', toolbarBottom: 76, frame: [460, 388.25, 520, 183.5],
    card: [21, 22, 24], stroke: [48, 50, 53], warning: [32, 66, 64], warningInk: [108, 248, 230],
    control: [31, 32, 35], cancelInk: [236, 238, 240], discardInk: [165, 168, 173] },
  { width: 390, height: 844, theme: 'light', toolbarBottom: 70, frame: [0, 660.5, 390, 183.5],
    card: [255, 255, 255], stroke: [221, 223, 226], warning: [226, 248, 245], warningInk: [0, 126, 114],
    control: [239, 240, 241], cancelInk: [23, 24, 26], discardInk: [90, 94, 100] },
];
const clean = value => value.replace(/[\u2066-\u2069]/g, '').trim();
const right = box => box.x + box.width;
const bottom = box => box.y + box.height;

function near(actual, expected, label, tolerance = 1.5) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, got ${actual}`);
}

function rect(box, values, label) {
  ['x', 'y', 'width', 'height'].forEach((part, i) => near(box[part], values[i], `${label} ${part}`));
}

function color(actual, channels, label, alpha = 1) {
  const values = actual?.match(/-?\d*\.?\d+/g)?.map(Number) ?? [];
  assert.ok(values.length >= 3, `${label}: ${actual} is a CSS color`);
  const factor = actual.startsWith('color(srgb ') ? 255 : 1;
  channels.forEach((value, i) => near(values[i] * factor, value, `${label} channel ${i}`, 2));
  near(values[3] ?? 1, alpha, `${label} alpha`, 0.01);
}

async function measure(locator, readIcon = false) {
  return locator.evaluate(async (node, readIcon) => {
    const { x, y, width, height } = node.getBoundingClientRect();
    const styles = getComputedStyle(node);
    const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
    const shape = readIcon && node.querySelector('svg path, svg line, svg polyline, svg polygon, svg circle');
    // Dioxus paints an inline SVG; NSH's SVG primitive paints an image.
    // Check the actual icon paint in both, not the surrounding box's color.
    const encoded = readIcon && node.querySelector('img');
    let strokeInk = shape ? getComputedStyle(shape).stroke : null;
    if (!strokeInk && encoded) {
      const src = encoded.currentSrc || encoded.src;
      let xml = '';
      if (src.startsWith('blob:')) xml = await (await fetch(src)).text();
      else if (src.startsWith('data:image/svg+xml')) {
        const comma = src.indexOf(',');
        const data = src.slice(comma + 1);
        xml = src.slice(0, comma).includes(';base64') ? atob(data) : decodeURIComponent(data);
      }
      const hex = xml.match(/\bstroke=["']#([\da-f]{6})["']/i)?.[1];
      if (hex) strokeInk = `rgb(${hex.match(/../g).map(pair => parseInt(pair, 16)).join(', ')})`;
    }
    const iconBox = (shape ? shape.closest('svg') : encoded || null)?.getBoundingClientRect();
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    let typography;
    for (let text = walker.nextNode(); text; text = walker.nextNode()) {
      if (!text.data.replace(/[\u2066-\u2069]/g, '').trim()) continue;
      const rule = getComputedStyle(text.parentElement);
      typography = { ink: rule.color, size: parseFloat(rule.fontSize), weight: Number(rule.fontWeight),
        lineHeight: parseFloat(rule.lineHeight) };
      break;
    }
    return { x, y, width, height, radius: parseFloat(styles.borderTopLeftRadius),
      bottomRadius: parseFloat(styles.borderBottomLeftRadius), stroke: parseFloat(border.borderTopWidth),
      strokeColor: border.borderTopColor, fill: styles.backgroundColor, typography,
      iconInk: strokeInk, iconSize: iconBox && [iconBox.width, iconBox.height], blur: styles.backdropFilter };
  }, readIcon);
}

async function focus(locator, label) {
  const node = await locator.elementHandle();
  try {
    await locator.page().waitForFunction(node => document.activeElement === node, node, { timeout: 3500 });
  } catch (error) {
    throw new Error(label, { cause: error });
  } finally {
    await node.dispose();
  }
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function checkDialog(ui, spec, name, legacy) {
  const [frame, backdrop, scrim, topbar, header, content, footer, mark, cancel, discard, heading, copy, close] = await Promise.all([
    ui.panel, ui.backdrop, ui.scrim, ui.topbar, ui.header, ui.body, ui.footer, ui.warning, ui.cancel, ui.discard, ui.title,
    ui.description, ui.close,
  ].map(locator => measure(locator, locator === ui.warning || locator === ui.close)));
  rect(frame, spec.frame, `${name}: dialog`);
  rect(backdrop, [0, 0, spec.width, spec.height], `${name}: backdrop`);
  near(bottom(topbar), spec.toolbarBottom, `${name}: toolbar bottom`);
  near(frame.radius, 28, `${name}: top corner radius`);
  near(frame.bottomRadius, 28, `${name}: bottom corner radius`);
  near(frame.stroke, 1, `${name}: card stroke`, 0.1);
  const dark = spec.theme === 'dark';
  color(frame.fill, !legacy && dark ? [26, 27, 29] : spec.card, `${name}: solid card surface`);
  color(frame.strokeColor, spec.stroke, `${name}: card border`);
  color(scrim.fill, legacy ? [8, 22, 20] : [0, 0, 0], `${name}: backdrop paint`, legacy ? 0.34 : 0.32);
  if (legacy) assert.match(scrim.blur, /\bblur\(9(?:\.0+)?px\)/, `${name}: backdrop blur`);
  if (!legacy) {
    assert.equal(scrim.blur, 'none', `${name}: sharp backdrop`);
    rect(scrim, [0, bottom(topbar), spec.width, spec.height - bottom(topbar)], `${name}: visual scrim avoids the toolbar`);
    color(backdrop.fill, [0, 0, 0], `${name}: full click backdrop is transparent`, 0);
    assert.equal(backdrop.blur, 'none', `${name}: full click backdrop does not blur the toolbar`);
  }
  for (const [area, height, part] of [[header, 69, 'header'], [content, 47.5, 'body'], [footer, 65, 'footer']]) {
    near(area.height, height, `${name}: ${part} height`);
    near(area.x - frame.x, 1, `${name}: ${part} left inset`);
    near(right(frame) - right(area), 1, `${name}: ${part} right inset`);
  }
  near(header.y - frame.y, 1, `${name}: header top inset`);
  near(content.y, bottom(header), `${name}: description follows header`);
  near(footer.y, bottom(content), `${name}: actions follow description`);
  near(bottom(frame) - bottom(footer), 1, `${name}: footer bottom inset`);
  near(mark.width, 34, `${name}: warning badge width`);
  near(mark.height, 34, `${name}: warning badge height`);
  near(mark.radius, 11, `${name}: warning badge radius`);
  near(mark.x - header.x, 16, `${name}: warning badge left inset`);
  near(mark.y + mark.height / 2, header.y + (header.height - 1) / 2, `${name}: warning badge centered`);
  color(mark.fill, !legacy && !dark ? [224, 247, 245] : spec.warning, `${name}: warning badge fill`);
  assert.ok(mark.iconSize, `${name}: warning icon is rendered`);
  near(mark.iconSize[0], 16, `${name}: warning icon width`);
  near(mark.iconSize[1], 16, `${name}: warning icon height`);
  color(mark.iconInk, !legacy && !dark ? [0, 117, 104] : spec.warningInk, `${name}: warning icon ink`);
  near(heading.x - right(mark), 10, `${name}: title spacing`);
  near(heading.typography.size, 20, `${name}: title font size`, 0.1);
  near(heading.typography.weight, 600, `${name}: title font weight`);
  near(heading.height, 30, `${name}: title line box`);
  rect(copy, [content.x + 14, content.y + 14, content.width - 28, 19.5], `${name}: description line`);
  near(copy.typography.size, 13, `${name}: description font size`, 0.1);
  near(copy.typography.weight, 400, `${name}: description font weight`);
  color(copy.typography.ink, spec.discardInk, `${name}: description uses muted ink`);
  rect(close, [right(header) - 50, header.y + 14, 34, 40], `${name}: X button`);
  color(close.fill, [0, 0, 0], `${name}: idle X button has transparent fill`, 0);
  color(close.iconInk, spec.discardInk, `${name}: X icon ink`);
  near(cancel.width, legacy ? 74.48 : 76, `${name}: Cancel pill width`, 2);
  near(discard.width, legacy ? 138.84 : 144, `${name}: discard pill width`, 2);
  for (const [action, label] of [[cancel, 'Cancel'], [discard, 'Discard']]) {
    near(action.height, 40, `${name}: ${label} pill height`);
    near(action.y - footer.y, 13, `${name}: ${label} footer inset`);
    assert.ok(action.radius >= action.height / 2, `${name}: ${label} has a pill shape`);
    const fill = legacy || action === cancel ? spec.control : (dark ? [255, 137, 125] : [186, 26, 26]);
    color(action.fill, fill, `${name}: ${label} action color`);
  }
  color(cancel.typography.ink, spec.cancelInk, `${name}: Cancel ink`);
  color(discard.typography.ink, legacy ? spec.discardInk : (dark ? [18, 19, 20] : [244, 245, 246]), `${name}: Discard ink`);
  near(discard.x - right(cancel), 8, `${name}: gap between actions`);
  near(right(footer) - right(discard), 14, `${name}: trailing action inset`);
  if (screenshots) console.log(`${name}: ${JSON.stringify({ frame, mark, cancel, discard, copy, close })}`);
}

async function run(browser, rawUrl, legacy, spec) {
  const url = new URL(rawUrl);
  const name = `${legacy ? 'legacy' : 'nsh'}-${browser.browserType().name()}-${spec.width}-${spec.theme}`;
  const context = await browser.newContext({ viewport: { width: spec.width, height: spec.height },
    locale: 'en-US', colorScheme: spec.theme, reducedMotion: 'reduce', deviceScaleFactor: 1 });
  try {
    await context.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    await context.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'en-US');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
    }, spec.theme);
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(13000);
    const id = key => page.getByTestId(key);
    const sidebar = legacy ? page.locator('#tk-sidebar.tk-sidebar--open') : id('lawnforge-sidebar');
    const toggle = legacy ? page.locator('.tk-appbar .tk-icon-button').first() : id('lawnforge-nav-toggle');
    await page.goto(url.href);
    await toggle.waitFor();
    if (legacy) await page.locator('#toolkit-startup').waitFor({ state: 'hidden' });
    if (!await sidebar.isVisible()) await toggle.click();
    await (legacy ? sidebar.locator('button[data-tool="rton"]')
      : sidebar.getByRole('button', { name: 'RTON Editor', exact: true })).click();
    await openLoadedFixture(page, legacy, 'rton', fixture);

    const workspace = legacy ? page.locator('.tk-tool-slot--active') : id('rton-workspace');
    const editor = legacy ? workspace.locator('.virtual-text-preview-content') : workspace.locator('[data-testid^="rton-code-editor-"]');
    const tab = workspace.getByRole('tab', { name: filename, selected: true, exact: true });
    const closeTab = legacy ? tab.locator('..').locator('.rton-file-tab-close')
      : workspace.getByRole('button', { name: `Close tab ${filename}`, exact: true });
    const layer = legacy ? page.locator('#rton-unsaved-dialog') : id('rton-unsaved-layer');
    const backdrop = legacy ? layer : layer.getByTestId('rton-unsaved-backdrop');
    const panel = legacy ? layer.locator('.rton-unsaved-dialog') : layer.getByTestId('rton-unsaved-dialog');
    const part = (old, modern) => legacy ? panel.locator(old) : panel.getByTestId(`rton-unsaved-${modern}`);
    const titleRun = panel.getByText(title, { exact: true });
    const ui = { panel, backdrop,
      scrim: legacy ? layer : layer.getByTestId('rton-unsaved-scrim'),
      topbar: legacy ? page.locator('.tk-appbar') : id('lawnforge-topbar'),
      header: part('.rton-unsaved-header', 'header'), body: part('.rton-unsaved-content', 'content'),
      footer: part('.rton-unsaved-actions', 'actions'), warning: part('.rton-unsaved-icon', 'icon'),
      close: part('.rton-unsaved-close', 'close'), description: part('#rton-unsaved-description', 'description'),
      // The inner NSH glyph run is smaller than its Text layout box.
      title: legacy ? titleRun : titleRun.locator('..'),
      cancel: legacy ? panel.getByRole('button', { name: 'Cancel', exact: true }) : part('', 'cancel'),
      discard: legacy ? panel.getByRole('button', { name: 'Discard and close', exact: true }) : part('', 'discard'),
    };

    await editor.filter({ hasText: /original-marker/ }).waitFor();
    if (legacy) await editor.locator('#rton-virtual-text-input-sink').focus();
    else await editor.click({ position: { x: 120, y: 13 } });
    await page.keyboard.press('ControlOrMeta+A');
    await page.keyboard.insertText('{"value":"edited-marker"}');
    const edit = editor.filter({ hasText: /edited-marker/ });
    await edit.waitFor();
    if (legacy) assert.match(await tab.locator('..').getAttribute('class'), /\bis-dirty\b/);

    const open = async () => {
      await closeTab.click();
      await panel.waitFor();
      const alert = page.getByRole('alertdialog', { name: title, exact: true });
      await alert.waitFor();
      assert.equal(await alert.getAttribute('aria-modal'), 'true', `${name}: alert is modal`);
      assert.equal(clean(await ui.description.textContent()), description, `${name}: identifies the dirty file`);
      assert.equal(clean(await alert.evaluate(node => (node.getAttribute('aria-describedby') || '').split(/\s+/)
        .map(id => document.getElementById(id)?.textContent ?? '').join(' '))), description, `${name}: alert has accessible description`);
      for (const [button, label] of [[ui.close, 'Close menu'], [ui.cancel, 'Cancel'], [ui.discard, 'Discard and close']]) {
        assert.ok(await button.and(panel.getByRole('button', { name: label, exact: true })).isVisible(), `${name}: ${label} is accessible`);
      }
      await focus(legacy ? ui.close : ui.cancel, `${name}: initial focus is on a safe action`);
    };
    const retain = async action => {
      await action();
      await layer.waitFor({ state: 'hidden' });
      await tab.waitFor();
      await edit.waitFor();
    };

    await open();
    if (!legacy) {
      await page.keyboard.press('ControlOrMeta+k');
      await settle(page);
      assert.equal(await id('lawnforge-search').count(), 0, 'tool search respects the unsaved-changes dialog');
      await focus(ui.cancel, name + ': keep the safe default focused');
    }
    await page.mouse.move(5, 5);
    await settle(page);
    try {
      await checkDialog(ui, spec, name, legacy);
    } finally {
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-unsaved-${name}.png`), animations: 'disabled' });
    }
    await page.keyboard.press('Tab');
    await focus(legacy ? ui.cancel : ui.discard, `${name}: Tab advances to the next action`);
    await page.keyboard.press('Shift+Tab');
    await focus(legacy ? ui.close : ui.cancel, `${name}: Shift+Tab returns to the initial action`);
    await retain(() => page.keyboard.press('Enter'));
    if (!legacy) {
      await page.keyboard.press('ControlOrMeta+k');
      await id('lawnforge-search-input').waitFor();
      await page.keyboard.press('Escape');
      await id('lawnforge-search').waitFor({ state: 'hidden' });
      await edit.waitFor();
    }
    await open();
    await retain(() => ui.close.click());
    await open();
    await retain(() => page.mouse.click(12, 64));
    await open();
    await retain(() => page.keyboard.press('Escape'));
    await open();
    await retain(() => ui.cancel.click());
    await open();
    await ui.discard.click();
    await layer.waitFor({ state: 'hidden' });
    await workspace.getByRole('tab', { name: filename, exact: true }).waitFor({ state: 'detached' });
    await edit.waitFor({ state: 'hidden' });
    assert.deepEqual(errors, [], `${name}: no browser errors`);
    console.log(`${name}: unsaved dialog layout, keyboard, safe dismissals and explicit discard passed`);
  } catch (error) {
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await context.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const [url, legacy] of [[legacyUrl, true], [nshUrl, false]]) {
        if (url) for (const spec of cases) await run(browser, url, legacy, spec);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
