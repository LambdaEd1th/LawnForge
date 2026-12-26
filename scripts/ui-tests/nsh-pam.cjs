// Run against nsh package --target web served at UI_TEST_URL.
const assert = require('node:assert/strict');
const { mkdir, readdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { copyConverterLogs } = require('./converter-logs.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const sample = join(__dirname, '..', '..', 'crates', 'formats', 'pam-codec', 'sample', 'sunflower');
const original = join(sample, 'SUNFLOWER.PAM');
const privateSaveError = '/test-only/private/pam/save-error';
const privateSpritesError = '/test-only/private/pam/sprites-error';

function entries(zip) {
  const result = new Map();
  let offset = 0;
  while (offset + 30 <= zip.length && zip.readUInt32LE(offset) === 0x04034b50) {
    assert.equal(zip.readUInt16LE(offset + 8), 0, 'source PNGs are stored');
    const size = zip.readUInt32LE(offset + 18);
    const nameLength = zip.readUInt16LE(offset + 26);
    const extraLength = zip.readUInt16LE(offset + 28);
    const name = zip.subarray(offset + 30, offset + 30 + nameLength).toString();
    const start = offset + 30 + nameLength + extraLength;
    assert.ok(!result.has(name));
    result.set(name, zip.subarray(start, start + size));
    offset = start + size;
  }
  return result;
}

async function sunflowerPixels(page, png) {
  return page.evaluate(async data => {
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(data)], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d');
    context.drawImage(bitmap, 0, 0);
    const pixels = context.getImageData(0, 0, bitmap.width, bitmap.height).data;
    let yellow = 0;
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i] > 170 && pixels[i + 1] > 125 && pixels[i + 2] < 85) yellow++;
    }
    return yellow;
  }, [...png]);
}

async function topbarPaint(page, navigation) {
  const nav = {
    x: Math.ceil(navigation.x), y: Math.ceil(navigation.y),
    width: Math.floor(navigation.width), height: Math.floor(navigation.height),
  };
  const png = await page.screenshot({
    scale: 'css', clip: { x: 0, y: 0, width: nav.x + nav.width, height: nav.y + nav.height },
  });
  return page.evaluate(async ({ data, nav }) => {
    const encoded = Uint8Array.from(atob(data), byte => byte.charCodeAt(0));
    const image = await createImageBitmap(new Blob([encoded], { type: 'image/png' }));
    const canvas = document.createElement('canvas');
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    const inkPixels = context.getImageData(nav.x, nav.y, nav.width, nav.height).data;
    const marginPixels = context.getImageData(2, nav.y + 4, 5, nav.height - 8).data;
    let ink = 0, margin = 0;
    for (let index = 0; index < inkPixels.length; index += 4) {
      ink = Math.max(ink, (inkPixels[index] + inkPixels[index + 1] + inkPixels[index + 2]) / 3);
    }
    for (let index = 0; index < marginPixels.length; index += 4) {
      margin += marginPixels[index] + marginPixels[index + 1] + marginPixels[index + 2];
    }
    return { ink, margin: margin / (marginPixels.length * 0.75) };
  }, { data: png.toString('base64'), nav });
}

