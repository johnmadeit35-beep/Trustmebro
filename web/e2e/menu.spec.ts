import { expect, test } from '@playwright/test'
import { PAGES, settled, watch } from './kit.ts'

// The other tests load each page fresh. A person clicks through, so what one page leaves in the cache meets the next one.
test('every page can be reached from every other through the menu', async ({ page }) => {
  test.setTimeout(120_000)
  const bad = watch(page)
  await page.goto('/')
  await settled(page)
  const menu = page.getByRole('navigation', { name: 'Main' })
  const order = [...PAGES, ...[...PAGES].reverse(), ...PAGES.filter((_, i) => i % 3 === 0), ...PAGES.filter((_, i) => i % 3 === 1)]
  for (const [path, , title] of order) {
    await menu.locator(`a[href="${path}"]`).click()
    await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible()
    await page.waitForTimeout(120)
  }
  expect(bad).toEqual([])
})
