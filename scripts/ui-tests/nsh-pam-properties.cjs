// Serve the packaged NSH Web app at UI_TEST_URL.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const matrix = (x, y) => [1, 0, 0, 1, x, y];
const move = (index, x, y, color) => ({ index, transform: matrix(x, y), color });
const legacy = {
  version: 3, frame_rate: 24, position: [0, 0], size: [120, 120],
  image: [], sprite: [], main_sprite: { frame: [{}, {}] },
};
const document = {
  version: 6, frame_rate: 30, position: [0, 0], size: [120, 120],
  image: ['petal', 'leaf'].map(name => ({ name: name + '|Image_' + name, size: [10, 10], transform: matrix(0, 0) })),
  sprite: [{ name: 'limb', frame_rate: 20, work_area: [0, 1], frame: [{}] }],
  main_sprite: {
    name: 'original-main', frame_rate: 30, work_area: [0, 5],
    frame: [
      {
        append: [{ index: 4, resource: 0 }, { index: 9, resource: 1 }],
        change: [move(4, 11.25, -3.5, [0.2, 0.4, 0.6, 1]), move(9, 7, 8)],
      },
      {},
      { change: [move(4, 30, 2)] },
      {
        // The same slot starts a distinct lifetime on Frame 4.
        append: [{ index: 4, resource: 1 }],
        change: [move(4, 40, 3)],
      },
      {},
    ],
  },
};
const eventCommand = ['replay_cue', 'from Properties'];

async function drop(target, bytes, name) {
  await target.evaluate((element, [bytes, name]) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([new Uint8Array(bytes)], name));
    element.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
  }, [[...bytes], name]);
}

function controls(page) {
  const id = name => page.getByTestId(name);
  const role = (name, type = 'button') => page.getByRole(type, { name, exact: true });
  const control = (name, type) => id(name).getByRole(type).or(id(name).and(page.getByRole(type)));
  const text = name => control(name, 'textbox');
  const combo = name => control(name, 'combobox');
  const option = name => role(name, 'option');
  const properties = id('pam-properties-panel');
  const status = id('pam-status');
  const source = text('pam-frame-source-input');
  const sourceError = id('pam-frame-source-error');
  const instance = combo('pam-instance-select');
  const caption = name => instance.getByText(name, { exact: true });

  const route = async () => {
    const toggle = id('toolkit-nav-toggle');
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await id('pam-workspace').waitFor();
  };
  const load = async (filename, bytes) => {
    await drop(id('pam-workspace'), bytes, filename);
    await role(filename, 'tab').waitFor();
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
  };
  const frame = async (number, count) => {
    await id('pam-timeline').getByRole('button', { name: String(number), exact: true }).click();
    await id('pam-frame-number').getByText(`${number}/${count}`, { exact: true }).waitFor();
  };
  const value = async (name, expected) => {
    await page.waitForFunction(([name, expected]) => {
      const node = window.document.querySelector(`[data-testid="${name}"]`);
      return (node?.matches('input,textarea') ? node : node?.querySelector('input,textarea'))?.value === expected;
    }, [name, String(expected)]);
  };
  const enter = async (name, input) => {
    const field = text(name);
    await field.fill(String(input));
    await field.press('Enter');
  };
  const choose = async (trigger, name) => {
    await trigger.click();
    await option(name).click();
    await trigger.getByText(name, { exact: true }).waitFor();
  };
  const advanced = async () => {
    if (!(await source.isVisible())) await id('pam-frame-source-toggle').click();
    await source.waitFor();
  };
  const snapshot = async () => {
    await advanced();
    return JSON.parse(await source.inputValue());
  };
  const apply = async frame => {
    await advanced();
    await source.fill(typeof frame === 'string' ? frame : JSON.stringify(frame, null, 2));
    await id('pam-apply-frame-source').click();
  };
  const save = async filename => {
    const pending = page.waitForEvent('download');
    await id('pam-save').click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), filename);
    return readFile(await file.path());
  };
  return { id, role, option, text, combo, properties, status, source, sourceError, instance, caption, route, load, frame,
    value, enter, choose, advanced, snapshot, apply, save };
}

async function inputShell(field) {
  return field.evaluate(node => {
    const selector = 'input, textarea';
    const input = node.matches(selector) ? node : node.querySelector(selector);
    const shell = input.parentElement;
    return {
      height: shell.getBoundingClientRect().height,
      radius: getComputedStyle(shell).borderRadius,
    };
  });
}

