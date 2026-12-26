const assert = require('node:assert/strict');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
const files = (...names) => names.map(name => resolve(fixtures, name));
const near = (value, expected, what, tolerance = 1) =>
  assert.ok(Math.abs(value - expected) <= tolerance, `${what}: expected ${expected}, observed ${value}`);
const band = (height, tolerance = 1) => [height - tolerance, height + tolerance];

async function dzipReference(page) {
  return page.evaluate(() => {
    // Use a browser CSS line box to represent the legacy `normal` leading;
    // Chrome and WebKit (and their installed CJK fallback fonts) differ.
    const span = document.createElement('span');
    span.style.cssText = 'position:fixed;display:block;visibility:hidden;white-space:nowrap';
    span.style.fontFamily = '"Roboto Flex", -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans", "Liberation Sans", Arial, sans-serif';
    document.body.append(span);
    const normal = (text, size, weight) => {
      span.textContent = text;
      span.style.fontSize = `${size}px`;
      span.style.fontWeight = String(weight);
      return span.offsetHeight;
    };
    try {
      const small = normal('数据块', 9, 400);
      const card = 20 + Math.max(31, normal('文件', 10, 400) + normal('2', 13, 700) + 2);
      return { overview: 269 + 6 * small, directory: 231 + 2 * small, phoneSummary: 2 * card + 8, pakPill: small + 16 };
    } finally {
      span.remove();
    }
  });
}

async function layout(page, slug, requirements) {
  const measured = await page.waitForFunction(({ slug, requirements }) => {
    // Resizing can briefly retain the old workspace while the new stage lays out.
    const roots = document.querySelectorAll(`[data-testid="${slug}-workspace"]`);
    if (roots.length !== 1) return false;
    const [root] = roots;
    const read = name => root.querySelector(`[data-testid="archive-${name}"]`)?.getBoundingClientRect().toJSON();
    const result = Object.fromEntries(['workspace-card', 'volume-warning', 'summary', 'browser-grid', 'file-table',
      'list-toolbar', 'search', 'table-head', 'directory-row', 'file-row', 'inspector'].map(name => [name, read(name)]));
    const valid = Object.entries(requirements).every(([key, [min, max]]) => {
      const bounds = result[key];
      return bounds && bounds.height >= min && bounds.height <= max;
    });
    return valid && result;
  }, { slug, requirements }).catch(async error => {
    const dimensions = await page.getByTestId(`${slug}-workspace`).first().evaluate((root, names) =>
      Object.fromEntries(names.map(name => [name, root.querySelector(`[data-testid="archive-${name}"]`)?.getBoundingClientRect().height])),
    Object.keys(requirements));
    throw new Error(`${slug} ${JSON.stringify(requirements)} did not match ${JSON.stringify(dimensions)}`, { cause: error });
  });
  const result = await measured.jsonValue();
  await measured.dispose();
  return result;
}

async function route(page, slug, name) {
  const sidebar = page.getByTestId('toolkit-sidebar');
  const toggle = page.getByTestId('toolkit-nav-toggle');
  await toggle.waitFor();
  if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
  await sidebar.getByRole('button', { name, exact: true }).click();
  return page.getByTestId(`${slug}-workspace`);
}

async function open(page, workspace, last, names) {
  const picking = page.waitForEvent('filechooser');
  await workspace.getByTestId('archive-open-tab').click();
  await (await picking).setFiles(files(...names));
  await workspace.getByRole('tab', { name: last, exact: true }).waitFor();
}

function holdArchiveRead() {
  let paused = null;
  const nativeRead = Blob.prototype.arrayBuffer;
  Blob.prototype.arrayBuffer = function (...args) {
    const reading = () => Reflect.apply(nativeRead, this, args);
    if (!paused || paused.name !== this.name) return reading();
    const pending = paused;
    return pending.ready.then(reading);
  };
  window.__pauseArchiveRead = name => {
    let release;
    const ready = new Promise(resolve => { release = resolve; });
    paused = { name, ready, release };
  };
  window.__releaseArchiveRead = () => {
    paused?.release();
    paused = null;
  };
}

