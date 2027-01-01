import { Cable, CheckCircle2, CircleAlert, CircleHelp, ExternalLink, Hand, KeyRound, MoreHorizontal, Pencil, Plus, PowerOff, RefreshCw, RotateCcw, Trash2, X, Zap, type LucideIcon } from 'lucide-react'
import { useState } from 'react'
import { Link } from 'react-router'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, ms, num, plural, span } from '../lib/format.ts'
import type { Import, Source, SourceKind } from '../lib/types.ts'
import { KINDS } from '../parts.tsx'
import { Badge, Button, Dialog, Empty, Field, Input, Load, Menu, Notice, NumberInput, Page, Panel, Select, Slider, Switch, Toggle, confirm } from '../ui.tsx'

type Data = { sources: Source[]; kinds: SourceKind[]; categories: { key: string; label: string }[]; imports: Import[]; tools: { ffmpeg: boolean; ytdlp: boolean }; automatic: boolean }
type Tone = 'plain' | 'ok' | 'warn' | 'bad' | 'accent'
const HEALTH: Record<Source['health'], { text: string; tone: Tone; icon: LucideIcon }> = {
  ok: { text: 'Works', tone: 'ok', icon: CheckCircle2 },
  error: { text: 'Last try failed', tone: 'bad', icon: CircleAlert },
  needs_key: { text: 'Needs a key', tone: 'warn', icon: KeyRound },
  off: { text: 'Off', tone: 'plain', icon: PowerOff },
  manual: { text: 'By link only', tone: 'accent', icon: Hand },
  untested: { text: 'Not tried yet', tone: 'plain', icon: CircleHelp },
}
const DISCOVERY: Record<SourceKind['discovery'], { text: string; about: string; tone: Tone }> = {
  automatic: { text: 'Finds content by itself', about: 'The bot asks this source for new things on the timer you set.', tone: 'ok' },
  live: { text: 'Asked in the moment', about: 'Nothing is collected or stored. The bot asks when it needs something.', tone: 'accent' },
  manual: { text: 'No automatic discovery', about: 'This platform does not allow automatic collecting. You paste single links that you may share.', tone: 'warn' },
}
const OPTION: Record<string, { name: string; hint?: string }> = {
  categories: { name: 'Categories at the source' },
  media: { name: 'Look for' },
  query: { name: 'Search for', hint: 'In English works best.' },
  rating: { name: 'Strictest allowed rating' },
  url: { name: 'Address of the feed' },
  path: { name: 'Folder', hint: 'The full path on this computer, for example D:\\Memes.' },
  links: { name: 'TikTok and Instagram joke links', hint: 'One public post per line. The auto reel sender posts these real clips.' },
  allowed: { name: 'I may share these posts' },
}
const CHOICES: Record<string, { value: string; label: string }[]> = {
  media: [{ value: 'video', label: 'Videos' }, { value: 'picture', label: 'Pictures' }],
  rating: [{ value: 'g', label: 'G, for everybody' }, { value: 'pg', label: 'PG' }, { value: 'pg-13', label: 'PG-13' }],
}
const defaults = (k: SourceKind) => JSON.parse(k.config) as Source['config']