async function inspectorGeometry(ui) {
  const names = [
    'pam-document-fps', 'pam-sprite-name', 'pam-sprite-fps',
    'pam-instance-transform-a', 'pam-instance-transform-d', 'pam-instance-alpha', 'pam-frame-label',
  ];
  for (const name of names) {
    const field = ui.text(name);
    await field.waitFor();
    assert.deepEqual(await inputShell(field), { height: 40, radius: '12px' }, `${name} uses legacy text-field geometry`);
  }
  // Measured from the same expanded v6 sections in the Dioxus inspector.
  // Check cumulative offsets: a small label or grid gap error repeats in every row.
  // Opening PAM closes the docked navigation, animating the whole content
  // frame. Do not compare a moving panel with a child from a later frame.
  await ui.properties.page().waitForFunction(() => {
    const panel = document.querySelector('[data-testid="pam-properties-panel"]')?.getBoundingClientRect();
    const right = innerWidth - (innerWidth > 1200 ? 22 : innerWidth > 720 ? 10 : 6);
    return panel && panel.right === right && [292, 260, 300].includes(panel.width);
  });
  const panel = await ui.properties.boundingBox();
  const sheet = panel.width === 300;
  const inset = panel.width === 292 ? 15 : 13;
  const surface = await ui.properties.evaluate(node => {
    const style = getComputedStyle(node);
    return [style.backgroundColor, style.boxShadow];
  });
  assert.equal(surface[0], 'rgb(31, 32, 35)');
  if (sheet) {
    assert.match(surface[1], /-12px 0px 36px/);
    const close = await ui.id('pam-close-properties').boundingBox();
    assert.deepEqual([close.width, close.height], [36, 36]);
  } else assert.equal(surface[1], 'none');
  for (const [name, y] of [['Document', 43], ['Sprite', 152], ['Instance', 286], ['Frame', 685],
    ['Frame events / advanced editing', 817]]) {
    const box = await ui.properties.getByRole('button', { name, exact: true }).boundingBox();
    assert.ok(Math.abs(box.y - panel.y - y) <= 1, name + ' header offset: expected ' + y + ', got ' + (box.y - panel.y));
    assert.equal(box.x - panel.x, inset, name + ' section inset');
    assert.equal(box.height, 39);
  }
  const select = await ui.instance.boundingBox();
  assert.deepEqual([select.x - panel.x, select.width, select.height], [inset, panel.width - 2 * inset, 32]);
  assert.ok(Math.abs(select.y - panel.y - 342) <= 1, 'native instance Select placement');
  assert.equal(await ui.id('pam-instance-select').evaluate(node => getComputedStyle(node).borderRadius), '11px');
  for (const [first, second] of [['pam-sprite-name', 'pam-sprite-fps'],
    ['pam-instance-transform-a', 'pam-instance-transform-b'], ['pam-instance-red', 'pam-instance-green']]) {
    const [a, b] = await Promise.all([first, second].map(name => ui.id(name).boundingBox()));
    assert.equal(b.x - a.x - a.width, 10, first + ' column gap');
  }
  assert.deepEqual(await inputShell(ui.text('pam-frame-range-begin')), { height: 40, radius: '12px' }, 'range uses the same field shell as the reference');
}

const stageCanvas = ui => ui.id('pam-stage').locator('canvas[data-renderer="pam-wgpu"]');

async function sameStageCanvas(ui, initial, action) {
  await ui.id('pam-gpu-ready').waitFor();
  const canvas = stageCanvas(ui);
  assert.equal(await canvas.count(), 1, `${action}: the stage owns one renderer canvas`);
  assert.ok(await canvas.evaluate((current, original) => current === original, initial),
    `${action}: keep the actual WGPU canvas, even if its NSH host remounts`);
}