async function showBusyWhileReading(page, workspace, slug, names) {
  const busy = workspace.getByTestId('archive-busy-presentation');
  const picker = page.waitForEvent('filechooser');
  await workspace.getByTestId('archive-open-tab').click();
  const choice = await picker;
  assert.equal(await busy.isVisible(), false, 'the system picker is not a running archive task');
  await page.evaluate(name => window.__pauseArchiveRead(name), names[0]);
  try {
    await choice.setFiles(files(...names));
    await busy.waitFor();
    const [card, frame, spinner] = await Promise.all([
      workspace.getByTestId('archive-workspace-card').boundingBox(), busy.boundingBox(),
      busy.getByTestId('archive-busy-spinner').boundingBox(),
    ]);
    assert.ok(card && frame && spinner);
    near(spinner.width, slug === 'dzip' ? 18 : 7, 'legacy archive spinner diameter');
    if (slug === 'dzip') {
      near(frame.x - card.x, 1, 'DZip busy veil inside frame border');
      near(frame.height + 2, card.height, 'DZip busy veil covers workspace');
      assert.equal(await busy.evaluate(el => {
        const { x, y } = el.getBoundingClientRect();
        return document.elementFromPoint(x + 10, y + 10) === el;
      }), true, 'DZip veil consumes pointer events');
    } else {
      near(card.x + card.width - (frame.x + frame.width), 21, 'PAK busy pill right inset');
      near(frame.y - card.y, 16, 'PAK busy pill top inset');
      near(frame.height, (await dzipReference(page)).pakPill, 'PAK indicator follows the browser font metrics');
      assert.equal(await busy.evaluate(el => getComputedStyle(el).backgroundColor), 'rgb(21, 22, 24)', 'PAK indicator uses the opaque archive surface');
      assert.ok(frame.width < 150 && frame.height < 40, 'PAK busy pill does not cover the workspace');
    }
  } finally {
    await page.evaluate(() => window.__releaseArchiveRead());
  }
  await workspace.getByRole('tab', { name: names[0], exact: true }).waitFor();
  await busy.waitFor({ state: 'hidden' });
}

async function directoryLayout(workspace, slug) {
  const tree = workspace.getByTestId('archive-directories');
  const paint = tree.getByTestId('archive-directory-painted-row');
  await paint.nth(1).waitFor();
  const result = await tree.evaluate(el => {
    const box = element => element.getBoundingClientRect().toJSON();
    const find = key => el.querySelector(`[data-testid="archive-${key}"]`);
    const rows = [...el.querySelectorAll('[data-testid="archive-directory-painted-row"]')];
    return {
      tree: box(el), heading: box(find('panel-heading')), rows: rows.map(box),
      glyphs: rows.map(row => box(row.querySelector('[data-testid="archive-tree-glyph"]'))),
    };
  });
  const [root, folder] = result.rows;
  near(result.heading.height, slug === 'pak' ? 43 : 39, 'directory heading height');
  near(root.x - result.tree.x, 8, 'directory tree border and inset');
  near(root.y - result.heading.bottom, 7, 'gap before first directory');
  near(root.height, slug === 'pak' ? 32 : 31, 'directory row height');
  near(folder.y, root.bottom, 'directory rows have no extra gap');
  near(result.glyphs[1].x - result.glyphs[0].x, slug === 'pak' ? 10 : 0, 'first-level directory indentation');
}

