const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL;
const near = (actual, expected, label, tolerance = 1) =>
  assert.ok(Math.abs(actual - expected) <= tolerance, `${label}: expected ${expected}, got ${actual}`);

async function check(engine) {
  const options = engine === chromium && process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
    ? { channel: process.env.PLAYWRIGHT_CHROMIUM_CHANNEL } : {};
  const browser = await engine.launch(options);
  try {
    const page = await browser.newPage({
      viewport: { width: 390, height: 844 }, locale: 'en-US', colorScheme: 'dark', reducedMotion: 'reduce',
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.setDefaultTimeout(12_000);
    const id = value => page.getByTestId(value);
    const go = async slug => {
      if (!(await id('lawnforge-sidebar').isVisible())) await id('lawnforge-nav-toggle').click();
      await id('lawnforge-nav-' + slug).click();
    };
    const resize = async (width, height = 844) => {
      await page.setViewportSize({ width, height });
      await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
    };
    const measure = async (key, width, height, root = page) => {
      const node = root.getByTestId(key);
      await node.waitFor();
      const box = await node.boundingBox();
      near(box.height, height, key + ' height');
      if (width) near(box.width, width, key + ' width');
      return box;
    };
    await page.goto(url);
    await id('lawnforge-welcome').waitFor();
    const background = id('lawnforge-tool-backdrop');
    assert.equal(await background.count(), 0, 'the welcome page has its own background');

    await go('reanim');
    const area = await measure('lawnforge-tool-backdrop', 390, 755);
    near(area.y, 82, 'phone workbench origin');
    assert.equal(await background.evaluate(node => getComputedStyle(node).pointerEvents), 'none',
      'the workspace lighting never intercepts input');
    const tracks = await measure('reanim-hero-tracks', 124, 94);
    const rows = id('reanim-hero-track');
    assert.equal(await rows.count(), 3);
    for (let i = 0; i < 3; ++i) {
      const row = await rows.nth(i).boundingBox();
      near(row.y - tracks.y, 5 + 25 * i, 'track offset');
      near(row.height, 14, 'track height');
    }
    await measure('reanim-hero-actions', null, 34);
    const title = id('reanim-hero-title').getByText('编辑 PopCap REANIM 时间轴', { exact: true });
    const style = await title.evaluate(el => {
      const s = getComputedStyle(el);
      return [s.fontSize, s.fontWeight, s.webkitFontSmoothing];
    });
    assert.deepEqual(style.slice(0, 2), ['21px', '600']);
    if (style[2]) assert.equal(style[2], 'antialiased');

    await go('newton');
    await measure('newton-hero-icon', 64, 64);
    await measure('newton-hero-title', null, 28);
    const open = await measure('newton-open', null, 38);
    const create = await measure('newton-new', null, 38);
    near(create.x - open.x - open.width, 8, 'manifest button spacing');
    near(create.y, open.y, 'manifest button alignment');

    await go('rsb-patch');
    await measure('rsb-patch-hero-mark', null, 58);
    await measure('rsb-patch-hero-actions', 280, 130);
    await resize(520);
    await measure('rsb-patch-hero-actions', 280, 130);
    await resize(521);
    await measure('rsb-patch-hero-actions', null, 38);

    for (const slug of ['pak', 'dzip']) {
      await resize(390);
      await go(slug);
      const workspace = id(slug + '-workspace');
      const size = slug === 'pak' ? 72 : 62;
      const mark = await measure('archive-empty-mark', size, size, workspace);
      near(mark.x + size / 2, 195, slug + ' centered mark');
      const card = await measure('archive-workspace-card', 386, 708, workspace);
      near(card.y, 127, slug + ' card top');
      await measure('archive-idle-status', null, 30, workspace);
      await measure('archive-open', null, 38, workspace);
      if (slug === 'dzip') {
        await resize(560);
        await measure('archive-empty-actions', null, 84, workspace);
        const [first, second] = await Promise.all(['archive-open', 'archive-new']
          .map(key => measure(key, null, 38, workspace)));
        near(first.width, second.width, 'stacked DZip action width');
        near(second.y - first.y, 46, 'stacked DZip action offset');
        await resize(561);
        await measure('archive-empty-actions', null, 38, workspace);
      }
      await resize(1440, 960);
      const nav = id('lawnforge-nav-toggle');
      const sidebar = id('lawnforge-sidebar');
      if (!await sidebar.isVisible()) await nav.click();
      await sidebar.waitFor();
      await measure('archive-workspace-card', 1128, 801, workspace);
      await nav.click();
      await sidebar.waitFor({ state: 'hidden' });
      const wide = await measure('archive-workspace-card', 1396, 801, workspace);
      near(wide.y, 137, slug + ' desktop card top');
    }

    for (const [slug, plate] of [['rton', 'rton-open-empty'], ['pam', 'pam-empty-stage-icon']]) {
      await resize(640);
      await go(slug);
      const badge = await measure(plate, 56, 56);
      near(badge.x + badge.width / 2, 320, slug + ' folder center');
      const formats = id(slug + '-empty-formats');
      await formats.waitFor({ state: 'hidden' });
      await resize(641);
      await formats.waitFor();
      for (const name of [slug.toUpperCase(), 'JSON', 'YAML', 'TOML']) {
        await formats.getByText(name, { exact: true }).waitFor();
      }
      await resize(640);
      await formats.waitFor({ state: 'hidden' });
    }

    await resize(390, 340);
    await go('rsb-patch');
    const apply = id('rsb-patch-hero-actions').getByRole('button', { name: '应用补丁', exact: true });
    await apply.scrollIntoViewIfNeeded();
    const bounds = await apply.boundingBox();
    assert.ok(bounds.y >= 0 && bounds.y + bounds.height <= 340, 'last action is reachable on short windows');
    assert.deepEqual(errors, []);
    console.log(engine.name() + ': launch illustrations, type, responsive actions and short windows passed');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
