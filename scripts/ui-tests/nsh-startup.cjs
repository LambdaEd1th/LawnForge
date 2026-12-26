const assert = require('node:assert/strict');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL;
assert.ok(url, 'Set UI_TEST_URL to the packaged NSH Web app');

async function exercise(engine, options) {
  const browser = await engine.launch(options);
  try {
    for (const fault of ['none', 'prefetch-script', 'prefetched-wasm']) {
      const page = await browser.newPage({ locale: 'en-US' });
      try {
        const errors = [];
        page.on('pageerror', error => errors.push(String(error)));
        let prefetchRequests = 0;
        let wasmRequests = 0;
        await page.route(/\/nsh-prefetch\.[0-9a-f]{10}\.js$/, route => {
          prefetchRequests++;
          return fault === 'prefetch-script' ? route.abort() : route.continue();
        });
        await page.route(/\/nsh\.[0-9a-f]{10}\.wasm$/, route => {
          wasmRequests++;
          return fault === 'prefetched-wasm' && wasmRequests === 1 ? route.abort() : route.continue();
        });

        await page.goto(url);
        const started = page.getByTestId('lawnforge-sidebar').getByRole('button', { name: 'PAM Editor', exact: true });
        try {
          await started.waitFor({ timeout: 25_000 });
        } catch (error) {
          const status = await page.locator('#status').textContent().catch(() => 'unavailable');
          throw new Error(`${engine.name()} ${fault}: startup status: ${status}`, { cause: error });
        }
        assert.equal(prefetchRequests, 1, `${fault}: prefetch script was requested`);
        assert.equal(wasmRequests, fault === 'prefetched-wasm' ? 2 : 1, `${fault}: no redundant runtime fetch`);
        assert.deepEqual(errors, [], `${fault}: no unhandled startup errors`);
      } finally {
        await page.close();
      }
    }
    console.log(`${engine.name()}: normal static startup, missing prefetch script and failed early Wasm fetch passed`);
  } finally {
    await browser.close();
  }
}

(async () => {
  if (!process.env.NSH_TEST_ENGINE || process.env.NSH_TEST_ENGINE === 'chromium') {
    const channel = process.env.PLAYWRIGHT_CHROMIUM_CHANNEL;
    await exercise(chromium, channel ? { channel } : {});
  }
  if (!process.env.NSH_TEST_ENGINE || process.env.NSH_TEST_ENGINE === 'webkit') await exercise(webkit, {});
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
