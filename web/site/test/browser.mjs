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
  await marker.click();
  const reader = dialog.locator('#reader');
  await dialog.locator('#reader:visible, button[data-action="read"]:visible').first().waitFor();
  if (!await reader.isVisible()) await dialog.locator('button[data-action="read"]').click();
  await reader.locator('[data-lens="owner"]').click();
  await reader.getByText(/We missed the last ferry by three minutes/).filter({ visible: true }).first().waitFor();
  await reader.locator('[data-lens="mother"]').click();
  await reader.getByText(/You kept the ticket/).filter({ visible: true }).first().waitFor();
  await page.getByRole('button', { name: 'Close demo' }).click();
  await page.locator('iframe').waitFor({ state: 'detached' });

  // The Garden supports an explicit no-WebGL test mode.
  await walk.evaluate((link) => { link.href += '&nowebgl'; });
  await walk.click();
  await dialog.locator('#notice').filter({ hasText: 'WebGL' }).waitFor();
  await dialog.locator('#name').filter({ hasText: 'The last ferry' }).waitFor();
  assert.equal(requests.filter((path) => path === '/garden.html').length, 3);
  assert.ok(requests.every((path) => /^\/(?:$|art\/|_astro\/|garden\.html$)/.test(path)));
  assert.deepEqual(errors, []);
});
