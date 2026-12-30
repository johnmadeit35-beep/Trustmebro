import { Bell, CalendarClock, CalendarDays, ChevronLeft, ChevronRight, GanttChart, Hand, ListOrdered, Megaphone, Moon, Pause, Play, Plus, SkipForward, TriangleAlert, Wand2 } from 'lucide-react'
import { motion } from 'motion/react'
import { type DragEvent, type PointerEvent as Ptr, useEffect, useMemo, useRef, useState } from 'react'
import { useSearchParams } from 'react-router'
import { MainSwitch } from '../control.tsx'
import { query, send, useAct, useApi } from '../lib/api.ts'
import { clock, cx, day, fromField, now, plural, toField, when } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import { toast } from '../lib/toast.ts'
import type { Content, Settings, SettingsPatch, Slot } from '../lib/types.ts'
import { Chooser, Countdown, GroupChecks, GroupSelect, Thumb, kindOf, merge, patchGroup, slotTitle, useGroups, useNow } from '../parts.tsx'
import { moveSlot, useSlotActions } from '../slots.tsx'
import { TimingEditor } from '../tuning.tsx'
import { Area, Badge, Button, Dialog, Empty, Field, Input, Load, Notice, Page, Panel, Segmented, Skeleton, Tip } from '../ui.tsx'

const HOUR = 3600
const midnight = (t: number) => Math.floor(new Date(t * 1000).setHours(0, 0, 0, 0) / 1000)
const addDays = (t: number, n: number) => { const d = new Date(t * 1000); return Math.floor(new Date(d.getFullYear(), d.getMonth(), d.getDate() + n).getTime() / 1000) }
const monday = (t: number) => addDays(midnight(t), -((new Date(t * 1000).getDay() + 6) % 7))
const COLOR: Record<string, string> = { video: 'var(--c1)', picture: 'var(--c5)', meme: 'var(--c5)', joke: 'var(--c4)', rare: 'var(--c3)', starter: 'var(--c2)', announcement: 'var(--c6)', gif: 'var(--c5)' }
const colorOf = (s: Slot) => COLOR[s.content?.kind ?? s.kind] ?? 'var(--c1)'
const DONE: Record<string, string> = { sent: 'sent', skipped: 'skipped', missed: 'missed while the bot was off', failed: 'could not be sent', sending: 'being sent' }
type Actions = ReturnType<typeof useSlotActions>

function Chip({ s, a, small, onDrag }: { s: Slot; a: Actions; small?: boolean; onDrag?: (id: number | null) => void }) {
  const I = kindOf(s.content?.kind ?? s.kind).icon
  const live = s.status === 'pending'
  return (
    <div
      draggable={live}
      onDragStart={(e) => (e.dataTransfer.setData('text/plain', String(s.id)), (e.dataTransfer.effectAllowed = 'move'), onDrag?.(s.id))}
      onDragEnd={() => onDrag?.(null)}
      className={cx('group/chip relative flex items-start gap-1.5 rounded-lg border border-line bg-raised py-1 pr-0.5 pl-2 text-left', live ? 'cursor-grab active:cursor-grabbing' : 'opacity-55')}
      style={{ boxShadow: `inset 3px 0 0 ${colorOf(s)}` }}
    >
      <I className="mt-0.5 size-3 shrink-0 text-faint" />
      <div className="min-w-0 grow">
        <p className={cx('truncate text-xs font-medium', s.status === 'skipped' && 'line-through')}>{slotTitle(s)}</p>
        <p className="flex items-center gap-1 truncate text-2xs text-faint tabular-nums">{clock(s.due_at)}{!small && <span className="truncate">{s.group}</span>}{!s.auto && <Hand className="size-2.5 shrink-0" aria-label="Planned by you" />}{!live && <span>{DONE[s.status] ?? s.status}</span>}</p>
      </div>
      {!!s.warnings?.length && <Tip text={s.warnings.join('. ')}><TriangleAlert className="mt-0.5 size-3.5 shrink-0 text-warn" aria-label={s.warnings.join('. ')} /></Tip>}
      {live && a.menu(s)}
    </div>
  )
}

