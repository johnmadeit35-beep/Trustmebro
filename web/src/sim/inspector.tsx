import { Brain, Check, CircleSlash, Clock3, Cpu, Eye, FlaskConical, Plus, RadioTower, Sparkles, Trash2, TriangleAlert } from 'lucide-react'
import { type ReactNode, useEffect, useState } from 'react'
import { MOOD_NAMES, moodName } from '../control.tsx'
import { send, useAct, useApi } from '../lib/api.ts'
import { cx, ms, num, percent, plural, span, title } from '../lib/format.ts'
import type { Outcome, Personality, SimGroup, SimMessage } from '../lib/types.ts'
import { ACTIONS, GroupChecks, KNOBS, KnobRow, StickerView } from '../parts.tsx'
import { Badge, Button, CheckBox, Dialog, Input, Meter, Notice, Segmented, Select, Toggle, confirm } from '../ui.tsx'

const COOL: Record<string, string> = { spontaneous_in: 'Speaking unasked', group_roast_in: 'Roasting anyone', member_roast_in: 'Roasting this person' }
function Fact({ label, children }: { label: string; children: ReactNode }) {
  return <div className="min-w-0"><dt className="text-2xs text-faint">{label}</dt><dd className="truncate text-[0.8125rem] font-medium">{children}</dd></div>
}
function Gauge({ label, value, tone }: { label: string; value: number | undefined; tone?: 'risk' }) {
  const v = value ?? 0
  return (
    <div>
      <div className="mb-1 flex justify-between text-xs"><span className="text-dim">{label}</span><span className="font-mono tabular-nums">{percent(v)}</span></div>
      <Meter value={v * 100} max={100} label={label} warn={tone ? 0.4 : 2} bad={tone ? 0.7 : 2} />
    </div>
  )
}

