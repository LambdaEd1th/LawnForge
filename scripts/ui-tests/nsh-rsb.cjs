// Generate the fixture with:
// RSB_EDIT_FIXTURE_PATH="$PWD/target/resource-edit.rsb" cargo test -p rsb-tool --lib write_browser_fixture_when_requested
// Serve the packaged NSH Web build before running this script.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { chromium, webkit } = require('playwright');
const { archiveActions, resourceEditorLayout, sortResources } = require('./rsb/actions.cjs');
const { chinaPackets } = require('./rsb/china.cjs');
const { physicalFiles, physicalSelection } = require('./rsb/files.cjs');
const { fixture, scope, screenshots, sparseArchive } = require('./rsb/fixtures.cjs');
const { resourceImageWorker } = require('./rsb/image-worker.cjs');
const { large, real } = require('./rsb/large.cjs');
const { fileNavigation, menusAndScroll } = require('./rsb/navigation.cjs');
const { packetContents, packetOperations } = require('./rsb/packets.cjs');
const { textureViewer } = require('./rsb/preview.cjs');
const { interactions, manifestImport, small } = require('./rsb/resources.cjs');
const { resourceZipSplit, resourceZipWorker } = require('./rsb/zip.cjs');

// The default suite follows this order. A null key marks a check that only
// runs as part of the complete small-fixture pass.
const scenarios = [
  ['action-layout', archiveActions],
  ['editor-layout', resourceEditorLayout],
  [null, small],
  [null, sortResources],
  ['interaction', interactions],
  ['import', manifestImport],
  ['physical', physicalFiles],
  ['selection', physicalSelection],
  ['navigation', fileNavigation],
  ['packets', packetOperations],
  ['china', chinaPackets],
  ['contents', packetContents],
  ['menus-scroll', menusAndScroll],
  ['viewer', textureViewer],
  ['images', resourceImageWorker],
  ['zip-worker', resourceZipWorker],
];
const scopes = new Set(['all', 'small', 'large', 'real', 'zip-split']);
for (const [key] of scenarios) {
  if (key) scopes.add(key);
}

async function check(engine, files, byteLengths) {
  const browser = await engine.launch({
    headless: true,
    ...(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {}),
  });
  try {
    const run = async task => {
      const page = await browser.newPage({ locale: 'zh-CN', colorScheme: 'dark', viewport: { width: 1440, height: 960 } });
      page.setDefaultTimeout(20_000);
      const errors = [];
      page.on('pageerror', error => {
        errors.push(error.message);
        console.error(engine.name(), 'page error', error.message);
      });
      try {
        await task(page);
      } catch (error) {
        if (screenshots) {
          fs.mkdirSync(screenshots, { recursive: true });
          await page.screenshot({ path: path.join(screenshots, `rsb-${engine.name()}-${scope}-failure.png`) }).catch(() => {});
        }
        throw error;
      }
      assert.deepEqual(errors, []);
      await page.close();
    };
    if (scope === 'real') {
      await run(page => real(page, engine.name(), files, byteLengths));
      return;
    }
    if (scope === 'zip-split') {
      await run(page => resourceZipSplit(page, engine.name()));
      await run(page => resourceZipSplit(page, engine.name(), true));
      return;
    }
    for (const [key, scenario] of scenarios) {
      if (scope === 'all' || scope === 'small' || scope === key) {
        await run(page => scenario(page, engine.name()));
      }
    }
    if (scope === 'all' || scope === 'large') {
      await run(page => large(page, engine.name(), ...files, byteLengths));
    }
  } finally {
    await browser.close();
  }
}

(async () => {
  assert.ok(scopes.has(scope), `Unknown RSB_TEST_SCOPE: ${scope}`);
  if (scope !== 'real') assert.ok(fs.existsSync(fixture), `Generate the RSB edit fixture first: ${fixture}`);
  const realFiles = [process.env.RSB_REAL_FIRST, process.env.RSB_REAL_SECOND];
  if (scope === 'real') {
    assert.ok(realFiles.every(file => file && fs.existsSync(file) && fs.statSync(file).isFile()),
      'Set RSB_REAL_FIRST and RSB_REAL_SECOND to two existing local archives');
    assert.notEqual(path.basename(realFiles[0]), path.basename(realFiles[1]), 'Samples must have distinct file names');
  }
  const temporary = scope === 'large' || scope === 'all'
    ? fs.mkdtempSync(path.join(os.tmpdir(), 'nsh-rsb-regression-')) : null;
  const files = temporary ? ['first.rsb', 'second.rsb'].map(file => path.join(temporary, file))
    : scope === 'real' ? realFiles : [];
  const rejected = temporary && path.join(temporary, 'invalid.rsb');
  const watchdog = setTimeout(() => {
    console.error('RSB browser regression timed out (possible UI freeze)');
    process.exit(1);
  }, scope === 'real' ? 430_000 : 210_000).unref();
  try {
    if (rejected) {
      const fd = fs.openSync(rejected, 'wx');
      try {
        // A sparse all-zero file exercises header rejection without copying a GB.
        fs.ftruncateSync(fd, 1_000_000_000);
      } finally {
        fs.closeSync(fd);
      }
    }
    const byteLengths = scope === 'real' ? files.map(file => fs.statSync(file).size)
      : files.map((file, i) => sparseArchive(file, [1_270_000_000, 1_000_000_000][i]));
    for (const engine of [chromium, webkit]) {
      if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) {
        // Match the per-engine CI deadline when running both browsers locally.
        watchdog.refresh();
        await check(engine, files, byteLengths);
      }
    }
  } finally {
    clearTimeout(watchdog);
    if (temporary) {
      for (const file of [...files, rejected]) if (fs.existsSync(file)) fs.unlinkSync(file);
      fs.rmdirSync(temporary);
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
