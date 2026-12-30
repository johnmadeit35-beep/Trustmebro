import type { ReactNode } from 'react'
import { Moon, Octagon, Pause, Play, RotateCcw, Volume2, VolumeX } from 'lucide-react'
import { send, useAct } from './lib/api.ts'
import { ago, title } from './lib/format.ts'
import { useLive } from './lib/live.ts'
import type { Status } from './lib/types.ts'
import { Button, Menu, confirm } from './ui.tsx'

export const STATE: Record<Status['state'], { text: string; tone: 'ok' | 'warn' | 'bad' | 'plain' | 'accent' }> = {
  online: { text: 'Online', tone: 'ok' },
  silent: { text: 'Silent mode', tone: 'accent' },
  paused: { text: 'Paused', tone: 'warn' },
  connecting: { text: 'Connecting', tone: 'warn' },
  no_token: { text: 'No bot token', tone: 'plain' },
  stopped: { text: 'Stopped', tone: 'bad' },
}
export const stateText = (s: Status | null) => (!s ? 'Connecting' : s.state === 'paused' && s.paused_until ? `Paused, back ${ago(s.paused_until)}` : STATE[s.state].text)

export const control = async (action: string, value?: unknown, sure?: boolean) => {
  const status = await send<Status>('POST', '/api/control', { action, value }, { sure })
  if (status?.state) useLive.setState({ status })
}
export async function emergency(act: ReturnType<typeof useAct>[0]) {
  if (!(await confirm({ title: 'Stop everything now?', body: 'The bot goes offline at once and sends nothing more, in any group. It stays off after a restart until you press Start.', yes: 'Emergency stop', bad: true }))) return
  await act(() => control('emergency_stop', undefined, true), 'Everything is stopped')
}
export function PauseMenu({ children, align }: { children: ReactNode; align?: 'start' | 'end' }) {
  const [act] = useAct()
  const pause = (m: number | null, text: string) => void act(() => control('pause', m), text)
  return (
    <Menu
      align={align}
      trigger={children}
      items={[
        { label: 'For 15 minutes', icon: Pause, run: () => pause(15, 'Paused for 15 minutes') },
        { label: 'For 1 hour', icon: Pause, run: () => pause(60, 'Paused for an hour') },
        { label: 'For 8 hours', icon: Moon, run: () => pause(480, 'Paused for 8 hours') },
        { label: 'Until I resume it', icon: Pause, run: () => pause(null, 'Paused until you resume it') },
      ]}
    />
  )
}
/** The one button that fits the current state. */
export function MainSwitch({ size = 'md' as 'sm' | 'md' }) {
  const s = useLive((l) => l.status)
  const [act, busy] = useAct()
  if (!s || s.state === 'no_token') return null
  if (s.stopped) return <Button size={size} look="solid" icon={Play} busy={busy} onClick={() => void act(() => control('start'), 'The bot is starting')}>Start bot</Button>
  if (s.paused) return <Button size={size} look="solid" icon={Play} busy={busy} onClick={() => void act(() => control('resume'), 'Back to work')}>Resume</Button>
  return (
    <PauseMenu>
      <Button size={size} icon={Pause} busy={busy}>Pause</Button>
    </PauseMenu>
  )
}
export function useControls() {
  const [act] = useAct()
  const s = useLive((l) => l.status)
  return {
    silent: () => void act(() => control('silent'), s?.silent ? 'Silent mode is off' : 'Silent mode is on. The bot listens and says nothing'),
    restart: () => void act(() => control('restart'), 'Restarting the connection'),
    stop: () => void emergency(act),
    status: s,
  }
}
export function RestartButton() {
  const [act, busy] = useAct()
  return <Button icon={RotateCcw} busy={busy} onClick={() => void act(() => control('restart'), 'Restarting the connection')}>Restart</Button>
}
export function SilentButton() {
  const s = useLive((l) => l.status)
  const [act, busy] = useAct()
  return (
    <Button icon={s?.silent ? Volume2 : VolumeX} look={s?.silent ? 'soft' : 'line'} aria-pressed={!!s?.silent} busy={busy} onClick={() => void act(() => control('silent'), s?.silent ? 'Silent mode is off' : 'Silent mode is on. The bot listens and says nothing')}>
      {s?.silent ? 'End silent mode' : 'Silent mode'}
    </Button>
  )
}
export function StopButton() {
  const [act, busy] = useAct()
  const s = useLive((l) => l.status)
  return <Button look="bad" icon={Octagon} busy={busy} disabled={s?.stopped} onClick={() => void emergency(act)}>Emergency stop</Button>
}
export const MOOD_NAMES = ['sarcastic', 'deadpan', 'chaotic', 'sleepy', 'philosophical', 'detective', 'corporate', 'dramatic', 'confused', 'suspicious', 'npc', 'mysterious', 'overconfident', 'chill']
export const moodName = (m: string) => (m === 'npc' ? 'NPC' : title(m))
export const setMood = (group: number, mood: string | null, hours?: number) => send('POST', `/api/groups/${group}/mood`, { mood, hours })