/** Seven days. Drop a post on another day and it keeps its time of day. */
function Calendar({ slots, from, a, add }: { slots: Slot[]; from: number; a: Actions; add: (at: number) => void }) {
  const [act] = useAct()
  const [over, setOver] = useState<number | null>(null)
  const today = midnight(now())
  const drop = (e: DragEvent, d: number) => {
    e.preventDefault()
    setOver(null)
    const s = slots.find((x) => x.id === Number(e.dataTransfer.getData('text/plain')))
    if (!s) return
    const at = d + (s.due_at - midnight(s.due_at))
    if (midnight(s.due_at) === d) return
    if (at <= now()) return toast.info('That time is already over. Drop it on a later day')
    void act(() => moveSlot(s.id, at))
  }
  return (
    <div className="overflow-x-auto pb-1">
      <div className="grid min-w-[60rem] grid-cols-7 gap-2">
        {Array.from({ length: 7 }, (_, i) => addDays(from, i)).map((d) => {
          const list = slots.filter((s) => midnight(s.due_at) === d)
          return (
            <section key={d} aria-label={day(d)} onDragOver={(e) => (e.preventDefault(), setOver(d))} onDragLeave={() => setOver(null)} onDrop={(e) => drop(e, d)} className={cx('flex min-h-[26rem] flex-col rounded-xl border p-1.5 transition-colors', over === d ? 'border-accent bg-[color-mix(in_srgb,var(--accent)_9%,transparent)]' : d === today ? 'border-[color-mix(in_srgb,var(--accent)_45%,transparent)] bg-surface' : 'border-line bg-surface', d < today && 'opacity-70')}>
              <header className="group/day flex h-8 items-center justify-between px-1.5">
                <h3 className={cx('text-xs font-semibold', d === today && 'text-accent2')}>{d === today ? 'Today' : day(d)}</h3>
                <span className="flex items-center gap-1 text-2xs text-faint tabular-nums">{list.length || ''}{addDays(d, 1) > now() && <Button look="ghost" size="sm" className="!size-6" icon={Plus} aria-label={`Plan something on ${day(d)}`} onClick={() => add(Math.max(d + 18 * HOUR, now() + HOUR))} />}</span>
              </header>
              <div className="flex flex-col gap-1">{list.map((s) => <Chip key={s.id} s={s} a={a} />)}</div>
            </section>
          )
        })}
      </div>
    </div>
  )
}

