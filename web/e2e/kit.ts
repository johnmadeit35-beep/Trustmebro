import type { Page } from '@playwright/test'

export const PASSWORD = 'correct horse battery'
/** Where the signed-in browser is kept: one file per program, outside the folder Playwright empties at each start. */
export const STATE = `e2e/.state/owner-${process.env.TMB_E2E_PORT ?? 4555}.json`
/** Address, name and heading. The heading proves that the page itself opened and not the sign-in or an error page. */
export const PAGES = [
  ['/', 'overview', /^(Good (morning|afternoon|evening)|Still awake)/], ['/live', 'live', 'Live Activity'], ['/groups', 'groups', 'Groups'], ['/brain', 'brain', 'AI Brain'], ['/personality', 'personality', 'Personality'],
  ['/simulator', 'simulator', 'Brain Simulator'], ['/intelligence', 'intelligence', 'Group Intelligence'], ['/memory', 'memory', 'Memory Explorer'], ['/stickers', 'stickers', 'Sticker Studio'], ['/library', 'library', 'Media Library'],
  ['/sources', 'sources', 'Content Sources'], ['/automation', 'automation', 'Automation Builder'], ['/schedule', 'schedule', 'Scheduling'], ['/analytics', 'analytics', 'Analytics'], ['/providers', 'providers', 'AI Providers'],
  ['/logs', 'logs', 'System Logs'], ['/settings', 'settings', 'Settings'], ['/appearance', 'appearance', 'Appearance'], ['/security', 'security', 'Security'],
] as const
/** Collects everything a visitor would never see but a developer should: script errors and failed requests. */
export function watch(page: Page) {
  const bad: string[] = []
  page.on('pageerror', (e) => bad.push(`error: ${e.message}`))
  page.on('console', (m) => m.type() === 'error' && bad.push(`console: ${m.text().slice(0, 300)}`))
  page.on('response', (r) => r.status() >= 400 && bad.push(`${r.status()} ${r.request().method()} ${new URL(r.url()).pathname}`))
  return bad
}
export const settled = async (page: Page) => {
  await page.waitForLoadState('networkidle').catch(() => {})
  await page.waitForTimeout(350)
}

/** Presses the button of the "are you sure" window. */
export const yes = async (page: Page, name: string | RegExp) => {
  const d = page.getByRole('alertdialog')
  await d.getByRole('button', { name, exact: typeof name === 'string' }).click()
  await d.waitFor({ state: 'hidden' })
}
export const pick = async (page: Page, label: string | RegExp, option: string | RegExp, inside: { getByRole: Page['getByRole'] } = page) => {
  await inside.getByRole('combobox', { name: label }).first().click()
  await page.getByRole('option', { name: option }).first().click()
}
export const toast = (page: Page, text: string | RegExp, timeout = 15_000) => page.getByRole('region', { name: 'Notifications' }).getByText(text).first().waitFor({ timeout })
/** Calls the program the way the page does, to compare what is shown with what is stored. */
export const api = async <T = any>(page: Page, path: string): Promise<T> => (await page.request.get(path)).json()

/** A 1x1 picture is refused as too small, so tests draw a real one. The seed makes each picture different. */
export async function png(page: Page, seed: number, size = 320): Promise<Buffer> {
  const url = await page.evaluate(([seed, size]) => {
    const c = document.createElement('canvas')
    c.width = c.height = size
    const g = c.getContext('2d')!
    let x = seed
    for (let i = 0; i < 24; i++) {
      x = (x * 48271) % 2147483647
      g.fillStyle = `hsl(${x % 360} 80% ${30 + (x % 40)}%)`
      g.fillRect(x % size, (x >> 8) % size, 40 + (x % 120), 40 + ((x >> 4) % 120))
    }
    return c.toDataURL('image/png')
  }, [seed, size])
  return Buffer.from(url.split(',')[1], 'base64')
}
