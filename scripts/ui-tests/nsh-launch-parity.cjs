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
    const illustration = await measure('reanim-hero-tracks', 320, 108);
    near(illustration.x + illustration.width / 2, 195, 'centered REANIM scene');
    await page.waitForFunction(() => {
      const art = document.querySelector('[data-testid="reanim-hero-tracks"] img');
      return art?.complete && art.naturalWidth > 0;
    });
    await measure('reanim-hero-actions', null, 172);
    const first = await measure('reanim-open', null, 52);
    const xfl = await measure('reanim-import-xfl', null, 52);
    const last = await measure('reanim-new', null, 52);
    near(xfl.y - first.y, 60, 'import gets a dedicated row');
    near(last.y - xfl.y, 60, 'New follows the import option');
    assert.ok(first.width >= 300, 'the file picker fills the action column');
    near(first.width, last.width, 'action widths match');
    assert.ok(last.y + last.height < illustration.y, 'actions precede the guide on a phone');
    assert.ok(await id('reanim-import-xfl').isDisabled(), 'XFL directory import requires the native host');
    await id('reanim-open').focus();
    await page.keyboard.press('Tab');
    assert.ok(await id('reanim-new').evaluate(node => node === document.activeElement),
      'keyboard focus skips the disabled XFL action');
    const title = id('reanim-hero-title').getByText('Edit a PopCap REANIM timeline', { exact: true });
    const style = await title.evaluate(el => {
      const s = getComputedStyle(el);
      return [s.fontSize, s.fontWeight, s.webkitFontSmoothing];
    });
    assert.deepEqual(style.slice(0, 2), ['21px', '650']);
    if (style[2]) assert.equal(style[2], 'antialiased');

    await go('newton');
    await measure('newton-hero-icon', 320, 108);
    await measure('newton-hero-title', null, 28);
    const open = await measure('newton-open', null, 52);
    const create = await measure('newton-new', null, 52);
    near(create.x, open.x, 'left-aligned manifest actions');
    near(create.y - open.y, 60, 'manifest actions are separate rows');

    await go('rsb-patch');
    await measure('rsb-patch-hero-mark', 320, 108);
    let prevWidth = 0;
    for (const width of [390, 520, 521]) {
      await resize(width);
      const actions = await measure('rsb-patch-hero-actions', null, 172);
      assert.ok(actions.width > prevWidth && actions.x + actions.width <= width,
        'patch actions grow with the available width without switching row order');
      prevWidth = actions.width;
    }

    for (const slug of ['pak', 'dzip']) {
      await resize(390);
      await go(slug);
      const workspace = id(slug + '-workspace');
      const mark = await measure('archive-empty-mark', 320, 108, workspace);
      near(mark.x + mark.width / 2, 195, slug + ' centers the illustration without a reserved rail');
      const card = await measure('archive-workspace-card', 374, 739, workspace);
      near(card.y, 90, slug + ' card top');
      assert.equal(await workspace.getByTestId('archive-status').count(), 0);
      await measure('archive-open', null, 52, workspace);
      if (slug === 'dzip') {
        await resize(560);
        await measure('archive-empty-actions', null, 112, workspace);
        const [first, second] = await Promise.all(['archive-open', 'archive-new']
          .map(key => measure(key, null, 52, workspace)));
        near(first.width, second.width, 'stacked DZip action width');
        near(second.y - first.y, 60, 'stacked DZip action offset');
        await resize(561);
        await measure('archive-empty-actions', null, 112, workspace);
      }
      await resize(1440, 960);
      const nav = id('lawnforge-nav-toggle');
      const sidebar = id('lawnforge-sidebar');
      if (!await sidebar.isVisible()) await nav.click();
      await sidebar.waitFor();
      await measure('archive-workspace-card', 1132, 844, workspace);
      await nav.click();
      await sidebar.waitFor({ state: 'hidden' });
      const wide = await measure('archive-workspace-card', 1400, 844, workspace);
      near(wide.y, 96, slug + ' desktop card top');
    }

    for (const [slug, plate] of [['rton', 'rton-empty-stage-icon'], ['pam', 'pam-empty-stage-icon']]) {
      await resize(640);
      await go(slug);
      const badge = await measure(plate, 320, 148);
      near(badge.x + badge.width / 2, 320, slug + ' illustration center');
      const formats = id(slug + '-empty-formats');
      if (slug === 'pam') assert.match(await formats.innerText(), /PAM.*JSON.*YAML.*TOML/);
      else {
        const strip = await measure('rton-format-strip', null, 36);
        const group = id('rton-format-strip');
        assert.equal(await group.getAttribute('role'), 'group');
        assert.equal(await group.locator('[aria-pressed=true]').count(), 1, 'one default format is selected');
        let previousEnd;
        for (const format of ['rton', 'json', 'yaml', 'toml']) {
          const choice = await measure('rton-view-' + format, null, 36, group);
          near(choice.y, strip.y, format + ' fills the format strip vertically');
          near(choice.x, previousEnd == null ? strip.x : previousEnd + 2, format + ' keeps the connected button spacing');
          previousEnd = choice.x + choice.width;
        }
        near(previousEnd, strip.x + strip.width, 'the last format reaches the edge of the group');
      }
      await resize(641);
      await formats.waitFor();
      for (const name of ['JSON', 'YAML', 'TOML']) {
        assert.ok((await formats.innerText()).includes(name), slug + ' lists ' + name);
      }
      await resize(1440, 960);
      const art = await measure(plate, 320, 192);
      const actions = await id(slug + '-empty-actions').boundingBox();
      assert.ok(actions.x + actions.width < art.x && actions.y + actions.height <= 950,
        slug + ' separates the illustration and controls at desktop widths');
    }

    const tools = ['rsb', 'rsb-patch', 'pak', 'dzip', 'compiled-text', 'crypt-data', 'smf', 'newton',
      'rton', 'pam', 'reanim', 'particle', 'wem', 'bnk'];
    const checkLanding = async (slug, width) => {
      const visible = name => id(name).filter({ visible: true });
      const launch = visible('workspace-launch');
      await launch.waitFor();
      const [card, shell] = await Promise.all([launch.boundingBox(), id('lawnforge-content').boundingBox()]);
      const maxWidth = width >= 980 ? 1000 : 604;
      const margin = width <= 560 ? 16 : 52;
      near(card.width, Math.min(maxWidth, shell.width - 2 * margin), slug + ' shared card width');
      near(card.x + card.width / 2, shell.x + shell.width / 2, slug + ' centered horizontally');
      if (card.height + 56 <= shell.height) {
        near(card.y + card.height / 2, shell.y + shell.height / 2, slug + ' centered without a footer');
      }
      assert.equal(await launch.evaluate(el => getComputedStyle(el).boxShadow), 'none');
      const footers = page.locator('[data-testid$="-status"]:visible, [data-testid$="-status-card"]:visible');
      assert.equal(await footers.count(), 0, slug + ' starts without a status bar');
      assert.equal(await visible('workspace-launch').count(), 1, slug + ' shows one launch card');
    };
    for (const width of [1440, 390]) {
      await resize(width, width === 1440 ? 960 : 844);
      for (const slug of tools) {
        await go(slug);
        await checkLanding(slug, width);
      }
    }
    await resize(320, 640);
    for (const slug of tools) {
      await go(slug);
      const current = name => id(name).filter({ visible: true });
      const launch = current('workspace-launch');
      const hint = current('workspace-guide-text');
      const first = current('workspace-guide-1');
      const second = current('workspace-guide-2');
      await first.waitFor();
      await checkLanding(slug, 320);
      assert.equal(await current('workspace-guide-heading').textContent(), 'Quick tips');
      assert.equal(await first.evaluate(node => getComputedStyle(node).backgroundColor),
        'rgb(26, 27, 29)', slug + ' guide topics use a lower emphasis than file actions');
      const buttons = launch.getByRole('button');
      const primary = await buttons.first().boundingBox();
      assert.ok(primary.x > 0 && primary.width >= 210 && primary.x + primary.width <= 320,
        slug + ' picker stays inside the phone');
      assert.equal(await current('tool-drawer-handle').count(), 0, slug + ' uses the whole workspace');
      const before = await hint.textContent();
      await second.click();
      await second.and(page.locator('[aria-pressed=true]')).waitFor();
      const after = await hint.textContent();
      assert.ok(before.length > 20 && after.length > 20 && before !== after && !/studio-guide/.test(before + after),
        slug + ' has two distinct translated file hints');
      await first.focus();
      await page.keyboard.press('Enter');
      await first.and(page.locator('[aria-pressed=true]')).waitFor();
      assert.equal(await hint.textContent(), before, slug + ' restores the first tip from the keyboard');
      assert.ok(await launch.evaluate(el => el.scrollWidth <= el.clientWidth + 1), slug + ' no horizontal scroll');
    }

    // Check the actual hit targets before scrolling. A clipped button can
    // still report a bounding box inside the viewport behind a status bar.
    await resize(568, 320);
    for (const slug of tools) {
      await go(slug);
      const launch = id('workspace-launch').filter({ visible: true });
      await launch.getByRole('button').first().waitFor();
      await page.waitForFunction(() => {
        const buttons = Array.from(document.querySelectorAll('[data-testid="workspace-launch"] [role="button"]'))
          .filter(button => button.offsetWidth && !button.closest('[data-testid="workspace-visual"]'));
        return buttons.length && buttons.every(button => {
          const box = button.getBoundingClientRect();
          return box.top >= 0 && box.bottom <= innerHeight && box.left >= 0 && box.right <= innerWidth
            && button.contains(document.elementFromPoint(box.left + box.width / 2, box.bottom - 5));
        });
      }, undefined, { timeout: 3000 }).catch(error => {
        throw new Error(slug + ' file actions should be usable in landscape before scrolling', { cause: error });
      });
    }

    await resize(390, 340);
    await go('rsb-patch');
    await id('rsb-patch-hero-mark').waitFor({ state: 'hidden' });
    const apply = id('rsb-patch-hero-actions').getByRole('button', { name: 'Apply patch', exact: true });
    await apply.scrollIntoViewIfNeeded();
    const bounds = await apply.boundingBox();
    assert.ok(bounds.y >= 0 && bounds.y + bounds.height <= 340, 'last action is reachable on short windows');
    assert.deepEqual(errors, []);
    console.log(engine.name() + ': launch illustrations, action order, 14 keyboard-accessible guides and short windows passed');
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (!process.env.NSH_TEST_BROWSER || engine.name() === process.env.NSH_TEST_BROWSER) await check(engine);
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