const toMin = (s: string) => { const [h, m] = s.split(':').map(Number); return h * 60 + m }
/** One day as a ruler, one lane for each group. Drag a post sideways to another time. */
function Timeline({ slots, from, a }: { slots: Slot[]; from: number; a: Actions }) {
  const groups = useGroups().data ?? []
  const t = useNow(30_000)
  const box = useRef<HTMLDivElement>(null)
  const [act] = useAct()
  const [held, setHeld] = useState<{ id: number; x: number; at: number } | null>(null)
  const end = addDays(from, 1)
  const len = end - from
  const list = slots.filter((s) => s.due_at >= from && s.due_at < end)
  const lanes = groups.filter((g) => g.status === 'active' || list.some((s) => s.group_id === g.id))
  const pos = (at: number) => `${((at - from) / len) * 100}%`
  useEffect(() => {
    // Start where the day is interesting instead of at midnight.
    const el = box.current
    if (el) el.scrollLeft = el.scrollWidth * Math.max(0, (Math.max(from + 8 * HOUR, Math.min(t, end)) - from) / len - 0.15)
  }, [from]) // eslint-disable-line
  const grab = (e: Ptr<HTMLButtonElement>, s: Slot) => {
    if (s.status !== 'pending') return
    e.currentTarget.setPointerCapture(e.pointerId)
    setHeld({ id: s.id, x: e.clientX, at: s.due_at })
  }
  const drag = (e: Ptr, s: Slot) => {
    if (held?.id !== s.id) return
    const w = (e.currentTarget.closest('[data-lane]') as HTMLElement).clientWidth
    const at = Math.round((s.due_at + ((e.clientX - held.x) / w) * len) / 300) * 300
    setHeld({ ...held, at: Math.min(end - 60, Math.max(from, at)) })
  }
  const release = (s: Slot) => {
    const at = held?.at
    setHeld(null)
    if (!at || Math.abs(at - s.due_at) < 150) return
    if (at <= now()) return toast.info('That time is already over')
    void act(() => moveSlot(s.id, at))
  }
  const nudge = (s: Slot, min: number) => s.status === 'pending' && s.due_at + min * 60 > now() && void act(() => moveSlot(s.id, s.due_at + min * 60))
  if (!lanes.length) return <Panel><Empty icon={GanttChart} title="No groups yet">Every group gets its own lane here.</Empty></Panel>
  return (
    <div className="panel overflow-hidden">
      <div ref={box} className="overflow-x-auto">
        <div className="min-w-[88rem]">
          <div className="relative h-8 border-b border-line">
            <div className="absolute inset-y-0 right-0 left-36">
              {Array.from({ length: 12 }, (_, i) => i * 2).map((h) => <span key={h} className="absolute top-2 -translate-x-1/2 text-2xs text-faint tabular-nums first:translate-x-1" style={{ left: `${(h / 24) * 100}%` }}>{String(h).padStart(2, '0')}:00</span>)}
            </div>
          </div>
          {lanes.map((g) => {
            const [q1, q2] = [toMin(g.settings.quiet_from), toMin(g.settings.quiet_to)]
            const quiet = q1 === q2 ? [] : q1 < q2 ? [[q1, q2]] : [[0, q2], [q1, 1440]]
            const off = !g.settings.active_days[(new Date(from * 1000).getDay() + 6) % 7]
            return (
              <div key={g.id} className="flex border-b border-line last:border-0">
                <div className="sticky left-0 z-20 flex w-36 shrink-0 flex-col justify-center border-r border-line bg-surface px-3 py-2"><span className="truncate text-[0.8125rem] font-medium">{g.title}</span><span className="text-2xs text-faint">{off ? 'day off' : `${plural(list.filter((s) => s.group_id === g.id && s.status === 'pending').length, 'post')} to go`}</span></div>
                <div data-lane className="relative h-20 grow" style={{ backgroundImage: 'linear-gradient(90deg, var(--line) 1px, transparent 1px)', backgroundSize: `${100 / 24}% 100%` }}>
                  {(off ? [[0, 1440]] : quiet).map(([x, y], i) => <Tip key={i} text={off ? 'Not an active day' : `Quiet from ${g.settings.quiet_from} to ${g.settings.quiet_to}`}><span className="absolute inset-y-0 bg-[repeating-linear-gradient(135deg,var(--hover)_0_6px,transparent_6px_12px)]" style={{ left: `${(x / 1440) * 100}%`, width: `${((y - x) / 1440) * 100}%` }}>{i === 0 && <Moon className="absolute top-1.5 left-1.5 size-3 text-faint" />}</span></Tip>)}
                  {list.filter((s) => s.group_id === g.id).map((s, i) => {
                    const I = kindOf(s.content?.kind ?? s.kind).icon
                    const at = held?.id === s.id ? held.at : s.due_at
                    return (
                      <div key={s.id} className={cx('absolute flex items-center', held?.id === s.id && 'z-30')} style={{ left: pos(at), top: i % 2 ? '2.6rem' : '0.5rem' }}>
                        <button type="button" onPointerDown={(e) => grab(e, s)} onPointerMove={(e) => drag(e, s)} onPointerUp={() => release(s)} onPointerCancel={() => setHeld(null)}
                          onKeyDown={(e) => (e.key === 'ArrowRight' ? nudge(s, 15) : e.key === 'ArrowLeft' ? nudge(s, -15) : e.key === 'Enter' && s.status === 'pending' && a.move(s))}
                          aria-label={`${slotTitle(s)}, ${clock(s.due_at)}, ${DONE[s.status] ?? 'planned'}. Arrow keys move it by 15 minutes`}
                          title={`${slotTitle(s)}\n${when(s.due_at)}${s.warnings?.length ? `\n${s.warnings.join('. ')}` : ''}`}
                          className={cx('flex h-7 max-w-44 touch-none items-center gap-1.5 rounded-lg border bg-raised px-2 text-2xs font-medium shadow-sm', s.status === 'pending' ? 'cursor-ew-resize hover:border-edge' : 'opacity-45', s.warnings?.length ? 'border-warn' : 'border-line')} style={{ boxShadow: `inset 3px 0 0 ${colorOf(s)}` }}>
                          <I className="size-3 shrink-0 text-faint" /><span className="tabular-nums">{clock(at)}</span><span className="truncate text-dim">{slotTitle(s)}</span>
                        </button>
                      </div>
                    )
                  })}
                  {t >= from && t < end && <span aria-hidden className="pointer-events-none absolute inset-y-0 z-10 w-0.5 bg-frog" style={{ left: pos(t) }} />}
                </div>
              </div>
            )
          })}
        </div>
      </div>
      <p className="border-t border-line px-4 py-2 text-xs text-faint">Drag a post to another time. The striped parts are quiet hours. Times are those of this computer.</p>
    </div>
  )
}

