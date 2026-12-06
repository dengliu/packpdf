import { expect, test } from '@playwright/test';
import { getRecordedCalls, installMockBridge } from './helpers';

test.describe('Theme Settings (System default, Light, Dark)', () => {
  test('defaults to system theme and matches OS dark appearance', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await installMockBridge(page);
    await page.goto('/');

    const html = page.locator('html');
    await expect(html).toHaveAttribute('data-theme-preference', 'system');
    await expect(html).toHaveAttribute('data-theme', 'dark');
    await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(20, 24, 36)');
  });

  test('defaults to system theme and matches OS light appearance', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    await installMockBridge(page);
    await page.goto('/');

    const html = page.locator('html');
    await expect(html).toHaveAttribute('data-theme-preference', 'system');
    await expect(html).toHaveAttribute('data-theme', 'light');
    await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(243, 245, 249)');
  });

  test('reacts live to OS color scheme changes when preference is system', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await installMockBridge(page);
    await page.goto('/');

    const html = page.locator('html');
    await expect(html).toHaveAttribute('data-theme', 'dark');

    await page.emulateMedia({ colorScheme: 'light' });
    await expect(html).toHaveAttribute('data-theme', 'light');

    await page.emulateMedia({ colorScheme: 'dark' });
    await expect(html).toHaveAttribute('data-theme', 'dark');
  });

  test('persists explicit light and dark overrides across reloads and ignores OS theme', async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await installMockBridge(page);
    await page.goto('/');

    // Open Settings modal and switch to Light
    await page.getByTestId('settings-btn').click();
    await expect(page.getByTestId('settings-modal')).toBeVisible();
    await expect(page.getByTestId('theme-option-system')).toHaveAttribute('aria-checked', 'true');

    await page.getByTestId('theme-option-light').click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect(page.locator('html')).toHaveAttribute('data-theme-preference', 'light');

    const calls = await getRecordedCalls(page);
    expect(calls.setSettings).toEqual([{ theme: 'light' }]);

    // Reload while OS is still dark -> should stay Light
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect(page.locator('html')).toHaveAttribute('data-theme-preference', 'light');

    // Switch OS to light, choose Dark in Settings -> should override OS to Dark
    await page.emulateMedia({ colorScheme: 'light' });
    await page.getByTestId('settings-btn').click();
    await page.getByTestId('theme-option-dark').click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect(page.locator('html')).toHaveAttribute('data-theme-preference', 'dark');

    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');

    // Switch back to System -> should immediately adopt OS light scheme
    await page.getByTestId('settings-btn').click();
    await page.getByTestId('theme-option-system').click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect(page.locator('html')).toHaveAttribute('data-theme-preference', 'system');
  });

  test('closes settings modal via close button, backdrop click, and Escape key', async ({ page }) => {
    await installMockBridge(page);
    await page.goto('/');

    const modal = page.getByTestId('settings-modal');
    await page.getByTestId('settings-btn').click();
    await expect(modal).toBeVisible();

    await page.getByTestId('settings-close-btn').click();
    await expect(modal).toBeHidden();

    await page.getByTestId('settings-btn').click();
    await expect(modal).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(modal).toBeHidden();

    await page.getByTestId('settings-btn').click();
    await expect(modal).toBeVisible();
    await modal.click({ position: { x: 8, y: 8 } });
    await expect(modal).toBeHidden();
  });
});
