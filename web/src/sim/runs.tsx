import { Check, CircleStop, Eye, EyeOff, Play, Swords, Trash2, X } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { C, Ranks } from '../charts.tsx'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, ms, nf, num, percent, plural, span, title } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import type { BattleResult, RunResult } from '../lib/types.ts'
import { type AiData, isFree, modelsOf } from '../models.tsx'
import { ACTIONS } from '../parts.tsx'
import { Badge, Button, Dialog, Field, Load, Meter, Notice, NumberInput, Select, Toggle, confirm } from '../ui.tsx'

export type SimIndex = { groups: { id: number; title: string; messages: number }[]; saved: { id: number; name: string; at: number; messages: number }[]; scenarios: { key: string; name: string; about: string }[]; lengths: number[]; labels: { key: string; label: string }[] }
type RunRow = { id: number; at: number; kind: 'run' | 'battle'; name: string; models: string[] | null; messages: number | null; passed: number | null; checks: number | null }
/** "0" is the scripted model, "live" the setup of the real bot. */
export const parseModel = (v: string) => { const [p, ...m] = v.split('|'); return { offline: v === 'offline', provider: p === 'live' || p === 'offline' ? null : Number(p), model: m.join('|') } }
export function useModelOptions() {
  const d = useApi<AiData>('/api/providers').data
  const models = (d?.providers ?? []).filter((p) => p.enabled && !p.hearing_only).flatMap((p) => modelsOf(p).map((m) => ({ value: `${p.id}|${m}`, label: m, hint: `${p.label}${isFree(p, m) ? ', free' : ', paid'}`, disabled: !!d?.ai.free_only && !isFree(p, m) })))
  return { models, ready: models.length > 0 }
}

export function Progress() {
  const job = useLive((l) => l.sim)
  const [act] = useAct()
  if (!job || job.state !== 'running') return null
  return (
    <div role="status" className="rounded-xl border border-[color-mix(in_srgb,var(--accent)_45%,transparent)] p-3">
      <div className="mb-1.5 flex items-baseline justify-between gap-2 text-[0.8125rem]"><b className="truncate font-medium">{job.name}</b><span className="shrink-0 text-xs text-dim tabular-nums">{num(job.done)} of {num(job.total)}</span></div>
      <Meter value={job.done} max={job.total} label="Progress" warn={2} bad={2} />
      {job.note && <p className="mt-1.5 truncate text-xs text-dim">{job.note}</p>}
      <Button size="sm" look="bad" icon={CircleStop} className="mt-2" onClick={() => void act(() => send('POST', '/api/sim/stop'), 'Stopping after this message')}>Stop</Button>
    </div>
  )
}

export function RunBox({ index, group, open }: { index: SimIndex; group: number | null; open: (group: number) => void }) {
  const { models } = useModelOptions()
  const [scenario, setScenario] = useState('gaming')
  const [length, setLength] = useState('50')
  const [model, setModel] = useState('offline')
  const [budget, setBudget] = useState(40)
  const [mine, setMine] = useState(true)
  const [act, busy] = useAct()
  const running = useLive((l) => l.sim?.state === 'running')
  const sc = index.scenarios.find((s) => s.key === scenario)
  const run = () => void act(() => send<{ group: number }>('POST', '/api/sim/run', { scenario, length: Number(length), ...parseModel(model), dice: true, budget, like: mine ? group : null })).then((r) => r && open(r.group))
  return (
    <div className="flex flex-col gap-3">
      <Select label="Scenario" value={scenario} onChange={setScenario} options={index.scenarios.map((s) => ({ value: s.key, label: s.name, hint: s.about }))} />
      {sc && <p className="-mt-1.5 text-xs text-dim">{sc.about}</p>}
      <div className="grid grid-cols-2 gap-2">
        <Select label="Length" value={length} onChange={setLength} options={index.lengths.map((n) => ({ value: String(n), label: `${nf.format(n)} messages` }))} />
        <Select label="Model for the run" value={model} onChange={setModel} options={[{ value: 'offline', label: 'Scripted', hint: 'Free, instant, works without internet' }, { value: 'live', label: 'As the live bot', hint: 'Your model setup, uses your quota' }, ...models]} />
      </div>
      {model !== 'offline' && <Field label="Most AI calls" hint="After that the scripted model finishes the run."><NumberInput label="Most AI calls" value={budget} min={1} max={2000} onDone={setBudget} /></Field>}
      {group && <Toggle label="With the settings of this group" on={mine} onChange={setMine} />}
      <Button look="solid" icon={Play} busy={busy} disabled={running} onClick={run}>Run Simulation</Button>
    </div>
  )
}

