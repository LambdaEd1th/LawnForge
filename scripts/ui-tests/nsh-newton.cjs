const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixtures = process.env.NSH_NEWTON_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-newton-fixtures');
const snapshots = process.env.NSH_SCREENSHOT_DIR;
const sample = {
  slot_count: 2,
  groups: [
    { type: 'composite', id: 'PLAYERS', subgroups: [{ id: 'PLAYERS_COMMON' }] },
    { type: 'simple', id: 'PLAYERS_COMMON', parent: 'PLAYERS', resources: [
      { type: 'Image', slot: 0, id: 'IMAGE_ATLAS', path: 'images/atlas.ptx', width: 128, height: 128, atlas: true },
      { type: 'Image', slot: 1, id: 'IMAGE_SPROUT', path: 'images/sprout', parent: 'IMAGE_ATLAS',
        ax: 6, ay: 12, aw: 32, ah: 20, x: -2, y: 3, cols: 1, rows: 1 },
    ] },
  ],
};

function controls(page, engine) {
  const id = name => page.getByTestId(name);
  const app = id('newton-workspace');
  const button = (scope, name) => scope.getByRole('button', { name, exact: true });
  const tab = name => app.getByRole('tab', { name, exact: true });
  const inspector = app.getByTestId('newton-inspector');
  const field = name => inspector.getByRole('textbox', { name, exact: true });
  const group = name => id('newton-group-row').and(button(app, name));
  const record = name => id('newton-record-row').and(button(app, name));
  const dirty = value => id('newton-dirty').filter({ hasText: value }).waitFor();
  const status = message => id('newton-status').filter({ hasText: message }).waitFor();
  const capture = name => snapshots && page.screenshot({ path: resolve(snapshots, `${engine}-${name}.png`) });
  const route = async name => {
    const sidebar = id('toolkit-sidebar');
    const toggle = id('toolkit-nav-toggle');
    await toggle.waitFor();
    if (!await sidebar.isVisible()) await toggle.click();
    await button(sidebar, name).click();
  };
  const picker = async (trigger, name, buffer) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles({ name, buffer, mimeType: 'application/octet-stream' });
  };
  const open = async (name, bytes) => {
    const first = id('newton-open');
    await picker(await first.isVisible() ? first : id('newton-open-tab'), name, bytes);
    await tab(name).waitFor();
  };
  const drawer = async wantsOpen => {
    const pane = app.getByTestId('tool-drawer-panel');
    await app.getByTestId('tool-drawer-handle').waitFor();
    if (await pane.isVisible() !== wantsOpen) await app.getByTestId('tool-drawer-handle').click();
    await pane.waitFor({ state: wantsOpen ? 'visible' : 'hidden' });
  };
  const validate = async (expected) => {
    await drawer(true);
    await id('newton-validate').click();
    await drawer(false);
    await status(expected);
  };
  const chooseExport = async format => {
    await drawer(true);
    await id('newton-export').click();
    const formatItem = id('newton-export-menu').getByRole('menuitem', { name: format, exact: true });
    await formatItem.scrollIntoViewIfNeeded();
    return formatItem;
  };
  const save = async (format, expectedName) => {
    const item = await chooseExport(format);
    const pending = page.waitForEvent('download');
    await item.click();
    const exportFile = await pending;
    assert.equal(exportFile.suggestedFilename(), expectedName);
    await drawer(false);
    return readFile(await exportFile.path());
  };
  const rejectedSave = async message => {
    await (await chooseExport('NEWTON')).click();
    await drawer(false);
    await status(message);
  };
  return { id, app, button, tab, inspector, field, group, record, dirty, status, capture,
    route, picker, open, drawer, validate, save, rejectedSave };
}

async function blank(h) {
  await h.route('NEWTON Manifest');
  await h.id('newton-new').click();
  await h.tab('RESOURCES.NEWTON').waitFor();
  await h.dirty('已修改');
  await h.button(h.id('newton-groups'), '简单组').click();
  await h.group('NEW_GROUP').waitFor();
  await h.id('newton-add-record').click();
  await h.record('NEW_RESOURCE_1').waitFor();
  assert.equal(await h.field('槽位总数').inputValue(), '1');
  assert.equal(await h.field('Slot').inputValue(), '0');
  await h.button(h.inspector, '删除资源').click();
  await h.record('NEW_RESOURCE_1').waitFor({ state: 'hidden' });
  await h.button(h.inspector, '删除资源组').click();
  await h.group('NEW_GROUP').waitFor({ state: 'hidden' });
  await h.button(h.app, '关闭 RESOURCES.NEWTON').click();
  await h.button(h.id('newton-discard'), '放弃修改').click();
  await h.id('newton-open').waitFor();
}