async function checkCloseConfirmation(page, trigger, engineName, sizeName) {
  const modal = page.getByRole('alertdialog', { name: '有未保存的动画修改。丢弃修改并关闭？', exact: true });
  const cancel = modal.getByTestId('pam-close-cancel');
  const discard = modal.getByTestId('pam-close-discard');
  const waitFocus = locator => locator.and(page.locator(':focus')).waitFor();
  const navigation = page.getByTestId('toolkit-nav-toggle');
  const [navBounds, navExpanded, bar] = await Promise.all([
    navigation.boundingBox(), navigation.getAttribute('aria-expanded'),
    page.getByTestId('toolkit-topbar').boundingBox(),
  ]);
  await trigger.focus();
  const paintBefore = await topbarPaint(page, navBounds);
  await page.keyboard.press('Enter');
  await modal.waitFor();
  await waitFocus(cancel);
  // The neutral button paint transitions in after the modal mounts.
  await page.waitForFunction(() => ['pam-close-cancel', 'pam-close-discard'].every(id => {
    const button = document.querySelector(`[data-testid="${id}"]`);
    return button && getComputedStyle(button).backgroundColor === 'rgb(31, 32, 35)';
  }));

  const screen = page.viewportSize();
  const layer = modal.getByTestId('pam-close-layer');
  const card = modal.getByTestId('pam-close-dialog');
  const scrim = modal.getByTestId('pam-close-scrim');
  const [bounds, panel, dismiss, confirm, belowBar, aroundBar] = await Promise.all([
    layer.boundingBox(), card.boundingBox(), cancel.boundingBox(), discard.boundingBox(),
    scrim.boundingBox(), modal.getByTestId('pam-close-toolbar-shade').boundingBox(),
  ]);
  const near = (actual, expected, tolerance = 1) =>
    assert.ok(Math.abs(actual - expected) <= tolerance, `${actual} should be within ${tolerance}px of ${expected}`);
  assert.deepEqual(bounds, { x: 0, y: 0, width: screen.width, height: screen.height });
  const barBottom = bar.y + bar.height;
  assert.deepEqual(aroundBar, { x: 0, y: 0, width: screen.width, height: barBottom });
  assert.deepEqual(belowBar, { x: 0, y: barBottom, width: screen.width, height: screen.height - barBottom });
  assert.equal(await scrim.evaluate(node => getComputedStyle(node).backgroundColor), 'rgba(0, 0, 0, 0.533)');
  const paintAfter = await topbarPaint(page, navBounds);
  assert.ok(paintAfter.ink >= paintBefore.ink * 0.90, 'the toolbar icon stays above the dark scrim');
  assert.ok(paintAfter.margin >= paintBefore.margin * 0.36 && paintAfter.margin <= paintBefore.margin * 0.57,
    `the scrim still shades the outer toolbar margins (${paintBefore.margin} to ${paintAfter.margin})`);
  near(panel.width, 284, 2);
  near(panel.height, 123, 2);
  near(panel.x + panel.width / 2, screen.width / 2);
  near(panel.y + panel.height / 2, screen.height / 2);
  near(dismiss.x - panel.x, 25);
  near(confirm.x - dismiss.x - dismiss.width, 8);
  near(dismiss.height, 36);
  near(confirm.height, 36);
  assert.equal(await card.evaluate(node => getComputedStyle(node).borderRadius), '16px');
  assert.equal(await cancel.evaluate(node => getComputedStyle(node).backgroundColor), 'rgb(31, 32, 35)');
  assert.equal(await discard.evaluate(node => getComputedStyle(node).backgroundColor), 'rgb(31, 32, 35)');
  if (screenshots) {
    await page.screenshot({ path: join(screenshots, `pam-${engineName}-${sizeName}-discard.png`) });
  }

  await page.keyboard.press('Shift+Tab');
  await waitFocus(discard);
  await page.keyboard.press('Tab');
  await waitFocus(cancel);
  await page.keyboard.press('Escape');
  await modal.waitFor({ state: 'hidden' });
  await waitFocus(trigger);

  await trigger.click();
  await modal.waitFor();
  await page.mouse.click(navBounds.x + navBounds.width / 2, navBounds.y + navBounds.height / 2);
  assert.ok(await modal.isVisible(), 'clicking the scrim must not discard changes or dismiss the dialog');
  assert.equal(await navigation.getAttribute('aria-expanded'), navExpanded, 'the modal also blocks the shell toolbar');
  return { modal, cancel, discard };
}