function Options({ kind, value, onChange }: { kind: SourceKind; value: Source['config']; onChange: (v: Source['config']) => void }) {
  return (
    <>
      {Object.entries(defaults(kind)).map(([k, d]) => {
        const o = OPTION[k] ?? { name: k }
        const v = value[k] ?? d
        return (
          <Field key={k} label={o.name} hint={o.hint}>
            {Array.isArray(d) ? <TagsAsIs value={v as string[]} onChange={(x) => onChange({ ...value, [k]: x })} label={o.name} keep={kind.kind === 'commons'} />
              : CHOICES[k] ? <Select label={o.name} value={v as string} onChange={(x) => onChange({ ...value, [k]: x })} options={CHOICES[k]} />
              : typeof d === 'boolean' ? <label className="flex items-start gap-3 rounded-lg border border-line p-3 text-[0.8125rem]"><input type="checkbox" className="mt-0.5 size-4 accent-[var(--solid)]" checked={!!v} onChange={(e) => onChange({ ...value, [k]: e.target.checked })} /><span>I made these posts, or their authors allowed me to share them.</span></label>
              : k === 'links' ? <textarea aria-label={o.name} className="field min-h-28 resize-y" value={v as string} placeholder="https://www.tiktok.com/@you/video/..." onChange={(e) => onChange({ ...value, [k]: e.target.value })} />
              : <Input value={v as string} onChange={(e) => onChange({ ...value, [k]: e.target.value })} placeholder={k === 'url' ? 'https://example.com/feed.xml' : undefined} />}
          </Field>
        )
      })}
    </>
  )
}
/** Names at Wikimedia are case sensitive, so those stay as typed. */
function TagsAsIs({ value, onChange, label, keep }: { value: string[]; onChange: (v: string[]) => void; label: string; keep: boolean }) {
  const [text, setText] = useState(value.join('\n'))
  if (!keep) {
    const all = ['Programming', 'Misc', 'Pun', 'Spooky', 'Christmas']
    return <span className="flex flex-wrap gap-1.5">{all.map((c) => <button key={c} type="button" aria-pressed={value.includes(c)} onClick={() => { const n = value.includes(c) ? value.filter((x) => x !== c) : [...value, c]; if (n.length) onChange(n) }} className={cx('h-7 rounded-full border px-2.5 text-xs font-medium', value.includes(c) ? 'border-transparent bg-[color-mix(in_srgb,var(--accent)_22%,transparent)] text-accent2' : 'border-line text-dim')}>{c}</button>)}</span>
  }
  return <textarea aria-label={label} className="field min-h-24 resize-y" value={text} placeholder="One category per line" onChange={(e) => (setText(e.target.value), onChange(e.target.value.split('\n').map((x) => x.trim()).filter(Boolean)))} />
}

type Tried = { ok: boolean; ms: number; found?: number; samples?: { kind: string; title: string; page: string | null; credit: string }[]; error?: string }
function Result({ r, onClose }: { r: Tried; onClose: () => void }) {
  return (
    <div className={cx('rounded-lg border border-line p-3 text-[0.8125rem]', !r.ok && 'text-bad')}>
      <div className="flex items-start justify-between gap-2">
        <p className="font-medium">{r.ok ? (r.found ? `It answers in ${ms(r.ms)} and has ${plural(r.found, 'new thing')} right now.` : `It answers in ${ms(r.ms)}.`) : r.error}</p>
        <button type="button" aria-label="Close the result" onClick={onClose} className="text-faint hover:text-text"><X className="size-3.5" /></button>
      </div>
      {!!r.samples?.length && <ul className="mt-2 flex flex-col gap-1">{r.samples.map((s, i) => <li key={i} className="flex items-center gap-2 text-dim"><Badge>{KINDS[s.kind]?.name ?? s.kind}</Badge><span className="min-w-0 truncate">{s.title || s.credit}</span>{s.page && <a href={s.page} target="_blank" rel="noreferrer noopener" aria-label="Open the original page" className="shrink-0 text-accent2"><ExternalLink className="size-3" /></a>}</li>)}</ul>}
    </div>
  )
}

