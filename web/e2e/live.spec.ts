import { execFileSync } from 'node:child_process'
import { expect, test } from '@playwright/test'
import { fakeAi } from './fake-ai.ts'
import { OWNER, TOKEN, fakeTelegram } from './fake-telegram.ts'
import { api, settled, watch, yes } from './kit.ts'

// The last test: it turns the demo off. The program is told in playwright.config.ts to look for Telegram at this address.
test('going live: connect, join, answer, send a video, import stickers, stop', async ({ page }) => {
  test.setTimeout(120_000)
  const bad = watch(page)
  await page.goto('/settings')
  await settled(page)
  const webp = Buffer.from((await page.evaluate(() => { const c = document.createElement('canvas'); c.width = c.height = 512; const g = c.getContext('2d')!; g.fillStyle = '#7c3aed'; g.arc(256, 256, 200, 0, 7); g.fill(); return c.toDataURL('image/webp') })).split(',')[1], 'base64')
  const tg = await fakeTelegram(Number(process.env.TMB_E2E_PORT ?? 4555) + 1000, webp)
  const ai = await fakeAi()
  try {
    await page.getByLabel('Bot token').fill(TOKEN)
    await page.getByRole('button', { name: 'Check and save' }).click()
    await expect(page.getByText('@trustmebro_bot').first()).toBeVisible()
    await page.getByLabel('Your Telegram ID').fill(String(OWNER))
    await page.getByRole('button', { name: 'Save the ID' }).click()
    await expect(page.getByText('Token saved')).toBeVisible()
    const mine = page.getByRole('switch', { name: 'Only you may add the bot to groups' })
    await mine.click()
    await expect(mine).toBeChecked()
    await expect.poll(async () => (await api(page, '/api/settings')).telegram.owner_id).toBe(OWNER)
    // Whatever the page knows, the token is not part of it.
    expect(JSON.stringify(await api(page, '/api/settings'))).not.toContain(TOKEN)
    await page.getByRole('radio', { name: /Production/ }).click()
    await yes(page, 'Go live')
    await expect.poll(async () => (await api(page, '/api/overview')).status.state, { timeout: 20_000 }).toBe('online')
    await expect(page.getByText('Demo', { exact: true }).first()).toHaveCount(1)
    expect(await api(page, '/api/groups')).toEqual([])

    tg.join()
    await expect.poll(() => tg.sent().length, { timeout: 15_000 }).toBeGreaterThan(0)
    expect(tg.sent()[0].text).toContain('im trustmebro')
    await page.goto('/groups')
    await expect(page.getByText('The Pond').first()).toBeVisible()
    await settled(page)
    await page.screenshot({ path: 'e2e/.out/shots/live-group.png' })

    // Without any AI provider a scripted line answers, with one the model does.
    const first = tg.says(501, 'Waffle', '@trustmebro_bot are you awake')
    await expect.poll(() => tg.sent().some((s) => s.to === first), { timeout: 15_000 }).toBe(true)
    await page.goto('/providers')
    await page.getByRole('button', { name: 'Add provider' }).first().click()
    const d = page.getByRole('dialog')
    await d.getByRole('button', { name: /Custom/ }).click()
    await d.getByRole('textbox', { name: 'Name' }).fill('Pond')
    await d.getByLabel('Address').fill(ai.url)
    await d.getByLabel('API key').fill(ai.key)
    await d.getByRole('button', { name: 'Connect and test' }).click()
    await expect(d).toBeHidden({ timeout: 15_000 })
    const id = (await api(page, '/api/providers')).providers[0].id
    const csrf = (await api(page, '/api/session')).csrf
    await page.request.patch(`/api/providers/${id}`, { data: { free_models: ['frog-large', 'frog-mini'] }, headers: { 'x-csrf': csrf } })
    const second = tg.says(502, 'Pixel', '@trustmebro_bot he said five minutes three hours ago')
    await expect.poll(() => tg.sent().find((s) => s.to === second)?.text, { timeout: 15_000 }).toMatch(/calendar|timezone/)

    // A video from this computer goes out as a playable video, after two confirmations.
    await page.goto('/library')
    await settled(page)
    await page.getByRole('button', { name: 'Upload' }).first().click()
    const film = test.info().outputPath('pond.mov')
    execFileSync('ffmpeg', ['-v', 'error', '-f', 'lavfi', '-i', 'testsrc2=duration=2:size=360x640:rate=24', '-c:v', 'mpeg4', film])
    await page.locator('input[type=file]').first().setInputFiles(film)
    await expect.poll(async () => (await api(page, '/api/content')).items.length, { timeout: 20_000 }).toBeGreaterThan(0)
    await page.keyboard.press('Escape')
    const item = (await api(page, '/api/content')).items[0].id
    await page.request.patch('/api/content', { data: { ids: [item], set: { status: 'approved' } }, headers: { 'x-csrf': csrf } })
    const group = (await api(page, '/api/groups'))[0].id
    expect((await page.request.post(`/api/content/${item}/send`, { data: { groups: [group] }, headers: { 'x-csrf': csrf } })).status()).toBe(428)
    expect((await page.request.post(`/api/content/${item}/send`, { data: { groups: [group] }, headers: { 'x-csrf': csrf, 'x-confirm': 'yes' } })).status()).toBe(200)
    await expect.poll(() => tg.calls.some((c) => c.method === 'sendvideo' && c.size > 2000 && c.body.supports_streaming === 'true'), { timeout: 15_000 }).toBe(true)

    await page.goto('/stickers')
    await settled(page)
    await page.getByRole('button', { name: 'Add stickers' }).first().click()
    await page.getByPlaceholder('https://t.me/addstickers/...').fill('https://t.me/addstickers/pondlife')
    await page.getByRole('button', { name: 'Import', exact: true }).click()
    await expect(page.getByText('Pond Life').first()).toBeVisible({ timeout: 20_000 })

    // Real numbers only: what was sent just now, and nothing invented.
    const o = await api(page, '/api/overview')
    expect(o.status.mode).toBe('production')
    expect(o.today.sent ?? o.today.messages).toBeLessThan(20)
    await page.goto('/')
    await settled(page)
    await page.screenshot({ path: 'e2e/.out/shots/live-overview.png', fullPage: true })

    await page.getByRole('button', { name: 'Emergency stop' }).click()
    await yes(page, /stop/i)
    await expect.poll(async () => (await api(page, '/api/overview')).status.state).toBe('stopped')
    const n = tg.sent().length
    tg.says(501, 'Waffle', '@trustmebro_bot hello')
    await page.waitForTimeout(4000)
    expect(tg.sent().length).toBe(n)
    expect(bad.filter((b) => !b.includes('428'))).toEqual([])
  } finally {
    await tg.stop()
    await ai.stop()
  }
})
