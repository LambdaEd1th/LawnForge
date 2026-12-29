const assert = require('node:assert/strict');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
const files = (...names) => names.map(name => resolve(fixtures, name));
const near = (value, expected, what, tolerance = 1) =>
  assert.ok(Math.abs(value - expected) <= tolerance, `${what}: expected ${expected}, observed ${value}`);
const band = (height, tolerance = 1) => [height - tolerance, height + tolerance];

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
  const sidebar = page.getByTestId('lawnforge-sidebar');
  const toggle = page.getByTestId('lawnforge-nav-toggle');
  await toggle.waitFor();
  if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
  await sidebar.getByRole('button', { name, exact: true }).click();
  return page.getByTestId(`${slug}-workspace`);
}

async function open(page, workspace, last, names) {
  const picking = page.waitForEvent('filechooser');
  await workspace.getByTestId('archive-open').or(workspace.getByTestId('archive-open-tab')).click();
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
  await workspace.getByTestId('archive-open').or(workspace.getByTestId('archive-open-tab')).click();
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
    near(spinner.width, slug === 'dzip' ? 18 : 7, 'archive spinner diameter');
    if (slug === 'dzip') {
      near(frame.x - card.x, 0, 'DZip busy veil inside frame');
      near(frame.height, card.height, 'DZip busy veil covers workspace');
      assert.equal(await busy.evaluate(el => {
        const { x, y } = el.getBoundingClientRect();
        return document.elementFromPoint(x + 10, y + 10) === el;
      }), true, 'DZip veil consumes pointer events');
    } else {
      near(card.x + card.width - (frame.x + frame.width), 20, 'PAK busy pill right inset');
      near(frame.y - card.y, 15, 'PAK busy pill top inset');
      near(frame.height, 32, 'PAK indicator height');
      assert.equal(await busy.evaluate(el => getComputedStyle(el).backgroundColor), 'rgb(21, 22, 24)', 'PAK indicator uses the opaque archive surface');
      assert.ok(frame.width < 150 && frame.height < 40, 'PAK busy pill does not cover the workspace');
    }
  } finally {
    await page.evaluate(() => window.__releaseArchiveRead());
  }
  await workspace.getByRole('tab', { name: names[0], exact: true }).waitFor();
  await busy.waitFor({ state: 'hidden' });
}

async function directoryLayout(workspace) {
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
  near(result.heading.height, 56, 'directory heading height');
  near(root.x - result.tree.x, 7, 'directory tree border and inset');
  near(root.y - result.heading.bottom, 7, 'gap before first directory');
  near(root.height, 40, 'directory row height');
  near(folder.y, root.bottom, 'directory rows have no extra gap');
  near(result.glyphs[1].x - result.glyphs[0].x, 10, 'first-level directory indentation');
}

async function entryPaint(page, workspace, slug, light) {
  const pak = slug === 'pak';
  const folder = workspace.getByTestId('archive-directory-row')
    .and(workspace.getByRole('button', { name: pak ? 'assets' : 'scene', exact: true }));
  const table = workspace.getByTestId('archive-file-table');
  const ink = light ? [23, 24, 26, 255] : [236, 238, 240, 255];
  const soft = light ? [224, 247, 245, 255] : [32, 66, 64, 255];
  const hovered = light ? [233, 234, 236, 255] : [39, 41, 43, 255];
  const selected = soft;
  const idleFill = [0,0,0,0];
  const frame = light ? [255,255,255,255] : [26,27,29,255];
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
      selected: el.getAttribute('aria-pressed') === 'true' };
  });
  const expect = async (row, name, fill, text, picked, over) => {
    await repaint();
    const state = await read(row);
    assert.equal(state.selected, picked, `${slug} ${name} selection`);
    assert.equal(state.hovered, over, `${slug} ${name} pointer state`);
    color(state.fill, fill, `${name} fill`);
    color(state.ink, text, `${name} name ink`);
    color(state.border, picked ? [51, 204, 187, 71] : [0, 0, 0, 0], `${name} stroke`);
    return state;
  };
  await folder.waitFor();
  await page.mouse.move(2, 2);
  color(await table.evaluate(el => getComputedStyle(el).backgroundColor), frame, 'table surface');
  const idle = await expect(folder, 'idle folder', idleFill, ink, false, false);
  const folderTint = light ? [126, 87, 0, 31] : [251, 191, 36, 31];
  color(idle.badge, [...folderTint.slice(0,3), 31], 'folder badge');
  near(idle.badgeWidth, 36, `${slug} folder badge width`);
  near(idle.glyphWidth, 19, `${slug} folder glyph width`);
  await folder.hover({ position: { x: 85, y: 22 } });
  await expect(folder, 'hovered folder', hovered, ink, false, true);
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
  const opened = await expect(file, 'file in opened folder', idleFill, ink, false, false);
  color(opened.badge, soft, 'file badge');
  near(opened.badgeWidth, 36, `${slug} file badge width`);
  near(opened.glyphWidth, 19, `${slug} file glyph width`);
}