function Card({ s, kind, data, onEdit }: { s: Source; kind: SourceKind; data: Data; onEdit: () => void }) {
  const [act, busy] = useAct()
  const [tried, setTried] = useState<Tried | null>(null)
  const h = HEALTH[s.health]
  const d = DISCOVERY[kind.discovery]
  const auto = kind.discovery === 'automatic'
  const remove = async () => {
    if (await confirm({ title: `Remove ${s.name}?`, body: 'What it already brought stays in the library.', yes: 'Remove', bad: true })) await act(() => send('DELETE', `/api/sources/${s.id}`, undefined, { sure: true }), 'Source removed')
  }
  return (
    <li className="panel flex flex-col gap-3 p-4">
      <div className="flex items-start gap-3">
        <span className={cx('grid size-10 shrink-0 place-items-center rounded-xl bg-hover', s.enabled ? 'text-accent2' : 'text-faint')}>{(() => { const I = KINDS[kind.gives[0]]?.icon ?? Cable; return <I className="size-4.5" /> })()}</span>
        <div className="min-w-0 grow">
          <h2 className="truncate text-[0.9375rem] font-semibold tracking-tight">{s.name}</h2>
          <p className="truncate text-xs text-dim">{kind.gives.map((g) => KINDS[g]?.many.toLowerCase() ?? g).join(', ')}{s.name !== kind.label && `, ${kind.label}`}</p>
        </div>
        <Switch label={`Use ${s.name}`} on={s.enabled} onChange={(enabled) => void act(() => send('PATCH', `/api/sources/${s.id}`, { enabled }), enabled ? `${s.name} is on` : `${s.name} is off`)} />
      </div>
      <div className="flex flex-wrap gap-1.5"><Badge tone={h.tone} icon={h.icon}>{h.text}</Badge><Badge tone={d.tone}>{d.text}</Badge>{s.auto_approve && <Badge>Approves by itself</Badge>}</div>
      <p className="text-[0.8125rem] text-dim">{kind.about}</p>
      {s.last_error && <p className="rounded-lg bg-[color-mix(in_srgb,var(--bad)_10%,transparent)] px-3 py-2 text-xs break-words text-bad">{s.last_error}</p>}
      {s.health === 'needs_key' && <p className="text-xs text-warn">Works after you add a free key. {kind.key_url && <a href={kind.key_url} target="_blank" rel="noreferrer noopener" className="underline">Get one</a>}</p>}
      <dl className="mt-auto grid grid-cols-3 gap-2 border-t border-line pt-3 text-xs">
        <div><dt className="text-faint">Last success</dt><dd className="font-medium">{s.last_ok ? ago(s.last_ok) : 'never'}</dd></div>
        <div><dt className="text-faint">Ready to post</dt><dd className="font-medium tabular-nums">{num(s.stock)}</dd></div>
        <div><dt className="text-faint">Waiting</dt><dd className="font-medium tabular-nums">{s.waiting ? <Link to={`/library?view=pending&source=${s.id}`} className="text-accent2 hover:underline">{num(s.waiting)}, review</Link> : 0}</dd></div>
      </dl>
      {tried && <Result r={tried} onClose={() => setTried(null)} />}
      <div className="flex flex-wrap items-center gap-1.5">
        <Button size="sm" icon={Zap} busy={busy} onClick={() => void act(async () => setTried(await send<Tried>('POST', `/api/sources/${s.id}/test`)))}>Test</Button>
        {auto && <Button size="sm" icon={RefreshCw} busy={busy} disabled={s.health === 'needs_key' || !s.enabled} onClick={() => void act(() => send<{ found: number; added: number; known: number; failed: number; running?: boolean }>('POST', `/api/sources/${s.id}/refresh`), (r) => (r.running ? `${s.name} answers slowly. New items will show up in the library by themselves` : r.added ? `${plural(r.added, 'new item')} from ${s.name}` : `Nothing new. ${num(r.known)} known, ${num(r.failed)} failed`))}>Get new things</Button>}
        {kind.discovery === 'manual' && <Link to="/library" className="text-xs font-medium text-accent2 hover:underline">Paste a link in the library</Link>}
        <span className="ml-auto text-2xs text-faint">{auto && (s.refresh_minutes ? data.automatic ? `every ${span(s.refresh_minutes * 60)}` : 'timer rests in demo mode' : 'only by hand')}</span>
        <Menu trigger={<Button look="ghost" size="sm" icon={MoreHorizontal} aria-label={`Actions for ${s.name}`} />} items={[{ label: 'Change', icon: Pencil, run: onEdit }, 'line', { label: 'Remove', icon: Trash2, run: () => void remove(), bad: true }]} />
      </div>
    </li>
  )
}