async function edit(page, h) {
  await h.open('resources.json', Buffer.from(JSON.stringify(sample)));
  await h.dirty('已保存');
  await h.drawer(true);
  const exportButton = h.id('newton-export');
  const exportMenu = h.id('newton-export-menu');
  const menuFocus = label => page.waitForFunction(label =>
    document.activeElement?.getAttribute('role') === 'menuitem'
      && document.activeElement?.getAttribute('aria-label') === label, label);
  // Tab to the trigger so NSH observes keyboard focus (pointer focus by
  // itself deliberately does not register the menu's ArrowDown binding).
  await h.id('newton-validate').focus();
  await page.keyboard.press('Tab');
  assert.ok(await exportButton.evaluate(node => node === document.activeElement));
  await page.keyboard.press('ArrowDown');
  await exportMenu.waitFor();
  await menuFocus('NEWTON');
  await page.keyboard.press('ArrowDown');
  await menuFocus('JSON');
  await page.keyboard.press('Escape');
  await exportMenu.waitFor({ state: 'hidden' });
  await page.waitForFunction(() => document.activeElement?.dataset.testid === 'newton-export');
  await h.drawer(false);

  await h.button(h.id('newton-groups'), '复合组').click();
  await h.group('NEW_COMPOSITE').waitFor();
  await h.button(h.inspector, '删除资源组').click();
  await h.group('PLAYERS').click();
  await h.id('newton-add-record').click();
  await h.record('NEW_SUBGROUP_2').waitFor();
  await h.button(h.inspector, '删除子组引用').click();
  await h.record('PLAYERS_COMMON').click();
  await h.field('分辨率').fill('1536');
  await h.group('PLAYERS_COMMON').click();
  await h.field('分辨率').fill('1536');
  await h.field('父组').fill('PLAYERS');

  await h.record('IMAGE_ATLAS').click();
  const toggle = h.inspector.getByRole('switch', { name: '图集资源' });
  assert.equal(await toggle.getAttribute('aria-checked'), 'true');
  await toggle.focus();
  await page.keyboard.press('Space');
  assert.equal(await toggle.getAttribute('aria-checked'), 'false');
  await toggle.click();
  await h.field('Width').fill('256');
  await h.field('Height').fill('256');

  const search = h.id('newton-record-search').locator('input');
  await search.fill('sprout');
  await h.record('IMAGE_SPROUT').click();
  await h.capture('desktop');
  const type = h.inspector.getByRole('combobox', { name: '类型', exact: true });
  const chooseType = async value => {
    await type.click();
    await page.getByRole('option', { name: value, exact: true }).click();
  };
  await chooseType('File');
  await h.field('Atlas W').waitFor({ state: 'hidden' });
  await chooseType('Image');
  assert.equal(await h.field('Atlas W').inputValue(), '32', 'changing type temporarily does not erase geometry');

  const path = h.field('路径');
  await path.focus();
  await path.evaluate(input => input.setSelectionRange(7, 7));
  await page.keyboard.insertText('v2-');
  assert.equal(await path.inputValue(), 'images/v2-sprout');
  assert.equal(await path.evaluate(input => document.activeElement === input && input.selectionStart), 10,
    'a live path edit keeps focus and caret');
  await h.field('父图集').fill('IMAGE_ATLAS');
  await h.field('Y').fill('4');
  await h.field('Atlas X').fill('7');
  await h.field('Atlas Y').fill('13');
  await h.field('Atlas W').fill('33');
  await h.field('Atlas H').fill('21');
  await h.field('Columns').fill('2');
  await h.field('Rows').fill('1');
  await h.field('X').fill('-');
  await h.id('newton-validation').filter({ hasText: '1 个数值字段需要修正' }).waitFor();
  await h.route('PAK Archive');
  await h.route('NEWTON Manifest');
  assert.equal(await search.inputValue(), 'sprout');
  assert.equal(await path.inputValue(), 'images/v2-sprout');
  assert.equal(await h.field('X').inputValue(), '-');
  await h.rejectedSave('请先修正未填写正确的数值字段');
  await h.dirty('已修改');
  await h.field('X').fill('-6');
  await h.field('Slot').fill('0');
  await h.validate('个错误');
  await h.id('newton-validation').getByText(/slot 0|slot_count/i).first().waitFor();
  await h.field('Slot').fill('1');
  await h.validate('清单校验通过');

  const expected = JSON.parse(JSON.stringify(sample));
  expected.groups[0].subgroups[0].res = 1536;
  expected.groups[1].res = 1536;
  Object.assign(expected.groups[1].resources[0], { width: 256, height: 256 });
  Object.assign(expected.groups[1].resources[1], {
    path: 'images/v2-sprout', x: -6, y: 4, ax: 7, ay: 13, aw: 33, ah: 21, cols: 2,
  });
  const json = await h.save('JSON', 'resources.json');
  assert.deepEqual(JSON.parse(json), expected);
  const yaml = await h.save('YAML', 'resources.yaml');
  const toml = await h.save('TOML', 'resources.toml');
  await h.dirty('已修改');
  await h.button(h.app, '关闭 resources.json').click();
  await h.button(h.id('newton-discard'), '取消').click();
  await h.id('newton-discard').waitFor({ state: 'hidden' });

  await h.field('槽位总数').fill('2147483648');
  await h.rejectedSave('无法编码 NEWTON');
  await h.dirty('已修改');
  await h.field('槽位总数').fill('2');
  const wire = await h.save('NEWTON', 'resources.NEWTON');
  assert.equal(wire.readUInt32LE(0), 2);
  assert.equal(wire.readUInt32LE(4), 2);
  await h.dirty('已保存');

  // Re-open each file generated by the real web application, not a test codec.
  for (const [name, bytes] of [['binary.NEWTON', wire], ['yaml.yml', yaml], ['toml.toml', toml]]) {
    await h.open(name, bytes);
    await h.dirty('已保存');
    const restored = JSON.parse(await h.save('JSON', name.replace(/\.[^.]+$/, '.json')));
    const canonical = JSON.parse(JSON.stringify(expected));
    // NEWTON uses 1 for the default grid dimension; the original semantic
    // decoder maps that wire value back to an absent (default) field.
    if (name.endsWith('.NEWTON')) delete canonical.groups[1].resources[1].rows;
    assert.deepEqual(restored, canonical);
  }

  await h.tab('resources.json').click();
  await page.setViewportSize({ width: 390, height: 844 });
  await h.record('IMAGE_SPROUT').click();
  await h.field('Atlas W').scrollIntoViewIfNeeded();
  assert.equal(await h.field('Atlas W').inputValue(), '33');
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
    'both browsing panes and the inspector fit a phone');
  await h.capture('mobile');
  await page.setViewportSize({ width: 1440, height: 960 });
}

