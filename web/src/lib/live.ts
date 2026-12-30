import { create } from 'zustand'
import { cache, onSignedOut, refresh, send } from './api.ts'
import { toast } from './toast.ts'
import type { Event, Job, Metrics, SimJob, Status } from './types.ts'
import { applyLook } from './look.ts'

type Live = {
  connected: boolean
  tried: boolean
  status: Status | null
  metrics: Metrics | null
  /** The last minutes of CPU and memory, for the small charts. */
  trail: { cpu: number; ram: number }[]
  events: Event[]
  jobs: Record<string, Job>
  sim: SimJob | null
}
export const useLive = create<Live>(() => ({ connected: false, tried: false, status: null, metrics: null, trail: [], events: [], jobs: {}, sim: null }))

let socket: WebSocket | null = null
let wait = 500
let timer: ReturnType<typeof setTimeout> | undefined

export function connect() {
  clearTimeout(timer)
  if (socket && socket.readyState <= 1) return
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/ws`)
  socket = ws
  ws.onopen = () => {
    const again = useLive.getState().tried
    wait = 500
    useLive.setState({ connected: true, tried: true })
    // Anything may have changed while the connection was down.
    if (again) void cache.invalidateQueries()
  }
  ws.onmessage = (m) => {
    const { type, data } = JSON.parse(m.data as string) as { type: string; data: never }
    HANDLE[type]?.(data)
  }
  ws.onclose = () => {
    if (socket !== ws) return
    useLive.setState({ connected: false, tried: true })
    timer = setTimeout(again, wait)
    wait = Math.min(wait * 1.7, 10_000)
  }
}
/** A closed feed means a restart or an ended session. The program knows which. */
async function again() {
  const s = await send<{ signed_in: boolean }>('GET', '/api/session').catch(() => null)
  if (s && !s.signed_in) onSignedOut.run()
  else connect()
}
export function disconnect() {
  clearTimeout(timer)
  const ws = socket
  socket = null
  ws?.close()
  useLive.setState({ connected: false, tried: false, status: null, events: [], jobs: {}, sim: null })
}

const HANDLE: Record<string, (d: never) => void> = {
  status: (status: Status) => useLive.setState({ status }),
  metrics: (metrics: Metrics) => useLive.setState((s) => ({ metrics, trail: [...s.trail.slice(-59), { cpu: metrics.cpu, ram: metrics.ram }] })),
  event: (e: Event) => {
    useLive.setState((s) => (s.events.some((x) => x.key === e.key) ? s : { events: [e, ...s.events].slice(0, 400) }))
    if (e.level === 'error') toast.bad(e.message)
  },
  changed: (topic: string) => refresh(topic),
  job: (j: Job) => {
    useLive.setState((s) => {
      const jobs = { ...s.jobs, [j.job]: j }
      if (j.done >= j.total) setTimeout(() => useLive.setState((s) => ({ jobs: Object.fromEntries(Object.entries(s.jobs).filter(([k]) => k !== j.job)) })), 2500)
      return { jobs }
    })
  },
  sim: (sim: SimJob | null) => useLive.setState({ sim }),
  appearance: (look: object) => applyLook(look),
}