export function Inspector({ g, m }: { g: SimGroup; m: SimMessage | null }) {
  const o: Partial<Outcome> | null | undefined = m?.data?.outcome
  const cool = o?.cooldowns ?? g.cooldowns ?? {}
  const post = m?.bot && m.data?.name
  if (!o)
    return (
      <div className="flex flex-col gap-4">
        <div className="rounded-xl border border-dashed border-edge p-4 text-[0.8125rem] text-dim">
          {post ? <><p className="font-medium text-text">{m.data!.name}</p><p>Written {m.data!.offline ? 'by the scripted model' : `by ${m.data!.model}`}. It was asked for, so there was no decision to make.</p></>
            : m ? 'There is no decision for this message.' : 'Send a message, or click one, to see what the bot made of it.'}
        </div>
        <Cooldowns g={g} cool={cool} />
      </div>
    )
  const silent = o.action === 'REMAIN_SILENT' || o.action === 'IGNORE'
  const act = ACTIONS[o.action ?? ''] ?? { name: title(o.action ?? '') }
  return (
    <div className="flex flex-col gap-5">
      <div className="flex items-start gap-3">
        <span className={cx('grid size-10 shrink-0 place-items-center rounded-xl', silent ? 'bg-hover text-faint' : 'bg-[color-mix(in_srgb,var(--accent)_18%,transparent)] text-accent2')}>{silent ? <CircleSlash className="size-5" /> : <Sparkles className="size-5" />}</span>
        <div className="min-w-0">
          <p className="text-[0.9375rem] font-semibold tracking-tight">{act.name}</p>
          <p className="text-[0.8125rem] text-dim">{o.summary}</p>
        </div>
      </div>
      {o.error && <Notice tone="warn" icon={TriangleAlert}>{o.error}</Notice>}
      <dl className="grid grid-cols-2 gap-x-4 gap-y-2.5">
        <Fact label="Mood">{o.mood ? moodName(o.mood) : moodName(g.mood)}</Fact>
        <Fact label="Topic">{title(o.topic || 'none')}</Fact>
        <Fact label="Emotion">{o.emotion ? title(o.emotion) : '–'}</Fact>
        <Fact label="Tone">{o.tone ? title(o.tone) : '–'}</Fact>
        <Fact label="Why it was considered">{o.trigger === 'direct' ? 'Somebody talked to it' : o.trigger === 'spontaneous' ? 'Its own idea' : title(o.trigger ?? '–')}</Fact>
        <Fact label="Moment">{o.situation ? title(o.situation) : o.intent ? title(o.intent) : '–'}</Fact>
      </dl>
      {o.sincere && <Badge tone="ok" icon={Check} className="self-start">Serious moment, no jokes</Badge>}
      <div className="grid grid-cols-2 gap-x-4 gap-y-3">
        <Gauge label="Relevance" value={o.relevance} /><Gauge label="Confidence" value={o.confidence} />
        <Gauge label="Humor, estimated" value={o.humor} /><Gauge label="Risk" value={o.risk} tone="risk" />
      </div>
      {o.sticker && (
        <div><h3 className="label mb-1.5">Chosen sticker</h3><div className="flex items-center gap-3 rounded-xl border border-line p-2"><StickerView sticker={o.sticker} play className="size-14" /><div className="min-w-0 text-[0.8125rem]"><p className="truncate font-medium">{o.sticker.name}</p><p className="truncate text-xs text-dim">{o.sticker.emotions?.join(', ')}</p></div></div></div>
      )}
      <div>
        <h3 className="label mb-1.5">Memories it used</h3>
        {o.memories?.length ? <ul className="flex flex-col gap-1.5">{o.memories.map((x) => <li key={x.id} className="flex items-start justify-between gap-3 rounded-lg bg-hover px-2.5 py-1.5 text-[0.8125rem]"><span className="min-w-0">{x.value}</span><span className="shrink-0 font-mono text-xs text-dim tabular-nums">{x.score.toFixed(2)}</span></li>)}</ul> : <p className="text-[0.8125rem] text-dim">None were needed.</p>}
      </div>
      <div>
        <h3 className="label mb-1.5">Machine room</h3>
        <dl className="grid grid-cols-2 gap-x-4 gap-y-2.5">
          <Fact label="Provider"><span className="flex items-center gap-1.5">{o.offline || !o.provider ? <Cpu className="size-3.5 shrink-0 text-faint" /> : <RadioTower className="size-3.5 shrink-0 text-faint" />}<span className="truncate">{o.offline ? 'Scripted' : o.provider || 'None needed'}</span></span></Fact>
          <Fact label="Model">{o.offline ? 'none' : o.model || '–'}</Fact>
          <Fact label="Response time">{ms(o.latency_ms)}</Fact>
          <Fact label={o.estimated ? 'Tokens, estimated' : 'Tokens'}>{o.tokens_in || o.tokens_out ? `${num(o.tokens_in)} in, ${num(o.tokens_out)} out` : 'none'}</Fact>
        </dl>
        {o.fallback && <p className="mt-2 text-xs text-warn">The first choice did not answer, a backup stepped in.</p>}
        {!!o.steps?.length && (
          <ol className="mt-3 flex flex-col">
            {o.steps.map((s, i) => <li key={i} className="relative flex gap-2.5 pb-2 text-xs last:pb-0"><span aria-hidden className="mt-1 size-2 shrink-0 rounded-full border-2 border-accent bg-surface" />{i < o.steps!.length - 1 && <span aria-hidden className="absolute top-3 bottom-0 left-[3px] w-px bg-line" />}<span className="min-w-0 grow"><b className="font-medium">{title(s.name)}</b> <span className="text-dim">{s.note}</span></span><span className="shrink-0 text-faint tabular-nums">{ms(s.ms)}</span></li>)}
          </ol>
        )}
      </div>
      <Cooldowns g={g} cool={cool} />
      <p className="text-2xs text-faint">These are the decisions and measurements of the engine. The model's private reasoning is not stored or shown.</p>
    </div>
  )
}
function Cooldowns({ g, cool }: { g: SimGroup; cool: Record<string, number> }) {
  const left = Object.keys(COOL).filter((k) => cool[k] > 0)
  return (
    <div>
      <h3 className="label mb-1.5">Cooldowns</h3>
      <ul className="flex flex-col gap-1 text-[0.8125rem]">
        <li className="flex justify-between gap-3"><span className="text-dim">Unasked messages today</span><span className="tabular-nums">{cool.spontaneous_today ?? 0} of {cool.spontaneous_max ?? 0}</span></li>
        {left.map((k) => <li key={k} className="flex justify-between gap-3"><span className="text-dim">{COOL[k]}</span><span className="tabular-nums">again in {span(cool[k], 2)}</span></li>)}
        {!left.length && <li className="text-dim">Nothing is resting. The bot is free to act.</li>}
      </ul>
      {!g.open && <p className="mt-1.5 flex items-center gap-1.5 text-xs text-warn"><Clock3 className="size-3.5" />Quiet hours. It only answers when somebody talks to it.</p>}
    </div>
  )
}

