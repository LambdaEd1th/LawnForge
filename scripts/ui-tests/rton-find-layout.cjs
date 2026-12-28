// Apply the same control sizes, action grouping and responsive breakpoints
// to both RTON search panels. Only the byte editor has a mode selector.
const assert = require('node:assert/strict');
const { join } = require('node:path');

const screenshots = process.env.NSH_SCREENSHOT_DIR;

function near(actual, expected, message) {
  assert.ok(Math.abs(actual - expected) <= 1, `${message}: expected ${expected}px, got ${actual}px`);
}

const right = box => box.x + box.width;
const bottom = box => box.y + box.height;
const center = box => box.y + box.height / 2;

async function box(locator) {
  await locator.waitFor();
  const bounds = await locator.boundingBox();
  assert.ok(bounds, `${locator} has a visible bounding box`);
  return bounds;
}

function row(label, ...boxes) {
  for (const [index, item] of boxes.entries()) {
    near(center(item), center(boxes[0]), `${label}: center of item ${index + 1}`);
    if (index > 0) assert.ok(item.x > right(boxes[index - 1]), `${label}: item ${index + 1} follows its neighbor`);
  }
}

async function checkFindLayout(page, workspace, panel, layout, engine, kind) {
  const hex = kind === 'hex';
  const id = name => workspace.getByTestId('rton-' + name);
  const field = name => panel.getByTestId('rton-' + (hex ? 'hex-find-' : 'find-') + name);
  const query = hex ? field('input') : id('find-query');
  const replacement = hex ? field('replacement') : id('replace-query');
  const surface = hex ? id('hex-grid') : workspace.locator('[data-testid^="rton-code-editor-"]:visible');
  const body = hex ? id('hex-body') : id('editor-body');
  const landscape = layout === 'landscape';
  const gap = landscape ? 4 : 8;
  const expectedHeight = { desktop: 60, tablet: 104, landscape: 90, narrow: 152, small: 152 }[layout];
  // Wait for NSH to lay out the requested rows before reading field sizes.
  await page.waitForFunction(([id, height]) => {
    const bar = document.querySelector(`[data-testid="${id}"]`);
    return bar?.offsetHeight === height;
  }, [await panel.getAttribute('data-testid'), expectedHeight]);
  await page.evaluate(async () => {
    await document.fonts.ready;
    await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  const controls = {
    ...(hex ? { hex: field('mode-hex'), ascii: field('mode-ascii') } : {}),
    matchCase: field('case'), search: query, previous: field('previous'), next: field('next'),
    replaceField: replacement, replace: field('replace'), all: field('replace-all'),
    status: field('count'), close: field('close'),
  };
  const [bar, content, area, buttons] = await Promise.all([
    box(panel), box(surface), box(body),
    Promise.all(Object.entries(controls).map(async ([name, control]) => [name, await box(control)])),
  ]);
  const items = Object.fromEntries(buttons);
  const { matchCase, search, previous, next, replaceField, replace, all, status, close } = items;
  const modes = hex ? [items.hex, items.ascii] : [];
  if (screenshots) {
    await page.screenshot({ path: join(screenshots, `rton-${kind}-find-${engine}-${layout}.png`), animations: 'disabled' });
    console.log(`${engine}/${kind}/${layout} ${JSON.stringify({ bar, search, replaceField, close })}`);
  }
  near(bar.y - bottom(content), gap, `${layout}: panel follows the active editor`);
  near(bar.y - bottom(area), gap, `${layout}: panel follows the whole body`);
  near(bar.x, area.x, `${layout}: panel starts at the body edge`);
  near(right(bar), right(area), `${layout}: panel covers the body width`);
  near(bar.height, expectedHeight, `${layout}: panel height`);
  if (hex) {
    near(bottom(bar), bottom(await box(id('hex'))), `${layout}: panel is docked at the editor bottom`);
  } else {
    assert.equal(await panel.getByRole('checkbox').count(), 1, 'text has one case toggle');
    assert.equal(await panel.getByTestId('rton-hex-find-mode-hex').count(), 0);
    assert.ok(bottom(bar) <= bottom(await box(workspace)), 'text panel stays inside the workspace');
  }
  for (const [name, control] of buttons) {
    assert.ok(control.x >= bar.x && right(control) <= right(bar) && control.y >= bar.y && bottom(control) <= bottom(bar),
      `${layout}: ${name} remains inside the panel`);
  }
  for (const control of [...modes, matchCase, close]) near(control.height, 36, `${layout}: mode and close targets`);
  for (const control of [search, replaceField, previous, next, replace, all]) near(control.height, 40, `${layout}: field and action targets`);
  near(close.width, 36, `${layout}: close hit width`);
  near((modes[0] || matchCase).x - bar.x, 10, `${layout}: left inset`);
  near(right(bar) - right(close), 10, `${layout}: close aligned to right inset`);
  for (const [a, b] of [...(hex ? [modes] : []), [previous, next], [replace, all]]) {
    near(b.x - right(a), 2, `${layout}: connected action gap`);
    near(center(a), center(b), `${layout}: connected actions share a row`);
  }
  assert.ok(Math.min(search.width, replaceField.width) > 120, `${layout}: room for the query and replacement`);
  if (layout === 'desktop') {
    row(layout, ...modes, matchCase, search, previous, next, replaceField, replace, all, status, close);
  } else {
    row(layout, ...modes, matchCase, status, close);
    near(search.y - bottom(matchCase), gap, `${layout}: queries follow mode selection`);
    near(right(bar) - right(all), 10, `${layout}: replacement expands to the right inset`);
    if (layout === 'tablet' || landscape) {
      row(layout, search, previous, next, replaceField, replace, all);
    } else {
      row(layout, search, previous, next);
      row(layout, replaceField, replace, all);
      near(replaceField.y - bottom(search), 8, `${layout}: gap between fields`);
      near(right(bar) - right(next), 10, `${layout}: search expands to the right inset`);
    }
  }
}

module.exports = { checkFindLayout };
