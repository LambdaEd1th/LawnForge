const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const scheme = process.env.NSH_TEST_COLOR_SCHEME || 'dark';
const light = scheme === 'light';
const raw = Buffer.from(Array.from({ length: 600 }, (_, index) => (index * 17 + 3) % 256));
const key = 'synthetic-private-key-for-log-test';
const clean = text => text.replace(/[\u2066-\u2069]/g, '');

function near(actual, expected, label, tolerance = 1) {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, got ${actual}`);
}

async function bounds(locator) {
  const result = await locator.boundingBox();
  assert.ok(result, `${locator} has visible geometry`);
  return result;
}

async function emptyHero(workspace, phone) {
  const heading = workspace.getByTestId('crypt-empty-title');
  await heading.waitFor();
  const style = await heading.evaluate(node => {
    const glyph = node.querySelector('span') || node;
    const css = getComputedStyle(glyph);
    return { font: css.fontSize, weight: css.fontWeight, height: node.getBoundingClientRect().height };
  });
  assert.equal(style.font, phone ? '21px' : '27px');
  assert.equal(style.weight, '650');
  near(style.height, phone ? 28 : 36, 'CJK heading line box');
  // Measure both boxes in the same frame during the workspace entrance.
  const [art, open] = await workspace.evaluate(root => ['crypt-empty-visual', 'crypt-open']
    .map(key => root.querySelector('[data-testid="' + key + '"]').getBoundingClientRect().toJSON()));
  near(art.width, 320, 'responsive illustration width');
  near(art.height, phone ? 108 : 192, 'illustration height');
  near(open.height, 52, 'file button height');
  if (phone) near(open.x + open.width / 2, art.x + art.width / 2, 'file button centered');
  else assert.ok(open.right < art.x, 'file button precedes the illustration');
}

async function processingLook(workspace, dirty) {
  const button = workspace.getByTestId('crypt-process');
  await button.evaluate(async el => { await new Promise(requestAnimationFrame); for (const animation of el.getAnimations()) animation.finish(); });
  const [color,height] = await button.evaluate(node => [
    getComputedStyle(node).backgroundColor, node.getBoundingClientRect().height,
  ]);
  near(height, 40, 'conversion target remains comfortable');
  assert.equal(color, dirty ? 'rgb(51, 204, 187)' : light ? 'rgb(239, 240, 241)' : 'rgb(31, 32, 35)');
}

async function settingsLook(workspace, { phone, limit, dirty }) {
  const id = name => workspace.getByTestId('crypt-' + name);
  const counter = id('range-bytes');
  await counter.filter({ hasText: limit + ' bytes' }).waitFor();
  assert.equal(clean(await id('key-encoding').textContent()), 'UTF-8');
  assert.equal(clean(await counter.textContent()), limit + ' bytes');
  const keyField = id('key-field');
  const [panel, key, range, presets, meter, process, flow, preview, header] = await Promise.all([
    id('settings'), keyField, id('range-field'), id('presets'), id('scope'), id('process'), id('flow'),
    id('preview'),id('document-header')
  ].map(bounds));
  assert.ok(panel.y > header.y && key.y > panel.y && range.y > key.y + key.height);
  near(key.height, 40, 'key height');
  near(range.height, 40, 'range height');
  for (const control of [keyField, id('range-field')]) {
    const style = await control.evaluate(el => {
      const css = getComputedStyle(el);
      return [css.borderRadius, css.backgroundColor];
    });
    assert.deepEqual(style, ['12px', light ? 'rgb(239, 240, 241)' : 'rgb(31, 32, 35)'],
      'conversion settings use the shared property surface');
  }
  near(range.width, key.width, 'field widths');
  near(presets.width, key.width, 'preset group width');
  assert.ok(meter.y > presets.y + presets.height && process.y > meter.y + meter.height);
  near(process.width, presets.width, 'full-width process action');
  const preset = id('preset');
  assert.equal(await preset.count(), 3);
  for (const control of await preset.all()) {
    const selected = (await control.getAttribute('aria-label')) === String(limit);
    assert.equal(await control.getAttribute('aria-pressed'), String(selected));
    near((await bounds(control)).height, 34, 'preset target');
  }
  await id('scope').filter({hasText: limit + ' B'}).waitFor();
  const input = keyField.locator('input');
  assert.equal(await input.getAttribute('type'), 'password');
  assert.equal(await input.getAttribute('autocomplete'), 'off');
  near(flow.x, panel.x, 'output attached to settings');
  near(flow.y, panel.y + panel.height + 10, 'output follows settings');
  if (phone) {
    near(preview.width, panel.width, 'full-width phone column');
    near(preview.y, flow.y + flow.height + 10, 'phone stacks preview below output');
  } else {
    near(preview.y, panel.y, 'desktop previews start beside settings');
    near(preview.x, panel.x + panel.width + 10, 'desktop preview gutter');
  }
  await processingLook(workspace, dirty);
}

function preview(page, side) {
  const region = page.getByRole('region', { name: `${side}十六进制预览`, exact: true });
  const frame = page.getByTestId('crypt-hex-frame').filter({ has: region });
  return { frame, region, vertical: region.getByTestId('crypt-hex-scroll-y'), rows: region.getByTestId('crypt-hex-line') };
}

async function previewLanes(ui, data) {
  const count = Math.ceil(Math.min(128, data.length) / 16);
  assert.equal(await ui.rows.count(), count, 'only the first 128 bytes are previewed');
  const row = ui.rows.first();
  const offset = row.getByTestId('crypt-hex-offset');
  const hex = row.getByTestId('crypt-hex-bytes');
  const ascii = row.getByTestId('crypt-hex-ascii');
  const [frame, line, address, bytes, characters] = await Promise.all([ui.frame, row, offset, hex, ascii].map(bounds));
  assert.equal(clean(await offset.textContent()), '00000000');
  assert.equal(clean(await hex.textContent()), [...data.subarray(0, 16)]
    .map(value => value.toString(16).toUpperCase().padStart(2, '0')).join(' '));
  assert.equal(clean(await ascii.textContent()), [...data.subarray(0, 16)]
    .map(value => value >= 32 && value <= 126 ? String.fromCharCode(value) : '·').join(''));
  const colors = await Promise.all([offset, hex, ascii].map(lane => lane.evaluate(node =>
    getComputedStyle(node.querySelector('span') || node).color)));
  assert.deepEqual(colors, [light ? 'rgb(0, 117, 104)' : 'rgb(108, 248, 230)',
    light ? 'rgb(90, 94, 100)' : 'rgb(165, 168, 173)', light ? 'rgb(100, 105, 112)' : 'rgb(147, 151, 158)']);
  const [scrollX, scrollY] = await Promise.all([
    ui.region.evaluate(node => node.scrollLeft), ui.vertical.evaluate(node => node.scrollTop),
  ]);
  near(line.x - frame.x + scrollX, 11, 'first row inset');
  near(line.y - frame.y + scrollY, 9, 'first row top inset');
  const pitch = 26;
  near(line.height, pitch, 'row pitch');
  near(address.width, 62, 'offset lane width');
  near(bytes.x - (address.x + address.width), 10, 'offset/hex gutter');
  near(characters.x - (bytes.x + bytes.width), 10, 'hex/ASCII gutter');
  near(characters.width, 114, 'ASCII lane width');
  near(frame.height, Math.min(168, Math.max(92, pitch * count + 18)), 'preview viewport height');
  return frame;
}

async function previewBorder(ui) {
  const { style, inset, width, frameWidth } = await ui.frame.evaluate(frame => {
    const stroke = frame.querySelector(':scope > .nsh-border');
    const outline = stroke.getBoundingClientRect();
    const viewport = frame.getBoundingClientRect();
    return { style: getComputedStyle(stroke).borderTopStyle, inset: outline.x - viewport.x,
      width: outline.width, frameWidth: viewport.width };
  });
  assert.equal(style, 'solid');
  near(inset, 0, 'the painted border starts at the viewport edge');
  near(width, frameWidth, 'the painted border spans the viewport');
}

async function wheelPreview(page, ui, opposite, { horizontal = false } = {}) {
  await ui.region.scrollIntoViewIfNeeded();
  const scroller = horizontal ? ui.region : ui.vertical;
  const peer = horizontal ? opposite.region : opposite.vertical;
  const axis = horizontal ? 'scrollLeft' : 'scrollTop';
  const read = node => node.evaluate((element, key) => element[key], axis);
  const [box, before, peerBefore] = await Promise.all([bounds(ui.region), read(scroller), read(peer)]);
  if (horizontal) await previewBorder(ui);
  const tail = horizontal ? ui.rows.first().getByTestId('crypt-hex-ascii') : ui.rows.last().getByTestId('crypt-hex-offset');
  const character = await tail.elementHandle();
  const clip = await ui.region.elementHandle();
  const target = await scroller.elementHandle();
  try {
    await page.mouse.move(box.x + 32, box.y + 24);
    await page.mouse.wheel(horizontal ? 500 : 0, horizontal ? 0 : 500);
    await page.waitForFunction(({ character, clip, target, axis, before, horizontal }) => {
      const outer = clip.getBoundingClientRect();
      const text = character.getBoundingClientRect();
      return target[axis] > before && (horizontal
        ? text.left >= outer.left && text.right <= outer.right + 1
        : text.top >= outer.top && text.bottom <= Math.min(outer.bottom, innerHeight) + 1);
    }, { character, clip, target, axis, before, horizontal });
  } finally {
    await Promise.all([character, clip, target].map(node => node.dispose()));
  }
  assert.equal(await read(peer), peerBefore, 'scrolling one preview does not move the other');
  if (horizontal) await previewBorder(ui);
}

async function roundTrip(engine, options) {
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      locale: 'zh-CN',
      colorScheme: scheme,
      viewport: { width: 1440, height: 960 },
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const tool = page.getByRole('button', { name: 'Crypt-Data', exact: true });
    if (screenshots && engine === chromium) {
      await tool.waitFor();
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, 'home-dark-1440.png') });
    }
    await tool.click({ timeout: 20000 });
    const workspace = page.getByTestId('crypt-workspace');
    await workspace.getByText('加密或解密 PopCap Crypt-Data', { exact: true }).waitFor();
    await emptyHero(workspace, false);
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-data-dark-1440.png') });
    }

    async function open(caption, name, buffer) {
      const [chooser] = await Promise.all([
        page.waitForEvent('filechooser'),
        workspace.getByRole('button', { name: caption, exact: true }).click(),
      ]);
      await chooser.setFiles({ name, mimeType: 'application/octet-stream', buffer });
      await workspace.getByRole('tab', { name, exact: true }).waitFor();
    }

    async function exportFile(expectedName) {
      const downloadPromise = page.waitForEvent('download');
      await workspace.getByRole('button', { name: '导出结果', exact: true }).click();
      const download = await downloadPromise;
      assert.equal(download.suggestedFilename(), expectedName);
      return readFile(await download.path());
    }

    await open('选择文件', 'synthetic.bin', raw);
    const pendingMark = workspace.getByTestId('crypt-tab-unsaved');
    assert.equal(await pendingMark.evaluate(node => getComputedStyle(node).backgroundColor),
      'rgb(240, 189, 85)', 'pending conversion uses the legacy gold in both themes');
    const exportButton = workspace.getByRole('button', { name: '导出结果', exact: true });
    assert.ok(await exportButton.isDisabled());
    await settingsLook(workspace, { phone: false, limit: 256, dirty: true });
    await page.waitForFunction(() => Number(getComputedStyle(document.querySelector('[data-testid="crypt-export"]')).opacity) < 0.5);
    const inputPreview = preview(page, '输入');
    const outputPreview = preview(page, '输出');
    const pending = page.getByTestId('crypt-preview-pending');
    const initialBox = await previewLanes(inputPreview, raw);
    const placeholder = await bounds(pending);
    near(initialBox.width, placeholder.width, 'desktop columns have equal width');
    near(placeholder.x, initialBox.x, 'pending data aligns with source');
    near(placeholder.y - initialBox.y - initialBox.height, 18, 'output follows input');
    near(placeholder.height, 172, 'output reserves space for comparison');
    assert.equal(await pending.evaluate(node => getComputedStyle(node.querySelector(':scope > .nsh-border') || node)
      .borderTopStyle), 'dashed');
    assert.equal(await outputPreview.region.count(), 0);

    const keyInput = workspace.getByTestId('crypt-key-field').locator('input[type="password"]');
    assert.equal(await keyInput.getAttribute('aria-label'), '密钥');
    await keyInput.fill(key);
    await page.getByRole('button', { name: '128', exact: true }).click();
    await page.getByRole('button', { name: '开始加密', exact: true }).click();
    const encrypted = await exportFile('synthetic.bin.cdat');
    assert.deepEqual(encrypted.subarray(0, 11), Buffer.from('CRYPT_RES\n\0'));
    assert.equal(encrypted.readBigUInt64LE(11), BigInt(raw.length));
    assert.notDeepEqual(encrypted.subarray(19, 19 + 128), raw.subarray(0, 128));
    assert.deepEqual(encrypted.subarray(19 + 128), raw.subarray(128));
    await processingLook(workspace, false);
    await workspace.getByRole('button', { name: '64', exact: true }).click();
    await workspace.getByRole('button', { name: '应用并重新加密', exact: true }).waitFor();
    assert.ok(await exportButton.isDisabled(), 'editing the range makes the output stale');
    await processingLook(workspace, true);
    await workspace.getByRole('button', { name: '128', exact: true }).click();
    await workspace.getByRole('button', { name: '重新加密', exact: true }).waitFor();
    assert.equal(await pending.count(), 0);
    assert.equal(await pendingMark.count(), 0, 'processing clears the pending tab marker');
    const [inputBox, outputBox] = await Promise.all([previewLanes(inputPreview, raw), previewLanes(outputPreview, encrypted)]);
    near(inputBox.x, outputBox.x, 'offset lanes align');
    near(outputBox.y - inputBox.y, 208, 'output follows input');
    const switchView = mode => workspace.getByTestId('workspace-view-' + mode).click();
    await switchView('secondary');
    const [a, b] = await Promise.all([inputPreview.frame, outputPreview.frame].map(bounds));
    near(a.y, b.y, 'full preview aligns input and output');
    near(b.x - a.x - a.width, 16, 'full preview gutter');
    await switchView('all');
    assert.equal(clean(await inputPreview.rows.last().getByTestId('crypt-hex-offset').textContent()), '00000070');
    await wheelPreview(page, inputPreview, outputPreview);
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-preview-dark-1440.png') });
    }

    await page.getByRole('button', { name: "LawnForge", exact: true }).click();
    await page.getByRole('button', { name: '返回 Crypt-Data', exact: true }).click();
    await page.getByRole('tab', { name: 'synthetic.bin', exact: true }).waitFor();
    assert.ok(await exportButton.isEnabled());

    await page.getByTestId('crypt-workspace').evaluate((workspace, bytes) => {
      const dataTransfer = new DataTransfer();
      const file = new File([new Uint8Array(bytes)], 'synthetic.bin.cdat');
      dataTransfer.items.add(file);
      workspace.dispatchEvent(new DragEvent('drop', {
        bubbles: true,
        cancelable: true,
        dataTransfer,
      }));
    }, [...encrypted]);
    await page.getByRole('tab', { name: 'synthetic.bin.cdat', exact: true }).waitFor();
    await keyInput.fill(key);
    await page.getByRole('button', { name: '128', exact: true }).click();
    await page.getByRole('button', { name: '开始解密', exact: true }).click();
    assert.deepEqual(await exportFile('synthetic.bin'), raw);

    const logs = await copyConverterLogs(page);
    for (const line of [
      '[CRYPT-DATA] [INFO] [OPEN] Opened synthetic.bin (原始文件)',
      '[CRYPT-DATA] [INFO] [ENCRYPT] Processed synthetic.bin (600 -> 619 bytes)',
      '[CRYPT-DATA] [INFO] [OPEN] Opened synthetic.bin.cdat (CRYPT_RES)',
      '[CRYPT-DATA] [INFO] [DECRYPT] Processed synthetic.bin.cdat (619 -> 600 bytes)',
      '[CRYPT-DATA] [INFO] [EXPORT] Exported synthetic.bin.cdat',
      '[CRYPT-DATA] [INFO] [EXPORT] Exported synthetic.bin',
    ]) assert.ok(logs.split('\n').some(entry => entry.endsWith(line)), 'Missing Settings log: ' + line);
    assert.ok(!logs.includes(key), 'logs never include the Crypt-Data key');

    await page.getByRole('button', { name: '关闭 synthetic.bin.cdat', exact: true }).click();
    assert.equal(await page.getByRole('tab').count(), 1);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.querySelector('[data-testid="lawnforge-sidebar"]')
      ?.getBoundingClientRect().width === 280);
    await page.getByRole('button', { name: "LawnForge", exact: true }).click();
    const sidebar = page.getByTestId('lawnforge-sidebar');
    const toggle = page.getByTestId('lawnforge-nav-toggle');
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    await toggle.click();
    const mounted = await sidebar.elementHandle();
    await sidebar.getByRole('button', { name: 'Crypt-Data', exact: true }).click();
    await page.getByRole('tab', { name: 'synthetic.bin', exact: true }).waitFor();
    await sidebar.waitFor({ state: 'hidden' });
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    assert.ok(await sidebar.evaluate((node, previous) => node === previous, mounted));
    await workspace.getByTestId('crypt-output-file').filter({hasText: 'synthetic.bin.cdat'}).waitFor();
    assert.equal(clean(await exportButton.textContent()).trim(), '导出结果');
    assert.ok(await exportButton.isEnabled(), 'the icon control retains its accessible label and saved result');
    await settingsLook(workspace, { phone: true, limit: 128, dirty: false });
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-data-dark-390.png') });
      await workspace.getByTestId('crypt-settings').scrollIntoViewIfNeeded();
      await page.screenshot({ path: join(screenshots, 'crypt-settings-dark-390.png') });
    }
    const [compactInput, compactOutput] = await Promise.all([previewLanes(inputPreview, raw), previewLanes(outputPreview, encrypted)]);
    near(compactInput.width, compactOutput.width, 'stacked preview widths match');
    near(compactInput.x, compactOutput.x, 'stacked previews start on the same left edge');
    near(compactOutput.y - compactInput.y, 208, 'stacked Crypt-Data preview spacing');
    assert.ok(compactOutput.width < 556, 'the compact row needs horizontal scrolling to reveal ASCII');
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
      'the preview scrolls inside the viewport and never widens the page');
    await wheelPreview(page, outputPreview, inputPreview, { horizontal: true });
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-preview-dark-390.png') });
    }
    const small = raw.subarray(0, 20);
    await open('添加文件', 'short-preview.bin', small);
    await previewLanes(inputPreview, small);
    await workspace.getByRole('button', { name: '关闭 short-preview.bin', exact: true }).click();
    await workspace.getByRole('button', { name: '关闭 synthetic.bin', exact: true }).click();
    await emptyHero(workspace, true);
    if (screenshots && engine === chromium) {
      await page.screenshot({ path: join(screenshots, 'crypt-empty-dark-390.png') });
    }
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: Crypt-Data settings and empty hero parity, round trip, redacted logs, compact navigation and independent previews passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const selected = process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_ENGINE;
  const channel = process.env.PLAYWRIGHT_CHROMIUM_CHANNEL;
  if (!selected || selected === 'chromium') await roundTrip(chromium, channel ? { channel } : {});
  if (!selected || selected === 'webkit') await roundTrip(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