async function entryPaint(page, workspace, slug, light) {
  const pak = slug === 'pak';
  const folder = workspace.getByTestId('archive-directory-row')
    .and(workspace.getByRole('button', { name: pak ? 'assets' : 'scene', exact: true }));
  const table = workspace.getByTestId('archive-file-table');
  const muted = light ? [90, 94, 100, 255] : [165, 168, 173, 255];
  const ink = light ? [23, 24, 26, 255] : [236, 238, 240, 255];
  const neutral = light ? [239, 240, 241] : [31, 32, 35];
  const soft = light ? [226, 248, 245, 255] : [32, 66, 64, 255];
  // Values sampled from the same assets/scene rows in the Dioxus build.
  const hovered = pak ? (light ? [232, 236, 237, 255] : [38, 44, 46, 255]) : [...neutral, 199];
  const selected = pak ? (light ? [234, 250, 248, 255] : [32, 56, 56, 255]) : soft;
  const frame = pak ? (light ? [254, 254, 254, 255] : [29, 30, 33, 255])
    : [...(light ? [255, 255, 255] : neutral), 153];
  const color = (actual, expected, what) => {
    const rgb = actual.match(/[\d.]+/g)?.map(Number);
    assert.ok(rgb && rgb.length >= 3, `${slug} ${what}: expected CSS rgb(a), got ${actual}`);
    const rgba = [...rgb.slice(0, 3), Math.round((rgb[3] ?? 1) * 255)];
    expected.forEach((value, index) => near(rgba[index], value, `${slug} ${what} rgba[${index}]`));
  };
  const repaint = () => page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const read = row => row.evaluate(el => {
    const style = getComputedStyle(el);
    const name = el.querySelector('[data-testid="archive-row-name"]');
    const border = getComputedStyle(el.querySelector(':scope > .nsh-border') || el);
    const badge = el.querySelector('[data-testid="archive-row-icon"]');
    return { fill: style.backgroundColor, border: border.borderTopColor,
      ink: getComputedStyle(name.querySelector('.nsh-run') || name).color,
      badge: getComputedStyle(badge).backgroundColor,
      badgeWidth: badge.getBoundingClientRect().width,
      glyphWidth: badge.firstElementChild.getBoundingClientRect().width,
      focused: document.activeElement === el, hovered: el.matches(':hover'),
      selected: el.getAttribute('aria-selected') === 'true' };
  });
  const expect = async (row, name, fill, text, picked, over) => {
    await repaint();
    const state = await read(row);
    assert.equal(state.selected, picked, `${slug} ${name} selection`);
    assert.equal(state.hovered, over, `${slug} ${name} pointer state`);
    color(state.fill, fill, `${name} fill`);
    color(state.ink, text, `${name} name ink`);
    color(state.border, picked ? [51, 204, 187, pak ? 87 : 71] : [0, 0, 0, 0], `${name} stroke`);
    return state;
  };
  await folder.waitFor();
  await page.mouse.move(2, 2);
  color(await table.evaluate(el => getComputedStyle(el).backgroundColor), frame, 'table surface');
  const idle = await expect(folder, 'idle folder', [0, 0, 0, 0], muted, false, false);
  color(idle.badge, pak ? soft : [168, 117, 32, 46], 'folder badge');
  near(idle.badgeWidth, pak ? 28 : 27, `${slug} folder badge width`);
  near(idle.glyphWidth, pak ? 14 : 15, `${slug} folder glyph width`);
  await folder.hover({ position: { x: 85, y: 22 } });
  await expect(folder, 'hovered folder', hovered, pak ? ink : muted, false, true);
  await folder.click({ position: { x: 85, y: 22 } });
  await expect(folder, 'selected folder under stationary pointer', selected, ink, true, true);
  await page.mouse.move(2, 2);
  await expect(folder, 'selected folder after pointer leaves', selected, ink, true, false);
  await folder.focus();
  await page.keyboard.press('Tab');
  assert.equal((await expect(folder, 'selected folder after Tab', selected, ink, true, false)).focused, false);

  await folder.press('Enter');
  const file = workspace.getByTestId('archive-file-row')
    .and(workspace.getByRole('button', { name: pak ? 'config.txt' : 'extra.txt', exact: true }));
  await file.waitFor();
  const opened = await expect(file, 'file in opened folder', [0, 0, 0, 0], muted, false, false);
  color(opened.badge, pak ? [...neutral, 255] : soft, 'file badge');
  near(opened.badgeWidth, pak ? 28 : 27, `${slug} file badge width`);
  near(opened.glyphWidth, pak ? 14 : 15, `${slug} file glyph width`);
}

