import { QueryClient, useQuery } from '@tanstack/react-query'
import { useCallback, useState } from 'react'
import { toast } from './toast.ts'

export class ApiError extends Error {
  status: number
  constructor(message: string, status: number) {
    super(message)
    this.status = status
  }
}

/** Kept in memory only. A page reload asks the server for it again. */
let csrf = ''
export const setCsrf = (v: string | null) => (csrf = v ?? '')
export const onSignedOut: { run: () => void } = { run: () => {} }

export type Opts = { sure?: boolean; body?: unknown; signal?: AbortSignal }

function problem(status: number, text: string): string {
  try {
    const e = JSON.parse(text).error
    if (typeof e === 'string') return e
  } catch {
    /* not JSON, handled below */
  }
  if (status === 413) return 'That file is too large'
  if (status >= 500) return 'The program ran into a problem. Look at System Logs for details'
  return text.replace(/^Failed to deserialize the JSON body into the target type: /, '').slice(0, 300) || `Request failed (${status})`
}

export async function send<T = unknown>(method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE', path: string, body?: unknown, { sure, signal }: Opts = {}): Promise<T> {
  let r: Response
  try {
    r = await fetch(path, {
      method,
      signal,
      headers: {
        ...(body !== undefined && { 'content-type': 'application/json' }),
        ...(method !== 'GET' && { 'x-csrf': csrf }),
        ...(sure && { 'x-confirm': 'yes' }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch (e) {
    if ((e as Error).name === 'AbortError') throw e
    throw new ApiError('TrustMeBro does not answer. Is the program running?', 0)
  }
  const text = await r.text()
  if (r.status === 401 && !path.startsWith('/api/login') && !path.startsWith('/api/session')) onSignedOut.run()
  if (!r.ok) throw new ApiError(problem(r.status, text), r.status)
  return (text ? JSON.parse(text) : null) as T
}

/** Uploads with progress. Text fields go before the files, the server reads them in order. */
export function upload<T = unknown>(path: string, files: { name: string; file: File }[], fields: Record<string, string> = {}, progress?: (share: number) => void): Promise<T> {
  return new Promise((ok, fail) => {
    const form = new FormData()
    for (const [k, v] of Object.entries(fields)) form.append(k, v)
    for (const f of files) form.append(f.name, f.file, f.file.name)
    const x = new XMLHttpRequest()
    x.open('POST', path)
    x.setRequestHeader('x-csrf', csrf)
    x.upload.onprogress = (e) => e.lengthComputable && progress?.(e.loaded / e.total)
    x.onerror = () => fail(new ApiError('The upload was interrupted', 0))
    x.onload = () => {
      if (x.status === 401) onSignedOut.run()
      if (x.status >= 200 && x.status < 300) ok(JSON.parse(x.responseText) as T)
      else fail(new ApiError(problem(x.status, x.responseText), x.status))
    }
    x.send(form)
  })
}

export const cache = new QueryClient({
  defaultOptions: {
    queries: { staleTime: 15_000, retry: (n, e) => n < 2 && !((e as ApiError).status >= 400 && (e as ApiError).status < 500), refetchOnWindowFocus: true },
  },
})

/** Reads an address and keeps it fresh: the server's `changed` messages refetch it. */
export function useApi<T>(path: string | null, every?: number) {
  return useQuery<T, ApiError>({
    queryKey: [path],
    queryFn: ({ signal }) => send<T>('GET', path!, undefined, { signal }),
    enabled: !!path,
    refetchInterval: every,
    placeholderData: (old) => old,
  })
}

const TOPICS: Record<string, string[]> = {
  groups: ['/api/groups', '/api/overview', '/api/defaults'],
  content: ['/api/content', '/api/storage', '/api/sources', '/api/overview'],
  stickers: ['/api/stickers', '/api/groups/'],
  sources: ['/api/sources', '/api/content'],
  schedule: ['/api/schedule', '/api/overview', '/api/groups'],
  overview: ['/api/overview'],
  settings: ['/api/settings', '/api/overview'],
  memories: ['/api/memories', '/api/members', '/api/groups/'],
  providers: ['/api/providers', '/api/overview'],
  rules: ['/api/rules'],
  sim: ['/api/sim'],
  mascot: ['/api/mascot'],
}
export function refresh(topic: string) {
  const at = TOPICS[topic]
  void cache.invalidateQueries({ predicate: (q) => !at || at.some((p) => String(q.queryKey[0]).startsWith(p)) })
}

/** Runs a change, shows what went wrong, and says when it worked. */
export function useAct() {
  const [busy, setBusy] = useState(false)
  const run = useCallback(async <T,>(job: () => Promise<T>, done?: string | ((r: T) => string | undefined)): Promise<T | undefined> => {
    setBusy(true)
    try {
      const r = await job()
      const text = typeof done === 'function' ? done(r) : done
      if (text) toast.ok(text)
      return r
    } catch (e) {
      toast.bad((e as Error).message)
      return undefined
    } finally {
      setBusy(false)
    }
  }, [])
  return [run, busy] as const
}

export const query = (o: Record<string, string | number | boolean | null | undefined>) => {
  const p = new URLSearchParams()
  for (const [k, v] of Object.entries(o)) if (v !== null && v !== undefined && v !== '') p.set(k, String(v))
  const s = p.toString()
  return s ? `?${s}` : ''
}
