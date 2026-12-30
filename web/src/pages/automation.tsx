import { AlarmClock, AtSign, Ban, ChevronDown, ChevronUp, CircleHelp, Clock, Copy, Drama, FileImage, FlaskConical, Gauge, Hash, Hourglass, KeyRound, Laugh, ListChecks, type LucideIcon, MessageSquareText, Moon, Plus, Reply, Shuffle, SkipForward, SmilePlus, Sticker as StickerIcon, Text, Trash2, TriangleAlert, VolumeX, Workflow, X, Zap } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { type ReactNode, useEffect, useMemo, useState } from 'react'
import { MOOD_NAMES, moodName } from '../control.tsx'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, plural, span, title } from '../lib/format.ts'
import type { ContentPage, StickerData } from '../lib/types.ts'
import { GroupChecks, KINDS, useGroups } from '../parts.tsx'
import { SortList } from '../sort.tsx'
import { Badge, Button, Chips, Dialog, Empty, Field, Input, Load, Menu, Notice, NumberInput, Page, Panel, Segmented, Select, Slider, Switch, Toggle, confirm } from '../ui.tsx'
import { TagInput } from './stickers.tsx'

type When = { type: string; contains?: string; any?: string[]; hours?: number; at?: string; kind?: string | null; to?: string | null; emoji?: string | null }
type If = { type: string; is?: string; text?: string; per_minute?: number; below?: number }
type Act = { type: string; emotion?: string; category?: string | null; mood?: string; hours?: number; seconds?: number; kind?: string | null }
export type Spec = { when: When; if: If[]; then: Act[]; else: Act[]; probability: number; cooldown_min: number; groups: number[]; window: { from: string; to: string } | null; days: boolean[] }
type Rule = { id: number; name: string; enabled: boolean; position: number; spec: Spec; fires: number; last: number | null }
type Data = { rules: Rule[]; conflicts: { a: number; b: number; why: string }[]; limits: { per_minute: number; depth: number } }
type Trace = { rule: number; name: string; checks: { label: string; ok: boolean }[]; branch: 'then' | 'else' | 'none'; actions: Act[]; probability: number }

type Def<T> = Record<string, { name: string; icon: LucideIcon; make: T }>
const WHEN: Def<When> = {
  text: { name: 'Message contains text', icon: MessageSquareText, make: { type: 'text', contains: '' } },
  keyword: { name: 'Keyword detected', icon: KeyRound, make: { type: 'keyword', any: [] } },
  mention: { name: 'Bot is mentioned', icon: AtSign, make: { type: 'mention' } },
  reply_to_bot: { name: 'Member replies to the bot', icon: Reply, make: { type: 'reply_to_bot' } },
  inactive: { name: 'Group becomes inactive', icon: Hourglass, make: { type: 'inactive', hours: 6 } },
  time: { name: 'Time of day is reached', icon: AlarmClock, make: { type: 'time', at: '20:00' } },
  media: { name: 'Media is received', icon: FileImage, make: { type: 'media', kind: null } },
  mood_change: { name: 'Mood changes', icon: Drama, make: { type: 'mood_change', to: null } },
  reaction: { name: 'Reaction is received', icon: SmilePlus, make: { type: 'reaction', emoji: null } },
}
const IF: Def<If> = {
  topic: { name: 'Topic is', icon: Hash, make: { type: 'topic', is: 'gaming' } },
  mood: { name: 'Mood is', icon: Drama, make: { type: 'mood', is: 'chaotic' } },
  contains: { name: 'Message also contains', icon: MessageSquareText, make: { type: 'contains', text: '' } },
  calm: { name: 'Conversation is not serious', icon: Laugh, make: { type: 'calm' } },
  busy: { name: 'Chat is busy', icon: Gauge, make: { type: 'busy', per_minute: 4 } },
  posts_today: { name: 'Few posts today', icon: ListChecks, make: { type: 'posts_today', below: 4 } },
}
const ACT: Def<Act> = {
  sticker: { name: 'Send a sticker', icon: StickerIcon, make: { type: 'sticker', emotion: 'Suspicious' } },
  meme: { name: 'Post a meme', icon: Laugh, make: { type: 'meme', category: null } },
  joke: { name: 'Send a joke', icon: Text, make: { type: 'joke' } },
  reply: { name: 'Write an AI reply', icon: Zap, make: { type: 'reply' } },
  mood: { name: 'Change the mood', icon: Drama, make: { type: 'mood', mood: 'sleepy', hours: 6 } },
  delay: { name: 'Wait a moment', icon: Clock, make: { type: 'delay', seconds: 30 } },
  skip_post: { name: 'Skip the next planned post', icon: SkipForward, make: { type: 'skip_post', kind: null } },
  silent: { name: 'Remain silent', icon: VolumeX, make: { type: 'silent' } },
}
const TOPICS = ['gaming', 'roblox', 'programming', 'technology', 'school', 'work', 'food', 'sleep', 'music', 'movies', 'anime', 'sports', 'animals', 'memes', 'weather', 'travel', 'money', 'relationships', 'health', 'family', 'politics', 'religion']
const DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
const every = [true, true, true, true, true, true, true]
const blank = (change: Partial<Spec> = {}): Spec => ({ when: WHEN.text.make, if: [], then: [{ type: 'reply' }], else: [], probability: 100, cooldown_min: 30, groups: [], window: null, days: every, ...change })
const IDEAS: { name: string; about: string; icon: LucideIcon; spec: Spec }[] = [
  { name: 'Trust me bro', about: 'Somebody says it, the bot may have an opinion', icon: MessageSquareText, spec: blank({ when: { type: 'text', contains: 'trust me bro' }, if: [{ type: 'calm' }], then: [{ type: 'reply' }], probability: 60, cooldown_min: 60 }) },
  { name: 'Roblox gets a gaming sticker', about: 'A keyword and a fitting sticker', icon: StickerIcon, spec: blank({ when: { type: 'keyword', any: ['roblox'] }, then: [{ type: 'sticker', emotion: 'Gaming' }], probability: 50, cooldown_min: 90 }) },
  { name: 'Six quiet hours', about: 'A random meme wakes the chat up', icon: Hourglass, spec: blank({ when: { type: 'inactive', hours: 6 }, then: [{ type: 'meme', category: null }], cooldown_min: 720, window: { from: '10:00', to: '23:00' } }) },
  { name: 'Midnight makes it sleepy', about: 'A mood change until the morning', icon: Moon, spec: blank({ when: { type: 'time', at: '00:00' }, then: [{ type: 'mood', mood: 'sleepy', hours: 7 }], cooldown_min: 0 }) },
]
const moods = MOOD_NAMES.map((m) => ({ value: m, label: moodName(m) }))

