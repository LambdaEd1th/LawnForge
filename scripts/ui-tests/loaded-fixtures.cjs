// Provide consistent drop inputs for NSH interaction tests and optional screenshots.
const { readdir } = require('node:fs/promises');
const { basename, join, resolve } = require('node:path');
const { closeRtonFiles } = require('./rton-mode.cjs');

const payload = (name, text) => ({
  name, mimeType: 'application/octet-stream', buffer: Buffer.from(text, 'utf8'),
});

async function loadedFixtures(root) {
  const at = relative => resolve(root, relative);
  const sample = resolve(__dirname, '../../crates/formats/pam-codec/sample/sunflower');
  const pamFiles = (await readdir(sample)).filter(name => /\.(pam|png)$/i.test(name)).sort();
  // Tool, files, optional workspace ID and displayed document name.
  const rows = [
    ['rsb', [at('resource-edit.rsb')]],
    ['rsb-patch', [at('rsb-patch-fixtures/after.rsbpatch')], 'rsb-patch-workspace'],
    ['pak', [at('nsh-archive-fixtures/sample.pak')]],
    ['dzip', ['split.dz', 'split.001'].map(name => at(`nsh-archive-fixtures/${name}`))],
    ['smf', [payload('sample.txt', 'Example SMF payload\n')]],
    ['compiled-text', [payload('sample.txt', 'Example compiled text\nsecond line\n')], 'compiled-workspace'],
    ['crypt-data', [payload('sample.bin', 'Example Crypt-Data payload\n'.repeat(24))], 'crypt-workspace'],
    ['rton', [payload('sample.json', '{\n  "name": "Preview",\n  "points": [1, 2, 3]\n}\n')]],
    ['pam', pamFiles.map(name => join(sample, name)), 'pam-workspace', 'SUNFLOWER.PAM'],
    ['particle', [at('nsh-animation-fixtures/Snow.particle.compiled')]],
    ['reanim', [at('nsh-animation-fixtures/Walk.reanim.compiled')]],
    ['wem', [at('nsh-audio-fixtures/fixture.wav')]],
    ['bnk', [at('nsh-audio-fixtures/fixture.bnk')]],
    ['newton', [at('nsh-newton-fixtures/fixture.NEWTON')]],
  ];
  return new Map(rows.map(([slug, files, testId = `${slug}-workspace`, name]) => [
    slug, { files, testId, name: name ?? (typeof files[0] === 'string' ? basename(files[0]) : files[0].name) },
  ]));
}

async function dropFiles(page, target, files) {
  // Use real File objects so the app receives the same bytes as a picker upload.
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

async function openLoadedFixture(page, slug, { files, testId, name }) {
  const active = page.getByTestId(testId);
  await dropFiles(page, active, files);
  if (slug === 'rton') {
    const list = page.getByTestId('rton-files');
    await list.getByText(name, { exact: true }).first().click();
    await active.locator('[data-testid^="rton-code-editor-"]').first().waitFor();
    await closeRtonFiles(page);
  }
  const named = active.getByText(name, { exact: true });
  const visibleName = named.and(page.locator(':visible'));
  // NSH can truncate the rendered text itself in a narrow tab; its
  // accessible tab label still identifies the document without ellipsis.
  await active.getByRole('tab', { name, exact: true }).or(visibleName).first().waitFor();
  if (slug === 'pam') {
    await active.getByTestId('pam-gpu-ready').waitFor();
  }
  if (slug === 'rsb') {
    await active.getByText('Data_Common', { exact: true }).and(page.locator(':visible')).first().waitFor();
  }
  return { input: name, relatedFiles: files.length - 1 };
}

module.exports = { dropFiles, loadedFixtures, openLoadedFixture };
