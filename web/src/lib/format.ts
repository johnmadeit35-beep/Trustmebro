export const nf = new Intl.NumberFormat('en-US')
const short = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 })
export const num = (n: number | null | undefined) => (n == null ? '–' : Math.abs(n) >= 10_000 ? short.format(n) : nf.format(Math.round(n)))
export const plural = (n: number, one: string, many = `${one}s`) => `${nf.format(n)} ${n === 1 ? one : many}`
export function bytes(n: number | null | undefined) {
  if (n == null) return '–'
  const u = ['B', 'KB', 'MB', 'GB', 'TB']
  let i = 0
  while (n >= 1024 && i < u.length - 1) (n /= 1024), i++
  return `${n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1)} ${u[i]}`
}
export const ms = (n: number | null | undefined) => (n == null ? '–' : n >= 10_000 ? `${Math.round(n / 1000)} s` : n >= 1000 ? `${(n / 1000).toFixed(1)} s` : `${Math.round(n)} ms`)
export const now = () => Math.floor(Date.now() / 1000)

/** "3 min", "5 h 20 min", "2 days". */
export function span(s: number, parts = 1) {
  s = Math.max(0, Math.round(s))
  const all: [number, string, string][] = [[86400, 'day', 'days'], [3600, 'h', 'h'], [60, 'min', 'min'], [1, 's', 's']]
  const out: string[] = []
  for (const [n, one, many] of all) {
    if (s >= n || (n === 1 && !out.length)) {
      const k = Math.floor(s / n)
      out.push(`${k} ${k === 1 ? one : many}`)
      s -= k * n
      if (out.length === parts) break
    } else if (out.length) break
  }
  return out.join(' ')
}
export function ago(t: number | null | undefined, at = now()) {
  if (!t) return 'never'
  const d = at - t
  return Math.abs(d) < 45 ? 'just now' : d > 0 ? `${span(d)} ago` : `in ${span(-d)}`
}
export const clock = (t: number, seconds = false) => new Date(t * 1000).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', ...(seconds && { second: '2-digit' }) })
export const day = (t: number) => new Date(t * 1000).toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' })
export const when = (t: number) => {
  const [a, b] = [new Date(t * 1000), new Date()]
  const days = Math.round((new Date(a).setHours(0, 0, 0, 0) - b.setHours(0, 0, 0, 0)) / 86400_000)
  return `${days === 0 ? 'Today' : days === 1 ? 'Tomorrow' : days === -1 ? 'Yesterday' : day(t)} ${clock(t)}`
}
/** 09:05:07 */
export function countdown(s: number) {
  s = Math.max(0, Math.floor(s))
  return [Math.floor(s / 3600), Math.floor((s % 3600) / 60), s % 60].map((n) => String(n).padStart(2, '0'))
}
/** Seconds to the value of a datetime-local field, and back. */
export const toField = (t: number) => {
  const d = new Date(t * 1000)
  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16)
}
export const fromField = (v: string) => Math.floor(new Date(v).getTime() / 1000)
export const title = (s: string) => s.replace(/_/g, ' ').toLowerCase().replace(/^\w/, (c) => c.toUpperCase())
export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(' ')
export const percent = (x: number) => `${Math.round(x * 100)}%`
