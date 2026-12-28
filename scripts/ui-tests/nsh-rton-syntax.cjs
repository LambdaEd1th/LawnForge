const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { chromium, webkit } = require('playwright');
const { activeRtonMode } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const cases = [
  ['json', 'JSONCOLOR', '{"JSONKEY": "JSONCOLOR", "number": 317159,\n  "DRAFT"\n'],
  ['yaml', 'YAMLCOLOR', 'name: "YAMLCOLOR"\nnumber: 317159'],
  ['toml', 'TOMLCOLOR', 'name = "TOMLCOLOR"\nnumber = 317159'],
];
const syntaxAsset = /^nsh-syntaxes\.[0-9a-f]{10}\.bin$/;

async function tokenColors(page, editor, marker, previous = {}) {
  const result = await page.waitForFunction(({ id, marker, previous }) => {
    const root = document.querySelector(`[data-testid="${id}"]`);
    if (!root) return false;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const colors = {};
    for (let token = walker.nextNode(); token; token = walker.nextNode()) {
      if (token.data.includes(marker)) colors.value = getComputedStyle(token.parentElement).color;
      if (token.data.includes('317159')) colors.number = getComputedStyle(token.parentElement).color;
      if (token.data.includes('JSONKEY')) colors.key = getComputedStyle(token.parentElement).color;
    }
    if (!colors.value || !colors.number || colors.value === colors.number) return false;
    if (Object.keys(previous).some(key => previous[key] === colors[key])) return false;
    return colors;
  }, { id: await editor.getAttribute('data-testid'), marker, previous });
  const colors = await result.jsonValue();
  await result.dispose();
  return colors;
}

function assertJsonColors({ key, value, number }, theme) {
  assert.ok(key, `JSON key rendered in ${theme} mode`);
  assert.notEqual(key, value, `JSON key and string value differ in ${theme} mode`);
  assert.notEqual(key, number, `JSON key and number differ in ${theme} mode`);
}

async function check(engine) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ locale: 'en-US', colorScheme: 'dark', viewport: { width: 1440, height: 960 } });
    page.setDefaultTimeout(20_000);
    const errors = [];
    const grammar = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('response', response => {
      if (syntaxAsset.test(new URL(response.url()).pathname.split('/').pop())) grammar.push(response);
    });
    await page.goto(url);
    const nav = page.getByTestId('lawnforge-nav-toggle');
    if (await nav.getAttribute('aria-expanded') === 'false') await nav.click();
    await page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true }).click();
    const workspace = page.getByTestId('rton-workspace');
    const editor = workspace.locator('[data-testid^="rton-code-editor-"]:visible');
    for (const [format, marker, source] of cases) {
      await workspace.getByTestId('rton-new-menu').click();
      await page.getByTestId(`rton-new-${format}`).click();
      await activeRtonMode(page, format);
      await editor.click({ position: { x: 220, y: 13 } });
      await page.keyboard.insertText(source);
      const colors = await tokenColors(page, editor, marker);
      if (format === 'json') {
        assertJsonColors(colors, 'dark');
        // Typing a colon on a later line must recolor the preceding string.
        const draft = await tokenColors(page, editor, 'DRAFT');
        assert.equal(draft.value, colors.value);
        await page.keyboard.insertText(': true}');
        const named = await tokenColors(page, editor, 'DRAFT', { value: draft.value });
        assert.equal(named.value, colors.key);
        await page.emulateMedia({ colorScheme: 'light' });
        assertJsonColors(await tokenColors(page, editor, marker, colors), 'light');
      }
    }
    assert.deepEqual(errors, [], 'no browser errors while loading and parsing the syntax bundle');
    assert.equal(grammar.length, 1, 'YAML and TOML share one syntax bundle');
    const [response] = grammar;
    assert.ok(response.ok(), 'the syntax asset loaded successfully');
    const body = await response.body();
    assert.ok(body.length > 0, 'the syntax bundle is nonempty');
    const digest = createHash('sha256').update(body).digest('hex').slice(0, 10);
    assert.equal(response.url(), new URL(`nsh-syntaxes.${digest}.bin`, url).href,
      'the content-addressed grammar is served below the app base path');
    console.log(`${engine.name()}: distinct JSON key and value colors in both themes, shared YAML/TOML grammar`);
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || process.env.NSH_TEST_BROWSER === engine.name()) await check(engine);
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
