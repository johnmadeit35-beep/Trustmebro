import { Check, ExternalLink, Gauge, KeyRound, MoreHorizontal, Pencil, Plug, Plus, Radar, RotateCcw, ShieldCheck, Timer, Trash2, X } from 'lucide-react'
import { useEffect, useState } from 'react'
import { C, Ranks } from '../charts.tsx'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, ms, nf, num, plural, span } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import type { Provider, ProviderPreset } from '../lib/types.ts'
import { type AiData, AiEditor, isFree, modelsOf } from '../models.tsx'
import { SortList } from '../sort.tsx'
import { Area, Badge, Button, Dialog, Empty, Field, Input, Load, Menu, Meter, Notice, NumberInput, Page, Panel, Skeleton, Switch, Toggle, type Tone, confirm } from '../ui.tsx'

type Data = AiData & { presets: ProviderPreset[] }
type Probe = { ok: boolean; text?: string; model: string; ms?: number; tokens?: number; estimated?: boolean; error?: string }
type Bench = { provider: string; provider_id: number; model: string; ms: number | null; tokens_per_s: number | null; runs: { task: string; text?: string; ms?: number; tokens_in?: number; tokens_out?: number; estimated?: boolean; ok?: boolean; error?: string }[] }
const HEALTH: Record<string, { text: string; tone: Tone }> = { ok: { text: 'Working', tone: 'ok' }, cooling: { text: 'Resting', tone: 'warn' }, degraded: { text: 'Failing', tone: 'bad' }, budget: { text: 'Daily budget used up', tone: 'warn' }, disabled: { text: 'Off', tone: 'plain' }, untested: { text: 'Not tried yet', tone: 'plain' } }

export default function ProvidersPage() {
  const d = useApi<Data>('/api/providers', 15_000)
  const [adding, setAdding] = useState(false)
  return (
    <Page title="AI Providers" about="Where the bot gets its words from. It tries them from top to bottom and moves on when one is busy." actions={<Button look="solid" icon={Plus} onClick={() => setAdding(true)}>Add provider</Button>}>
      <Load of={d} skeleton={<Skeleton className="h-96" />}>
        {(d) => (
          <>
            {d.providers.length ? <List d={d} /> : <Panel><Empty icon={Plug} title="No AI connected yet" action={<Button look="solid" icon={Plus} onClick={() => setAdding(true)}>Add provider</Button>}>The bot still works with its built-in lines, but it only gets really funny with a model. Several providers have a free plan.</Empty></Panel>}
            <Panel title="Models and limits" hint="Applies to every group."><AiEditor data={d} /></Panel>
            {d.providers.length > 0 && <Benchmark d={d} />}
            <Add open={adding} onClose={() => setAdding(false)} presets={d.presets} />
          </>
        )}
      </Load>
    </Page>
  )
}