export function Results({ pick }: { pick: (r: { id: number; kind: 'run' | 'battle' }) => void }) {
  const rows = useApi<RunRow[]>('/api/sim/runs')
  const [act] = useAct()
  const drop = async (r: RunRow) => {
    if (await confirm({ title: 'Delete this result?', body: 'The simulated group itself stays.', yes: 'Delete', bad: true })) await act(async () => (await send('DELETE', `/api/sim/runs/${r.id}`, undefined, { sure: true }), rows.refetch()))
  }
  if (!rows.data?.length) return <p className="text-[0.8125rem] text-dim">No results yet.</p>
  return (
    <ul className="flex max-h-56 flex-col gap-1 overflow-y-auto">
      {rows.data.map((r) => (
        <li key={r.id} className="group flex items-center gap-1 rounded-lg hover:bg-hover">
          <button type="button" onClick={() => pick(r)} className="flex min-w-0 grow items-center gap-2 px-2 py-1.5 text-left text-[0.8125rem]">
            {r.kind === 'battle' ? <Swords className="size-3.5 shrink-0 text-accent2" /> : <span className={cx('size-2 shrink-0 rounded-full', r.passed === r.checks ? 'bg-ok' : 'bg-warn')} />}
            <span className="min-w-0 grow truncate">{r.name}{r.kind === 'battle' && r.models && <span className="text-dim"> {r.models.length} models</span>}</span>
            <span className="shrink-0 text-2xs text-faint">{r.checks != null ? `${r.passed}/${r.checks} ` : ''}{ago(r.at)}</span>
          </button>
          <Button look="ghost" size="sm" icon={Trash2} aria-label={`Delete the result ${r.name}`} className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100" onClick={() => void drop(r)} />
        </li>
      ))}
    </ul>
  )
}

export function RunReport({ id, onClose, open }: { id: number; onClose: () => void; open: (g: number) => void }) {
  const r = useApi<RunResult>(`/api/sim/runs/${id}`)
  return (
    <Dialog open onClose={onClose} size="xl" title={r.data ? r.data.name : 'Result'} about={r.data && `${plural(r.data.messages, 'message')} in ${span(r.data.seconds)}, ${r.data.offline ? 'scripted model' : r.data.model || 'your model setup'}`} footer={r.data && <Button look="solid" onClick={() => (open(r.data!.group), onClose())}>Read the conversation</Button>}>
      <Load of={r}>
        {(d) => (
          <div className="flex flex-col gap-6">
            <dl className="grid grid-cols-2 gap-4 sm:grid-cols-4">
              {([['Spoke', `${num(d.replies)}×`, `${percent(d.replies / Math.max(1, d.messages))} of all messages`], ['Stayed silent', `${num(d.silent)}×`, ''], ['AI calls', num(d.ai_calls), d.scripted ? `${num(d.scripted)} scripted answers` : ''], [d.estimated ? 'Tokens, estimated' : 'Tokens', num(d.tokens), d.latency_ms ? `${ms(d.latency_ms)} on average` : '']] as const).map(([k, v, n]) => <div key={k}><dt className="text-xs text-dim">{k}</dt><dd className="text-xl font-semibold tracking-tight">{v}</dd><dd className="text-xs text-faint">{n}</dd></div>)}
            </dl>
            {d.errors > 0 && <Notice tone="warn">{plural(d.errors, 'AI call')} failed on the way. The bot kept going.</Notice>}
            <div className="grid gap-6 md:grid-cols-2">
              <div><h3 className="label mb-2">Checks</h3><ul className="flex flex-col gap-1.5">{d.checks.map((c, i) => <li key={i} className="flex items-start gap-2 text-[0.8125rem]">{c.ok ? <Check className="mt-0.5 size-4 shrink-0 text-ok" aria-label="passed" /> : <X className="mt-0.5 size-4 shrink-0 text-bad" aria-label="failed" />}<span><b className="font-medium">{c.label}</b> <span className="text-dim">{c.detail}</span></span></li>)}</ul></div>
              <div><h3 className="label mb-2">What it did</h3><Ranks color={C.bot} rows={Object.entries(d.actions).sort((a, b) => b[1] - a[1]).map(([k, n]) => ({ key: k, label: ACTIONS[k]?.done ?? title(k), value: n }))} /></div>
            </div>
            {d.examples.length > 0 && <div><h3 className="label mb-2">Examples</h3><ul className="grid gap-2 md:grid-cols-2">{d.examples.map((e, i) => <li key={i} className="rounded-xl border border-line p-3 text-[0.8125rem]"><p className="text-dim">{e.said}</p><p className="mt-1 font-medium">{e.reply || (ACTIONS[e.action]?.done ?? title(e.action))}</p></li>)}</ul></div>}
          </div>
        )}
      </Load>
    </Dialog>
  )
}