// ------------------------------------------------------------ words for a rule

export function sayWhen(w: When): string {
  switch (w.type) {
    case 'text': return `somebody writes "${w.contains || '…'}"`
    case 'keyword': return `somebody mentions ${w.any?.length ? w.any.join(' or ') : '…'}`
    case 'mention': return 'somebody talks to the bot'
    case 'reply_to_bot': return 'somebody replies to the bot'
    case 'inactive': return `nobody writes for ${span((w.hours ?? 0) * 3600, 2)}`
    case 'time': return `the clock says ${w.at}`
    case 'media': return w.kind ? `somebody sends a ${KINDS[w.kind]?.name.toLowerCase() ?? w.kind}` : 'somebody sends any media'
    case 'mood_change': return w.to ? `the mood becomes ${moodName(w.to)}` : 'the mood changes'
    case 'reaction': return `somebody reacts with ${w.emoji || 'any emoji'}`
  }
  return w.type
}
export function sayAct(a: Act): string {
  switch (a.type) {
    case 'sticker': return `send a ${a.emotion} sticker`
    case 'meme': return a.category ? `post something from ${title(a.category)}` : 'post a random meme'
    case 'joke': return 'send a joke'
    case 'reply': return 'write a reply'
    case 'mood': return `become ${moodName(a.mood ?? '')}${a.hours ? ` for ${a.hours} h` : ''}`
    case 'delay': return `wait ${span(a.seconds ?? 0)}`
    case 'skip_post': return `skip the next ${a.kind ? (KINDS[a.kind]?.name.toLowerCase() ?? a.kind) : 'post'}`
    case 'silent': return 'say nothing'
  }
  return a.type
}

// ------------------------------------------------------------ nodes