async function workspaceGeometry(page, ui, initial) {
  const nav = ui.id('toolkit-nav-toggle');
  const sidebar = ui.id('toolkit-sidebar');
  const initialNav = await nav.getAttribute('aria-expanded');
  const handle = ui.id('pam-workspace').getByTestId('tool-drawer-handle');
  const drawer = ui.id('tool-drawer-panel').filter({ visible: true });
  const geometry = async (stageX, stageWidth, propertiesX, propertiesWidth) => {
    await page.waitForFunction(expected => {
      const r = key => document.querySelector(`[data-testid="pam-${key}"]`)?.getBoundingClientRect();
      const stage = r('stage'), properties = r('properties-panel'), heading = r('stage-heading');
      const near = (actual, value) => Math.abs(actual - value) <= 1;
      return stage && heading &&
        near(stage.left, expected.stageX) && near(stage.width, expected.stageWidth) &&
        near(stage.top, 215) && near(stage.height, 535) && near(heading.top, 181) && near(heading.height, 34) &&
        (!expected.propertiesWidth ? !properties
          : properties && near(properties.left, expected.propertiesX) && near(properties.width, expected.propertiesWidth) &&
            near(properties.top, 180) && near(properties.height, 758));
    }, { stageX, stageWidth, propertiesX, propertiesWidth });
    await sameStageCanvas(ui, initial, 'retaining the stage across workspace layout changes');
  };

  if (initialNav === 'true') await nav.click();
  await sidebar.waitFor({ state: 'hidden' });
  await geometry(23, 1092, 1126, 292);
  await handle.click();
  await drawer.waitFor();
  await geometry(347, 768, 1126, 292);
  await drawer.getByTestId('tool-drawer-close').click();
  await drawer.waitFor({ state: 'hidden' });

  await nav.click();
  await sidebar.waitFor();
  await geometry(291, 824, 1126, 292);
  await handle.click();
  await drawer.waitFor();
  await geometry(615, 500, 1126, 292);
  await drawer.getByTestId('tool-drawer-close').click();
  await drawer.waitFor({ state: 'hidden' });

  await page.setViewportSize({ width: 780, height: 960 });
  await sidebar.waitFor({ state: 'hidden' });
  await geometry(11, 758, 0, 0);
  await ui.id('pam-properties-toggle').click();
  await geometry(11, 758, 470, 300);
  await inspectorGeometry(ui);
  await ui.id('pam-close-properties').click();
  await ui.properties.waitFor({ state: 'hidden' });
  await page.setViewportSize({ width: 781, height: 960 });
  await geometry(11, 491, 511, 260);
  await inspectorGeometry(ui);
  await ui.id('pam-properties-toggle').waitFor({ state: 'hidden' });

  await page.setViewportSize({ width: 1440, height: 960 });
  await geometry(291, 824, 1126, 292);
  if (initialNav === 'false') {
    await nav.click();
    await sidebar.waitFor({ state: 'hidden' });
    await geometry(23, 1092, 1126, 292);
  }
}

async function stageSettings(page, ui, engine) {
  const initial = await stageCanvas(ui).elementHandle();
  const inspectorColor = () => ui.properties.evaluate(node => getComputedStyle(node).backgroundColor);
  const systemDark = await inspectorColor();
  const settings = async change => {
    await ui.id('toolkit-settings-open').click();
    await change();
    await ui.id('toolkit-settings-close').click();
    await ui.id('toolkit-settings').waitFor({ state: 'hidden' });
  };
  const choose = language => settings(async () => {
    await ui.id('toolkit-settings-language').getByRole('combobox').click();
    await ui.option(language).click();
  });
  const appearance = name => settings(() => ui.id(`toolkit-appearance-${name}`).click());
  const en = 'properties.pam.json: 0/2 images, 1 sprites';
  await ui.status.getByText(en, { exact: true }).waitFor();

  await choose('中文');
  await ui.status.getByText('properties.pam.json：已加载 0/2 个图像，1 个 Sprite', { exact: true }).waitFor();
  await sameStageCanvas(ui, initial, 'switching to Chinese');
  if (screenshots) await page.screenshot({ path: join(screenshots, `pam-properties-${engine}-locale-zh.png`) });
  await choose('English');
  await ui.status.getByText(en, { exact: true }).waitFor();
  await sameStageCanvas(ui, initial, 'restoring English');

  await appearance('light');
  await page.locator('.nsh-root.nsh-scheme-light').waitFor();
  await ui.status.getByText(en, { exact: true }).waitFor();
  await sameStageCanvas(ui, initial, 'switching to Light');
  assert.notEqual(await inspectorColor(), systemDark, 'Light changes the actual inspector surface');
  if (screenshots) await page.screenshot({ path: join(screenshots, `pam-properties-${engine}-theme-light.png`) });
  await appearance('system');
  await page.waitForFunction(expected => {
    const panel = document.querySelector('[data-testid="pam-properties-panel"]');
    return !!document.querySelector('.nsh-root:not(.nsh-scheme-light)')
      && matchMedia('(prefers-color-scheme: dark)').matches
      && panel && getComputedStyle(panel).backgroundColor === expected;
  }, systemDark);
  await ui.status.getByText(en, { exact: true }).waitFor();
  await sameStageCanvas(ui, initial, 'restoring System appearance');
  return initial;
}

