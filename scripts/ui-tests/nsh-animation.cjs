const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
// NSH_ANIMATION_FIXTURE_DIR="$PWD/target/nsh-animation-fixtures" \
// NSH_ARCHIVE_RSB_BASE="$PWD/target/resource-edit.rsb" \
// cargo test --locked -p lawnforge --lib write_animation_fixtures_when_requested
const fixtures = process.env.NSH_ANIMATION_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-animation-fixtures');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const PARTICLE = 'Particle Editor';
const REANIM = 'REANIM Editor';
const consoleLayout = 'PS3 / Xbox 360';
const layouts = ['PC · 32-bit', 'Mobile · 32-bit', 'Mobile · 64-bit', consoleLayout];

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
    const sidebar = id('lawnforge-sidebar');
    const toggle = id('lawnforge-nav-toggle');
    await toggle.waitFor();
    await page.waitForFunction(() => Math.round(document.querySelector('[data-testid="lawnforge-sidebar"]')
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
    await code(app).click({ position: { x: 91, y: 20 } });
    assert.ok(await code(app).evaluate(node => node.contains(document.activeElement)), 'editor has focus');
    await key('a');
    await page.keyboard.insertText(value);
  };
  const apply = app => active(app, 'animation-apply-source').click();
  const capture = name => screenshots && page.screenshot({ path: resolve(screenshots, `nsh-${engine}-${name}.png`) });
  return { id, button, particle, reanim, active, tab, cell, combo, status, route, pick, open, drop, save, choose, code, replace, apply, key, capture };
}

async function particleGeometry(page, h, app) {
  const close = (got, want, name) => assert.ok(Math.abs(got - want) <= 2,
    `${name}: got ${got}, expected ${want}`);
  await h.code(app).evaluate(editor => { window.__particleEditor = editor; });
  for (const [width, height] of [[1440, 960], [1440, 1080], [1000, 844], [900, 844],
    [720, 844], [620, 844], [390, 844], [320, 620]]) {
    await resizeWorkspace(page, width, height);
    const rect = name => h.active(app, name).boundingBox();
    const [header, actions, grid, list, inspector, source, apply, code, status] = await Promise.all(
      ['particle-header','particle-header-actions','particle-main-grid','particle-emitters',
        'particle-inspector','particle-source','animation-apply-source','animation-code','particle-status-card'].map(rect));
    const label = 'Particle ' + width;
    assert.ok(actions.x >= header.x && actions.x + actions.width < header.x + header.width, label + ': export actions inside the header');
    close(apply.height, 40, label + ': apply target');
    const split = width >= 955;
    if (split) {
      close(grid.y, source.y, label + ': XML and structure share the row');
      close(grid.height, source.height, label + ': matching heights');
      close(source.x - grid.x - grid.width, 9, label + ': gutter');
      assert.ok(source.width > grid.width && code.height > 420);
      assert.ok(status.y - source.y > 475, label + ": large visible XML area above status");
    } else {
      close(grid.width, header.width, label + ': structure width');
      close(source.width, grid.width, label + ': full-width XML');
      close(source.y - grid.y - grid.height, 9, label + ': vertically stacked');
    }
    if (split || width < 650) {
      close(inspector.width, list.width, label + ': tracks width');
      close(inspector.y - list.y - list.height, 9, label + ': tracks below list');
    } else {
      close(inspector.x - list.x - list.width, 9, label + ': tracks beside list');
      close(inspector.height, list.height, label + ': tracks height');
    }
    assert.ok(code.height >= 276 && code.width < source.width, label + ': text remains writable');
    assert.ok(await h.code(app).evaluate(node => node === window.__particleEditor), label + ': keep the same editor across resizes');
  }
  await resizeWorkspace(page,1440,960);
  for (const option of ['lines','wrap']) {
    const control = h.active(app, 'animation-' + option);
    await control.click();
    assert.equal(await control.getAttribute('aria-pressed'), 'false');
    await control.click();
    assert.equal(await control.getAttribute('aria-pressed'), 'true');
  }
  assert.ok(await h.code(app).evaluate(node => node === window.__particleEditor));
}

