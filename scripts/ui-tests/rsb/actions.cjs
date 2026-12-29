const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { fixture, screenshots } = require('./fixtures.cjs');
const { controls, resizeDialog, setup } = require('./workspace.cjs');

async function archiveActions(page, engine) {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await setup(page);
  const { id, pick, tab } = controls(page);
  const nav = id('lawnforge-nav-toggle');
  if (await nav.getAttribute('aria-expanded') === 'true') await nav.click();
  const near = (actual, expected, label, tolerance = 2) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}px, got ${actual}px`);
  };
  const box = async locator => {
    const result = await locator.boundingBox();
    assert.ok(result, `${locator} has a visible box`);
    return result;
  };
  const height = (bounds, size, label) => near(bounds.height, size, label, 0.5);
  const bottom = bounds => bounds.y + bounds.height;
  const right = bounds => bounds.x + bounds.width;
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: width === 390 ? 844 : 960 });
    await id('rsb-empty').waitFor();
    const launchBounds = await page.waitForFunction(expected => {
      const mark = document.querySelector('[data-testid="rsb-empty-mark"]');
      const box = name => document.querySelector('[data-testid="rsb-workspace"] [data-testid="' + name + '"]')?.getBoundingClientRect().toJSON();
      const card = box('rsb-workspace-card');
      const art = box('workspace-visual');
      if (!mark?.isConnected || mark.getBoundingClientRect().height !== expected || !art || !card
        || card.right > innerWidth || art.width > card.width || art.height < expected) return false;
      // Wait for the shell to resize as well as the illustration. The shared
      // 8px launch inset sits inside the desktop shell's 12px margin.
      const inset = 8 + (expected === 108 ? 0 : 12);
      if (Math.abs(card.width - (innerWidth - 2 * inset)) > 1) return false;
      return [card, box('rsb-empty-mark'), box('rsb-empty-title'), box('rsb-empty-caption'),
        box('rsb-open'), box('rsb-empty-formats'), art, box('workspace-launch')];
    }, width === 390 ? 108 : 192);
    const [card, mark, title, caption, open, formats, visual, panel] = await launchBounds.jsonValue();
    await launchBounds.dispose();
    near(mark.width, Math.min(320, visual.width), 'RSB illustration width', 0.5);
    height(mark, width === 390 ? 108 : 192, 'RSB illustration height');
    height(title, width === 390 ? 28 : 36, 'empty title line height');
    if (width === 390) {
      assert.ok(bottom(open) < visual.y, 'file action above the stacked guide');
      near(title.x, open.x, 'stacked launch controls share the leading inset');
    } else assert.ok(right(title) < visual.x, 'title precedes desktop artwork');
    near(caption.y - bottom(title), 11, 'empty caption spacing');
    near(open.y - bottom(formats), 21, 'empty button spacing');
    near(formats.y - bottom(caption), 13, 'empty format chips spacing');
    height(formats, 29, 'shared format chip height');
    height(open, 52, 'empty Open button height');
    near(open.x, title.x, 'Open aligns with the heading');
    assert.ok(open.width >= 290 && right(open) <= right(panel), 'open action fills the launch column');
    await id('rsb-open').getByText('打开', { exact: true }).waitFor();
    near(mark.x + mark.width / 2, visual.x + visual.width / 2, 'artwork horizontal center');
    near(panel.y + panel.height / 2, card.y + card.height / 2, 'empty hero vertical center');
    assert.equal(await id('rsb-open').getAttribute('aria-label'), '打开');
    for (const action of ['rsb-new-tab', 'rsb-quick-save', 'rsb-quick-save-as', 'rsb-new-item']) {
      assert.equal(await id(action).count(), 0, action + ' needs an archive');
    }
    if (screenshots) {
      fs.mkdirSync(screenshots, { recursive: true });
      await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-empty-${width}.png`) });
    }
  }

  await page.setViewportSize({ width: 1440, height: 960 });
  await page.waitForFunction(() => document.querySelector('[data-testid="rsb-open"]')?.getBoundingClientRect().width > 60);
  await pick(id('rsb-open'), fixture);
  const filename = path.basename(fixture);
  await tab(filename).waitFor();
  await id('rsb-file-browser').waitFor();
  const strip = id('rsb-workspace').getByTestId('document-tab-strip');
  for (const action of ['rsb-new-tab', 'rsb-quick-save-as', 'rsb-quick-save']) {
    assert.equal(await id(action).count(), 1);
    await strip.getByTestId(action).waitFor();
  }
  assert.ok(await id('rsb-quick-save').isDisabled() && await id('rsb-quick-save-as').isEnabled());
  const [open, saveAs, save] = await Promise.all(['rsb-new-tab', 'rsb-quick-save-as', 'rsb-quick-save']
    .map(name => box(id(name))));
  assert.ok(right(open) <= saveAs.x && right(saveAs) <= save.x, 'tab controls have their own space');
  near(saveAs.y, save.y, 'save actions align');
  await id('rsb-new-item').click({ trial: true });
  assert.equal(await id('rsb-packet-add-files').count(), 0, 'the root only creates RSGs');
  if (screenshots) {
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-loaded-1440.png`) });
  }
  console.log(`${engine}: RSB empty hero, open picker, document actions passed`);
}

async function sortResources(page, engine) {
  await setup(page);
  const { id, button, search, ready, pick } = controls(page);
  const sample = path.join(__dirname, '../fixtures/rsb-sort.rsb');
  await pick(id('rsb-open'), sample);
  await id('rsb-show-files').and(page.locator('[aria-pressed=true]')).waitFor();
  await id('rsb-show-resources').click();
  await ready();
  assert.equal(await id('rsb-show-resources').getAttribute('aria-pressed'), 'true');
  assert.equal(await id('rsb-show-files').getAttribute('aria-pressed'), 'false');
  await search.fill('resources');
  const rows = id('rsb-resource-list').getByTestId('rsb-resource-row');
  await page.waitForFunction(() => {
    const rows = [...document.querySelectorAll('[data-testid="rsb-resource-row"]')];
    return rows.length === 2 && rows.every(row =>
      /^\d+(\.\d+)?\s+(B|KB|MB|GB|TB)$/.test(row.querySelector('[data-testid="rsb-resource-size"]')?.textContent.trim() || ''));
  });
  const read = () => rows.evaluateAll(nodes => nodes.map(node => {
    const [amount, unit] = node.querySelector('[data-testid="rsb-resource-size"]').textContent.trim().split(/\s+/);
    return {
      id: node.getAttribute('aria-label'),
      bytes: Number(amount) * 1024 ** ['B', 'KB', 'MB', 'GB', 'TB'].indexOf(unit),
    };
  }));
  const size = button('文件大小');
  await size.click();
  await size.getByText(/↑/).waitFor();
  const ascending = await read();
  assert.ok(ascending[0].bytes < ascending[1].bytes, 'fixture must show distinct sizes in ascending order');
  await size.click();
  await size.getByText(/↓/).waitFor();
  assert.deepEqual(await read(), [...ascending].reverse(), 'descending size order');

  const name = button('名称');
  await name.click();
  await name.getByText(/↑/).waitFor();
  const names = await read();
  await name.click();
  await name.getByText(/↓/).waitFor();
  assert.deepEqual(await read(), [...names].reverse(), 'descending name order');
  console.log(engine, 'resource name and size sorting: OK');
}

async function resourceEditorLayout(page, engine) {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await setup(page);
  const { id, button, dialog, ready, pick, select } = controls(page);
  const part = name => id(`rsb-resource-editor-${name}`);
  const close = part('close');
  const body = part('body');
  const box = async locator => {
    const result = await locator.boundingBox();
    assert.ok(result, `${locator} has a layout box`);
    return result;
  };
  const near = (actual, expected, label, tolerance = 1) => {
    assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, observed ${actual}`);
  };
  const bottom = bounds => bounds.y + bounds.height;
  const right = bounds => bounds.x + bounds.width;
  const resourceId = dialog.getByRole('textbox', { name: '资源 ID', exact: true });
  const opened = async () => {
    await dialog.waitFor();
    await page.waitForFunction(() => document.activeElement?.dataset.testid === 'rsb-resource-editor-close');
  };
  const closed = () => dialog.waitFor({ state: 'hidden' });
  await pick(id('rsb-open'), fixture);
  await id('rsb-show-resources').click();
  await ready();
  await select('LEAF');

  await button('编辑定义').click();
  await opened();
  await page.keyboard.press('Shift+Tab');
  // A browser can hand reverse Tab to its own chrome when focus is on the
  // first modal action (legacy does this too); it must never activate the page below.
  assert.ok(await dialog.evaluate(el => document.activeElement === document.body || el.contains(document.activeElement)));
  await close.focus();
  await opened();
  await page.keyboard.press('Tab');
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === '资源 ID');
  await page.keyboard.press('Shift+Tab');
  await opened();
  await resourceId.fill('UNCOMMITTED');
  await close.click();
  await closed();
  await button('编辑定义').click();
  await opened();
  assert.equal(await resourceId.inputValue(), 'LEAF');
  await page.mouse.click(2, 2);
  assert.equal(await dialog.isVisible(), true, 'clicking the visual scrim does not discard the draft');
  assert.equal(await part('context').textContent(), 'LEAF');
  const disclosure = part('source');
  assert.equal(await disclosure.getAttribute('aria-expanded'), 'false');
  await disclosure.click();
  await part('source-path').waitFor();
  assert.equal(await disclosure.getAttribute('aria-expanded'), 'true');
  await disclosure.click();
  await part('source-path').waitFor({ state: 'hidden' });
  await resourceId.fill('LEAF_DRAFT');
  await resourceId.evaluate(input => input.setSelectionRange(1, 4));

  // Text fields stack on phones. X/Y and width/height remain paired.
  for (const [width, height] of [[1440, 960], [541, 960], [540, 960], [390, 844]]) {
    const panelWidth = await resizeDialog(page, 'rsb-resource-editor', width, height, 700);
    assert.deepEqual(await resourceId.evaluate(input => [
      input === document.activeElement, input.value, input.selectionStart, input.selectionEnd,
    ]), [true, 'LEAF_DRAFT', 1, 4], 'responsive changes preserve the draft and selection');
    const layout = await dialog.evaluate(panel => {
      const box = el => el.getBoundingClientRect().toJSON();
      const part = name => box(panel.querySelector(`[data-testid="rsb-resource-editor-${name}"]`));
      return {
        panel: box(panel), header: part('header'), dismiss: part('close'), content: part('body'),
        footer: part('footer'), cancel: part('cancel'), apply: part('apply'),
        source: part('source'), scrollHeight: panel.querySelector('[data-testid="rsb-resource-editor-body"]').scrollHeight,
        fields: Array.from(panel.querySelectorAll('[data-testid="rsb-resource-editor-field"]'), box),
        radius: getComputedStyle(panel).borderTopLeftRadius,
      };
    });
    const { panel, header, dismiss, content, footer, cancel, apply, source, scrollHeight, fields, radius } = layout;
    assert.equal(fields.length, 13, 'child resource shows the eight definitions, atlas checkbox and four coordinates');
    const [first, second] = fields;
    near(panel.width, panelWidth, 'editor width');
    near(panel.x, (width - panelWidth) / 2, 'centered editor');
    assert.ok(panel.height <= height - 31, 'dialog stays inside the viewport');
    near(panel.height, Math.min(height - 32, scrollHeight + header.height + footer.height + 2),
      'only the form body scrolls when its content exceeds the viewport', 2);
    near(panel.y + panel.height / 2, height / 2, 'editor vertical center');
    near(header.height, 62, 'pinned header');
    near(footer.height, 60, 'pinned footer');
    near(dismiss.width, 40, 'close width');
    near(dismiss.height, 40, 'close height');
    near(cancel.height, 40, 'footer action height');
    near(apply.x - right(cancel), 8, 'footer action gap');
    near(content.y, bottom(header), 'scroll viewport starts at header');
    near(bottom(content), footer.y, 'scroll viewport ends at footer');
    near(first.x, panel.x + 19, 'form horizontal inset');
    near(first.height, 61, '16px label, 5px gap, 40px field');
    near(source.height, 36, 'manifest disclosure target');
    near(width <= 540 ? second.x : second.y, width <= 540 ? first.x : first.y, 'field alignment');
    near(width <= 540 ? second.y - bottom(first) : second.x - right(first), 12, 'field grid gap');
    const [parent, atlas, x, y, w, h] = fields.slice(7);
    assert.ok(atlas.height >= 36 && x.y > bottom(atlas) && x.y > bottom(parent),
      'crop fields start below the atlas controls');
    near(x.y, y.y, 'paired crop origin');
    near(w.y, h.y, 'paired dimensions');
    near(bottom(x) + 12, w.y, 'crop row gap');
    near(right(x) + 12, y.x, 'crop column gap');
    near(x.x, w.x, 'left column');
    near(y.x, h.x, 'right column');
    assert.ok(right(h) < right(panel), 'crop width fits the viewport');
    if (width <= 540) {
      assert.ok(scrollHeight > content.height + 100, 'narrow editor scrolls inside pinned actions');
    }
    assert.equal(radius, '28px');
  }

  const [headerBefore, footerBefore, firstBefore] = await Promise.all([box(part('header')), box(part('footer')), box(part('field').first())]);
  await body.hover();
  await page.mouse.wheel(0, 1250);
  // WebKit can deliver this wheel gesture over several animation frames.
  await page.waitForFunction(previous => {
    const viewport = document.querySelector('[data-testid="rsb-resource-editor-body"]');
    return viewport && viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop <= 1
      && viewport.querySelector('[data-testid="rsb-resource-editor-field"]').getBoundingClientRect().y < previous - 100;
  }, firstBefore.y);
  near((await box(part('header'))).y, headerBefore.y, 'header remains pinned during a real wheel scroll');
  near((await box(part('footer'))).y, footerBefore.y, 'footer remains pinned during a real wheel scroll');
  const last = await box(part('field').last());
  assert.ok(last.y >= bottom(headerBefore) && bottom(last) <= footerBefore.y, 'last crop field is visible inside the modal viewport');
  await page.keyboard.press('Escape');
  await closed();
  assert.equal(await id('rsb-unsaved').count(), 0);

  await page.setViewportSize({ width: 1440, height: 960 });
  await select('LEAF');
  for (const [action, caption, commit] of [
    ['替换内容', '替换资源内容', '应用修改'],
    ['新增定义', '新增资源定义', '应用修改'],
    ['删除定义', '删除资源定义', '确认删除定义'],
  ]) {
    await button(action).click();
    await opened();
    await dialog.getByText(caption, { exact: true }).waitFor();
    await dialog.getByRole('button', { name: commit, exact: true }).waitFor();
    const [panel, header, footer, scroll] = await Promise.all([
      box(dialog), box(part('header')), box(part('footer')), box(body),
    ]);
    assert.ok(panel.y >= 16 && bottom(panel) <= 944);
    near(scroll.y, bottom(header), 'variant body starts below header');
    near(bottom(scroll), footer.y, 'variant actions stay below body');
    near(scroll.height, await body.evaluate(el => el.scrollHeight), 'short drafts fit without extra scrolling', 2);
    assert.equal(await part('crop').count(), 0, 'no crop fields without a parent atlas');
    if (action === '新增定义') {
      const parent = dialog.getByRole('textbox', { name: '父图集 ID（可留空）', exact: true });
      await parent.fill('ATLAS');
      const crop = part('crop');
      await crop.waitFor();
      assert.equal(await crop.locator('input').count(), 4);
      await parent.fill('');
      await crop.waitFor({ state: 'detached' });
    }
    if (action === '删除定义') await dialog.getByText('确定删除 LEAF 的资源定义吗？', { exact: true }).waitFor();
    else await id('rsb-pick-replacement').waitFor();
    await part('cancel').click();
    await closed();
  }
  assert.equal(await id('rsb-unsaved').count(), 0, 'modal dismissal never applies a mutation');
  console.log(engine, 'resource editor layout, 540px breakpoint, pinned scroll, close/focus and variants: OK');
}

module.exports = { archiveActions, resourceEditorLayout, sortResources };
