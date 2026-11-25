const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
// NSH_ANIMATION_FIXTURE_DIR="$PWD/target/nsh-animation-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test --locked -p toolkit-nsh --lib write_animation_fixtures_when_requested
const fixtures = process.env.NSH_ANIMATION_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-animation-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const PARTICLE = 'Particle Editor';
const REANIM = 'REANIM Editor';
const layouts = ['PC · 32-bit', 'Mobile · 32-bit', 'Mobile · 64-bit'];

async function controls(page, engine) {
  const id = name => page.getByTestId(name);
  const role = (app, type, name) => app.getByRole(type, { name, exact: true }).and(app.locator(':visible'));
  const button = (scope, name) => role(scope, 'button', name);
  const particle = id('particle-workspace');
  const reanim = id('reanim-workspace');
  const active = (app, name) => app.locator(`[data-testid="${name}"]:visible`);
  const tab = (app, name) => app.getByRole('tab', { name, exact: true });
  const cell = name => role(reanim, 'textbox', name);
  const combo = (app, name) => role(app, 'combobox', name);
  const status = (app, name, value) => active(app, `${name}-status`).filter({ hasText: value }).waitFor();
  const route = async name => {
    const sidebar = id('toolkit-sidebar');
    const toggle = id('toolkit-nav-toggle');
    await toggle.waitFor();
    await page.waitForFunction(() => Math.round(document.querySelector('[data-testid="toolkit-sidebar"]')
      ?.getBoundingClientRect().width) === (innerWidth <= 1200 ? Math.min(280, innerWidth - 34) : 256));
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await button(sidebar, name).click();
  };
  const pick = async (trigger, name, bytes) => {
    const choosing = page.waitForEvent('filechooser');
    await trigger.click();
    await (await choosing).setFiles({ name, buffer: Buffer.from(bytes), mimeType: 'application/octet-stream' });
  };
  const open = async (app, tool, name, bytes) => {
    const empty = active(app, `${tool}-open`);
    await pick(await empty.isVisible() ? empty : active(app, 'animation-open-tab'), name, bytes);
    await tab(app, name).waitFor();
  };
  const drop = async (app, name, contents) => {
    await app.evaluate((target, { name, contents }) => {
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(new File([contents], name));
      for (const type of ['dragenter', 'dragover', 'drop']) {
        target.dispatchEvent(new DragEvent(type, { dataTransfer, bubbles: true, cancelable: true }));
      }
    }, { name, contents });
    await tab(app, name).waitFor();
  };
  const save = async (app, which, name) => {
    const downloading = page.waitForEvent('download');
    await active(app, which).click();
    const file = await downloading;
    assert.equal(file.suggestedFilename(), name);
    return readFile(await file.path());
  };
  const choose = async (app, name, value) => {
    await combo(app, name).click();
    await page.getByRole('option', { name: value, exact: true }).click();
  };
  const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
  const key = (suffix) => page.keyboard.press(`${modifier}+${suffix}`);
  const code = app => active(app, 'animation-code');
  const replace = async (app, value) => {
    await code(app).click({ position: { x: 16, y: 13 } });
    await key('a');
    await page.keyboard.insertText(value);
  };
  const apply = app => active(app, 'animation-apply-source').click();
  const capture = name => screenshots && page.screenshot({ path: resolve(screenshots, `nsh-${engine}-${name}.png`) });
  return { id, button, particle, reanim, active, tab, cell, combo, status, route, pick, open, drop, save, choose, code, replace, apply, key, capture };
}

