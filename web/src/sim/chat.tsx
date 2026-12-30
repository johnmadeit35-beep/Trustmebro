import { AtSign, Bot, Clock, FastForward, ImagePlus, MoreHorizontal, Pause, Pencil, Play, RefreshCw, Reply, Rewind, Send, SkipBack, SkipForward, Sparkles, StepBack, StepForward, Sticker as StickerIcon, UserPlus, X } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react'
import { upload, useAct, useApi } from '../lib/api.ts'
import { cx, title } from '../lib/format.ts'
import type { SimGroup, SimMessage, StickerData } from '../lib/types.ts'
import { Mascot } from '../mascot.tsx'
import { ACTIONS, Avatar, Chooser, StickerView, Thumb } from '../parts.tsx'
import { Button, Dialog, Field, Input, Menu, Select, Slider, Tip } from '../ui.tsx'

/** Simulated time is shown on the clock of the simulated group, because its moods and quiet hours follow that clock. */
const fmt = new Map<string, Intl.DateTimeFormat>()
const inZone = (t: number, tz: string, o: Intl.DateTimeFormatOptions) => {
  const key = tz + JSON.stringify(o)
  if (!fmt.has(key)) fmt.set(key, new Intl.DateTimeFormat('en-GB', { timeZone: tz, ...o }))
  return fmt.get(key)!.format(t * 1000)
}
export const simClock = (t: number, tz: string) => inZone(t, tz, { hour: '2-digit', minute: '2-digit' })
export const simDay = (t: number, tz: string) => inZone(t, tz, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })
export function toZoneField(t: number, tz: string) {
  const p = Object.fromEntries(new Intl.DateTimeFormat('en-CA', { timeZone: tz, year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).formatToParts(t * 1000).map((x) => [x.type, x.value]))
  return `${p.year}-${p.month}-${p.day}T${p.hour}:${p.minute}`
}
/** The moment a wall clock in that zone shows this value. */
export function fromZoneField(v: string, tz: string) {
  const want = Date.parse(`${v}:00Z`) / 1000
  let t = want
  for (let i = 0; i < 2; i++) t += want - Date.parse(`${toZoneField(t, tz)}:00Z`) / 1000
  return t
}

export type Say = { user_id: number; text: string; kind: string; reply_to: number | null; after: number; file: string | null; sticker_id: number | null }
export type ChatActions = {
  say: (s: Say) => Promise<unknown>
  edit: (tg: number, text: string) => void
  rewind: (tg: number, keep: boolean) => void
  again: (tg: number) => void
  post: (kind: string) => void
  join: () => void
  clock: (c: { add?: number; at?: number }) => void
  rate: (tg: number, label: string) => void
}
const POSTS: [string, string][] = [['starter', 'Conversation starter'], ['dead_chat', 'Dead chat resurrection'], ['fourth_wall', 'Fourth wall break'], ['patch_notes', 'Patch notes'], ['group_lore', 'Group lore'], ['corporate', 'Corporate mode'], ['anti_joke', 'Anti joke'], ['existential', 'Existential crisis'], ['achievement', 'Achievement'], ['caption', 'Caption for a meme']]

const Typing = () => (
  <span role="status" aria-label="The bot is typing" className="flex gap-1 px-1 py-1.5">{[0, 1, 2].map((i) => <span key={i} className="size-1.5 rounded-full bg-current" style={{ animation: `typing 1.1s ${i * 0.16}s infinite` }} />)}</span>
)

export function Chat({ g, busy, picked, onPick, actions: a, speaker, setSpeaker, labels, sticker, clearSticker, locked }: {
  g: SimGroup; busy: boolean; picked: number | null; onPick: (tg: number) => void; actions: ChatActions; speaker: number; setSpeaker: (id: number) => void
  labels: { key: string; label: string }[]; sticker: number | null; clearSticker: () => void; locked: string
}) {
  const tz = g.settings.timezone
  const box = useRef<HTMLDivElement>(null)
  const [replyTo, setReplyTo] = useState<SimMessage | null>(null)
  const [editing, setEditing] = useState<SimMessage | null>(null)
  const [mine, setMine] = useState<Say | null>(null)
  const [tape, setTape] = useState<{ n: number; on: boolean; speed: number } | null>(null)
  const list = tape ? g.messages.slice(0, tape.n) : g.messages
  const byId = useMemo(() => new Map(g.messages.map((m) => [m.tg_id, m])), [g.messages])
  /** Which member's message caused which reply. */
  const cause = useMemo(() => new Map(g.messages.filter((m) => m.sent_id && m.sent_id !== m.tg_id).map((m) => [m.sent_id!, m.tg_id])), [g.messages])
  const lastBot = useMemo(() => g.messages.findLast((m) => m.bot)?.tg_id, [g.messages])

  useEffect(() => {
    box.current?.scrollTo({ top: box.current.scrollHeight, behavior: 'smooth' })
  }, [list.length, mine])
  useEffect(() => {
    if (!tape?.on) return
    if (tape.n >= g.messages.length) return setTape({ ...tape, on: false })
    // Long silences are shortened, the rhythm stays.
    const gap = tape.n ? g.messages[tape.n].at - g.messages[tape.n - 1].at : 0
    const t = setTimeout(() => setTape({ ...tape, n: tape.n + 1 }), Math.min(2200, 450 + gap * 40) / tape.speed)
    return () => clearTimeout(t)
  }, [tape, g.messages])
  useEffect(() => setTape(null), [g.id])
  const say = async (s: Say) => {
    setTape(null)
    setMine(s)
    setReplyTo(null)
    await a.say(s)
    setMine(null)
  }
  const who = (id: number | null) => g.members.find((m) => m.user_id === id)
  const face = (id: number | null, name: string) => { const m = who(id); return <Avatar name={name} src={m?.avatar ? `/api/sim/files/${m.avatar}` : undefined} className="size-8 text-xs" /> }

  return (
    <section aria-label="Simulated conversation" className="panel flex h-[72dvh] min-h-[30rem] flex-col overflow-hidden xl:h-full">
      <header className="@container border-b border-line px-4 py-2.5"><div className="flex items-center gap-3">
        <Avatar name={g.title} className="size-9 rounded-xl" />
        <div className="min-w-0 grow">
          <h2 className="truncate text-[0.9375rem] font-semibold tracking-tight">{g.title}</h2>
          <p className="truncate text-xs text-dim">{g.members.length} members and one bot, all invented</p>
        </div>
        <ClockMenu g={g} a={a} />
        <Button size="sm" look={tape ? 'soft' : 'line'} icon={Play} disabled={g.messages.length < 2} aria-pressed={!!tape} onClick={() => setTape(tape ? null : { n: 1, on: true, speed: 1 })}>Replay</Button>
      </div></header>

      <div ref={box} className="relative min-h-0 flex-1 overflow-y-auto bg-[radial-gradient(var(--line)_1px,transparent_1px)] bg-[size:20px_20px] px-3 py-4 sm:px-5" role="log" aria-label="Messages">
        {!list.length && !mine && (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-[0.8125rem] text-dim">
            <Mascot mood="suspicious" className="size-28" />
            <p className="font-medium text-text">Say something as {who(speaker)?.name ?? 'a member'}</p>
            <p className="max-w-xs">The same engine as the live bot answers. Nothing here ever reaches Telegram.</p>
          </div>
        )}
        <ol className="flex flex-col gap-1">
          {list.map((m, i) => {
            const prev = list[i - 1]
            const newDay = !prev || simDay(prev.at, tz) !== simDay(m.at, tz)
            const gap = prev && m.at - prev.at > 3600 && !newDay
            const first = newDay || gap || !prev || prev.user_id !== m.user_id || prev.bot !== m.bot
            return (
              <li key={m.tg_id}>
                {(newDay || gap) && <p className="my-3 text-center text-2xs font-medium text-faint"><span className="rounded-full border border-line bg-surface px-2.5 py-1">{newDay ? simDay(m.at, tz) : `${Math.round((m.at - prev.at) / 3600)} hours later`}</span></p>}
                <Bubble m={m} first={first} parent={m.reply_to ? byId.get(m.reply_to) : undefined} face={face} time={simClock(m.at, tz)} mood={g.mood} picked={picked === m.tg_id || (picked !== null && cause.get(m.tg_id) === picked)} onPick={() => onPick(cause.get(m.tg_id) ?? m.tg_id)}
                  menu={!tape && !locked && (
                    <Menu align={m.bot ? 'end' : 'start'} trigger={<Button look="ghost" size="sm" icon={MoreHorizontal} aria-label="Message actions" className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 data-[state=open]:opacity-100" />} items={[
                      { label: 'Reply', icon: Reply, run: () => setReplyTo(m) },
                      { label: 'Edit', icon: Pencil, run: () => setEditing(m), disabled: !m.text },
                      !m.bot && !!m.data?.outcome && { label: 'Answer again from here', icon: RefreshCw, run: () => a.again(m.tg_id) },
                      m.bot && cause.has(m.tg_id) && { label: 'Answer again from here', icon: RefreshCw, run: () => a.again(cause.get(m.tg_id)!) },
                      'line',
                      { label: 'Rewind to here', icon: Rewind, run: () => a.rewind(m.tg_id, true) },
                      { label: 'Remove this and after', icon: X, run: () => a.rewind(m.tg_id, false), bad: true },
                    ]} />
                  )}
                  feedback={m.bot && !tape ? <Rate labels={labels} open={m.tg_id === lastBot || picked === cause.get(m.tg_id)} onRate={(l) => a.rate(m.tg_id, l)} /> : undefined}
                />
              </li>
            )
          })}
          {mine && (
            <li className="flex items-end gap-2 opacity-70">
              {face(mine.user_id, who(mine.user_id)?.name ?? '?')}
              <div className="max-w-[78%] rounded-2xl rounded-bl-md border border-line bg-raised px-3 py-1.5 text-[0.8125rem]"><b className="block text-2xs text-accent2">{who(mine.user_id)?.name}</b>{mine.text || title(mine.kind)}</div>
            </li>
          )}
          <AnimatePresence>
            {(mine || busy) && (
              <motion.li initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className="mt-1 flex items-end justify-end gap-2">
                <span className="rounded-2xl rounded-br-md bg-[color-mix(in_srgb,var(--accent)_22%,var(--surface))] px-2.5 py-1 text-accent2"><Typing /></span>
                <Mascot mood={g.mood} still className="size-8" />
              </motion.li>
            )}
          </AnimatePresence>
        </ol>
      </div>

      {tape ? (
        <footer className="flex flex-wrap items-center gap-2 border-t border-line px-4 py-3">
          <Button size="sm" icon={SkipBack} aria-label="To the start" onClick={() => setTape({ ...tape, n: 1 })} />
          <Button size="sm" icon={StepBack} aria-label="One message back" onClick={() => setTape({ ...tape, on: false, n: Math.max(1, tape.n - 1) })} />
          <Button size="sm" look="solid" icon={tape.on ? Pause : Play} aria-label={tape.on ? 'Pause' : 'Play'} onClick={() => setTape({ ...tape, on: !tape.on, n: !tape.on && tape.n >= g.messages.length ? 1 : tape.n })} />
          <Button size="sm" icon={StepForward} aria-label="One message forward" onClick={() => setTape({ ...tape, on: false, n: Math.min(g.messages.length, tape.n + 1) })} />
          <Button size="sm" icon={SkipForward} aria-label="To the end" onClick={() => setTape({ ...tape, on: false, n: g.messages.length })} />
          <div className="min-w-32 flex-1"><Slider label="Position" min={1} max={g.messages.length} value={tape.n} onChange={(n) => setTape({ ...tape, on: false, n })} /></div>
          <span className="text-xs text-dim tabular-nums">{tape.n} of {g.messages.length}</span>
          <Button size="sm" icon={FastForward} onClick={() => setTape({ ...tape, speed: tape.speed >= 8 ? 1 : tape.speed * 2 })}>{tape.speed}×</Button>
          <Button size="sm" look="ghost" onClick={() => setTape(null)}>Close</Button>
        </footer>
      ) : (
        <Composer g={g} busy={busy || !!mine} locked={locked} speaker={speaker} setSpeaker={setSpeaker} replyTo={replyTo} noReply={() => setReplyTo(null)} say={say} a={a} sticker={sticker} clearSticker={clearSticker} />
      )}
      <EditMessage m={editing} onClose={() => setEditing(null)} onSave={(t) => a.edit(editing!.tg_id, t)} />
    </section>
  )
}

