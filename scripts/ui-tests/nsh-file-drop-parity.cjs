const assert = require('node:assert/strict');
const { readFile } = require('node:fs/promises');
const { join, resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const tools = [
  ['PAM Editor', 'pam-empty', 'Drop an animation folder here'],
  ['RTON Editor', 'rton-workspace-card', 'Drop files or folders here'],
  ['RSB Archive', 'rsb-workspace-card', 'Drop an RSB archive to open it'],
  ['Crypt-Data', 'crypt-card', 'Drop a raw file or .cdat to open it'],
  ['WEM Audio', 'wem-workspace', 'Drop an audio file to open it'],
  ['BNK Archive', 'bnk-workspace', 'Drop one or more BNK files to open them'],
  ['SMF Container', 'smf-card', 'Drop an SMF or a file to compress'],
  ['Compiled Text', 'compiled-document-card', 'Drop plain text or Compiled Text to open it'],
  ['NEWTON Manifest', 'newton-workspace', 'Drop NEWTON, JSON, YAML or TOML to open it'],
  ['RSB Patch', 'rsb-patch-board', 'Drop an RSBP patch to open it'],
  ['Particle Editor', 'particle-workspace', 'Drop Particle, Trail or XML to open it'],
  ['REANIM Editor', 'reanim-workspace', 'Drop a REANIM file or structured text'],
  ['PAK Archive', 'pak-workspace', 'Drop one or more PAK files'],
  ['DZip Archive', 'dzip-workspace', 'Drop a DZip file and its volumes'],
];
const fileEvent = (node, type, files = true) => node.evaluate((el, [type, files]) => {
  const data = new DataTransfer();
  if (files) data.items.add(new File(['preview'], 'probe.txt', { type: 'text/plain' }));
  else data.setData('text/plain', 'not a file drop');
  el.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data }));
}, [type, files]);

async function enterWithMotion(board, reduced) {
  const frames = await board.evaluate(async el => {
    const data = new DataTransfer();
    data.items.add(new File(['preview'], 'probe.txt'));
    el.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: data }));
    const samples = [];
    const start = performance.now();
    while (performance.now() - start < 500) {
      const badge = document.querySelector('[data-testid="workspace-drop-indicator"]');
      if (badge) {
        const style = getComputedStyle(badge);
        const matrix = new DOMMatrixReadOnly(style.transform === 'none' ? undefined : style.transform);
        samples.push([Number(style.opacity), matrix.m11, matrix.m42]);
      }
      await new Promise(requestAnimationFrame);
    }
    return samples;
  });
  assert.deepEqual(frames.at(-1), [1, 1, 0], 'badge settles at natural size and position');
  if (reduced) assert.ok(frames.every(([a,s,y]) => a === 1 && s === 1 && y === 0), 'reduced motion has no entrance');
  else assert.ok(frames.some(([a,s,y]) => a < 0.98 && s < 1 && y < 0), 'badge fades, slides down and grows into place');
}

