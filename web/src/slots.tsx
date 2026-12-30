import { CalendarClock, MoreHorizontal, Replace, Send, Shuffle, SkipForward } from 'lucide-react'
import { useEffect, useState } from 'react'
import { send, useAct } from './lib/api.ts'
import { fromField, now, toField, when } from './lib/format.ts'
import { toast } from './lib/toast.ts'
import type { Slot } from './lib/types.ts'
import { Chooser, kindOf, slotTitle } from './parts.tsx'
import { Button, Dialog, Field, Input, Menu, confirm } from './ui.tsx'

const warn = (r: { warnings?: string[] } | undefined, done: string) => (r?.warnings?.length ? toast.info(`${done}. Note: ${r.warnings.join('. ')}`) : r && toast.ok(done))
export async function moveSlot(id: number, due_at: number) {
  warn(await send<{ warnings?: string[] }>('PATCH', `/api/schedule/${id}`, { due_at }), `Moved to ${when(due_at)}`)
}
export const canReplace = (s: Slot) => ['video', 'picture', 'meme', 'joke', 'gif'].includes(s.kind)

/** Skip, move, replace and send for one planned post. */
export function useSlotActions() {
  const [act, busy] = useAct()
  const [moving, setMoving] = useState<Slot | null>(null)
  const [swapping, setSwapping] = useState<Slot | null>(null)
  const [at, setAt] = useState('')
  useEffect(() => {
    if (moving) setAt(toField(moving.due_at))
  }, [moving])
  const skip = (s: Slot) => void act(() => send('POST', `/api/schedule/${s.id}/skip`, {}), 'Skipped')
  const another = (s: Slot) => void act(() => send('POST', `/api/schedule/${s.id}/replace`, {}), 'Picked something else')
  const fire = async (s: Slot) => {
    if (await confirm({ title: 'Send it now?', body: <>"{slotTitle(s)}" goes to <b className="text-text">{s.group}</b> right away.</>, yes: 'Send now' })) await act(() => send('POST', `/api/schedule/${s.id}/send`, {}, { sure: true }), 'Sent')
  }
  const dialogs = (
    <>
      <Dialog
        open={!!moving}
        onClose={() => setMoving(null)}
        size="sm"
        title="Move this post"
        about={moving && `${kindOf(moving.kind).name} for ${moving.group}`}
        footer={
          <Button look="solid" busy={busy} disabled={!at || fromField(at) <= now()} onClick={() => void act(() => moveSlot(moving!.id, fromField(at))).then(() => setMoving(null))}>
            Move
          </Button>
        }
      >
        <Field label="New time" hint="In the time of this computer.">
          <Input type="datetime-local" value={at} min={toField(now())} onChange={(e) => setAt(e.target.value)} />
        </Field>
        <div className="mt-3 flex flex-wrap gap-1.5">
          {[[30, '+30 min'], [60, '+1 h'], [180, '+3 h'], [1440, '+1 day']].map(([m, l]) => (
            <Button key={l} size="sm" onClick={() => setAt(toField(Math.max(now(), fromField(at) || now()) + Number(m) * 60))}>{l}</Button>
          ))}
        </div>
      </Dialog>
      <Chooser
        what="media"
        title="Replace with"
        open={!!swapping}
        onClose={() => setSwapping(null)}
        onPick={(x) => {
          const s = swapping!
          setSwapping(null)
          void act(() => send('POST', `/api/schedule/${s.id}/replace`, { content: x.content!.id }), 'Replaced')
        }}
      />
    </>
  )
  const menu = (s: Slot) => (
    <Menu
      trigger={<Button look="ghost" size="sm" icon={MoreHorizontal} aria-label={`Actions for ${slotTitle(s)}`} />}
      items={[
        { label: 'Send now', icon: Send, run: () => void fire(s) },
        { label: 'Move', icon: CalendarClock, run: () => setMoving(s) },
        canReplace(s) && { label: 'Choose another', icon: Replace, run: () => setSwapping(s) },
        canReplace(s) && { label: 'Surprise me', icon: Shuffle, run: () => another(s) },
        'line',
        { label: 'Skip', icon: SkipForward, run: () => skip(s), bad: true },
      ]}
    />
  )
  return { skip, another, fire, move: setMoving, swap: setSwapping, menu, dialogs, busy }
}