async function particleAndTrail(page, h) {
  const app = h.particle;
  const selectLayout = value => h.choose(app, 'Compiled 输出布局', value);
  const layout = value => h.combo(app, 'Compiled 输出布局')
    .filter({ hasText: value }).waitFor();
  await h.route(PARTICLE);
  await h.id('particle-new').click();
  await h.tab(app, 'untitled.particle.xml').waitFor();
  await h.capture('particle-desktop');
  await h.button(app, '添加空发射器').click();
  await h.active(app, 'particle-emitter-row').filter({ hasText: 'Emitter 2' }).waitFor();
  await h.button(app, '删除当前发射器').click();
  await h.active(app, 'particle-emitter-row').filter({ hasText: 'Emitter 2' }).waitFor({ state: 'hidden' });

  await h.replace(app, '<Unknown />');
  await h.apply(app);
  await h.status(app, 'particle', /XML 无法解析/);
  assert.equal(await h.active(app, 'particle-export-xml').isDisabled(), true);
  assert.equal(await h.button(app, '添加空发射器').isDisabled(), true);
  await h.route(REANIM);
  await h.route(PARTICLE);
  await h.code(app).getByText('<Unknown />', { exact: true }).waitFor();
  await h.code(app).click({ position: { x: 22, y: 13 } });
  await h.key('z');
  await h.code(app).getByText('<Unknown />', { exact: true }).waitFor({ state: 'hidden' });
  await h.key('Shift+z');
  await h.code(app).getByText('<Unknown />', { exact: true }).waitFor();

  const snow = '<Emitter><Name>Snow</Name><Image>12</Image><SpawnRate>12</SpawnRate><ParticleScale>1</ParticleScale></Emitter>';
  await h.replace(app, snow);
  await h.apply(app);
  await h.status(app, 'particle', /XML 已通过校验并应用/);
  await h.active(app, 'particle-emitter-row').filter({ hasText: 'Snow' }).waitFor();
  await h.active(app, 'particle-inspector').getByText('SpawnRate', { exact: true }).waitFor();
  const xml = await h.save(app, 'particle-export-xml', 'untitled.particle.xml');
  assert.match(xml.toString(), /<Name>Snow<\/Name>/);
  assert.match(xml.toString(), /<ParticleScale>1<\/ParticleScale>/);
  for (const [index, name] of layouts.entries()) {
    await h.tab(app, 'untitled.particle.xml').click();
    await selectLayout(name);
    await layout(name);
    const compiled = await h.save(app, 'particle-export-compiled', 'untitled.particle.compiled');
    await h.open(app, 'particle', `snow-${index}.particle.compiled`, compiled);
    await layout(name);
    await h.active(app, 'particle-emitter-row').filter({ hasText: 'Snow' }).waitFor();
  }

  await h.drop(app, 'smoke.trail.xml', '<MaxPoints>20</MaxPoints>');
  await h.active(app, 'trail-properties').waitFor();
  assert.equal(await h.combo(app, 'Compiled 输出布局').count(), 0);
  await h.replace(app, '<MaxPoints>42</MaxPoints><MinPointDistance>2.5</MinPointDistance><WidthOverLength>1</WidthOverLength>');
  await h.apply(app);
  await h.active(app, 'trail-properties').getByText('42', { exact: true }).waitFor();
  await h.active(app, 'trail-curves').getByText('WidthOverLength', { exact: true }).waitFor();
  const trail = await h.save(app, 'particle-export-compiled', 'smoke.trail.compiled');
  await h.open(app, 'particle', 'roundtrip.trail.compiled', trail);
  await h.active(app, 'trail-properties').getByText('2.5', { exact: true }).waitFor();
  assert.match((await h.save(app, 'particle-export-xml', 'roundtrip.trail.xml')).toString(), /<MaxPoints>42<\/MaxPoints>/);
  await page.setViewportSize({ width: 390, height: 844 });
  await h.tab(app, 'untitled.particle.xml').click();
  await h.active(app, 'particle-emitters').scrollIntoViewIfNeeded();
  await h.capture('particle-mobile');
  await h.replace(app, '<Unknown />');
  await h.tab(app, 'snow-0.particle.compiled').click();
  await h.tab(app, 'untitled.particle.xml').click();
  await h.code(app).getByText('<Unknown />', { exact: true }).waitFor();
  await h.button(app, '关闭 untitled.particle.xml').click();
  await h.button(h.id('particle-discard'), '取消').click();
  await h.code(app).getByText('<Unknown />', { exact: true }).waitFor();
  await h.button(app, '关闭 untitled.particle.xml').click();
  await h.button(h.id('particle-discard'), '放弃修改').click();
  await h.tab(app, 'untitled.particle.xml').waitFor({ state: 'hidden' });
  await page.setViewportSize({ width: 1440, height: 960 });
}