function Queue({ slots, a }: { slots: Slot[]; a: Actions }) {
  const next = slots.filter((s) => s.status === 'pending' && s.due_at > now() - HOUR)
  const past = slots.filter((s) => s.status !== 'pending').reverse().slice(0, 8)
  if (!next.length && !past.length) return <Panel><Empty icon={ListOrdered} title="Nothing planned">The schedule fills itself as soon as the bot is in a group and has something to post.</Empty></Panel>
  return (
    <div className="grid gap-5 xl:grid-cols-[1fr_20rem]">
      <ol className="flex flex-col gap-2">
        {next.slice(0, 40).map((s, i) => (
          <motion.li layout key={s.id} className="panel flex flex-wrap items-center gap-x-4 gap-y-2 p-3">
            <span className="w-5 text-center text-xs text-faint tabular-nums">{i + 1}</span>
            {s.content ? <Thumb item={s.content} className="size-12 shrink-0 rounded-lg [&_p]:hidden" /> : <span className="grid size-12 shrink-0 place-items-center rounded-lg bg-hover">{(() => { const I = kindOf(s.kind).icon; return <I className="size-4.5 text-accent2" /> })()}</span>}
            <div className="min-w-0 grow basis-40">
              <p className="truncate text-[0.8125rem] font-medium">{slotTitle(s)}</p>
              <p className="truncate text-xs text-dim">{kindOf(s.content?.kind ?? s.kind).name} for {s.group}, {when(s.due_at)}</p>
              {!!s.warnings?.length && <p className="mt-0.5 flex items-start gap-1 text-xs text-warn"><TriangleAlert className="mt-0.5 size-3 shrink-0" />{s.warnings.join('. ')}</p>}
              {s.note && <p className="mt-0.5 text-xs text-warn">{s.note}</p>}
            </div>
            <Countdown to={s.due_at} className="text-lg font-semibold" />
            <span className="flex items-center gap-1"><Button size="sm" icon={SkipForward} onClick={() => a.skip(s)}>Skip</Button>{a.menu(s)}</span>
          </motion.li>
        ))}
        {!next.length && <li><Panel><Empty icon={CalendarClock} title="Nothing planned" /></Panel></li>}
      </ol>
      <Panel title="Just happened" className="self-start">
        {past.length ? <ul className="flex flex-col gap-2 text-[0.8125rem]">{past.map((s) => <li key={s.id}><p className="truncate font-medium">{slotTitle(s)}</p><p className="text-xs text-dim">{s.group}, {when(s.done_at ?? s.due_at)}, <span className={s.status === 'failed' ? 'text-bad' : s.status === 'sent' ? 'text-ok' : ''}>{DONE[s.status] ?? s.status}</span></p>{s.note && <p className="text-xs text-faint">{s.note}</p>}</li>)}</ul> : <p className="text-[0.8125rem] text-dim">Nothing in this period.</p>}
      </Panel>
    </div>
  )
}

