const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { atlasFixture, zipSplitFixture } = require('./fixtures.cjs');
const { controls, setup } = require('./workspace.cjs');

function* storedZipRecords(read) {
  const names = new Set();
  let offset = 0;
  while (true) {
    const signature = read(offset, 4).readUInt32LE();
    if (signature === 0x02014b50) return;
    assert.equal(signature, 0x04034b50, 'local ZIP header or central directory');
    const header = read(offset, 30);
    assert.equal(header.readUInt16LE(6) & 8, 0, 'seekable ZIP entries have sizes in their headers');
    assert.equal(header.readUInt16LE(8), 0, 'resources are stored without recompression');
    const crc = header.readUInt32LE(14);
    const size = header.readUInt32LE(18);
    const nameLength = header.readUInt16LE(26);
    const extraLength = header.readUInt16LE(28);
    const name = read(offset + 30, nameLength).toString();
    const start = offset + 30 + nameLength + extraLength;
    assert.ok(!names.has(name));
    names.add(name);
    yield { name, start, size, crc };
    offset = start + size;
  }
}

function storedZipEntries(zip) {
  const read = (start, length) => zip.subarray(start, start + length);
  return new Map([...storedZipRecords(read)].map(({ name, start, size }) =>
    [name, read(start, size)]));
}

function watchCatalogWorkers(page) {
  let count = 0;
  page.on('worker', worker => {
    if (worker.url().includes('/rsb-catalog-worker.js')) count++;
  });
  return () => count;
}

async function watchZipWorkers(page) {
  await page.addInitScript(() => {
    const send = Worker.prototype.postMessage;
    const terminate = Worker.prototype.terminate;
    const objectUrl = URL.createObjectURL;
    const revoke = URL.revokeObjectURL;
    const workers = new WeakMap();
    const urls = new Set();
    let next = 0;
    const trace = window.rsbZipTrace = { requests: [], terminated: [], downloads: [], released: 0, hold: null, skip: 0 };
    Worker.prototype.terminate = function () {
      const worker = workers.get(this);
      if (worker) trace.terminated.push(worker);
      return terminate.call(this);
    };
    Worker.prototype.postMessage = function (message, ...args) {
      const { kind, payload } = message?.request || {};
      if (!kind?.startsWith('zip_')) return send.call(this, message, ...args);
      if (!workers.has(this)) workers.set(this, ++next);
      const job = { worker: workers.get(this), kind };
      trace.requests.push(job);
      if (kind === 'zip_open') job.scratch = payload;
      if (kind === 'zip_begin') job.size = payload[1];
      if (kind === 'zip_chunk') {
        job.size = payload.byteLength;
        job.transferred = args[0]?.[0] === payload.buffer;
      }
      if (trace.hold === kind) {
        if (trace.skip > 0) trace.skip--;
        else {
          trace.hold = null;
          job.held = true;
          return;
        }
      }
      if (kind === 'zip_open' || kind === 'zip_finish') {
        const received = event => {
          if (event.data?.id !== message.id) return;
          const response = event.data?.response;
          if (kind === 'zip_open') job.staged = response === true;
          else job.result = response instanceof Blob ? { type: response.type, size: response.size } : null;
          this.removeEventListener('message', received, true);
        };
        this.addEventListener('message', received, true);
      }
      return send.call(this, message, ...args);
    };
    URL.createObjectURL = function (blob) {
      const url = objectUrl.call(this, blob);
      if (blob?.type === 'application/zip') {
        urls.add(url);
        trace.downloads.push(blob.size);
      }
      return url;
    };
    URL.revokeObjectURL = function (url) {
      if (urls.delete(url)) trace.released++;
      return revoke.call(this, url);
    };
  });
  return () => page.evaluate(() => window.rsbZipTrace);
}