const TONE = { when: 'var(--accent)', if: 'var(--c5)', then: 'var(--ok)', else: 'var(--c6)' }
type Side = keyof typeof TONE
function Node({ side, icon: I, picker, onRemove, onUp, onDown, children, lit }: { side: Side; icon: LucideIcon; picker: ReactNode; onRemove?: () => void; onUp?: () => void; onDown?: () => void; children?: ReactNode; lit?: boolean | null }) {
  return (
    <motion.div layout="position" initial={{ opacity: 0, scale: 0.96 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.96 }} transition={{ duration: 0.18 }} className="relative w-full rounded-2xl border bg-raised shadow-[0_10px_30px_-18px_var(--shade)]" style={{ borderColor: `color-mix(in srgb, ${TONE[side]} ${lit ? 90 : 38}%, transparent)`, opacity: lit === false ? 0.45 : undefined }}>
      <div className="flex items-center gap-2.5 p-2.5">
        <span className="grid size-8 shrink-0 place-items-center rounded-lg @max-3xs:hidden" style={{ background: `color-mix(in srgb, ${TONE[side]} 18%, transparent)`, color: TONE[side] }}><I className="size-4" /></span>
        <div className="min-w-0 grow">{picker}</div>
        {onUp && <Button look="ghost" size="sm" icon={ChevronUp} aria-label="Do this earlier" onClick={onUp} />}
        {onDown && <Button look="ghost" size="sm" icon={ChevronDown} aria-label="Do this later" onClick={onDown} />}
        {onRemove && <Button look="ghost" size="sm" icon={X} aria-label="Remove this step" onClick={onRemove} />}
      </div>
      {children && <div className="border-t border-line px-3 py-2.5">{children}</div>}
    </motion.div>
  )
}
const Label = ({ side, text }: { side: Side; text: string }) => <span className="z-10 rounded-full border bg-surface px-3 py-1 text-2xs font-bold tracking-[0.14em]" style={{ color: TONE[side], borderColor: `color-mix(in srgb, ${TONE[side]} 45%, transparent)` }}>{text}</span>
/** A line between two nodes. The dashes move in the direction the rule runs. */
const Wire = ({ tone = 'var(--edge)', tall }: { tone?: string; tall?: boolean }) => (
  <svg aria-hidden width="2" height={tall ? 34 : 22} className="shrink-0 overflow-visible"><line x1="1" y1="0" x2="1" y2={tall ? 34 : 22} stroke={tone} strokeWidth="2" strokeDasharray="4 4" style={{ animation: 'flow 1s linear infinite' }} /></svg>
)
const Fork = () => (
  <svg aria-hidden viewBox="0 0 100 40" preserveAspectRatio="none" className="hidden h-10 w-full md:block">
    {[['M50 0 C50 26 25 14 25 40', TONE.then], ['M50 0 C50 26 75 14 75 40', TONE.else]].map(([d, c]) => <path key={d} d={d} fill="none" stroke={c} strokeWidth="2" strokeDasharray="4 4" vectorEffect="non-scaling-stroke" style={{ animation: 'flow 1s linear infinite' }} />)}
  </svg>
)
function Pick<T extends { type: string }>({ defs, value, onChange, label }: { defs: Def<T>; value: T; onChange: (v: T) => void; label: string }) {
  return <Select label={label} value={value.type} onChange={(t) => onChange(defs[t].make)} options={Object.entries(defs).map(([k, d]) => ({ value: k, label: d.name, icon: d.icon }))} />
}
function Add<T>({ defs, onAdd, label }: { defs: Def<T>; onAdd: (v: T) => void; label: string }) {
  return <Menu align="start" trigger={<Button size="sm" icon={Plus} className="border-dashed">{label}</Button>} items={Object.values(defs).map((d) => ({ label: d.name, icon: d.icon, run: () => onAdd(d.make) }))} />
}

