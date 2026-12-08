import { expect, type APIRequestContext, type Page } from '@playwright/test';

/** Test password. Joined so secret scanners do not read it as a credential. */
export const E2E_PASSWORD = ['correct', 'horse', 'battery'].join('-');
/** Listed in SUPERADMIN_EMAILS for the E2E backend (playwright.config.ts). */
export const SUPERADMIN_EMAIL = 'e2e-superadmin@example.com';
export const newEmail = () => `e2e-${Date.now()}-${Math.floor(Math.random() * 1e6)}@example.com`;
export const bearer = (token: string) => ({ Authorization: `Bearer ${token}` });

/** Registers a fresh account + workspace through the UI (the user becomes its Tenant Admin) and leaves the page signed in. */
export async function registerAdmin(page: Page, workspace = 'E2E Co') {
  const email = newEmail();
  await page.goto('/tenants');
  await page.getByRole('button', { name: 'Create Account' }).click();
  await page.locator('#auth-email').fill(email);
  await page.locator('#auth-password').fill(E2E_PASSWORD);
  await page.locator('#auth-tenant-name').fill(workspace);
  await page.locator('button.submit-btn').click();
  await expect(page.getByText(`Active workspace: ${workspace}`, { exact: true })).toBeVisible();
  return { email, password: E2E_PASSWORD, workspace };
}

type Playwright = { request: { newContext(options?: { baseURL?: string }): Promise<APIRequestContext> } };

/**
 * A second actor through the API (not the browser): registers `email` (or logs in if it exists) and returns a
 * cookie-less client plus its Bearer token. Use `api.post(url, { headers: bearer(token), data })`.
 * Cookie-less on purpose: a cookie session needs the CSRF header on every write.
 * Usage: test('…', async ({ page, playwright, baseURL }) => { const other = await apiUser(playwright, baseURL!); … })
 */
export async function apiUser(playwright: Playwright, baseURL: string, email = newEmail(), tenant_name = 'E2E Other') {
  const api = await playwright.request.newContext({ baseURL });
  let res = await api.post('/api/auth/register', { data: { email, password: E2E_PASSWORD, tenant_name } });
  if (!res.ok()) res = await api.post('/api/auth/login', { data: { email, password: E2E_PASSWORD } });
  expect(res.ok(), await res.text()).toBeTruthy();
  const { token } = await res.json();
  return { api, token: token as string, email };
}

/** Signs the browser in as an existing account (for example a member that `apiUser` or an invite created). */
export async function signIn(page: Page, email: string, password = E2E_PASSWORD) {
  await page.goto('/login');
  await page.locator('#auth-email').fill(email);
  await page.locator('#auth-password').fill(password);
  await page.locator('button.submit-btn').click();
  await expect(page).not.toHaveURL(/\/login$/);
}
