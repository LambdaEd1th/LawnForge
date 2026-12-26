// Exercise editable plaintext and exact on-disk bytes as separate RTON surfaces.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { chromium, webkit } = require('playwright');
const { selectRtonMode } = require('./rton-mode.cjs');
const { copyConverterLogs } = require('./converter-logs.cjs');
const { hexAddress, hexByteSelector, hexCellsSelector } = require('./rton-hex-selectors.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const marker = 'plaintext_fixture_marker';
const changed = 'Plaintext_fixture_marker';
const originalValue = { marker };
const wrappedPrefix = Buffer.of(0x10, 0x00);
const ascii = text => Buffer.from(text, 'ascii');
const hexValue = byte => byte.toString(16).padStart(2, '0').toUpperCase();
// Stable serde-rton vectors independently generated from the known plaintext
// frame: a full extra block of zero padding, one changed value byte, a FE
// value tag, and a correctly encrypted payload without an RTON header.
const oracle = {
  padded: Buffer.from('1000c47106399a31cf510a166a6984fb33d52af4713403047f6b03eeb87fbc756ded75549e81203a85db021a561f24be3afdd09c3d60c9fdbb32fbb2c3db0ee80438122d66f37f35cdb5', 'hex'),
  edited: Buffer.from('10004473f4ea58aecd1e01f64c8ece4921552413ce5b14bce8e2795c6f6a7411db57e44643e709fe1b262f133bacfa645478', 'hex'),
  invalid: Buffer.from('1000855834c66f60a19375139d07a90b78f681ca56171010e74c5b95b72b5332dae632ea55bee5283788df3398f16a1c744d', 'hex'),
  opaque: Buffer.from('10001130e6516e48c70e24c4e74990f7be85052e80d8a2a66aa8', 'hex'),
};

function assertWrapped(bytes) {
  assert.deepEqual(bytes.subarray(0, 2), wrappedPrefix, 'binary is stored as an encrypted RTON wrapper');
  assert.ok(bytes.length > 2 && (bytes.length - 2) % 24 === 0, 'the encrypted payload is block-aligned');
  assert.equal(bytes.includes(ascii('RTON')), false, 'the plaintext header is not leaked');
  assert.equal(bytes.includes(ascii(marker)), false, 'the original value is not leaked');
  assert.equal(bytes.includes(ascii(changed)), false, 'the edited value is not leaked');
}

function singleFilePak(name, data) {
  const header = Buffer.alloc(8);
  header.writeUInt32LE(0xbac04ac0);
  const path = ascii(name);
  const metadata = Buffer.alloc(12);
  metadata.writeUInt32LE(data.length);
  return Buffer.concat([header, Buffer.of(0, path.length), path, metadata, Buffer.of(0x80), data]);
}

async function controls(page) {
  const id = name => page.getByTestId(name);
  const app = id('rton-workspace');
  const toolbar = id('tool-drawer-panel').filter({ visible: true });
  const action = name => toolbar.getByTestId(name);
  const tab = name => app.getByRole('tab', { name, exact: true });
  const grid = id('rton-hex-grid').filter({ visible: true });
  const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
  const byte = offset => grid.locator(hexByteSelector(offset));
  const openToolbar = async () => {
    if (!await toolbar.isVisible()) await app.getByTestId('tool-drawer-handle').click();
    await toolbar.waitFor();
  };
  const closeToolbar = async () => {
    if (await toolbar.isVisible()) await action('tool-drawer-close').click();
    await toolbar.waitFor({ state: 'hidden' });
  };
  const press = async name => {
    await openToolbar();
    await action(name).click();
    await closeToolbar();
  };
  const load = async (name, bytes) => {
    const empty = id('rton-open-empty');
    const first = await empty.isVisible();
    if (!first) await openToolbar();
    const pending = page.waitForEvent('filechooser');
    await (first ? empty : action('rton-open')).click();
    await (await pending).setFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(bytes) });
    const list = id('rton-files');
    await list.getByRole('button', { name, exact: true }).click();
    await page.keyboard.press('Escape');
    await list.waitFor({ state: 'hidden' });
    await tab(name).waitFor();
  };
  const download = async (control, name) => {
    await openToolbar();
    const pending = page.waitForEvent('download');
    await action(control).click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name);
    await closeToolbar();
    return readFile(await file.path());
  };
  const expectHex = async (bytes, message) => {
    await grid.waitFor();
    const expected = Array.from(bytes, hexValue);
    // The small fixtures fit one viewport; verify every rendered offset,
    // including absence of the encrypted block padding beyond the footer.
    try {
      await page.waitForFunction(({ selector, expected, addresses }) => {
        const grid = [...document.querySelectorAll('[data-testid="rton-hex-grid"]')]
          .find(node => node.getBoundingClientRect().height > 0);
        const cells = [...(grid?.querySelectorAll(selector) ?? [])]
          .filter(cell => cell.getAttribute('aria-label'));
        const byAddress = new Map(cells.map(cell => [cell.getAttribute('aria-label').split(': ')[0], cell.textContent.trim()]));
        return cells.length === expected.length && addresses.every((address, i) => byAddress.get(address) === expected[i]);
      }, { selector: hexCellsSelector(), expected, addresses: expected.map((_, i) => hexAddress(i)) }, { timeout: 5000 });
    } catch (error) {
      const actual = await grid.locator(`${hexCellsSelector()}[aria-label]`).allTextContents();
      throw new Error(`${message} (${actual.length} addressed cells, expected ${expected.length})`, { cause: error });
    }
  };
  const write = async (offset, replacement) => {
    await byte(offset).click();
    await page.keyboard.type(hexValue(replacement));
    await byte(offset).getByText(hexValue(replacement), { exact: true }).waitFor();
  };
  const openInspector = async () => {
    await openToolbar();
    await action('rton-inspector').click();
    const sheet = id('rton-inspector-sheet');
    await sheet.waitFor();
    return sheet;
  };
  const inspectSizes = async (clear, wrapped, encoding) => {
    const sheet = await openInspector();
    const properties = sheet.getByTestId('rton-inspector-properties');
    await properties.getByTestId('rton-inspector-property-input').filter({ hasText: new RegExp(`^${clear} B$`) }).waitFor();
    const output = `${wrapped} B · ${encoding} · Encrypted RTON`;
    await properties.getByTestId('rton-inspector-property-output')
      .and(properties.locator(`[aria-label=${JSON.stringify(output)}]`)).waitFor();
    await sheet.getByTestId('rton-close-index').click();
    await sheet.waitFor({ state: 'hidden' });
  };
  const selectTagFromInspector = async (offset, tag) => {
    const sheet = await openInspector();
    await sheet.getByTestId('rton-inspector-index-tab').click();
    const panel = id('rton-index-panel');
    await panel.getByRole('textbox', { name: 'Search', exact: true, disabled: false }).waitFor();
    const search = panel.getByRole('textbox', { name: 'Search', exact: true });
    await search.fill(marker);
    const hit = panel.getByRole('button', { name: '$.marker', exact: true });
    await hit.getByText(marker, { exact: false }).waitFor();
    assert.ok(await search.evaluate(node => node === document.activeElement), 'opening Index does not retake focus from the encrypted search');
    await hit.click();
    const address = offset.toString(16).padStart(8, '0').toUpperCase();
    await id('rton-hex-summary-offset').filter({ hasText: `Offset ${address}` }).waitFor();
    await id('rton-hex-summary-value').filter({ hasText: `Value 0x${hexValue(tag)}` }).waitFor();
    await byte(offset).waitFor();
    assert.ok(await sheet.isVisible(), 'encrypted Hex jump leaves Inspector open');
    assert.ok(await hit.evaluate(node => node === document.activeElement), 'focus stays on the selected encrypted result');
    await sheet.getByTestId('rton-close-index').click();
    await sheet.waitFor({ state: 'hidden' });
    await grid.focus();
    await page.waitForFunction(() => document.activeElement?.dataset.testid === 'rton-hex-grid');
  };

  const route = async name => {
    const navToggle = id('lawnforge-nav-toggle');
    await navToggle.waitFor();
    if (await navToggle.getAttribute('aria-expanded') === 'false') await navToggle.click();
    await id('lawnforge-sidebar').getByRole('button', { name, exact: true }).click();
  };
  await page.goto(url);
  await route('RTON Editor');
  const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
  return {
    editor, expectHex, load, write, inspectSizes, selectTagFromInspector,
    assertOptions: async (compact, encrypted) => {
      await openToolbar();
      assert.equal(await action('rton-compact').getAttribute('aria-checked'), String(compact));
      assert.equal(await action('rton-encrypted').getAttribute('aria-checked'), String(encrypted));
      await closeToolbar();
    },
    undo: async offset => {
      await byte(offset).click();
      await page.keyboard.press(`${modifier}+z`);
    },
    mode: mode => selectRtonMode(page, mode),
    compact: () => press('rton-compact'),
    encrypted: () => press('rton-encrypted'),
    save: name => download('rton-save', name),
    failSave: async message => {
      await openToolbar();
      await page.evaluate(message => {
        const create = URL.createObjectURL;
        URL.createObjectURL = () => {
          URL.createObjectURL = create;
          throw message;
        };
      }, message);
      await action('rton-save').click();
      await id('rton-status').getByText(message).waitFor();
    },
    exportBinary: name => download('rton-export-binary', name),
    handoff: async (name, wrapped) => {
      let downloads = 0;
      const count = () => downloads++;
      page.on('download', count);
      try {
        await route('PAK Archive');
        const pending = page.waitForEvent('filechooser');
        await id('archive-open').click();
        await (await pending).setFiles({
          name: 'sealed.pak', mimeType: 'application/octet-stream', buffer: singleFilePak(name, wrapped),
        });
        await id('archive-file-row').and(id('pak-workspace').getByRole('button', { name, exact: true })).dblclick();
        await tab(name).waitFor();
        assert.equal(downloads, 0, 'opening an archive member hands it over without downloading it');
      } finally {
        page.off('download', count);
      }
    },
  };
}

