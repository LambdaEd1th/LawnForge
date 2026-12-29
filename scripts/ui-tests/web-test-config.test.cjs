const assert = require('node:assert/strict');
const { readdirSync } = require('node:fs');
const { join, resolve } = require('node:path');
const test = require('node:test');
const { baseUrl, chromiumGpuOptions, groups, suitesFor, testEnv } = require('./web-test-config.cjs');

test('only software-rendered Linux uses SwiftShader for both WebGPU and WebGL', () => {
  const env = { PLAYWRIGHT_CHROMIUM_CHANNEL: 'chrome', LIBGL_ALWAYS_SOFTWARE: '1' };
  const { channel, args } = chromiumGpuOptions(env, 'linux');
  assert.equal(channel, 'chrome');
  assert.ok(args.includes('--use-vulkan=swiftshader'));
  assert.ok(args.includes('--disable-vulkan-surface'));
  assert.ok(args.includes('--use-angle=swiftshader'));
  assert.deepEqual(chromiumGpuOptions({}, 'linux'), { args: ['--enable-unsafe-webgpu'] });
  assert.deepEqual(chromiumGpuOptions(env, 'darwin'), { channel, args: ['--enable-unsafe-webgpu'] });
});

test('the default full run includes every NSH browser suite exactly once', () => {
  const scripts = readdirSync(__dirname).filter(name => /^nsh-.+\.cjs$/.test(name));
  const all = suitesFor();
  assert.deepEqual(all.map(name => `${name}.cjs`).sort(), scripts.sort());
  for (const name of ['smoke', 'rsb', 'rton']) {
    const selected = suitesFor(name);
    assert.equal(new Set(selected).size, selected.length);
    assert.ok(selected.length > 0 && selected.length < all.length);
    assert.ok(selected.every(suite => all.includes(suite)));
  }
  assert.deepEqual(suitesFor('nsh-rton'), ['nsh-rton']);
  assert.deepEqual(suitesFor('archive-bench'), ['bench-archive-search']);
  assert.ok(!all.includes('bench-archive-search'));
  assert.ok(groups.get('rton').includes('nsh-context-menu-parity'));
  assert.throws(() => suitesFor('../unknown'), /Unknown Web test group or suite/);
});

test('both old and new engine selectors reach all child suites', () => {
  const legacy = testEnv({ NSH_TEST_ENGINE: 'webkit' });
  assert.equal(legacy.NSH_TEST_BROWSER, 'webkit');
  const current = testEnv({ NSH_TEST_BROWSER: 'chromium' });
  assert.equal(current.NSH_TEST_ENGINE, 'chromium');
  assert.equal(testEnv({}).NSH_TEST_BROWSER, undefined);
  assert.throws(() => testEnv({ NSH_TEST_BROWSER: 'firefox' }), /must be chromium or webkit/);
  assert.throws(() => testEnv({ NSH_TEST_BROWSER: 'chromium', NSH_TEST_ENGINE: 'webkit' }), /disagree/);
});

test('one fixture root determines all defaults without discarding per-fixture overrides', () => {
  const env = testEnv({ NSH_FIXTURE_ROOT: 'target/local-fixtures', RSB_EDIT_FIXTURE_PATH: '/test/specific.rsb' });
  assert.equal(env.NSH_FIXTURE_ROOT, resolve(__dirname, '../../target/local-fixtures'));
  assert.equal(env.RSB_EDIT_FIXTURE_PATH, '/test/specific.rsb');
  assert.equal(env.RSB_PATCH_FIXTURE_DIR, join(env.NSH_FIXTURE_ROOT, 'rsb-patch-fixtures'));
  assert.equal(env.NSH_NEWTON_FIXTURE_DIR, join(env.NSH_FIXTURE_ROOT, 'nsh-newton-fixtures'));
});

test('package URL retains a subpath and rejects missing bases', () => {
  assert.equal(baseUrl('http://127.0.0.1:8097/project/'), 'http://127.0.0.1:8097/project/');
  assert.equal(baseUrl('http://127.0.0.1:8097'), 'http://127.0.0.1:8097/');
  assert.throws(() => baseUrl('http://127.0.0.1:8097/project'), /base URL ending with/);
  assert.throws(() => baseUrl(), /Set UI_TEST_URL/);
});
