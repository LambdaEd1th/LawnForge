const rtonMode = page => page.getByRole('combobox').and(page.getByTestId('rton-mode-select'));

async function selectRtonMode(page, mode) {
  await rtonMode(page).click();
  await page.getByRole('option', { name: mode.toUpperCase(), exact: true }).click();
}

module.exports = { rtonMode, selectRtonMode };