function Editor({ s, kind, data, onClose }: { s: Source | null; kind: SourceKind; data: Data; onClose: () => void }) {
  const [name, setName] = useState(s?.name ?? kind.label)
  const [config, setConfig] = useState<Source['config']>(s?.config ?? defaults(kind))
  const [key, setKey] = useState('')
  const [auto, setAuto] = useState(s?.auto_approve ?? false)
  const [priority, setPriority] = useState(s?.priority ?? 5)
  const [category, setCategory] = useState(s?.category || 'random')
  const [every, setEvery] = useState((s?.refresh_minutes ?? 720) / 60)
  const [act, busy] = useAct()
  const isAuto = kind.discovery === 'automatic'
  const save = () => void act(async () => {
    const body = { kind: kind.kind, name, config, auto_approve: auto, priority, category, refresh_minutes: Math.round(every * 60), ...(key.trim() && { key: key.trim() }), ...(!s && { enabled: !kind.key_url || !!key.trim() }) }
    await send(s ? 'PATCH' : 'POST', s ? `/api/sources/${s.id}` : '/api/sources', body)
    return true
  }, s ? 'Saved' : 'Source added').then((ok) => ok && onClose())
  return (
    <Dialog open onClose={onClose} title={s ? `Change ${s.name}` : `Add ${kind.label}`} about={kind.about} footer={<Button look="solid" busy={busy} onClick={save}>{s ? 'Save' : 'Add source'}</Button>}>
      <form className="flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), save())}>
        <Notice tone={kind.discovery === 'manual' ? 'warn' : 'accent'}><b>{DISCOVERY[kind.discovery].text}.</b> {DISCOVERY[kind.discovery].about} <span className="block text-dim">{kind.rights}</span></Notice>
        <Field label="Name"><Input value={name} maxLength={60} onChange={(e) => setName(e.target.value)} /></Field>
        {kind.key_url && <Field label="API key" hint={<>{s?.key_hint ? `A key is saved (${s.key_hint}). Leave this empty to keep it. ` : 'Free. It is stored encrypted on this computer and never shown again. '}<a href={kind.key_url} target="_blank" rel="noreferrer noopener" className="text-accent2 underline">Where to get it</a></>}><Input type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={s?.key_hint || 'Paste the key'} /></Field>}
        <Options kind={kind} value={config} onChange={setConfig} />
        {isAuto && (
          <>
            <div className="grid grid-cols-2 gap-3">
              <Field label="File under"><Select label="Category" value={category} onChange={setCategory} options={data.categories.map((c) => ({ value: c.key, label: c.label }))} /></Field>
              <Field label="Look for new things every" hint="0 means only by hand"><NumberInput label="Hours between two looks" value={every} min={0} max={336} step={0.5} unit="h" onDone={setEvery} /></Field>
            </div>
            <div>
              <div className="mb-1 flex justify-between text-[0.8125rem]"><span className="font-medium">Priority</span><output className="font-mono tabular-nums">{priority} of 10</output></div>
              <Slider label="Priority" min={1} max={10} base={5} value={priority} onChange={setPriority} />
              <p className="mt-1 text-xs text-dim">Higher ones are chosen more often when several fit.</p>
            </div>
            <Toggle label="Approve by itself" hint="Off: you look at every new item before it can be posted." on={auto} onChange={setAuto} />
          </>
        )}
      </form>
    </Dialog>
  )
}

function Imports({ data }: { data: Data }) {
  const [act] = useAct()
  const bad = data.imports.filter((i) => i.status === 'failed' || i.error)
  const running = data.imports.filter((i) => i.status === 'running' && !i.error)
  if (!data.imports.length) return null
  return (
    <Panel title="Imports" hint={bad.length ? `${plural(bad.length, 'import')} did not work` : running.length ? `${plural(running.length, 'import')} running` : 'All of the last ones worked'} actions={bad.length > 0 && <Button size="sm" onClick={() => void act(() => send('DELETE', '/api/imports'), 'List cleared')}>Clear the list</Button>} flush>
      <ul className="max-h-80 divide-y divide-line overflow-y-auto border-t border-line text-[0.8125rem]">
        {[...running, ...bad].map((i) => (
          <li key={i.id} className="flex items-center gap-3 px-4 py-2.5">
            {i.error ? <CircleAlert className="size-4 shrink-0 text-bad" /> : <RefreshCw className="size-4 shrink-0 animate-spin text-accent2" />}
            <div className="min-w-0 grow"><p className="truncate">{i.url}</p><p className="text-xs text-dim">{i.error ?? 'Working on it'}{i.attempts > 1 && `, tried ${i.attempts} times`}, {ago(i.at)}</p></div>
            {i.error && <><Button size="sm" icon={RotateCcw} onClick={() => void act(() => send('POST', `/api/imports/${i.id}/retry`), 'Trying again')}>Retry</Button><Button size="sm" look="ghost" icon={X} aria-label="Remove from the list" onClick={() => void act(() => send('DELETE', `/api/imports/${i.id}`))} /></>}
          </li>
        ))}
        {!bad.length && !running.length && <li className="px-4 py-3 text-dim">Nothing needs your attention.</li>}
      </ul>
    </Panel>
  )
}