// The host applies resize events on a frame and rebuilds the tab row when
// its width changes. Wait for the new layout before clicking its file picker.
async function resizeWorkspace(page, width, height) {
  await page.setViewportSize({ width, height });
  await page.evaluate(() => new Promise(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(resolve)))));
  await page.waitForFunction(({ width, height }) => {
    const card = [...document.querySelectorAll('[data-testid="animation-workspace-card"]')]
      .find(node => node.clientWidth > 0);
    const bounds = card?.getBoundingClientRect();
    return bounds && Math.abs(bounds.bottom - (height - (width <= 720 ? 19 : 24))) <= 2;
  }, { width, height });
}

async function particleRetainsScroll(page, h) {
  const app = h.particle;
  const source = Array.from({ length: 12 }, (_, index) => `<Emitter><Name>Emitter ${index + 1}</Name>`
    + `<Image>${index + 1}</Image><SpawnRate>${index + 1}</SpawnRate><ParticleScale>1</ParticleScale>`
    + '<ParticleRed>1</ParticleRed><ParticleGreen>0.5</ParticleGreen><ParticleBlue>0.2</ParticleBlue>'
    + '<EmitterRadius>90</EmitterRadius><LaunchSpeed>10</LaunchSpeed><ParticleDuration>200</ParticleDuration>'
    + '<SystemDuration>100</SystemDuration></Emitter>').join('\n');
  const near = (a, b, label) => assert.ok(Math.abs(a - b) <= 1, `${label}: expected ${b}, got ${a}`);
  const wheel = async (scroll, delta) => {
    await scroll.scrollIntoViewIfNeeded();
    await scroll.hover();
    await page.mouse.wheel(0, delta);
    const element = await scroll.elementHandle();
    try {
      await page.waitForFunction(({ element, delta }) =>
        element.scrollTop >= Math.min(element.scrollHeight - element.clientHeight, delta) - 1,
      { element, delta });
    } finally {
      await element.dispose();
    }
  };

  for (const [width, height] of [[1440, 960], [390, 844], [844, 390]]) {
    const layout = `${width}×${height}`;
    await resizeWorkspace(page, width, height);
    await h.open(app, 'particle', `emitter-matrix-${width}.particle.xml`, source);
    const emitters = h.active(app, 'particle-emitter-scroll');
    const tracks = h.active(app, 'particle-track-scroll');
    const rows = h.active(app, 'particle-emitter-row');
    const heading = h.active(app, 'particle-inspector');
    const last = h.button(app, 'Emitter 12');
    await rows.nth(1).waitFor();
    const [a, b] = await Promise.all([rows.nth(0).boundingBox(), rows.nth(1).boundingBox()]);
    near(a.height, 54, `${layout}: emitter row height`);
    near(b.y - a.y, 56, `${layout}: emitter row pitch`);
    await wheel(emitters, 600);
    await last.click();
    await heading.getByText('Emitter 12', { exact: true }).waitFor();
    await wheel(tracks, 120);

    const scrollA = await emitters.elementHandle();
    const scrollB = await tracks.elementHandle();
    try {
      const [previousA, previousB] = await Promise.all([scrollA.evaluate(n => n.scrollTop), scrollB.evaluate(n => n.scrollTop)]);
      assert.ok(previousA > 300 && previousB > 20, `${layout}: both nested scrolls moved`);
      await h.choose(app, 'Compiled 输出布局', 'Mobile · 64-bit');
      await h.combo(app, 'Compiled 输出布局').filter({ hasText: 'Mobile · 64-bit' }).waitFor();
      await h.status(app, 'particle', /输出布局已改为 Mobile/);
      assert.ok(await emitters.evaluate((node, original) => node === original, scrollA), `${layout}: emitter scroller stays mounted`);
      assert.ok(await tracks.evaluate((node, original) => node === original, scrollB), `${layout}: track scroller stays mounted`);
      near(await scrollA.evaluate(node => node.scrollTop), previousA, `${layout}: emitter scroll stays put`);
      near(await scrollB.evaluate(node => node.scrollTop), previousB, `${layout}: selected emitter track scroll stays put`);
      await heading.getByText('Emitter 12', { exact: true }).waitFor();
      assert.ok(await last.evaluate((row, scroll) => {
        const r = row.getBoundingClientRect(), clip = scroll.getBoundingClientRect();
        return r.top >= clip.top - 1 && r.bottom <= clip.bottom + 1;
      }, scrollA), `${layout}: the selected emitter remains visible in its own scroller`);
    } finally {
      await Promise.all([scrollA.dispose(), scrollB.dispose()]);
    }
    if (width === 1440) {
      await h.replace(app, source.replace('<SpawnRate>12</SpawnRate>', '<SpawnRate>73</SpawnRate>'));
      await h.apply(app);
      await h.status(app, 'particle', /XML 已通过校验并应用/);
      await heading.getByText('Emitter 12', { exact: true }).waitFor();
      await heading.getByTestId('particle-track').filter({ hasText: 'SpawnRate' }).getByText('73', { exact: true }).waitFor();
    }
    await h.capture(`particle-retained-scroll-${width}x${height}`);
  }
  await page.setViewportSize({ width: 1440, height: 960 });
}