function Bubble({ m, first, parent, face, time, mood, picked, onPick, menu, feedback }: { m: SimMessage; first: boolean; parent?: SimMessage; face: (id: number | null, name: string) => ReactNode; time: string; mood: string; picked: boolean; onPick: () => void; menu: ReactNode; feedback?: ReactNode }) {
  const o = m.data?.outcome
  const sticker = m.sticker_id ?? (m.kind === 'sticker' ? m.data?.sticker_id : null)
  const quiet = !m.bot && o && (o.action === 'REMAIN_SILENT' || o.action === 'IGNORE')
  const stickers = useApi<StickerData>(sticker ? '/api/stickers' : null).data?.stickers
  const s = sticker ? stickers?.find((x) => x.id === sticker) : null
  // Media is stored with a label in front, such as "[photo]", so a model can read what it was.
  const words = m.kind === 'text' || m.bot ? m.text : m.text.replace(/^\[\w+\]\s*/, '')
  return (
    <motion.div initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.16 }} className={cx('group flex items-end gap-2', m.bot && 'flex-row-reverse', first ? 'mt-2' : '')}>
      <span className="w-8 shrink-0">{first && (m.bot ? <Mascot mood={o?.mood || mood} still className="size-8" /> : face(m.user_id, m.name))}</span>
      <div className={cx('flex max-w-[78%] min-w-0 flex-col', m.bot ? 'items-end' : 'items-start')}>
        <button type="button" onClick={onPick} aria-pressed={picked} aria-label={`${m.name}: ${m.text || m.kind}. Show the decision`} className={cx('max-w-full rounded-2xl border px-3 py-1.5 text-left text-[0.8125rem] transition-colors', s && !words ? 'border-transparent' : m.bot ? 'rounded-br-md bg-[color-mix(in_srgb,var(--accent)_22%,var(--surface))]' : 'rounded-bl-md bg-raised', picked ? 'border-accent' : s && !words ? '' : 'border-line hover:border-edge')}>
          {first && !m.bot && <b className="block text-2xs text-accent2">{m.name}</b>}
          {parent && <span className="mb-1 block max-w-64 truncate rounded-md border-l-2 border-accent bg-hover px-2 py-0.5 text-2xs text-dim"><b className="font-medium">{parent.bot ? 'TrustMeBro' : parent.name}</b> {parent.text || parent.kind}</span>}
          {m.data?.file && <img src={`/api/sim/files/${m.data.file}`} alt={m.data.seen ?? 'Test picture'} className="mb-1 max-h-56 rounded-lg" />}
          {s && <StickerView sticker={s} play className="size-28" />}
          {m.bot && m.data?.content && <Thumb item={{ id: m.data.content.id, kind: 'gif', title: m.data.content.title, body: '', file: true }} className="mb-1 max-h-48 rounded-lg" />}
          {words && <span className="break-words whitespace-pre-wrap">{words}</span>}
          {!words && !s && !m.data?.file && <span className="text-dim">{title(m.kind)}</span>}
          <span className="float-right mt-1.5 ml-3 text-2xs leading-none text-faint tabular-nums">{time}</span>
        </button>
        {o?.reaction && !m.bot && <span className="z-10 -mt-1.5 ml-2 rounded-full border border-line bg-surface px-2 py-0.5 text-sm" title="Reaction of the bot">{o.reaction}</span>}
        {quiet && <button type="button" onClick={onPick} className="mt-0.5 ml-1 text-left text-2xs text-faint hover:text-dim">{ACTIONS[o.action].done.toLowerCase()}: {o.summary}</button>}
        {m.data?.name && m.bot && <span className="mt-0.5 mr-1 text-2xs text-faint">{m.data.name}{m.data.offline ? ', scripted' : ''}</span>}
        {feedback}
      </div>
      {menu}
    </motion.div>
  )
}
function Rate({ labels, open, onRate }: { labels: { key: string; label: string }[]; open: boolean; onRate: (l: string) => void }) {
  const [done, setDone] = useState('')
  return (
    <div role="group" aria-label="How was this reply?" className={cx('mt-1 flex max-w-md flex-wrap justify-end gap-1', !open && !done && 'hidden group-focus-within:flex group-hover:flex')}>
      {labels.map((l) => <button key={l.key} type="button" aria-pressed={done === l.key} onClick={() => (setDone(l.key), onRate(l.key))} className={cx('h-6 rounded-full border px-2 text-2xs font-medium transition-colors', done === l.key ? 'border-transparent bg-solid text-on' : 'border-line bg-surface text-dim hover:border-edge hover:text-text')}>{l.label}</button>)}
    </div>
  )
}

