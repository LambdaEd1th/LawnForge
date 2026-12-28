// The same scene list docks on desktop and opens from the stage on smaller screens.
async function openScenes(page, pane) {
  const chooser = page.getByTestId('pam-choose-clip');
  const scenes = page.getByTestId('pam-scenes');
  if (!await scenes.isVisible()) await chooser.click();
  await scenes.getByTestId('pam-clip-' + pane).click();
  return scenes;
}

async function selectScene(page, pane, key) {
  const scenes = await openScenes(page, pane);
  await scenes.getByTestId('pam-scene-' + key).click();
  if (await page.getByTestId('pam-choose-clip').isVisible()) {
    await scenes.waitFor({ state: 'hidden' });
  }
}

module.exports = { openScenes, selectScene };
