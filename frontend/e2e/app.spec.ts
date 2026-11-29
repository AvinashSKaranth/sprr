import { expect, test } from '@playwright/test';

test('register, create and edit an item, switch language, sign out', async ({ page }) => {
  const email = `e2e-${Date.now()}@example.com`;
  await page.goto('/items');
  await expect(page.getByRole('heading', { name: 'Authentication Required' })).toBeVisible();

  await page.getByRole('button', { name: 'Create Account' }).click();
  await page.locator('#auth-email').fill(email);
  await page.locator('#auth-password').fill('correct-horse-battery');
  await page.locator('#auth-tenant-name').fill('E2E Co');
  await page.locator('button.submit-btn').click();

  await page.getByRole('button', { name: '+ New Item' }).click();
  await page.locator('#create-title').fill('First item');
  await page.getByRole('button', { name: 'Create Item' }).click();
  await expect(page.getByText('First item')).toBeVisible();

  await page.getByRole('button', { name: 'Edit' }).first().click();
  await page.locator('#edit-title').fill('Renamed item');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('Renamed item')).toBeVisible();

  // Admin sees the team page; the permission matrix renders.
  await page.getByRole('link', { name: 'Team & Roles' }).click();
  await page.getByRole('button', { name: /^Admin/ }).click();
  await expect(page.getByLabel('Items read')).toBeChecked();

  await page.getByLabel('Language').selectOption('de');
  await page.getByRole('button', { name: 'Abmelden' }).click();
  await page.goto('/items');
  await expect(page.getByRole('heading', { name: 'Anmeldung erforderlich' })).toBeVisible();
  await page.getByLabel('Sprache').selectOption('en');
});
