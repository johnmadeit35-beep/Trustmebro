import { expect, test } from '@playwright/test'
import { PAGES, settled, watch } from './kit.ts'

// Only looks, so the pages can be opened side by side.
test.describe.configure({ mode: 'parallel' })
for (const [path, name, title] of PAGES)
  test(`${name} opens without errors`, async ({ page }) => {
    const bad = watch(page)
    await page.goto(path)
    await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible({ timeout: 15_000 })
    await settled(page)
    // Nothing may stick out sideways.
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0)
    await page.screenshot({ path: `e2e/.out/shots/${name}.png`, fullPage: true })
    expect(bad).toEqual([])
  })