function ClockMenu({ g, a }: { g: SimGroup; a: ChatActions }) {
  const tz = g.settings.timezone
  const [open, setOpen] = useState(false)
  const [at, setAt] = useState('')
  return (
    <>
      <Menu trigger={<Button size="sm" icon={Clock}><span className="tabular-nums">{simClock(g.meta.now, tz)}</span><span className="hidden text-dim @xl:inline">{inZone(g.meta.now, tz, { weekday: 'short', day: 'numeric', month: 'short' })}</span></Button>} items={[
        { label: '10 minutes pass', run: () => a.clock({ add: 600 }) }, { label: 'An hour passes', run: () => a.clock({ add: 3600 }) }, { label: '6 hours pass', run: () => a.clock({ add: 21600 }) }, { label: 'A day passes', run: () => a.clock({ add: 86400 }) }, { label: 'A week passes', run: () => a.clock({ add: 604800 }) },
        'line', { label: 'Choose date and time', icon: Clock, run: () => (setAt(toZoneField(g.meta.now, tz)), setOpen(true)) },
      ]} />
      <Dialog open={open} onClose={() => setOpen(false)} size="sm" title="Simulated date and time" about="Memories expire, moods change and quiet hours apply, as they would for real." footer={<Button look="solid" disabled={!at} onClick={() => (a.clock({ at: fromZoneField(at, tz) }), setOpen(false))}>Set the clock</Button>}>
        <Field label="New time" hint={`On the clock of the group, ${tz.replace('_', ' ')}.`}><Input type="datetime-local" value={at} onChange={(e) => setAt(e.target.value)} /></Field>
      </Dialog>
    </>
  )
}