type Proposal = { field: keyof Personality; from: number; to: number; why: string }
/** The sliders of the simulated group. Every change counts from the next message on. */
export function VoiceLab({ g, edit, put, rated }: { g: SimGroup; edit: (c: object) => Promise<unknown>; put: (v: SimGroup) => void; rated: number }) {
  const base = useApi<{ settings: { personality: Personality } }>('/api/defaults').data?.settings.personality
  const [p, setP] = useState(g.settings.personality)
  const [apply, setApply] = useState(false)
  const [review, setReview] = useState(false)
  const [offers, setOffers] = useState<Proposal[]>([])
  useEffect(() => setP(g.settings.personality), [g.settings.personality])
  useEffect(() => {
    void send<Proposal[]>('GET', `/api/sim/groups/${g.id}/proposals`).then(setOffers).catch(() => {})
  }, [g.id, g.settings.personality, rated])
  const names = Object.fromEntries(KNOBS.flatMap((k) => k.knobs.map((x) => [x.key, x.name])))
  return (
    <div className="flex flex-col gap-4">
      {offers.length > 0 && <Notice icon={FlaskConical} action={<Button size="sm" look="soft" onClick={() => setReview(true)}>Review</Button>}>Your feedback suggests {plural(offers.length, 'change')}.</Notice>}
      <div className="flex items-center justify-between gap-3 text-[0.8125rem]"><span className="font-medium">Mood</span><Select size="sm" label="Mood" className="w-40" value={g.mood_fixed ?? ''} onChange={(mood) => void edit({ mood })} options={[{ value: '', label: `By plan (${moodName(g.mood)})` }, ...MOOD_NAMES.map((m) => ({ value: m, label: moodName(m) }))]} /></div>
      {KNOBS.map((k) => (
        <div key={k.title}>
          <h3 className="label mb-1">{k.title}</h3>
          {k.knobs.map((x) => <KnobRow key={x.key} tight knob={x} value={p[x.key]} base={base?.[x.key]} onChange={(v) => setP((o) => ({ ...o, [x.key]: v }))} onDone={(v) => void edit({ settings: { preset: 'Custom', personality: { [x.key]: v } } })} />)}
        </div>
      ))}
      <div className="sticky bottom-0 -mx-1 bg-surface px-1 pt-2 pb-1"><Button look="solid" className="w-full" onClick={() => setApply(true)}>Apply to Live Bot</Button></div>
      <ApplyLive open={apply} onClose={() => setApply(false)} g={g} base={base} names={names} />
      <Review open={review} onClose={() => setReview(false)} offers={offers} names={names} g={g} put={put} />
    </div>
  )
}
function ApplyLive({ open, onClose, g, base, names }: { open: boolean; onClose: () => void; g: SimGroup; base?: Personality; names: Record<string, string> }) {
  const [to, setTo] = useState<number[]>([])
  const [all, setAll] = useState(false)
  const [act, busy] = useAct()
  const p = g.settings.personality
  const diff = base ? (Object.keys(p) as (keyof Personality)[]).filter((k) => p[k] !== base[k]) : []
  const go = async () => {
    if (!(await confirm({ title: 'Change the live bot?', body: 'Real people will notice the new personality from the next message on. Members, memories and everything else from the simulator stay here.', yes: 'Apply to Live Bot' }))) return
    if (await act(async () => (await send('POST', `/api/sim/groups/${g.id}/apply`, { groups: to, defaults: all }, { sure: true }), true), 'The live bot has the new personality')) onClose()
  }
  return (
    <Dialog open={open} onClose={onClose} title="Apply to Live Bot" about="Only the personality sliders leave the laboratory." footer={<Button look="solid" busy={busy} disabled={!all && !to.length} onClick={() => void go()}>Continue</Button>}>
      <h3 className="label mb-2">Differences to the live defaults</h3>
      {diff.length ? <ul className="mb-4 grid gap-x-6 gap-y-1 text-[0.8125rem] sm:grid-cols-2">{diff.map((k) => <li key={k} className="flex justify-between gap-2"><span className="text-dim">{names[k] ?? k}</span><span className="font-mono tabular-nums"><s className="text-faint">{base![k]}</s> {p[k]}</span></li>)}</ul> : <p className="mb-4 text-[0.8125rem] text-dim">None. It is the same personality.</p>}
      <Toggle label="Use it as the default" hint="For every group that has no personality of its own." on={all} onChange={setAll} />
      <h3 className="label mt-3 mb-2">And for these groups</h3>
      <GroupChecks value={to} onChange={setTo} />
    </Dialog>
  )
}
function Review({ open, onClose, offers, names, g, put }: { open: boolean; onClose: () => void; offers: Proposal[]; names: Record<string, string>; g: SimGroup; put: (v: SimGroup) => void }) {
  const [off, setOff] = useState<string[]>([])
  const [act, busy] = useAct()
  const take = offers.filter((o) => !off.includes(o.field)).map((o) => o.field)
  return (
    <Dialog open={open} onClose={onClose} title="What your feedback suggests" about="Nothing changes until you accept it, and then only in this simulation." footer={<><Button look="ghost" busy={busy} onClick={() => void act(async () => put(await send('POST', `/api/sim/groups/${g.id}/proposals`, { fields: [] })), 'Feedback set aside').then(onClose)}>Reject all</Button><Button look="solid" busy={busy} disabled={!take.length} onClick={() => void act(async () => put(await send('POST', `/api/sim/groups/${g.id}/proposals`, { fields: take })), 'Changed in the simulation').then(onClose)}>Accept {take.length}</Button></>}>
      <ul className="flex flex-col divide-y divide-line">
        {offers.map((o) => (
          <li key={o.field} className="flex items-center gap-3 py-2.5 text-[0.8125rem]">
            <CheckBox label={`Accept ${names[o.field]}`} on={!off.includes(o.field)} onChange={(v) => setOff(v ? off.filter((x) => x !== o.field) : [...off, o.field])} />
            <div className="min-w-0 grow"><p className="font-medium">{names[o.field] ?? o.field}</p><p className="text-xs text-dim">because of {o.why}</p></div>
            <span className="font-mono tabular-nums"><s className="text-faint">{o.from}</s> <b className={o.to > o.from ? 'text-ok' : 'text-warn'}>{o.to}</b></span>
          </li>
        ))}
      </ul>
    </Dialog>
  )
}

