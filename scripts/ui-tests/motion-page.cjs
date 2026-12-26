const { setTimeout: delay } = require('node:timers/promises');

// Software renderers and hosted CI can spend a whole transition on the
// first paint. Advance NSH's clock one frame at a time, without changing
// the application's animation values or the poses the tests require.
async function withMotionPage(page, url, exercise) {
  const stepped = process.platform === 'linux' || process.env.CI === 'true';
  if (stepped) {
    const start = Date.now();
    await page.clock.install({ time: start - 1000 });
    await page.clock.pauseAt(start);
  }
  await page.goto(url);
  if (!stepped) return exercise();

  let running = true;
  const frames = (async () => {
    while (running) {
      await page.clock.runFor(16);
      await delay(16);
    }
  })();
  try {
    await Promise.race([frames, exercise()]);
  } finally {
    running = false;
    await frames;
  }
}

module.exports = { withMotionPage };