function List({ d }: { d: Data }) {
  const [act] = useAct()
  return (
    <SortList className="flex flex-col gap-3" items={d.providers} name={(p) => p.label} onOrder={(ids) => void act(() => send('POST', '/api/providers/order', { ids }), 'New fallback order saved')}>
      {(p, handle) => <Row p={p} place={d.providers.findIndex((x) => x.id === p.id) + 1} handle={handle} free={d.ai.free_only} preset={d.presets.find((x) => x.kind === p.kind)} />}
    </SortList>
  )
}
function Row({ p, place, handle, free, preset }: { p: Provider; place: number; handle: React.ReactNode; free: boolean; preset?: ProviderPreset }) {
  const [act, busy] = useAct()
  const [edit, setEdit] = useState(false)
  const [probe, setProbe] = useState<Probe | null>(null)
  const h = HEALTH[p.health?.status] ?? HEALTH.untested
  const url = `/api/providers/${p.id}`
  const test = () => void act(async () => setProbe(await send<Probe>('POST', `${url}/test`, {})))
  const remove = async () => {
    if (await confirm({ title: `Remove ${p.label}?`, body: 'Its key is deleted from this computer. Model choices that used it go back to automatic.', yes: 'Remove', bad: true })) await act(() => send('DELETE', url, undefined, { sure: true }), `${p.label} is gone`)
  }
  const left = p.health?.remaining
  return (
    <div className={cx('panel p-4', !p.enabled && 'opacity-70')}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        {handle}
        <span className="grid size-6 shrink-0 place-items-center rounded-full bg-hover text-xs font-semibold text-dim tabular-nums">{place}</span>
        <div className="min-w-40 grow">
          <div className="flex flex-wrap items-center gap-2"><h2 className="font-semibold tracking-tight">{p.label}</h2><Badge tone={h.tone}>{h.text}{p.health?.status === 'cooling' && p.health.cooling_s > 0 && `, back in ${span(p.health.cooling_s)}`}</Badge></div>
          <p className="truncate text-xs text-dim">{new URL(p.base_url).host}{p.key_hint && <>, key <span className="font-mono">{p.key_hint}</span></>}</p>
        </div>
        <dl className="grid shrink-0 grid-cols-3 gap-5 text-[0.8125rem]">
          <div><dt className="text-2xs text-faint">Response time</dt><dd className="font-medium tabular-nums">{ms(p.health?.latency_ms)}</dd></div>
          <Used label="Requests today" n={p.health?.requests_today ?? 0} max={p.rpd} />
          <Used label="Tokens today" n={p.health?.tokens_today ?? 0} max={p.daily_tokens} />
        </dl>
        <div className="ml-auto flex items-center gap-2">
          <Button size="sm" icon={Radar} busy={busy} disabled={!p.enabled} onClick={test}>Test</Button>
          <Switch label={`Use ${p.label}`} on={p.enabled} onChange={(enabled) => void act(() => send('PATCH', url, { enabled }), enabled ? `${p.label} is on` : `${p.label} is off`)} />
          <Menu trigger={<Button look="ghost" size="sm" icon={MoreHorizontal} aria-label={`More for ${p.label}`} />} items={[
            { label: 'Edit', icon: Pencil, run: () => setEdit(true) },
            { label: 'Look for models', icon: Radar, run: () => void act(() => send<{ models: string[] }>('POST', `${url}/discover`), (r) => `${plural(r.models.length, 'model')} found`) },
            { label: 'Clear errors and pauses', icon: RotateCcw, run: () => void act(() => send('POST', `${url}/reset`), 'It gets a fresh start') },
            'line', { label: 'Remove', icon: Trash2, bad: true, run: () => void remove() },
          ]} />
        </div>
      </div>
      {probe && (
        <div className={cx('mt-3 flex items-start gap-2.5 rounded-xl border p-3 text-[0.8125rem]', probe.ok ? 'border-[color-mix(in_srgb,var(--ok)_40%,transparent)]' : 'border-[color-mix(in_srgb,var(--bad)_45%,transparent)]')} role="status">
          {probe.ok ? <Check className="mt-0.5 size-4 shrink-0 text-ok" /> : <X className="mt-0.5 size-4 shrink-0 text-bad" />}
          <div className="min-w-0 grow">{probe.ok ? <><p className="font-medium">“{probe.text}”</p><p className="text-xs text-dim">{probe.model}, {ms(probe.ms ?? null)}, {num(probe.tokens ?? 0)} tokens{probe.estimated && ' (estimated)'}</p></> : <><p className="font-medium">{probe.error}</p><p className="text-xs text-dim">{probe.model}</p></>}</div>
          <Button look="ghost" size="sm" icon={X} aria-label="Close" onClick={() => setProbe(null)} />
        </div>
      )}
      <div className="mt-3 flex flex-wrap items-center gap-1.5 border-t border-line pt-3 text-xs">
        {modelsOf(p).slice(0, 7).map((m) => <span key={m} className={cx('rounded-md border border-line px-1.5 py-0.5 font-mono text-2xs', free && !isFree(p, m) && 'text-faint line-through')}>{m}</span>)}
        {modelsOf(p).length > 7 && <span className="text-faint">and {modelsOf(p).length - 7} more</span>}
        {!modelsOf(p).length && <span className="text-dim">No models known yet. Use “Look for models”.</span>}
        <span className="ml-auto text-faint">{left && (left[0] != null || left[1] != null) ? `It reports ${[left[0] != null && plural(left[0], 'request'), left[1] != null && `${nf.format(left[1])} tokens`].filter(Boolean).join(' and ')} left` : p.last_ok ? `Last answer ${ago(p.last_ok)}` : ''}</span>
      </div>
      {p.last_error && p.health?.status !== 'ok' && <p className="mt-2 text-xs text-bad">{p.last_error}</p>}
      {preset && <p className="mt-2 text-2xs text-faint">{preset.limits} {preset.privacy}</p>}
      {edit && <Edit p={p} onClose={() => setEdit(false)} />}
    </div>
  )
}
const Used = ({ label, n, max }: { label: string; n: number; max: number }) => (
  <div className="w-24"><dt className="text-2xs text-faint">{label}</dt><dd className="font-medium tabular-nums">{num(n)}{max > 0 && <span className="text-xs font-normal text-faint"> / {num(max)}</span>}</dd>{max > 0 && <div className="mt-1"><Meter value={n} max={max} label={label} /></div>}</div>
)

