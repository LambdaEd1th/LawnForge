// Cover global workflows across real workspaces, including picker and drag handles.
const assert = require('node:assert/strict');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { dropFiles, loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');
const { closeRtonFiles } = require('./rton-mode.cjs');
const { assertInputContrast } = require('./input-contrast.cjs');

const file = (name, text) => ({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(text) });

async function pickFiles(page, trigger, files) {
  const pending = page.waitForEvent('filechooser');
  await trigger.click();
  const choice = await pending;
  assert.ok(choice.isMultiple());
  await choice.setFiles(files);
}

async function session(page) {
  const id = name => page.getByTestId(name);
  const shell = name => id('lawnforge-' + name);
  const query = shell('sheet-filter').locator('input');
  const mod = (await shell('search-open').textContent()).includes('⌘') ? 'Meta' : 'Control';
  const key = value => page.keyboard.press(value);

  const picking = page.waitForEvent('filechooser');
  await key(mod + '+o');
  const cancelled = await picking;
  assert.ok(cancelled.isMultiple());
  await cancelled.setFiles([]);
  await shell('new-file').click();
  await assertInputContrast(query);
  await query.fill('rton');
  await key('ArrowDown');
  await shell('create-yaml').and(page.locator('[aria-selected=true]')).waitFor();
  await key('Enter');
  const editor = id('rton-code-editor-1');
  await editor.waitFor();
  await page.keyboard.insertText('sprout');
  await editor.getByText('sprout', { exact: true }).waitFor();
  const original = await editor.elementHandle();

  // The editor has a Delete Line shortcut. Switching files must leave the
  // buffer intact and return the caret to the editor when cancelled.
  await key(mod + '+Shift+p');
  const sheet = shell('documents-sheet');
  await sheet.waitFor();
  await assertInputContrast(query);
  const first = shell('document-rton-1');
  await first.getByText(/Modified/).waitFor();
  await key('Escape');
  await sheet.waitFor({ state: 'hidden' });
  await page.keyboard.insertText('s');
  await editor.getByText('sprouts', { exact: true }).waitFor();
  await shell('quick-new').click();
  await shell('create-json').click();
  await id('rton-code-editor-2').waitFor();
  await shell('home').click();
  await shell('continue-rton-2').waitFor();
  const current = page.locator('[data-testid^="lawnforge-continue-"]');
  assert.deepEqual(await current.evaluateAll(nodes => nodes.map(el => el.dataset.testid)),
    ['lawnforge-continue-rton-2', 'lawnforge-continue-rton-1']);

  await shell('new-file').click();
  await shell('create-trail').click();
  await id('particle-workspace').getByRole('tab', { name: 'untitled.trail.xml' }).waitFor();
  await shell('recent-rton').click();
  await id('rton-code-editor-2').waitFor();
  await shell('recent-particle').click();
  await id('particle-workspace').getByRole('tab', { name: 'untitled.trail.xml' }).waitFor();
  await shell('switch-files').click();
  await query.fill('not-a-real-file');
  await sheet.getByText('No matches', { exact: true }).waitFor();
  await key('Enter');
  assert.ok(await sheet.isVisible());
  await query.fill('yaml');
  await first.waitFor();
  await key('Enter');
  await editor.getByText('sprouts', { exact: true }).waitFor();
  assert.ok(await original.evaluate(el => el.isConnected), 'cross-tool navigation preserves the original editor');
  await key(mod + '+z');
  await editor.getByText('sprouts', { exact: true }).waitFor({ state: 'hidden' });
  await key(mod + '+Shift+z');
  await editor.getByText('sprouts', { exact: true }).waitFor();

  await shell('home').click();
  await pickFiles(page, shell('open-files'), [file('mapped.json', '{"test":true}')]);
  await shell('open-with-sheet').waitFor();
  assert.equal(await shell('sheet-options').getByRole('option').first().getAttribute('data-testid'),
    'lawnforge-open-with-rton');
  await key('Escape');
  await shell('open-with-sheet').waitFor({ state: 'hidden' });
  await dropFiles(page, shell('dashboard'), [file('rose.json', '{"petals":24}')]);
  await shell('open-with-sheet').getByText('rose.json', { exact: true }).waitFor();
  await query.fill('rton');
  await key('Enter');
  await id('rton-code-editor-3').waitFor();
  await id('rton-tab-3').getByText('rose.json', { exact: true }).waitFor();
  assert.equal(await id('rton-files').isVisible(), false, 'a single item opens directly');
  await id('rton-toggle-files').click();
  await id('rton-files').getByText('rose.json', { exact: true }).waitFor();
  await closeRtonFiles(page);

  await pickFiles(page, shell('quick-open'), ['split.001', 'split.dz'].map(name => join(process.env.NSH_ARCHIVE_FIXTURE_DIR, name)));
  const dzip = id('dzip-workspace');
  await dzip.getByRole('tab', { name: 'split.dz', exact: true }).waitFor();
  await dzip.getByTestId('archive-quick-properties').click();
  const settings = dzip.getByTestId('archive-settings-panel');
  await settings.waitFor();
  await settings.getByRole('textbox').first().focus();
  await key('Escape');
  await settings.waitFor({ state: 'hidden' });
  await dzip.getByTestId('archive-inspector').waitFor();

  await shell('home').click();
  await page.setViewportSize({ width: 320, height: 640 });
  await dropFiles(page, shell('dashboard'), [file('note.unknown', 'data'), file('sample.rton', 'x')]);
  const prompt = shell('open-with-sheet');
  await prompt.getByText(/note.unknown.*\+1/).waitFor();
  const box = await prompt.boundingBox();
  assert.ok(box.x >= 0 && box.y >= 0 && box.x + box.width <= 320 && box.y + box.height <= 640);
  await shell('sheet-close').click();
  await shell('nav-toggle').click();
  await shell('nav-newton').getByText('NEWTON Manifest', { exact: true }).waitFor();
  await key('Escape');
  await shell('nav-toggle').and(page.locator('[aria-expanded=false]')).waitFor();
  await shell('switch-files').click();
  await query.fill('yaml');
  await first.click();
  await editor.getByText('sprouts', { exact: true }).waitFor();
  await page.reload();
  await shell('welcome').waitFor();
  assert.equal(await shell('sessions').count(), 0, 'a reload does not restore sensitive file metadata');
}

// Tab IDs are local to a tool. Keep a document in every workspace to catch
// collisions and make sure that returning to one never reimports the file.
async function switchAcrossTools(page) {
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT);
  // A .txt file would route directly to Compiled Text. Exercise Open with
  // for an unwrapped SMF payload whose type cannot be inferred from its name.
  const smf = fixtures.get('smf');
  smf.name = 'sample.raw';
  smf.files[0].name = smf.name;
  const id = name => page.getByTestId(name);
  const shell = name => id('lawnforge-' + name);
  const options = shell('sheet-options').getByRole('option');
  const documents = [];
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.reload();
  for (const [slug, { files, testId, name }] of fixtures) {
    await shell('dashboard').waitFor();
    if (documents.length % 2) await pickFiles(page, shell('open-files'), files);
    else await dropFiles(page, shell('dashboard'), files);
    if (['smf', 'crypt-data', 'rton'].includes(slug)) {
      await shell('open-with-' + slug).click();
    }
    const workspace = id(testId);
    await workspace.getByRole('tab', { name, exact: true })
      .or(workspace.getByText(name, { exact: true }).and(page.locator(':visible'))).first().waitFor();
    await shell('home').click();
    await shell('switch-files').click();
    await options.nth(documents.length).waitFor();
    const key = await options.first().getAttribute('data-testid');
    assert.match(key, new RegExp('^lawnforge-document-' + slug + '-[0-9]+$'));
    documents.push({ key, testId });
    await page.keyboard.press('Escape');
    await shell('documents-sheet').waitFor({ state: 'hidden' });
  }
  await shell('switch-files').click();
  for (const { key, testId } of documents.reverse()) {
    await id(key).click();
    await id(testId).waitFor();
    await shell('switch-files').click();
    await shell('documents-sheet').waitFor();
    assert.equal(await options.count(), fixtures.size);
  }
}