async function fixtures(h) {
  await h.load('encrypted-seed.json', JSON.stringify(originalValue));
  await h.editor.waitFor();
  const name = 'encrypted-seed.rton';
  const standard = { name: 'standard', plain: await h.exportBinary(name) };
  await h.encrypted();
  standard.wrapped = await h.exportBinary(name);
  await h.encrypted();
  await h.compact();
  const compact = { name: 'compact', plain: await h.exportBinary(name) };
  await h.encrypted();
  compact.wrapped = await h.exportBinary(name);
  for (const fixture of [standard, compact]) {
    assertWrapped(fixture.wrapped);
    assert.equal(fixture.plain.toString('ascii', 0, 4), 'RTON');
    assert.equal(fixture.plain.readUInt32LE(4), fixture.name === 'compact' ? 0x00010001 : 1);
    fixture.payload = fixture.plain.indexOf(ascii(marker));
    assert.ok(fixture.payload >= 8, 'export includes the full marker value');
    // The generated unique Latin-1 value uses a one-byte length in standard
    // RTON, a four-byte length and terminator in Compact RTON.
    fixture.tag = fixture.payload - (fixture.name === 'compact' ? 5 : 2);
    assert.equal(fixture.plain[fixture.tag], fixture.name === 'compact' ? 0xb0 : 0x90);
  }
  assert.deepEqual(standard.wrapped, oracle.padded.subarray(0, -24), 'semantic Export uses the known standard RTON wire format');
  return [standard, compact];
}