function WhenFields({ w, set }: { w: When; set: (w: When) => void }) {
  const row = 'flex flex-wrap items-center gap-2 text-[0.8125rem]'
  switch (w.type) {
    case 'text': return <Field label="Text to look for" hint="Capitals and punctuation do not matter."><Input value={w.contains} maxLength={80} placeholder="trust me bro" onChange={(e) => set({ ...w, contains: e.target.value })} /></Field>
    case 'keyword': return <Field label="Any of these words"><TagInput label="Add a keyword" value={w.any ?? []} onChange={(any) => set({ ...w, any })} /></Field>
    case 'inactive': return <div className={row}>after <NumberInput label="Hours of silence" className="w-28" value={w.hours ?? 6} min={0.25} max={336} step={0.25} unit="h" onDone={(hours) => set({ ...w, hours })} /> of silence, once per quiet spell</div>
    case 'time': return <div className={row}>at <Input type="time" aria-label="Time of day" className="w-32" value={w.at} onChange={(e) => e.target.value && set({ ...w, at: e.target.value })} /> in the group's time zone</div>
    case 'media': return <Select label="Kind of media" value={w.kind ?? ''} onChange={(kind) => set({ ...w, kind: kind || null })} options={[{ value: '', label: 'Any media' }, { value: 'photo', label: 'Photo' }, { value: 'video', label: 'Video' }, { value: 'gif', label: 'GIF' }, { value: 'sticker', label: 'Sticker' }, { value: 'voice', label: 'Voice message' }]} />
    case 'mood_change': return <Select label="New mood" value={w.to ?? ''} onChange={(to) => set({ ...w, to: to || null })} options={[{ value: '', label: 'To any mood' }, ...moods]} />
    case 'reaction': return <><Field label="Emoji" hint="Empty means any reaction. Telegram tells the bot about reactions only when it is an admin of the group."><Input value={w.emoji ?? ''} maxLength={8} className="w-24" placeholder="💀" onChange={(e) => set({ ...w, emoji: e.target.value.trim() || null })} /></Field></>
  }
  return null
}
function IfFields({ c, set }: { c: If; set: (c: If) => void }) {
  switch (c.type) {
    case 'topic': return <Select label="Topic" value={c.is ?? ''} onChange={(is) => set({ ...c, is })} options={[...new Set([c.is ?? '', ...TOPICS])].filter(Boolean).map((t) => ({ value: t, label: title(t) }))} />
    case 'mood': return <Select label="Mood" value={c.is ?? ''} onChange={(is) => set({ ...c, is })} options={moods} />
    case 'contains': return <Input aria-label="Text" value={c.text} maxLength={80} placeholder="for example: again" onChange={(e) => set({ ...c, text: e.target.value })} />
    case 'busy': return <div className="flex items-center gap-2 text-[0.8125rem]">at least <NumberInput label="Messages a minute" className="w-40" value={c.per_minute ?? 4} min={0} max={100} unit="a minute" onDone={(per_minute) => set({ ...c, per_minute })} /></div>
    case 'posts_today': return <div className="flex items-center gap-2 text-[0.8125rem]">fewer than <NumberInput label="Posts today" className="w-32" value={c.below ?? 4} min={1} max={50} unit="posts" onDone={(below) => set({ ...c, below })} /></div>
  }
  return null
}
function ActFields({ a, set, collections, cats }: { a: Act; set: (a: Act) => void; collections: string[]; cats: { key: string; label: string }[] }) {
  switch (a.type) {
    case 'sticker': return <Select label="Feeling" value={a.emotion ?? ''} onChange={(emotion) => set({ ...a, emotion })} options={[...new Set([a.emotion ?? '', ...collections])].filter(Boolean).map((c) => ({ value: c, label: c }))} />
    case 'meme': return <Select label="Category" value={a.category ?? ''} onChange={(category) => set({ ...a, category: category || null })} options={[{ value: '', label: 'Any category' }, ...cats.map((c) => ({ value: c.key, label: c.label }))]} />
    case 'mood': return <div className="grid grid-cols-[1fr_7rem] gap-2"><Select label="Mood" value={a.mood ?? ''} onChange={(mood) => set({ ...a, mood })} options={moods} /><NumberInput label="Hours, 0 means until something changes it" value={a.hours ?? 0} min={0} max={720} unit="h" onDone={(hours) => set({ ...a, hours })} /></div>
    case 'delay': return <NumberInput label="Seconds to wait" value={a.seconds ?? 30} min={1} max={3600} unit="seconds" className="w-40" onDone={(seconds) => set({ ...a, seconds })} />
    case 'skip_post': return <Select label="Kind of post" value={a.kind ?? ''} onChange={(kind) => set({ ...a, kind: kind || null })} options={[{ value: '', label: 'Whatever is next' }, ...['video', 'picture', 'joke', 'rare'].map((k) => ({ value: k, label: KINDS[k].name }))]} />
  }
  return null
}

function Steps({ side, list, set, lit, extra }: { side: 'then' | 'else'; list: Act[]; set: (l: Act[]) => void; lit: boolean | null; extra: { collections: string[]; cats: { key: string; label: string }[] } }) {
  const put = (i: number, a: Act | null) => set(a ? list.map((x, j) => (j === i ? a : x)) : list.filter((_, j) => j !== i))
  const swap = (i: number, j: number) => set(list.map((x, n) => (n === i ? list[j] : n === j ? list[i] : x)))
  return (
    <div className="@container flex min-w-0 flex-1 flex-col items-center">
      <Label side={side} text={side === 'then' ? 'THEN' : 'ELSE'} />
      <AnimatePresence initial={false}>
        {list.map((a, i) => {
          const fields = ActFields({ a, set: (v) => put(i, v), ...extra })
          return (
            <div key={i} className="flex w-full flex-col items-center">
              <Wire tone={TONE[side]} />
              <Node side={side} icon={ACT[a.type]?.icon ?? CircleHelp} lit={lit} picker={<Pick defs={ACT} value={a} label="Action" onChange={(v) => put(i, v)} />} onRemove={() => put(i, null)} onUp={i > 0 ? () => swap(i, i - 1) : undefined} onDown={i < list.length - 1 ? () => swap(i, i + 1) : undefined}>{fields}</Node>
            </div>
          )
        })}
      </AnimatePresence>
      <Wire tone={TONE[side]} />
      {list.length < 10 && <Add defs={ACT} label={list.length ? 'Add a step' : side === 'then' ? 'Add an action' : 'Otherwise do this'} onAdd={(a) => set([...list, a])} />}
    </div>
  )
}