export function BattleSetup({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { models } = useModelOptions()
  const [who, setWho] = useState<string[]>(['offline', ''])
  const [act, busy] = useAct()
  const running = useLive((l) => l.sim?.state === 'running')
  useEffect(() => {
    if (open && !who[1] && models[0]) setWho([who[0], models.find((m) => !m.disabled)?.value ?? ''])
  }, [open, models.length]) // eslint-disable-line
  const chosen = who.filter(Boolean)
  const ok = chosen.length >= 2 && new Set(chosen).size === chosen.length
  const start = () => void act(async () => (await send('POST', '/api/sim/battle', { models: chosen.map((v) => { const { provider, model } = parseModel(v); return { provider, model } }) }), true), 'The battle has begun').then((ok) => ok && onClose())
  return (
    <Dialog open={open} onClose={onClose} title="Model battle" about="The same invented conversations for every model, then you judge without knowing who wrote what." footer={<Button look="solid" icon={Swords} busy={busy} disabled={!ok || running} onClick={start}>Start the battle</Button>}>
      <div className="flex flex-col gap-2">
        {who.map((v, i) => (
          <div key={i} className="flex items-center gap-2">
            <span className="w-5 text-center text-xs text-faint">{i + 1}</span>
            <Select label={`Model ${i + 1}`} className="flex-1" value={v} onChange={(x) => setWho(who.map((y, j) => (j === i ? x : y)))} options={[{ value: 'offline', label: 'Scripted model', hint: 'The built-in one, as a baseline' }, ...models]} placeholder="Choose a model" />
            <Button look="ghost" icon={X} aria-label="Remove this model" disabled={who.length <= 2} onClick={() => setWho(who.filter((_, j) => j !== i))} />
          </div>
        ))}
        {who.length < 4 && <Button size="sm" className="self-start" onClick={() => setWho([...who, ''])}>Add a model</Button>}
      </div>
      {!models.length && <div className="mt-4"><Notice tone="warn">Connect an AI provider first. One scripted model cannot fight alone.</Notice></div>}
      <p className="mt-4 text-xs text-dim">Every model gets the same test cases for facts, context, humor and knowing when to be quiet. Each model needs about one AI call per case.</p>
    </Dialog>
  )
}

const METRICS = [['humor', 'Funnier'], ['naturalness', 'More natural'], ['context', 'Understood more']] as const
/** The same shuffle for the same battle and case, so a reload does not give anything away. */
export const shuffled = (n: number, seed: number) => {
  let x = (seed * 2654435761) >>> 0 || 1
  const rand = () => ((x = (Math.imul(x, 48271) >>> 0) % 2147483647 || 1), x / 2147483647)
  const a = Array.from({ length: n }, (_, i) => i)
  for (let i = n - 1; i > 0; i--) { const j = Math.floor(rand() * (i + 1)); [a[i], a[j]] = [a[j], a[i]] }
  return a
}
export function BattleReport({ id, onClose }: { id: number; onClose: () => void }) {
  const r = useApi<BattleResult>(`/api/sim/runs/${id}`)
  const [shown, setShown] = useState(false)
  const [act] = useAct()
  const d = r.data
  const wins = useMemo(() => d?.models.map((_, i) => METRICS.map(([k]) => d.votes.filter((v) => v.metric === k && v.winner === i).length)) ?? [], [d])
  const vote = (c: number, metric: string, winner: number | null) => void act(async () => (await send('POST', `/api/sim/runs/${id}/vote`, { case: c, metric, winner }), r.refetch()))
  const letter = (i: number) => 'ABCD'[i]
  const cell = (v: number | null, f: (n: number) => string) => (v == null ? '–' : f(v))
  return (
    <Dialog open onClose={onClose} size="xl" title="Model battle" about="Judge first, then look at the names." footer={<Button icon={shown ? EyeOff : Eye} onClick={() => setShown(!shown)}>{shown ? 'Hide the names' : 'Reveal the names'}</Button>}>
      <Load of={r}>
        {(d) => (
          <div className="flex flex-col gap-6">
            {shown ? (
              <div className="overflow-x-auto">
                <table className="w-full min-w-[44rem] text-[0.8125rem] tabular-nums">
                  <thead><tr className="border-b border-line text-left text-xs text-faint">{['Model', 'Funnier', 'Natural', 'Context', 'Speed', 'Tokens', 'Facts right', 'Context right', 'Quiet when it should', 'Repeats itself', 'Failed'].map((h, i) => <th key={h} className={cx('px-2 py-2 font-medium', i > 0 && 'text-right')}>{h}</th>)}</tr></thead>
                  <tbody>{d.models.map((m, i) => { const s = d.scores[i]; return <tr key={i} className="border-b border-line last:border-0"><td className="px-2 py-2 font-medium">{m}</td>{wins[i].map((w, j) => <td key={j} className="px-2 py-2 text-right">{w}</td>)}<td className="px-2 py-2 text-right">{cell(s.latency_ms, ms)}</td><td className="px-2 py-2 text-right">{cell(s.tokens, num)}</td><td className="px-2 py-2 text-right">{cell(s.facts, percent)}</td><td className="px-2 py-2 text-right">{cell(s.context, percent)}</td><td className="px-2 py-2 text-right">{cell(s.silence, percent)}</td><td className="px-2 py-2 text-right">{cell(s.repetition, percent)}</td><td className="px-2 py-2 text-right">{s.failed}</td></tr> })}</tbody>
                </table>
                <p className="mt-2 text-xs text-dim">The first three columns are your votes. The others are measured with test cases, where a right answer has to contain the right fact.</p>
              </div>
            ) : <Notice icon={EyeOff}>The answers are mixed differently for every case. You voted {plural(d.votes.length, 'time')} so far.</Notice>}
            <ol className="flex flex-col gap-4">
              {d.cases.map((c, n) => {
                const order = shuffled(d.models.length, id * 97 + n + 1)
                return (
                  <li key={n} className="rounded-2xl border border-line p-4">
                    <div className="mb-3 flex items-start justify-between gap-3"><div className="flex min-w-0 flex-col gap-0.5 text-[0.8125rem] text-dim">{c.lines.map((l, i) => <p key={i}>{l}</p>)}</div><Badge>{title(c.kind)}</Badge></div>
                    <div className="grid gap-2 sm:grid-cols-2">
                      {order.map((i, k) => { const a = c.answers[i]; return (
                        <div key={i} className="rounded-xl bg-hover p-3 text-[0.8125rem]">
                          <p className="mb-1 flex justify-between gap-2 text-xs text-faint"><b className="text-accent2">{shown ? d.models[i] : `Answer ${letter(k)}`}</b>{shown && <span>{ms(a.ms)}{a.ok != null && (a.ok ? ', passed' : ', missed')}</span>}</p>
                          <p className="whitespace-pre-line">{a.failed ? <span className="text-bad">{a.failed}</span> : a.text || <i className="text-dim">{ACTIONS[a.action]?.done ?? title(a.action)}</i>}</p>
                        </div>
                      ) })}
                    </div>
                    <div className="mt-3 flex flex-wrap gap-x-5 gap-y-2">
                      {METRICS.map(([k, label]) => { const v = d.votes.find((x) => x.case === n && x.metric === k); return (
                        <div key={k} role="group" aria-label={label} className="flex items-center gap-1 text-xs"><span className="mr-1 text-dim">{label}</span>{order.map((i, j) => <button key={i} type="button" aria-pressed={v?.winner === i} onClick={() => vote(n, k, i)} className={cx('size-6 rounded-md border font-medium', v?.winner === i ? 'border-transparent bg-solid text-on' : 'border-line text-dim hover:text-text')}>{letter(j)}</button>)}<button type="button" aria-pressed={!!v && v.winner === null} onClick={() => vote(n, k, null)} className={cx('h-6 rounded-md border px-1.5 font-medium', v && v.winner === null ? 'border-transparent bg-solid text-on' : 'border-line text-dim hover:text-text')}>Tie</button></div>
                      ) })}
                    </div>
                  </li>
                )
              })}
            </ol>
          </div>
        )}
      </Load>
    </Dialog>
  )
}
