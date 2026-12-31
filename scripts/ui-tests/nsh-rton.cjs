// Serve scripts/package-nsh-web.sh's output at UI_TEST_URL before running.
const assert = require('node:assert/strict');
const { mkdir, readFile } = require('node:fs/promises');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { activeRtonMode, selectRtonMode, rtonPicker, openRtonFile } = require('./rton-mode.cjs');
const { checkFindLayout } = require('./rton-find-layout.cjs');
const { hexAddress, hexByteSelector } = require('./rton-hex-selectors.cjs');

const base = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const screenshots = process.env.NSH_SCREENSHOT_DIR;

async function run(engine, launchOptions) {
  const browser = await engine.launch(launchOptions);
  const page = await browser.newPage({
    locale: 'zh-CN',
    colorScheme: 'dark',
    // Measure the final docked and compact layouts with the rail at rest.
    reducedMotion: 'reduce',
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
    const tool = () => page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'RTON Editor', exact: true });
    const button = name => app.getByRole('button', { name, exact: true });
    const id = name => app.getByTestId(name);
    const editor = () => app.locator('[data-testid^="rton-code-editor-"]:visible');
    await tool().click();
    const rail = id('rton-tab-strip');
    await id('rton-open-empty').waitFor();
    assert.equal(await rail.count(), 0, 'no tab chrome before a document is opened');
    const oneFormatStrip = async () => {
      const formats = id('rton-format-strip');
      await formats.waitFor();
      assert.equal(await formats.count(), 1);
      assert.equal(await rail.getByTestId('rton-format-strip').count(), 0);
      assert.equal(await formats.getByRole('button').count(), 4);
      assert.equal(await formats.getByRole('button', { pressed: true }).count(), 1);
    };
    await oneFormatStrip();
    await activeRtonMode(page, 'rton');
    assert.equal(await id('rton-toggle-wrap').count(), 1);
    assert.equal(await id('rton-quick-save').count(), 0);
    assert.equal(await id('rton-export-menu').count(), 0);
    if (screenshots) {
      await mkdir(screenshots, { recursive: true });
      await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-empty-dark.png`) });
    }
    const mod = await page.evaluate(() => /Mac/.test(navigator.platform) ? 'Meta' : 'Control');
    const shortcut = key => page.keyboard.press(`${mod}+${key}`);

    async function pick(name, data) {
      const picker = await rtonPicker(page);
      const choosing = page.waitForEvent('filechooser');
      await picker.click();
      await (await choosing).setFiles({ name, mimeType: 'application/octet-stream', buffer: Buffer.from(data) });
      await openRtonFile(page, name);
      await app.getByRole('tab', { name, exact: true }).waitFor();
    }
    async function download(control, expectedName) {
      const pending = page.waitForEvent('download');
      await control.click();
      const result = await pending;
      assert.equal(result.suggestedFilename(), expectedName);
      return readFile(await result.path());
    }
    async function save(name) {
      return download(id('rton-quick-save'), name);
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
    // Replacing the long scrolled line paints the short text immediately.
    // In WebKit the paint layer can still have the old scroll offset for a
    // frame even after the input row and native scrollLeft are back at zero.
    await page.waitForFunction(() => {
      const frame = [...document.querySelectorAll('[data-testid^="rton-code-editor-"]')]
        .find(el => el.getBoundingClientRect().width > 0);
      const scroller = frame?.querySelector('.nsh-scroll.nsh-ox');
      if (!scroller || scroller.scrollLeft !== 0) return false;
      const walker = document.createTreeWalker(frame, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        if (node.textContent !== 'abcdef') continue;
        const range = document.createRange();
        range.setStart(node, 0);
        range.setEnd(node, 1);
        const glyph = range.getBoundingClientRect();
        if (glyph.width === 0) continue;
        const row = document.elementFromPoint(glyph.right + glyph.width / 3, glyph.y + glyph.height / 2)
          ?.closest('.nsh-press');
        if (row && Math.abs(row.getBoundingClientRect().x - glyph.x) <= 1) return true;
      }
      return false;
    });
    const start = await pointIn('abcdef', 1);
    const end = await pointIn('abcdef', 4);
    await page.mouse.click(start.x, start.y);
    // WebKit can report the native selection one frame before the status updates.
    await page.waitForFunction(() => {
      const caret = document.querySelector('[data-testid="rton-live-position"]');
      return /第 1 行，第 2 列/.test(caret?.textContent.replace(/[\u2066-\u2069]/g, '') ?? '');
    });
    // Drag back from a different glyph so the initial caret click cannot
    // turn into a word-selecting double click on the same glyph.
    await page.mouse.move(end.x, end.y);
    await page.mouse.down();
    await page.mouse.move(start.x, start.y, { steps: 8 });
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
    await id('rton-new-menu').click();
    await page.getByRole('menuitem', { name: /新建空白.*JSON.*文件/ }).click();
    await app.getByRole('tab', { name: 'untitled-2.json', exact: true }).waitFor();
    await app.getByRole('tab', { name: 'typing.yaml', exact: true }).click();
    assert.equal(await firstEditor.evaluate(el => el.isConnected), true);
    await page.getByTestId('lawnforge-home').click();
    await page.getByTestId('lawnforge-nav-toggle').click();
    await tool().click();
    assert.equal(await firstEditor.evaluate(el => el.isConnected), true);
    await clickLineEnd();
    await shortcut('z');
    assert.equal((await save('typing.yaml')).toString(), 'aXef中文😀', 'undo survives navigating');
    await clickLineEnd();
    await shortcut('Shift+z');
    assert.equal((await save('typing.yaml')).toString(), 'aXef中文!😀');

    // Use a memory-backed Clipboard API in both engines; drive the actual
    // NSH menu, editor selection, edits and undo through mouse/keyboard.
    await page.evaluate(() => {
      let clipboard = '';
      const exec = document.execCommand;
      document.execCommand = function(command, ...args) {
        return command === 'copy' ? false : exec.call(this, command, ...args);
      };
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: {
          writeText: async text => { clipboard = text; },
          readText: async () => clipboard,
        },
      });
    });
    const copy = page.getByRole('menuitem', { name: '复制', exact: true });
    const cut = page.getByRole('menuitem', { name: '剪切', exact: true });
    const paste = page.getByRole('menuitem', { name: '粘贴', exact: true });
    const selectAll = page.getByRole('menuitem', { name: '全选', exact: true });
    async function textContextMenu() {
      await editor().click({ button: 'right', position: { x: 220, y: 13 } });
      await paste.waitFor();
    }
    const original = 'aXef中文!😀';
    await clickLineEnd();
    await textContextMenu();
    assert.equal(await copy.getAttribute('aria-disabled'), 'true');
    assert.equal(await cut.getAttribute('aria-disabled'), 'true');
    await page.keyboard.press('Escape');
    await paste.waitFor({ state: 'hidden' });
    await textContextMenu();
    await selectAll.click();
    await paste.waitFor({ state: 'hidden' });
    await textContextMenu();
    assert.notEqual(await copy.getAttribute('aria-disabled'), 'true');
    assert.notEqual(await cut.getAttribute('aria-disabled'), 'true');
    await copy.click();
    await page.waitForFunction(async text => await navigator.clipboard.readText() === text, original);
    await page.evaluate(() => navigator.clipboard.writeText(''));
    await textContextMenu();
    await cut.click();
    await page.waitForFunction(async text => await navigator.clipboard.readText() === text, original);
    await editor().getByText(original, { exact: true }).waitFor({ state: 'hidden' });
    await shortcut('z');
    await editor().getByText(original, { exact: true }).waitFor();
    await textContextMenu();
    await selectAll.click();
    await paste.waitFor({ state: 'hidden' });
    await page.evaluate(() => navigator.clipboard.writeText('粘贴🌻'));
    await textContextMenu();
    await paste.click();
    await editor().getByText('粘贴🌻', { exact: true }).waitFor();
    await shortcut('z');
    assert.equal((await save('typing.yaml')).toString(), original, 'context menu cut/paste preserves native undo and exact save');

    await clickLineEnd();
    await page.keyboard.insertText('待保存');
    await button('关闭标签 typing.yaml').click();
    await page.getByText('放弃未保存的更改？', { exact: true }).waitFor();
    await page.getByRole('button', { name: '取消', exact: true }).click();
    await app.getByRole('tab', { name: 'typing.yaml', exact: true }).waitFor();

    // Exercise a real conversion in the existing Wasm worker, then open the
    // produced file as binary and switch back to its structured representation.
    const marker = 'raw-payload-xyz-xyz';
    const value = { name: '向日葵', levels: [1, 2, 3], marker };
    await pick('roundtrip.json', JSON.stringify(value, null, 2));
    await id('rton-export-menu').click();
    const binary = await download(page.getByTestId('rton-download-binary'), 'roundtrip.rton');
    assert.equal(binary.subarray(0, 4).toString(), 'RTON');
    await pick('roundtrip.rton', binary);
    const hex = id('rton-hex');
    await hex.waitFor();
    assert.deepEqual(await save('roundtrip.rton'), binary, 'unedited RTON saves exact bytes');
    const address = binary.indexOf(Buffer.from(marker));
    assert.ok(address >= 0, 'fixture keeps a direct ASCII payload in the binary');
    const byte = (offset, pane) => hex.locator(hexByteSelector(offset, pane));
    const selected = byte(address);
    const inspect = id('rton-hex-inspector');
    const place = await hex.elementHandle();
    const chooseSetting = async option => {
      await page.getByTestId('lawnforge-settings-open').click();
      const settings = page.getByTestId('lawnforge-settings');
      await settings.getByTestId(`lawnforge-${option}`).click();
      await settings.getByTestId('lawnforge-settings-close').click();
      await settings.waitFor({ state: 'hidden' });
    };

    // Exercise the Hex context commands independently of text editing: they
    // target a clicked byte or the entire existing range, in the clicked pane.
    {
      const hexCopy = page.getByTestId('rton-hex-copy');
      const hexCut = page.getByTestId('rton-hex-cut');
      const hexPaste = page.getByTestId('rton-hex-paste');
      const hexSelectAll = page.getByTestId('rton-hex-select-all');
      const caret = offset => inspect.getByTestId('rton-hex-inspector-offset')
        .filter({ hasText: `0x${hexAddress(offset)}` }).waitFor();
      const setClipboard = value => page.evaluate(text => navigator.clipboard.writeText(text), value);
      const clipboardIs = value => page.waitForFunction(async value => await navigator.clipboard.readText() === value, value);
      const rightClick = async (offset, pane) => {
        await hexPaste.waitFor({ state: 'hidden' });
        await byte(offset, pane).click({ button: 'right' });
        await hexPaste.waitFor();
      };
      const copyAs = async text => {
        await setClipboard('unset');
        await hexCopy.click();
        await clipboardIs(text);
        await hexPaste.waitFor({ state: 'hidden' });
      };
      const chooseRange = async n => {
        await byte(address).click();
        for (let i = 1; i < n; ++i) await page.keyboard.press('Shift+ArrowRight');
      };
      const paint = async (offset, pane) => byte(offset, pane).evaluate(node => {
        const layers = [];
        for (let element = node; element; element = element.parentElement) {
          const background = getComputedStyle(element).backgroundColor;
          const numbers = background.match(/[\d.]+/g)?.map(Number);
          if (!numbers || !background.startsWith('rgb')) continue;
          layers.unshift(numbers);
          if ((numbers[3] ?? 1) === 1) break;
        }
        const composite = layers.reduce((behind, front) => {
          const alpha = front[3] ?? 1;
          return behind.map((channel, index) => channel * (1 - alpha) + front[index] * alpha);
        }, [255, 255, 255]);
        const glyph = node.querySelector('.nsh-run');
        return {
          background: getComputedStyle(node).backgroundColor,
          ink: getComputedStyle(glyph || node).color,
          composite,
        };
      });
      const luminance = color => color
        .map(byte => byte / 255)
        .map(s => s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4)
        .reduce((sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index], 0);
      const proveCaretPaint = async (theme, hover) => {
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        const paints = {};
        for (const pane of ['hex', 'ascii']) {
          const [prev, caret, next] = await Promise.all([0, 1, 2].map(i => paint(address + i, pane)));
          assert.equal(prev.background, next.background, `${theme}: ${pane} stays selected on both sides`);
          assert.notEqual(caret.background, prev.background, `${theme}: ${pane} highlights the interior caret`);
          assert.notEqual(caret.ink, prev.ink, `${theme}: ${pane} caret has distinct on-accent text`);
          for (const { ink, composite } of [prev, caret]) {
            const ratios = [luminance(ink.match(/[\d.]+/g).slice(0, 3).map(Number)), luminance(composite)].sort((a, b) => a - b);
            const contrast = (ratios[1] + 0.05) / (ratios[0] + 0.05);
            assert.ok(contrast >= 4.5, `${theme}: ${pane} selection contrast ${contrast.toFixed(2)} (${ink} on ${composite})`);
          }
          paints[pane] = caret;
          paints[pane + "Selection"] = prev;
        }
        if (hover) {
          for (const pane of ['hex', 'ascii']) {
            await byte(address + 1, pane).hover();
            await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
            assert.deepEqual(await paint(address + 1, pane), paints[pane], `${theme}: ${pane} hover keeps caret emphasis`);
          }
        }
        return paints;
      };
      const appearance = async (name, theme) => {
        await chooseSetting(`appearance-${name}`);
        if (name === 'system') {
          // NSH emits the scheme classes only for an explicit override. In
          // system mode they disappear and the app follows prefers-color-scheme.
          await page.waitForFunction(theme =>
            !!document.querySelector('.nsh-root:not(.nsh-scheme-light):not(.nsh-scheme-dark)')
            && matchMedia(`(prefers-color-scheme: ${theme})`).matches, theme);
        } else {
          await page.locator(`.nsh-root.nsh-scheme-${theme}`).waitFor();
        }
      };
      const restored = async label => {
        await shortcut('z');
        assert.deepEqual(await save('roundtrip.rton'), binary, label);
      };

      // The first outside gesture only dismisses; it neither changes the
      // inspected byte nor opens another menu on the byte under the pointer.
      const outsideByte = await byte(0).boundingBox();
      assert.ok(outsideByte && address > 0);
      const outside = { x: outsideByte.x + 3, y: outsideByte.y + 3 };
      for (const button of ['left', 'right']) {
        await rightClick(address);
        await page.mouse.click(outside.x, outside.y, { button });
        await hexPaste.waitFor({ state: 'hidden' });
        await caret(address);
      }
      await rightClick(address);
      await page.mouse.move(outside.x, outside.y);
      await page.mouse.wheel(0, 120);
      await hexPaste.waitFor({ state: 'hidden' });
      await caret(address);
      await byte(0).click();
      await caret(0);

      await rightClick(address);
      assert.notEqual(await hexCopy.getAttribute('aria-disabled'), 'true');
      assert.notEqual(await hexCut.getAttribute('aria-disabled'), 'true');
      await hexSelectAll.click();
      await hexPaste.waitFor({ state: 'hidden' });
      await rightClick(address); // Same coordinate must reopen after selecting all.
      const all = [...binary].map(value => value.toString(16).toUpperCase().padStart(2, '0')).join(' ');
      await copyAs(all);

      await chooseRange(3);
      await rightClick(address + 1, 'ascii');
      await caret(address + 1);
      const darkCaret = await proveCaretPaint('dark', false);
      await copyAs('raw'); // The clicked interior byte changes pane/caret, not the endpoints.
      await proveCaretPaint('dark', true);
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-hex-caret-dark.png`) });
      await appearance('light', 'light');
      const lightCaret = await proveCaretPaint('light', true);
      assert.notEqual(lightCaret.hexSelection.background, darkCaret.hexSelection.background, 'Hex selection follows the selected theme');
      assert.notEqual(lightCaret.asciiSelection.background, darkCaret.asciiSelection.background, 'ASCII selection follows the selected theme');
      if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-hex-caret-light.png`) });
      await appearance('system', 'dark');
      assert.deepEqual(await proveCaretPaint('system-dark', false), darkCaret, 'following a dark system restores the caret colors');
      await rightClick(address + 3);
      await copyAs('2D'); // Outside the range, operate on the newly clicked byte only.

      await chooseRange(3);
      await rightClick(address + 1, 'ascii');
      await hexCut.click();
      await clipboardIs('raw');
      await caret(address + 2);
      const cleared = Buffer.from(binary);
      cleared.fill(0, address, address + 3);
      assert.deepEqual(await save('roundtrip.rton'), cleared, 'overwrite Cut zeroes only the selected bytes');
      await id('rton-hex-grid').focus();
      await restored('overwrite Cut has a single undo entry');

      await setClipboard('0x52:41');
      await rightClick(address);
      await hexPaste.click();
      await caret(address + 1);
      const pasted = Buffer.from(binary);
      pasted.write('RA', address, 'ascii');
      assert.deepEqual(await save('roundtrip.rton'), pasted, 'Hex Paste accepts legacy prefixed/separated byte tokens');
      await id('rton-hex-grid').focus();
      await restored('Hex Paste has a single undo entry');

      await id('rton-hex-mode').click();
      await chooseRange(2);
      await rightClick(address + 1, 'ascii');
      await setClipboard('unset');
      await hexCut.click();
      await clipboardIs('ra');
      await caret(address - 1);
      assert.deepEqual(await save('roundtrip.rton'), Buffer.concat([
        binary.subarray(0, address), binary.subarray(address + 2),
      ]), 'insert-mode Cut removes the selected bytes');
      await id('rton-hex-grid').focus();
      await restored('insert-mode Cut has a single undo entry');

      await setClipboard('é!');
      await rightClick(address, 'ascii');
      await hexPaste.click();
      await caret(address + 1);
      assert.deepEqual(await save('roundtrip.rton'), Buffer.concat([
        binary.subarray(0, address), Buffer.of(0xe9, 0x21), binary.subarray(address),
      ]), 'ASCII Paste inserts Latin-1 bytes, not UTF-8');
      await id('rton-hex-grid').focus();
      await restored('ASCII Paste has a single undo entry');
      await id('rton-hex-mode').click();
    }

    await selected.click();
    await page.keyboard.type('52');
    await selected.getByText('52', { exact: true }).waitFor();
    await inspect.getByText('0x61', { exact: true }).waitFor(); // selection advances after a byte
    await selected.click();
    await inspect.getByText('0x52', { exact: true }).waitFor();
    await shortcut('z');
    await selected.getByText('72', { exact: true }).waitFor();
    await shortcut('Shift+z');
    await selected.getByText('52', { exact: true }).waitFor();
    assert.equal(await place.evaluate(el => el.isConnected), true, 'byte edits preserve the mounted grid');
    if (screenshots) await page.screenshot({ path: join(screenshots, "rton-" + engine.name() + "-hex-wide.png") });
    const edited = Buffer.from(binary);
    edited[address] = 0x52;
    assert.deepEqual(await save('roundtrip.rton'), edited, 'hex edit saves exactly one changed byte');

    for (const [key, value] of [['A', '41'], ['Slash', '2F'], ['Shift+Slash', '3F']]) {
      await byte(address + 1, 'ascii').click();
      await page.keyboard.press(key);
      await byte(address + 1).getByText(value, { exact: true }).waitFor();
      assert.equal(await page.getByTestId('lawnforge-shortcuts').count(), 0, 'ASCII input takes priority over keyboard help');
      await shortcut('z');
      await byte(address + 1).getByText('61', { exact: true }).waitFor();
    }

    await id('rton-hex-mode').click();
    await selected.click();
    await page.keyboard.type('21');
    await selected.getByText('21', { exact: true }).waitFor();
    const inserted = Buffer.concat([edited.subarray(0, address), Buffer.of(0x21), edited.subarray(address)]);
    assert.deepEqual(await save('roundtrip.rton'), inserted, 'insert mode does not overwrite or re-encode');
    await selected.click();
    await shortcut('z');
    await selected.getByText('52', { exact: true }).waitFor();

    await page.setViewportSize({ width: 390, height: 844 });
    await inspect.waitFor({ state: 'hidden' });
    await selected.click();
    await page.keyboard.type('23');
    await selected.getByText('23', { exact: true }).waitFor();
    if (screenshots) await page.screenshot({ path: join(screenshots, "rton-" + engine.name() + "-hex-narrow.png") });
    // The narrow editor uses the same byte document; undo the extra insertion
    // before the worker validates the record's original length fields.
    await shortcut('z');
    await page.setViewportSize({ width: 1440, height: 960 });

    await selected.click();
    await shortcut('f');
    const hexFind = id('rton-hex-find-bar');
    await hexFind.waitFor();
    await id('rton-hex-find-mode-ascii').click();
    await id('rton-hex-find-input').getByRole('textbox').fill('xyz');
    await page.waitForFunction(() => /2\s*个匹配/.test(
      (document.querySelector('[data-testid="rton-hex-find-count"]')?.textContent || '').replace(/[\u2066-\u2069]/g, '')));
    await id('rton-hex-find-next').click();
    await page.waitForFunction(() => /选区.*3\s*字节/.test(
      (document.querySelector('[data-testid="rton-hex-status"]')?.textContent || '').replace(/[\u2066-\u2069]/g, '')));
    const firstHit = edited.indexOf('xyz', address);
    assert.ok(firstHit >= 0, 'the fixture contains a visible first ASCII hit');
    const secondHit = edited.indexOf('xyz', firstHit + 3);
    assert.ok(secondHit > firstHit, 'the fixture contains another ASCII hit');
    const fillOf = element => element.evaluate(node => getComputedStyle(node).backgroundColor);
    const hitColors = async () => {
      // The action button animates between accents while the grid updates immediately.
      await page.waitForFunction(selector => {
        const cell = document.querySelector(selector);
        const action = document.querySelector('[data-testid="rton-hex-find-replace"]');
        return cell && action && getComputedStyle(cell).backgroundColor === getComputedStyle(action).backgroundColor;
      }, hexByteSelector(firstHit));
      const accent = await fillOf(id('rton-hex-find-replace'));
      const other = await fillOf(byte(secondHit, 'hex'));
      assert.notEqual(other, accent, 'other matches have lower emphasis');
      assert.notEqual(other, await fillOf(byte(firstHit + 3, 'hex')), 'other matches remain visible');
      for (const pane of ['hex', 'ascii']) {
        for (let i = 0; i < 3; ++i) {
          assert.equal(await fillOf(byte(firstHit + i, pane)), accent, `${pane}: byte ${i} uses the active theme`);
          assert.equal(await fillOf(byte(secondHit + i, pane)), other, `${pane}: other hit covers byte ${i}`);
        }
      }
      return { accent, other };
    };
    const mint = await hitColors();
    await chooseSetting('accent-iris');
    const iris = await hitColors();
    assert.notEqual(iris.accent, mint.accent, 'changing the accent repaints the current hit');
    assert.notEqual(iris.other, mint.other, 'changing the accent also repaints other hits');
    await chooseSetting('accent-mint');
    assert.deepEqual(await hitColors(), mint, 'restoring the accent preserves the active match');
    await id('rton-hex-find-replacement').getByRole('textbox').fill('XYZ');
    await id('rton-hex-find-replace-all').click();
    const replaced = Buffer.from(edited);
    for (let offset = replaced.indexOf('xyz', address); offset >= 0; offset = replaced.indexOf('xyz', offset + 3)) {
      replaced.write('XYZ', offset, 'ascii');
    }
    await id('rton-hex-find-close').click();
    await hexFind.waitFor({ state: 'hidden' });
    assert.deepEqual(await save('roundtrip.rton'), replaced, 'binary Replace All covers both ASCII matches');
    await selected.click();
    await shortcut('z');
    assert.deepEqual(await save('roundtrip.rton'), edited, 'binary Replace All is one history entry');

    await id('rton-view-json').focus();
    await page.keyboard.press('Enter');
    await activeRtonMode(page, 'json');
    await editor().waitFor();
    assert.deepEqual(JSON.parse((await save('roundtrip.json')).toString()), {
      ...value, marker: 'Raw-payload-xyz-xyz',
    });
    assert.ok(workers.some(url => new URL(url).pathname.endsWith('/assets/rton/worker/rton-worker-runtime.js')));
    if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-loaded-dark.png`) });

    // A long, valid YAML document with both a soft-wrapped first line and a
    // target far outside the initial viewport. Save verifies the entire file.
    const long = '# ' + '首行 abcdef '.repeat(180) + '\n' +
      ('# ' + 'x'.repeat(94) + '\n').repeat(100_000) + 'tail: TARGETTAIL987654\n';
    // Opening files follows the chosen mode. Stay in YAML here so this test
    // exercises the full original text, including all comment lines.
    await page.setViewportSize({ width: 390, height: 844 });
    await oneFormatStrip();
    await selectRtonMode(page, 'yaml');
    await activeRtonMode(page, 'yaml');
    await oneFormatStrip();
    await page.setViewportSize({ width: 1440, height: 960 });

    // Use distinct lines so a native selection or a replacement on the
    // wrong match is observable in both the result status and saved bytes.
    await pick('find.yaml', 'first: Needle\nsecond: Needle\nthird: needle\n');
    const findBar = id('rton-find-bar');
    const findPart = name => findBar.getByTestId('rton-' + name);
    const findInput = name => {
      const field = findPart(name);
      return field.and(findBar.getByRole('textbox')).or(field.getByRole('textbox'));
    };
    const query = findInput('find-query');
    const replacement = findInput('replace-query');
    const matchedActions = ['find-previous', 'find-next', 'find-replace', 'find-replace-all'];
    const expectStatus = pattern => page.waitForFunction(pattern => {
      const status = document.querySelector('[data-testid="rton-find-count"]')?.textContent ?? '';
      return new RegExp(pattern).test(status.replace(/[\u2066-\u2069]/g, '').trim());
    }, typeof pattern === 'string' ? pattern : pattern.source);
    const matchTotal = count => expectStatus(new RegExp(`(?:/\\s*${count}$|^${count}\\s*个匹配$)`));
    const focusIn = async target => {
      const node = await target.elementHandle();
      try {
        await page.waitForFunction(el => el.contains(document.activeElement), node);
      } finally {
        await node.dispose();
      }
    };
    const actionsDisabled = disabled => page.waitForFunction(([actions, disabled]) => actions.every(action => {
      const el = document.querySelector(`[data-testid="rton-${action}"]`);
      return el && (el.matches(':disabled') || el.getAttribute('aria-disabled') === 'true') === disabled;
    }), [matchedActions, disabled]);
    const assertFindLayout = layout => checkFindLayout(page, app, findBar, layout, engine.name(), 'text');
    const openTextFind = async () => {
      // Start before the first match, in the real editor input.
      await editor().click({ position: { x: 90, y: 11 } });
      await focusIn(editor());
      await shortcut('f');
      await query.waitFor();
      await focusIn(query);
    };
    const assertCurrentMatchPaint = async () => {
      const frame = await editor().elementHandle();
      try {
        await page.waitForFunction(el => {
          const marks = Array.from(el.querySelectorAll('div')).flatMap(node => {
            const style = getComputedStyle(node);
            return style.position === 'absolute' && Number(style.opacity) > 0
              ? [{ color: style.backgroundColor, underline: style.borderBottom,
                ...node.getBoundingClientRect().toJSON() }] : [];
          });
          // The three matches keep a light tint. The active one also has the
          // theme underline below the narrower band of the native selection.
          const hits = marks.filter(mark => mark.color === 'rgb(25, 44, 44)');
          const selected = marks.filter(mark => mark.color === 'rgb(27, 60, 58)');
          const current = marks.filter(mark => mark.underline === '2px solid rgb(51, 204, 187)');
          return hits.length === 3 && selected.length === 1 && current.length === 1
            && Math.abs(selected[0].height - 15) < 1
            && current[0].top < selected[0].top && current[0].bottom > selected[0].bottom
            && current[0].left === selected[0].left && current[0].width === selected[0].width
            && !marks.some(mark => /^rgba?\((?:217, 119, 6|126, 148, 235|41, 69, 111)[,)]/.test(mark.color));
        }, frame);
      } finally {
        await frame.dispose();
      }
    };
    await openTextFind();
    await assertFindLayout('desktop');
    await expectStatus('输入搜索内容');
    await actionsDisabled(true);
    await query.fill('ABSENT_TEST_TOKEN');
    await expectStatus('无匹配');
    await actionsDisabled(true);
    await query.fill('Needle');
    await expectStatus(/^1\s*\/\s*3$/);
    await assertCurrentMatchPaint();
    await actionsDisabled(false);
    // Reopen the desktop rail, then jump directly to phone width. An input
    // squeezed to zero for even one frame loses focus in the Web host.
    const focusedQuery = await query.elementHandle();
    for (const [width, height, layout] of [[860, 760, 'tablet'], [1440, 960, 'desktop'],
      [320, 640, 'small'], [1440, 960, 'desktop'], [568, 320, 'landscape'], [1440, 960, 'desktop']]) {
      await page.setViewportSize({ width, height });
      await assertFindLayout(layout);
      if (layout === 'landscape') {
        assert.ok((await editor().boundingBox()).height >= 42, 'landscape leaves at least two lines of code');
        await id('rton-editor-toolbar').waitFor({ state: 'hidden' });
      }
      assert.ok(await focusedQuery.evaluate(el => el.isConnected && el === document.activeElement),
        `${layout}: resizing keeps the same text search input focused`);
      assert.equal(await query.inputValue(), 'Needle');
    }
    await focusedQuery.dispose();
    await findPart('find-case').and(findBar.getByRole('checkbox', { name: '区分大小写' })).waitFor();
    await findPart('find-case').click();
    await matchTotal(2);
    await findPart('find-case').click();
    await expectStatus(/^1\s*\/\s*3$/);
    await query.press('Enter');
    await expectStatus(/^2\s*\/\s*3$/);
    await assertCurrentMatchPaint();
    await focusIn(query);
    await query.press('Shift+Enter');
    await expectStatus(/^1\s*\/\s*3$/);
    await focusIn(query);
    await replacement.fill('Found');
    await replacement.press('Enter');
    await matchTotal(2);
    await focusIn(replacement);
    await page.keyboard.press('Escape');
    await findBar.waitFor({ state: 'hidden' });
    await focusIn(editor());

    await page.setViewportSize({ width: 390, height: 844 });
    await openTextFind();
    await assertFindLayout('narrow');
    await findPart('find-close').click();
    await findBar.waitFor({ state: 'hidden' });
    await focusIn(editor());
    await page.setViewportSize({ width: 1440, height: 960 });
    assert.equal((await save('find.yaml')).toString(), 'first: Found\nsecond: Needle\nthird: needle\n',
      'keyboard Replace changes only the current native editor match');

    const openAt = Date.now();
    await pick('long.yaml', long);
    await editor().waitFor();
    assert.ok(await editor().locator('*').count() < 1500, 'NSH virtualizes offscreen text');
    await id('rton-toggle-wrap').click();
    await page.setViewportSize({ width: 390, height: 844 });
    await id('rton-toggle-find').click();
    const find = id('rton-find-bar').getByRole('textbox', { name: '查找', exact: true });
    await find.fill('TARGETTAIL987654');
    await button('下一个').click();
    await page.keyboard.insertText('中文🙂');
    const changed = Buffer.from(long.replace('TARGETTAIL987654', '中文🙂'));
    assert.deepEqual(await save('long.yaml'), changed, 'wrapped large file edits and saves at the found selection');
    if (screenshots) await page.screenshot({ path: join(screenshots, `rton-${engine.name()}-long-dark-390.png`) });
    assert.deepEqual(errors, []);
    console.log(`${engine.name()}: NSH Editor input/drag/history, Text and Hex+ASCII edit menus, binary search/replace/undo, exact save and ${Buffer.byteLength(long)} B soft-wrapped document in ${Date.now() - openAt} ms`);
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
