import { create } from 'zustand'

export type Look = {
  theme: 'obsidian' | 'frog' | 'midnight' | 'oled' | 'arctic' | 'custom'
  accent: string
  /** Only for the custom theme. */
  base: string
  back: 'aurora' | 'grid' | 'dots' | 'plain'
  /** 0 = solid panels, 100 = very clear. */
  glass: number
  /** 0..200 percent of the normal animation speed and strength. */
  motion: number
  reduced: boolean
  sidebar: 'roomy' | 'dense' | 'icons'
  charts: 'brand' | 'safe' | 'accent'
  mascot: 'full' | 'small' | 'off'
  font: 'inter' | 'geist'
  size: number
  compact: boolean
}
export const LOOK: Look = {
  theme: 'obsidian', accent: '', base: '#08090d', back: 'aurora', glass: 22, motion: 100, reduced: false,
  sidebar: 'roomy', charts: 'brand', mascot: 'full', font: 'inter', size: 16, compact: false,
}
export const THEMES: { key: Look['theme']; name: string; about: string; colors: [string, string, string, string] }[] = [
  { key: 'obsidian', name: 'Obsidian Purple', about: 'The original. Near black with violet light.', colors: ['#08090d', '#12141c', '#8b5cf6', '#b6f52b'] },
  { key: 'frog', name: 'Frog Green', about: 'Swamp at night. The mascot approves.', colors: ['#070a07', '#0f160f', '#a3e635', '#b6f52b'] },
  { key: 'midnight', name: 'Midnight Blue', about: 'Cool blue for long evenings.', colors: ['#060913', '#0f1628', '#4f8bff', '#8ab4ff'] },
  { key: 'oled', name: 'OLED Black', about: 'True black. Pixels off, bot on.', colors: ['#000000', '#09090c', '#8b5cf6', '#a78bfa'] },
  { key: 'arctic', name: 'Arctic White', about: 'A light theme that still means business.', colors: ['#f3f4f8', '#ffffff', '#7c3aed', '#4d7300'] },
  { key: 'custom', name: 'Custom', about: 'Your colors. Your consequences.', colors: ['#08090d', '#12141c', '#8b5cf6', '#a78bfa'] },
]

export const useLook = create<Look>(() => LOOK)
const hex = /^#[0-9a-f]{6}$/i
/** Relative brightness, to choose dark or light text on a color. */
export function bright(c: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const v = parseInt(c.slice(i, i + 2), 16) / 255
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

/** Puts a saved look on the page. Unknown or damaged values keep their default. */
export function applyLook(saved: object | null) {
  const v = { ...LOOK, ...(saved ?? {}) } as Look
  if (!THEMES.some((t) => t.key === v.theme)) v.theme = LOOK.theme
  if (!hex.test(v.accent)) v.accent = ''
  if (!hex.test(v.base)) v.base = LOOK.base
  const num = (x: number, lo: number, hi: number, d: number) => (Number.isFinite(x) ? Math.min(hi, Math.max(lo, x)) : d)
  v.glass = num(v.glass, 0, 100, LOOK.glass)
  v.motion = num(v.motion, 0, 200, LOOK.motion)
  v.size = num(v.size, 13, 20, LOOK.size)
  useLook.setState(v, true)

  const e = document.documentElement
  const custom = v.theme === 'custom'
  const light = v.theme === 'arctic' || (custom && bright(v.base) > 0.4)
  e.dataset.theme = v.theme
  e.dataset.tone = light ? 'light' : 'dark'
  e.dataset.back = v.back
  e.dataset.charts = v.charts
  e.dataset.font = v.font
  e.dataset.compact = v.compact ? 'yes' : 'no'
  e.dataset.motion = v.reduced || v.motion === 0 || matchMedia('(prefers-reduced-motion: reduce)').matches ? 'off' : 'on'
  e.style.fontSize = `${v.size}px`
  e.style.setProperty('--see', `${100 - v.glass * 0.7}%`)
  e.style.setProperty('--speed', String(v.motion / 100))
  const own: Record<string, string> = {}
  if (v.accent) {
    const on = bright(v.accent) > 0.36
    own['--accent'] = v.accent
    own['--accent2'] = light ? `color-mix(in oklab, ${v.accent} 80%, black)` : `color-mix(in oklab, ${v.accent} 72%, white)`
    own['--solid'] = on ? v.accent : `color-mix(in oklab, ${v.accent} 84%, black)`
    own['--on'] = on ? '#0b0c12' : '#ffffff'
  }
  if (custom) {
    const mix = (n: number) => `color-mix(in oklab, ${v.base} ${100 - n}%, ${light ? 'white' : 'color-mix(in oklab, white 88%, var(--accent))'})`
    own['--bg'] = v.base
    own['--side'] = mix(light ? 50 : 3)
    own['--surface'] = mix(light ? 85 : 6)
    own['--raised'] = mix(light ? 95 : 10)
  }
  for (const k of ['--accent', '--accent2', '--solid', '--on', '--bg', '--side', '--surface', '--raised']) own[k] ? e.style.setProperty(k, own[k]) : e.style.removeProperty(k)
  document.querySelector('meta[name=theme-color]')?.setAttribute('content', custom ? v.base : THEMES.find((t) => t.key === v.theme)!.colors[0])
}