async function paging(h) {
  const doc = {
    slot_count: 163,
    groups: [{ type: 'simple', id: 'PAGE_ROOT', resources: Array.from({ length: 163 }, (_, slot) => (
      { type: 'File', slot, id: `PAGE_${slot}`, path: `data/file-${slot}.dat` }
    )) }, ...Array.from({ length: 122 }, (_, index) => ({ type: 'simple', id: `TAIL_${index}`, resources: [] }))],
  };
  await h.app.evaluate((workspace, source) => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File([source], 'paging.json', { type: 'application/json' }));
    workspace.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer }));
  }, JSON.stringify(doc));
  await h.tab('paging.json').waitFor();
  await h.group('PAGE_ROOT').waitFor();
  const groupPager = h.id('newton-groups').getByRole('navigation', { name: '资源组' });
  const prevPage = h.button(groupPager, '资源组上一页');
  const nextPage = h.button(groupPager, '资源组下一页');
  assert.equal(await prevPage.isDisabled(), true);
  await nextPage.press('Space');
  await h.group('TAIL_121').waitFor();
  assert.equal(await nextPage.isDisabled(), true);
  await h.id('newton-group-search').locator('input').fill('page_root');
  await h.group('PAGE_ROOT').click();
  await h.button(h.id('newton-records'), '资源记录下一页').click();
  await h.record('PAGE_162').click();
  assert.equal(await h.field('Slot').inputValue(), '162');
  await h.id('newton-record-search').locator('input').fill('file-15.dat');
  await h.record('PAGE_15').click();
  assert.equal(await h.field('Slot').inputValue(), '15');
}

