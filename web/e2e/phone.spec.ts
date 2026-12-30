import { expect, test } from '@playwright/test'
import { PAGES, settled, watch } from './kit.ts'

test.describe.configure({ mode: 'parallel' })
for (const [path, name, title] of PAGES)
  test(`${name} fits on a phone`, async ({ page }) => {
    const bad = watch(page)
    await page.goto(path)
    await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible({ timeout: 15_000 })
    await settled(page)
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0)
    await page.screenshot({ path: `e2e/.out/shots/phone-${name}.png` })
    expect(bad).toEqual([])
  })
test('the menu opens and closes on a phone', async ({ page }) => {
  await page.goto('/')
  await settled(page)
  await page.getByRole('button', { name: /menu|navigation/i }).first().click()
  await page.waitForTimeout(350)
  await page.screenshot({ path: 'e2e/.out/shots/phone-menu.png' })
  await page.getByRole('link', { name: 'Sticker Studio' }).click()
  await expect(page).toHaveURL(/stickers/)
  await expect(page.getByRole('heading', { level: 1, name: 'Sticker Studio' })).toBeVisible()
})