async function toolbarChrome(page, { compact = false, dirty = null, dark = true } = {}) {
  const id = name => page.getByTestId(name);
  const toolbar = id('pam-editor-toolbar');
  const state = id('pam-save-state');
  if (dirty === null) await state.waitFor({ state: 'hidden' });
  else await id('pam-save-state-text').getByText(dirty ? '未保存' : '已保存', { exact: true }).waitFor();
  const { bar, group, identity, mark, text, save, order } = await toolbar.evaluate(node => {
    const box = el => {
      if (!el) return null;
      const { x, y, width, height, right, bottom } = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      return { x, y, width, height, right, bottom, color: style.color, background: style.backgroundColor,
        radius: style.borderRadius, font: style.fontSize, weight: style.fontWeight };
    };
    const find = id => node.querySelector(`[data-testid="${id}"]`);
    const actions = find('pam-editor-command-group');
    const labels = 'pam-new pam-editor-divider pam-undo pam-redo pam-properties-toggle pam-sprites-export pam-save'.split(' ');
    const lookup = '[data-testid]';
    const commandNodes = [...actions.querySelectorAll(lookup)].filter(el => labels.includes(el.dataset.testid));
    const stateText = find('pam-save-state-text');
    return { bar: box(node), group: box(actions), identity: box(find('pam-editor-identity')),
      mark: box(find('pam-save-state-dot')), text: box(stateText?.querySelector('span') || stateText),
      save: box(find('pam-save-state')), order: commandNodes.map(el => [el.dataset.testid, box(el)]) };
  });
  const near = (value, expected, name) => {
    assert.ok(Math.abs(value - expected) <= 1, `${name}: expected ${expected}, got ${value}`);
  };
  const orderNames = order.map(([name]) => name);
  assert.equal(bar.height, 38, 'the toolbar maintains its 38px legacy height');
  near(group.right, bar.right - 4, 'the command group has the legacy right inset');
  if (dirty === null) {
    assert.deepEqual(orderNames, ['pam-new']);
    assert.equal(identity.width, 0, 'the empty editor reserves no space for saved status');
    return;
  }
  assert.deepEqual(orderNames, ['pam-new', 'pam-editor-divider', 'pam-undo', 'pam-redo',
    ...(compact ? ['pam-properties-toggle'] : []), 'pam-sprites-export', 'pam-save']);
  const gap = compact ? 1 : 4;
  const [, divider] = order[1];
  assert.deepEqual([divider.width, divider.height], [1, 18]);
  for (let i = 1; i < order.length; i += 1) {
    const [, prev] = order[i - 1];
    const [name, next] = order[i];
    const extra = i <= 2 ? (compact ? 2 : 4) : (name === 'pam-save' ? 6 : 0);
    near(next.x - prev.right, gap + extra, `spacing before ${name}`);
  }
  near(identity.x, bar.x + 4, 'the status starts at the legacy left inset');
  near(identity.width, save.width, 'the identity is sized to its status, not all free space');
  near(mark.x, identity.x, 'the saved-state dot is aligned with the identity');
  near(mark.y + mark.height / 2, bar.y + bar.height / 2, 'the dot is centered vertically');
  near(text.x - mark.right, 5, 'legacy dot-to-label gap');
  assert.deepEqual([mark.width, mark.height, text.font, text.weight],
    [5, 5, compact ? '9px' : '10px', '400']);
  assert.ok(parseFloat(mark.radius) >= 2.5, 'the status dot is circular');
  const warning = dark ? 'rgb(217, 164, 65)' : 'rgb(165, 105, 0)';
  const saved = dark ? 'rgb(91, 210, 154)' : 'rgb(22, 121, 79)';
  assert.equal(mark.background, dirty ? warning : saved);
  assert.equal(text.color, dirty ? warning : 'rgb(138, 142, 148)');
}

async function lightToolbar(browser) {
  const page = await browser.newPage({
    locale: 'zh-CN', colorScheme: 'light', viewport: { width: 390, height: 844 },
  });
  page.setDefaultTimeout(30_000);
  try {
    await page.goto(url);
    const id = name => page.getByTestId(name);
    await id('toolkit-nav-toggle').click();
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await id('pam-load-folder').waitFor();
    await toolbarChrome(page, { compact: true, dark: false });
    await id('pam-stage').evaluate((target, bytes) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(bytes)], 'light-fixture.pam'));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, [...await readFile(original)]);
    await page.getByRole('tab', { name: 'light-fixture.pam', exact: true }).waitFor();
    await toolbarChrome(page, { compact: true, dark: false, dirty: false });
    await id('pam-insert-frame').click();
    await toolbarChrome(page, { compact: true, dark: false, dirty: true });
  } finally {
    await page.close();
  }
}