async function pathHint(page, h) {
  const path = `images/collections/${'mobile-animation-variant/'.repeat(5)}sprite-atlas.ptx`;
  await h.open('path-hint.json', Buffer.from(JSON.stringify({
    slot_count: 1,
    groups: [{ type: 'simple', id: 'LONG_PATHS', resources: [
      { type: 'Image', slot: 0, id: 'DEEP_IMAGE', path },
    ] }],
  })));
  const row = h.record('DEEP_IMAGE');
  await row.waitFor();
  assert.equal(await row.getAttribute('aria-description'), path);
  const hint = h.id('newton-resource-path-tooltip');
  await row.hover();
  await hint.getByText(path, { exact: true }).waitFor();
  await page.mouse.move(0, 0);
  await hint.waitFor({ state: 'hidden' });
  await h.id('newton-add-record').focus();
  await page.keyboard.press('Tab');
  assert.ok(await row.evaluate(node => node === document.activeElement));
  await hint.getByText(path, { exact: true }).waitFor();
  await page.keyboard.press('Escape');
  await hint.waitFor({ state: 'hidden' });
  assert.ok(await row.evaluate(node => node === document.activeElement));
  await row.click();
  assert.equal(await h.field('路径').inputValue(), path);
  await h.button(h.app, '关闭 path-hint.json').click();
  await h.tab('path-hint.json').waitFor({ state: 'hidden' });
}

// Generate optional handoff fixtures with:
// NSH_NEWTON_FIXTURE_DIR="$PWD/target/nsh-newton-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test -p toolkit-nsh --lib write_newton_fixtures_when_requested
async function archives(page, h, engine) {
  const read = name => readFile(resolve(fixtures, name)).catch(() => null);
  const pak = await read('newton.pak');
  if (!pak) return;
  let downloads = 0;
  page.on('download', () => downloads++);
  await h.route('PAK Archive');
  await h.picker(h.id('archive-open'), 'newton.pak', pak);
  await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), 'PAK_RESOURCES.NEWTON')).dblclick();
  await h.tab('PAK_RESOURCES.NEWTON').waitFor();
  await h.record('FIXTURE_FILE').waitFor();
  const rsb = await read('newton.rsb');
  if (rsb) {
    await h.route('RSB Archive');
    await h.picker(h.id('rsb-open'), 'newton.rsb', rsb);
    await h.id('rsb-packet-row').filter({ hasText: /Manifest_Newton_Common/i }).dblclick();
    await h.id('rsb-packet-file-row').filter({ hasText: /RSB_RESOURCES\.NEWTON/i })
      .getByTestId('rsb-open-packet-file').click();
    await h.tab('RSB_RESOURCES.NEWTON').waitFor();
    await h.record('FIXTURE_FILE').waitFor();
    await h.route('RSB Archive');
    await h.id('rsb-show-resources').click();
    await h.id('rsb-catalog-ready').waitFor();
    await h.id('rsb-resource-search').locator('input').fill('rsb_resources.newton');
    await h.id('rsb-resource-row').filter({ hasText: /RSB_RESOURCES\.NEWTON/i }).click();
    await h.id('rsb-open-resource').click();
    // The same member can be opened twice; neither route writes a temp file.
    await h.tab('RSB_RESOURCES.NEWTON').nth(1).waitFor();
    console.log(`${engine}: RSB packet and Resource Manager handoffs to NEWTON passed`);
  }
  assert.equal(downloads, 0);
  console.log(`${engine}: PAK → NEWTON in-memory handoff passed`);
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ locale: 'zh-CN', colorScheme: process.env.NSH_TEST_COLOR_SCHEME || 'dark',
      viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(15_000);
    page.on('pageerror', err => console.error(`[${engine.name()}] ${err.message}`));
    await page.goto(url);
    const h = controls(page, engine.name());
    await blank(h);
    await edit(page, h);
    await pathHint(page, h);
    await paging(h);
    await archives(page, h, engine.name());
    console.log(`${engine.name()}: NEWTON editing, four format round-trips, validation, unsaved protection, pagination and narrow layout passed`);
  } finally { await browser.close(); }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_ENGINE || process.env.NSH_TEST_ENGINE === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
