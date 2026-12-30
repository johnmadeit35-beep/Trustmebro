import { useMemo, useState } from 'react'
import { query, send, useApi } from './lib/api.ts'
import { useLive } from './lib/live.ts'
import type { Event } from './lib/types.ts'

export type Filter = { q: string; kind: string; level: string; group: number | null }
export const LEVELS = ['error', 'warning', 'success', 'info', 'debug'] as const

/** Saved events plus the live ones, newest first. While `frozen`, new ones wait and are only counted. */
export function useEvents(f: Filter, frozen: boolean) {
  const args = { q: f.q, kind: f.kind, level: f.level, group: f.group }
  const first = useApi<{ events: Event[]; kinds: string[] }>(`/api/events${query({ ...args, limit: 80 })}`)
  const [older, setOlder] = useState<{ key: string; list: Event[]; end: boolean }>({ key: '', list: [], end: false })
  const live = useLive((l) => l.events)
  const [mark, setMark] = useState<string | null>(null)
  const id = JSON.stringify(args)
  const more = older.key === id ? older : { key: id, list: [], end: false }
  const all = useMemo(() => {
    const fits = (e: Event) => (!f.kind || e.kind === f.kind) && (!f.level || f.level.split(',').includes(e.level)) && (f.group === null || e.group === f.group) && (!f.q || e.message.toLowerCase().includes(f.q.toLowerCase()))
    const seen = new Set<string>()
    return [...live.filter(fits), ...(first.data?.events ?? []), ...more.list].filter((e) => !seen.has(e.key) && seen.add(e.key)).sort((a, b) => b.at - a.at || b.key.localeCompare(a.key, undefined, { numeric: true }))
  }, [live, first.data, more.list, id]) // eslint-disable-line
  const cut = frozen && mark ? all.findIndex((e) => e.key === mark) : 0
  const shown = cut > 0 ? all.slice(cut) : all
  return {
    events: shown,
    waiting: Math.max(0, cut),
    kinds: first.data?.kinds ?? [],
    loading: !first.data && !first.error,
    error: first.error,
    freeze: (on: boolean) => setMark(on ? (all[0]?.key ?? null) : null),
    end: more.end,
    loadMore: async () => {
      const last = all.at(-1)
      if (!last) return
      const r = await send<{ events: Event[] }>('GET', `/api/events${query({ ...args, limit: 200, before: last.at })}`)
      setOlder({ key: id, list: [...more.list, ...r.events], end: r.events.length < 200 })
    },
    exportAs: (format: string) => `/api/events/export${query({ ...args, format })}`,
  }
}