async function particleAndTrail(page, h) {
  const app = h.particle;
  const selectLayout = value => h.choose(app, 'Compiled 输出布局', value);
  const layout = value => h.combo(app, 'Compiled 输出布局')
    .filter({ hasText: value }).waitFor();
  await h.route(PARTICLE);
  await page.waitForFunction(() => {
    const hero = document.querySelector('[data-testid="particle-hero-mark"]')?.getBoundingClientRect();
    const picker = document.querySelector('[data-testid="particle-open"]')?.getBoundingClientRect();
    return hero && picker && Math.abs(hero.width - 320) < 1 && Math.abs(hero.height - 192) < 1 &&
      Math.abs(picker.height - 52) < 1 && picker.right < hero.left;
  });
  const art = await h.id('particle-hero-mark').boundingBox();
  const shot = await page.screenshot();
  const center = await page.evaluate(async ({ image, art }) => {
    const source = new Image();
    source.src = 'data:image/png;base64,' + image;
    await source.decode();
    const paint = document.createElement('canvas');
    paint.width = source.width;
    paint.height = source.height;
    const ctx = paint.getContext('2d');
    ctx.drawImage(source, 0, 0);
    // The first pink particle is at (93, 42) on the centered 240 × 160 canvas.
    const x = Math.round((art.x + art.width / 2 - art.height * 27 / 160) * paint.width / innerWidth);
    const y = Math.round((art.y + art.height * 42 / 160) * paint.height / innerHeight);
    return Array.from(ctx.getImageData(x, y, 1, 1).data);
  }, { image: shot.toString('base64'), art });
  assert.deepEqual(center, [250, 148, 176, 255], 'the particle must be painted inside the illustration');
  await h.capture('particle-hero');
  await h.id('particle-new').click();
  await h.tab(app, 'untitled.particle.xml').waitFor();
  await particleGeometry(page, h, app);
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
  await h.code(app).click({ position: { x: 95, y: 20 } });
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
  await h.active(app, 'particle-track').filter({ hasText: 'SpawnRate' }).click();
  await page.keyboard.insertText('125');
  await h.code(app).filter({ hasText: /<SpawnRate>125<\/SpawnRate>/ }).waitFor();
  await h.active(app, 'animation-revert-source').click();
  await h.code(app).filter({ hasText: /<SpawnRate>12<\/SpawnRate>/ }).waitFor();
  const xml = await h.save(app, 'particle-export-xml', 'untitled.particle.xml');
  assert.match(xml.toString(), /<Name>Snow<\/Name>/);
  assert.match(xml.toString(), /<ParticleScale>1<\/ParticleScale>/);
  for (const [index, name] of layouts.entries()) {
    await h.tab(app, 'untitled.particle.xml').click();
    await selectLayout(name);
    await layout(name);
    const suffix = name === consoleLayout ? 'xml.compiled' : 'particle.compiled';
    const compiled = await h.save(app, 'particle-export-compiled', `untitled.${suffix}`);
    if (name === consoleLayout) assert.equal(compiled.readUInt32BE(12), 356);
    await h.open(app, 'particle', `snow-${index}.${suffix}`, compiled);
    await layout(name);
    await h.active(app, 'particle-emitter-row').filter({ hasText: 'Snow' }).waitFor();
  }

  await h.drop(app, 'smoke.trail.xml', '<MaxPoints>20</MaxPoints>');
  await h.active(app, 'trail-properties').waitFor();
  await layout(layouts[0]);
  await h.replace(app, '<MaxPoints>42</MaxPoints><MinPointDistance>2.5</MinPointDistance><WidthOverLength>1 0,100</WidthOverLength>');
  await h.apply(app);
  await h.active(app, 'trail-properties').getByText('42', { exact: true }).waitFor();
  await h.active(app, 'trail-curves').getByText('WidthOverLength', { exact: true }).waitFor();
  await h.active(app, 'particle-node-plot').waitFor();
  await selectLayout(consoleLayout);
  await layout(consoleLayout);
  const trail = await h.save(app, 'particle-export-compiled', 'smoke.trail.compiled');
  assert.equal(trail.readInt32BE(8), 42);
  assert.equal(trail.readFloatBE(12), 2.5);
  await h.open(app, 'particle', 'roundtrip.trail.compiled', trail);
  await layout(consoleLayout);
  await h.active(app, 'trail-properties').getByText('2.5', { exact: true }).waitFor();
  assert.match((await h.save(app, 'particle-export-xml', 'roundtrip.trail')).toString(), /<MaxPoints>42<\/MaxPoints>/);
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
  await particleRetainsScroll(page, h);
}

