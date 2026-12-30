import { Activity, Brain, CircleAlert, Clapperboard, Clock, Cpu, MessageSquare, Radio, VolumeX } from 'lucide-react'
import { type ReactNode, useMemo, useState } from 'react'
import { Link } from 'react-router'
import { C, Ranks, TimeChart } from '../charts.tsx'
import { query, useApi } from '../lib/api.ts'
import { bytes, clock, day, ms, nf, now, num, percent, title, when } from '../lib/format.ts'
import type { ContentPage, StickerData } from '../lib/types.ts'
import { ACTIONS, GroupSelect, StickerView, kindOf } from '../parts.tsx'
import { Badge, Empty, Input, Load, Notice, Page, Panel, Segmented, Skeleton, Tip } from '../ui.tsx'

type Pair = { key: string; n: number }
type Data = {
  from: number; to: number; hourly: boolean; demo: boolean
  totals: { messages: number; sent: number; ai: number; failed: number; tokens_in: number; tokens_out: number; estimated: boolean; p50: number | null; p95: number | null; up: number; down: number }
  kinds: Pair[]; origins: Pair[]; actions: Pair[]; schedule: Pair[]; topics: Pair[]
  categories: (Pair & { score: number })[]
  models: { provider: string; model: string; requests: number; failed: number; tokens_in: number; tokens_out: number; estimated: boolean; p50: number | null; p95: number | null }[]
  stickers: { id: number; name: string; n: number }[]
  groups: { id: number; title: string; messages: number; sent: number }[]
  machine: { at: number; cpu: number; ram: number }[]
  series: { at: number; messages: number; sent: number; ai: number; tokens: number; failed: number; up: number; down: number; silent: number; spoken: number }[]
}
const ORIGIN: Record<string, string> = { direct: 'Somebody talked to it', spontaneous: 'Joined in unasked', schedule: 'Planned posts', manual: 'Sent by you', rule: 'Automation rules', event: 'Rare events', intro: 'Welcome messages' }
const startOf = (n: number) => { const d = new Date(); return Math.floor(new Date(d.getFullYear(), d.getMonth(), d.getDate() - n).getTime() / 1000) }

function Tile({ icon: I, label, value, note, how }: { icon: typeof Cpu; label: string; value: ReactNode; note?: ReactNode; how: 'measured' | 'estimated' }) {
  return (
    <div className="panel p-4">
      <div className="flex items-center justify-between gap-2 text-xs text-dim"><span className="flex items-center gap-1.5"><I className="size-3.5" />{label}</span>{how === 'estimated' && <Tip text="The provider did not report every number, so part of this is calculated from the length of the text."><span><Badge tone="warn">estimated</Badge></span></Tip>}</div>
      <p className="mt-1.5 text-2xl font-semibold tracking-tight">{value}</p>
      {note && <p className="mt-0.5 text-xs text-faint">{note}</p>}
    </div>
  )
}