async function check(engine, options) {
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      locale: 'zh-CN',
      colorScheme: 'dark',
      viewport: { width: 1440, height: 960 },
    });
    page.setDefaultTimeout(30_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(url);
    const button = name => page.getByRole('button', { name, exact: true });
    const id = name => page.getByTestId(name);
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await id('pam-load-folder').waitFor();
    await toolbarChrome(page);
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-empty-dark.png`) });
    }

    // Load the corpus through the actual browser folder picker.
    const choosing = page.waitForEvent('filechooser');
    await id('pam-load-folder').click();
    await (await choosing).setFiles(sample);
    const tab = page.getByRole('tab', { name: 'SUNFLOWER.PAM', exact: true });
    await tab.waitFor();
    await toolbarChrome(page, { dirty: false });
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
    const stage = id('pam-stage');
    const properties = id('pam-properties-panel');
    const propertiesToggle = id('pam-properties-toggle');
    const canvas = stage.locator('canvas[data-renderer="pam-wgpu"]');
    assert.equal(await canvas.count(), 1);
    await properties.waitFor();
    assert.equal(await propertiesToggle.count(), 0, 'desktop Properties is docked without a toggle');
    const [stageRect, panelRect] = await Promise.all([stage.boundingBox(), properties.boundingBox()]);
    assert.ok(stageRect && panelRect);
    assert.equal(Math.round(panelRect.width), 292);
    assert.ok(Math.abs(panelRect.x - stageRect.x - stageRect.width - 11) <= 1,
      'desktop Properties leaves the original gap beside the WGPU stage');
    const documentFps = properties.getByTestId('pam-document-fps').getByRole('textbox');
    assert.equal(await documentFps.inputValue(), '30');
    await documentFps.fill('27');
    await documentFps.press('Enter');
    await id('pam-workspace').getByText('390 × 390 · 27 FPS', { exact: true }).waitFor();
    await button('撤销').click();
    await id('pam-workspace').getByText('390 × 390 · 30 FPS', { exact: true }).waitFor();
    const frame = id('pam-frame-number');
    const initial = await frame.innerText();
    const total = Number(initial.split('/')[1]);
    assert.ok(total > 2, initial);
    const speed = page.getByRole('combobox', { name: '速度', exact: true });
    const playbackFps = id('pam-playback-fps').getByRole('textbox');
    const option = name => page.getByRole('option', { name, exact: true });
    await id('pam-playback-settings').click();
    await speed.click();
    await option('2x').click();
    assert.equal(await playbackFps.inputValue(), '60');
    await speed.focus();
    await page.keyboard.press('ArrowDown');
    await option('1x').waitFor();
    await page.keyboard.press('Escape');
    await option('1x').waitFor({ state: 'hidden' });
    assert.equal(await playbackFps.inputValue(), '60', 'Escape does not change the bound FPS');
    await speed.click();
    await option('1x').click();
    assert.equal(await playbackFps.inputValue(), '30');
    const reverse = page.getByRole('switch', { name: '反向', exact: true });
    assert.equal(await reverse.getAttribute('aria-checked'), 'false');
    await reverse.focus();
    await page.keyboard.press('Space');
    await reverse.and(page.locator('[aria-checked=true]')).waitFor();
    await reverse.click();
    await reverse.and(page.locator('[aria-checked=false]')).waitFor();
    await id('pam-playback-settings').click();
    await id('pam-playback-options').waitFor({ state: 'hidden' });
    const first = await stage.screenshot();
    assert.ok(await sunflowerPixels(page, first) > 100, 'WGPU presented sunflower pixels');
    await button('下一帧').click();
    await frame.getByText(`2/${total}`, { exact: true }).waitFor();
    assert.notDeepEqual(await stage.screenshot(), first, 'rendered frame changed');
    assert.equal(await canvas.count(), 1, 'playback keeps a single stage canvas');
    const scrub = page.getByRole('slider', { name: '时间轴' });
    await scrub.waitFor();
    assert.ok((await scrub.boundingBox()).width >= 10, 'the scrubber has a visible thumb');
    await scrub.press('ArrowRight');
    await frame.getByText(`3/${total}`, { exact: true }).waitFor();
    await id('pam-play').click();
    await page.waitForFunction(total => {
      const current = document.querySelector('[data-testid="pam-frame-number"]').textContent;
      return current !== `3/${total}`;
    }, total);
    await id('pam-play').click();

    const handle = id('pam-workspace').getByTestId('tool-drawer-handle');
    const drawer = id('pam-workspace').getByTestId('tool-drawer-panel');
    await handle.click();
    await drawer.waitFor();
    await button('放大').click();
    await id('pam-zoom-percentage').getByText('125%', { exact: true }).waitFor();
    await button('重置视图').click();
    await id('pam-zoom-percentage').getByText('100%', { exact: true }).waitFor();
    await handle.click();
    await drawer.waitFor({ state: 'detached' });

    const zipButton = id('pam-sprites-export');
    const saveButton = id('pam-save');
    async function download(control, filename) {
      const pending = page.waitForEvent('download');
      await control.click();
      const download = await pending;
      assert.equal(download.suggestedFilename(), filename);
      return readFile(await download.path());
    }
    async function failedDownload(control, message) {
      await page.evaluate(error => {
        const create = URL.createObjectURL;
        URL.createObjectURL = () => {
          URL.createObjectURL = create;
          throw error;
        };
      }, message);
      await control.click();
      await id('pam-status').getByText(message, { exact: true }).waitFor();
    }
    const zipBox = await zipButton.boundingBox();
    const saveBox = await saveButton.boundingBox();
    assert.ok(zipBox.x + zipBox.width <= saveBox.x && Math.abs(zipBox.y - saveBox.y) < 1);
    const raw = await readFile(original);
    assert.deepEqual(await download(saveButton, 'SUNFLOWER.pam'), raw, 'byte-exact untouched save');

    await id('pam-insert-frame').click();
    await page.waitForFunction(total =>
      document.querySelector('[data-testid="pam-frame-number"]').textContent.endsWith(`/${total + 1}`), total);
    await button('撤销').click();
    assert.equal(Number((await frame.innerText()).split('/')[1]), total);
    await button('重做').click();
    assert.equal(Number((await frame.innerText()).split('/')[1]), total + 1);
    await toolbarChrome(page, { dirty: true });
    const confirmation = await checkCloseConfirmation(page, button('关闭标签页 SUNFLOWER.PAM'), engine.name(), 'desktop');
    await confirmation.cancel.click();
    await confirmation.modal.waitFor({ state: 'hidden' });
    await tab.waitFor();
    const archive = entries(await download(zipButton, 'SUNFLOWER_sprites.zip'));
    const samplePngs = (await readdir(sample)).filter(name => name.endsWith('.png'));
    const exportedPngs = [...archive].filter(([name]) => name.endsWith('.png'));
    assert.ok(exportedPngs.length > 20);
    for (const [name, bytes] of exportedPngs) {
      // PAM can name the image "short_name|resource_id" and ship the
      // associated PNG under the resource ID. ZIP keeps the short name.
      const source = samplePngs.find(file => file === name) ??
        samplePngs.find(file => file.toLowerCase().endsWith(`_${name.toLowerCase()}`));
      assert.ok(source, name);
      const png = await readFile(join(sample, source));
      assert.deepEqual(bytes.subarray(0, 8), png.subarray(0, 8), name);
      assert.deepEqual(bytes.subarray(16, 24), png.subarray(16, 24), `${name} dimensions`);
    }
    const changed = await download(saveButton, 'SUNFLOWER.pam');
    assert.notDeepEqual(changed, raw, 'edited document was encoded');
    await failedDownload(zipButton, privateSpritesError);
    await failedDownload(saveButton, privateSaveError);
    if (screenshots) {
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-loaded-dark.png`) });
    }

    // The saved output can be loaded again and the active document is not lost
    // when leaving the tool or changing the viewport.
    await stage.evaluate((target, bytes) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(bytes)], 'roundtrip.pam'));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, [...changed]);
    const reopened = page.getByRole('tab', { name: 'roundtrip.pam', exact: true });
    await reopened.waitFor().catch(async error => {
      const status = await id('pam-status').innerText().catch(() => '');
      throw new Error(`Saved PAM failed to reopen by drop: ${status}`, { cause: error });
    });
    assert.equal(Number((await frame.innerText()).split('/')[1]), total + 1);
    await button("Ed1th's PvZ Toolkit").click();
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.querySelector('[data-testid="toolkit-sidebar"]')
      ?.getBoundingClientRect().width === 280);
    const toggle = id('toolkit-nav-toggle');
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    await toggle.click();
    await id('toolkit-sidebar').getByRole('button', { name: 'PAM Editor', exact: true }).click();
    await reopened.waitFor();
    await id('pam-gpu-ready').waitFor({ timeout: 45_000 });
    await toolbarChrome(page, { compact: true, dirty: false });
    assert.ok(!await properties.isVisible(), 'compact Properties starts closed');
    const compactStage = await stage.boundingBox();
    await propertiesToggle.click();
    await properties.waitFor();
    assert.equal(await propertiesToggle.getAttribute('aria-pressed'), 'true');
    assert.equal(Math.round((await properties.boundingBox()).width), 300);
    assert.deepEqual(await stage.boundingBox(), compactStage, 'compact Properties overlays the stage without resizing it');
    await id('pam-close-properties').click();
    await properties.waitFor({ state: 'hidden' });
    assert.ok(await zipButton.isVisible());
    assert.ok(await saveButton.isVisible());
    if (screenshots) {
      await tab.click();
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-dark-390.png`) });
    }

    // A compact fixture has known ranges and special layers, independent of
    // the corpus document. The same Selects must work inside the mobile drawer.
    await stage.evaluate(target => {
      const sprite = (name, frame, frame_rate = 30) => ({ name, frame, frame_rate });
      const model = {
        version: 6, frame_rate: 30, position: [0, 0], size: [100, 100], image: [],
        sprite: [
          sprite('aux', [{ label: 'child' }, { stop: true }, {}], 20),
          ...['custom_leaf', 'custom_root', 'butter', 'ink', 'ground_swatch'].map(name => sprite(name, [{}])),
        ],
        main_sprite: sprite('main', [{}, { label: 'second' }, { stop: true }, {}]),
      };
      const transfer = new DataTransfer();
      transfer.items.add(new File([JSON.stringify(model)], 'selectors.pam.json'));
      target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    });
    await page.getByRole('tab', { name: 'selectors.pam.json', exact: true }).waitFor();
    await frame.getByText('1/4', { exact: true }).waitFor();
    await handle.click();
    // Unlike the desktop dock the compact drawer is portaled into an NSH modal.
    const compactDrawer = id('tool-drawer-panel').and(page.locator(':visible'));
    await compactDrawer.waitFor();
    if (screenshots) {
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-drawer-390.png`) });
    }
    const combo = name => compactDrawer.getByRole('combobox', { name, exact: true });
    await combo('Sprite').click();
    await option('aux').waitFor();
    if (screenshots) {
      await page.screenshot({ path: join(screenshots, `pam-${engine.name()}-select-390.png`) });
    }
    await page.keyboard.press('Escape');
    await option('aux').waitFor({ state: 'hidden' });
    await compactDrawer.waitFor();
    async function choose(name, title) {
      const select = combo(name);
      await select.click();
      await option(title).click();
      await select.getByText(title, { exact: true }).waitFor();
    }
    await choose('标签', 'second');
    assert.equal(await frame.innerText(), '2/4');
    await choose('标签', '全部帧');
    assert.equal(await frame.innerText(), '1/4');
    await choose('Sprite', 'aux');
    await choose('标签', 'child');
    await choose('植物层', 'custom_leaf');
    await choose('植物层', 'custom_root');
    await choose('植物层', '无');
    await choose('僵尸状态', 'butter');
    await choose('僵尸状态', 'ink');
    await choose('僵尸状态', '无');
    const swatch = compactDrawer.getByRole('switch', { name: '地面色板', exact: true });
    assert.equal(await swatch.getAttribute('aria-checked'), 'true');
    await swatch.click();
    await swatch.and(page.locator('[aria-checked=false]')).waitFor();
    await compactDrawer.getByTestId('tool-drawer-close').click();
    await frame.getByText('1/3', { exact: true }).waitFor();
    await id('pam-playback-settings').click();
    assert.equal(await playbackFps.inputValue(), '20', 'sprite selection sets its playback FPS');
    await id('pam-playback-settings').click();
    await id('pam-playback-options').waitFor({ state: 'hidden' });
    await button('下一帧').click();
    await frame.getByText('2/3', { exact: true }).waitFor();
    await button('下一帧').click();
    await frame.getByText('1/3', { exact: true }).waitFor();
    const end = page.getByRole('textbox', { name: '结束帧', exact: true });
    await end.fill('0');
    await end.press('Enter');
    await handle.click();
    await combo('标签').getByText('自定', { exact: true }).waitFor();
    await choose('标签', '全部帧');
    await compactDrawer.getByTestId('tool-drawer-close').click();
    assert.equal(await end.inputValue(), '2', 'All frames resets a manually edited range');

    // A newly created animation is already dirty. Confirming its compact
    // dialog closes only that tab and keeps the opened document available.
    await id('pam-new').click();
    const scratch = page.getByRole('tab', { name: /^untitled-\d+\.pam$/i });
    await scratch.waitFor();
    await toolbarChrome(page, { compact: true, dirty: true });
    const scratchClose = page.getByRole('button', { name: /^关闭标签页 untitled-\d+\.pam$/i });
    const compactConfirmation = await checkCloseConfirmation(page, scratchClose, engine.name(), 'compact');
    await compactConfirmation.discard.click();
    await compactConfirmation.modal.waitFor({ state: 'hidden' });
    await scratch.waitFor({ state: 'hidden' });
    await reopened.waitFor();

    await page.setViewportSize({ width: 1440, height: 960 });
    const logs = (await copyConverterLogs(page)).split('\n')
      .filter(line => /\[PAM\] \[(INFO|ERROR)\] \[STATUS\]/.test(line));
    assert.deepEqual(logs.map(line => line.slice(line.indexOf('[PAM]'))), [
      '[PAM] [INFO] [STATUS] Open PAM: succeeded',
      '[PAM] [INFO] [STATUS] Save PAM: succeeded',
      '[PAM] [INFO] [STATUS] Export sprites: succeeded',
      '[PAM] [INFO] [STATUS] Save PAM: succeeded',
      '[PAM] [ERROR] [STATUS] Export sprites: failed',
      '[PAM] [ERROR] [STATUS] Save PAM: failed',
      '[PAM] [INFO] [STATUS] Open PAM: succeeded',
      '[PAM] [INFO] [STATUS] Open PAM: succeeded',
    ]);
    for (const privateData of [privateSaveError, privateSpritesError, 'SUNFLOWER', 'roundtrip.pam', 'custom_leaf']) {
      assert.ok(logs.every(line => !line.includes(privateData)), 'PAM logs exclude paths, asset data and raw errors');
    }
    assert.deepEqual(errors, []);
    await lightToolbar(browser);
    console.log(`${engine.name()}: PAM WGPU, playback, zoom, NSH animation Selects, byte-exact save, PNG ZIP, dirty-close dialogs, and compact navigation passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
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