async function reanimLayout(page, kind, fieldColumns) {
  await page.waitForFunction(({ kind, fieldColumns }) => {
    const visible = name => [...document.querySelectorAll(`[data-testid="${name}"]`)]
      .find(node => node.getBoundingClientRect().width > 0);
    const grid = visible('reanim-main-grid')?.getBoundingClientRect();
    const tracks = visible('reanim-tracks')?.getBoundingClientRect();
    const frames = visible('reanim-frames')?.getBoundingClientRect();
    const inspector = visible('reanim-inspector')?.getBoundingClientRect();
    const timeline = visible('reanim-scrubber')?.getBoundingClientRect();
    const exportButton = visible('reanim-export-compiled')?.getBoundingClientRect();
    const fields = [...(visible('reanim-transform-fields')?.children ?? [])]
      .map(node => node.getBoundingClientRect()).filter(box => box.width > 0);
    if (!grid || !tracks || !frames || !inspector || fields.length !== 8) return false;
    if (!timeline || timeline.bottom > grid.top || exportButton?.height !== 40) return false;
    const near = (a, b) => Math.abs(a - b) <= 1.5;
    if (fields.filter(box => near(box.top, fields[0].top)).length !== fieldColumns) return false;
    if (kind === 'wide') return tracks.height >= 356 && near(frames.height, tracks.height)
      && near(inspector.height, tracks.height) && near(tracks.top, frames.top) && near(tracks.top, inspector.top)
      && near(frames.left - tracks.right, 10) && near(inspector.left - frames.right, 10);
    if (kind === 'split') return near(tracks.height, 335) && near(frames.height, 335)
      && near(inspector.height, 412) && near(tracks.top, frames.top) && near(frames.left - tracks.right, 10)
      && near(inspector.left, tracks.left) && near(inspector.width, grid.width)
      && near(inspector.top - frames.bottom, 10);
    return near(tracks.height, 318) && near(frames.height, 375) && near(inspector.height, 470)
      && near(tracks.width, grid.width) && near(frames.width, grid.width) && near(inspector.width, grid.width)
      && near(frames.top - tracks.bottom, 10) && near(inspector.top - frames.bottom, 10);
  }, { kind, fieldColumns });
}

