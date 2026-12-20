import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const dist = new URL('../dist/', import.meta.url);
const origin = 'https://garden.test';

// Fulfil every request from the build. No test server or owner service.
async function open(page) {
  const requests = [];
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    const file = new URL('.' + (url.pathname === '/' ? '/index.html' : url.pathname), dist);
    if (url.origin !== origin || !file.href.startsWith(dist.href)) {
      errors.push('Unexpected request outside the static site');
      return route.abort();
    }
    requests.push(url.pathname);
    return route.fulfill({ path: fileURLToPath(file) });
  });
  await page.goto(origin);
  await page.evaluate(() => document.fonts.ready);
  return { requests, errors };
}

test('the landing page and the offline Garden work together', { timeout: 120_000 }, async (t) => {
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ reducedMotion: 'reduce' });
  const { requests, errors } = await open(page);
  const dialog = page.frameLocator('#demo iframe');

  for (const [width, height] of [[320, 568], [390, 844], [768, 1024], [1440, 900]]) {
    await page.setViewportSize({ width, height });
    assert.equal(await page.evaluate(() => document.body.scrollWidth), width);
    if (width === 390) {
      await page.locator('.mobile-nav summary').click();
      await page.getByRole('link', { name: 'FAQ', exact: true }).click();
      assert.equal(await page.locator('.mobile-nav').getAttribute('open'), null);
    }
  }
  await page.getByRole('radio', { name: 'My memories' }).focus();
  await page.keyboard.press('ArrowRight');
  assert.match(await page.locator('.passage:visible').innerText(), /You kept the ticket/);
  await page.keyboard.press('ArrowRight');
  assert.match(await page.locator('.passage:visible').innerText(), /29 April 2021/);

  await page.getByRole('button', { name: 'Moonrise' }).click();
  await page.locator('.hero[data-light="moonrise"]').waitFor();
  assert.ok(!requests.includes('/garden.html'));
  assert.equal(await page.locator('iframe').count(), 0);

  const read = page.getByRole('link', { name: 'Open the reading room' });
  await read.click();
  await dialog.locator('#name').filter({ hasText: 'The last ferry' }).waitFor();
  await page.getByRole('button', { name: 'Close demo' }).click();
  await page.locator('iframe').waitFor({ state: 'detached' });
  assert.ok(await read.evaluate((link) => document.activeElement === link));

  const walk = page.getByRole('link', { name: 'Explore the garden' });
  await walk.click();
  const marker = dialog.locator('.sg-marker').filter({ hasText: 'The last ferry' }).first();
  await marker.waitFor({ timeout: 60_000 });
  assert.equal(await dialog.locator('select[data-ui="light"]').inputValue(), 'Moonrise');
  assert.match(await marker.getAttribute('aria-label'), /2 paths/);
  const action = (name) => dialog.locator('[data-action="' + name + '"]');
  const clue = dialog.locator('[data-ui="clue"]');
  const score = dialog.locator('audio[data-ui="score"]');
  const piano = dialog.locator('[data-ui="piano"]');
  const nature = dialog.locator('[data-ui="nature"]');
  await action('menu').click();
  assert.equal(await score.getAttribute('src'), null);
  assert.equal(await nature.isChecked(), false);
  await nature.check();
  assert.equal(await score.getAttribute('src'), null);
  await piano.click();
  await score.waitForFunction(song => song.loop && !song.paused && song.currentTime > 0);
  assert.match(await score.getAttribute('src'), /^blob:/);
  await action('resume').click();
  await action('wander').click();
  assert.equal(await dialog.locator('[data-ui="title"]').innerText(), 'The last ferry');
  assert.equal(await clue.innerText(), 'Pinned memory');
  await action('read').click();
  await dialog.locator('#reader-title').waitFor();
  await score.waitForFunction(song => song.paused);
  await page.keyboard.press('Escape');
  await score.waitForFunction(song => !song.paused);
  await action('menu').click();
  await piano.click();
  assert.ok(await score.evaluate(song => song.paused));
  assert.ok(await nature.isChecked());
  await nature.uncheck();
  assert.ok(await dialog.locator('[data-ui="soundError"]').isHidden());
  await action('resume').click();
  await action('continue').click();
  assert.equal(await clue.innerText(), 'Reflection on “The last ferry”');
  await action('previousStop').click();
  assert.equal(await clue.innerText(), 'Pinned memory');
  await page.keyboard.press('ArrowRight');
  assert.equal(await clue.innerText(), 'Reflection on “The last ferry”');
  await page.keyboard.press('g');
  assert.equal(await clue.innerText(), '#mementos in common with “The last ferry”');
  await action('album').click();
  const studies = dialog.locator('[data-ui="studies"] button');
  assert.deepEqual(await studies.locator('strong').allTextContents(),
    ['The last ferry', 'A little longer on the pier', 'A letter in spring']);
  await studies.last().focus();
  assert.equal(await studies.last().getAttribute('data-lit'), '');
  await action('returnHome').click();
  await action('wander').waitFor();
  await marker.click();
  await page.keyboard.press('c');
  const paths = dialog.locator('#eden-paths');
  await paths.waitFor();
  assert.match(await paths.innerText(), /Reflection on this memory/);
  await page.keyboard.press('ArrowRight');
  assert.match(await paths.innerText(), /Shared tag · #mementos/);
  await paths.locator('[data-action="follow"]').click();
  assert.equal(await dialog.locator('[data-ui="title"]').innerText(), 'A letter in spring');
  await dialog.locator('[data-action="retrace"]').click();
  assert.equal(await dialog.locator('[data-ui="title"]').innerText(), 'The last ferry');

  await page.keyboard.press('q');
  const question = dialog.locator('#ask-question');
  assert.ok(await question.evaluate(input => input === document.activeElement));
  await question.fill('What did we keep from the ferry?');
  await question.press('Enter');
  const ferry = dialog.locator('#ask-results .ask-entry').filter({ hasText: 'The last ferry' });
  await ferry.locator('.ask-row').click();
  await dialog.locator('#reader-title').waitFor();
  await page.keyboard.press('Escape');
  await ferry.getByRole('button', { name: 'Visit The last ferry in the Garden' }).click();
  await dialog.locator('#ask').waitFor({ state: 'hidden' });
  assert.equal(await dialog.locator('[data-ui="title"]').innerText(), 'The last ferry');
  const reader = dialog.locator('#reader');
  await dialog.locator('#reader:visible, button[data-action="read"]:visible').first().waitFor();
  if (!await reader.isVisible()) await dialog.locator('button[data-action="read"]').click();
  await reader.locator('.rlens summary').click();
  await reader.locator('[data-lens="owner"]').click();
  await reader.getByText(/We missed the last ferry by three minutes/).filter({ visible: true }).first().waitFor();
  await reader.locator('.rlens summary').click();
  await reader.locator('[data-lens="mother"]').click();
  await reader.getByText(/You kept the ticket/).filter({ visible: true }).first().waitFor();
  await reader.locator('.rlens summary').click();
  await reader.getByRole('tab', { name: 'Sources' }).click();
  await reader.getByRole('heading', { name: 'This record' }).waitFor();
  assert.equal(await reader.locator('[data-curate="archive"], [data-curate="restore"]').count(), 0);
  assert.equal(await dialog.locator('#memory-collection').isHidden(), true);
  await page.getByRole('button', { name: 'Close demo' }).click();
  await page.locator('iframe').waitFor({ state: 'detached' });

  await walk.evaluate((link) => { link.href += '&nowebgl'; });
  await walk.click();
  await dialog.locator('#notice').filter({ hasText: 'WebGL' }).waitFor();
  await dialog.locator('#name').filter({ hasText: 'The last ferry' }).waitFor();
  await dialog.locator('[data-view="ask"]').click();
  await question.fill('Mira');
  await question.press('Enter');
  await dialog.locator('#ask-results').getByText('The lemon tree').waitFor();
  assert.equal(await dialog.locator('.ask-walk').count(), 0);
  assert.equal(requests.filter((path) => path === '/garden.html').length, 3);
  assert.ok(requests.every((path) => /^\/(?:$|art\/|_astro\/|garden\.html$)/.test(path)));
  assert.deepEqual(errors, []);
});