async function check(engine, width, theme) {
  const browser = await engine.launch(engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {});
  try {
    const page = await browser.newPage({ viewport: { width, height: width < 500 ? 844 : 960 }, locale: 'en-US',
      reducedMotion: width < 500 ? 'reduce' : 'no-preference', colorScheme: theme });
    page.setDefaultTimeout(8_000);
    await page.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale', 'en-US');
      localStorage.setItem('lawnforge-appearance', theme);
    }, theme);
    await page.goto(url);
    const live = name => page.getByTestId(name).and(page.locator(':visible'));
    for (const [name, host, text] of tools) {
      const toggle = live('lawnforge-nav-toggle');
      await toggle.waitFor();
      if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
      await live('lawnforge-sidebar').getByRole('button', { name, exact: true }).click();
      const board = live(host);
      const badge = live('workspace-drop-indicator');
      await board.waitFor();
      await fileEvent(board, 'dragover', false);
      assert.equal(await badge.count(), 0, `${name}: ordinary text drag doesn't advertise a file import`);
      if (name === 'Crypt-Data') await enterWithMotion(board, width < 500);
      else await fileEvent(board, 'dragover');
      await badge.getByText(text, { exact: true }).waitFor();
      await badge.evaluate(async el => {
        let previous, stable = 0;
        for (let frame = 0; frame < 120; frame++) {
          await new Promise(requestAnimationFrame);
          // The shell can still be collapsing the sidebar as the workspace
          // appears. A relayout can replace an NSH animation, rejecting its
          // finished promise in WebKit. Check the live animations each frame.
          const settled = el.getAnimations().every(anim =>
            !anim.pending && (anim.playState === 'finished' || anim.playState === 'idle'));
          const signature = [el, el.parentElement.parentElement].map(n => {
            const r = n.getBoundingClientRect(); return [r.x,r.y,r.width,r.height].join(',');
          }).join(';');
          stable = settled && signature === previous ? stable + 1 : 0;
          if (stable >= 4 && Number(getComputedStyle(el).opacity) >= 0.999) return;
          previous = signature;
        }
        throw new Error('drop indicator or workspace did not finish its entrance');
      });
      const style = await badge.evaluate(el => {
        const s = getComputedStyle(el);
        const g = el.getBoundingClientRect();
        const parent = el.parentElement.parentElement.getBoundingClientRect();
        const hit = document.elementFromPoint(g.x + g.width / 2, g.y + g.height / 2);
        return { delta: g.y - parent.y, dx: g.x + g.width / 2 - (parent.x + parent.width / 2), h: g.height,
          w: g.width, root: parent.width, radius: s.borderRadius, filter: s.backdropFilter || s.webkitBackdropFilter,
          pointerTransparent: !el.contains(hit), text: el.innerText, bg: s.backgroundColor };
      });
      // One-pixel board borders contribute to the containing block origin.
      assert.ok(Math.abs(style.delta - 14) <= 2 && Math.abs(style.dx) <= 2,
        `${name}: badge is anchored to the top center of the document: ${JSON.stringify(style)}`);
      assert.ok(Math.abs(style.h - 44) <= 1 && style.w <= style.root - 24 && style.radius === '18px',
        `${name}: compact, single-line badge, including on narrow screens: ${JSON.stringify(style)}`);
      assert.ok(style.pointerTransparent, `${name}: feedback cannot intercept a drop`);
      assert.equal(style.filter, 'none', `${name}: no backdrop filter on drag feedback`);
      assert.equal(style.bg, theme === 'dark' ? 'rgb(32, 66, 64)' : 'rgb(224, 247, 245)',
        `${name}: opaque selected surface`);
      await fileEvent(board, 'dragleave');
      await badge.waitFor({ state: 'hidden' });
    }
    // A loaded DZip accepts additional contents; its hint is not the prompt
    // for initially opening a main volume. Load via the real file drop path.
    const board = live('archive-workspace-card');
    const fixture = process.env.NSH_ARCHIVE_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-archive-fixtures');
    const files = await Promise.all(['split.dz','split.001'].map(async name => ({
      name, bytes: [...await readFile(join(fixture, name))],
    })));
    await board.evaluate((el, files) => {
      const transfer = new DataTransfer();
      for (const {name, bytes} of files) transfer.items.add(new File([new Uint8Array(bytes)], name));
      el.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
    }, files);
    await page.getByRole('tab', { name: 'split.dz', exact: true }).waitFor();
    await fileEvent(board, 'dragover');
    await live('workspace-drop-indicator').getByText('Drop DZip archives or files to add', { exact: true }).waitFor();
    await fileEvent(board, 'dragleave');
    await live('workspace-drop-indicator').waitFor({ state: 'hidden' });
    console.log(`${engine.name()} ${width}/${theme}: all 14 tool badges and populated DZip file-drop feedback passed`);
  } finally { await browser.close(); }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_ENGINE && process.env.NSH_TEST_ENGINE !== engine.name()) continue;
    for (const [width, theme] of [[1440, 'dark'], [390, 'light']]) await check(engine, width, theme);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