async function reanimScrolledDetails(page, h) {
  const app = h.reanim;
  const source = JSON.stringify({
    fps: 28,
    tracks: Array.from({ length: 36 }, (_, track) => ({
      name: `Motion ${track + 1}`,
      transforms: Array.from({ length: 73 }, (_, frame) => ({
        x: track * 100 + frame, y: -frame, f: frame === 34 ? -1 : 0,
        i: `IMAGE_${track + 1}_${frame}`, text: `Cue ${track + 1}:${frame}`,
      })),
    })),
  });
  const near = (a, b, description) => assert.ok(Math.abs(a - b) <= 1, `${description}: expected ${b}, got ${a}`);
  const scrollTop = node => node.evaluate(element => element.scrollTop);
  const expectField = (label, value) => page.waitForFunction(({ label, value }) =>
    [...document.querySelectorAll('[data-testid="reanim-workspace"] input')].some(node =>
      node.getAttribute('aria-label') === label && node.value === value && node.getBoundingClientRect().width > 0),
  { label, value });
  const checkFocus = async (control, value) => {
    const original = await control.elementHandle();
    try {
      await control.focus();
      await page.keyboard.press('Enter');
      await value();
      assert.ok(await original.evaluate(node => node.isConnected && node === document.activeElement),
        'the selected list row retains keyboard focus');
    } finally {
      await original.dispose();
    }
  };
  const wheel = async (scroll, dy) => {
    await scroll.scrollIntoViewIfNeeded();
    const host = await h.active(app, 'animation-workspace-card').boundingBox();
    const box = await scroll.boundingBox();
    // The long lists can be taller than the enclosing workspace on a short
    // screen; the real wheel must land inside their visible intersection.
    const top = Math.max(box.y, host.y);
    const bottom = Math.min(box.y + box.height, host.y + host.height);
    assert.ok(bottom > top, 'the nested list has a visible wheel target');
    await page.mouse.move(box.x + 25, (top + bottom) / 2);
    await page.mouse.wheel(0, dy);
    const node = await scroll.elementHandle();
    try {
      await page.waitForFunction(node => node.scrollTop > 300, node);
    } finally {
      await node.dispose();
    }
  };
  const tracks = h.active(app, 'reanim-track-scroll');
  const frames = h.active(app, 'reanim-frame-scroll');
  const inspector = h.active(app, 'reanim-inspector-scroll');
  const paint = locator => locator.evaluate(node => {
    const css = getComputedStyle(node);
    return {
      fill: css.backgroundColor,
      stroke: getComputedStyle(node.querySelector(':scope > .nsh-border') || node).borderTopColor,
    };
  });

  for (const [width, height] of [[1440, 960], [390, 844], [844, 390]]) {
    const size = `${width}×${height}`;
    const name = `motion-matrix-${width}.reanim.json`;
    await resizeWorkspace(page, width, height);
    await h.open(app, 'reanim', name, source);
    for (const [list, id] of [[tracks, 'reanim-track-row'], [frames, 'reanim-frame-row']]) {
      const items = list.getByTestId(id);
      await items.nth(1).waitFor();
      const a = await items.first().boundingBox();
      const b = await items.nth(1).boundingBox();
      near(a.height, 54, `${size}: ${id} height`);
      near(b.y - a.y, 58, `${size}: ${id} pitch`);
      near(await list.evaluate(node => node.scrollHeight), 2100, `${size}: native list content extent`);
      assert.equal((await paint(items.nth(1))).fill, 'rgba(0, 0, 0, 0)', `${size}: unselected rows blend into the pane`);
    }
    const inspectorPane = h.active(app, 'reanim-inspector');
    assert.equal((await paint(inspectorPane)).fill, 'rgb(26, 27, 29)');
    await wheel(tracks, 2000);
    const selectedTrack = h.button(app, 'Motion 36');
    await checkFocus(selectedTrack, () => expectField('轨道名称', 'Motion 36'));
    await wheel(frames, 2000);
    const selectedFrame = h.button(app, 'Frame 34');
    const input = h.cell('Text');
    await checkFocus(selectedFrame, () => expectField('Text', 'Cue 36:34'));
    for (const selected of [selectedTrack, selectedFrame]) {
      assert.deepEqual(await paint(selected), { fill: 'rgb(32, 66, 64)', stroke: 'rgb(49, 109, 104)' });
      const index = selected.getByTestId('reanim-row-index');
      near((await index.boundingBox()).width, 35, `${size}: index pill`);
      assert.equal(await index.evaluate(node => getComputedStyle(node).borderTopLeftRadius), '12px');
    }
    assert.equal((await paint(selectedFrame.getByTestId('reanim-frame-state'))).fill, 'rgb(255, 137, 125)',
      'the selected hidden frame keeps its red state indicator');
    await input.scrollIntoViewIfNeeded();

    const scrolls = [tracks, frames, inspector];
    const nodes = await Promise.all([...scrolls, input].map(locator => locator.elementHandle()));
    try {
      const offsets = await Promise.all(nodes.slice(0, 3).map(scrollTop));
      assert.ok(offsets.every(top => top > 100), `${size}: all three panes were actually scrolled`);
      const retained = async () => {
        for (const [i, locator] of [...scrolls, input].entries()) {
          assert.ok(await locator.evaluate((node, original) => node === original, nodes[i]), `${size}: detail element ${i} stays mounted`);
          if (i < 3) near(await scrollTop(nodes[i]), offsets[i], `${size}: preserved scroll offset ${i}`);
        }
      };
      await h.choose(app, 'Compiled 输出布局', 'Mobile · 64-bit');
      await h.combo(app, 'Compiled 输出布局').filter({ hasText: 'Mobile · 64-bit' }).waitFor();
      await retained();
      assert.equal(await input.inputValue(), 'Cue 36:34');
      await input.fill('Text edited in the scrolled inspector');
      await input.press('End');
      await retained();
      assert.ok(await input.evaluate(node => node === document.activeElement), `${size}: edited input keeps focus`);
      const focusPaint = await input.evaluate(node => {
        const field = node.closest('[data-testid="reanim-detail-input"]');
        const css = getComputedStyle(field);
        const inset = field.querySelector(':scope > .nsh-inset:not(.nsh-field)');
        return { outline: css.outlineWidth, ink: css.outlineColor,
          halo: inset ? getComputedStyle(inset).boxShadow : css.boxShadow };
      });
      assert.equal(focusPaint.outline, '2px', `${size}: visible focus outline`);
      assert.equal(focusPaint.ink, 'rgb(51, 204, 187)', `${size}: focus color`);
      assert.match(focusPaint.halo, /rgb\(32, 66, 64\).*0px 0px 0px 3px/, `${size}: focus halo`);
    } finally {
      await Promise.all(nodes.map(node => node.dispose()));
    }
    await h.capture(`reanim-scrolled-detail-${width}x${height}`);
    if (width === 1440) {
      const data = JSON.parse((await h.save(app, 'reanim-export-json', name)).toString());
      assert.equal(data.tracks[35].transforms[34].text, 'Text edited in the scrolled inspector');
      assert.equal(data.tracks[35].transforms[33].text, 'Cue 36:33', 'editing remains scoped to the selected frame');
    }
  }
  await page.setViewportSize({ width: 1440, height: 960 });
}