function Canvas({ spec: s, set, trace }: { spec: Spec; set: (c: Partial<Spec>) => void; trace: Trace | null }) {
  const collections = useApi<StickerData>('/api/stickers').data?.collections ?? []
  const cats = useApi<ContentPage>('/api/content?limit=1').data?.categories ?? []
  const extra = { collections: collections.filter((c) => c !== 'Custom'), cats }
  const lit = (b: 'then' | 'else') => (trace ? trace.branch === b : null)
  // Conditions come last in the list of checks, in their own order.
  const held = (i: number) => (trace ? (trace.checks[trace.checks.length - s.if.length + i]?.ok ?? null) : null)
  return (
    <div className="flex flex-col items-center rounded-2xl border border-line bg-[radial-gradient(var(--line)_1px,transparent_1px)] bg-[size:18px_18px] px-3 py-6 sm:px-6">
      <Label side="when" text="WHEN" />
      <Wire tone={TONE.when} />
      <div className="w-full max-w-md"><Node side="when" icon={WHEN[s.when.type]?.icon ?? CircleHelp} lit={trace ? trace.checks[0]?.ok : null} picker={<Pick defs={WHEN} value={s.when} label="Trigger" onChange={(when) => set({ when })} />}>{WhenFields({ w: s.when, set: (when) => set({ when }) })}</Node></div>
      <Wire tone={TONE.if} />
      <Label side="if" text="IF" />
      <AnimatePresence initial={false}>
        {s.if.map((c, i) => (
          <div key={i} className="flex w-full max-w-md flex-col items-center">
            {i ? <span className="py-1 text-2xs font-semibold text-faint">AND</span> : <Wire tone={TONE.if} />}
            <Node side="if" icon={IF[c.type]?.icon ?? CircleHelp} lit={held(i)} picker={<Pick defs={IF} value={c} label="Condition" onChange={(v) => set({ if: s.if.map((x, j) => (j === i ? v : x)) })} />} onRemove={() => set({ if: s.if.filter((_, j) => j !== i) })}>{IfFields({ c, set: (v) => set({ if: s.if.map((x, j) => (j === i ? v : x)) }) })}</Node>
          </div>
        ))}
      </AnimatePresence>
      <Wire tone={TONE.if} />
      {s.if.length < 10 && <Add defs={IF} label={s.if.length ? 'And also' : 'Always. Add a condition'} onAdd={(c) => set({ if: [...s.if, c] })} />}
      <Fork />
      <div className="mt-4 flex w-full flex-col gap-8 md:mt-0 md:flex-row md:gap-5">
        <Steps side="then" list={s.then} set={(then) => set({ then })} lit={lit('then')} extra={extra} />
        {s.if.length || s.else.length ? <Steps side="else" list={s.else} set={(v) => set({ else: v })} lit={lit('else')} extra={extra} /> : <div className="flex flex-1 flex-col items-center"><Label side="else" text="ELSE" /><p className="mt-4 max-w-48 text-center text-xs text-dim">Without a condition there is no "otherwise".</p></div>}
      </div>
    </div>
  )
}

function Limits({ s, set }: { s: Spec; set: (c: Partial<Spec>) => void }) {
  const groups = useGroups().data ?? []
  const [some, setSome] = useState(s.groups.length > 0)
  return (
    <Panel title="How often and where">
      <div className="grid gap-x-10 gap-y-5 lg:grid-cols-2">
        <div>
          <div className="mb-1 flex justify-between text-[0.8125rem]"><span className="font-medium">Chance</span><output className="font-mono tabular-nums">{s.probability}%</output></div>
          <Slider label="Chance that the rule runs" value={s.probability} onChange={(probability) => set({ probability })} />
          <p className="mt-1 text-xs text-dim">Rolled anew every time the trigger happens. Below 100 it feels less like a machine.</p>
          <Field className="mt-4" label="Rest after running" hint="For each group. 0 means no rest."><NumberInput label="Rest after running" className="w-44" value={s.cooldown_min} min={0} max={43200} unit="min" onDone={(cooldown_min) => set({ cooldown_min })} /></Field>
        </div>
        <div className="flex flex-col gap-3">
          <Toggle label="Only at certain hours" on={!!s.window} onChange={(v) => set({ window: v ? { from: '10:00', to: '23:00' } : null })} />
          {s.window && <div className="flex items-center gap-2 text-[0.8125rem]"><Input type="time" aria-label="From" className="w-32" value={s.window.from} onChange={(e) => e.target.value && set({ window: { ...s.window!, from: e.target.value } })} /> to <Input type="time" aria-label="Until" className="w-32" value={s.window.to} onChange={(e) => e.target.value && set({ window: { ...s.window!, to: e.target.value } })} /></div>}
          <div><h3 className="mb-1.5 text-[0.8125rem] font-medium">Days</h3><Chips label="Days" options={DAYS.map((d, i) => ({ value: String(i), label: d }))} value={s.days.flatMap((on, i) => (on ? [String(i)] : []))} onChange={(v) => v.length && set({ days: DAYS.map((_, i) => v.includes(String(i))) })} /></div>
          {groups.length > 0 && <Toggle label="Only in some groups" on={some} onChange={(v) => (setSome(v), !v && set({ groups: [] }))} />}
          {some && <GroupChecks value={s.groups} onChange={(g) => set({ groups: g })} />}
        </div>
      </div>
    </Panel>
  )
}

// ------------------------------------------------------------ tester

