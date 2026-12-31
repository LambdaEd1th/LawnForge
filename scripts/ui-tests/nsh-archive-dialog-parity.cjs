// Check archive dialogs, keyboard focus and scrolling in short windows.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const nshUrl = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const viewports = [
  { width: 1440, height: 960, theme: 'dark' },
  { width: 390, height: 844, theme: 'light' },
];
const sheet = { outer: 16, maxWidth: 510, header: 76, footer: 72, action: 40 };
const tools = {
  pak: {
    name: 'PAK Archive', properties: '归档属性', files: ['sample.pak'],
    height: { properties: [350, 440], rename: 222, delete: [206, 226], dirty: [206, 226] },
  },
  dzip: {
    name: 'DZip Archive', properties: '归档设置', files: ['split.dz', 'split.001'],
    height: { properties: [520, 636], rename: [277, 295], delete: [206, 226], dirty: [206, 226] },
  },
};
const titles = { rename: '重命名', delete: '删除项目', dirty: '尚未保存' };
const buttons = { properties: '应用', rename: '应用', delete: '删除', dirty: '放弃更改' };
const right = r => r.x + r.width;
const bottom = r => r.y + r.height;
const near = (actual, expected, name, tolerance = 1.5) => {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${name}: expected ${expected}px, got ${actual}px`);
};
const button = (scope, name) => scope.getByRole('button', { name, exact: true });

async function measure(locator) {
  return locator.evaluate(node => {
    const c = getComputedStyle(node);
    const stroke = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
    return { ...node.getBoundingClientRect().toJSON(), radius: parseFloat(c.borderTopLeftRadius),
      stroke: stroke.borderTopColor, fill: c.backgroundColor,
      blur: c.backdropFilter || c.webkitBackdropFilter };
  });
}

function color(actual, channels, message, alpha = 1) {
  const found = actual.match(/-?\d*\.?\d+/g)?.map(Number) || [];
  assert.ok(found.length >= 3, `${message}: not a CSS color: ${actual}`);
  const scale = actual.startsWith('color(srgb ') ? 255 : 1;
  channels.forEach((v, i) => near(found[i] * scale, v, `${message}, channel ${i}`, 2));
  near(found[3] ?? 1, alpha, `${message}, alpha`, 0.015);
}

async function focus(locator) {
  const element = await locator.elementHandle();
  try {
    await locator.page().waitForFunction(node => node === document.activeElement || node.contains(document.activeElement), element);
  } finally {
    await element.dispose();
  }
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function wrapTab(page, close, submit) {
  await focus(close);
  await page.keyboard.press('Shift+Tab');
  await focus(submit);
  await page.keyboard.press('Tab');
  await focus(close);
}

async function workspace(page, url, slug) {
  const spec = tools[slug];
  const nav = page.getByTestId('lawnforge-nav-toggle');
  const sidebar = page.getByTestId('lawnforge-sidebar');
  const app = page.getByTestId(`${slug}-workspace`);
  await page.goto(url);
  await nav.waitFor();
  if (await nav.getAttribute('aria-expanded') !== 'true') await nav.click();
  await button(sidebar, spec.name).click();
  const paths = spec.files.map(name => resolve(fixtures, name));
  const pending = page.waitForEvent('filechooser');
  await app.getByTestId('archive-open').or(app.getByTestId('archive-open-tab')).click();
  await (await pending).setFiles(paths);
  const tab = app.getByRole('tab', { name: spec.files[0], exact: true });
  await tab.waitFor();
  const dialog = page.getByTestId('archive-edit-dialog');
  const part = name => dialog.getByTestId(`archive-dialog-${name}`);
  const header = part('header');
  const footer = part('footer');
  const close = button(header, '关闭');
  const backdrop = page.getByTestId('archive-dialog-backdrop');
  const scrim = page.getByTestId('archive-dialog-scrim');
  const openProperties = () => app.getByTestId('archive-quick-properties').click();
  const command = async name => {
    const row = app.getByTestId('archive-directory-row').or(app.getByTestId('archive-file-row')).first();
    await row.click({ button: 'right', position: { x: 110, y: 14 } });
    await page.getByRole('menu').getByRole('menuitem', { name, exact: true }).click();
  };
  return { app, dialog, tab, header, footer, close, backdrop, scrim, part, openProperties, command,
    input: dialog.locator('input:not([type=checkbox])').first() };
}

async function checkDialog(page, ui, slug, variant, screen, engine) {
  const spec = tools[slug];
  const pak = slug === 'pak';
  const narrow = screen.width < 600;
  const dark = screen.theme === 'dark';
  const title = titles[variant] || spec.properties;
  const submit = button(ui.footer, buttons[variant]);
  const cancel = button(ui.footer, '取消');
  const name = `${engine} NSH ${slug} ${screen.width} ${variant}`;
  await ui.dialog.waitFor();
  await page.getByRole('dialog', { name: title, exact: true }).waitFor();
  await ui.header.getByText(spec.name, { exact: true }).waitFor();
  await focus(variant === 'rename' ? ui.input : ui.close);
  if (variant === 'properties' || variant === 'dirty') {
    await wrapTab(page, ui.close, submit);
    if (variant === 'properties') {
      // Only the endpoints wrap. The first real field still follows Close.
      const first = pak ? ui.dialog.getByRole('combobox').first() : ui.input;
      await page.keyboard.press('Tab');
      await focus(first);
      await page.keyboard.press('Shift+Tab');
      await focus(ui.close);
    }
  }
  await settle(page);

  const body = ui.part('body');
  const [frame, head, content, foot, x, secondary, primary, backdrop, scrim] = await Promise.all([
    ui.dialog, ui.header, body, ui.footer, ui.close, cancel, submit, ui.backdrop, ui.scrim,
  ].map(measure));
  const expectedWidth = Math.min(screen.width - 2 * sheet.outer, sheet.maxWidth);
  const choose = n => Array.isArray(n) ? n[Number(narrow)] : n;
  const expectedHeight = choose(spec.height[variant]);
  near(frame.width, expectedWidth, `${name}: dialog width`);
  near(frame.x, (screen.width - frame.width) / 2, `${name}: horizontally centered`);
  near(frame.y, (screen.height - frame.height) / 2, `${name}: vertically centered`);
  near(frame.height, expectedHeight, `${name}: height`, 3);
  near(frame.radius, 28, `${name}: radius`, 0.1);
  color(frame.fill, dark ? [26, 27, 29] : [255, 255, 255], `${name}: solid surface`);
  color(frame.stroke, dark ? [48, 50, 53] : [221, 223, 226], `${name}: panel border`);
  near(head.height, sheet.header, `${name}: header`);
  near(foot.height, sheet.footer, `${name}: footer`);
  near(content.y, bottom(head), `${name}: header/body join`);
  near(foot.y, bottom(content), `${name}: body/footer join`);
  near(x.width, 40, `${name}: X width`);
  near(x.height, 40, `${name}: X height`);
  near(secondary.height, sheet.action, `${name}: cancel height`);
  near(primary.height, sheet.action, `${name}: confirm height`);
  near(secondary.width, 88, `${name}: cancel width`);
  near(primary.width, 88, `${name}: confirm width`);
  near(primary.x - right(secondary), 8, `${name}: footer action gap`);
  for (const action of [primary, secondary]) near(action.radius, action.height / 2, `${name}: round action ends`);
  near(backdrop.width, screen.width, `${name}: full-width backdrop interaction`);
  near(backdrop.height, screen.height, `${name}: full-height backdrop interaction`);
  near(scrim.y, narrow ? 70 : 76, `${name}: paint below the sharp appbar`);
  assert.equal(scrim.blur, 'none', `${name}: backdrop blur`);
  color(scrim.fill, [0, 0, 0], `${name}: neutral backdrop`, 0.32);
  if (variant === 'rename') {
    // NSH Input has a root for the native surface and an actual HTML input inside.
    const field = ui.part('input');
    const bounds = await measure(field);
    near(bounds.height, 40, `${name}: full input height`);
    near(bounds.radius, 12, `${name}: input radius`);
    near(bounds.width, content.width - 40, `${name}: full input width`);
  }
  if (variant === 'delete' || variant === 'dirty') {
    const warning = await measure(ui.part('warning'));
    near(warning.height, narrow ? 68 : 48, `${name}: warning card`);
    near(warning.radius, 18, `${name}: warning radius`);
    color(primary.fill, dark ? [255, 137, 125] : [186, 26, 26], `${name}: destructive fill`);
  }
  if (variant === 'properties') {
    if (!pak) {
      const toggle = ui.dialog.getByTestId('archive-dialog-common-buffer');
      near((await toggle.boundingBox()).height, 44, 'DZip settings use the regular switch row');
    }
    const gap = 12;
    const grid = ui.part('form-grid');
    const [a, b] = await grid.evaluate(node => [...node.children].slice(0, 2).map(child => child.getBoundingClientRect().toJSON()));
    assert.ok(a && b, `${name}: a pair of settings fields`);
    if (narrow) {
      near(a.width, b.width, `${name}: equal-width stacked controls`);
      near(b.y - bottom(a), gap, `${name}: stacked row gap`);
    } else {
      near(a.width, b.width, `${name}: equal columns`);
      near(b.x - right(a), gap, `${name}: column gap`);
    }
  }
  if (screenshots) await page.screenshot({ path: resolve(screenshots, `${name.replaceAll(' ', '-')}.png`) });
  return { submit, cancel };
}

async function check(engine, url, slug, screen, browser) {
  const spec = tools[slug];
  const page = await browser.newPage({ viewport: { width: screen.width, height: screen.height },
    colorScheme: screen.theme, locale: 'zh-CN', reducedMotion: 'reduce' });
  page.setDefaultTimeout(9000);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const measureDialog = (ui, variant) => checkDialog(page, ui, slug, variant, screen, engine);
  try {
    await page.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale', 'zh-CN');
      localStorage.setItem('lawnforge-appearance', theme);
    }, screen.theme);
    const ui = await workspace(page, url, slug);
    const dismiss = async action => {
      await action();
      await ui.dialog.waitFor({ state: 'hidden' });
      await ui.tab.waitFor();
    };
    await ui.openProperties();
    if (screen.width >= 900) {
      const panel = ui.app.getByTestId('archive-settings-panel');
      await panel.waitFor();
      assert.equal(await ui.dialog.count(), 0, 'desktop settings are not a modal');
      const [table, pane] = await Promise.all([ui.app.getByTestId('archive-file-table'), panel].map(measure));
      near(pane.x - right(table), 12, 'settings use the inspector divider');
      near(pane.y, table.y, 'settings align with the table');
      near(pane.height, table.height, 'settings keep the full inspector height');
      await panel.getByText(spec.properties, { exact: true }).waitFor();
      await panel.getByTestId('archive-settings-cancel').click();
      await ui.app.getByTestId('archive-inspector').waitFor();
    } else {
      await measureDialog(ui, 'properties');
      await dismiss(() => page.keyboard.press('Escape'));
    }
    await ui.command('删除');
    await measureDialog(ui, 'delete');
    await dismiss(() => ui.backdrop.click({ position: { x: 5, y: 5 } }));
    await ui.command('重命名');
    const edit = await measureDialog(ui, 'rename');
    await ui.input.fill('fixture-renamed');
    await edit.submit.click();
    await ui.dialog.waitFor({ state: 'hidden' });
    const closeTab = button(ui.app, `关闭 ${spec.files[0]}`);
    await closeTab.click();
    const dirty = await measureDialog(ui, 'dirty');
    await dismiss(() => dirty.cancel.click());
    await closeTab.click();
    await dirty.submit.click();
    await ui.dialog.waitFor({ state: 'hidden' });
    await ui.tab.waitFor({ state: 'hidden' });
    assert.deepEqual(errors, []);
    console.log(`${engine} NSH ${slug} ${screen.width}: dialog appearance, focus and dismissal passed`);
  } catch (error) {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${engine}-nsh-${slug}-${screen.width}-failure.png`) }).catch(() => {});
    throw new Error(`${engine} NSH ${slug} ${screen.width}: ${error.message}`, { cause: error });
  } finally {
    await page.close();
  }
}

