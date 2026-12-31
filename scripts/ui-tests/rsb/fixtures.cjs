const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const fixture = process.env.RSB_EDIT_FIXTURE_PATH || path.join(__dirname, '../../../target/resource-edit.rsb');
const chinaFixture = process.env.RSB_CHINA_FIXTURE_PATH || path.join(__dirname, '../../../target/rsb-china.rsb');
const navigationFixture = process.env.RSB_NAVIGATION_FIXTURE_PATH || path.join(__dirname, '../../../target/rsb-long-navigation.rsb');
const widePtxFixture = process.env.RSB_PTX_PREVIEW_FIXTURE_PATH || path.join(__dirname, '../../../target/rsb-ptx-preview.rsb');
const atlasFixture = process.env.RSB_IMAGE_WORKER_FIXTURE_PATH || path.join(__dirname, '../../../target/rsb-large-atlas.rsb');
const zipSplitFixture = process.env.RSB_ZIP_SPLIT_FIXTURE_PATH || path.join(__dirname, '../../../target/rsb-zip-split.rsb');
const replacementRsg = process.env.RSG_REPLACEMENT_FIXTURE_PATH || path.join(__dirname, '../../../target/rsb-replacement.rsg');
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const scope = process.env.RSB_TEST_SCOPE || 'all';

function sparseArchive(output, byteLength) {
  fs.copyFileSync(fixture, output);
  const fd = fs.openSync(output, 'r+');
  try {
    const header = Buffer.alloc(112);
    assert.equal(fs.readSync(fd, header, 0, header.length, 0), header.length);
    const count = header.readUInt32LE(40);
    const table = header.readUInt32LE(44);
    const stride = header.readUInt32LE(48);
    const record = Buffer.alloc(136);
    for (let i = 0; i < count; i++) {
      const position = table + i * stride;
      assert.equal(fs.readSync(fd, record, 0, record.length, position), record.length);
      const name = record.subarray(0, 128).toString().replace(/\0.*$/, '');
      if (name !== 'Data_Common') continue;
      // Keep the RSG valid and give it a sparse, >1 GiB/GB original range.
      // Test edits affect only the manifest and texture packets, not this range.
      const payload = Buffer.alloc(record.readUInt32LE(132));
      assert.equal(fs.readSync(fd, payload, 0, payload.length, record.readUInt32LE(128)), payload.length);
      const offset = Math.ceil(fs.fstatSync(fd).size / 4096) * 4096;
      const size = Math.ceil(byteLength / 4096) * 4096;
      fs.ftruncateSync(fd, size);
      assert.equal(fs.writeSync(fd, payload, 0, payload.length, offset), payload.length);
      record.writeUInt32LE(offset, 128);
      record.writeUInt32LE(size - offset, 132);
      fs.writeSync(fd, record, 0, record.length, position);
      return size;
    }
    throw new Error('Expected Data_Common in the resource edit fixture');
  } finally {
    fs.closeSync(fd);
  }
}

module.exports = {
  atlasFixture,
  chinaFixture,
  fixture,
  navigationFixture,
  replacementRsg,
  scope,
  screenshots,
  sparseArchive,
  url,
  widePtxFixture,
  zipSplitFixture,
};