function Edit({ p, onClose }: { p: Provider; onClose: () => void }) {
  const [v, setV] = useState({ label: p.label, base_url: p.base_url, key: '', free: p.free_models.join('\n'), rpm: p.rpm, rpd: p.rpd, daily_tokens: p.daily_tokens, timeout_s: p.timeout_s, hearing_only: p.hearing_only })
  const [act, busy] = useAct()
  const set = (c: Partial<typeof v>) => setV((o) => ({ ...o, ...c }))
  const moved = v.base_url.trim() !== p.base_url
  const save = () => void act(async () => {
    await send('PATCH', `/api/providers/${p.id}`, { label: v.label, base_url: v.base_url.trim(), key: v.key.trim() || undefined, free_models: v.free.split('\n').map((x) => x.trim()).filter(Boolean), rpm: v.rpm, rpd: v.rpd, daily_tokens: v.daily_tokens, timeout_s: v.timeout_s, hearing_only: v.hearing_only })
    return true
  }, 'Saved').then((ok) => ok && onClose())
  return (
    <Dialog open onClose={onClose} title={`Edit ${p.label}`} footer={<Button look="solid" busy={busy} disabled={!v.label.trim() || (moved && !!p.key_hint && !v.key.trim())} onClick={save}>Save</Button>}>
      <div className="flex flex-col gap-4">
        <Field label="Name"><Input value={v.label} maxLength={40} onChange={(e) => set({ label: e.target.value })} /></Field>
        <Field label="Address" hint={moved ? 'A new address needs the key again, so the old key cannot be sent to a stranger.' : undefined}><Input type="url" value={v.base_url} onChange={(e) => set({ base_url: e.target.value })} /></Field>
        <Field label="New API key" hint={p.key_hint ? `Saved now: ${p.key_hint}. Leave empty to keep it.` : 'None saved'}><Input type="password" autoComplete="new-password" value={v.key} onChange={(e) => set({ key: e.target.value })} /></Field>
        <Field label="Free models" hint="One per line. A star matches anything, for example *:free. With “free models only”, nothing else is ever used."><Area className="font-mono text-xs" value={v.free} onChange={(e) => set({ free: e.target.value })} /></Field>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <Field label="Per minute" hint="Requests"><NumberInput label="Requests per minute" min={0} max={10000} value={v.rpm} onDone={(rpm) => set({ rpm })} /></Field>
          <Field label="Per day" hint="Requests"><NumberInput label="Requests per day" min={0} max={1_000_000} value={v.rpd} onDone={(rpd) => set({ rpd })} /></Field>
          <Field label="Token budget" hint="Per day"><NumberInput label="Tokens per day" min={0} max={1_000_000_000} step={1000} value={v.daily_tokens} onDone={(daily_tokens) => set({ daily_tokens })} /></Field>
          <Field label="Patience" hint="Seconds"><NumberInput label="Timeout in seconds" min={3} max={300} value={v.timeout_s} onDone={(timeout_s) => set({ timeout_s })} /></Field>
        </div>
        <p className="-mt-1 text-xs text-dim">0 means no limit of your own. The bot always respects the limits the provider reports.</p>
        <Toggle label="Only for voices" hint="This service gets recordings, never chat text or pictures." on={v.hearing_only} onChange={(hearing_only) => set({ hearing_only })} />
      </div>
    </Dialog>
  )
}