const EVENT_OF: Record<string, string> = { inactive: 'inactive', time: 'time', mood_change: 'mood', reaction: 'reaction' }
function Tester({ spec, saved, onTrace }: { spec: Spec | null; saved: number; onTrace: (t: Trace | null) => void }) {
  const [all, setAll] = useState(!spec)
  const [event, setEvent] = useState('message')
  const [f, setF] = useState({ text: 'trust me bro', to_bot: false, reply_to_bot: false, media: '', hours: 6, at: '20:00', mood: 'sarcastic', emoji: '💀', per_minute: 2, posts_today: 1 })
  const [out, setOut] = useState<{ traces: Trace[]; topic: string; serious: boolean } | null>(null)
  const [act, busy] = useAct()
  const type = spec?.when.type
  useEffect(() => {
    if (!spec) return
    // Start with an event that fits the trigger.
    const w = spec.when
    setEvent(EVENT_OF[w.type] ?? 'message')
    setF((x) => ({ ...x, text: w.contains || w.any?.[0] || x.text, to_bot: w.type === 'mention', reply_to_bot: w.type === 'reply_to_bot', media: w.type === 'media' ? (w.kind ?? 'photo') : '', hours: w.hours ?? x.hours, at: w.at ?? x.at, mood: w.to ?? x.mood, emoji: w.emoji ?? x.emoji }))
    setOut(null)
    onTrace(null)
  }, [type, spec?.when.contains, spec?.when.at, spec?.when.hours, spec?.when.kind, spec?.when.any?.[0]]) // eslint-disable-line
  const run = () => void act(async () => {
    const r = await send<NonNullable<typeof out>>('POST', '/api/rules/test', { event, ...f, media: f.media || null, group: spec?.groups[0] ?? 0, ...(!all && spec && { rule: spec }) })
    setOut(r)
    onTrace(all ? null : (r.traces[0] ?? null))
  })
  const put = (c: Partial<typeof f>) => setF({ ...f, ...c })
  return (
    <Panel title="Try it" icon={FlaskConical} hint="Imagines an event. Nothing is sent and no rest period starts.">
      <form className="flex flex-col gap-3" onSubmit={(e) => (e.preventDefault(), run())}>
        {spec && saved > 0 && <Segmented size="sm" label="What to test" value={all ? 'all' : 'one'} onChange={(v) => (setAll(v === 'all'), setOut(null), onTrace(null))} options={[{ value: 'one', label: 'This rule' }, { value: 'all', label: 'All saved rules' }]} />}
        <Select label="What happens" value={event} onChange={setEvent} options={[{ value: 'message', label: 'Somebody sends a message' }, { value: 'inactive', label: 'The group is quiet' }, { value: 'time', label: 'The clock moves on' }, { value: 'mood', label: 'The mood changes' }, { value: 'reaction', label: 'Somebody reacts' }]} />
        {event === 'message' && <><Input aria-label="Message" value={f.text} maxLength={300} onChange={(e) => put({ text: e.target.value })} placeholder="What they write" /><div className="grid grid-cols-2 gap-x-3"><Toggle label="To the bot" on={f.to_bot} onChange={(to_bot) => put({ to_bot })} /><Toggle label="A reply to it" on={f.reply_to_bot} onChange={(reply_to_bot) => put({ reply_to_bot })} /></div><Select label="With media" value={f.media} onChange={(media) => put({ media })} options={[{ value: '', label: 'No media' }, { value: 'photo', label: 'With a photo' }, { value: 'video', label: 'With a video' }, { value: 'gif', label: 'With a GIF' }, { value: 'sticker', label: 'A sticker' }, { value: 'voice', label: 'A voice message' }]} /></>}
        {event === 'inactive' && <NumberInput label="Hours of silence" value={f.hours} min={0} max={336} step={0.5} unit="h of silence" onDone={(hours) => put({ hours })} />}
        {event === 'reaction' && <Input aria-label="Emoji" value={f.emoji} maxLength={8} onChange={(e) => put({ emoji: e.target.value })} />}
        <div className="grid grid-cols-2 gap-2">
          <Field label="Local time"><Input type="time" value={f.at} onChange={(e) => e.target.value && put({ at: e.target.value })} /></Field>
          <Field label="Mood"><Select label="Mood" value={f.mood} onChange={(mood) => put({ mood })} options={moods} /></Field>
          <Field label="Chat speed"><NumberInput label="Messages a minute" value={f.per_minute} min={0} max={100} unit="/ min" onDone={(per_minute) => put({ per_minute })} /></Field>
          <Field label="Posts today"><NumberInput label="Posts today" value={f.posts_today} min={0} max={100} onDone={(posts_today) => put({ posts_today })} /></Field>
        </div>
        <Button type="submit" look="soft" icon={FlaskConical} busy={busy}>Run the test</Button>
      </form>
      {out && (
        <div className="mt-4 flex flex-col gap-3" role="status">
          {event === 'message' && <p className="text-xs text-dim">Topic: {title(out.topic || 'none')}{out.serious && ', a serious moment'}.</p>}
          {!out.traces.length && <p className="text-[0.8125rem] text-dim">No rule is turned on.</p>}
          {out.traces.map((t) => (
            <div key={t.rule} className="rounded-xl border border-line p-3 text-[0.8125rem]">
              <div className="mb-1.5 flex items-center justify-between gap-2"><b className="truncate font-medium">{t.name}</b><Badge tone={t.branch === 'then' ? 'ok' : t.branch === 'else' ? 'warn' : 'plain'}>{t.branch === 'none' ? 'does nothing' : t.branch.toUpperCase()}</Badge></div>
              <ul className="flex flex-col gap-0.5 text-xs">{t.checks.map((c, i) => <li key={i} className={c.ok ? 'text-dim' : 'text-bad'}>{c.ok ? '✓' : '✗'} {c.label}</li>)}</ul>
              {t.branch !== 'none' && <p className="mt-2 border-t border-line pt-2">It would {t.actions.map(sayAct).join(', then ')}{t.probability < 100 && <span className="text-dim">, in {t.probability}% of the cases</span>}.</p>}
            </div>
          ))}
        </div>
      )}
    </Panel>
  )
}

