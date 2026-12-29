// Set LEGACY_UI_TEST_URL to include the Dioxus reference (or run it alone).
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const fixtures = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const viewports = [
  { width: 1440, height: 960, theme: 'dark' },
  { width: 390, height: 844, theme: 'light' },
];
const tools = {
  pak: { name: 'PAK Archive', properties: '归档属性', badge: 'PAK ARCHIVE',
    files: ['sample.pak'], maxWidth: 470, outer: 18, header: 73, footer: 69, action: 40,
    height: { properties: [338.4, 421.8], folder: 266.4, rename: 239, delete: 228, dirty: [228, 241] },
    cjk: { properties: [9, 11], folder: 7, rename: 7, delete: 5, dirty: 5 } },
  dzip: { name: 'DZip Archive', properties: '归档设置', badge: 'DZIP ARCHIVE',
    files: ['split.dz', 'split.001'], maxWidth: 460, outer: 20, header: 71, footer: 61, action: 34,
    height: { properties: [444.95, 506.95], rename: 247.95, delete: 206, dirty: 206 },
    cjk: { properties: 11, rename: 7, delete: 5, dirty: 5 } },
};
// Both archive types use the same header, actions and field spacing.
const sheets = {
  pak: { properties: [350, 440], folder: [277, 295], rename: 222, delete: [206, 226], dirty: [206, 226] },
  dzip: { properties: [520, 636], rename: [277, 295], delete: [206, 226], dirty: [206, 226] },
};
function metrics(slug, legacy) {
  const spec = tools[slug];
  if (legacy) return spec;
  return { ...spec, badge: spec.name, outer: 16, maxWidth: 510, header: 76, footer: 72, action: 40, height: sheets[slug] };
}
const titles = { folder: '新建文件夹', rename: '重命名', delete: '删除项目', dirty: '尚未保存' };
const buttons = { properties: '应用', folder: '创建', rename: '应用', delete: '删除', dirty: '放弃更改' };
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

async function workspace(page, url, slug, legacy) {
  const spec = tools[slug];
  const nav = legacy ? page.locator('.tk-appbar-start button') : page.getByTestId('lawnforge-nav-toggle');
  const sidebar = legacy ? page.locator('#tk-sidebar') : page.getByTestId('lawnforge-sidebar');
  const app = legacy
    ? page.locator('.tk-tool-slot--active').filter({ has: page.locator(`.${slug}-page`) })
    : page.getByTestId(`${slug}-workspace`);
  const ready = async () => {
    await page.goto(url);
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') !== 'true') await nav.click();
    await button(sidebar, spec.name).click();
    if (legacy) await page.waitForFunction(slug => {
      const pane = document.querySelector(`.tk-tool-slot--active .${slug}-page`);
      const card = pane?.querySelector(`.${slug}-workspace-card`);
      return pane && card && getComputedStyle(pane).display === 'grid' && getComputedStyle(card).borderRadius !== '0px';
    }, slug, { timeout: 3500 });
  };
  try {
    await ready();
  } catch (error) {
    // The legacy WASM shell can become actionable before individual CSS files
    // arrive on a heavily loaded static test host. Do not measure that state.
    if (!legacy || error.name !== 'TimeoutError') throw error;
    await ready();
  }
  const paths = spec.files.map(name => resolve(fixtures, name));
  if (legacy) await app.locator(`.${slug}-file-input`).first().setInputFiles(paths);
  else {
    const pending = page.waitForEvent('filechooser');
    await app.getByTestId('archive-open').or(app.getByTestId('archive-open-tab')).click();
    await (await pending).setFiles(paths);
  }
  const tab = app.getByRole('tab', { name: spec.files[0], exact: true });
  await tab.waitFor();
  // NSH's native modal lives in a portal; the reference lives inside its tool slot.
  const dialog = legacy ? app.locator(`.${slug}-dialog`) : page.getByTestId('archive-edit-dialog');
  const part = (name, css) => legacy ? dialog.locator(css) : dialog.getByTestId(`archive-dialog-${name}`);
  const header = part('header', 'header');
  const footer = part('footer', 'footer');
  const close = button(header, '关闭');
  const backdrop = legacy ? app.locator(`.${slug}-dialog-backdrop`) : page.getByTestId('archive-dialog-backdrop');
  const scrim = legacy ? backdrop : page.getByTestId('archive-dialog-scrim');
  const openAction = async name => {
    if (!legacy) {
      const key = name === '新建文件夹' ? 'archive-create-folder' : 'archive-quick-properties';
      return app.getByTestId(key).click();
    }
    const handle = app.locator('.ui-tool-drawer-handle');
    if (await handle.getAttribute('aria-expanded') !== 'true') await handle.click();
    await button(app.locator('.ui-tool-drawer-body'), name).click();
  };
  const command = async name => {
    if (legacy && await app.locator('.ui-tool-drawer-handle').getAttribute('aria-expanded') === 'true') {
      await app.locator('.ui-tool-drawer-header button').click();
      await app.locator('.ui-tool-drawer-body').waitFor({ state: 'hidden' });
    }
    const row = legacy ? app.locator(`.${slug}-table-row`).first()
      : app.getByTestId('archive-directory-row').or(app.getByTestId('archive-file-row')).first();
    await row.click({ button: 'right', position: { x: 110, y: 14 } });
    if (legacy) await button(app.locator(`.${slug}-context-menu`), name).click();
    else await page.getByRole('menu').getByRole('menuitem', { name, exact: true }).click();
  };
  return { app, dialog, tab, header, footer, close, backdrop, scrim, part, openAction, command,
    input: dialog.locator('input:not([type=checkbox])').first() };
}