async function capture(page, ui, engine, size) {
  const prefix = join(screenshots, `${engine}-${size}-nsh`);
  await page.evaluate(async () => {
    await window.document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  await page.screenshot({ path: prefix + '-initial.png' });
  await ui.advanced();
  await ui.source.scrollIntoViewIfNeeded();
  await page.screenshot({ path: prefix + '-advanced.png' });
  await ui.id('pam-frame-source-toggle').click();
  await ui.source.waitFor({ state: 'hidden' });
  console.log(JSON.stringify({
    engine, screen: size, inspector: await ui.properties.boundingBox(), stage: await ui.id('pam-stage').boundingBox(),
  }));
}

async function v6(page, engine) {
  const ui = controls(page);
  const { id, option, source, sourceError, value, enter, instance, frame, status } = ui;
  await page.goto(url);
  await ui.route();
  await ui.load('properties.pam.json', Buffer.from(JSON.stringify(document)));
  await ui.properties.waitFor();
  await inspectorGeometry(ui);
  const initialCanvas = await stageSettings(page, ui, engine);
  await workspaceGeometry(page, ui, initialCanvas);
  const sectionNames = ['Document', 'Sprite', 'Instance', 'Frame', 'Frame events / advanced editing'];
  const positions = await Promise.all(sectionNames.map(async name => {
    const summary = ui.properties.getByRole('button', { name, exact: true });
    await summary.waitFor();
    return summary.evaluate(element => element.getBoundingClientRect().top);
  }));
  assert.deepEqual(positions, [...positions].sort((a, b) => a - b), 'inspector preserves legacy section order');
  await value('pam-sprite-name', 'original-main');
  await value('pam-sprite-fps', 30);
  await ui.caption('#4 · petal').waitFor();
  assert.ok(!await source.isVisible(), 'advanced editor starts collapsed');
  assert.ok(await id('pam-undo').isDisabled());
  if (screenshots) await capture(page, ui, engine, 'wide');

  await frame(2, 5);
  await ui.advanced();
  assert.deepEqual(await inputShell(source), { height: 210, radius: '12px' }, 'advanced frame editor field');
  assert.equal((await id('pam-apply-frame-source').boundingBox()).height, 29);
  await page.waitForFunction(() => {
    const root = window.document.querySelector('[data-testid="pam-frame-source-input"]');
    const value = (root?.matches('textarea') ? root : root?.querySelector('textarea'))?.value;
    return value && JSON.parse(value).change.length === 0;
  });
  const hold = await ui.snapshot();
  assert.deepEqual(hold.command, []);
  assert.deepEqual(hold.change, []);
  const holdEditor = await source.elementHandle();
  await ui.apply('{invalid JSON');
  await sourceError.waitFor();
  assert.ok(await holdEditor.evaluate(element => element.isConnected), 'typing and validation keep the current editor mounted');
  assert.ok(await id('pam-undo').isDisabled(), 'syntax failure must not create history');
  assert.equal(await source.inputValue(), '{invalid JSON', 'invalid draft remains editable');
  // A draft is for a particular frame, not a global text editor.
  await frame(3, 5);
  await page.waitForFunction(previous => !previous.isConnected, holdEditor);
  assert.deepEqual((await ui.snapshot()).change[0].transform, matrix(30, 2));
  await frame(2, 5);
  assert.deepEqual(await ui.snapshot(), hold);

  await value('pam-instance-transform-x', 11.25);
  await value('pam-instance-alpha', 1);
  // The same real Select must support keyboard opening and dismissal.
  await instance.focus();
  await page.keyboard.press('ArrowDown');
  await option('#9 · leaf').waitFor();
  await page.keyboard.press('Escape');
  await option('#9 · leaf').waitFor({ state: 'hidden' });
  await ui.caption('#4 · petal').waitFor();
  await ui.choose(instance, '#9 · leaf');
  await value('pam-instance-transform-x', 7);
  await ui.choose(instance, '#4 · petal');
  await enter('pam-instance-transform-x', 27.5);
  await value('pam-instance-transform-x', 27.5);
  await enter('pam-instance-alpha', 0.4);
  await value('pam-instance-alpha', 0.4);
  let snapshot = await ui.snapshot();
  assert.equal(snapshot.change.length, 1, 'successive transform and color edits share one keyframe');
  assert.equal(snapshot.change[0].index, 4);
  assert.deepEqual(snapshot.change[0].transform, matrix(27.5, -3.5));
  assert.ok(snapshot.change[0].color.every((value, i) => Math.abs(value - [0.2, 0.4, 0.6, 0.4][i]) < 1e-6));

  await id('pam-remove-instance').click();
  await ui.caption('#9 · leaf').waitFor();
  snapshot = await ui.snapshot();
  assert.deepEqual(snapshot.remove, [{ index: 4 }]);
  assert.ok(!snapshot.change.some(change => change.index === 4));
  await frame(3, 5);
  assert.ok(!(await ui.snapshot()).change.some(change => change.index === 4), 'remove drops later now-orphaned keyframes');
  await frame(4, 5);
  await instance.click();
  await option('#4 · leaf').waitFor();
  await option('#4 · leaf').click();
  await value('pam-instance-transform-x', 40);
  assert.deepEqual((await ui.snapshot()).change[0].transform, matrix(40, 3), 'a reused slot is not removed');

  await frame(2, 5);
  await id('pam-undo').click();
  await ui.choose(instance, '#4 · petal');
  await value('pam-instance-alpha', 0.4);
  await id('pam-instance-add-disclosure').click();
  await ui.choose(ui.combo('pam-instance-resource'), 'Sprite #0: limb');
  await id('pam-add-instance').click();
  snapshot = await ui.snapshot();
  assert.ok(snapshot.append.some(append => append.index === 10 && append.resource === 0 && append.sprite));
  await instance.click();
  await option('#10 · limb').waitFor();
  await option('#10 · limb').click();

  // Syntactically valid but semantically impossible edits are rejected atomically.
  await ui.apply({
    ...snapshot,
    append: [...snapshot.append, { index: 77, resource: 999 }],
  });
  await status.getByText(/references a missing resource/).waitFor();
  await frame(3, 5);
  await frame(2, 5);
  assert.deepEqual(await ui.snapshot(), snapshot);
  const change = {
    ...snapshot,
    label: 'restored label',
    stop: true,
    command: [eventCommand],
    change: snapshot.change.map(move => ({
      ...move, source_rectangle: { position: [1, 2], size: [4, 5] },
    })),
  };
  await ui.apply(change);
  await sourceError.waitFor({ state: 'hidden' });
  await value('pam-frame-label', 'restored label');
  assert.equal(await ui.properties.getByRole('checkbox', { name: 'Stop frame', exact: true }).getAttribute('aria-checked'), 'true');
  assert.deepEqual(await ui.snapshot(), change);
  await id('pam-undo').click();
  await value('pam-frame-label', '');
  assert.deepEqual(await ui.snapshot(), snapshot);
  await id('pam-redo').click();
  await value('pam-frame-label', 'restored label');
  const frameLabel = ui.text('pam-frame-label');
  await frameLabel.fill('committed by blur');
  await frameLabel.blur();
  assert.equal((await ui.snapshot()).label, 'committed by blur', 'blurring a modified property commits to the document');
  await id('pam-undo').click();
  await value('pam-frame-label', 'restored label');

  await enter('pam-sprite-name', 'renamed-main');
  await value('pam-sprite-name', 'renamed-main');
  await enter('pam-sprite-fps', 24.5);
  await value('pam-sprite-fps', 24.5);
  await id('pam-add-sprite').click();
  await value('pam-sprite-name', 'sprite_1');
  await value('pam-sprite-fps', 30);
  await id('pam-frame-number').getByText('1/1', { exact: true }).waitFor();
  await id('pam-undo').click();
  await value('pam-sprite-name', 'renamed-main');
  await id('pam-redo').click();
  const handle = id('pam-workspace').getByTestId('tool-drawer-handle');
  await handle.click();
  const drawer = id('tool-drawer-panel').and(page.locator(':visible'));
  const sprite = drawer.getByRole('combobox', { name: 'Sprite', exact: true });
  await ui.choose(sprite, 'sprite_1');
  await ui.choose(sprite, 'MainSprite');
  await drawer.getByTestId('tool-drawer-close').click();
  await value('pam-sprite-name', 'renamed-main');
  await value('pam-sprite-fps', 24.5);
  await frame(2, 5);

  if (screenshots) {
    await ui.advanced();
    await source.scrollIntoViewIfNeeded();
    await page.screenshot({ path: join(screenshots, `pam-properties-${engine}-inspector.png`) });
  }
  const bytes = await ui.save('properties.pam');
  assert.equal(bytes.readUInt32LE(0), 0xBAF01954);
  assert.equal(bytes.readUInt32LE(4), 6);
  await ui.load('properties-reopened.pam', bytes);
  await sameStageCanvas(ui, initialCanvas, 'opening the saved document in a second tab');
  await value('pam-sprite-name', 'renamed-main');
  await value('pam-sprite-fps', 24.5);
  await frame(2, 5);
  await value('pam-frame-label', 'restored label');
  const reopened = await ui.snapshot();
  assert.deepEqual(reopened.command, [eventCommand]);
  assert.deepEqual(reopened.change[0].source_rectangle, { position: [1, 2], size: [4, 5] });
  assert.deepEqual(reopened.change[0].transform, matrix(27.5, -3.5));
  assert.equal(reopened.change[0].color[3], 0.4);
  assert.ok(reopened.append.some(append => append.index === 10 && append.resource === 0 && append.sprite));
  assert.deepEqual(await ui.save('properties-reopened.pam'), bytes, 'untouched reopened binary is byte-exact');

  const navigation = id('toolkit-nav-toggle');
  if (await navigation.getAttribute('aria-expanded') === 'false') await navigation.click();
  await id('toolkit-nav-home').click();
  await id('toolkit-welcome').waitFor();
  await page.waitForFunction(canvas => !canvas.isConnected && canvas.width === 1 && canvas.height === 1, initialCanvas);
  await ui.route();
  await sameStageCanvas(ui, initialCanvas, 'returning to PAM from Home');
  await page.waitForFunction(canvas => canvas.isConnected && canvas.width > 1 && canvas.height > 1, initialCanvas);
  const active = ui.role('properties-reopened.pam', 'tab');
  assert.equal(await active.getAttribute('aria-selected'), 'true', 'PAM restores the active tab');
  await id('pam-frame-number').getByText('2/5', { exact: true }).waitFor();
  await value('pam-sprite-name', 'renamed-main');
  await value('pam-sprite-fps', 24.5);
  await value('pam-frame-label', 'restored label');
  assert.deepEqual(await ui.snapshot(), reopened, 'PAM preserves the frame state while the canvas is parked');
  await initialCanvas.dispose();
}

async function oldVersions(page) {
  const ui = controls(page);
  const { id, text, properties, status } = ui;
  await page.goto(url);
  await ui.route();
  await ui.load('legacy.pam.json', Buffer.from(JSON.stringify(legacy)));
  assert.ok(!await properties.isVisible(), 'compact inspector is closed by default');
  await id('pam-properties-toggle').click();
  await properties.waitFor();
  assert.ok(!await text('pam-sprite-name').isVisible(), 'PAM v3 has no sprite names');
  assert.ok(!await text('pam-sprite-fps').isVisible(), 'PAM v3 uses the document FPS');
  await id('pam-add-sprite').click();
  await id('pam-frame-number').getByText('1/1', { exact: true }).waitFor();
  await id('pam-close-properties').click();
  await properties.waitFor({ state: 'hidden' });
  const bytes = await ui.save('legacy.pam');
  assert.equal(bytes.readUInt32LE(4), 3);
  await ui.load('legacy-reopened.pam', bytes);
  await id('pam-frame-number').getByText('1/2', { exact: true }).waitFor();
  const handle = id('pam-workspace').getByTestId('tool-drawer-handle');
  await handle.click();
  const drawer = id('tool-drawer-panel').and(page.locator(':visible'));
  await ui.choose(drawer.getByRole('combobox', { name: 'Sprite', exact: true }), 'sprite_0');
  await drawer.getByTestId('tool-drawer-close').click();
  await id('pam-frame-number').getByText('1/1', { exact: true }).waitFor();

  // Version 4 is the exact boundary at which the codec stores these fields.
  const v4 = { ...legacy, version: 4, main_sprite: { ...legacy.main_sprite, name: 'v4-main', frame_rate: 24 } };
  await ui.load('v4.pam.json', Buffer.from(JSON.stringify(v4)));
  const emptyCount = 'v4.pam.json: 0/0 images, 0 sprites';
  await status.getByText(emptyCount, { exact: true }).waitFor();
  await ui.role('legacy-reopened.pam', 'tab').click();
  await status.getByText('legacy-reopened.pam: 0/0 images, 1 sprites', { exact: true }).waitFor();
  await ui.role('v4.pam.json', 'tab').click();
  await status.getByText(emptyCount, { exact: true }).waitFor();
  await id('pam-properties-toggle').click();
  await ui.value('pam-sprite-name', 'v4-main');
  await ui.value('pam-sprite-fps', 24);
  await id('pam-add-sprite').click();
  await ui.value('pam-sprite-name', 'sprite_0');
  await ui.value('pam-sprite-fps', 24);
  await id('pam-close-properties').click();
  assert.equal((await ui.save('v4.pam')).readUInt32LE(4), 4);
}

async function compactV6(page, engine) {
  const ui = controls(page);
  await page.goto(url);
  await ui.route();
  await ui.load('properties.pam.json', Buffer.from(JSON.stringify(document)));
  await ui.id('pam-properties-toggle').click();
  await ui.properties.waitFor();
  assert.equal((await ui.properties.boundingBox()).width, 300, 'compact inspector keeps its original sheet width');
  await inspectorGeometry(ui);

  const field = ui.text('pam-frame-label');
  const panel = await ui.properties.boundingBox();
  assert.ok((await field.boundingBox()).y >= panel.y + panel.height, 'Frame follows the full Instance section below the compact fold');
  await field.scrollIntoViewIfNeeded();
  const frame = await field.boundingBox();
  assert.ok(frame.y >= panel.y && frame.y + frame.height <= panel.y + panel.height, 'Frame field scrolls into the compact sheet');
  await ui.enter('pam-frame-label', 'compact-label');
  await ui.value('pam-frame-label', 'compact-label');
  await ui.id('pam-undo').click();
  await ui.value('pam-frame-label', '');
  if (screenshots) await capture(page, ui, engine, 'narrow');

  // Check the document summary in a clean workspace rather than one whose
  // explicit validation error is intentionally still shown in the status bar.
  await ui.id('pam-add-sprite').click();
  await ui.status.getByText('properties.pam.json: 0/2 images, 2 sprites', { exact: true }).waitFor();
  await ui.id('pam-undo').click();
  await ui.status.getByText('properties.pam.json: 0/2 images, 1 sprites', { exact: true }).waitFor();
}

async function check(engine, options) {
  const browser = await engine.launch(options);
  const errors = [];
  try {
    const run = async (viewport, exercise) => {
      const page = await browser.newPage({ acceptDownloads: true, locale: 'en-US', colorScheme: 'dark', viewport });
      page.setDefaultTimeout(20_000);
      page.on('pageerror', error => errors.push(error.message));
      try {
        await exercise(page, engine.name());
      } finally {
        await page.close();
      }
    };
    await run({ width: 1440, height: 960 }, v6);
    await run({ width: 390, height: 844 }, oldVersions);
    await run({ width: 390, height: 844 }, compactV6);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: PAM v6 Sprite, Instance lifetimes and Frame Source undo/save/reopen; inspector geometry, localized document status and compact PAM v3/v4/v6 controls passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  if (screenshots) await mkdir(screenshots, { recursive: true });
  const selected = process.env.NSH_TEST_ENGINE;
  if (!selected || selected === 'chromium') {
    await check(chromium, {
      ...(process.env.PLAYWRIGHT_CHROMIUM_CHANNEL ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
      args: ['--enable-unsafe-webgpu',
        ...(process.platform === 'linux' && process.env.LIBGL_ALWAYS_SOFTWARE === '1'
          ? ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] : []),
      ],
    });
  }
  if (!selected || selected === 'webkit') await check(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