async function reanimEmptyDetails(page, h) {
  const app = h.reanim;
  const originalViewport = page.viewportSize();
  const panel = name => h.active(app, `reanim-${name}`);
  const near = (actual, expected, message) => {
    assert.ok(Math.abs(actual - expected) <= 1.5, `${message}: expected ${expected}, got ${actual}`);
  };
  async function hint(name, text, fillsPanel) {
    const parent = panel(name);
    const hint = parent.getByTestId('reanim-panel-empty').filter({ hasText: text });
    const caption = hint.getByText(text, { exact: true });
    await caption.scrollIntoViewIfNeeded();
    const [bounds, block, ink] = await Promise.all([parent.boundingBox(), hint.boundingBox(), caption.evaluate(node => {
      const css = getComputedStyle(node);
      return { font: css.fontSize, color: css.color, weight: css.fontWeight };
    })]);
    near(block.y - bounds.y, fillsPanel ? 58 : 66, `${name}: hint starts below panel header`);
    near(block.height, fillsPanel ? bounds.height - 58 : 61, `${name}: hint height`);
    near(block.width, bounds.width - (fillsPanel ? 0 : 16), `${name}: hint insets`);
    assert.deepEqual(ink, { font: '11px', color: 'rgb(165, 168, 173)', weight: '400' });
  }

  const multi = JSON.stringify({ fps: 28, tracks: [
    { name: 'Empty Track', transforms: [] },
    { name: 'Single Frame', transforms: [{ x: 222 }] },
  ] });
  for (const [width, height] of [[1440, 960], [390, 844]]) {
    await page.setViewportSize({ width, height });
    await h.open(app, 'reanim', `sparse-${width}.reanim.json`, multi);
    await hint('frames', '该轨道没有变换帧', false);
    await hint('inspector', '选择一个变换帧以检查属性', true);
    const paging = panel('frame-pagination');
    await paging.getByText('1 / 1', { exact: true }).waitFor();
    assert.equal(await h.button(paging, '下一页').isDisabled(), true);
    await h.button(app, 'Single Frame').click();
    assert.equal(await h.cell('X').inputValue(), '222');
    await panel('remove-frame').click();
    await hint('frames', '该轨道没有变换帧', false);
    await hint('inspector', '选择一个变换帧以检查属性', true);
    await panel('add-frame').click();
    await h.button(app, 'Frame 0').waitFor();
    await h.cell('X').waitFor();
    await h.open(app, 'reanim', `empty-tracks-${width}.reanim.json`, '{"fps":28,"tracks":[]}');
    await hint('tracks', '没有轨道', false);
    await hint('frames', '选择或新建轨道后编辑时间轴', true);
    assert.equal(await panel('frame-scroll').count(), 0, 'the unbound timeline is not a visible scroll stop');
    assert.equal(await panel('frame-pagination').count(), 0, 'there is no pagination without a track');
    assert.equal(await panel('add-frame').isDisabled(), true);
    await h.capture(`reanim-empty-timeline-${width}`);
    const stillMounted = await panel('frames').getByTestId('reanim-frame-scroll').elementHandle();
    try {
      await panel('add-track').click();
      await h.button(app, 'Frame 0').waitFor();
      assert.ok(await panel('frame-scroll').evaluate((node, original) => node === original, stillMounted),
        'adding the first track reveals the same native timeline list');
      assert.equal(await panel('add-frame').isEnabled(), true);
    } finally {
      await stillMounted.dispose();
    }
  }
  await page.setViewportSize(originalViewport);
}

