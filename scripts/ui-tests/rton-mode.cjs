const assert = require('node:assert/strict');

// A narrow tool drawer is portalled outside its workspace, so locate it by
// its RTON-specific contents rather than by ancestry or document order.
const rtonDrawer = page => page.getByTestId('tool-drawer-panel')
  .filter({ has: page.getByTestId('rton-drawer-lead'), visible: true });
const rtonHandle = page => page.getByTestId('rton-workspace').getByTestId('tool-drawer-handle');
const rtonMode = page => rtonDrawer(page).getByRole('combobox').and(page.getByTestId('rton-mode-select'));

async function setRtonDrawer(page, open) {
  const handle = rtonHandle(page);
  const panel = rtonDrawer(page);
  // The handle stays mounted but is hidden while the narrow modal is open.
  await handle.waitFor({ state: 'attached' });
  if ((await handle.getAttribute('aria-expanded') === 'true') !== open) {
    await (open ? handle : panel.getByTestId('tool-drawer-close')).click();
  }
  await panel.waitFor({ state: open ? 'visible' : 'hidden' });
  if (!open) await handle.waitFor();
}

async function withRtonDrawer(page, action) {
  const handle = rtonHandle(page);
  await handle.waitFor({ state: 'attached' });
  const wasOpen = await handle.getAttribute('aria-expanded') === 'true';
  await setRtonDrawer(page, true);
  const result = await action(rtonMode(page));
  await setRtonDrawer(page, wasOpen);
  return result;
}

async function selectRtonMode(page, mode) {
  await withRtonDrawer(page, async trigger => {
    await trigger.click();
    const option = page.getByRole('option', { name: mode.toUpperCase(), exact: true });
    await option.click();
    await option.waitFor({ state: 'hidden' });
    assert.equal(await rtonHandle(page).getAttribute('aria-expanded'), 'true',
      'choosing an RTON mode closes only the Select options');
  });
}

module.exports = { rtonDrawer, setRtonDrawer, withRtonDrawer, selectRtonMode };
