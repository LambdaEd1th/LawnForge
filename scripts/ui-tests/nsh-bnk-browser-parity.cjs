const assert = require('node:assert/strict');
const { assertInputContrast } = require('./input-contrast.cjs');
const { readFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { chromium, webkit } = require('playwright');

const url = process.env.UI_TEST_URL || 'http://127.0.0.1:8099/';
const dir = process.env.NSH_AUDIO_FIXTURE_DIR || resolve(__dirname, '../../target/nsh-audio-fixtures');

// A genuine bank with two HIRC result pages. The first virtual row on
// page two must use the new object's selection handler, not page one's.
function pagedBank(bank) {
  const u32 = n => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; };
  const events = Array.from({ length: 167 }, (_, i) =>
    Buffer.concat([Buffer.from([4]), u32(9), u32(1000+i), Buffer.from([1]), u32(800)]));
  const hirc = Buffer.concat([u32(events.length), ...events]);
  const chunks = [];
  for (let offset = 0; offset < bank.length;) {
    const next = offset + 8 + bank.readUInt32LE(offset+4);
    chunks.push(bank.toString('ascii',offset,offset+4) === 'HIRC'
      ? Buffer.concat([Buffer.from('HIRC'),u32(hirc.length),hirc]) : bank.subarray(offset,next));
    offset = next;
  }
  return Buffer.concat(chunks);
}

