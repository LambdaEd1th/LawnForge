const { setTimeout: delay } = require('node:timers/promises');

// A busy first paint can consume the visible part of a spring on any host.
// Give both NSH and the pose sampler one animation frame per clock step.
async function withMotionPage(page, url, exercise) {
  const start = Date.now();
  await page.clock.install({ time: start - 1000 });
  await page.clock.pauseAt(start);
  await page.goto(url);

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
