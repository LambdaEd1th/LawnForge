const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { controls, dropArchive, setup } = require('./workspace.cjs');
const { storedZipEntries, watchCatalogWorkers } = require('./zip.cjs');

async function large(page, engine, original, second, byteLengths) {
  const catalogWorkers = watchCatalogWorkers(page);
  await setup(page);
  const { id, tab, search, ready, row, rename, save, download } = controls(page);
  await dropArchive(page, original);
  await tab('first.rsb').waitFor();
  await id('rsb-show-resources').click();
  await ready();
  assert.ok(catalogWorkers() >= 1, 'The first catalog must run in a Worker');
  await id('rsb-resource-folder').filter({ hasText: /^data/ }).first().dblclick();
  await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
  await row('CONFIG').waitFor();

  const workersBeforeDrop = catalogWorkers();
  // An invalid second drop must leave the first catalog interactive and must
  // not leave an opening state that prevents trying another file.
  await dropArchive(page, path.join(path.dirname(original), 'invalid.rsb'), true);
  await id('rsb-status').getByText(/打开 RSB 失败/).waitFor();
  assert.equal(await id('rsb-tab').count(), 1);
  assert.equal(catalogWorkers(), workersBeforeDrop, 'a rejected header does not start a catalog');
  await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
  await search.fill('rsb-regression-no-match');
  await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
  await search.fill('');
  await row('CONFIG').waitFor();

  await dropArchive(page, second, true);
  await tab('second.rsb').waitFor();
  await ready();
  assert.ok(catalogWorkers() > workersBeforeDrop, 'The second catalog must use a new Worker');
  assert.equal(await id('rsb-tab').count(), 2);
  assert.equal(await id('rsb-resource-path').getByText('data', { exact: true }).count(), 0);
  for (const current of ['first.rsb', 'second.rsb']) {
    await tab(current).click();
    await ready();
    if (current === 'first.rsb') await id('rsb-resource-path').getByText('data', { exact: true }).waitFor();
    await search.fill('rsb-regression-no-match');
    await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
    await search.fill('');
  }

  const reads = await page.evaluate(() => window.rsbReads.calls);
  const originalSave = await save('second.rsb', true);
  await originalSave.cancel().catch(() => {}); // Do not write a GB-sized test artifact.
  assert.equal(await page.evaluate(() => window.rsbReads.calls), reads, 'Save As did not read the original File');
  const workersBeforeEdit = catalogWorkers();
  await rename('ATLAS', 'LARGE_ARCHIVE_ATLAS');
  const editedSave = await save('second.rsb');
  await editedSave.cancel().catch(() => {});
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  await ready();
  assert.ok(catalogWorkers() > workersBeforeEdit, 'Edited catalogs must also run in Workers');
  await row('LARGE_ARCHIVE_ATLAS').waitFor();
  const operations = await page.evaluate(() => window.rsbWorkerOperations);
  assert.ok(operations.definition_apply >= 1 && operations.repack >= 1 && operations.save_plan === 1, JSON.stringify(operations));

  await id('rsb-show-files').click();
  await id('rsb-new-item').click();
  await id('rsb-packet-edit-dialog').getByRole('button', { name: '创建', exact: true }).click();
  await id('rsb-packet-row').filter({ hasText: /NewRsg/ }).waitFor();
  const structural = await save('second.rsb');
  await structural.cancel().catch(() => {});
  await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
  await id('rsb-packet-row').filter({ hasText: /NewRsg/ }).waitFor();
  assert.equal(await page.evaluate(() => window.rsbWorkerOperations.save_plan), 2);

  // Skip the oversized raw RSG before reading it. Its smaller sibling should
  // still be extractable, with a report explaining the missing packet.
  const textures = page.getByRole('row', { name: 'Textures_768', exact: true }).getByTestId('rsb-file-check');
  await page.getByRole('row', { name: 'Data_Common', exact: true }).click();
  await textures.click();
  const partial = await download(id('rsb-extract-selected'), 'second-packets.zip');
  const extracted = storedZipEntries(fs.readFileSync(await partial.path()));
  assert.deepEqual([...extracted.keys()], ['Textures_768.rsg', '_export-errors.txt']);
  assert.match(extracted.get('_export-errors.txt').toString(), /Data_Common\.rsg.*512 MiB/);
  await textures.click();
  const direct = await download(id('rsb-extract-selected'), 'Data_Common.rsg');
  await direct.cancel().catch(() => {}); // Single selection streams the original slice without a ZIP.

  const stats = await page.evaluate(() => window.rsbReads);
  assert.equal(stats.rejected, 0);
  assert.ok(stats.max < 1024 * 1024, JSON.stringify(stats));
  assert.ok(stats.bytes < 4 * 1024 * 1024, JSON.stringify(stats));
  assert.equal(stats.downloads[0], byteLengths[1]);
  assert.ok(stats.downloads[1] >= 990_000_000, 'composed file still contains the large unmodified packet');
  assert.ok(stats.downloads[2] >= 990_000_000, 'structural save also preserves the large original range');
  console.log(engine, 'sequential sparse RSBs + failed-drop recovery + bounded definition and structural saves: OK', {
    sizes: byteLengths, largestRead: stats.max, totalRead: stats.bytes, savedSizes: stats.downloads.slice(1),
  });
}