async function checkShort(engine, url, slug, width, height, browser) {
  const spec = tools[slug];
  const fits = slug === 'pak' && width === 844 && height === 390;
  const page = await browser.newPage({ viewport: { width, height: 844 }, locale: 'zh-CN', reducedMotion: 'reduce' });
  page.setDefaultTimeout(9000);
  const name = `${engine} NSH ${slug} ${width}x${height}`;
  try {
    const ui = await workspace(page, url, slug);
    await ui.openProperties();
    await ui.dialog.waitFor();
    await page.setViewportSize({ width, height });
    await settle(page);
    const scroll = ui.dialog.getByTestId('archive-dialog-scroll');
    const cancel = button(ui.footer, '取消');
    const submit = button(ui.footer, '应用');
    const [frame, header, viewport, footer, closeButton, confirm] = await Promise.all([
      ui.dialog, ui.header, scroll, ui.footer, cancel, submit,
    ].map(measure));
    const inset = fits ? (height - spec.height.properties[0]) / 2 : sheet.outer;
    near(frame.y, inset, `${name}: upper window inset`);
    near(bottom(frame), height - inset, `${name}: lower window inset`);
    near(header.height, sheet.header, `${name}: header remains fixed`);
    near(footer.height, sheet.footer, `${name}: footer remains fixed`);
    near(viewport.y, bottom(header), `${name}: scroll starts after header`);
    near(bottom(viewport), footer.y, `${name}: scroll stops before footer`);
    near(bottom(footer) + 1, bottom(frame), `${name}: footer inside frame`);
    assert.ok(bottom(closeButton) < bottom(frame) && bottom(confirm) < bottom(frame), `${name}: both actions fit`);
    const [first, second] = await ui.part('form-grid').evaluate(node => [...node.children].slice(0, 2).map(child => child.getBoundingClientRect().toJSON()));
    if (width === 844) near(second.x - right(first), 12, `${name}: landscape columns`);
    else near(second.y - bottom(first), 12, `${name}: stacked fields`);

    const [client, extent] = await scroll.evaluate(node => [node.clientHeight, node.scrollHeight]);
    if (fits) near(extent, client, `${name}: no unnecessary scroll in landscape`);
    else {
      assert.ok(extent - client > 35, `${name}: real overflow (${client} of ${extent}px)`);
      await page.mouse.move(viewport.x + 14, viewport.y + viewport.height / 2);
      await page.mouse.wheel(0, 600);
      await page.waitForFunction(() => {
        const scroll = document.querySelector('[data-testid="archive-dialog-scroll"]');
        return scroll && scroll.scrollTop > 35 && scroll.scrollHeight - scroll.clientHeight - scroll.scrollTop <= 2;
      });
    }
    near((await measure(ui.header)).y, header.y, `${name}: header doesn't scroll`);
    near((await measure(ui.footer)).y, footer.y, `${name}: footer doesn't scroll`);
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${name.replaceAll(' ', '-')}-short.png`) });
    await cancel.click();
    await ui.dialog.waitFor({ state: 'hidden' });
    await ui.tab.waitFor();
    console.log(`${name}: ${fits ? 'two columns fit' : 'real settings scroll'} with fixed header and reachable footer passed`);
  } catch (error) {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${name.replaceAll(' ', '-')}-short-failure.png`) }).catch(() => {});
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await page.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && engine.name() !== process.env.NSH_TEST_BROWSER) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const slug of Object.keys(tools)) {
        for (const viewport of viewports) await check(engine.name(), nshUrl, slug, viewport, browser);
        await checkShort(engine.name(), nshUrl, slug, 390, 390, browser);
        await checkShort(engine.name(), nshUrl, slug, 844, 390, browser);
        if (slug === 'pak') await checkShort(engine.name(), nshUrl, slug, 844, 320, browser);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