// ------------------------------------------------------------ page

type Draft = { id: number | null; name: string; enabled: boolean; spec: Spec }
export default function AutomationPage() {
  const data = useApi<Data>('/api/rules')
  return (
    <Page wide title="Automation Builder" about="When something happens, if it fits, then do this. No code, no surprises.">
      <Load of={data}>{(d) => <Builder d={d} />}</Load>
    </Page>
  )
}
function Builder({ d }: { d: Data }) {
  const [draft, setDraft] = useState<Draft | null>(null)
  const [trace, setTrace] = useState<Trace | null>(null)
  const [ideas, setIdeas] = useState(false)
  const [act, busy] = useAct()
  const saved = d.rules.find((r) => r.id === draft?.id)
  const dirty = !!draft && (!saved || JSON.stringify([saved.name, saved.spec]) !== JSON.stringify([draft.name, draft.spec]))
  const conflicts = useMemo(() => d.conflicts.filter((c) => !draft?.id || c.a === draft.id || c.b === draft.id), [d.conflicts, draft?.id])
  const open = async (next: Draft | null) => {
    if (dirty && !(await confirm({ title: 'Leave without saving?', body: 'Your changes to this rule are lost.', yes: 'Leave', bad: true }))) return
    setTrace(null)
    setDraft(next)
  }
  useEffect(() => {
    if (!draft && d.rules.length) setDraft(of(d.rules[0]))
  }, []) // eslint-disable-line
  const save = () => void act(async () => {
    const body = { name: draft!.name, enabled: draft!.enabled, spec: draft!.spec }
    const r = await send<{ id?: number }>(draft!.id ? 'PUT' : 'POST', draft!.id ? `/api/rules/${draft!.id}` : '/api/rules', body)
    if (r?.id) setDraft({ ...draft!, id: r.id })
  }, 'Rule saved')
  const remove = async (r: Rule) => {
    if (!(await confirm({ title: `Delete "${r.name}"?`, body: 'The rule stops working right away.', yes: 'Delete', bad: true }))) return
    await act(() => send('DELETE', `/api/rules/${r.id}`, undefined, { sure: true }), 'Rule deleted')
    if (draft?.id === r.id) setDraft(null)
  }
  const set = (c: Partial<Spec>) => (setTrace(null), setDraft((x) => x && { ...x, spec: { ...x.spec, ...c } }))
  return (
    <div className="grid gap-5 xl:grid-cols-[19rem_1fr_20rem]">
      <aside className="flex flex-col gap-3 xl:sticky xl:top-20 xl:self-start">
        <Button look="solid" icon={Plus} onClick={() => setIdeas(true)}>New rule</Button>
        {d.rules.length ? (
          <SortList items={d.rules} name={(r) => r.name} onOrder={(ids) => void act(() => send('POST', '/api/rules/order', { ids }))} className="flex flex-col gap-1.5">
            {(r, handle) => (
              <div className={cx('group flex items-center gap-1.5 rounded-xl border bg-surface p-2 pl-1 transition-colors', draft?.id === r.id ? 'border-[color-mix(in_srgb,var(--accent)_60%,transparent)]' : 'border-line hover:border-edge')}>
                {handle}
                <button type="button" aria-current={draft?.id === r.id} onClick={() => void open(of(r))} className={cx('min-w-0 grow text-left', !r.enabled && 'opacity-55')}>
                  <span className="flex items-center gap-1.5"><span className="truncate text-[0.8125rem] font-medium">{r.name}</span>{d.conflicts.some((c) => c.a === r.id || c.b === r.id) && <TriangleAlert className="size-3.5 shrink-0 text-warn" aria-label="Has a conflict" />}</span>
                  <span className="block truncate text-xs text-dim">When {sayWhen(r.spec.when)}</span>
                  <span className="block truncate text-2xs text-faint">{r.fires ? `ran ${plural(r.fires, 'time')} this week, last ${ago(r.last)}` : 'did not run this week'}</span>
                </button>
                <Switch small label={`Use the rule ${r.name}`} on={r.enabled} onChange={(enabled) => void act(() => send('PATCH', `/api/rules/${r.id}`, { enabled })).then(() => draft?.id === r.id && setDraft((x) => x && { ...x, enabled }))} />
              </div>
            )}
          </SortList>
        ) : <p className="px-1 text-[0.8125rem] text-dim">No rules yet. The bot works fine without any.</p>}
        <p className="px-1 text-xs text-faint">Rules run from top to bottom. "Remain silent" stops everything below it.</p>
      </aside>

      <div className="flex min-w-0 flex-col gap-4">
        {draft ? (
          <>
            <div className="flex flex-wrap items-center gap-2">
              <Input aria-label="Name of the rule" value={draft.name} maxLength={80} onChange={(e) => setDraft({ ...draft, name: e.target.value })} className="min-w-48 flex-1 text-[0.9375rem]! font-semibold" placeholder="Name this rule" />
              {dirty && <Badge tone="warn">Not saved</Badge>}
              <Button look="solid" busy={busy} disabled={!dirty || !draft.name.trim()} onClick={save}>Save rule</Button>
              {saved && <Menu trigger={<Button icon={ChevronDown} aria-label="More actions" />} items={[{ label: 'Make a copy', icon: Copy, run: () => void open({ id: null, name: `${saved.name} copy`, enabled: false, spec: saved.spec }) }, dirty && { label: 'Undo my changes', icon: Shuffle, run: () => setDraft(of(saved)) }, 'line', { label: 'Delete', icon: Trash2, bad: true, run: () => void remove(saved) }]} />}
            </div>
            <p className="text-[0.8125rem] text-dim">When {sayWhen(draft.spec.when)}{draft.spec.if.length > 0 && ', if it fits'}, {draft.spec.then.length ? draft.spec.then.map(sayAct).join(', then ') : 'do nothing'}{draft.spec.probability < 100 && `, in ${draft.spec.probability}% of the cases`}.</p>
            {conflicts.map((c, i) => <Notice key={i} tone="warn" icon={TriangleAlert}>{c.why}.</Notice>)}
            <Canvas spec={draft.spec} set={set} trace={trace} />
            <Limits key={draft.id ?? 'new'} s={draft.spec} set={set} />
          </>
        ) : (
          <Panel><Empty icon={Workflow} title="Build the first rule" action={<Button look="solid" icon={Plus} onClick={() => setIdeas(true)}>New rule</Button>}>Rules add habits on top of the bot's own judgement. It still stays quiet in serious moments.</Empty></Panel>
        )}
      </div>

      <aside className="flex flex-col gap-4 xl:sticky xl:top-20 xl:max-h-[calc(100dvh-6rem)] xl:self-start xl:overflow-y-auto">
        <Tester spec={draft?.spec ?? null} saved={d.rules.length} onTrace={setTrace} />
        <Panel title="Built-in brakes" icon={Ban}>
          <ul className="flex flex-col gap-1.5 text-xs text-dim">
            <li>At most {d.limits.per_minute} rule runs a minute in one group.</li>
            <li>A mood changed by a rule may start other rules, but only {d.limits.depth} steps deep. Circles stop there.</li>
            <li>The bot never reacts to its own messages.</li>
            <li>In serious conversations nothing funny is sent, whatever a rule says.</li>
            <li>Rules are plain settings. They cannot run code.</li>
          </ul>
        </Panel>
      </aside>

      <Dialog open={ideas} onClose={() => setIdeas(false)} title="New rule" about="Start from an idea or from nothing." size="lg">
        <ul className="grid gap-2 sm:grid-cols-2">
          {[...IDEAS, { name: 'Start from nothing', about: 'An empty rule', icon: Plus, spec: blank() }].map((x) => (
            <li key={x.name}>
              <button type="button" onClick={() => { setIdeas(false); void open({ id: null, name: x.about === 'An empty rule' ? 'New rule' : x.name, enabled: true, spec: x.spec }) }} className="flex h-full w-full items-start gap-3 rounded-xl border border-line p-3 text-left transition-colors hover:border-accent hover:bg-hover">
                <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-hover"><x.icon className="size-4 text-accent2" /></span>
                <span className="min-w-0"><span className="block font-medium">{x.name}</span><span className="block text-xs text-dim">{x.about}</span></span>
              </button>
            </li>
          ))}
        </ul>
      </Dialog>
    </div>
  )
}
const of = (r: Rule): Draft => ({ id: r.id, name: r.name, enabled: r.enabled, spec: r.spec })