async function resourceZipWorker(page, engine) {
  assert.ok(fs.existsSync(atlasFixture), 'Generate the large PTX atlas with scripts/ui-tests/build-nsh-fixtures.sh');
  const trace = await watchZipWorkers(page);
  await setup(page);
  const { id, button, pick, ready, download } = controls(page);
  const filename = path.basename(atlasFixture);
  const pitch = 3072 * 4 + 16;
  const chunkSize = 4 * 1024 * 1024;
  const expectedSize = pitch * 2048;
  const expectedChunks = Array.from({ length: Math.ceil(expectedSize / chunkSize) },
    (_, i) => Math.min(chunkSize, expectedSize - i * chunkSize));
  const cancelled = id('rsb-status').getByText('已取消导出，未保存文件', { exact: true });
  const checkJob = async (after, downloadBytes, otherSizes = []) => {
    const { requests, terminated, downloads } = await trace();
    const job = requests.slice(after);
    const workers = new Set(job.map(entry => entry.worker));
    assert.equal(workers.size, 1, 'one background worker per ZIP');
    assert.ok(terminated.includes(job[0].worker), 'finished ZIP releases its worker');
    const chunks = job.filter(entry => entry.kind === 'zip_chunk');
    assert.ok(chunks.every(chunk => chunk.transferred));
    const sorted = values => [...values].sort((a, b) => a - b);
    assert.deepEqual(sorted(chunks.map(chunk => chunk.size)), sorted([...expectedChunks, ...otherSizes]));
    assert.deepEqual(sorted(job.filter(entry => entry.kind === 'zip_begin').map(entry => entry.size)),
      sorted([expectedSize, ...otherSizes]));
    assert.deepEqual(job.at(-1).result, { type: 'application/zip', size: downloadBytes });
    assert.equal(downloads.at(-1), downloadBytes, 'the Worker Blob is used as the actual download');
  };

  await pick(id('rsb-open'), atlasFixture);
  // The physical-browser tests cover pointer double clicks. Start this ZIP
  // test via the row's keyboard action so it doesn't depend on click timing.
  await page.getByRole('row', { name: 'Textures_768', exact: true }).press('Enter');
  await id('rsb-packet-files').waitFor();
  const directory = id('rsb-packet-directory-row').and(page.getByRole('row', { name: /^atlases$/i }));
  await directory.click();
  const physicalZip = await download(id('rsb-extract-selected'), 'Textures_768.zip');
  const physicalBytes = fs.readFileSync(await physicalZip.path());
  const physical = [...storedZipEntries(physicalBytes)];
  assert.equal(physical.length, 1);
  assert.equal(physical[0][0].toLowerCase(), 'atlases/test.ptx');
  const atlas = physical[0][1];
  assert.equal(atlas.length, expectedSize);
  assert.deepEqual([...atlas.subarray(0, 4)], [0, 0, 0, 255]);
  assert.deepEqual([...atlas.subarray(pitch - 16, pitch)], Array(16).fill(0xa5));
  assert.deepEqual([...atlas.subarray(pitch, pitch + 4)], [0, 1, 17, 255]);
  await checkJob(0, physicalBytes.length);
  await id('rsb-status').getByText('已提取 1 个文件', { exact: true }).waitFor();

  await id('rsb-show-resources').click();
  await ready();
  const folder = name => id('rsb-resource-folder').and(button(name));
  await folder('atlases').click();
  await folder('data').click({ modifiers: ['Control'] });
  const exportBatch = button('导出所选 (2)');
  const zipName = filename.replace(/\.rsb$/i, '-resources.zip');

  // Cancel one ZIP while awaiting a payload acknowledgement and another
  // just before finalization. Neither can publish a partial archive.
  for (const kind of ['zip_chunk', 'zip_finish']) {
    const { requests, downloads } = await trace();
    await page.evaluate(kind => { window.rsbZipTrace.hold = kind; }, kind);
    await exportBatch.click();
    const held = await page.waitForFunction(after =>
      window.rsbZipTrace.requests.slice(after).find(job => job.held), requests.length);
    const worker = (await held.jsonValue()).worker;
    await id('rsb-cancel-export').click();
    await cancelled.waitFor();
    await page.waitForFunction(worker => window.rsbZipTrace.terminated.includes(worker), worker);
    const afterCancel = await trace();
    assert.deepEqual(afterCancel.downloads, downloads);
    const opened = afterCancel.requests.find(job => job.worker === worker && job.kind === 'zip_open');
    assert.equal(typeof opened?.staged, 'boolean');
    if (opened.staged) {
      await page.waitForFunction(async ([directory, filename]) => {
        const root = await navigator.storage.getDirectory();
        const folder = await root.getDirectoryHandle(directory);
        try {
          await folder.getFileHandle(filename);
          return false;
        } catch (error) {
          return error.name === 'NotFoundError';
        }
      }, opened.scratch);
    }
  }

  const beginBatch = (await trace()).requests.length;
  const logicalZip = await download(exportBatch, zipName);
  const logicalBytes = fs.readFileSync(await logicalZip.path());
  const logical = storedZipEntries(logicalBytes);
  assert.deepEqual([...logical.keys()].sort(), ['atlases/test.ptx', 'data/config.txt']);
  assert.ok(logical.get('atlases/test.ptx').equals(atlas), 'both ZIPs contain the same raw PTX');
  assert.equal(logical.get('data/config.txt').toString(), 'original config');
  await checkJob(beginBatch, logicalBytes.length, [Buffer.byteLength('original config')]);
  assert.equal((await trace()).downloads.length, 2, 'only complete ZIPs are published');
  await page.waitForFunction(() => window.rsbZipTrace.released === 2, null, { timeout: 10_000 });
  console.log(engine, 'physical and logical ZIP workers use 4 MiB transfers; cancelled chunk and finish publish nothing: OK');
}