async function views(page) {
  const panels = {
    smf: ['smf-settings', 'smf-preview'],
    'compiled-text': ['compiled-editor-card', 'compiled-settings'],
    'crypt-data': ['crypt-settings', 'crypt-preview'],
    particle: ['particle-main-grid', 'particle-source'],
    reanim: ['reanim-main-grid', 'reanim-source'],
    wem: ['wem-player', 'wem-converter'],
  };
  const id = name => page.getByTestId(name);
  const fixtures = await loadedFixtures(process.env.NSH_FIXTURE_ROOT);
  for (const [slug, pair] of Object.entries(panels)) {
    const toggle = id('lawnforge-nav-toggle');
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('lawnforge-nav-' + slug).click();
    const input = fixtures.get(slug);
    await openLoadedFixture(page, false, slug, input);
    const workspace = id(input.testId);
    const gear = await id('lawnforge-settings-open').boundingBox();
    assert.ok(gear.x + gear.width <= 320, slug + ' keeps settings on screen');
    const [left, right] = pair.map(name => workspace.getByTestId(name));
    const refs = await Promise.all([left.elementHandle(), right.elementHandle()]);
    for (const mode of ['primary', 'secondary', 'all']) {
      const button = workspace.getByTestId('workspace-view-' + mode);
      await button.click();
      await button.and(page.locator('[aria-pressed=true]')).waitFor();
      await left.waitFor({ state: mode === 'secondary' ? 'hidden' : 'visible' });
      await right.waitFor({ state: mode === 'primary' ? 'hidden' : 'visible' });
      if (slug === 'wem' && mode === 'secondary') {
        const metadata = workspace.getByTestId('wem-source');
        assert.ok(!await metadata.isVisible(), 'only conversion controls occupy the phone view');
        await page.setViewportSize({ width: 1440, height: 960 });
        await metadata.waitFor();
        const source = await metadata.boundingBox();
        const target = await right.boundingBox();
        assert.ok(target.x + target.width < source.x, 'audio conversion compares the source and target side by side');
        assert.ok(target.width < 560, 'converter controls stay within reach on a large screen');
      }
      for (const ref of refs) assert.ok(await ref.evaluate(el => el.isConnected), slug + ' keeps its panels mounted');
    }
  }
}

async function check(engine) {
  const options = engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {};
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, locale: 'en-US', reducedMotion: 'reduce',
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(12000);
    await page.goto(process.env.UI_TEST_URL);
    await page.getByTestId('lawnforge-welcome').waitFor();
    await session(page);
    await views(page);
    await switchAcrossTools(page);
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'global file actions, keyboard, editor state and compact workspaces passed');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