function Add({ open, onClose, presets }: { open: boolean; onClose: () => void; presets: ProviderPreset[] }) {
  const [kind, setKind] = useState<string | null>(null)
  const p = presets.find((x) => x.kind === kind)
  const [v, setV] = useState({ label: '', base_url: '', key: '' })
  const [act, busy] = useAct()
  useEffect(() => { if (!open) { setKind(null); setV({ label: '', base_url: '', key: '' }) } }, [open])
  const pick = (x: ProviderPreset) => { setKind(x.kind); setV({ label: x.label.replace(/\s*\(.*\)/, ''), base_url: x.base_url, key: '' }) }
  const add = () => void act(async () => {
    const { id } = await send<{ id: number }>('POST', '/api/providers', { kind, label: v.label.trim(), base_url: v.base_url.trim(), key: v.key.trim() || undefined })
    if (kind === 'custom' || !p?.needs_key) {
      const { models } = await send<{ models: string[] }>('POST', `/api/providers/${id}/discover`)
      // Nobody but the owner knows which of its models are free, so there is nothing to test yet.
      if (kind === 'custom') return `Connected. It offers ${plural(models.length, 'model')}. Now write down in its settings which ones are free`
      if (!models.length) throw new Error('Connected, but it has no model yet. Download one there first')
    }
    const r = await send<Probe>('POST', `/api/providers/${id}/test`, {})
    if (!r.ok) throw new Error(`Saved, but the first test failed: ${r.error}`)
    return 'Connected. It answered'
  }, (text) => text).finally(onClose)
  return (
    <Dialog open={open} onClose={onClose} size="lg" title={p ? p.label : 'Add a provider'} about={p ? undefined : 'Prices and limits change. These were checked on their own pages in December 2026.'} footer={p && <><Button look="ghost" onClick={() => setKind(null)}>Back</Button><Button look="solid" icon={Plug} busy={busy} disabled={!v.base_url.trim() || (p.needs_key && !v.key.trim())} onClick={add}>Connect and test</Button></>}>
      {!p ? (
        <div className="grid gap-2.5 sm:grid-cols-2">
          {presets.map((x) => (
            <button key={x.kind} type="button" onClick={() => pick(x)} className="rounded-xl border border-line p-3.5 text-left transition-colors hover:border-edge hover:bg-hover">
              <span className="flex items-center justify-between gap-2"><b className="font-semibold">{x.label}</b>{!x.needs_key && x.kind !== 'custom' && <Badge tone="ok">Local</Badge>}{x.kind !== 'custom' && x.needs_key && <Badge tone="accent">Free plan</Badge>}</span>
              <span className="mt-1 block text-xs text-dim">{x.limits}</span>
            </button>
          ))}
        </div>
      ) : (
        <form className="flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), add())}>
          <Field label="Name"><Input value={v.label} maxLength={40} onChange={(e) => setV({ ...v, label: e.target.value })} /></Field>
          {(p.kind === 'custom' || !p.needs_key || !p.base_url) && <Field label="Address" hint="The part before /chat/completions"><Input type="url" value={v.base_url} placeholder="https://example.com/v1" onChange={(e) => setV({ ...v, base_url: e.target.value })} /></Field>}
          {(p.needs_key || p.kind === 'custom') && <Field label="API key" hint="Encrypted on this computer. The browser never gets it back, only the last four characters."><Input type="password" autoComplete="new-password" autoFocus value={v.key} onChange={(e) => setV({ ...v, key: e.target.value })} /></Field>}
          {p.key_url && <a href={p.key_url} target="_blank" rel="noreferrer" className="inline-flex items-center gap-1.5 self-start text-[0.8125rem] font-medium text-accent2 hover:underline"><KeyRound className="size-3.5" />{p.needs_key ? 'Get a key' : 'Download and help'}<ExternalLink className="size-3" /></a>}
          <Notice icon={ShieldCheck}><b className="font-medium">Privacy</b> {p.privacy} Chat messages the bot answers are sent there.</Notice>
          <Notice icon={Timer}><b className="font-medium">Limits</b> {p.limits}</Notice>
        </form>
      )}
    </Dialog>
  )
}