async function real(page, engine, files, byteLengths) {
  const catalogWorkers = watchCatalogWorkers(page);
  await setup(page);
  page.setDefaultTimeout(90_000);
  const { id, tab, search, ready, row, rename } = controls(page);
  const [firstName, secondName] = files.map(file => path.basename(file));
  await page.evaluate(() => {
    const frames = window.rsbFrames = { running: true, count: 0, longestGap: 0, phase: 'initial', gaps: {} };
    let previous;
    const heartbeat = now => {
      if (!frames.running) return;
      if (previous !== undefined) {
        const gap = now - previous;
        frames.longestGap = Math.max(frames.longestGap, gap);
        frames.gaps[frames.phase] = Math.max(frames.gaps[frames.phase] || 0, gap);
      }
      previous = now;
      frames.count++;
      requestAnimationFrame(heartbeat);
    };
    requestAnimationFrame(heartbeat);
    // Capture the File published for download without writing a second copy of
    // the game archive. The synthetic test covers the actual download event.
    const click = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function () {
      if (this.protocol === 'blob:' && this.download.endsWith('.rsb')) return;
      return click.call(this);
    };
  });
  const stage = phase => page.evaluate(name => { window.rsbFrames.phase = name; }, phase);
  let phase = 'first archive';
  try {
    await stage('first index');
    await dropArchive(page, files[0]);
    await tab(firstName).waitFor();
    await stage('first catalog');
    await id('rsb-show-resources').click();
    await ready();
    await stage('first folder navigation');
    const folder = id('rsb-resource-folder').first();
    await folder.waitFor();
    const folderName = await folder.getAttribute('aria-label');
    assert.ok(folderName, 'First archive must have a browsable resource folder');
    await folder.dblclick();
    const crumb = id('rsb-resource-path').getByText(folderName, { exact: true });
    await crumb.waitFor();

    phase = 'second archive dropped on the resource list';
    await stage('second index and catalog');
    await dropArchive(page, files[1], true);
    await tab(secondName).waitFor();
    await ready();
    assert.equal(await id('rsb-tab').count(), 2);
    assert.equal(await crumb.count(), 0, 'second archive has its own starting directory');
    await id('rsb-resource-folder').or(id('rsb-resource-row')).first().waitFor();

    phase = 'switching and filtering both resource catalogs';
    for (const name of [firstName, secondName]) {
      await stage(`switch to ${name}`);
      await tab(name).click();
      await ready();
      if (name === firstName) await crumb.waitFor();
      await stage(`filter ${name}`);
      await search.fill('nsh-rsb-real-test-no-matching-file');
      await page.getByText('当前目录没有符合条件的资源', { exact: true }).waitFor();
      await search.fill('');
      await id('rsb-resource-folder').or(id('rsb-resource-row')).first().waitFor();
    }

    phase = 'saving the original without a full read';
    await stage('save original');
    const before = await page.evaluate(() => ({ ...window.rsbReads }));
    await id('rsb-quick-save-as').click();
    await page.waitForFunction(size => window.rsbReads.downloads[0] === size, byteLengths[1]);
    assert.equal(await page.evaluate(() => window.rsbReads.calls), before.calls,
      'Save As must reuse the original File');

    const from = process.env.RSB_REAL_EDIT_ID;
    if (from) {
      phase = 'renaming a definition in the first archive';
      const to = `${from}_NSH_BENCHMARK_ONLY`;
      await stage('select definition');
      await tab(firstName).click();
      await ready();
      await id('rsb-resource-path').getByRole('button').first().click();
      await search.fill(from);
      await row(from).waitFor();
      await stage('edit definition');
      await rename(from, to);
      const operations = await page.evaluate(() => window.rsbWorkerOperations);
      assert.ok(operations.definition_apply >= 1 && operations.repack >= 1, JSON.stringify(operations));

      phase = 'saving and reopening the modified archive';
      await stage('save edited');
      await id('rsb-quick-save').click();
      await page.waitForFunction(() => window.rsbReads.downloads.length === 2);
      await id('rsb-status').getByText('RSB 归档已保存并重新验证', { exact: true }).waitFor();
      await ready();
      await row(to).waitFor();
    }

    const { reads, frames } = await page.evaluate(() => {
      window.rsbFrames.running = false;
      return { reads: window.rsbReads, frames: window.rsbFrames };
    });
    assert.equal(reads.rejected, 0);
    assert.ok(catalogWorkers() >= 2, 'Both resource catalogs must run in Workers');
    assert.ok(reads.bytes < byteLengths.reduce((a, b) => a + b) / 10, JSON.stringify(reads));
    assert.ok(frames.count > 1 && frames.longestGap < 1_000, `UI stalled: ${JSON.stringify(frames)}`);
    console.log(engine, `real RSBs + independent catalogs + bounded Save As${from ? ' + edit and reopen' : ''}: OK`, {
      sizes: byteLengths, largestRead: reads.max, totalRead: reads.bytes,
      longestFrameGapMs: Math.round(frames.longestGap),
      frameGapsByPhase: frames.gaps,
    });
  } catch (error) {
    const status = await id('rsb-workspace').innerText({ timeout: 3_000 }).catch(() => '');
    throw new Error(`Real RSB phase failed: ${phase}\n${status.slice(0, 1000)}`, { cause: error });
  }
}

module.exports = { large, real };
