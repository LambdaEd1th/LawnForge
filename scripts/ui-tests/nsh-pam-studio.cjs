// Check the clip browser, stage, inspector and quick export on a shared PAM.
const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { chromium, webkit } = require('playwright');
const { chromiumGpuOptions } = require('./web-test-config.cjs');
const { loadedFixtures, openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

async function check(engine, fixture) {
  const browser = await engine.launch(engine === chromium ? chromiumGpuOptions() : {});
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: 'en-US',
      colorScheme: 'dark', reducedMotion: 'reduce', acceptDownloads: true });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(15_000);
    const id = name => page.getByTestId('pam-' + name);
    const input = name => id(name).getByRole('textbox');
    const visible = name => id(name).waitFor();
    const hidden = name => id(name).waitFor({ state: 'hidden' });
    const active = name => id(name).and(page.locator('[aria-pressed="true"]')).waitFor();
    const press = name => id(name).click();
    const count = n => id('frame-number').getByText(n, { exact: true }).waitFor();
    const stage = () => id('stage').boundingBox();
    const canvas = id('stage').locator('canvas[data-renderer="pam-wgpu"]');
    await page.goto(process.env.UI_TEST_URL || 'http://127.0.0.1:8099/');
    const nav = page.getByTestId('lawnforge-nav-toggle');
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await page.getByTestId('lawnforge-nav-pam').click();
    await openLoadedFixture(page, false, 'pam', fixture);
    await active('scene-main');
    const renderer = await canvas.elementHandle();
    await count('1/165');
    await input('clip-query').fill('Sunflower_Face');
    const face = id('scene-list').getByRole('button', { name: 'sunflower_face', exact: true });
    await face.click();
    await count('1/1');
    await input('clip-query').fill('');
    await press('scene-main');
    await count('1/165');
    await input('clip-query').fill('Sunflower_Face');
    await press('clip-labels');
    await press('scene-range-1');
    await count('61/165');
    assert.equal(await input('frame-range-begin').inputValue(), '60');
    assert.equal(await input('frame-range-end').inputValue(), '119');
    await press('scene-all');
    await count('1/165');
    await press('duplicate-frame');
    await count('2/166');
    await visible('frame-keyframe-2');
    await press('undo');
    await count('2/165');
    await press('fields-instance');
    await visible('instance-select');
    await hidden('document-fps');
    await press('fields-frame');
    await hidden('instance-select');
    await press('frame-source-toggle');
    await input('frame-source-input').fill('{"label":"pending"}');
    await press('fields-instance');
    await press('fields-frame');
    assert.equal(await input('frame-source-input').inputValue(), '{"label":"pending"}', 'changing groups keeps the draft');
    const before = await stage();
    await press('focus-stage');
    await hidden('properties-panel');
    await hidden('timeline');
    await visible('play');
    const expanded = await stage();
    assert.ok(expanded.width > before.width && expanded.height > before.height, 'focus expands the real stage');
    await press('stage-zoom-in');
    await id('zoom-percentage').getByText('125%', { exact: true }).waitFor();
    await press('stage-fit');
    await id('zoom-percentage').getByText('100%', { exact: true }).waitFor();
    await press('focus-stage');
    await visible('properties-panel');
    await active('clip-labels');
    await visible('scene-range-1');
    await active('fields-frame');
    assert.equal(await input('frame-source-input').inputValue(), '{"label":"pending"}', 'view controls keep the draft');
    assert.ok(await canvas.evaluate((current, original) => current === original, renderer), 'one WGPU canvas across focus changes');
    await press('render-menu');
    await press('render-scale');
    await page.getByRole('option', { name: '2x', exact: true }).click();
    await visible('render-png');
    assert.equal(await input('render-width').inputValue(), '780');
    const pending = page.waitForEvent('download');
    await press('render-png');
    const file = await pending;
    const image = await readFile(await file.path());
    assert.deepEqual([image.readUInt32BE(16), image.readUInt32BE(20)], [780, 780]);
    await hidden('render-options');
    await page.setViewportSize({ width: 390, height: 844 });
    await visible('choose-clip');
    await press('properties-toggle');
    await active('fields-frame');
    assert.equal(await input('frame-source-input').inputValue(), '{"label":"pending"}', 'the phone inspector restores the draft');
    await press('close-properties');
    await press('choose-clip');
    await active('clip-labels');
    await press('clip-list');
    assert.equal(await input('clip-query').inputValue(), 'Sunflower_Face', 'the clip picker shares the desktop filter');
    await face.waitFor();
    await hidden('scene-main');
    await press('clip-labels');
    await press('scene-range-0');
    await hidden('scenes');
    assert.equal(await input('frame-range-end').inputValue(), '59');
    const save = await id('save').boundingBox();
    assert.ok(save.x + save.width <= 384, 'phone keeps Save fully inside its toolbar');
    await page.setViewportSize({ width: 320, height: 568 });
    await visible('show-timeline');
    assert.ok((await stage()).height >= 160, 'the frame rail leaves room to view the animation');
    await press('show-timeline');
    await visible('floating-timeline');
    const rail = await id('floating-timeline').boundingBox();
    assert.ok(rail.x >= 0 && rail.x + rail.width <= 320, 'the full frame rail fits on a phone');
    await press('duplicate-frame');
    await count('2/166');
    await page.keyboard.press('Escape');
    await hidden('floating-timeline');
    await press('undo');
    await count('2/165');
    await page.setViewportSize({ width: 844, height: 390 });
    await hidden('editor-toolbar');
    await id('preview-document').getByText('SUNFLOWER.PAM', { exact: true }).waitFor();
    await visible('focus-stage');
    assert.ok((await stage()).height >= 200, 'landscape allocates the short window to the stage');
    await id('choose-clip').click({ trial: true });
    const heading = await id('stage-heading').boundingBox();
    assert.ok(heading.y + heading.height < (await stage()).y + 36, 'the canvas boundary is unobstructed');
    await press('focus-stage');
    await visible('editor-toolbar');
    await visible('play');
    await page.setViewportSize({ width: 568, height: 320 });
    await press('show-timeline');
    await visible('duplicate-frame');
    await page.keyboard.press('Escape');
    await hidden('floating-timeline');
    const strip = id('tab-strip');
    const lane = await strip.getByRole('tablist').boundingBox();
    const close = await strip.getByTestId('document-tab-close').boundingBox();
    assert.ok(close.x + close.width <= lane.x + lane.width + 1, 'even the landscape tab can be closed');
    // Returning to desktop can restore the navigation drawer. Leave room
    // for the clip browser to dock even with that drawer expanded.
    await page.setViewportSize({ width: 1600, height: 960 });
    await hidden('show-timeline');
    await visible('timeline');
    await count('2/165');
    await active('clip-labels');
    await active('fields-frame');
    const next = 'short.pam.json';
    await openLoadedFixture(page, false, 'pam', {
      ...fixture, name: next, files: [{ name: next, mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({
        version: 6, frame_rate: 30, position: [0, 0], size: [100, 100], image: [], sprite: [],
        main_sprite: { name: 'main', frame_rate: 30, work_area: [0, 1], frame: [{}] },
      })) }],
    });
    await count('1/1');
    await active('fields-all');
    await active('clip-list');
    assert.equal(await input('clip-query').inputValue(), '', 'a new document starts with its own filter');
    await id('tab-strip').getByRole('tab', { name: fixture.name, exact: true }).click();
    await active('clip-labels');
    await active('fields-frame');
    await press('clip-list');
    assert.equal(await input('clip-query').inputValue(), 'Sunflower_Face', 'a tab remembers its filter');
    await face.waitFor();
    if (!await input('frame-source-input').isVisible()) await press('frame-source-toggle');
    assert.notEqual(await input('frame-source-input').inputValue(), '{"label":"pending"}', 'a frame change clears the old draft');
    assert.deepEqual(errors, []);
    console.log(engine.name() + ': per-tab clips, label ranges, responsive drafts, duplicate/undo, focus and 2x PNG passed');
  } finally {
    await browser.close();
  }
}

(async () => {
  const fixture = (await loadedFixtures(process.env.NSH_FIXTURE_ROOT || 'target')).get('pam');
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine, fixture);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