function inspectLargeZip(filename) {
  const { crc32 } = require('node:zlib');
  const fd = fs.openSync(filename, 'r');
  const chunk = Buffer.allocUnsafe(4 * 1024 * 1024);
  const read = (start, length, buffer = Buffer.allocUnsafe(length)) => {
    assert.equal(fs.readSync(fd, buffer, 0, length, start), length);
    return buffer.subarray(0, length);
  };
  try {
    return [...storedZipRecords(read)].map(({ name, start, size, crc }) => {
      let checksum = 0;
      for (let offset = 0; offset < size; offset += chunk.length) {
        checksum = crc32(read(start + offset, Math.min(size - offset, chunk.length), chunk), checksum);
      }
      assert.equal(checksum, crc, name);
      return { name, size, crc, text: size < 4096 ? read(start, size).toString() : null };
    });
  } finally {
    fs.closeSync(fd);
  }
}

async function resourceZipSplit(page, engine, cancelSecond = false) {
  assert.ok(fs.existsSync(zipSplitFixture), 'Generate an RSB_ZIP_SPLIT_FIXTURE_PATH with the write_zip_split_fixture_when_requested test');
  const trace = await watchZipWorkers(page);
  await setup(page);
  const { id, button, pick, ready } = controls(page);
  const stem = path.basename(zipSplitFixture, '.rsb');
  const partName = part => stem + '-resources' + (part === 1 ? '' : '-part02') + '.zip';
  const waitDownload = part => page.waitForEvent('download', {
    timeout: 90_000, predicate: file => file.suggestedFilename() === partName(part),
  });
  await pick(id('rsb-open'), zipSplitFixture);
  await id('rsb-show-resources').click();
  await ready();
  await id('rsb-resource-folder').and(button('split')).click();
  if (cancelSecond) {
    await page.evaluate(() => {
      window.rsbZipTrace.hold = 'zip_finish';
      window.rsbZipTrace.skip = 1;
    });
    const [first] = await Promise.all([waitDownload(1), button('导出所选 (6)').click()]);
    await page.waitForFunction(() => window.rsbZipTrace.requests.some(job => job.held));
    await id('rsb-cancel-export').click();
    await id('rsb-status').getByText('已取消导出，已保存前 1 个分卷', { exact: true }).waitFor();
    assert.equal((await trace()).downloads.length, 1);
    assert.equal(inspectLargeZip(await first.path()).length, 4);
    console.log(engine, 'cancelling the second ZIP leaves the first 512 MiB download intact: OK');
    return;
  }
  const [first, second] = await Promise.all([
    waitDownload(1), waitDownload(2), button('导出所选 (6)').click(),
  ]);
  await id('rsb-status').getByText('已导出 5 个资源 · 跳过 1 项 · 共 2 个 ZIP', { exact: true }).waitFor();
  for (const file of [first, second]) assert.equal(await file.failure(), null, file.suggestedFilename());

  const firstEntries = inspectLargeZip(await first.path());
  const secondEntries = inspectLargeZip(await second.path());
  const perFile = 128 * 1024 * 1024;
  const { crc32 } = require('node:zlib');
  const sample = Buffer.alloc(4 * 1024 * 1024, 0x69);
  let payloadCrc = 0;
  for (let count = 0; count < perFile; count += sample.length) payloadCrc = crc32(sample, payloadCrc);
  assert.deepEqual(firstEntries.map(entry => entry.name), [
    'split/payload.bin', 'split/payload (2).bin', 'split/payload (3).bin', 'split/payload (4).bin',
  ]);
  assert.equal(secondEntries[0].name, 'split/payload.bin');
  const dataEntries = [...firstEntries, secondEntries[0]];
  assert.ok(dataEntries.every(entry => entry.size === perFile && entry.crc === payloadCrc));
  assert.equal(secondEntries.length, 2);
  assert.equal(secondEntries[1].name, '_export-errors.txt');
  assert.match(secondEntries[1].text, /split\/missing\.bin/);
  const { requests, downloads } = await trace();
  assert.equal(downloads.length, 2);
  const chunks = requests.filter(job => job.kind === 'zip_chunk');
  assert.ok(chunks.every(job => job.transferred && job.size <= 4 * 1024 * 1024));
  assert.ok(downloads[0] > 512 * 1024 * 1024, 'exactly 512 MiB of payload plus ZIP headers');
  const backing = requests.filter(job => job.kind === 'zip_open').map(job => job.staged ? 'file' : 'Blob');
  console.log(engine, '640 MiB selected resources: actual 512+128 MiB ZIP downloads, CRCs and skipped-entry report: OK', backing);
}

module.exports = { resourceZipSplit, resourceZipWorker, storedZipEntries, watchCatalogWorkers };