async function reanimation(page, h) {
  const app = h.reanim;
  await h.route(REANIM);
  await h.id('reanim-new').click();
  await h.tab(app, 'untitled.reanim.json').waitFor();
  await reanimLayout(page, 'wide', 2);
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
    if (name === consoleLayout) assert.equal(bytes.readUInt32BE(20), 12);
    await h.open(app, 'reanim', `walk-${index}.reanim.compiled`, bytes);
    await h.combo(app, 'Compiled 输出布局').filter({ hasText: name }).waitFor();
    assert.equal(await h.cell('X').inputValue(), '-12.5');
  }

  await resizeWorkspace(page, 320, 620);
  for (const format of ['XML', 'JSON', 'Compiled']) {
    const action = h.active(app, 'reanim-export-' + format.toLowerCase());
    assert.equal((await action.innerText()).trim(), format, format + ' label should fit on narrow screens');
  }
  await h.capture('reanim-console-compact');
  await resizeWorkspace(page, 1440, 960);
  const xml = await h.save(app, 'reanim-export-xml', `walk-${layouts.indexOf(consoleLayout)}.reanim`);
  assert.match(xml.toString(), /<x>-12\.5<\/x>/);
  await h.open(app, 'reanim', 'from-console.reanim', xml);
  assert.equal(await h.cell('X').inputValue(), '-12.5');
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
  async function checkPager() {
    await pager.scrollIntoViewIfNeeded();
    const [left, right, count] = await Promise.all([
      previous.boundingBox(), next.boundingBox(), pager.getByTestId('reanim-frame-page-label').boundingBox(),
    ]);
    for (const [button, box] of [[previous, left], [next, right]]) {
      assert.deepEqual([box.width, box.height], [28, 28]);
      assert.equal(await button.evaluate(node => getComputedStyle(node).borderTopLeftRadius), '9px');
    }
    assert.ok(left.x + left.width < count.x && count.x + count.width < right.x, 'page count sits between previous and next');
  }
  await checkPager();
  assert.equal(await previous.isDisabled(), true);
  await next.press('Space');
  await h.button(app, 'Frame 38').click();
  assert.equal(await next.isDisabled(), true);
  assert.equal(await h.cell('X').inputValue(), '38');
  const stepBack = h.active(app, 'reanim-step-back');
  const stepForward = h.active(app, 'reanim-step-next');
  assert.equal(await stepForward.isDisabled(), true);
  await stepBack.click();
  await stepBack.click();
  await stepBack.click();
  assert.equal(await h.cell('X').inputValue(), '35', 'scrubbing crosses frame page boundaries');
  assert.equal(await previous.isDisabled(), true);
  await h.cell('帧率').fill('35');
  await h.active(app,'reanim-current-time').filter({ hasText: '1.000 s' }).waitFor();
  const slider = h.active(app, 'reanim-scrubber').getByRole('slider');
  await slider.focus();
  await page.keyboard.press('ArrowRight');
  await h.button(app,'Frame 36').waitFor();
  assert.equal(await h.cell('X').inputValue(), '36');
  await stepForward.click();
  assert.equal(await h.cell('X').inputValue(), '37');
  await h.active(app, 'reanim-prev-page').click();
  assert.equal(await stepBack.isDisabled(), true);
  assert.equal(await h.cell('X').inputValue(), '0');
  const xField = await h.cell('X').elementHandle();
  try {
    // Reflow the same tab across both viewport and field-grid breakpoints.
    for (const [width, kind, columns] of [
      [1001, 'wide', 2], [960, 'wide', 2], [959, 'split', 4], [620, 'split', 4],
      [619, 'stacked', 2], [450, 'stacked', 2], [449, 'stacked', 2],
    ]) {
      await page.setViewportSize({ width, height: 900 });
      await reanimLayout(page, kind, columns);
      assert.equal(await xField.evaluate(node => node.isConnected && node.value === '0'), true,
        `the selected Transform input stays mounted at ${width}px`);
    }
  } finally {
    await xField.dispose();
  }
  await page.setViewportSize({ width: 390, height: 844 });
  await reanimLayout(page, 'stacked', 2);
  for (const [mode, panel] of [['values','inspector'],['frames','frames'],['tracks','tracks']]) {
    await h.active(app, 'reanim-view-' + mode).click();
    for (const key of ['tracks','inspector','frames']) {
      assert.equal(await h.active(app, 'reanim-' + key).isVisible(), key === panel);
    }
  }
  await h.active(app,'reanim-view-all').click();
  await h.active(app, 'reanim-tracks').scrollIntoViewIfNeeded();
  await h.capture('reanim-mobile');
  await checkPager();
  await h.active(app, 'reanim-next-page').click();
  assert.equal(await h.cell('X').inputValue(), '36');
  assert.equal(await previous.isDisabled(), false);
  await page.setViewportSize({ width: 1440, height: 960 });
  await reanimScrolledDetails(page, h);
  await reanimEmptyDetails(page, h);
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
  for (const [path, dest, layout] of [
    ['Snow.particle.compiled', h.particle, layouts[0]],
    ['Walk.reanim.compiled', h.reanim, layouts[2]],
    ['SparkTrail.xml.compiled', h.particle, consoleLayout],
    ['Ice.trail.compiled', h.particle, consoleLayout],
    ['Jump.reanim.compiled', h.reanim, consoleLayout],
    ['Source.reanim', h.reanim, layouts[0]],
  ]) {
    await h.id('archive-file-row').and(h.button(h.id('pak-workspace'), path)).dblclick();
    await h.tab(dest, path).waitFor();
    await h.combo(dest, 'Compiled 输出布局').filter({ hasText: layout }).waitFor();
    if (path.endsWith('.xml.compiled')) await h.active(dest, 'particle-emitter-row').filter({ hasText: 'ArchiveSnow' }).waitFor();
    if (path.endsWith('.trail.compiled')) await h.active(dest, 'trail-properties').getByText('42', { exact: true }).waitFor();
    await h.route('PAK Archive');
  }
  const rsb = await read('animation.rsb');
  if (rsb) {
    await h.route('RSB Archive');
    await h.pick(h.id('rsb-open'), 'animation.rsb', rsb);
    await h.id('rsb-packet-row').filter({ hasText: /Animation_Fixtures_Common/i }).dblclick();
    await h.id('rsb-packet-file-row').filter({ hasText: /Smoke\.trail\.compiled/i }).dblclick();
    await h.tab(h.particle, 'Smoke.trail.compiled').waitFor();
    await h.active(h.particle, 'trail-properties').getByText('42', { exact: true }).waitFor();
    await h.route('RSB Archive');
    await h.id('rsb-show-resources').click();
    await h.id('rsb-catalog-ready').waitFor();
    await h.id('rsb-resource-search').locator('input').fill('walk.reanim.compiled');
    // The compact table truncates the visible filename; the accessible
    // resource name remains exact and identifies the same row at any width.
    await h.id('rsb-resource-row').and(h.button(h.id('rsb-workspace'), 'Walk.reanim.compiled')).dblclick();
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
