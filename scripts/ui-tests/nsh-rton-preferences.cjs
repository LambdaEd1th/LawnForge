// Exercise the original RTON preferences against the packaged NSH Web host.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { chromium, webkit } = require('playwright');
const { rtonMode, selectRtonMode } = require('./rton-mode.cjs');
const { hexByteSelector } = require('./rton-hex-selectors.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const keys = ['rton-editor-editor-mode', 'rton-editor-line-wrapping'];
const legacyMode = ' YaML ';
const legacyWrap = ' ON ';
const marker = 'legacy_seed_marker';
const long = 'A'.repeat(1500);
const fixture = { marker, long };

function pakWithRton(name, value) {
  const string = value => {
    const raw = Buffer.from(value, 'ascii');
    assert.ok(raw.length < 128);
    return Buffer.concat([Buffer.of(0x81, raw.length), raw]);
  };
  const data = Buffer.concat([
    Buffer.from('RTON\x01\0\0\0', 'binary'), string('marker'), string(value), Buffer.of(0xff), Buffer.from('DONE'),
  ]);
  const header = Buffer.alloc(8);
  header.writeUInt32LE(0xbac04ac0);
  const path = Buffer.from(name, 'ascii');
  const metadata = Buffer.alloc(12);
  metadata.writeUInt32LE(data.length);
  return Buffer.concat([header, Buffer.of(0, path.length), path, metadata, Buffer.of(0x80), data]);
}

async function controls(page) {
  const id = name => page.getByTestId(name);
  const app = id('rton-workspace');
  const toolbar = id('tool-drawer-panel').filter({ visible: true });
  const action = name => toolbar.getByTestId(name);
  const tab = name => app.getByRole('tab', { name, exact: typeof name === 'string' });
  const editor = app.locator('[data-testid^="rton-code-editor-"]:visible');
  const opening = app.getByTestId('rton-opening-conversion');
  const field = editor.locator('textarea');
  const grid = app.getByTestId('rton-hex-grid').filter({ visible: true });
  const sheet = id('rton-file-sheet');
  const drawer = async open => {
    if (await toolbar.isVisible() !== open) {
      await (open ? app.getByTestId('tool-drawer-handle') : action('tool-drawer-close')).click();
    }
    await toolbar.waitFor({ state: open ? 'visible' : 'hidden' });
  };
  const go = async name => {
    const toggle = id('toolkit-nav-toggle');
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('toolkit-sidebar').getByRole('button', { name, exact: true }).click();
  };
  const choose = async (trigger, name, data) => {
    const pending = page.waitForEvent('filechooser');
    await trigger.click();
    await (await pending).setFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(data) });
  };
  const load = async (name, data) => {
    const empty = app.getByTestId('rton-open-empty');
    const first = await empty.isVisible();
    if (!first) await drawer(true);
    await choose(first ? empty : action('rton-open'), name, data);
    await sheet.getByRole('button', { name, exact: true }).click();
    await sheet.getByTestId('rton-close-files').click();
    await tab(name).waitFor();
  };
  const handoff = async (name, marker) => {
    await go('PAK Archive');
    const pak = id('pak-workspace');
    await choose(pak.getByTestId('archive-open'), 'preferred.pak', pakWithRton(name, marker));
    await pak.getByTestId('archive-file-row').and(pak.getByRole('button', { name, exact: true })).dblclick();
    await tab(name).waitFor();
  };
  const download = async (button, name) => {
    await drawer(true);
    const pending = page.waitForEvent('download');
    await button.click();
    const file = await pending;
    assert.equal(file.suggestedFilename(), name, 'download suffix follows its selected output format');
    await drawer(false);
    return readFile(await file.path());
  };
  const press = async name => {
    await drawer(true);
    await action(name).click();
    await drawer(false);
  };
  const assertPrefs = async (mode, wrap) => {
    await page.waitForFunction(([keys, expected]) => keys.every((key, i) => localStorage.getItem(key) === expected[i]),
      [keys, [mode, wrap]]);
  };
  const wrapIs = async enabled => {
    await drawer(true);
    assert.equal(await action('rton-wrap').getAttribute('aria-pressed'), String(enabled));
    await drawer(false);
  };
  const activeModeIs = async format => {
    const mode = rtonMode(page);
    await mode.getByText(format.toUpperCase(), { exact: true }).waitFor();
    await mode.click();
    await page.getByRole('option', { name: format.toUpperCase(), exact: true, selected: true }).waitFor();
    await page.keyboard.press('Escape');
  };
  const status = async message => {
    await drawer(true);
    await action('rton-status').filter({ hasText: message }).waitFor();
    await drawer(false);
  };
  const saveDisabled = async () => {
    await drawer(true);
    assert.ok(await action('rton-save').isDisabled(), 'pending mode-on-open does not save an intermediate view');
    await drawer(false);
  };
  const overflowIs = expected => page.waitForFunction(expected => {
    const editor = [...document.querySelectorAll('[data-testid^="rton-code-editor-"]')]
      .find(editor => editor.getBoundingClientRect().width > 0);
    if (!editor?.querySelector('textarea')) return false;
    const overflow = [...editor.querySelectorAll('.nsh-scroll')].some(scroll =>
      getComputedStyle(scroll).overflowX === 'auto' && scroll.scrollWidth - scroll.clientWidth > 500);
    return overflow === expected;
  }, expected);
  const modeText = (format, value) => editor.filter({ hasText: format === 'yaml'
    ? new RegExp(`marker:\\s*${value}`) : new RegExp(`marker\\s*=\\s*"${value}"`) }).waitFor();
  const blank = async (format, explicit = false) => {
    await app.getByTestId(explicit ? 'rton-new-menu' : 'rton-new').click();
    if (explicit) await page.getByTestId(`rton-new-${format}`).click();
    const active = tab(new RegExp(`^untitled-\\d+\\.${format}$`))
      .and(app.getByRole('tab', { selected: true }));
    await active.waitFor();
    return active.getAttribute('aria-label');
  };
  const closeClean = async name => {
    await app.getByRole('button', { name: `Close tab ${name}`, exact: true }).click();
    await app.getByRole('tab', { name, exact: true, includeHidden: true }).waitFor({ state: 'detached' });
    assert.equal(await page.getByText('Discard unsaved changes?', { exact: true }).count(), 0);
  };
  return {
    editor, opening, field, tab, go, load, handoff, assertPrefs, blank, closeClean, wrapIs, activeModeIs, status, saveDisabled, overflowIs, modeText,
    mode: format => selectRtonMode(page, format),
    toggleWrap: () => press('rton-wrap'),
    save: name => download(action('rton-save'), name),
    exportJson: name => download(action('rton-export-json'), name),
    hexByte: (offset, text) => grid.locator(hexByteSelector(offset)).getByText(text, { exact: true }).waitFor(),
  };
}

