// Verify painted colors: a CSS declaration alone would miss a remounted view.
const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the packaged NSH Web app');

const surfaces = [
  { id: 'lawnforge-shell', light: [244, 245, 246], dark: [18, 19, 20], duration: 280 },
  { id: 'lawnforge-brand-bar', light: [255, 255, 255], dark: [26, 27, 29], duration: 240 },
  { id: 'lawnforge-sidebar', light: [255, 255, 255], dark: [26, 27, 29], duration: 240 },
];
const preferenceKey = 'lawnforge-appearance';
const matches = (rgb, target) => rgb?.every((channel, i) => Math.abs(channel - target[i]) <= 2);

function record(surfaces) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 1;
  const pixel = canvas.getContext('2d', { willReadFrequently: true });
  const nodes = [];
  const frames = [];
  let tick;
  const sample = () => {
    frames.push(surfaces.map(({ id }, i) => {
      const el = document.querySelector(`[data-testid="${id}"]`);
      if (!el) return null;
      nodes[i] ??= el;
      const css = getComputedStyle(el);
      // Convert rgb()/rgba()/color(srgb ...) to the same 8-bit RGB on both engines.
      pixel.clearRect(0, 0, 1, 1);
      pixel.fillStyle = css.backgroundColor;
      pixel.fillRect(0, 0, 1, 1);
      const rgb = Array.from(pixel.getImageData(0, 0, 1, 1).data.slice(0, 3));
      const properties = css.transitionProperty.split(',').map(value => value.trim());
      const timings = css.transitionDuration.split(',').map(value => value.trim());
      const index = properties.findIndex(value => ['all', 'background-color'].includes(value));
      const time = index < 0 ? '0s' : timings[index % timings.length];
      const ms = parseFloat(time) * (time.endsWith('ms') ? 1 : 1000);
      return { rgb, ms, sameNode: nodes[i] === el };
    }));
    tick = requestAnimationFrame(sample);
  };
  window.__themeMotion = { frames, stop: () => cancelAnimationFrame(tick) };
  sample();
}

async function finish(page, target) {
  const colors = surfaces.map(surface => surface[target]);
  try {
    await page.waitForFunction(colors => {
      const frames = window.__themeMotion.frames.slice(-4);
      return frames.length === 4 && frames.every(frame => frame.every((sample, i) =>
        sample?.rgb.every((channel, c) => Math.abs(channel - colors[i][c]) <= 2)));
    }, colors);
  } catch (error) {
    const last = await page.evaluate(() => window.__themeMotion.frames.at(-1));
    throw new Error(`Theme did not settle to ${target}: ${JSON.stringify(last)}`, { cause: error });
  } finally {
    await page.evaluate(() => window.__themeMotion.stop());
  }
  return page.evaluate(() => window.__themeMotion.frames);
}

function verify(frames, { from, to, animated, name }) {
  for (const [i, surface] of surfaces.entries()) {
    const poses = frames.map(frame => frame[i]);
    assert.ok(matches(poses[0]?.rgb, surface[from]), `${name}: ${surface.id} starts ${from}`);
    assert.ok(poses.every(pose => pose?.sameNode), `${name}: keeps ${surface.id} mounted`);
    const intermediate = poses.filter(pose =>
      !matches(pose.rgb, surface[from]) && !matches(pose.rgb, surface[to]));
    if (animated) {
      const vivid = intermediate.find(({ rgb }) => rgb.every((channel, c) =>
        channel >= surface.dark[c] + 4 && channel <= surface.light[c] - 4));
      assert.ok(vivid, `${name}: ${surface.id} must paint intermediate ${from} → ${to} colors`);
      assert.ok(Math.abs(vivid.ms - surface.duration) < 1,
        `${name}: ${surface.id} expected ${surface.duration} ms, saw ${vivid.ms} ms`);
    } else {
      assert.deepEqual(intermediate, [], `${name}: ${surface.id} must not interpolate`);
    }
  }
}

async function exercise(browser, reducedMotion) {
  const page = await browser.newPage({
    viewport: { width: 1440, height: 960 }, colorScheme: 'light', locale: 'en-US', reducedMotion,
  });
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    const mode = name => page.getByTestId(`lawnforge-appearance-${name}`);
    await page.goto(url);
    await page.getByTestId('lawnforge-settings-open').click();
    assert.equal(await mode('system').getAttribute('aria-pressed'), 'true');
    if (browser.browserType() === webkit && reducedMotion === 'no-preference') {
      // WebKit can skip a whole 240 ms transition between paints on CI.
      // Slow only existing background animations; verify() still checks the
      // declared durations, mounted nodes and actual interpolated colors.
      await page.evaluate(ids => {
        document.addEventListener('transitionrun', event => {
          if (event.propertyName !== 'background-color' || !ids.includes(event.target.dataset.testid)) return;
          for (const animation of event.target.getAnimations()) {
            if (animation.transitionProperty === 'background-color') animation.playbackRate = 0.2;
          }
        });
      }, surfaces.map(({ id }) => id));
    }
    let previous = 'light';
    for (const [name, target] of [['dark', 'dark'], ['light', 'light'], ['system', 'light']]) {
      const animated = target !== previous && reducedMotion === 'no-preference';
      await page.evaluate(record, surfaces);
      if (animated) {
        // The shell disables transitions until the saved theme has painted.
        await page.waitForFunction(() => window.__themeMotion.frames.at(-1).every(pose => pose?.ms > 0));
      }
      await mode(name).click();
      await page.waitForFunction(name => document.querySelector(`[data-testid="lawnforge-appearance-${name}"]`)
        ?.getAttribute('aria-pressed') === 'true', name);
      const frames = await finish(page, target);
      verify(frames, {
        from: previous, to: target, animated,
        name: `${reducedMotion} / choose ${name}`,
      });
      previous = target;
    }

    // A scheme change from the host also goes through Follow System.
    await page.evaluate(record, surfaces);
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion });
    verify(await finish(page, 'dark'), {
      from: 'light', to: 'dark', animated: reducedMotion === 'no-preference',
      name: `${reducedMotion} / system scheme changes`,
    });
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

async function startup(browser) {
  const page = await browser.newPage({
    viewport: { width: 1440, height: 960 }, colorScheme: 'dark', locale: 'en-US',
  });
  try {
    await page.addInitScript(key => {
      localStorage.setItem(key, 'light');
    }, preferenceKey);
    await page.addInitScript(record, surfaces);
    await page.goto(url);
    const frames = await finish(page, 'light');
    for (const [i, surface] of surfaces.entries()) {
      assert.ok(frames.every(frame => !frame[i] || matches(frame[i].rgb, surface.dark)
        || matches(frame[i].rgb, surface.light)), `${surface.id}: startup must not animate saved theme`);
    }
  } finally {
    await page.close();
  }
}

(async () => {
  for (const engine of [chromium, webkit]) {
    if (process.env.NSH_TEST_BROWSER && process.env.NSH_TEST_BROWSER !== engine.name()) continue;
    const channel = process.env.PLAYWRIGHT_CHROMIUM_CHANNEL;
    const browser = await engine.launch(engine === chromium && channel ? { channel } : {});
    try {
      await exercise(browser, 'no-preference');
      await exercise(browser, 'reduce');
      await startup(browser);
      console.log(`${engine.name()}: theme transitions, system appearance, reduced motion, and direct startup passed`);
    } finally {
      await browser.close();
    }
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