export function MemoryLab({ g, put }: { g: SimGroup; put: (v: SimGroup) => void }) {
  const [act, busy] = useAct()
  const [value, setValue] = useState('')
  const [kind, setKind] = useState('joke')
  const [member, setMember] = useState('')
  const personal = kind === 'preference' || kind === 'claim'
  const add = () => void act(async () => (put(await send('POST', `/api/sim/groups/${g.id}/memories`, { kind, value, member: personal ? Number(member || g.members[0]?.user_id) : null })), true)).then((ok) => ok && setValue(''))
  return (
    <div className="flex flex-col gap-3">
      <p className="text-xs text-dim">What this invented group remembers. Add something, let a week pass, and see whether it comes back at the right moment.</p>
      <form className="flex flex-col gap-2" onSubmit={(e) => (e.preventDefault(), add())}>
        <div className="flex gap-2"><Select size="sm" label="Kind of memory" className="flex-1" value={kind} onChange={setKind} options={[{ value: 'joke', label: 'Inside joke' }, { value: 'fact', label: 'Group fact' }, { value: 'event', label: 'Temporary event' }, { value: 'preference', label: 'Preference of a member' }, { value: 'claim', label: 'Something they said' }]} />{personal && <Select size="sm" label="Member" className="flex-1" value={member || String(g.members[0]?.user_id ?? '')} onChange={setMember} options={g.members.map((m) => ({ value: String(m.user_id), label: m.name }))} />}</div>
        <div className="flex gap-2"><Input aria-label="What to remember" value={value} maxLength={200} onChange={(e) => setValue(e.target.value)} placeholder={personal ? 'said they quit ranked forever' : 'the purple toaster incident'} /><Button type="submit" icon={Plus} aria-label="Remember this" busy={busy} disabled={!value.trim()} /></div>
      </form>
      {g.memories.length ? (
        <ul className="flex flex-col gap-1.5">
          {g.memories.map((m) => (
            <li key={m.id} className="flex items-start gap-2 rounded-lg border border-line px-2.5 py-2 text-[0.8125rem]">
              <Brain className="mt-0.5 size-3.5 shrink-0 text-accent2" />
              <div className="min-w-0 grow"><p>{m.value}</p><p className="text-2xs text-faint">{title(m.kind)}{m.member_id ? `, ${g.members.find((x) => x.user_id === m.member_id)?.name ?? 'somebody'}` : ''}{m.consent === 'pending' && ', waiting for more proof'}{m.expires_at && `, ${m.expires_at > g.meta.now ? `gone in ${span(m.expires_at - g.meta.now)}` : 'expired'}`}</p></div>
              <Button look="ghost" size="sm" icon={Trash2} aria-label={`Forget "${m.value}"`} onClick={() => void act(async () => put(await send('DELETE', `/api/sim/groups/${g.id}/memories/${m.id}`)))} />
            </li>
          ))}
        </ul>
      ) : <p className="py-4 text-center text-[0.8125rem] text-dim">Nothing yet.</p>}
    </div>
  )
}

export function RightPanel(p: { g: SimGroup; m: SimMessage | null; edit: (c: object) => Promise<unknown>; put: (v: SimGroup) => void; rated: number }) {
  const [tab, setTab] = useState<'look' | 'voice' | 'memory'>('look')
  return (
    <section aria-label="Inspector" className="panel flex min-h-0 flex-col xl:h-full">
      <div className="border-b border-line p-2.5"><Segmented className="w-full" size="sm" label="Panel" value={tab} onChange={setTab} options={[{ value: 'look', label: 'Decision', icon: Eye }, { value: 'voice', label: 'Personality', icon: Sparkles }, { value: 'memory', label: 'Memory', icon: Brain }]} /></div>
      <div className="min-h-0 flex-1 overflow-y-auto p-4">{tab === 'look' ? <Inspector g={p.g} m={p.m} /> : tab === 'voice' ? <VoiceLab g={p.g} edit={p.edit} put={p.put} rated={p.rated} /> : <MemoryLab g={p.g} put={p.put} />}</div>
    </section>
  )
}