function PlanDialog({ at, onClose }: { at: number | null; onClose: () => void }) {
  const [what, setWhat] = useState<'announcement' | 'content'>('announcement')
  const [body, setBody] = useState('')
  const [item, setItem] = useState<Content | null>(null)
  const [choose, setChoose] = useState(false)
  const [to, setTo] = useState<number[]>([])
  const [t, setT] = useState('')
  const [act, busy] = useAct()
  useEffect(() => {
    if (at) setT(toField(at))
  }, [at])
  const ok = to.length > 0 && !!t && fromField(t) > now() && (what === 'announcement' ? !!body.trim() : !!item)
  const save = () => void act(async () => {
    const r = await send<{ warnings: string[] }>('POST', '/api/schedule', { groups: to, at: fromField(t), ...(what === 'announcement' ? { body } : { content: item!.id }) })
    if (r.warnings.length) toast.info(`Planned. Note: ${[...new Set(r.warnings)].join('. ')}`)
    else toast.ok(`Planned for ${when(fromField(t))}`)
    setBody('')
    setItem(null)
    onClose()
  })
  return (
    <>
      <Dialog open={!!at} onClose={onClose} title="Plan something" footer={<Button look="solid" busy={busy} disabled={!ok} onClick={save}>Plan it</Button>}>
        <div className="flex flex-col gap-4">
          <Segmented label="What" value={what} onChange={setWhat} options={[{ value: 'announcement', label: 'Announcement', icon: Megaphone }, { value: 'content', label: 'From the library', icon: Wand2 }]} />
          {what === 'announcement' ? <Field label="Text" hint="Sent word for word, without the bot's own touch."><Area value={body} rows={4} maxLength={3500} onChange={(e) => setBody(e.target.value)} placeholder="game night on friday, 21:00. bring snacks" /></Field>
            : <Button onClick={() => setChoose(true)} className="h-auto! justify-start! p-2">{item ? <><Thumb item={item} className="size-12 rounded-md [&_p]:hidden" /><span className="truncate">{item.title || item.body}</span></> : 'Choose an item'}</Button>}
          <Field label="When" hint="In the time of this computer."><Input type="datetime-local" value={t} min={toField(now())} onChange={(e) => setT(e.target.value)} /></Field>
          <div><h3 className="mb-1.5 text-[0.8125rem] font-medium">Where</h3><GroupChecks value={to} onChange={setTo} /></div>
        </div>
      </Dialog>
      <Chooser what="media" open={choose} onClose={() => setChoose(false)} onPick={(x) => (setItem(x.content!), setChoose(false))} />
    </>
  )
}

/** The rules behind the random times, for everybody or for one group. */
function Rules({ group }: { group: number | null }) {
  const all = useGroups()
  const base = useApi<{ settings: Settings }>('/api/defaults')
  const g = all.data?.find((x) => x.id === group)
  const [act] = useAct()
  const [draft, setDraft] = useState<Settings | null>(null)
  const saved = g ? g.settings : base.data?.settings
  useEffect(() => setDraft(null), [saved])
  if (!saved) return <Skeleton className="h-96" />
  const set = (c: SettingsPatch) => {
    setDraft(merge(draft ?? saved, c))
    void act(() => (g ? patchGroup(g.id, c) : send('PATCH', '/api/defaults', c)))
  }
  return (
    <Panel title={g ? `Timing for ${g.title}` : 'Timing for every group'} hint={g ? 'Only this group. Everything you do not touch follows the defaults.' : 'Groups with their own choices keep them. Choose a group above to change only that one.'}>
      <TimingEditor s={draft ?? saved} set={set} />
      <div className="mt-6"><Notice icon={Bell}>If the computer was off, missed posts are not sent in a burst. At most the latest one is made up for, the others move on.</Notice></div>
    </Panel>
  )
}