export default function SourcesPage() {
  const all = useApi<Data>('/api/sources')
  const [edit, setEdit] = useState<{ s: Source | null; kind: SourceKind } | null>(null)
  const [adding, setAdding] = useState(false)
  return (
    <Page wide title="Content Sources" about="Where new videos, pictures and jokes come from. Only sources that allow it, and each one shows its real state." actions={<Button look="solid" icon={Plus} onClick={() => setAdding(true)}>Add source</Button>}>
      <Load of={all}>
        {(d) => {
          const free = d.kinds.filter((k) => k.many || !d.sources.some((s) => s.kind === k.kind))
          return (
            <>
              {!d.automatic && <Notice>In demo mode the timers rest, so nothing is downloaded by itself. Test and Get new things still work and ask the real source.</Notice>}
              {!d.tools.ffmpeg && <Notice tone="warn" icon={CircleAlert}>FFmpeg was not found, so videos and GIFs cannot be prepared. Run setup.bat once more.</Notice>}
              {!d.tools.ytdlp && <Notice tone="warn" icon={CircleAlert}>yt-dlp was not found, so TikTok and Instagram links cannot be fetched. Run setup.bat once more.</Notice>}
              <Imports data={d} />
              {d.sources.length ? (
                <ul className="grid gap-4 md:grid-cols-2 2xl:grid-cols-3">
                  {[...d.sources].sort((a, b) => Number(b.enabled) - Number(a.enabled) || b.priority - a.priority).map((s) => { const kind = d.kinds.find((k) => k.kind === s.kind); return kind && <Card key={s.id} s={s} kind={kind} data={d} onEdit={() => setEdit({ s, kind })} /> })}
                </ul>
              ) : <Panel><Empty icon={Cable} title="No sources" action={<Button look="solid" onClick={() => setAdding(true)}>Add source</Button>}>Without a source the bot posts only what you upload.</Empty></Panel>}
              <Dialog open={adding} onClose={() => setAdding(false)} title="Add a source" size="lg">
                {free.length ? (
                  <ul className="grid gap-2 sm:grid-cols-2">
                    {free.map((k) => (
                      <li key={k.kind}>
                        <button type="button" onClick={() => (setAdding(false), setEdit({ s: null, kind: k }))} className="flex h-full w-full flex-col items-start gap-1.5 rounded-xl border border-line p-3 text-left transition-colors hover:border-accent hover:bg-hover">
                          <span className="font-medium">{k.label}</span>
                          <span className="text-xs text-dim">{k.about}</span>
                          <span className="mt-auto flex flex-wrap gap-1.5 pt-1"><Badge tone={DISCOVERY[k.discovery].tone}>{DISCOVERY[k.discovery].text}</Badge>{k.key_url && <Badge icon={KeyRound}>Free key needed</Badge>}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                ) : <p className="text-[0.8125rem] text-dim">Every source is already in the list.</p>}
                <p className="mt-4 text-xs text-dim">Not on the list: Tenor closed its API to new apps, Reddit and X ask for paid or approved access, and TikTok and Instagram do not allow a bot to browse for new posts. You paste the public joke links you may share, and the auto reel sender posts those real clips.</p>
              </Dialog>
              {edit && <Editor key={edit.s?.id ?? edit.kind.kind} s={edit.s} kind={edit.kind} data={d} onClose={() => setEdit(null)} />}
            </>
          )
        }}
      </Load>
    </Page>
  )
}