const GAPS = [['20', 'after 20 seconds'], ['120', 'after 2 minutes'], ['1200', 'after 20 minutes'], ['10800', 'after 3 hours'], ['86400', 'a day later']].map(([value, label]) => ({ value, label }))
function Composer({ g, busy, locked, speaker, setSpeaker, replyTo, noReply, say, a, sticker, clearSticker }: { g: SimGroup; busy: boolean; locked: string; speaker: number; setSpeaker: (id: number) => void; replyTo: SimMessage | null; noReply: () => void; say: (s: Say) => Promise<void>; a: ChatActions; sticker: number | null; clearSticker: () => void }) {
  const [text, setText] = useState('')
  const [after, setAfter] = useState('20')
  const [file, setFile] = useState<string | null>(null)
  const [mark, setMark] = useState<number | null>(sticker)
  const [choose, setChoose] = useState(false)
  const [act, sending] = useAct()
  const field = useRef<HTMLTextAreaElement>(null)
  const pic = useRef<HTMLInputElement>(null)
  const all = useApi<StickerData>(mark ? '/api/stickers' : null).data?.stickers
  const chosen = all?.find((s) => s.id === mark)
  useEffect(() => {
    if (sticker) setMark(sticker)
  }, [sticker])
  useEffect(() => {
    if (replyTo) field.current?.focus()
  }, [replyTo])
  const ready = !busy && !locked && (text.trim() || file || mark)
  const go = async () => {
    if (!ready) return
    const s: Say = { user_id: speaker, text: text.trim(), kind: mark ? 'sticker' : file ? 'photo' : 'text', reply_to: replyTo?.tg_id ?? null, after: Number(after), file, sticker_id: mark }
    setText('')
    setFile(null)
    setMark(null)
    clearSticker()
    await say(s)
    field.current?.focus()
  }
  return (
    <footer className="border-t border-line p-3">
      <div className="mb-2 flex flex-wrap items-center gap-1.5">
        <div className="flex min-w-40 flex-1 items-center gap-1.5 overflow-x-auto [scrollbar-width:none]" role="radiogroup" aria-label="Who is speaking">
        {g.members.map((m) => (
          <button key={m.user_id} type="button" role="radio" aria-checked={speaker === m.user_id} onClick={() => setSpeaker(m.user_id)} className={cx('flex h-7 shrink-0 items-center gap-1.5 rounded-full border pr-2.5 pl-1 text-xs font-medium transition-colors', speaker === m.user_id ? 'border-accent bg-[color-mix(in_srgb,var(--accent)_16%,transparent)]' : 'border-line text-dim hover:text-text')}>
            <Avatar name={m.name} src={m.avatar ? `/api/sim/files/${m.avatar}` : undefined} className="size-5 text-2xs" />{m.name}
          </button>
        ))}
        </div>
        <span className="flex shrink-0 items-center gap-1.5">
          <Select size="sm" label="Time since the last message" className="w-38" value={after} onChange={setAfter} options={GAPS} />
          <Menu trigger={<Button size="sm" icon={Sparkles} disabled={busy || !!locked}>Bot's turn</Button>} items={[{ label: 'It joins the group', icon: UserPlus, run: a.join }, 'line', ...POSTS.map(([k, l]) => ({ label: l, icon: Bot, run: () => a.post(k) }))]} />
        </span>
      </div>
      {(replyTo || file || chosen) && (
        <div className="mb-2 flex flex-wrap gap-2 text-xs">
          {replyTo && <span className="flex max-w-full items-center gap-2 rounded-lg border-l-2 border-accent bg-hover py-1 pr-1 pl-2.5"><span className="truncate">Reply to <b>{replyTo.bot ? 'TrustMeBro' : replyTo.name}</b> <span className="text-dim">{replyTo.text}</span></span><Button look="ghost" size="sm" className="!size-5" icon={X} aria-label="No reply" onClick={noReply} /></span>}
          {file && <span className="relative"><img src={`/api/sim/files/${file}`} alt="Test picture" className="h-16 rounded-lg" /><Button size="sm" className="absolute! -top-1.5 -right-1.5 !size-5 bg-surface" icon={X} aria-label="Remove the picture" onClick={() => setFile(null)} /></span>}
          {chosen && <span className="relative"><StickerView sticker={chosen} play className="size-16" /><Button size="sm" className="absolute! -top-1.5 -right-1.5 !size-5 bg-surface" icon={X} aria-label="Remove the sticker" onClick={() => (setMark(null), clearSticker())} /></span>}
        </div>
      )}
      <form className="flex items-end gap-1.5" onSubmit={(e) => (e.preventDefault(), void go())}>
        <Button look="ghost" icon={ImagePlus} busy={sending} tip="Add a test picture" onClick={() => pic.current?.click()} />
        <Button look="ghost" icon={StickerIcon} tip="Send a sticker" onClick={() => setChoose(true)} />
        <Button look="ghost" icon={AtSign} tip="Talk to the bot" onClick={() => (setText((t) => (t.includes('@trustmebro') ? t : `@trustmebro ${t}`)), field.current?.focus())} />
        <textarea ref={field} aria-label="Message" rows={1} maxLength={1200} value={text} disabled={!!locked} placeholder={locked || `Write as ${g.members.find((m) => m.user_id === speaker)?.name ?? '…'}`} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing && (e.preventDefault(), void go())} className="field field-sizing-content max-h-32 min-h-9 flex-1 resize-none py-2" />
        <Tip text="Send"><Button type="submit" look="solid" icon={Send} aria-label="Send" disabled={!ready} /></Tip>
      </form>
      <input ref={pic} type="file" hidden accept="image/*" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) void act(async () => setFile((await upload<{ file: string }>('/api/sim/upload', [{ name: 'picture', file: f }])).file)) }} />
      <Chooser what="sticker" open={choose} onClose={() => setChoose(false)} onPick={(x) => (setMark(x.sticker!.id), setChoose(false))} />
    </footer>
  )
}
function EditMessage({ m, onClose, onSave }: { m: SimMessage | null; onClose: () => void; onSave: (t: string) => void }) {
  const [t, setT] = useState('')
  useEffect(() => setT(m?.text ?? ''), [m])
  return (
    <Dialog open={!!m} onClose={onClose} title="Edit this message" about="The past changes, what came after stays. Use Answer again to see a new reaction." footer={<Button look="solid" disabled={!t.trim()} onClick={() => (onSave(t), onClose())}>Save</Button>}>
      <textarea aria-label="Message" className="field min-h-24 resize-y" maxLength={1200} value={t} onChange={(e) => setT(e.target.value)} />
    </Dialog>
  )
}