export default function AnalyticsPage() {
  const [span, setSpan] = useState<'1' | '7' | '30' | 'own'>('7')
  const [own, setOwn] = useState<[string, string]>(() => { const f = (t: number) => { const d = new Date(t * 1000); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }; return [f(startOf(13)), f(now())] })
  const [group, setGroup] = useState<number | null>(null)
  const [from, to] = useMemo(() => {
    if (span !== 'own') return [startOf(Number(span) - 1), null]
    const [a, b] = own.map((x) => Math.floor(new Date(`${x}T00:00`).getTime() / 1000))
    return [a, b + 86399]
  }, [span, own])
  const bad = span === 'own' && (!Number.isFinite(from) || !(to! > from) || to! - from > 100 * 86400)
  const x = useApi<Data>(bad ? null : `/api/analytics${query({ from, to, group })}`, 60_000)
  return (
    <Page wide title="Analytics" about="What really happened, counted by the program itself." actions={
      <>
        <GroupSelect value={group} onChange={setGroup} all="All groups" className="w-48" />
        <Segmented label="Period" value={span} onChange={setSpan} options={[{ value: '1', label: 'Today' }, { value: '7', label: '7 days' }, { value: '30', label: '30 days' }, { value: 'own', label: 'Custom' }]} />
        {span === 'own' && <span className="flex items-center gap-2 text-[0.8125rem]"><Input type="date" aria-label="From" className="w-38" value={own[0]} max={own[1]} onChange={(e) => setOwn([e.target.value, own[1]])} /> to <Input type="date" aria-label="Until" className="w-38" value={own[1]} min={own[0]} onChange={(e) => setOwn([own[0], e.target.value])} /></span>}
      </>
    }>
      {bad ? <Panel><Empty icon={Clock} title="Choose up to 100 days">The first day must come before the last one.</Empty></Panel> : (
        <Load of={x} skeleton={<div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">{Array.from({ length: 8 }, (_, i) => <Skeleton key={i} className="h-28" />)}</div>}>{(d) => <Report d={d} />}</Load>
      )}
    </Page>
  )
}

function Report({ d }: { d: Data }) {
  const stickers = useApi<StickerData>('/api/stickers').data?.stickers ?? []
  const cats = useApi<ContentPage>('/api/content?limit=1').data?.categories ?? []
  const t = d.totals
  const of = (list: Pair[], ...keys: string[]) => list.filter((p) => keys.includes(p.key)).reduce((a, p) => a + p.n, 0)
  const silent = of(d.actions, 'REMAIN_SILENT', 'IGNORE')
  const decided = d.actions.reduce((a, p) => a + p.n, 0)
  const tick = d.hourly ? clock : day
  const head = d.hourly ? when : day
  const media = ['video', 'picture', 'meme', 'gif', 'joke', 'sticker'].map((k) => ({ key: k, label: kindOf(k).many, value: of(d.kinds, k) })).filter((r) => r.value)
  const calls = d.models.reduce((a, m) => a + m.requests, 0)
  if (!t.messages && !t.sent && !t.ai && !d.machine.length) return <Panel><Empty icon={Activity} title="Nothing to count yet">Numbers appear here as soon as the bot is in a group. Nothing is made up in the meantime.</Empty></Panel>
  return (
    <>
      {d.demo && <Notice icon={Radio} tone="warn">These numbers belong to the invented demo groups. They live in their own database and never mix with real ones.</Notice>}
      <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <Tile how="measured" icon={MessageSquare} label="Messages delivered" value={num(t.sent)} note={`${num(t.messages)} messages in the groups`} />
        <Tile how="measured" icon={Brain} label="Decisions" value={num(decided)} note={`${num(t.ai)} calls to AI models`} />
        <Tile how="measured" icon={VolumeX} label="Ignored messages" value={num(silent)} note={decided ? `${percent(silent / decided)} of all decisions` : undefined} />
        <Tile how="measured" icon={Clapperboard} label="Media delivered" value={num(media.reduce((a, r) => a + r.value, 0))} note={`${num(of(d.kinds, 'video'))} videos, ${num(of(d.kinds, 'sticker'))} stickers, ${num(of(d.kinds, 'joke'))} jokes`} />
        <Tile how="measured" icon={Clock} label="Typical answer time" value={ms(t.p50)} note={t.p95 ? `95% are faster than ${ms(t.p95)}` : 'no AI calls yet'} />
        <Tile how={t.estimated ? 'estimated' : 'measured'} icon={Activity} label="Tokens" value={num(t.tokens_in + t.tokens_out)} note={`${num(t.tokens_in)} read, ${num(t.tokens_out)} written`} />
        <Tile how="measured" icon={CircleAlert} label="Failed AI calls" value={num(t.failed)} note={calls ? `${percent(t.failed / calls)} of all calls` : undefined} />
        <Tile how="measured" icon={Radio} label="Reactions from people" value={<>{num(t.up)} <span className="text-base font-normal text-dim">good</span></>} note={`${num(t.down)} bad`} />
      </div>
      <div className="grid gap-5 xl:grid-cols-2">
        <Panel title="Group and bot" hint="Messages written by people and by the bot"><TimeChart data={d.series} series={[{ key: 'messages', name: 'Group', color: C.chat }, { key: 'sent', name: 'Bot', color: C.bot }]} tick={tick} head={head} height={230} /></Panel>
        <Panel title="Spoke or stayed silent" hint="Every message the bot thought about"><TimeChart kind="bar" stacked data={d.series} series={[{ key: 'silent', name: 'Silent', color: C.extra }, { key: 'spoken', name: 'Did something', color: C.bot }]} tick={tick} head={head} height={230} /></Panel>
        <Panel title="AI calls"><TimeChart kind="bar" data={d.series} series={[{ key: 'ai', name: 'Calls', color: C.ai }, { key: 'failed', name: 'Failed', color: C.bad }]} tick={tick} head={head} height={210} empty="No AI model was asked in this period." /></Panel>
        <Panel title="Tokens" hint={t.estimated ? 'Partly estimated, because not every provider reports them' : 'As reported by the providers'}><TimeChart data={d.series} series={[{ key: 'tokens', name: t.estimated ? 'Tokens, estimated' : 'Tokens', color: C.ai }]} tick={tick} head={head} height={210} empty="No tokens were used." /></Panel>
      </div>
      <div className="grid gap-5 md:grid-cols-2 xl:grid-cols-3">
        <Panel title="What was sent"><Ranks rows={media} color={C.bot} empty="No media in this period." /></Panel>
        <Panel title="What it decided"><Ranks rows={d.actions.map((a) => ({ key: a.key, label: ACTIONS[a.key]?.done ?? title(a.key), value: a.n }))} color={C.ai} /></Panel>
        <Panel title="Why it spoke"><Ranks rows={d.origins.map((a) => ({ key: a.key, label: ORIGIN[a.key] ?? title(a.key), value: a.n }))} color={C.extra} /></Panel>
        <Panel title="Categories" hint="How often, and how people took it"><Ranks rows={d.categories.map((c) => ({ key: c.key, label: cats.find((x) => x.key === c.key)?.label ?? title(c.key), value: c.n, note: c.score > 0.5 ? 'people like it' : c.score < -0.5 ? 'not a hit' : 'mixed' }))} color={C.bot} /></Panel>
        <Panel title="Topics in the groups"><Ranks rows={d.topics.map((c) => ({ key: c.key, label: title(c.key), value: c.n }))} color={C.chat} empty="No clear topics." /></Panel>
        <Panel title="Popular stickers">
          {d.stickers.length ? (
            <ul className="grid grid-cols-4 gap-2">{d.stickers.map((s) => { const st = stickers.find((x) => x.id === s.id); return <li key={s.id} className="text-center text-xs text-dim" title={s.name}><Link to={`/stickers?id=${s.id}`}>{st ? <StickerView sticker={st} className="mx-auto size-16" /> : <span className="mx-auto grid size-16 place-items-center">🐸</span>}{num(s.n)}×</Link></li> })}</ul>
          ) : <p className="py-6 text-center text-[0.8125rem] text-dim">No stickers in this period.</p>}
        </Panel>
      </div>
      <Panel title="AI providers and models" flush>
        {d.models.length ? (
          <div className="overflow-x-auto">
            <table className="w-full min-w-[46rem] text-[0.8125rem] tabular-nums">
              <thead><tr className="border-y border-line text-left text-xs text-faint">{['Model', 'Calls', 'Failed', 'Typical time', 'Slow end (95%)', 'Tokens read', 'Tokens written'].map((h, i) => <th key={h} className={`px-4 py-2 font-medium ${i ? 'text-right' : ''}`}>{h}</th>)}</tr></thead>
              <tbody>
                {d.models.map((m) => (
                  <tr key={m.provider + m.model} className="border-b border-line last:border-0">
                    <td className="px-4 py-2"><span className="font-medium">{m.model}</span> <span className="text-dim">{m.provider}</span></td>
                    <td className="px-4 py-2 text-right">{nf.format(m.requests)}</td><td className="px-4 py-2 text-right">{m.failed ? <span className="text-bad">{m.failed}</span> : 0}</td>
                    <td className="px-4 py-2 text-right">{ms(m.p50)}</td><td className="px-4 py-2 text-right">{ms(m.p95)}</td>
                    <td className="px-4 py-2 text-right">{m.estimated && '≈ '}{num(m.tokens_in)}</td><td className="px-4 py-2 text-right">{m.estimated && '≈ '}{num(m.tokens_out)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : <p className="px-4 pb-5 text-[0.8125rem] text-dim">No AI model was asked in this period.</p>}
      </Panel>
      <div className="grid gap-5 xl:grid-cols-2">
        <Panel title="Groups" hint="Their messages, and what the bot added"><Ranks rows={d.groups.filter((g) => g.messages || g.sent).map((g) => ({ key: String(g.id), label: g.title, value: g.messages, note: `bot ${num(g.sent)}` }))} color={C.chat} empty="No group was active." /></Panel>
        <Panel title="Planned posts">
          <Ranks rows={d.schedule.map((p) => ({ key: p.key, label: ({ sent: 'Sent', skipped: 'Skipped', pending: 'Still planned', missed: 'Missed while off', failed: 'Failed' } as Record<string, string>)[p.key] ?? title(p.key), value: p.n }))} color={C.extra} empty="Nothing was planned." />
        </Panel>
        <Panel title="Processor" icon={Cpu} hint="Of the whole computer's capacity, used by TrustMeBro"><TimeChart data={d.machine} series={[{ key: 'cpu', name: 'Processor', color: C.six }]} format={(v) => `${v < 10 ? v.toFixed(1) : Math.round(v)}%`} tick={tick} head={when} height={170} empty="Measured once a minute while the program runs." /></Panel>
        <Panel title="Memory" icon={Cpu}><TimeChart data={d.machine} series={[{ key: 'ram', name: 'Memory', color: C.ai }]} format={(v) => bytes(v)} tick={tick} head={when} height={170} empty="Measured once a minute while the program runs." /></Panel>
      </div>
      <p className="text-xs text-faint">Everything here is counted by the program, except the values marked as estimated.</p>
    </>
  )
}
