import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: {
    // The page may only load fonts and scripts from its own address, so nothing is packed into data: links.
    assetsInlineLimit: 0, target: 'es2022', chunkSizeWarningLimit: 700 },
  // `npm run dev` talks to a running TrustMeBro.exe.
  server: { port: 5173, proxy: { '/api': { target: process.env.TMB_URL ?? 'http://localhost:3000', ws: true } } },
  test: { environment: 'jsdom', include: ['src/**/*.test.{ts,tsx}'] },
})