async function exercise(h, fixture) {
  const name = `${fixture.name}-wrapped.rton`;
  const editedName = `${fixture.name}-edited.rton`;
  const original = fixture.name === 'standard' ? oracle.padded : fixture.wrapped;
  await h.load(name, original);
  await h.expectHex(fixture.plain, `${fixture.name}: the editor displays exactly the decrypted RTON byte sequence`);
  await h.assertOptions(fixture.name === 'compact', true);
  await h.inspectSizes(fixture.plain.length, fixture.wrapped.length, fixture.name === 'compact' ? 'Compact' : 'Standard');
  assert.deepEqual(await h.exportBinary(name), fixture.wrapped, 'semantic Export recreates the canonical wrapper without the imported extra padding');
  await h.encrypted();
  assert.deepEqual(await h.exportBinary(name), fixture.plain, 'turning encryption off changes semantic Export only');
  assert.deepEqual(await h.save(name), original, 'untouched Save preserves original ciphertext, including noncanonical padding and independent of export preference');
  await h.expectHex(fixture.plain, 'export settings do not change the displayed plaintext');
  await h.selectTagFromInspector(fixture.tag, fixture.plain[fixture.tag]);

  const edited = Buffer.from(fixture.plain);
  edited[fixture.payload] = 0x50;
  await h.write(fixture.payload, 0x50);
  await h.expectHex(edited, 'the plaintext edit changes exactly the selected byte');
  await h.encrypted();
  await h.mode('json');
  await h.editor.getByText(new RegExp(changed)).waitFor();
  await h.mode('rton');
  await h.expectHex(edited, 'returning from the unchanged JSON view keeps the raw edited hex and never displays ciphertext');
  await h.undo(fixture.payload);
  await h.expectHex(fixture.plain, 'the original byte history survives a mode round trip');
  assert.deepEqual(await h.save(name), original, 'undo-to-baseline Save restores the exact original ciphertext');

  await h.encrypted();
  await h.write(fixture.payload, 0x50);
  const editedWrapped = await h.save(name);
  assertWrapped(editedWrapped);
  assert.notDeepEqual(editedWrapped, original, 'edited Save does not return the cached baseline');
  if (fixture.name === 'standard') assert.deepEqual(editedWrapped, oracle.edited, 'valid raw edit wraps the expected unchanged layout');
  await h.load(editedName, editedWrapped);
  await h.expectHex(edited, 'edited ciphertext reopens to exactly the edited bytes, with all surrounding bytes intact');
  assert.deepEqual(await h.save(editedName), editedWrapped, 'reopened edited source is its new exact baseline');

  if (fixture.name === 'standard') {
    // Unknown value tag: raw Save must not parse/re-encode. Keep header and
    // footer intact so the wrapped bytes can be opened back into the grid.
    const invalid = Buffer.from(edited);
    invalid[fixture.tag] = 0xfe;
    await h.write(fixture.tag, 0xfe);
    await h.expectHex(invalid, 'the invalid raw tag is present before Save');
    const invalidWrapped = await h.save(editedName);
    assertWrapped(invalidWrapped);
    assert.deepEqual(invalidWrapped, oracle.invalid, 'raw Save wraps a malformed frame byte-for-byte without parse/re-encode');
    await h.load('invalid-tag.rton', invalidWrapped);
    await h.expectHex(invalid, 'wrapping preserves even a tag that cannot be semantically decoded');
    assert.deepEqual(await h.save('invalid-tag.rton'), invalidWrapped);
  }
}

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, acceptDownloads: true });
    page.setDefaultTimeout(15_000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const h = await controls(page);
    const [standard, compact] = await fixtures(h);
    for (const fixture of [standard, compact]) await exercise(h, fixture);

    await h.load('format-options.rton', standard.wrapped);
    await h.expectHex(standard.plain, 'the new binary tab derives standard mode from its own source');
    await h.compact();
    await h.expectHex(compact.plain, 'choosing Compact updates the clear Hex representation, not the wrapper bytes');
    assert.deepEqual(await h.exportBinary('format-options.rton'), compact.wrapped);
    await h.encrypted();
    assert.deepEqual(await h.exportBinary('format-options.rton'), compact.plain);
    assert.deepEqual(await h.save('format-options.rton'), compact.wrapped, 'direct Save keeps the source envelope after an explicit encoding change');

    for (const [name, malformed] of [
      ['opaque-nonaligned.rton', Buffer.concat([wrappedPrefix, ascii('not-aligned')])],
      ['opaque-header.rton', oracle.opaque],
    ]) {
      await h.load(name, malformed);
      await h.expectHex(malformed, 'a malformed encryption wrapper remains available as opaque bytes');
      assert.deepEqual(await h.save(name), malformed, 'opaque wrappers Save exact, without wrapping a second time');
    }
    await h.handoff('from-pak.rton', oracle.padded);
    await h.expectHex(standard.plain, 'archive handoff presents the same plaintext Hex as direct file import');
    const privateSaveError = `Synthetic error at /private/rton-test/${marker}`;
    await h.failSave(privateSaveError);
    assert.deepEqual(await h.save('from-pak.rton'), oracle.padded, 'archive handoff keeps the original wrapped source');
    const logs = (await copyConverterLogs(page)).split('\n').filter(line => line.includes('[RTON] '));
    for (const event of [
      '[INFO] [STATUS] Opened document',
      '[INFO] [STATUS] Converted editor view',
      '[INFO] [STATUS] Saved document',
      '[INFO] [STATUS] Exported document',
      '[WARN] [STATUS] Opened opaque encrypted RTON as bytes',
      '[ERROR] [STATUS] Could not save or export document',
    ]) {
      assert.ok(logs.some(line => line.endsWith(event)), event);
    }
    assert.equal(logs.filter(line => line.endsWith('[WARN] [STATUS] Opened opaque encrypted RTON as bytes')).length, 2);
    assert.doesNotMatch(logs.join('\n'), /plaintext_fixture_marker|\/private\/rton-test|opaque-header\.rton|from-pak\.rton/i);
    assert.deepEqual(errors, []);
    console.log(`${engine.name()} RTON encrypted: standard/Compact hex and Inspector, mode/undo, edited/invalid wrap, opaque fallback, independent export, PAK handoff, and redacted logs passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
