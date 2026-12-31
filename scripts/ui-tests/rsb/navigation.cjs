const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { fixture, navigationFixture, screenshots, widePtxFixture } = require('./fixtures.cjs');
const { readPng } = require('./images.cjs');
const { compactFileSearch, controls, dropArchive, setup } = require('./workspace.cjs');

async function fileNavigation(page, engine) {
  await setup(page);
  const { id, button, tab, pick, download } = controls(page);
  const physical = id('rsb-file-browser');
  const details = physical.getByTestId('rsb-file-inspector');
  const pathBar = id('rsb-file-path');
  const search = physical.getByPlaceholder('搜索当前位置');
  const packets = name => id('rsb-packet-row').and(page.getByRole('row', { name }));
  const directories = name => id('rsb-packet-directory-row').and(page.getByRole('row', { name }));
  const files = name => id('rsb-packet-file-row').and(page.getByRole('row', { name }));
  const tree = (testId, name) => id('rsb-file-tree').getByRole('treeitem', { name }).getByTestId(testId);
  const thumb = where => where.getByTestId('rsb-physical-ptx-thumbnail');
  const before = () => page.evaluate(() => window.rsbReads.calls);
  const checkGrid = async (row, narrow) => {
    const header = id('rsb-file-table-header');
    await row.waitFor();
    // The rail animates the table into the viewport while virtual rows already
    // have their final width. Wait for the compact shell to fill the viewport.
    await page.waitForFunction(narrow => {
      const shell = document.querySelector('[data-testid="lawnforge-content"]')?.getBoundingClientRect();
      if (narrow && (shell?.left !== 0 || shell.right !== innerWidth)) return false;
      const list = document.querySelector('[data-testid="rsb-file-table"]')?.getBoundingClientRect();
      return list && list.right <= innerWidth && list.x >= 0;
    }, narrow);
    const [heading, entry, badge] = await row.evaluate(node => {
      const table = node.closest('[data-testid="rsb-file-table"]');
      const header = table.querySelector('[data-testid="rsb-file-table-header"]');
      const badge = node.querySelector('[data-testid="rsb-file-badge"]');
      return [header, node, badge].map(el => el.getBoundingClientRect().toJSON());
    });
    assert.equal(heading.height, 38, 'file table header height');
    assert.equal(entry.height, 56, 'physical virtual row height');
    assert.equal(badge.width, 36, 'file-type badge');
    assert.equal(badge.height, 36, 'file-type badge');
    assert.ok(entry.left >= 0 && entry.right <= page.viewportSize().width,
      JSON.stringify({ heading, entry, viewport: page.viewportSize() }));
    assert.deepEqual([entry.left, entry.right], [heading.left, heading.right], 'row edges match the table header');
    for (const name of ['名称', '类型', '压缩率']) {
      await header.getByText(name, { exact: true }).waitFor();
    }
    for (const name of ['原始大小', '压缩后']) {
      assert.equal(await header.getByText(name, { exact: true }).count(), narrow ? 0 : 1);
    }
    assert.equal(await row.getByRole('button', { name: /导出|打开/ }).count(), 0,
      'row actions live above the list and in context menus');
  };
  assert.ok(fs.existsSync(widePtxFixture), 'Generate the wide PTX fixture with scripts/ui-tests/build-nsh-fixtures.sh');
  const waitPixel = async (where, colors, rootId = 'rsb-file-browser') => {
    await thumb(where).waitFor();
    await page.waitForFunction(({ rootId, colors }) => {
      const node = document.querySelector(`[data-testid="${rootId}"] [data-testid="rsb-physical-ptx-thumbnail"]`);
      const img = node instanceof HTMLImageElement ? node : node?.querySelector('img');
      if (!img?.complete || !img.naturalWidth) return false;
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 1;
      const context = canvas.getContext('2d');
      context.drawImage(img, 0, 0, 1, 1);
      return colors.every((value, i) => context.getImageData(0, 0, 1, 1).data[i] === value);
    }, { rootId, colors });
  };

  await pick(id('rsb-open'), fixture);
  await physical.waitFor();
  await id('rsb-file-tree').waitFor();
  await details.getByText('RSB 归档', { exact: true }).waitFor();
  await checkGrid(packets(/^Data_Common$/i), false);
  await compactFileSearch(page);
  await search.fill('Data');
  const opens = await before();
  const data = packets(/^Data_Common$/i);
  await data.click();
  await details.getByText('压缩方式', { exact: true }).waitFor();
  await id('rsb-enter-packet').waitFor();
  assert.equal(await id('rsb-packet-files').count(), 0, 'selecting a packet does not enter it');
  assert.equal(await before(), opens, 'reading attributes never unpacks the packet');
  await data.press('Enter');
  await tree('rsb-tree-packet', /^Data_Common$/i).waitFor();
  await directories(/^data$/i).click();
  await details.getByText('包内目录', { exact: true }).waitFor();
  assert.equal(await files(/^config\.txt$/i).count(), 0, 'first directory press only selects');
  // Do not issue three consecutive clicks where the next file will appear.
  await directories(/^data$/i).press('Enter');
  await pathBar.getByRole('button', { name: /^data$/i }).waitFor();
  const config = files(/^config\.txt$/i);
  await config.click();
  await details.getByText(/^data\/config\.txt$/i).waitFor();
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-panes-dark.png`) });
  }
  await id('lawnforge-settings-open').click();
  await id('lawnforge-appearance-light').click();
  await id('lawnforge-settings-close').click();
  await id('lawnforge-settings').waitFor({ state: 'hidden' });
  await page.waitForFunction(() => {
    const brand = document.querySelector('[data-testid="lawnforge-brand-bar"]');
    return brand && getComputedStyle(brand).backgroundColor.startsWith('rgba(255, 255, 255');
  });
  await details.getByText(/^data\/config\.txt$/i).waitFor();
  assert.equal(await config.getAttribute('aria-selected'), 'true');
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-panes-light.png`) });
  await search.fill('config');
  await config.click();
  await id('rsb-file-back').click();
  await details.getByText('包内目录', { exact: true }).waitFor();
  await id('rsb-file-back').click();
  await data.waitFor();
  assert.equal(await search.inputValue(), 'Data');
  assert.equal(await data.getAttribute('aria-selected'), 'true');
  await id('rsb-file-forward').click();
  await directories(/^data$/i).waitFor();
  await id('rsb-file-forward').click();
  await config.waitFor();
  assert.equal(await search.inputValue(), 'config');
  assert.equal(await config.getAttribute('aria-selected'), 'true');
  await id('rsb-file-up').click();
  await directories(/^data$/i).waitFor();
  await id('rsb-file-back').click();
  await config.waitFor();
  assert.equal(await id('rsb-file-forward').isEnabled(), true);

  await tree('rsb-tree-packet', /^Textures_768$/i).click();
  await tree('rsb-tree-directory', /^atlases$/i).click();
  assert.equal(await id('rsb-file-forward').isDisabled(), true, 'a new route discards forward history');
  const atlas = files(/^test\.ptx$/i);
  await atlas.click();
  await waitPixel(details, [20, 40, 60, 255]);
  const order = details.getByTestId('rsb-file-channel-order');
  await order.getByRole('button', { name: 'Apple', exact: true }).click();
  await waitPixel(details, [60, 40, 20, 255]);
  assert.equal(await id('rsb-unsaved').count(), 0, 'channel order is a viewing preference');
  const decodePng = download => readPng(page, download);
  const exportPng = name => download(details.getByRole('button', { name: '导出 PNG', exact: true }), name);
  assert.deepEqual(await decodePng(await exportPng('test.png')), { size: [4, 4], pixel: [60, 40, 20, 255] });
  await atlas.press('Enter');
  await id('rsb-image-preview').waitFor();
  await id('rsb-preview-format').getByText(/Apple 通道顺序/).waitFor();
  await button('关闭预览').click();

  await pick(id('rsb-new-tab'), {
    name: 'another-archive.rsb', mimeType: 'application/octet-stream', buffer: fs.readFileSync(fixture),
  });
  await tab('another-archive.rsb').waitFor();
  assert.equal(await physical.getByRole('button', { name: '自动', exact: true }).getAttribute('aria-pressed'), 'true');
  await tab(path.basename(fixture)).click();
  await waitPixel(details, [60, 40, 20, 255]);

  await page.setViewportSize({ width: 390, height: 844 });
  await id('rsb-file-tree').waitFor({ state: 'hidden' });
  await details.waitFor({ state: 'hidden' });
  await checkGrid(atlas, true);
  await id('rsb-show-file-properties').click();
  const modal = id('rsb-file-properties');
  await modal.waitFor();
  await waitPixel(modal, [60, 40, 20, 255], 'rsb-file-properties');
  if (screenshots) await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-physical-compact-properties.png`) });
  await thumb(modal).click();
  await modal.waitFor({ state: 'hidden' });
  await id('rsb-image-preview').waitFor();
  await id('rsb-preview-close').click();
  await id('rsb-preview-dialog').waitFor({ state: 'hidden' });

  // A texture wider than the inspector's thumbnail cap proves that PNG export
  // actually decodes the source at full size instead of saving its thumbnail.
  await page.setViewportSize({ width: 1440, height: 960 });
  await id('rsb-file-tree').waitFor();
  await pick(id('rsb-new-tab'), widePtxFixture);
  await tree('rsb-tree-packet', /^Preview_Wide$/i).click();
  await files(/^wide\.ptx$/i).click();
  await waitPixel(details, [20, 40, 60, 255]);
  const thumbnailWidth = await thumb(details).evaluate(node => (node instanceof HTMLImageElement ? node : node.querySelector('img')).naturalWidth);
  assert.equal(thumbnailWidth, 512);
  await thumb(details).getByText('预览 512 × 2', { exact: true }).waitFor();
  assert.equal(await details.getByRole('button', { name: '放大预览', exact: true }).count(), 1);
  assert.equal(await details.getByText('1024 × 4', { exact: true }).count(), 1);
  assert.deepEqual(await decodePng(await exportPng('wide.png')), { size: [1024, 4], pixel: [20, 40, 60, 255] });
  console.log(engine, 'physical RSB tree, lazy selection, history, keyboard, channel pixels, original PNG size and compact properties: OK');
}

async function menusAndScroll(page, engine) {
  assert.ok(fs.existsSync(navigationFixture), 'Generate the long lists with scripts/ui-tests/build-nsh-fixtures.sh');
  await page.addInitScript(() => {
    Object.defineProperty(navigator.clipboard, 'write', {
      async value([item]) {
        if (window.rsbFailCopy) throw new Error('Test clipboard unavailable');
        const active = navigator.userActivation?.isActive ?? true;
        const blob = await item.getType('image/png');
        const png = new DataView(await blob.arrayBuffer());
        window.rsbCopiedImage = { active, type: blob.type, size: [png.getUint32(16), png.getUint32(20)] };
      },
    });
  });
  await setup(page);
  const { id, button, tab, pick, download } = controls(page);
  const menu = name => page.getByRole('menuitem', { name, exact: true });
  const allItems = () => page.getByRole('menuitem').evaluateAll(items => items.map(item => item.getAttribute('aria-label')));
  const row = (kind, name) => id(`rsb-${kind}-row`).and(page.getByRole('row', { name }));
  const openMenu = async (target, expected) => {
    await target.click({ button: 'right', position: { x: 18, y: 15 } });
    await menu(expected).waitFor();
  };
  // The first intersecting row's position captures the fractional-cell
  // offset as well as the row identity, independent of NSH's DOM internals.
  const firstVisible = list => {
    const box = list?.getBoundingClientRect();
    if (!box?.height) return null;
    for (const row of list.querySelectorAll('[role="row"]')) {
      const bounds = row.getBoundingClientRect();
      if (bounds.bottom > box.top + 0.5 && bounds.top <= box.top + 0.5) {
        return { name: row.getAttribute('aria-label'), offset: bounds.top - box.top };
      }
    }
    return null;
  };
  const scroll = async (list, delta, row) => {
    const box = await list.boundingBox();
    assert.ok(box?.height > 100, 'virtual list has a scrollable viewport');
    await page.mouse.move(box.x + 25, box.y + box.height / 2);
    await page.mouse.wheel(0, delta);
    await row.waitFor();
    const position = await list.evaluate(firstVisible);
    assert.ok(position && position.offset < -1, `expected a partly visible row: ${JSON.stringify(position)}`);
    return position;
  };
  const checkPosition = async (list, expected) => {
    await list.waitFor();
    // Recycled rows and scroll events are committed on animation frames.
    for (let frame = 0; frame < 60; frame++) {
      const position = await list.evaluate(firstVisible);
      if (position?.name === expected.name && Math.abs(position.offset - expected.offset) <= 1) return;
      await page.evaluate(() => new Promise(requestAnimationFrame));
    }
    assert.deepEqual(await list.evaluate(firstVisible), expected);
  };

  const beforeOpen = await page.evaluate(() => ({ ...window.rsbReads }));
  await pick(id('rsb-open'), navigationFixture);
  await tab(path.basename(navigationFixture)).waitFor();
  const opened = await page.evaluate(() => ({ ...window.rsbReads }));
  const header = fs.readFileSync(navigationFixture);
  const packetCount = header.readUInt32LE(40);
  assert.ok(packetCount > 96, 'exercise a long packet list');
  assert.equal(opened.bytes - beforeOpen.bytes, 112 + header.readUInt32LE(12) + packetCount * 80,
    'opening a file reads the prefix, metadata and fixed packet headers only');
  assert.ok(opened.calls - beforeOpen.calls <= 2 + Math.ceil(packetCount / 128),
    'packet headers must be batched across Blob slices');
  const search = page.getByPlaceholder('搜索当前位置');
  await search.fill('Nav_Packet');
  await button('名称').click();
  const packets = id('rsb-packets');
  const packet = row('packet', 'Nav_Packet_038');
  const archivePosition = await scroll(packets, 56 * 50 + 13, packet);
  await packet.focus();
  await page.keyboard.press('Shift+F10');
  await menu('打开').waitFor();
  assert.equal(await packet.getAttribute('aria-selected'), 'true');
  assert.deepEqual(await allItems(), ['打开', '替换 RSG', '重命名', '删除', '属性', '提取']);
  assert.ok(await menu('删除').isEnabled(), 'a visible RSG can be deleted');
  await page.keyboard.press('Escape');
  await menu('打开').waitFor({ state: 'hidden' });
  await openMenu(packet, '打开');
  await menu('打开').click();
  const folder = row('packet-directory', /^scroll$/i);
  await openMenu(folder, '新建文件夹');
  assert.ok(await menu('删除').isEnabled(), 'a folder containing packed files can be deleted');
  await menu('打开').click();

  const files = id('rsb-packet-files');
  await search.fill('item');
  const kind = id('rsb-file-kind').getByRole('combobox');
  await kind.click();
  await page.getByRole('option', { name: '文件', exact: true }).click();
  await button('名称').click();
  const file = row('packet-file', /^item051\.txt$/i);
  const insidePosition = await scroll(files, 50 * 50 + 17, file);
  await openMenu(file, '属性');
  assert.equal(await file.getAttribute('aria-selected'), 'true');
  assert.deepEqual(await allItems(), ['文本预览', 'Hex 预览', '替换文件', '重命名', '删除', '属性', '提取']);
  await page.keyboard.press('Escape');
  await menu('属性').waitFor({ state: 'hidden' });

  await dropArchive(page, widePtxFixture);
  await tab(path.basename(widePtxFixture)).waitFor();
  await tab(path.basename(navigationFixture)).click();
  await checkPosition(files, insidePosition);
  assert.equal(await file.getAttribute('aria-selected'), 'true');
  await id('rsb-show-resources').click();
  await id('rsb-show-files').click();
  await checkPosition(files, insidePosition);
  await id('rsb-file-back').click();
  await folder.waitFor();
  await id('rsb-file-forward').click();
  await checkPosition(files, insidePosition);
  assert.equal(await search.inputValue(), 'item');
  assert.equal(await kind.innerText(), '文件');
  assert.equal(await file.getAttribute('aria-selected'), 'true');
  await id('rsb-file-up').click();
  await folder.waitFor();
  await id('rsb-file-up').click();
  await checkPosition(packets, archivePosition);
  assert.equal(await packet.getAttribute('aria-selected'), 'true');
  assert.equal(await search.inputValue(), 'Nav_Packet');

  // Right-clicking a child folder targets it, without first navigating into it.
  await openMenu(packet, '打开');
  await menu('打开').click();
  await openMenu(folder, '添加文件或纹理到此处');
  const importFile = { name: '00-menu.PTX', mimeType: 'application/octet-stream', buffer: Buffer.from('raw Part 0 data') };
  await pick(menu('添加文件或纹理到此处'), importFile);
  await id('rsb-packet-import-dialog').getByRole('button', { name: '添加', exact: true }).click();
  const rawPtx = row('packet-file', /^00-menu\.ptx$/i);
  await openMenu(rawPtx, '替换文件');
  assert.deepEqual(await allItems(), ['文本预览', 'Hex 预览', '替换文件', '重命名', '删除', '属性', '提取'],
    'a raw Part 0 file named .PTX cannot be previewed or exported as PNG');
  assert.ok(await menu('删除').isEnabled());
  await page.keyboard.press('Escape');
  await menu('替换文件').waitFor({ state: 'hidden' });
  await id('rsb-file-path').getByRole('button', { name: /^scroll$/i }).waitFor();
  await id('rsb-file-up').click();
  await openMenu(folder, '打开');
  await page.keyboard.press('Escape');
  await menu('打开').waitFor({ state: 'hidden' });
  await openMenu(id('rsb-packet-blank'), '新建文件夹');
  assert.deepEqual(await allItems(), ['新建文件夹', '添加文件或纹理到此处']);
  assert.notEqual(await folder.getAttribute('aria-selected'), 'true');
  await page.keyboard.press('Escape');
  await menu('新建文件夹').waitFor({ state: 'hidden' });

  await openMenu(id('rsb-packet-blank'), '新建文件夹');
  await menu('新建文件夹').click();
  const folderDialog = id('rsb-packet-file-dialog');
  await folderDialog.getByRole('textbox', { name: '文件夹名称' }).fill('menu-only-folder');
  await folderDialog.getByRole('button', { name: '创建', exact: true }).click();
  const virtualFolder = row('packet-directory', /^menu-only-folder$/i);
  await openMenu(virtualFolder, '删除');
  assert.ok(await menu('删除').isEnabled(), 'a virtual folder needs no packed files to be deleted');
  await menu('删除').click();
  await folderDialog.getByRole('button', { name: '确认删除', exact: true }).click();
  await virtualFolder.waitFor({ state: 'hidden' });

  await folder.dblclick();
  await id('rsb-file-path').getByRole('button', { name: /^scroll$/i }).waitFor();

  await tab(path.basename(widePtxFixture)).click();
  await row('packet', 'Preview_Wide').dblclick();
  const ptx = row('packet-file', /^wide\.ptx$/i);
  await openMenu(ptx, '预览');
  assert.equal(await ptx.getAttribute('aria-selected'), 'true');
  assert.ok(await menu('导出为 PNG').isEnabled(), 'a Part 1 PTX still has both texture operations');
  await menu('预览').click();
  const image = id('rsb-image-preview');
  await image.waitFor();
  await id('rsb-preview-loading').waitFor({ state: 'hidden' });
  await openMenu(id('rsb-preview-canvas'), '复制图像');
  await menu('复制图像').click();
  await page.waitForFunction(() => window.rsbCopiedImage);
  assert.deepEqual(await page.evaluate(() => window.rsbCopiedImage), {
    active: true, type: 'image/png', size: [1024, 4],
  });
  const result = id('rsb-preview-result');
  await result.getByText('已复制预览图像').waitFor();
  await openMenu(id('rsb-preview-canvas'), '导出 PNG');
  assert.deepEqual(await readPng(page, await download(menu('导出 PNG'), 'wide.png')), {
    size: [1024, 4], pixel: [20, 40, 60, 255],
  });
  await result.getByText('已导出', { exact: true }).waitFor();
  await result.waitFor({ state: 'hidden' });
  await page.evaluate(() => { window.rsbFailCopy = true; });
  assert.equal(await id('rsb-preview-copy').count(), 0);
  await openMenu(id('rsb-preview-canvas'), '复制图像');
  await menu('复制图像').click();
  await result.getByText(/复制图像失败/).waitFor();
  await button('关闭预览').click();
  await id('rsb-physical-ptx-thumbnail').click();
  await id('rsb-preview-export').waitFor();
  await id('rsb-preview-loading').waitFor({ state: 'hidden' });
  assert.equal(await result.count(), 0, 'reopening a preview clears feedback for the previous action');
  await button('关闭预览').click();
  await openMenu(id('rsb-physical-ptx-thumbnail'), '复制图像');
  if (screenshots) {
    fs.mkdirSync(screenshots, { recursive: true });
    await page.screenshot({ path: path.join(screenshots, `rsb-${engine}-texture-menu.png`) });
  }
  await page.keyboard.press('Escape');
  await menu('复制图像').waitFor({ state: 'hidden' });
  if (engine === 'chromium') {
    await page.setViewportSize({ width: 390, height: 844 });
    // The shell applies its responsive transition on the next frame.
    // Do not take touch coordinates from the still-mounted wide table.
    await page.waitForFunction(() => {
      const row = document.querySelector('[data-testid="rsb-packet-file-row"]');
      const bounds = row?.getBoundingClientRect();
      return bounds && bounds.x < 100 && bounds.width > 100 && bounds.width <= 390;
    });
    await ptx.waitFor();
    const touch = await page.context().newCDPSession(page);
    try {
      await touch.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
      const bounds = await ptx.boundingBox();
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchStart', touchPoints: [{ x: bounds.x + 24, y: bounds.y + bounds.height / 2 }],
      });
      await menu('预览').waitFor();
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      const items = await allItems();
      assert.ok(items.includes('导出为 PNG') && !items.includes('新建文件夹'), `the row owns the long press: ${items}`);
      assert.equal(await image.count(), 0, 'lifting the finger must not activate the row');
    } finally {
      await touch.detach();
    }
  }
  console.log(engine, 'RSB context targeting, keyboard menu, texture clipboard/export and exact tab/history positions: OK');
}

module.exports = { fileNavigation, menusAndScroll };
