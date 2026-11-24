// Serve scripts/package-nsh-web.sh's output at UI_TEST_URL before running.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');

const base = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;

async function run(engine, launchOptions) {
  const browser = await engine.launch(launchOptions);
  const page = await browser.newPage({
    locale: 'zh-CN',
    colorScheme: 'dark',
    viewport: { width: 1440, height: 960 },
    acceptDownloads: true,
  });
  const errors = [];
  const workers = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('worker', worker => workers.push(worker.url()));
  page.setDefaultTimeout(20_000);
  try {
    await page.goto(base);
    const app = page.getByTestId('rton-workspace');
    const tool = () => page.getByTestId('toolkit-sidebar').getByRole('button', { name: 'RTON Editor', exact: true });
    const button = name => app.getByRole('button', { name, exact: true });
    const id = name => app.getByTestId(name);
    // The compact toolbar is a modal portalled outside the workspace.
    const panel = page.getByTestId('tool-drawer-panel').filter({ visible: true });
    const action = name => panel.getByTestId(name);
    const editor = () => app.locator('[data-testid^="rton-code-editor-"]:visible');
    await tool().click();
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-empty-dark.png`) });
    }
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    const shortcut = key => page.keyboard.press(`${mod}+${key}`);

    async function drawer(open) {
      if (await panel.isVisible() !== open) {
        await (open ? id('tool-drawer-handle') : action('tool-drawer-close')).click();
      }
      await panel.waitFor({ state: open ? 'visible' : 'hidden' });
    }
    async function pick(name, data) {
      const empty = id('rton-open-empty');
      const emptyVisible = await empty.isVisible();
      if (!emptyVisible) await drawer(true);
      const choosing = page.waitForEvent('filechooser');
      await (emptyVisible ? empty : action('rton-open')).click();
      await (await choosing).setFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(data) });
      await id('rton-files').getByRole('button', { name, exact: true }).click();
      await app.getByRole('tab', { name, exact: true }).waitFor();
      await id('rton-close-files').click();
    }
    async function download(control, expectedName) {
      const pending = page.waitForEvent('download');
      await control.click();
      const result = await pending;
      assert.equal(result.suggestedFilename(), expectedName);
      return readFile(await result.path());
    }
    async function save(name) {
      if (!(await action('rton-save').isVisible())) await drawer(true);
      const result = await download(action('rton-save'), name);
      await drawer(false);
      return result;
    }
    async function toggle(name) {
      if (!(await action(name).isVisible())) await drawer(true);
      await action(name).click();
      await drawer(false);
    }
    async function clickLineEnd() {
      await editor().click({ position: { x: 240, y: 13 } });
    }
    async function pointIn(text, column) {
      return editor().getByText(text, { exact: true }).first().evaluate((el, column) => {
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
        for (let node = walker.nextNode(); node; node = walker.nextNode()) {
          if (column >= node.length) {
            column -= node.length;
            continue;
          }
          const range = document.createRange();
          range.setStart(node, column);
          range.setEnd(node, column + 1);
          const rect = range.getBoundingClientRect();
          // Use the left half of the glyph, not the subpixel boundary
          // between glyphs (WebKit rounds those boundaries differently).
          return { x: rect.left + rect.width * 0.30, y: rect.top + rect.height / 2 };
        }
        throw new Error('Could not locate a text column');
      }, column);
    }

    await pick('typing.yaml', 'abcdef');
    await clickLineEnd();
    const tail = '0123456789'.repeat(20);
    await page.keyboard.type(tail);
    assert.equal((await save('typing.yaml')).toString(), 'abcdef' + tail, 'continuous typing retains order');
    await clickLineEnd();
    await shortcut('a');
    await page.keyboard.insertText('abcdef');
    const start = await pointIn('abcdef', 1);
    const end = await pointIn('abcdef', 4);
    await page.mouse.click(start.x, start.y);
    await drawer(true);
    assert.match((await id('rton-caret').innerText()).replace(/[\u2066-\u2069]/g, ''), /第 1 行，第 2 列/);
    await drawer(false);
    await page.mouse.move(start.x, start.y);
    await page.mouse.down();
    await page.mouse.move(end.x, end.y, { steps: 8 });
    await page.mouse.up();
    await page.keyboard.insertText('X');
    assert.equal((await save('typing.yaml')).toString(), 'aXef', 'drag selects exact columns');

    await clickLineEnd();
    if (engine === chromium) {
      const cdp = await page.context().newCDPSession(page);
      try {
        await cdp.send('Input.imeSetComposition', { text: 'zhongwen', selectionStart: 8, selectionEnd: 8 });
        await cdp.send('Input.imeSetComposition', { text: '中文', selectionStart: 2, selectionEnd: 2 });
        await cdp.send('Input.insertText', { text: '中文😀' });
      } finally {
        await cdp.detach();
      }
    } else {
      await page.keyboard.insertText('中文😀');
    }
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.insertText('!');
    assert.equal((await save('typing.yaml')).toString(), 'aXef中文!😀', 'IME/Unicode commits at the caret');

    // Tab and tool navigation must never unmount the built-in Editor.
    const firstEditor = await editor().elementHandle();
    await id('rton-new').click();
    await app.getByRole('button', { name: /新建空白.*JSON.*文件/ }).click();
    await app.getByRole('tab', { name: 'untitled-2.json', exact: true }).waitFor();
    await app.getByRole('tab', { name: 'typing.yaml', exact: true }).click();
    assert.equal(await firstEditor.evaluate(el => el.isConnected), true);
    await page.getByTestId('toolkit-home').click();
    await page.getByTestId('toolkit-nav-toggle').click();
    await tool().click();
    assert.equal(await firstEditor.evaluate(el => el.isConnected), true);
    await clickLineEnd();
    await shortcut('z');
    assert.equal((await save('typing.yaml')).toString(), 'aXef中文😀', 'undo survives navigating');
    await clickLineEnd();
    await shortcut('Shift+z');
    assert.equal((await save('typing.yaml')).toString(), 'aXef中文!😀');

    await clickLineEnd();
    await page.keyboard.insertText('待保存');
    await button('关闭标签 typing.yaml').click();
    await page.getByText('放弃未保存的更改？', { exact: true }).waitFor();
    await page.getByRole('button', { name: '取消', exact: true }).click();
    await app.getByRole('tab', { name: 'typing.yaml', exact: true }).waitFor();

    // Exercise a real conversion in the existing Wasm worker, then open the
    // produced file as binary and switch back to its structured representation.
    const value = { name: '向日葵', levels: [1, 2, 3] };
    await pick('roundtrip.json', JSON.stringify(value, null, 2));
    await drawer(true);
    const binary = await download(action('rton-export-binary'), 'roundtrip.rton');
    await drawer(false);
    assert.equal(binary.subarray(0, 4).toString(), 'RTON');
    await pick('roundtrip.rton', binary);
    await id('rton-hex').waitFor();
    assert.deepEqual(await save('roundtrip.rton'), binary, 'unedited RTON saves exact bytes');
    await toggle('rton-mode-json');
    await editor().waitFor();
    assert.deepEqual(JSON.parse((await save('roundtrip.json')).toString()), value);
    assert.ok(workers.some(url => url.endsWith('/assets/rton/worker/rton-worker-runtime.js')));
    if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-loaded-dark.png`) });

    // A long, valid YAML document with both a soft-wrapped first line and a
    // target far outside the initial viewport. Save verifies the entire file.
    const long = '# ' + '首行 abcdef '.repeat(180) + '\n' +
      ('# ' + 'x'.repeat(94) + '\n').repeat(100_000) + 'tail: TARGETTAIL987654\n';
    const openAt = Date.now();
    await pick('long.yaml', long);
    await editor().waitFor();
    assert.ok(await editor().locator('*').count() < 1500, 'NSH virtualizes offscreen text');
    await toggle('rton-wrap');
    await page.setViewportSize({ width: 390, height: 844 });
    await drawer(true);
    await action('rton-find').click();
    await panel.waitFor({ state: 'hidden' });
    const find = id('rton-find-bar').getByRole('textbox', { name: '查找', exact: true });
    await find.fill('TARGETTAIL987654');
    await button('下一个').click();
    await page.keyboard.insertText('中文🙂');
    const changed = Buffer.from(long.replace('TARGETTAIL987654', '中文🙂'));
    assert.deepEqual(await save('long.yaml'), changed, 'wrapped large file edits and saves at the found selection');
    if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-long-dark-390.png`) });
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: NSH Editor input, drag, history, exact save, Worker round trip and ${Buffer.byteLength(long)} B soft-wrapped document in ${Date.now() - openAt} ms`);
  } catch (error) {
    console.error('RTON PAGE:', (await page.locator('body').innerText().catch(() => '')).slice(0, 1600));
    if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-failure.png`) }).catch(() => {});
    throw error;
  } finally {
    await browser.close();
  }
}

(async () => {
  const selected = process.env.NSH_TEST_ENGINE;
  const channel = process.env.PLAYWRIGHT_CHROMIUM_CHANNEL;
  if (!selected || selected === 'chromium') await run(chromium, channel ? { channel } : {});
  if (!selected || selected === 'webkit') await run(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