async function checkMiddleFrame(page, slug, width, phase) {
  await page.setViewportSize({ width, height: 960 });
  await page.waitForFunction(({ slug, width }) => {
    const root = document.querySelector(`[data-testid="${slug}-workspace"]`);
    return root && Math.abs(root.getBoundingClientRect().width - width) <= 1;
  }, { slug, width });
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const { board, tabs, commands, lane, add } = await page.getByTestId(`${slug}-workspace`).evaluate(el => {
    const box = selector => el.querySelector(selector)?.getBoundingClientRect().toJSON();
    return {
      board: box('[data-testid="archive-workspace-card"]'),
      tabs: box('[role="tablist"]'),
      lane: box('[data-testid="document-tab-lane"]'),
      add: box('[data-testid="archive-open-tab"]'),
      commands: box('[data-testid="workspace-commands"]'),
    };
  });
  const entry = phase === 'empty';
  const description = `${slug} ${phase} ${width}px`;
  const expected = entry ? [8, 96, width - 16, 940] : [2, 133, width - 4, 946];
  const dimensions = [board.x, board.y, board.width, board.bottom];
  expected.forEach((value, i) => near(dimensions[i], value, `${description} frame[${i}]`));
  if (entry) {
    assert.ok(!tabs && !commands, description + ' has no document controls');
    return;
  }
  near(tabs.height, 34, description + ' tab list height');
  near(tabs.y, 88, description + ' tab list top');
  near(tabs.x, 10, description + ' tab inset');
  near(lane.right + 6, commands.x, description + ' command gap');
  assert.ok(add.x >= tabs.right && add.right <= lane.right + 1, description + ' add stays outside the scroll viewport');
  near(commands.right, width - 10, description + ' command group end');
  assert.ok(lane.width >= 2 * 150 + add.width, description + ' still has space for two tabs and Add');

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
      await page.addInitScript(theme => localStorage.setItem('lawnforge-appearance', theme), theme);
      try {
        await page.goto(url);
        const workspace = await route(page, slug, title);
        const nav = page.getByTestId('lawnforge-nav-toggle');
        if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
        await page.getByTestId('lawnforge-sidebar').waitFor({ state: 'hidden' });
        if (!light) for (const width of widths) await checkMiddleFrame(page, slug, width, 'empty');
        await open(page, workspace, input[0], input);
        await workspace.getByTestId('archive-file-table').waitFor();
        if (!light) {
          for (const width of widths.slice().reverse()) await checkMiddleFrame(page, slug, width, 'loaded');
          await page.setViewportSize({ width: 1440, height: 960 });
          // WebKit can resize the workspace one frame before the desktop rail opens.
          await nav.and(page.locator('[aria-expanded="true"]')).waitFor();
          await nav.click();
          await page.getByTestId('lawnforge-sidebar').waitFor({ state: 'hidden' });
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
    await dzip.getByTestId('archive-status').getByText('Opened split.dz · Files: 2 · Volumes: 2', { exact: true }).waitFor();
    await directoryLayout(dzip);
    const root = await layout(page, 'dzip', { 'browser-grid': band(688), 'directory-row': [56, 56] });
    assert.equal(root['volume-warning'], undefined);
    near(root['directory-row'].y - root['table-head'].bottom, 5, 'DZip row inset');
    near(root['directory-row'].x - root['file-table'].x, 7, 'DZip rounded row horizontal inset');
    near(root['browser-grid'].bottom, root.inspector.bottom, 'DZip list and inspector share a full-height row');
    near(root['workspace-card'].bottom - root['browser-grid'].bottom, 36, 'DZip status gets its own space');
    const scene = dzip.getByRole('button', { name: 'scene', exact: true }).and(dzip.getByTestId('archive-directory-row'));
    await scene.click();
    await layout(page, 'dzip', { 'browser-grid': band(root['browser-grid'].height) });
    await scene.press('Enter');
    await layout(page, 'dzip', { 'browser-grid': band(root['browser-grid'].height), 'file-row': [56, 56] });
    await dzip.getByTestId('archive-breadcrumb').getByRole('button', { name: 'split.dz', exact: true }).click();

    await page.setViewportSize({ width: 390, height: 844 });
    const narrow = await layout(page, 'dzip', { 'browser-grid': band(550), summary: band(62), 'directory-row': [56, 56] });
    assert.equal(narrow.inspector, undefined);
    near(narrow['workspace-card'].bottom - narrow['browser-grid'].bottom, 36, 'DZip phone status is below the table');
    near(narrow['list-toolbar'].height, 108, 'DZip navigation and filters');
    near(narrow['browser-grid'].y - narrow.summary.bottom, 60, 'DZip phone section control');
    near(narrow['directory-row'].width, narrow['file-table'].width - 14, 'DZip fits the entire name and metadata row');
    const entries = dzip.getByTestId('archive-entry-list');
    assert.ok(await entries.evaluate(node => node.scrollWidth <= node.clientWidth + 1), 'no sideways scrolling is required');
    await dzip.getByTestId('archive-scope').getByRole('combobox').click();
    await page.getByRole('option', { name: 'Volume 1', exact: true }).click();
    const aux = dzip.getByTestId('archive-file-row');
    await aux.and(dzip.getByRole('button', { name: 'extra.txt', exact: true })).click();
    assert.equal(await aux.count(), 1, 'volume filter spans every directory');
    await dzip.getByTestId('archive-show-properties').click();
    await dzip.getByTestId('archive-inspector').getByText('extra.txt', { exact: true }).waitFor();
    assert.ok(!await dzip.getByTestId('archive-file-table').isVisible());
    await dzip.getByTestId('archive-show-entries').click();
    assert.equal(await aux.getAttribute('aria-pressed'), 'true');
    await dzip.getByTestId('archive-grid-mode').click();
    await layout(page, 'dzip', {'file-row': band(110)});
    await dzip.getByTestId('archive-list-mode').click();
    await dzip.getByTestId('archive-search').locator('input').fill('no matches');
    await dzip.getByText('No matches', { exact: true }).waitFor();
    await layout(page, 'dzip', { 'browser-grid': band(narrow['browser-grid'].height) });
    await dzip.getByRole('button', { name: 'Close split.dz', exact: true }).click();
    await dzip.getByRole('tab', { name: 'split.dz', exact: true }).waitFor({ state: 'hidden' });
    await open(page, dzip, 'split.dz', ['split.dz']);
    const partial = await layout(page, 'dzip', { 'browser-grid': [440, 540], 'volume-warning': [32, 54] });
    near(partial['browser-grid'].y - partial['volume-warning'].bottom, 9, 'DZip partial volume warning spacing');
    near(partial['workspace-card'].bottom - partial['browser-grid'].bottom, 36, 'DZip partial volume status');

    const pak = await route(page, 'pak', 'PAK Archive');
    await showBusyWhileReading(page, pak, 'pak', ['sample.pak']);
    await pak.getByTestId('archive-status').getByText('Opened sample.pak · Entries: 3', { exact: true }).waitFor();
    const phonePak = await layout(page, 'pak', { 'table-head': band(38), 'directory-row': band(56), 'browser-grid': band(550) });
    near(phonePak['list-toolbar'].height, 108, 'PAK phone toolbar');
    near(phonePak['directory-row'].y - phonePak['table-head'].bottom, 5, 'PAK row starts inside the view');
    near(phonePak['directory-row'].width, phonePak['file-table'].width - 14, 'PAK always uses full-width list rows');
    for (const mode of ['grid', 'list']) {
      assert.equal(await pak.getByTestId('archive-' + mode + '-mode').count(), 0, 'PAK has no view switch');
    }
    await pak.getByTestId('archive-scope').getByRole('combobox').click();
    await page.getByRole('option', { name: 'All files', exact: true }).click();
    await pak.getByTestId('archive-file-row').nth(2).waitFor();
    assert.equal(await pak.getByTestId('archive-file-row').count(), 3);
    await layout(page, 'pak', {'file-row': band(56)});
    await pak.getByTestId('archive-show-folders').click();
    await pak.getByTestId('archive-directories').getByText('assets', {exact:true}).click();
    await pak.getByTestId('archive-file-row').nth(1).waitFor();
    assert.equal(await pak.getByTestId('archive-file-row').count(), 2, 'entering a folder clears the flat scope');
    await page.setViewportSize({ width: 1440, height: 960 });
    await layout(page, 'pak', { 'browser-grid': band(688), summary: band(68), 'file-row': band(56) });
    await directoryLayout(pak);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: DZip responsive fill tracks, partial volumes, phone and PAK file rows passed`);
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
