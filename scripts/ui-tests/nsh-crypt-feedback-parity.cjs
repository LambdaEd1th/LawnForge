// Set LEGACY_UI_TEST_URL to also exercise the same states in Dioxus.
const assert = require('node:assert/strict');
const { mkdir } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');
const { loadedFixtures } = require('./parity-loaded-fixtures.cjs');

const legacyUrl = process.env.LEGACY_UI_TEST_URL;
const nshUrl = process.env.UI_TEST_URL || (!legacyUrl ? 'http://127.0.0.1:8099/' : undefined);
const screenshots = process.env.NSH_SCREENSHOT_DIR;
const raw = Buffer.from(Array.from({ length: 600 }, (_, i) => (i * 17 + 3) % 256));
const file = (name, buffer = raw) => ({ name, buffer, mimeType: 'application/octet-stream' });
const beforeRead = '正在读取并分析 1 个文件…';
const busyLabel = '正在处理 Crypt-Data…';
const finished = '加密完成，可以导出结果。';
const openNotice = '已打开 1 个文件。';
const screens = [
  { width: 1440, height: 960, theme: 'dark', reducedMotion: 'no-preference', duration: 700 },
  { width: 1440, height: 960, theme: 'light', reducedMotion: 'no-preference', duration: 700 },
  { width: 390, height: 844, theme: 'dark', reducedMotion: 'reduce', duration: 0 },
  { width: 390, height: 844, theme: 'light', reducedMotion: 'reduce', duration: 0 },
];
const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const near = (actual, expected, label, tolerance = 1.5) => {
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, got ${actual}`);
};

function pauseFileRead() {
  // Both apps still execute the real file reader; only this one synthetic
  // file is held so a capture never races the browser's file IO timing.
  const match = blob => blob.name === 'held.bin';
  const gate = window.__cryptFeedbackRead = { entered: false, release: null };
  const hold = () => {
    gate.entered = true;
    return new Promise(resolve => { gate.release = resolve; });
  };
  const currentBlobRead = Blob.prototype.arrayBuffer;
  Blob.prototype.arrayBuffer = function (...args) {
    const read = () => Reflect.apply(currentBlobRead, this, args);
    return match(this) ? hold().then(read) : read();
  };
  const currentFileRead = FileReader.prototype.readAsArrayBuffer;
  FileReader.prototype.readAsArrayBuffer = function (blob, ...args) {
    const read = () => Reflect.apply(currentFileRead, this, [blob, ...args]);
    if (match(blob)) void hold().then(read);
    else read();
  };
}

async function measure(locator) {
  return locator.evaluate(node => {
    const css = getComputedStyle(node);
    const border = getComputedStyle(node.querySelector(':scope > .nsh-border') || node);
    const text = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    let captionStyle = css;
    for (let glyph = text.nextNode(); glyph; glyph = text.nextNode()) {
      if (glyph.data.replace(/[\u2066-\u2069]/g, '').trim()) {
        captionStyle = getComputedStyle(glyph.parentElement);
        break;
      }
    }
    return { ...node.getBoundingClientRect().toJSON(), color: captionStyle.color,
      fill: css.backgroundColor, radius: parseFloat(css.borderTopLeftRadius), line: border.borderTopColor,
      font: Number.parseFloat(captionStyle.fontSize), weight: Number(captionStyle.fontWeight) };
  });
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
}

async function mount(page, url, legacy) {
  await page.goto(url);
  const nav = legacy ? page.locator('.tk-appbar-start button') : page.getByTestId('lawnforge-nav-toggle');
  const sidebar = legacy ? page.locator('#tk-sidebar') : page.getByTestId('lawnforge-sidebar');
  const selectTool = async () => {
    await nav.waitFor();
    if (await nav.getAttribute('aria-expanded') !== 'true') await nav.click();
    await sidebar.getByRole('button', { name: 'Crypt-Data', exact: true }).click();
  };
  await selectTool();
  const root = legacy ? page.locator('.tk-tool-slot--active .crypt-page-host') : page.getByTestId('crypt-workspace');
  if (legacy) {
    const stylesReady = () => page.waitForFunction(() => {
      const card = document.querySelector('.tk-tool-slot--active .crypt-workspace-card');
      return card && getComputedStyle(card).position === 'relative' && getComputedStyle(card).borderTopLeftRadius === '24px';
    }, null, { timeout: 4500 });
    try {
      await stylesReady();
    } catch {
      await page.reload();
      await selectTool();
      await stylesReady();
    }
  }
  const part = (id, css) => legacy ? root.locator(css) : root.getByTestId(`crypt-${id}`);
  const button = name => root.getByRole('button', { name, exact: true });
  const busy = part('busy', '.crypt-busy');
  async function pick(payload, loaded = true) {
    if (legacy) await root.locator('input[type=file]').first().setInputFiles(payload);
    else {
      const pending = page.waitForEvent('filechooser');
      await button(loaded ? '添加文件' : '选择文件').click();
      const chooser = await pending;
      assert.equal(await busy.isVisible(), false, 'waiting at the system file picker is not a running read');
      await chooser.setFiles(payload);
    }
  }
  const tab = name => root.getByRole('tab', { name, exact: true });
  return { root, busy, pick, tab, button, card: part('card', '.crypt-workspace-card'),
    doc: part('document', '.crypt-document'), status: part('status', '.crypt-status'),
    spinner: part('busy-spinner', '.crypt-busy span'),
    preview: part('preview', '.crypt-preview-card'), grid: part('preview-grid', '.crypt-preview-grid') };
}

async function check(engine, browser, url, legacy, spec, sample) {
  const { width, height, theme, reducedMotion } = spec;
  const dark = theme === 'dark';
  const name = `${engine}-${legacy ? 'Dioxus' : 'NSH'}-crypt-feedback-${width}-${theme}`;
  const page = await browser.newPage({ viewport: { width, height }, locale: 'zh-CN', colorScheme: theme, reducedMotion });
  page.setDefaultTimeout(12000);
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.addInitScript(pauseFileRead);
    await page.addInitScript(theme => {
      localStorage.setItem('ed1ths-pvz-toolkit-locale', 'zh-CN');
      localStorage.setItem('ed1ths-pvz-toolkit-appearance', theme);
    }, theme);
    const ui = await mount(page, url, legacy);
    const ink = dark ? 'rgb(165, 168, 173)' : 'rgb(90, 94, 100)';
    const capture = async stage => {
      if (screenshots) await page.screenshot({ path: resolve(screenshots, `${name}-${stage}.png`) });
    };
    const notice = async (text, color = ink, checkFullGrid = true) => {
      await ui.status.filter({ hasText: text }).waitFor();
      await settle(page);
      const [card, doc, status, preview, grid] = await Promise.all([ui.card, ui.doc, ui.status, ui.preview, ui.grid].map(measure));
      near(card.height, width === 390 ? 687 : 792, `${name}: work area height`);
      if (!legacy) {
        near(right(card), right(status), name + ': status fits viewport');
        near(bottom(card), bottom(status), name + ': status anchored to bottom');
        near(status.y - bottom(doc), 7, name + ': status never covers a field');
        assert.ok(status.height >= 32 && status.height < 80);
        assert.equal(status.font, 12);
        assert.equal(status.weight, 500);
        assert.equal(status.color, color);
        near(bottom(preview) - bottom(grid), width === 390 ? 13 : 18, name + ': panel padding');
        if (checkFullGrid) assert.ok(grid.height >= 380, name + ': compare both lanes');
        if (width === 1440) assert.ok(bottom(grid) < status.y, name + ': status clear of both previews');
        return;
      }
      near(doc.height, card.height - 2, `${name}: status never shrinks the document viewport`);
      near(right(card) - right(status), 15, `${name}: status right inset`);
      near(bottom(card) - bottom(status), 12, `${name}: status bottom inset`);
      near(status.height, 30, `${name}: lightweight single-line status`);
      assert.equal(status.font, 11);
      assert.equal(status.weight, 400);
      assert.equal(status.color, color);
      assert.equal(status.fill, 'rgba(0, 0, 0, 0)');
      if (width === 1440) {
        near(bottom(card) - bottom(preview), 12, `${name}: preview fills remaining space to the status line`);
        near(bottom(preview), bottom(status), `${name}: status remains inside the preview's visual bottom edge`);
        if (checkFullGrid) near(grid.height, 191, `${name}: two-lane preview retains its own height`);
        assert.ok(bottom(grid) < status.y, `${name}: status does not overlap the hex grid`);

      }
    };

    await ui.root.getByText('加密或解密 PopCap Crypt-Data', { exact: true }).waitFor();
    assert.equal(await ui.preview.count(), 0, `${name}: empty workspace has no byte panel`);
    assert.equal(await ui.status.count(), 0, `${name}: empty workspace has no stale status`);
    await capture('empty');
    await ui.pick(sample, false);
    await ui.tab(sample.name).waitFor();
    await notice(openNotice);
    const preview = await ui.preview.boundingBox();
    const grid = await ui.grid.boundingBox();
    const status = await ui.status.boundingBox();
    console.log(`${name}: sample ${sample.buffer.length} B · preview bottom ${bottom(preview)} · grid ${grid.width}×${grid.height} · status bottom ${bottom(status)}`);
    await capture('opened');

    await ui.pick(file('held.bin'));
    await page.waitForFunction(() => window.__cryptFeedbackRead.entered);
    await ui.busy.filter({ hasText: busyLabel }).waitFor();
    await notice(beforeRead);
    const [card, busy] = await Promise.all([ui.card, ui.busy].map(measure));
    near(busy.y - card.y, 13, `${name}: busy top inset`);
    near(right(card) - right(busy), 15, `${name}: busy right inset`);
    near(busy.width, legacy ? 127 : 157, `${name}: busy width`, 4);
    near(busy.height, legacy ? 29 : 32, `${name}: busy height`);
    near(busy.radius, 12, `${name}: busy radius`);
    assert.equal(busy.fill, dark ? 'rgb(31, 32, 35)' : 'rgb(255, 255, 255)');
    assert.equal(busy.line, dark ? 'rgb(48, 50, 53)' : 'rgb(221, 223, 226)');
    assert.equal(busy.font, legacy ? 8 : 11);
    assert.equal(busy.weight, 400);
    const spin = await ui.spinner.evaluate(node => {
      const css = getComputedStyle(node);
      const elapsed = css.animationDuration.split(',').map(value => parseFloat(value) * (value.includes('ms') ? 1 : 1000));
      const duration = elapsed.find(value => value > 0) || node.getAnimations().map(animation => animation.effect?.getTiming().duration)
        .find(value => typeof value === 'number' && value > 0);
      const size = [node.offsetWidth, node.offsetHeight];
      return { size, duration, transform: css.transform };
    });
    assert.deepEqual(spin.size, [10, 10], `${name}: spinner untransformed diameter`);
    if (reducedMotion === 'reduce') {
      // Dioxus's shell overrides the tool spinner with a 0.01ms animation.
      // NSH leaves the same ring visible without continuously rotating it.
      assert.ok(!spin.duration || spin.duration < 1, `${name}: no continuous reduced-motion spin`);
      const rotation = value => value === 'matrix(1, 0, 0, 1, 0, 0)' ? 'none' : value;
      await settle(page);
      assert.equal(rotation(await ui.spinner.evaluate(node => getComputedStyle(node).transform)), rotation(spin.transform));
    } else {
      if (spin.duration) near(spin.duration, spec.duration, `${name}: spinner period`, 20);
      const spinning = await ui.spinner.elementHandle();
      try {
        await page.waitForFunction(({ spinning, initial }) => getComputedStyle(spinning).transform !== initial,
          { spinning, initial: spin.transform });
      } finally {
        await spinning.dispose();
      }
    }
    assert.equal(await ui.button('开始加密').isDisabled(), true);
    assert.equal(await ui.tab('held.bin').count(), 0, `${name}: the file is still being read`);
    await capture('busy');

    await page.evaluate(() => window.__cryptFeedbackRead.release());
    await ui.tab('held.bin').waitFor();
    await ui.busy.waitFor({ state: 'hidden' });
    await ui.button('开始加密').click();
    await notice(finished);
    assert.equal(await ui.button('导出结果').isEnabled(), true);
    await capture('processed');

    await ui.pick(file('bad.cdat', Buffer.from('CRYPT_RES\n\0')));
    await ui.tab('bad.cdat').waitFor();
    await ui.button('开始解密').click();
    await notice('解密失败：', dark ? 'rgb(255, 137, 125)' : 'rgb(186, 26, 26)', false);
    await ui.busy.waitFor({ state: 'hidden' });
    assert.equal(await ui.button('导出结果').isDisabled(), true);
    if (!legacy) assert.equal(await ui.status.getAttribute('role'), 'alert');
    await capture('error');
    assert.deepEqual(errors, []);
    console.log(`${name}: held read, anchored spinner/status, successful and rejected processing passed`);
  } catch (error) {
    if (screenshots) await page.screenshot({ path: resolve(screenshots, `${name}-failure.png`) }).catch(() => {});
    throw new Error(`${name}: ${error.message}`, { cause: error });
  } finally {
    await page.close();
  }
}

(async () => {
  const sample = (await loadedFixtures(__dirname)).get('crypt-data').files[0];
  if (screenshots) await mkdir(screenshots, { recursive: true });
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
    try {
      for (const [url, old] of [[legacyUrl, true], [nshUrl, false]]) {
        if (url) for (const screen of screens) await check(engine.name(), browser, url, old, screen, sample);
      }
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