const VIEWS = ['calendar', 'timeline', 'queue', 'rules'] as const
type View = (typeof VIEWS)[number]
export default function SchedulePage() {
  const [params, setParams] = useSearchParams()
  const view = (VIEWS as readonly string[]).includes(params.get('view') ?? '') ? (params.get('view') as View) : 'calendar'
  const [group, setGroup] = useState<number | null>(null)
  const [start, setStart] = useState(() => monday(now()))
  const [date, setDate] = useState(() => midnight(now()))
  const [adding, setAdding] = useState<number | null>(null)
  const a = useSlotActions()
  const g = useGroups().data?.find((x) => x.id === group)
  const s = useLive((l) => l.status)
  const [act] = useAct()
  const [from, to] = view === 'calendar' ? [start, addDays(start, 7)] : view === 'timeline' ? [date, addDays(date, 1)] : [midnight(now()) - 86400, addDays(midnight(now()), 14)]
  const data = useApi<{ slots: Slot[] }>(view === 'rules' ? null : `/api/schedule${query({ from, to, group })}`)
  const slots = useMemo(() => (data.data?.slots ?? []).filter((x) => x.due_at >= from && x.due_at < to), [data.data, from, to])
  const clashes = slots.filter((x) => x.status === 'pending' && x.warnings?.length).length
  const step = (n: number) => (view === 'calendar' ? setStart(n ? addDays(start, n * 7) : monday(now())) : setDate(n ? addDays(date, n) : midnight(now())))
  const pause = () => void act(() => send('POST', `/api/groups/${g!.id}/pause`, { minutes: g!.paused ? null : 0 }), g!.paused ? `${g!.title} is back` : `${g!.title} is paused`)
  return (
    <Page wide title="Scheduling" about="Random on purpose, but never at a bad time. Drag anything to where you want it." actions={<>{g ? <Button icon={g.paused ? Play : Pause} onClick={pause}>{g.paused ? 'Resume this group' : 'Pause this group'}</Button> : <MainSwitch />}<Button look="solid" icon={Plus} onClick={() => setAdding(now() + HOUR)}>Plan something</Button></>}>
      <div className="flex flex-wrap items-center gap-2">
        <Segmented label="View" value={view} onChange={(v) => setParams(v === 'calendar' ? {} : { view: v })} options={[{ value: 'calendar', label: 'Calendar', icon: CalendarDays }, { value: 'timeline', label: 'Timeline', icon: GanttChart }, { value: 'queue', label: 'Queue', icon: ListOrdered }, { value: 'rules', label: 'Timing rules', icon: Wand2 }]} />
        <GroupSelect value={group} onChange={setGroup} all="All groups" className="w-52" />
        {(view === 'calendar' || view === 'timeline') && (
          <div className="ml-auto flex items-center gap-1.5">
            <span className="mr-2 text-[0.8125rem] font-medium tabular-nums">{view === 'calendar' ? `${day(start)} to ${day(addDays(start, 6))}` : day(date)}</span>
            <Button icon={ChevronLeft} aria-label="Earlier" onClick={() => step(-1)} /><Button onClick={() => step(0)}>Today</Button><Button icon={ChevronRight} aria-label="Later" onClick={() => step(1)} />
          </div>
        )}
      </div>
      {s && (s.paused || s.silent || s.stopped) && view !== 'rules' && <Notice tone="warn" icon={Pause}>The bot is {s.stopped ? 'stopped' : s.paused ? 'paused' : 'in silent mode'}, so nothing is posted. The plan stays, and it does not catch up in a burst afterwards.</Notice>}
      {clashes > 0 && <Notice tone="warn" icon={TriangleAlert}>{plural(clashes, 'post has', 'posts have')} an unusual time. Look for the small triangle.</Notice>}
      {view === 'rules' ? <Rules key={group} group={group} /> : (
        <Load of={data} skeleton={<Skeleton className="h-[28rem]" />}>
          {() => (view === 'calendar' ? <Calendar slots={slots} from={start} a={a} add={setAdding} /> : view === 'timeline' ? <Timeline slots={slots} from={date} a={a} /> : <Queue slots={slots} a={a} />)}
        </Load>
      )}
      {view === 'calendar' && data.data && (
        <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-dim">
          {[['video', 'Videos'], ['picture', 'Pictures and memes'], ['joke', 'Jokes'], ['rare', 'Rare events'], ['starter', 'Conversation starters'], ['announcement', 'Announcements']].map(([k, n]) => <li key={k} className="flex items-center gap-1.5"><span className="size-2 rounded-[3px]" style={{ background: COLOR[k] }} />{n}</li>)}
          <li className="flex items-center gap-1.5"><Hand className="size-3" />Planned by you</li>
          {!slots.length && <li><Badge>Nothing in this week</Badge></li>}
        </ul>
      )}
      <PlanDialog at={adding} onClose={() => setAdding(null)} />
      {a.dialogs}
    </Page>
  )
}
