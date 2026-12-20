import { expect, test } from '@playwright/test';

test.describe('checkout', () => {
  test('pays by card', async ({ page }) => {
    await openCheckout(page);
    await test.step('fill card', async () => {
      await page.getByLabel('Card').fill('4242');
    });
    await expect(page.getByText('Paid')).toBeVisible();
  });

  test.afterEach(async ({ page }) => {
    await page.close();
  });

  test.use({ locale: 'en-GB' });

  async function openCheckout(page: Page) {
    await page.goto('/checkout');
  }

  test.beforeEach(async ({ page }) => {
    await page.goto('/');
  });

  test.fixme('pays by voucher', async () => {});

  test.beforeAll(async () => {
    await seed();
  });
});

test.describe.configure({ mode: 'serial' });