async function gatePreferredConversion(page) {
  await page.addInitScript(() => {
    const gate = window.preferredConversion = { pause: false, held: null, completed: false, conversions: 0, inspections: 0 };
    const post = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...args) {
      if (message.kind === 'inspect') gate.inspections++;
      if (message.kind === 'mode-switch') gate.conversions++;
      if (!gate.pause || gate.held || message.kind !== 'mode-switch') return post.call(this, message, ...args);
      this.addEventListener('message', () => { gate.completed = true; }, { once: true });
      gate.held = () => post.call(this, message, ...args);
    };
  });
}

async function upgrade(page) {
  await gatePreferredConversion(page);
  const h = await controls(page);
  await page.goto(url);
  await h.go('RTON Editor');
  await h.wrapIs(true);
  const initialBlank = await h.blank('yaml');
  assert.match(initialBlank, /^untitled-\d+\.yaml$/);
  await h.closeClean(initialBlank);

  await h.load('legacy.json', JSON.stringify(fixture));
  await h.modeText('yaml', marker);
  await h.activeModeIs('yaml');
  await h.assertPrefs(legacyMode, legacyWrap);
  await h.overflowIs(false);
  const editor = await h.editor.elementHandle();
  const input = await h.field.elementHandle();
  const sameEditor = async message => {
    assert.ok(await h.editor.evaluate((node, earlier) => node === earlier, editor), message);
    assert.ok(await h.field.evaluate((node, earlier) => node === earlier, input), `${message} (actual text input)`);
  };

  const json = await h.exportJson('legacy.json');
  assert.deepEqual(JSON.parse(json.toString()), fixture, 'JSON export from YAML keeps semantic content');
  await h.activeModeIs('yaml');
  await h.assertPrefs(legacyMode, legacyWrap);
  await sameEditor('semantic Export does not switch the current Editor');

  await h.toggleWrap();
  await h.wrapIs(false);
  await h.assertPrefs(legacyMode, 'false');
  await h.overflowIs(true);
  await sameEditor('changing line wrapping retains the mounted Editor');
  await h.mode('yaml');
  await h.assertPrefs('yaml', 'false');
  await sameEditor('explicitly selecting the already active mode also persists without remounting');

  const yaml = (await h.save('legacy.yaml')).toString();
  assert.match(yaml, /^marker:\s*legacy_seed_marker\s*$/m);
  assert.ok(yaml.includes(long), 'the visible YAML Save includes the whole, unmodified logical line');
  await h.mode('toml');
  await h.modeText('toml', marker);
  await h.assertPrefs('toml', 'false');

  await page.reload();
  await h.go('RTON Editor');
  await h.assertPrefs('toml', 'false');
  await h.wrapIs(false);
  await h.handoff('from-preferred.pak.rton', 'archive_pref_marker');
  await h.modeText('toml', 'archive_pref_marker');
  await h.activeModeIs('toml');
  assert.equal(await h.tab('from-preferred.pak.rton').getAttribute('aria-selected'), 'true');
  await h.assertPrefs('toml', 'false');
  await h.closeClean('from-preferred.pak.rton'); // no prior Save to clean the preferred conversion

  const broken = '{"broken_pref_marker":';
  await h.load('broken.json', broken);
  await h.editor.getByText(/broken_pref_marker/).waitFor();
  await h.status('Cannot switch view');
  await h.assertPrefs('toml', 'false');
  assert.equal((await h.save('broken.json')).toString(), broken, 'failed preferred conversion keeps the original editable JSON');
  await h.mode('yaml');
  await h.status('Cannot switch view');
  await h.assertPrefs('yaml', 'false');
  assert.equal((await h.save('broken.json')).toString(), broken, 'explicit mode choice persists even when this document cannot switch');

  const activeBlank = await h.blank('json');
  assert.match(activeBlank, /^untitled-\d+\.json$/);
  await h.closeClean(activeBlank);
  const explicitBlank = await h.blank('toml', true);
  assert.match(explicitBlank, /^untitled-\d+\.toml$/);
  await h.closeClean(explicitBlank);

  const opaque = Buffer.of(0xde, 0xad, 0xbe, 0xef);
  await h.load('opaque.rton', opaque);
  await h.hexByte(0, 'DE');
  await h.status('Cannot switch view');
  await h.assertPrefs('yaml', 'false');
  assert.deepEqual(await h.save('opaque.rton'), opaque, 'failed preferred conversion leaves an opaque binary byte-exact');

  // A pending automatic conversion does not mount a temporary editor that
  // could lose in-flight IME. The user can explicitly select the source
  // mode and edit without letting the older worker reply replace those edits.
  await page.evaluate(() => { window.preferredConversion.pause = true; });
  await h.load('guarded.json', '{"marker":"old_source_marker"}');
  await page.waitForFunction(() => window.preferredConversion.held !== null);
  await h.opening.waitFor();
  assert.equal(await h.opening.getAttribute('aria-busy'), 'true');
  await h.editor.waitFor({ state: 'hidden' });
  await h.saveDisabled();
  await h.mode('json');
  await h.assertPrefs('json', 'false');
  await h.opening.waitFor({ state: 'hidden' });
  await h.editor.getByText(/old_source_marker/).waitFor();
  await h.editor.click({ position: { x: 120, y: 13 } });
  const modifier = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
  const edited = '{"marker":"kept_user_edit"}';
  await page.keyboard.press(`${modifier}+a`);
  await page.keyboard.insertText(edited);
  await h.editor.getByText(/kept_user_edit/).waitFor();
  await page.evaluate(() => {
    const gate = window.preferredConversion;
    gate.pause = false;
    gate.held();
    gate.held = null;
  });
  await page.waitForFunction(() => window.preferredConversion.completed);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await h.activeModeIs('json');
  assert.equal((await h.save('guarded.json')).toString(), edited, 'a delayed preferred conversion does not replace user edits');
  await h.assertPrefs('json', 'false');

  const attempts = () => page.evaluate(() => [window.preferredConversion.conversions, window.preferredConversion.inspections]);
  const before = await attempts();
  const invalidWrapper = Buffer.of(0x10, 0x00, 0x01);
  await h.load('opaque-encrypted.rton', invalidWrapper);
  await h.hexByte(0, '10');
  await h.status('Encrypted RTON bytes cannot be mapped');
  assert.deepEqual(await h.save('opaque-encrypted.rton'), invalidWrapper, 'a failed encrypted unwrap still permits exact opaque Save');
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  assert.deepEqual(await attempts(), before, 'an opaque wrapper is not decoded again by preferred conversion or automatic index');
  await h.assertPrefs('json', 'false');
}

