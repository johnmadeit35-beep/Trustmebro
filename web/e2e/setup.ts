import { expect, test as setup } from '@playwright/test'
import { PASSWORD, STATE } from './kit.ts'

setup('the owner creates a password and signs in', async ({ page }) => {
  await page.goto('/')
  const words = page.locator('input[type=password]')
  await expect(words.first()).toBeVisible({ timeout: 20_000 })
  for (const w of await words.all()) await w.fill(PASSWORD)
  await page.screenshot({ path: 'e2e/.out/shots/welcome.png' })
  await page.keyboard.press('Enter')
  await expect(page.getByRole('navigation').first()).toBeVisible({ timeout: 20_000 })
  await page.context().storageState({ path: STATE })
})
