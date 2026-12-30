import { mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { defineConfig, devices } from '@playwright/test'
import { STATE } from './e2e/kit.ts'

// The tests drive the real program in demo mode, with its own empty folder. They never touch your data or Telegram.
const port = Number(process.env.TMB_E2E_PORT ?? 4555)
const home = (process.env.TMB_E2E_HOME ??= mkdtempSync(join(tmpdir(), 'trustmebro-e2e-')))
const exe = process.env.TMB_E2E_EXE ?? resolve(import.meta.dirname, '../target/debug', process.platform === 'win32' ? 'TrustMeBro.exe' : 'TrustMeBro')
export default defineConfig({
  testDir: 'e2e',
  outputDir: 'e2e/.out',
  // Files run side by side, each on its own part of the dashboard. What stops or restarts the program comes last.
  workers: 4,
  timeout: 45_000,
  reporter: [['line']],
  use: { actionTimeout: 7_000, baseURL: `http://127.0.0.1:${port}`, storageState: STATE, viewport: { width: 1440, height: 900 }, screenshot: 'only-on-failure', acceptDownloads: true },
  projects: [
    { name: 'setup', testMatch: /setup\.ts/, use: { storageState: { cookies: [], origins: [] } } },
    { name: 'desktop', testMatch: /(?<!phone|system|live)\.spec\.ts/, dependencies: ['setup'] },
    { name: 'phone', testMatch: /phone\.spec\.ts/, dependencies: ['setup'], use: { ...devices['Pixel 7'] } },
    { name: 'system', testMatch: /system\.spec\.ts/, dependencies: ['desktop', 'phone'] },
    { name: 'live', testMatch: /live\.spec\.ts/, dependencies: ['system'] },
  ],
  webServer: { command: `"${exe}" run`, url: `http://127.0.0.1:${port}/health`, reuseExistingServer: true, timeout: 90_000, env: { TMB_HOME: home, TMB_PORT: String(port), TELEGRAM_BOT_TOKEN: '', TELEGRAM_API_URL: `http://127.0.0.1:${port + 1000}` } },
})