async function reanimation(page, h) {
  const app = h.reanim;
  await h.route(REANIM);
  await h.id('reanim-new').click();
  await h.tab(app, 'untitled.reanim.json').waitFor();
  await h.capture('reanim-desktop');
  assert.equal(await h.active(app, 'reanim-export-xfl').isDisabled(), true);
  assert.equal(await h.active(app, 'reanim-import-xfl').isDisabled(), true);
  await h.active(app, 'reanim-add-track').click();
  await h.active(app, 'reanim-track-row').filter({ hasText: 'Track 2' }).waitFor();
  await h.active(app, 'reanim-remove-track').click();
  await h.active(app, 'reanim-track-row').filter({ hasText: 'Track 2' }).waitFor({ state: 'hidden' });
  await h.active(app, 'reanim-add-frame').click();
  await h.button(app, 'Frame 1').waitFor();
  await h.active(app, 'reanim-remove-frame').click();
  await h.button(app, 'Frame 1').waitFor({ state: 'hidden' });
  await h.cell('轨道名称').fill('Walk');
  await h.cell('帧率').fill('24');
  await h.choose(app, 'DoScale', '开启');
  await h.cell('X').fill('-12.5');
  await h.cell('Image / Symbol').fill('IMAGE_REANIM_LEAF');
  await h.cell('Text').fill('动作');
  await h.cell('Resource 2').fill('resource/tail');

  const readJson = async () => JSON.parse((await h.save(app, 'reanim-export-json', 'untitled.reanim.json')).toString());
  const edited = await readJson();
  assert.equal(edited.fps, 24);
  assert.equal(edited.do_scale, 1);
  assert.equal(edited.tracks[0].name, 'Walk');
  const frame = edited.tracks[0].transforms[0];
  assert.equal(frame.x, -12.5);
  assert.equal(frame.i, 'IMAGE_REANIM_LEAF');
  assert.equal(frame.text, '动作');
  assert.equal(frame.resource2, 'resource/tail');
  await h.replace(app, '{ invalid');
  await h.apply(app);
  await h.status(app, 'reanim', /JSON 无法解析/);
  assert.equal(await h.active(app, 'reanim-export-json').isDisabled(), true);
  assert.equal(await h.cell('X').isDisabled(), true);
  await h.button(app, '还原').click();
  assert.deepEqual(await readJson(), edited);
  for (const [index, name] of layouts.entries()) {
    await h.tab(app, 'untitled.reanim.json').click();
    await h.choose(app, 'Compiled 输出布局', name);
    const bytes = await h.save(app, 'reanim-export-compiled', 'untitled.reanim.compiled');
    await h.open(app, 'reanim', `walk-${index}.reanim.compiled`, bytes);
    await h.combo(app, 'Compiled 输出布局').filter({ hasText: name }).waitFor();
    assert.equal(await h.cell('X').inputValue(), '-12.5');
  }

  await h.open(app, 'reanim', 'from-yaml.reanim.yaml', 'fps: 25.0\ntracks: []\n');
  assert.equal(await h.cell('帧率').inputValue(), '25');
  await h.drop(app, 'from-toml.reanim.toml', 'fps = 26.0\ntracks = []\n');
  assert.equal(await h.cell('帧率').inputValue(), '26');

  const document = { fps: 28, tracks: [{ name: 'Paged', transforms: Array.from({ length: 39 }, (_, x) => ({ x })) }] };
  await h.tab(app, 'untitled.reanim.json').click();
  await h.replace(app, JSON.stringify(document));
  await h.apply(app);
  await h.status(app, 'reanim', /JSON 已通过校验并应用/);
  const pager = h.active(app, 'reanim-frame-pagination');
  const previous = h.button(pager, '上一页');
  const next = h.button(pager, '下一页');
  assert.equal(await previous.isDisabled(), true);
  await next.press('Space');
  await h.button(app, 'Frame 38').click();
  assert.equal(await next.isDisabled(), true);
  assert.equal(await h.cell('X').inputValue(), '38');
  await h.active(app, 'reanim-prev-page').click();
  assert.equal(await h.cell('X').inputValue(), '0');
  await page.setViewportSize({ width: 390, height: 844 });
  await h.active(app, 'reanim-tracks').scrollIntoViewIfNeeded();
  await h.capture('reanim-mobile');
  await h.active(app, 'reanim-next-page').click();
  assert.equal(await h.cell('X').inputValue(), '36');
  assert.equal(await previous.isDisabled(), false);
  await page.setViewportSize({ width: 1440, height: 960 });
}

async function archives(page, h) {
  const read = name => readFile(resolve(fixtures, name)).catch(error => {
    if (error.code === 'ENOENT') return null;
    throw error;
  });
  const pak = await read('animation.pak');
  if (!pak) return;
  let downloads = 0;
  page.on('download', () => downloads++);
  await h.route('PAK Archive');
  await h.pick(h.id('archive-open'), 'animation.pak', pak);
  for (const [path, dest] of [['Snow.particle.compiled', h.particle], ['Walk.reanim.compiled', h.reanim]]) {
    await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), path)).dblclick();
    await h.tab(dest, path).waitFor();
    await h.route('PAK Archive');
  }
  const rsb = await read('animation.rsb');
  if (rsb) {
    await h.route('RSB Archive');
    await h.pick(h.id('rsb-open'), 'animation.rsb', rsb);
    await h.id('rsb-packet-row').filter({ hasText: /Animation_Fixtures_Common/i }).dblclick();
    await h.id('rsb-packet-file-row').filter({ hasText: /Smoke\.trail\.compiled/i })
      .getByTestId('rsb-open-packet-file').click();
    await h.tab(h.particle, 'Smoke.trail.compiled').waitFor();
    await h.active(h.particle, 'trail-properties').getByText('42', { exact: true }).waitFor();
    await h.route('RSB Archive');
    await h.id('rsb-show-resources').click();
    await h.id('rsb-catalog-ready').waitFor();
    await h.id('rsb-resource-search').locator('input').fill('walk.reanim.compiled');
    await h.id('rsb-resource-row').filter({ hasText: /Walk\.reanim\.compiled/i }).click();
    await h.id('rsb-open-resource').click();
    await h.tab(h.reanim, 'Walk.reanim.compiled').nth(1).waitFor();
    assert.equal(await h.cell('X').inputValue(), '-7');
  }
  assert.equal(downloads, 0, 'archive handoffs stay in memory');
  console.log(`PAK handoffs${rsb ? ' and both RSB paths' : ''} passed`);
}

(async () => {
  const name = process.env.NSH_TEST_ENGINE;
  for (const engine of [chromium, webkit].filter(engine => !name || engine.name() === name)) {
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      const page = await browser.newPage({ locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 } });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.setDefaultTimeout(18_000);
      await page.goto(url);
      const h = await controls(page, engine.name());
      await particleAndTrail(page, h);
      console.log(`${engine.name()}: Particle and Trail passed`);
      await reanimation(page, h);
      console.log(`${engine.name()}: REANIM passed`);
      await archives(page, h);
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