async function exercise(browser, width) {
  const dark = width !== 650;
  const page = await browser.newPage({ viewport: { width, height: width === 390 ? 844 : 960 },
    locale: 'en-US', colorScheme: dark ? 'dark' : 'light', reducedMotion: 'reduce' });
  try {
    page.setDefaultTimeout(8000);
    await page.addInitScript(theme => {
      localStorage.setItem('lawnforge-locale','en-US');
      localStorage.setItem('lawnforge-appearance',theme);
    }, dark ? 'dark' : 'light');
    await page.goto(url);
    const id = name => page.getByTestId(name);
    const toggle = id('lawnforge-nav-toggle');
    await toggle.waitFor();
    if (await toggle.getAttribute('aria-expanded') === 'false') await toggle.click();
    await id('lawnforge-sidebar').getByRole('button',{name:'BNK Archive',exact:true}).click();
    const chooser = page.waitForEvent('filechooser');
    await id('bnk-open').click();
    await (await chooser).setFiles({ name:'records.bnk', mimeType:'application/octet-stream',
      buffer:pagedBank(await readFile(resolve(dir,'fixture.bnk'))) });
    await page.getByRole('tab',{name:'records.bnk',exact:true}).waitFor();
    const section = name => id('bnk-section').and(page.getByRole('button',{name,exact:true}));
    const overview = id('bnk-section').first();
    await id('bnk-overview-kind').filter({ hasText: 'Event' }).click();
    assert.equal(await id('bnk-search').locator('input').inputValue(), 'Event');
    await id('bnk-hirc-editor').waitFor();
    await overview.click();
    await id('bnk-overview-chunk').filter({ hasText: 'DIDX' }).click();
    assert.equal(await id('bnk-search').locator('input').inputValue(), 'DIDX');
    await id('bnk-row').filter({ hasText: 'DIDX' }).waitFor();
    await section('Chunks').click();
    const panel = id('bnk-browser'), search = id('bnk-search').locator('input');
    const row = id('bnk-row').first(), shell = id('bnk-search-shell'), sorts = id('bnk-sort-controls');
    await row.waitFor(); await panel.scrollIntoViewIfNeeded();
    await assertInputContrast(search);
    const [head, field, group, first, ico] = await Promise.all(
      [id('bnk-list-heading'),shell,sorts,row,row.getByTestId('bnk-row-icon')].map(n => n.boundingBox()));
    assert.ok(Math.abs(head.height-(width===390?96:64))<=1, 'only phones wrap the list heading');
    assert.ok(Math.abs(field.height-40)<=1 && Math.abs(group.height-40)<=1 && group.width >= 130 && group.width < 170
      && Math.abs(group.y-field.y)<=1 && Math.abs(group.x-(field.x+field.width+6))<=1, 'search and sort stay on the same line');
    assert.ok(Math.abs(first.y-(head.y+head.height+6))<=1 && first.height===56 && ico.width===36 && ico.height===36,
      'virtual list starts below the heading with a 6px inset and 56px rows');
    assert.equal(await row.getByTestId('bnk-row-meta').isVisible(), width>480);
    const byName = sorts.getByRole('button',{name:'Name',exact:true});
    const bySize = sorts.getByRole('button',{name:'Size',exact:true});
    await byName.and(page.locator('[aria-pressed="true"]')).waitFor();
    assert.deepEqual(await Promise.all([shell,sorts,byName,row,row.getByTestId('bnk-row-icon')]
      .map(n=>n.evaluate(e=>getComputedStyle(e).borderRadius))), ['14px','14px','11px','13px','12px']);
    const firstChunk = await row.getAttribute('aria-label');
    await byName.click();
    await byName.getByText('↓',{exact:true}).waitFor();
    assert.notEqual(await row.getAttribute('aria-label'), firstChunk, 'the same sort key reverses the records');
    await bySize.focus(); await page.keyboard.press('Space');
    await bySize.and(page.locator('[aria-pressed="true"]')).waitFor();
    await byName.and(page.locator('[aria-pressed="false"]')).waitFor();
    await shell.click({position:{x:10,y:16}});
    assert.ok(await search.evaluate(e=>document.activeElement===e),'clicking the search icon focuses its input');
    await search.fill('no-matching-chunk');
    await id('bnk-no-matches').getByText('No matches').waitFor();
    assert.equal(await id('bnk-row').count(),0);
    await search.fill('DIDX'); await row.and(page.getByRole('button',{name:'DIDX',exact:true})).click();
    assert.ok(await row.evaluate(e=>e===document.activeElement || e.contains(document.activeElement)),
      'selecting a record from search moves the actual focus to the row');
    await page.keyboard.type('x');
    assert.equal(await search.inputValue(), 'DIDX', 'typing on the selected row cannot mutate the filter');
    await page.mouse.move(2,2);
    await page.waitForFunction(expected=>{
      const row=document.querySelector('[data-testid="bnk-row"]');
      return row && getComputedStyle(row).backgroundColor===expected;
    },dark?'rgb(32, 66, 64)':'rgb(224, 247, 245)');
    await row.hover();
    assert.equal(await row.evaluate(e=>getComputedStyle(e).backgroundColor),
      dark?'rgb(32, 66, 64)':'rgb(224, 247, 245)', 'hover does not erase the selected row');
    await section('HIRC objects').click();
    const pager = id('bnk-pagination'), next = pager.getByRole('button',{name:'Next page'}), prev = pager.getByRole('button',{name:'Previous page'});
    await pager.getByText('Page 1 / 2 · 167 items').waitFor();
    assert.ok(await prev.isDisabled());
    const firstObject = await row.getAttribute('aria-label');
    await next.click(); await pager.getByText('Page 2 / 2 · 167 items').waitFor();
    assert.ok(await next.isDisabled());
    const secondPageObject = await row.getAttribute('aria-label');
    assert.notEqual(secondPageObject, firstObject);
    await row.click();
    const objectId = secondPageObject.match(/\d+/)?.[0];
    assert.ok(objectId && (await id('bnk-inspector').textContent()).includes(objectId),'recycled row opens its own object');
    await prev.click(); await pager.getByText('Page 1 / 2 · 167 items').waitFor();
  } finally { await page.close(); }
}
(async()=>{
  for(const engine of [chromium,webkit]) {
    if(process.env.NSH_TEST_ENGINE && process.env.NSH_TEST_ENGINE!==engine.name())continue;
    const browser=await engine.launch(engine===chromium&&process.env.PLAYWRIGHT_CHROMIUM_CHANNEL
      ?{channel:process.env.PLAYWRIGHT_CHROMIUM_CHANNEL}:{});
    try { for(const width of [1440,650,390]) {
      await exercise(browser,width); console.log(`${engine.name()} ${width}: BNK list geometry, sorting, search, row selection and pagination passed`);
    }} finally { await browser.close(); }
  }
})().catch(error=>{console.error(error);process.exitCode=1;});