async function checkMiddleFrame(page, slug, width, phase) {
  await page.setViewportSize({ width, height: 960 });
  await page.waitForFunction(({ slug, width }) => {
    const root = document.querySelector(`[data-testid="${slug}-workspace"]`);
    return root && Math.abs(root.getBoundingClientRect().width - width) <= 1;
  }, { slug, width });
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const dimensions = await page.getByTestId(`${slug}-workspace`).evaluate(el => {
    const board = el.querySelector('[data-testid="archive-workspace-card"]').getBoundingClientRect();
    const tab = el.querySelector('[role="tablist"]').getBoundingClientRect();
    return [board.x, board.y, board.width, board.bottom, tab.x, tab.y, tab.width, tab.height];
  });
  const expected = [2, 133, width - 4, 946, 10, 88, width - 20, 34];
  expected.forEach((value, index) => near(dimensions[index], value, `${slug} ${phase} ${width}px frame[${index}]`));
}

async function checkEntryPresentation(browser) {
  const widths = [721, 850, 1024, 1200];
  for (const light of [false, true]) {
    const theme = light ? 'light' : 'dark';
    for (const [slug, title, input] of [
      ['dzip', 'DZip Archive', ['split.dz', 'split.001']],
      ['pak', 'PAK Archive', ['sample.pak']],
    ]) {
      const page = await browser.newPage({ viewport: light ? { width: 390, height: 844 } : { width: 1440, height: 960 },
        locale: 'en-US', colorScheme: theme, reducedMotion: 'reduce' });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.setDefaultTimeout(12_000);
      await page.addInitScript(theme => localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme), theme);
      try {
        await page.goto(url);
        const workspace = await route(page, slug, title);
        const nav = page.getByTestId('toolkit-nav-toggle');
        if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
        await page.getByTestId('toolkit-sidebar').waitFor({ state: 'hidden' });
        if (!light) for (const width of widths) await checkMiddleFrame(page, slug, width, 'empty');
        await open(page, workspace, input[0], input);
        await workspace.getByTestId('archive-file-table').waitFor();
        if (!light) {
          for (const width of widths.slice().reverse()) await checkMiddleFrame(page, slug, width, 'loaded');
          await page.setViewportSize({ width: 1440, height: 960 });
          await page.waitForFunction(slug => document.querySelector(`[data-testid="${slug}-workspace"]`)?.getBoundingClientRect().width > 1000, slug);
          if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
          await page.waitForFunction(slug => document.querySelector(`[data-testid="${slug}-workspace"]`)?.getBoundingClientRect().width > 1300, slug);
        }
        await entryPaint(page, workspace, slug, light);
        assert.deepEqual(errors, [], `${slug} ${theme} entry presentation errors`);
      } finally {
        await page.close();
      }
    }
  }
}