async function checkDialog(page, ui, slug, variant, screen, legacy, engine) {
  const spec = metrics(slug, legacy);
  const pak = slug === 'pak';
  const narrow = screen.width < 600;
  const dark = screen.theme === 'dark';
  // Dioxus leaves CJK line boxes at the browser's default font metrics;
  // the native NSH elements use explicit line heights on all platforms.
  const chromeCjk = legacy && engine === 'chromium';
  const title = titles[variant] || spec.properties;
  const submit = button(ui.footer, buttons[variant]);
  const cancel = button(ui.footer, '取消');
  const name = `${engine} ${legacy ? 'Dioxus' : 'NSH'} ${slug} ${screen.width} ${variant}`;
  await ui.dialog.waitFor();
  if (legacy) await page.waitForFunction(slug => {
    const dialog = document.querySelector(`.tk-tool-slot--active .${slug}-dialog`);
    return dialog && getComputedStyle(dialog).borderTopLeftRadius === '28px'
      && getComputedStyle(dialog.parentElement).position === 'fixed';
  }, slug);
  await page.getByRole('dialog', { name: title, exact: true }).waitFor();
  await ui.header.getByText(spec.badge, { exact: true }).waitFor();
  await focus(variant === 'folder' || variant === 'rename' ? ui.input : ui.close);
  if (variant === 'properties' || variant === 'dirty') {
    await wrapTab(page, ui.close, submit);
    if (variant === 'properties') {
      // Only the endpoints wrap. The first real field still follows Close.
      const first = pak ? ui.dialog.locator('.ui-select-trigger, [role=combobox]').first() : ui.input;
      await page.keyboard.press('Tab');
      await focus(first);
      await page.keyboard.press('Shift+Tab');
      await focus(ui.close);
    }
  }
  await settle(page);

  const body = ui.part('body', `.${slug}-dialog-body`);
  const [frame, head, content, foot, x, secondary, primary, backdrop, scrim] = await Promise.all([
    ui.dialog, ui.header, body, ui.footer, ui.close, cancel, submit, ui.backdrop, ui.scrim,
  ].map(measure));
  const expectedWidth = Math.min(screen.width - 2 * spec.outer, spec.maxWidth);
  const choose = n => Array.isArray(n) ? n[Number(narrow)] : n;
  const expectedHeight = choose(spec.height[variant]) + (chromeCjk ? choose(spec.cjk[variant]) : 0);
  near(frame.width, expectedWidth, `${name}: dialog width`);
  near(frame.x, (screen.width - frame.width) / 2, `${name}: horizontally centered`);
  near(frame.y, (screen.height - frame.height) / 2, `${name}: vertically centered`);
  near(frame.height, expectedHeight, `${name}: height`, legacy ? 2 : 3);
  near(frame.radius, 28, `${name}: radius`, 0.1);
  color(frame.fill, dark ? (legacy ? [21, 22, 24] : [26, 27, 29]) : [255, 255, 255], `${name}: solid surface`);
  color(frame.stroke, dark ? [48, 50, 53] : [221, 223, 226], `${name}: panel border`);
  near(head.height, spec.header + (chromeCjk ? 5 : 0), `${name}: header`);
  near(foot.height, spec.footer, `${name}: footer`);
  near(content.y, bottom(head), `${name}: header/body join`);
  near(foot.y, bottom(content), `${name}: body/footer join`);
  near(x.width, legacy ? (pak ? 34 : 32) : 40, `${name}: X width`);
  near(x.height, 40, `${name}: X height`);
  near(secondary.height, spec.action, `${name}: cancel height`);
  near(primary.height, spec.action, `${name}: confirm height`);
  near(secondary.width, legacy && !pak ? 52 : 88, `${name}: cancel width`);
  near(primary.width, !legacy || pak ? 88 : variant === 'dirty' ? 76 : 52, `${name}: confirm width`);
  near(primary.x - right(secondary), 8, `${name}: footer action gap`);
  if (legacy) assert.ok(secondary.radius > secondary.height, `${name}: pill-shaped footer controls`);
  else for (const action of [primary, secondary]) near(action.radius, action.height / 2, `${name}: round action ends`);
  near(backdrop.width, screen.width, `${name}: full-width backdrop interaction`);
  near(backdrop.height, screen.height, `${name}: full-height backdrop interaction`);
  if (!legacy) near(scrim.y, narrow ? 70 : 76, `${name}: paint below the sharp appbar`);
  assert.equal(scrim.blur, legacy ? `blur(${pak ? 12 : 7}px)` : 'none', `${name}: backdrop blur`);
  if (legacy) color(scrim.fill, pak ? (dark ? [18, 19, 20] : [244, 245, 246]) : [3, 8, 14], `${name}: backdrop tint`, 0.62);
  else color(scrim.fill, [0, 0, 0], `${name}: neutral backdrop`, 0.32);
  if (variant === 'rename' || variant === 'folder') {
    // NSH Input has a root for the native surface and an actual HTML input inside.
    const field = legacy ? ui.input : ui.part('input', 'input');
    const bounds = await measure(field);
    near(bounds.height, 40, `${name}: full input height`);
    near(bounds.radius, 12, `${name}: input radius`);
    near(bounds.width, content.width - 2 * (legacy ? (pak ? 18 : 15) : 20), `${name}: full input width`);
  }
  if (variant === 'delete' || variant === 'dirty') {
    const warning = await measure(ui.part('warning', `.${slug}-delete-warning`));
    if (legacy) {
      near(warning.height, pak ? (narrow && variant === 'dirty' ? 61 : 48) : 42, `${name}: warning card`);
      near(warning.radius, pak ? 13 : 12, `${name}: warning radius`);
      color(primary.fill, pak ? [168, 72, 86] : [198, 80, 88], `${name}: destructive fill`);
    } else {
      near(warning.height, narrow ? 68 : 48, `${name}: warning card`);
      near(warning.radius, 18, `${name}: warning radius`);
      color(primary.fill, dark ? [255, 137, 125] : [186, 26, 26], `${name}: destructive fill`);
    }
  }
  if (variant === 'properties') {
    if (!legacy && !pak) {
      const toggle = ui.dialog.getByTestId('archive-dialog-common-buffer');
      near((await toggle.boundingBox()).height, 44, 'DZip settings use the regular switch row');
    }
    const gap = legacy ? (pak ? 10 : 9) : 12;
    const grid = ui.part('form-grid', `.${slug}-form-grid`);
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

async function check(engine, url, slug, screen, legacy, browser) {
  const spec = tools[slug];
  const page = await browser.newPage({ viewport: { width: screen.width, height: screen.height },
    colorScheme: screen.theme, locale: 'zh-CN', reducedMotion: 'reduce' });
  page.setDefaultTimeout(9000);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const measureDialog = (ui, variant) => checkDialog(page, ui, slug, variant, screen, legacy, engine);
  try {
    await page.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'zh-CN');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
    }, screen.theme);
    const ui = await workspace(page, url, slug, legacy);
    const dismiss = async action => {
      await action();
      await ui.dialog.waitFor({ state: 'hidden' });
      await ui.tab.waitFor();
    };
    await ui.openAction(spec.properties);
    if (!legacy && screen.width >= 900) {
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
    if (slug === 'pak') {
      await ui.openAction('新建文件夹');
      await measureDialog(ui, 'folder');
      await dismiss(() => ui.close.click());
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
    console.log(`${engine} ${legacy ? 'Dioxus' : 'NSH'} ${slug} ${screen.width}: dialog appearance, focus and dismissal passed`);
  } catch (error) {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${engine}-${legacy ? 'old' : 'nsh'}-${slug}-${screen.width}-failure.png`) }).catch(() => {});
    throw new Error(`${engine} ${legacy ? 'Dioxus' : 'NSH'} ${slug} ${screen.width}: ${error.message}`, { cause: error });
  } finally {
    await page.close();
  }
}

async function checkShort(engine, url, slug, width, height, browser) {
  const spec = metrics(slug, false);
  const fits = slug === 'pak' && width === 844 && height === 390;
  const page = await browser.newPage({ viewport: { width, height: 844 }, locale: 'zh-CN', reducedMotion: 'reduce' });
  page.setDefaultTimeout(9000);
  const name = `${engine} NSH ${slug} ${width}x${height}`;
  try {
    const ui = await workspace(page, url, slug, false);
    await ui.openAction(spec.properties);
    await ui.dialog.waitFor();
    await page.setViewportSize({ width, height });
    await settle(page);
    const scroll = ui.dialog.getByTestId('archive-dialog-scroll');
    const cancel = button(ui.footer, '取消');
    const submit = button(ui.footer, '应用');
    const [frame, header, viewport, footer, closeButton, confirm] = await Promise.all([
      ui.dialog, ui.header, scroll, ui.footer, cancel, submit,
    ].map(measure));
    const inset = fits ? (height - spec.height.properties[0]) / 2 : spec.outer;
    near(frame.y, inset, `${name}: upper window inset`);
    near(bottom(frame), height - inset, `${name}: lower window inset`);
    near(header.height, spec.header, `${name}: header remains fixed`);
    near(footer.height, spec.footer, `${name}: footer remains fixed`);
    near(viewport.y, bottom(header), `${name}: scroll starts after header`);
    near(bottom(viewport), footer.y, `${name}: scroll stops before footer`);
    near(bottom(footer) + 1, bottom(frame), `${name}: footer inside frame`);
    assert.ok(bottom(closeButton) < bottom(frame) && bottom(confirm) < bottom(frame), `${name}: both actions fit`);
    const [first, second] = await ui.part('form-grid', '').evaluate(node => [...node.children].slice(0, 2).map(child => child.getBoundingClientRect().toJSON()));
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
      for (const [url, legacy] of [[legacyUrl, true], [nshUrl, false]]) {
        if (!url) continue;
        for (const slug of Object.keys(tools)) {
          for (const viewport of viewports) await check(engine.name(), url, slug, viewport, legacy, browser);
          // The old dialogs themselves clip at these heights. Keep the paired
          // ordinary-height checks, and require that NSH fixes both orientations.
          if (!legacy) {
            await checkShort(engine.name(), url, slug, 390, 390, browser);
            await checkShort(engine.name(), url, slug, 844, 390, browser);
            if (slug === 'pak') await checkShort(engine.name(), url, slug, 844, 320, browser);
          }
        }
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