const TASK: Record<string, string> = { answer: 'A short answer', roast: 'A joke in character', json: 'Following a format' }
function Benchmark({ d }: { d: Data }) {
  const options = d.providers.filter((p) => p.enabled && !p.hearing_only).flatMap((p) => modelsOf(p).filter((m) => !d.ai.free_only || isFree(p, m)).filter((m) => !/embed|whisper|tts/i.test(m)).map((m) => ({ provider: p.id, model: m, label: p.label })))
  const [pick, setPick] = useState<string[]>([])
  const [rows, setRows] = useState<Bench[] | null>(null)
  const [act, busy] = useAct()
  const key = (o: { provider: number; model: string }) => `${o.provider}|${o.model}`
  const run = () => void act(async () => setRows(await send<Bench[]>('POST', '/api/providers/benchmark', { models: options.filter((o) => pick.includes(key(o))).map(({ provider, model }) => ({ provider, model })) })))
  const online = useLive((l) => l.connected)
  return (
    <Panel title="Compare models" hint="The same three small tasks for each. Uses about three requests per model." actions={<Button look="soft" icon={Gauge} busy={busy} disabled={!pick.length || !online} onClick={run}>{pick.length > 1 ? `Compare ${pick.length} models` : 'Measure'}</Button>}>
      <div role="group" aria-label="Models to compare" className="flex max-h-40 flex-wrap gap-1.5 overflow-y-auto">
        {options.map((o) => { const on = pick.includes(key(o)); return <button key={key(o)} type="button" aria-pressed={on} disabled={!on && pick.length >= 4} onClick={() => setPick(on ? pick.filter((x) => x !== key(o)) : [...pick, key(o)])} className={cx('rounded-lg border px-2.5 py-1.5 text-left text-xs transition-colors disabled:opacity-40', on ? 'border-accent bg-[color-mix(in_srgb,var(--accent)_14%,transparent)]' : 'border-line text-dim hover:text-text')}><span className="font-mono">{o.model}</span> <span className="text-faint">{o.label}</span></button> })}
        {!options.length && <p className="text-[0.8125rem] text-dim">No usable model yet. Turn a provider on, or look for its models first.</p>}
      </div>
      {busy && <p role="status" className="mt-4 text-[0.8125rem] text-dim">Asking the models one after the other. Limits per minute are respected, so this can take a moment.</p>}
      {rows && !busy && (
        <div className="mt-5 flex flex-col gap-5">
          <div className="grid gap-6 sm:grid-cols-2">
            <div><h3 className="label mb-2">Average response time</h3><Ranks color={C.bot} format={(n) => ms(n)} rows={rows.filter((r) => r.ms != null).map((r) => ({ key: r.model, label: r.model, value: r.ms! }))} /></div>
            <div><h3 className="label mb-2">Tokens per second</h3><Ranks color={C.ai} rows={rows.filter((r) => r.tokens_per_s != null).map((r) => ({ key: r.model, label: r.model, value: Math.round(r.tokens_per_s!) }))} /></div>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full min-w-[36rem] text-[0.8125rem]">
              <thead><tr className="border-b border-line text-left text-xs text-faint"><th className="py-2 pr-4 font-medium">Task</th>{rows.map((r) => <th key={r.provider_id + r.model} className="py-2 pr-4 font-mono font-medium">{r.model}</th>)}</tr></thead>
              <tbody>{Object.keys(TASK).map((t) => <tr key={t} className="border-b border-line align-top last:border-0"><th className="py-2.5 pr-4 text-left font-medium whitespace-nowrap">{TASK[t]}</th>{rows.map((r) => { const x = r.runs.find((y) => y.task === t); return <td key={r.provider_id + r.model} className="py-2.5 pr-4">{x?.error ? <span className="text-bad">{x.error}</span> : <>{x?.text}<span className="mt-0.5 block text-xs text-faint">{ms(x?.ms ?? null)}{x?.ok === false && ', did not follow the format'}</span></>}</td> })}</tr>)}</tbody>
            </table>
          </div>
        </div>
      )}
    </Panel>
  )
}