async function invalidPreferences(page) {
  const h = await controls(page);
  await page.goto(url);
  await h.go('RTON Editor');
  await h.wrapIs(false);
  const binary = await h.blank('rton');
  assert.match(binary, /^untitled-\d+\.rton$/);
  await h.hexByte(0, '52');
  await h.closeClean(binary);

  const yaml = '# keep the source spelling\nmarker: "fallback_pref_marker"\n';
  await h.load('native.yaml', yaml);
  await h.editor.getByText(/fallback_pref_marker/).waitFor();
  assert.equal((await h.save('native.yaml')).toString(), yaml, 'an unknown mode preference leaves the original format and bytes unchanged');
  await h.assertPrefs('xml', 'invalid');
  await h.closeClean('native.yaml');
  await h.mode('json'); // no open document: selecting a preferred mode is still useful
  await h.assertPrefs('json', 'invalid');
  const preferred = await h.blank('json');
  await h.closeClean(preferred);
}

async function run(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    for (const [mode, wrap, verify] of [[legacyMode, legacyWrap, upgrade], ['xml', 'invalid', invalidPreferences]]) {
      const context = await browser.newContext({
        locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 }, acceptDownloads: true,
        storageState: { cookies: [], origins: [{ origin: new URL(url).origin, localStorage: keys.map((name, i) => ({ name, value: [mode, wrap][i] })) }] },
      });
      try {
        const page = await context.newPage();
        page.setDefaultTimeout(15_000);
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await verify(page);
        assert.deepEqual(errors, []);
      } finally {
        await context.close();
      }
    }
    console.log(`${engine.name()} RTON preferences: legacy seed/reload, retained Editor/wrap layout, independent exports, archive mode, blank modes, fallbacks and late-conversion edit guard passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  const engines = [chromium, webkit].filter(engine => !process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER);
  assert.ok(engines.length, 'NSH_TEST_BROWSER must be chromium or webkit');
  for (const engine of engines) await run(engine);
})().catch(error => { console.error(error); process.exitCode = 1; });