async function check(engine) {
  const options = engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {};
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce' });
    page.setDefaultTimeout(12_000);
    await page.addInitScript(holdArchiveRead);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const dzip = await route(page, 'dzip', 'DZip Archive');
    await showBusyWhileReading(page, dzip, 'dzip', ['split.dz', 'split.001']);
    await dzip.getByTestId('archive-status').getByText('已打开 split.dz · 2 个文件 · 2 个分卷', { exact: true }).waitFor();
    await directoryLayout(dzip, 'dzip');
    const old = await dzipReference(page);
    const root = await layout(page, 'dzip', { 'browser-grid': band(old.overview), 'directory-row': [43, 43] });
    assert.equal(root['volume-warning'], undefined);
    near(root['directory-row'].y - root['table-head'].bottom, 4, 'DZip row inset');
    near(root['directory-row'].x - root['file-table'].x, 5, 'DZip rounded row horizontal inset');
    near(root['browser-grid'].bottom, root.inspector.bottom, 'DZip overview sets natural row height');
    assert.ok(root['workspace-card'].bottom - root['browser-grid'].bottom > 350, 'DZip complete data does not consume the fill track');
    const scene = dzip.getByRole('button', { name: 'scene', exact: true }).and(dzip.getByTestId('archive-directory-row'));
    await scene.click();
    await layout(page, 'dzip', { 'browser-grid': band(old.directory) });
    await scene.press('Enter');
    await layout(page, 'dzip', { 'browser-grid': band(old.overview), 'file-row': [43, 43] });
    await dzip.getByTestId('archive-breadcrumb').getByRole('button', { name: 'split.dz', exact: true }).click();

    await page.setViewportSize({ width: 390, height: 844 });
    const narrow = await layout(page, 'dzip', { 'browser-grid': band(165), summary: band(old.phoneSummary), 'directory-row': [43, 43] });
    assert.equal(narrow.inspector, undefined);
    near(narrow['list-toolbar'].height, 81, 'DZip phone toolbar stacks breadcrumbs and search');
    near(narrow['browser-grid'].y - narrow.summary.bottom, 10, 'DZip phone summary spacing');
    const pan = dzip.getByTestId('archive-entry-pan');
    await pan.evaluate(el => { el.scrollLeft = 140; });
    await page.waitForFunction(() => document.querySelector('[data-testid="archive-entry-pan"]')?.scrollLeft > 100);
    await pan.evaluate(el => { el.scrollLeft = 0; });
    await dzip.getByTestId('archive-search').locator('input').fill('no matches');
    await dzip.getByText('没有匹配项', { exact: true }).waitFor();
    await layout(page, 'dzip', { 'browser-grid': [301, 303] });

    await dzip.getByRole('button', { name: '关闭 split.dz', exact: true }).click();
    await dzip.getByRole('tab', { name: 'split.dz', exact: true }).waitFor({ state: 'hidden' });
    await open(page, dzip, 'split.dz', ['split.dz']);
    const partial = await layout(page, 'dzip', { 'browser-grid': [440, 600], 'volume-warning': [32, 50] });
    near(partial['browser-grid'].y - partial['volume-warning'].bottom, 10, 'DZip partial volume warning spacing');
    near(partial['workspace-card'].bottom - partial['browser-grid'].bottom, 8, 'DZip partial volumes put the browser in the fill track');

    const pak = await route(page, 'pak', 'PAK Archive');
    await showBusyWhileReading(page, pak, 'pak', ['sample.pak']);
    await pak.getByTestId('archive-status').getByText('已打开 sample.pak · 3 个条目', { exact: true }).waitFor();
    const phonePak = await layout(page, 'pak', { 'table-head': [34, 34], 'directory-row': [46, 46], 'browser-grid': [675, 710] });
    assert.equal(phonePak.summary, undefined);
    near(phonePak['list-toolbar'].height, 47, 'PAK phone toolbar stays horizontal');
    near(phonePak['directory-row'].y - phonePak['table-head'].bottom, 5, 'PAK row starts inside the table inset');
    near(phonePak['directory-row'].x - phonePak['file-table'].x, 6, 'PAK rounded row horizontal inset');
    await page.setViewportSize({ width: 1440, height: 960 });
    await layout(page, 'pak', { 'browser-grid': [710, 712], summary: [54, 54], 'directory-row': [46, 46] });
    await directoryLayout(pak, 'pak');
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: DZip natural and fill tracks, partial volumes, phone and PAK file rows passed`);
    await page.close();
    await checkEntryPresentation(browser);
    console.log(`${engine.name()}: PAK and DZip row paint, badges, keyboard selection and middle frames passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
