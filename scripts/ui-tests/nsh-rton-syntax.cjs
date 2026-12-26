const assert = require('node:assert/strict');
const { createHash } = require('node:crypto');
const { chromium, webkit } = require('playwright');
const { withRtonDrawer } = require('./rton-mode.cjs');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const cases = [
  ['json', 'JSONCOLOR', '{"name": "JSONCOLOR", "number": 317159}'],
  ['yaml', 'YAMLCOLOR', 'name: "YAMLCOLOR"\nnumber: 317159'],
  ['toml', 'TOMLCOLOR', 'name = "TOMLCOLOR"\nnumber = 317159'],
];
const syntaxAsset = /^nsh-syntaxes\.[0-9a-f]{10}\.bin$/;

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
      await withRtonDrawer(page, mode => mode.getByText(format.toUpperCase(), { exact: true }).waitFor());
      await editor.click({ position: { x: 220, y: 13 } });
      await page.keyboard.insertText(source);
      await page.waitForFunction(({ id, marker }) => {
        const root = document.querySelector(`[data-testid="${id}"]`);
        if (!root) return false;
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
        let stringColor;
        let numberColor;
        for (let token = walker.nextNode(); token; token = walker.nextNode()) {
          if (token.data.includes(marker)) stringColor = getComputedStyle(token.parentElement).color;
          if (token.data.includes('317159')) numberColor = getComputedStyle(token.parentElement).color;
        }
        return stringColor && numberColor && stringColor !== numberColor;
      }, { id: await editor.getAttribute('data-testid'), marker });
    }
    assert.deepEqual(errors, [], 'no browser errors while loading and parsing Postcard grammar');
    assert.equal(grammar.length, 1, 'the three editors share one syntax bundle');
    const [response] = grammar;
    assert.ok(response.ok(), 'the syntax asset loaded successfully');
    const body = await response.body();
    assert.ok(body.subarray(0, 5).equals(Buffer.from('STPC\x01')), 'the bundle uses the Postcard dump format');
    const digest = createHash('sha256').update(body).digest('hex').slice(0, 10);
    assert.equal(response.url(), new URL(`nsh-syntaxes.${digest}.bin`, url).href,
      'the content-addressed grammar is served below the app base path');
    console.log(`${engine.name()}: RTON highlights JSON, YAML and TOML from the packaged Postcard grammar`);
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
