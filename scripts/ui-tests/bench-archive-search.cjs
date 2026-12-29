// Opt-in, no timing thresholds. Compare builds under the same conditions.
const assert = require('node:assert/strict');
const { join } = require('node:path');
const { chromium, webkit } = require('playwright');
const { openLoadedFixture } = require('./parity-loaded-fixtures.cjs');

const name = 'search-50000.pak';
const files = [join(process.env.NSH_ARCHIVE_FIXTURE_DIR, name)];
const median = values => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

async function sample(engine) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 960 }, locale: 'en-US', reducedMotion: 'reduce',
    });
    const id = key => page.getByTestId(key);
    await page.goto(process.env.UI_TEST_URL);
    await id('lawnforge-welcome').waitFor();
    const toggle = id('lawnforge-nav-toggle');
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('lawnforge-nav-pak').click();
    await id('lawnforge-sidebar').waitFor({ state: 'hidden' });

    await page.evaluate(() => {
      const frames = window.benchFrames = [performance.now()];
      const sample = () => {
        frames.push(performance.now());
        requestAnimationFrame(sample);
      };
      requestAnimationFrame(sample);
    });
    const start = performance.now();
    await openLoadedFixture(page, false, 'pak', { files, name, testId: 'pak-workspace' });
    const field = id('archive-search').locator('input');
    await field.focus();
    const openMs = Math.round(performance.now() - start);
    const { openGapMs, gaps } = await field.evaluate(async input => {
      const frames = window.benchFrames;
      const next = () => new Promise(resolve => requestAnimationFrame(resolve));
      const peak = slice => Math.round(Math.max(...slice.slice(1).map((t, i) => t - slice[i])));
      for (let i = 0; i < 6; i++) await next();
      const openGapMs = peak(frames);
      const gaps = [];
      // Every query matches every entry. Capture the longest gap in each
      // five-frame window, including work deferred until the next paint.
      for (const q of ['g', 'ga', 'gar', 'gard', 'garde', 'garden', 'arden', 'rden',
        'den', 'en', 'gard', 'ga', 'gar', 'gard', 'garde', 'garden']) {
        await next();
        const from = frames.length - 1;
        input.value = q;
        input.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: q }));
        for (let i = 0; i < 5; i++) await next();
        gaps.push(peak(frames.slice(from)));
      }
      return { openGapMs, gaps };
    });
    assert.match(await id('archive-file-row').first().innerText(), /Atlas_000000_Garden/);
    return { openMs, openGapMs, firstSearchGapMs: gaps[0], repeatGapMs: median(gaps.slice(1)) };
  } finally {
    await browser.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const runs = [];
    for (let i = 0; i < 3; i++) runs.push(await sample(engine));
    const metrics = Object.keys(runs[0]).map(key => [key, median(runs.map(run => run[key]))]);
    console.log(engine.name(), JSON.stringify({ median: Object.fromEntries(metrics), runs }));
  }
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
