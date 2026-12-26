// Read through the public Settings → Logs → Copy action, without using the
// system clipboard or depending on which rows the native editor has painted.
async function copyConverterLogs(page) {
  const id = name => page.getByTestId(name);
  await id('lawnforge-settings-open').click();
  await id('lawnforge-settings-logs').click();
  await id('lawnforge-log-viewer').waitFor();
  await page.evaluate(() => {
    const command = document.execCommand;
    const clipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
    document.execCommand = function (name, ...args) {
      return name === 'copy' ? false : command.call(this, name, ...args);
    };
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText: async text => { window.converterLogText = text; } },
    });
    window.restoreConverterClipboard = () => {
      document.execCommand = command;
      if (clipboard) Object.defineProperty(navigator, 'clipboard', clipboard);
      else delete navigator.clipboard;
      delete window.converterLogText;
      delete window.restoreConverterClipboard;
    };
  });
  try {
    await id('lawnforge-logs-copy').click();
    const text = await page.waitForFunction(() => window.converterLogText);
    return await text.jsonValue();
  } finally {
    await page.evaluate(() => window.restoreConverterClipboard());
    await id('lawnforge-settings-close').click();
  }
}

module.exports = { copyConverterLogs };
