const { join, resolve } = require('node:path');

const repo = resolve(__dirname, '../..');

// Keep the CI order and its complete coverage when no group is selected.
const all = [
  'nsh-startup', 'nsh-shell', 'nsh-dashboard', 'nsh-session', 'nsh-navigation', 'nsh-libraries', 'nsh-i18n', 'nsh-workspace-actions', 'nsh-workspace-panels', 'nsh-resize-focus', 'nsh-launch-i18n', 'nsh-launch-parity',
  'nsh-motion', 'nsh-theme-motion', 'nsh-document-tabs', 'nsh-crypt-data', 'nsh-crypt-feedback-parity', 'nsh-converters', 'nsh-compiled-layout-parity', 'nsh-smf-layout-parity', 'nsh-rton', 'nsh-rton-syntax', 'nsh-rton-studio', 'nsh-context-menu-parity',
  'nsh-rton-scrollbars', 'nsh-rton-tabs', 'nsh-rton-inspector', 'nsh-rton-properties-parity', 'nsh-rton-inspector-tree', 'nsh-rton-auto-index',
  'nsh-rton-index-panel-parity',
  'nsh-rton-hex-index', 'nsh-rton-hex-worker', 'nsh-rton-hex-find-parity', 'nsh-rton-hex-grid-parity', 'nsh-rton-hex-inspector-parity',
  'nsh-rton-file-list-parity', 'nsh-rton-file-batch', 'nsh-rton-unsaved-parity', 'nsh-rton-encrypted', 'nsh-rton-preferences',
  'nsh-pam', 'nsh-pam-studio', 'nsh-pam-actions', 'nsh-pam-properties', 'nsh-pam-export', 'nsh-pam-resources', 'nsh-pam-stage-geometry',
  'nsh-pam-playback', 'nsh-pam-command-parity', 'nsh-pam-timeline-parity',
  'nsh-workspace-motion', 'nsh-rsb', 'nsh-rsb-patch', 'nsh-tool-open', 'nsh-archive-entries',
  'nsh-audio', 'nsh-bnk-links', 'nsh-bnk-browser-parity', 'nsh-wem-layout-parity', 'nsh-wem-live-waveform', 'nsh-animation', 'nsh-newton', 'nsh-other-archives', 'nsh-archive-worker', 'nsh-worker-recovery',
  'nsh-archive-board-parity', 'nsh-archive-dialog-parity', 'nsh-file-drop-parity',
];
const groups = new Map([
  ['all', all],
  ['archive-bench', ['bench-archive-search']],
  ['smoke', ['nsh-startup', 'nsh-navigation', 'nsh-workspace-actions']],
  ['rsb', ['nsh-rsb', 'nsh-rsb-patch', 'nsh-tool-open']],
  ['rton', all.filter(suite => suite.startsWith('nsh-rton') || suite === 'nsh-context-menu-parity')],
]);

const fixturePaths = {
  RSB_EDIT_FIXTURE_PATH: 'resource-edit.rsb',
  RSB_CHINA_FIXTURE_PATH: 'rsb-china.rsb',
  RSB_NAVIGATION_FIXTURE_PATH: 'rsb-long-navigation.rsb',
  RSB_PTX_PREVIEW_FIXTURE_PATH: 'rsb-ptx-preview.rsb',
  RSB_IMAGE_WORKER_FIXTURE_PATH: 'rsb-large-atlas.rsb',
  RSB_ZIP_SPLIT_FIXTURE_PATH: 'rsb-zip-split.rsb',
  RSG_REPLACEMENT_FIXTURE_PATH: 'rsb-replacement.rsg',
  RSB_TOOL_OPEN_FIXTURE_PATH: 'resource-tool-open.rsb',
  RSB_PATCH_FIXTURE_DIR: 'rsb-patch-fixtures',
  NSH_ARCHIVE_FIXTURE_DIR: 'nsh-archive-fixtures',
  NSH_AUDIO_FIXTURE_DIR: 'nsh-audio-fixtures',
  NSH_NEWTON_FIXTURE_DIR: 'nsh-newton-fixtures',
  NSH_ANIMATION_FIXTURE_DIR: 'nsh-animation-fixtures',
};

function suitesFor(name = 'all') {
  if (groups.has(name)) return groups.get(name);
  if (all.includes(name)) return [name];
  throw new Error(`Unknown Web test group or suite: ${name}. See --list.`);
}

function testEnv(input) {
  const browser = input.NSH_TEST_BROWSER || input.NSH_TEST_ENGINE;
  if (input.NSH_TEST_BROWSER && input.NSH_TEST_ENGINE && input.NSH_TEST_BROWSER !== input.NSH_TEST_ENGINE) {
    throw new Error('NSH_TEST_BROWSER and its legacy alias NSH_TEST_ENGINE disagree');
  }
  if (browser && !['chromium', 'webkit'].includes(browser)) {
    throw new Error('NSH_TEST_BROWSER must be chromium or webkit');
  }
  // Match build-nsh-fixtures.sh: a relative root is relative to the repo.
  const fixtureRoot = resolve(repo, input.NSH_FIXTURE_ROOT || 'target');
  const env = { ...input, NSH_FIXTURE_ROOT: fixtureRoot };
  if (browser) env.NSH_TEST_BROWSER = env.NSH_TEST_ENGINE = browser;
  for (const [key, path] of Object.entries(fixturePaths)) {
    env[key] ||= join(fixtureRoot, path);
  }
  return env;
}

function baseUrl(value) {
  if (!value) throw new Error('Set UI_TEST_URL to the served package base URL, or pass --dist <package>');
  const url = new URL(value);
  if (!['http:', 'https:'].includes(url.protocol) || !url.pathname.endsWith('/') || url.search || url.hash) {
    throw new Error('UI_TEST_URL must be an HTTP(S) package base URL ending with /, without a query or fragment');
  }
  return url.href;
}

function chromiumGpuOptions(env = process.env, platform = process.platform) {
  const args = ['--enable-unsafe-webgpu'];
  if (platform === 'linux' && env.LIBGL_ALWAYS_SOFTWARE === '1') {
    // ANGLE alone can expose an adapter but leave WebGPU screenshots blank.
    // Run Vulkan on SwiftShader without a native presentation surface too.
    args.push('--enable-features=Vulkan', '--use-vulkan=swiftshader', '--disable-vulkan-surface',
      '--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader');
  }
  const channel = env.PLAYWRIGHT_CHROMIUM_CHANNEL;
  return channel ? { channel, args } : { args };
}

module.exports = { baseUrl, chromiumGpuOptions, groups, suitesFor, testEnv };
