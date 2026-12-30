import { create } from 'zustand'

export type Toast = { id: number; kind: 'ok' | 'bad' | 'info'; text: string; action?: { label: string; run: () => void } }
let next = 1
export const useToasts = create<{ list: Toast[]; drop: (id: number) => void }>((set) => ({
  list: [],
  drop: (id) => set((s) => ({ list: s.list.filter((t) => t.id !== id) })),
}))
function show(kind: Toast['kind'], text: string, action?: Toast['action']) {
  const id = next++
  useToasts.setState((s) => ({ list: [...s.list.filter((t) => t.text !== text).slice(-3), { id, kind, text, action }] }))
  setTimeout(() => useToasts.getState().drop(id), action || kind === 'bad' ? 8000 : 3600)
}
export const toast = {
  ok: (text: string, action?: Toast['action']) => show('ok', text, action),
  bad: (text: string) => show('bad', text),
  info: (text: string, action?: Toast['action']) => show('info', text, action),
}
