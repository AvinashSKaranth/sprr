import { expect, test } from '@playwright/test';
import { E2E_PASSWORD } from './helpers';

test('register, manage workspace, inspect team role, switch language, sign out', async ({ page }) => {
  const email = `e2e-${Date.now()}@example.com`;
  await page.goto('/tenants');
  await expect(page.getByRole('heading', { name: 'Authentication Required' })).toBeVisible();

  await page.getByRole('button', { name: 'Create Account' }).click();
  await page.locator('#auth-email').fill(email);
  await page.locator('#auth-password').fill(E2E_PASSWORD);
  await page.locator('#auth-tenant-name').fill('E2E Co');
  await page.locator('button.submit-btn').click();

  await expect(page.getByText('Active workspace: E2E Co', { exact: true })).toBeVisible();

  // Admin sees the team page with Tenant Admin role.
  await page.getByRole('link', { name: 'Team & Roles' }).click();
  await page.getByRole('tab', { name: 'Roles' }).click();
  await expect(page.getByRole('link', { name: /^Tenant Admin\b/ })).toBeVisible();

  await page.getByLabel('Language').selectOption('de');
  await page.getByRole('button', { name: 'Abmelden' }).click();
  await page.goto('/tenants');
  await expect(page.getByRole('heading', { name: 'Anmeldung erforderlich' })).toBeVisible();
  await page.getByLabel('Sprache').selectOption('en');
});
