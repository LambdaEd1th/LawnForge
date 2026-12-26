// Documents are the same on both builds. Keep this opt-in so the shell-only
// capture can still run without preparing the synthetic format fixtures.
const { readdir } = require('node:fs/promises');
const { basename, join, resolve } = require('node:path');

const payload = (name, text) => ({
  name, mimeType: 'application/octet-stream', buffer: Buffer.from(text, 'utf8'),
});

async function loadedFixtures(root) {
  const at = relative => resolve(root, relative);
  const sample = resolve(__dirname, '../../crates/formats/pam-codec/sample/sunflower');
  const pamFiles = (await readdir(sample)).filter(name => /\.(pam|png)$/i.test(name)).sort();
  // Slug, fixture(s), modern drop surface, optional legacy drop surface.
  const rows = [
    ['rsb', [at('resource-edit.rsb')]],
    ['rsb-patch', [at('rsb-patch-fixtures/after.rsbpatch')], 'rsb-patch-workspace', '.rsp-page-host'],
    ['pak', [at('nsh-archive-fixtures/sample.pak')]],
    ['dzip', ['split.dz', 'split.001'].map(name => at(`nsh-archive-fixtures/${name}`))],
    ['smf', [payload('sample.txt', 'Example SMF payload\n')]],
    ['compiled-text', [payload('sample.txt', 'Example compiled text\nsecond line\n')], 'compiled-workspace', '.compiled-page-host'],
    ['crypt-data', [payload('sample.bin', 'Example Crypt-Data payload\n'.repeat(24))], 'crypt-workspace', '.crypt-page-host'],
    ['rton', [payload('sample.json', '{\n  "name": "Preview",\n  "points": [1, 2, 3]\n}\n')]],
    ['pam', pamFiles.map(name => join(sample, name)), 'pam-workspace', '.pam-stage', 'SUNFLOWER.PAM'],
    ['particle', [at('nsh-animation-fixtures/Snow.particle.compiled')]],
    ['reanim', [at('nsh-animation-fixtures/Walk.reanim.compiled')]],
    ['wem', [at('nsh-audio-fixtures/fixture.wav')]],
    ['bnk', [at('nsh-audio-fixtures/fixture.bnk')]],
    ['newton', [at('nsh-newton-fixtures/fixture.NEWTON')]],
  ];
  return new Map(rows.map(([slug, files, testId = `${slug}-workspace`, oldHost = `.${slug}-page-host`, name]) => [
    slug, { files, testId, oldHost, name: name ?? (typeof files[0] === 'string' ? basename(files[0]) : files[0].name) },
  ]));
}

async function dropFiles(page, target, files) {
  // Give both Dioxus and NSH genuine File objects with the same names and
  // bytes, without depending on platform picker labels or a shell drag.
  const fileInput = (await page.evaluateHandle(() => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = true;
    input.hidden = true;
    document.body.append(input);
    return input;
  })).asElement();
  try {
    await fileInput.setInputFiles(files);
    await target.evaluate((node, input) => {
      const dataTransfer = new DataTransfer();
      for (const file of input.files) dataTransfer.items.add(file);
      for (const type of ['dragenter', 'dragover', 'drop']) {
        node.dispatchEvent(new DragEvent(type, { dataTransfer, bubbles: true, cancelable: true }));
      }
    }, fileInput);
  } finally {
    await fileInput.evaluate(input => input.remove());
    await fileInput.dispose();
  }
}

async function openLoadedFixture(page, legacy, slug, { files, testId, oldHost, name }, closeMenu = 'Close menu') {
  const active = legacy ? page.locator('.tk-tool-slot--active') : page.getByTestId(testId);
  await dropFiles(page, legacy ? active.locator(oldHost) : active, files);
  if (slug === 'rton') {
    const list = legacy ? page.locator('.file-list-virtual-row') : page.getByTestId('rton-files');
    await list.getByText(name, { exact: true }).first().click();
    await (legacy ? page.locator('.virtual-text-line-view')
      : active.locator('[data-testid^="rton-code-editor-"]')).first().waitFor();
    if (legacy) {
      const close = active.getByRole('button', { name: closeMenu, exact: true }).first();
      if (await close.isVisible()) await close.click();
    } else {
      const files = page.getByTestId('rton-file-sheet');
      if (await files.isVisible()) await page.keyboard.press('Escape');
      await files.waitFor({ state: 'hidden' });
    }
  }
  const named = active.getByText(name, { exact: true });
  if (legacy && slug === 'rsb') {
    // The legacy archive title is hidden at several viewport widths, even
    // after the packet list mounts. Verify its identity separately from the row.
    await named.first().waitFor({ state: 'attached' });
  } else {
    const visibleName = named.and(page.locator(':visible'));
    // NSH can truncate the rendered text itself in a narrow tab; its
    // accessible tab label still identifies the document without ellipsis.
    await (legacy ? visibleName : active.getByRole('tab', { name, exact: true }).or(visibleName))
      .first().waitFor();
  }
  if (slug === 'pam') {
    await (legacy ? active.locator('.pam-editor-timeline') : active.getByTestId('pam-gpu-ready')).waitFor();
  }
  if (slug === 'rsb') {
    await active.getByText('Data_Common', { exact: true }).and(page.locator(':visible')).first().waitFor();
  }
  return { input: name, relatedFiles: files.length - 1 };
}

module.exports = { loadedFixtures, openLoadedFixture };
