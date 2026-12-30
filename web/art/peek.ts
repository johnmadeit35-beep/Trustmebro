// Shows every look on one sheet, to check the drawing by eye.  node art/peek.ts out.png
import { chromium } from '@playwright/test'
import { MOODS, draw, frog, svg } from '../src/frog.ts'
const b = await chromium.launch()
const p = await b.newPage({ viewport: { width: 1200, height: 900 } })
await p.setContent(`<body style="margin:0;background:#191B26;display:grid;grid-template-columns:repeat(6,1fr);gap:8px;padding:8px;color:#fff;font:14px sans-serif">${Object.entries(MOODS).map(([k, v]) => `<div style="text-align:center">${svg(draw(frog(v)), '0 -80 512 592')}${k}</div>`).join('')}</body>`)
await p.screenshot({ path: process.argv[2] })
await b.close()
