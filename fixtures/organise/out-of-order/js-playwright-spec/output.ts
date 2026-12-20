import { expect, test } from '@playwright/test';

test.describe.configure({ mode: 'serial' });

test.describe('checkout', () => {
  test.use({ locale: 'en-GB' });

  test.beforeAll(async () => {
    await seed();
  });

  test.beforeEach(async ({ page }) => {
    await page.goto('/');
  });

  test.afterEach(async ({ page }) => {
    await page.close();
  });

  test('pays by card', async ({ page }) => {
    await openCheckout(page);
    await test.step('fill card', async () => {
      await page.getByLabel('Card').fill('4242');
    });
    await expect(page.getByText('Paid')).toBeVisible();
  });

  test.fixme('pays by voucher', async () => {});

  async function openCheckout(page: Page) {
    await page.goto('/checkout');
  }
});
