import { Camera, Download, FileUp, FlaskConical, FolderOpen, MoreHorizontal, Pencil, Plus, Save, Swords, Trash2 } from 'lucide-react'
import { type ReactNode, useCallback, useEffect, useRef, useState } from 'react'
import { useSearchParams } from 'react-router'
import { cache, refresh, send, upload, useAct, useApi } from '../lib/api.ts'
import { ago, cx, plural } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import type { SimGroup, SimMember } from '../lib/types.ts'
import { Avatar, useGroups } from '../parts.tsx'
import { Chat, type ChatActions } from '../sim/chat.tsx'
import { RightPanel } from '../sim/inspector.tsx'
import { BattleReport, BattleSetup, Progress, Results, RunBox, RunReport, type SimIndex, parseModel, useModelOptions } from '../sim/runs.tsx'
import { Badge, Button, Dialog, Empty, Field, Input, Load, Menu, Page, Panel, Segmented, Select, Skeleton, Switch, Toggle, confirm } from '../ui.tsx'

const key = (id: number | null) => (id ? `/api/sim/groups/${id}` : null)
const Section = ({ title, actions, children }: { title: string; actions?: ReactNode; children: ReactNode }) => (
  <section className="border-b border-line p-4 last:border-0"><div className="mb-2.5 flex min-h-6 items-center justify-between gap-2"><h2 className="label">{title}</h2>{actions}</div>{children}</section>
)

export default function SimulatorPage() {
  const index = useApi<SimIndex>('/api/sim')
  const [params, setParams] = useSearchParams()
  const wanted = Number(params.get('group')) || null
  const id = wanted && index.data?.groups.some((g) => g.id === wanted) ? wanted : (index.data?.groups.at(-1)?.id ?? null)
  const view = useApi<SimGroup>(key(id))
  const g = view.data?.id === id ? view.data : undefined
  const [act, busy] = useAct()
  // On its own, so rating a reply never blocks the next message.
  const [rate] = useAct()
  const [picked, setPicked] = useState<number | null>(null)
  const [speaker, setSpeaker] = useState(0)
  const [rated, setRated] = useState(0)
  const [side, setSide] = useState<'setup' | 'chat' | 'inspect'>('chat')
  const [report, setReport] = useState<{ id: number; kind: 'run' | 'battle' } | null>(null)
  const [battle, setBattle] = useState(false)
  const [creating, setCreating] = useState(false)
  const job = useLive((l) => l.sim)
  const locked = job?.state === 'running' && job.group === id ? 'A simulation is running here' : ''
  const open = useCallback((group: number) => { setParams({ group: String(group) }); setPicked(null); setSide('chat') }, [setParams])
  const put = useCallback((v: SimGroup) => { cache.setQueryData([key(v.id)], v); void cache.invalidateQueries({ queryKey: ['/api/sim'], exact: true }) }, [])
  useEffect(() => {
    if (g && !g.members.some((m) => m.user_id === speaker)) setSpeaker(g.members[0]?.user_id ?? 0)
  }, [g, speaker])
  // Follow a running simulation, and show its result when it is over.
  const seen = useRef<string | null>(null)
  useEffect(() => {
    if (!job) return
    if (job.state === 'running') {
      seen.current = 'running'
      if (job.group === id) void cache.invalidateQueries({ queryKey: [key(id)] })
    } else if (seen.current === 'running') {
      seen.current = job.state
      refresh('sim')
      const r = job.result as { id?: number } | null
      if (r?.id) setReport({ id: r.id, kind: job.kind })
    }
  }, [job, id])

  const url = key(id)!
  const step = (path: string, body: object) => act(async () => {
    const r = await send<{ result: { tg_id: number; sent_id: number | null } | null; group: SimGroup }>('POST', url + path, body)
    put(r.group)
    if (r.result) setPicked(r.result.tg_id)
  })
  const change = (method: 'POST' | 'PATCH', path: string, body: object) => act(async () => put(await send<SimGroup>(method, url + path, body)))
  const actions: ChatActions = {
    say: (s) => step('/messages', s),
    again: (tg_id) => void step('/regenerate', { tg_id }),
    post: (kind) => void step('/post', { kind }),
    join: () => void change('POST', '/join', {}),
    edit: (tg, text) => void change('PATCH', `/messages/${tg}`, { text }),
    rewind: (tg_id, keep) => void change('POST', '/rewind', { tg_id, keep }).then(() => setPicked(null)),
    clock: (c) => void change('POST', '/clock', c),
    rate: (tg, label) => void rate(() => send('POST', `${url}/messages/${tg}/feedback`, { label })).then(() => setRated((n) => n + 1)),
  }
  const edit = (c: object) => change('PATCH', '', c)
  const message = g?.messages.find((m) => m.tg_id === picked) ?? null
  const sticker = Number(params.get('sticker')) || null

  return (
    <Page wide title="Brain Simulator" about="Invented people, the real engine. Nothing said here reaches Telegram, your live memories or your schedule." actions={<><Button icon={Swords} onClick={() => setBattle(true)}>Model battle</Button><Button look="solid" icon={Plus} onClick={() => setCreating(true)}>New group</Button></>}>
      <Load of={index} skeleton={<Skeleton className="h-[70dvh]" />}>
        {(ix) => (
          <>
            {id && <Segmented className="self-start xl:hidden" label="Part" value={side} onChange={setSide} options={[{ value: 'setup', label: 'Setup' }, { value: 'chat', label: 'Conversation' }, { value: 'inspect', label: 'Inspector' }]} />}
            <div className="grid gap-4 xl:h-[calc(100dvh-11.5rem)] xl:min-h-[36rem] xl:grid-cols-[17.5rem_minmax(0,1fr)_21rem]">
              <div className={cx('panel min-h-0 overflow-y-auto xl:block', !!id && side !== 'setup' && 'hidden')}>
                <Section title="Conversation" actions={g && <GroupMenu g={g} put={put} index={ix} open={open} gone={() => setParams({})} />}>
                  {ix.groups.length ? <Select label="Simulated group" value={String(id ?? '')} onChange={(v) => open(Number(v))} options={ix.groups.map((x) => ({ value: String(x.id), label: x.title, hint: plural(x.messages, 'message') }))} /> : <Button icon={Plus} onClick={() => setCreating(true)}>New group</Button>}
                </Section>
                {g && <Members g={g} put={put} speaker={speaker} setSpeaker={setSpeaker} />}
                {g && <ModelBox g={g} edit={edit} />}
                <Section title="Run a scenario"><div className="flex flex-col gap-3"><Progress /><RunBox index={ix} group={id} open={open} /></div></Section>
                <Section title="Saved simulations" actions={<LoadFile open={(v) => (put(v), open(v.id))} />}><Saved index={ix} open={(v) => (put(v), open(v.id))} /></Section>
                <Section title="Results"><Results pick={setReport} /></Section>
              </div>
              <div className={cx('min-h-0 xl:block', !!id && side !== 'chat' && 'hidden')}>
                {g ? <Chat key={g.id} g={g} busy={busy} picked={picked} onPick={(tg) => (setPicked(tg), side === 'chat' && window.innerWidth < 1280 && setSide('inspect'))} actions={actions} speaker={speaker} setSpeaker={setSpeaker} labels={ix.labels} sticker={sticker} clearSticker={() => sticker && setParams(id ? { group: String(id) } : {}, { replace: true })} locked={locked} />
                  : id ? <Skeleton className="h-full min-h-96" /> : <Panel><Empty icon={FlaskConical} title="Start with an invented group" action={<Button look="solid" icon={Plus} onClick={() => setCreating(true)}>New group</Button>}>Give it a name, add a few people, and see how the bot behaves before real friends do.</Empty></Panel>}
              </div>
              <div className={cx('min-h-0 xl:block', side !== 'inspect' && 'hidden')}>{g && <RightPanel key={g.id} g={g} m={message} edit={edit} put={put} rated={rated} />}</div>
            </div>
            {report?.kind === 'run' && <RunReport id={report.id} onClose={() => setReport(null)} open={open} />}
            {report?.kind === 'battle' && <BattleReport id={report.id} onClose={() => setReport(null)} />}
          </>
        )}
      </Load>
      <BattleSetup open={battle} onClose={() => setBattle(false)} />
      <Create open={creating} onClose={() => setCreating(false)} done={(v) => (put(v), open(v.id))} />
    </Page>
  )
}

function Create({ open, onClose, done }: { open: boolean; onClose: () => void; done: (v: SimGroup) => void }) {
  const live = useGroups().data ?? []
  const [title, setTitle] = useState('')
  const [from, setFrom] = useState('0')
  const [act, busy] = useAct()
  const go = () => void act(async () => (done(await send<SimGroup>('POST', '/api/sim', { title: title.trim() || 'Test group', from: from === '' ? null : Number(from) })), true)).then((ok) => ok && (setTitle(''), onClose()))
  return (
    <Dialog open={open} onClose={onClose} title="New simulated group" footer={<Button look="solid" busy={busy} onClick={go}>Create group</Button>}>
      <form className="flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), go())}>
        <Field label="Name"><Input value={title} maxLength={80} autoFocus placeholder="Ranked and Regretting It" onChange={(e) => setTitle(e.target.value)} /></Field>
        <Field label="Personality and rules" hint="Only settings are copied. Members, messages and memories of a real group never come along."><Select label="Copy settings from" value={from} onChange={setFrom} options={[{ value: '0', label: 'Like the live defaults' }, { value: '', label: 'Factory settings' }, ...live.map((g) => ({ value: String(g.id), label: `Like ${g.title}` }))]} /></Field>
      </form>
    </Dialog>
  )
}

function GroupMenu({ g, put, index, open, gone }: { g: SimGroup; put: (v: SimGroup) => void; index: SimIndex; open: (id: number) => void; gone: () => void }) {
  const [act, busy] = useAct()
  const [ask, setAsk] = useState<'rename' | 'save' | null>(null)
  const [name, setName] = useState('')
  const url = key(g.id)!
  const remove = async () => {
    if (!(await confirm({ title: `Delete "${g.title}"?`, body: 'The simulated conversation is gone for good. Saved copies stay.', yes: 'Delete', bad: true }))) return
    // Leave first, or the page asks once more for the group that is just being deleted.
    const next = index.groups.filter((x) => x.id !== g.id).at(-1)
    if (next) open(next.id)
    else gone()
    await act(() => send('DELETE', url, undefined, { sure: true }), 'Deleted')
    refresh('sim')
  }
  const save = () => void act(async () => {
    if (ask === 'rename') put(await send('PATCH', url, { title: name }))
    else await send('POST', `${url}/save`, { name })
    refresh('sim')
    setAsk(null)
  }, ask === 'save' ? 'Saved. Open it any time' : 'Renamed')
  return (
    <>
      <Menu trigger={<Button look="ghost" size="sm" icon={MoreHorizontal} aria-label="Actions for this group" />} items={[
        { label: 'Save this moment', icon: Save, run: () => (setName(g.title), setAsk('save')) }, { label: 'Rename', icon: Pencil, run: () => (setName(g.title), setAsk('rename')) },
        'line', ...(['json', 'csv', 'txt'] as const).map((f) => ({ label: `Export as ${f.toUpperCase()}`, icon: Download, run: () => { location.href = `${url}/export?format=${f}` } })),
        'line', { label: 'Delete', icon: Trash2, bad: true, run: () => void remove() },
      ]} />
      <Dialog open={!!ask} onClose={() => setAsk(null)} size="sm" title={ask === 'save' ? 'Save this moment' : 'Rename the group'} about={ask === 'save' ? 'People, messages, memories, settings and the clock.' : undefined} footer={<Button look="solid" busy={busy} disabled={!name.trim()} onClick={save}>Save</Button>}><Input aria-label="Name" value={name} maxLength={80} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && name.trim() && save()} /></Dialog>
    </>
  )
}

function Members({ g, put, speaker, setSpeaker }: { g: SimGroup; put: (v: SimGroup) => void; speaker: number; setSpeaker: (id: number) => void }) {
  const [act, busy] = useAct()
  const [name, setName] = useState('')
  const [edit, setEdit] = useState<number | null>(null)
  const m = g.members.find((x) => x.user_id === edit)
  const url = `${key(g.id)}/members`
  return (
    <Section title={`Members, ${g.members.length}`}>
      <ul className="mb-2 flex flex-col gap-0.5">
        {g.members.map((x) => (
          <li key={x.user_id} className="group flex items-center gap-1">
            <button type="button" aria-pressed={speaker === x.user_id} onClick={() => setSpeaker(x.user_id)} className={cx('flex min-w-0 grow items-center gap-2.5 rounded-lg px-2 py-1.5 text-left', speaker === x.user_id ? 'bg-[color-mix(in_srgb,var(--accent)_14%,transparent)]' : 'hover:bg-hover')}>
              <Avatar name={x.name} src={x.avatar ? `/api/sim/files/${x.avatar}` : undefined} className="size-7 text-2xs" />
              <span className="min-w-0 grow"><span className="block truncate text-[0.8125rem] font-medium">{x.name}</span><span className="block truncate text-2xs text-faint">{x.username ? `@${x.username}` : 'no username'}{x.contact === 'none' && ', left alone'}{!x.roast && ', no roasts'}</span></span>
              {speaker === x.user_id && <Badge tone="accent">speaks</Badge>}
            </button>
            <Button look="ghost" size="sm" icon={Pencil} aria-label={`Change ${x.name}`} onClick={() => setEdit(x.user_id)} />
          </li>
        ))}
      </ul>
      <form className="flex gap-1.5" onSubmit={(e) => (e.preventDefault(), name.trim() && void act(async () => (put(await send('POST', url, { name })), setName(''))))}>
        <Input aria-label="Name of a new member" value={name} maxLength={40} placeholder="Add a member" onChange={(e) => setName(e.target.value)} className="h-8" />
        <Button type="submit" size="sm" className="h-8" icon={Plus} aria-label="Add" busy={busy} disabled={!name.trim()} />
      </form>
      {m && <EditMember key={m.user_id} m={m} onClose={() => setEdit(null)} put={put} url={`${url}/${m.user_id}`} last={g.members.length < 2} />}
    </Section>
  )
}
function EditMember({ m, onClose, put, url, last }: { m: SimMember; onClose: () => void; put: (v: SimGroup) => void; url: string; last: boolean }) {
  const [name, setName] = useState(m.name)
  const [user, setUser] = useState(m.username ?? '')
  const [act, busy] = useAct()
  const pic = useRef<HTMLInputElement>(null)
  const set = (c: object) => void act(async () => put(await send('PATCH', url, c)))
  const drop = async () => {
    if (await confirm({ title: `Remove ${m.name}?`, body: 'Their messages stay in the conversation.', yes: 'Remove', bad: true })) await act(async () => put(await send('DELETE', url, undefined, { sure: true })))
    onClose()
  }
  return (
    <Dialog open onClose={onClose} title={m.name} about="An invented person. Try how the bot treats somebody with these wishes." footer={<Button look="bad" icon={Trash2} disabled={last} onClick={() => void drop()}>Remove</Button>}>
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-4">
          <button type="button" aria-label="Upload a picture" onClick={() => pic.current?.click()} className="group relative"><Avatar name={m.name} src={m.avatar ? `/api/sim/files/${m.avatar}` : undefined} className="size-16 text-xl" /><span className="absolute inset-0 grid place-items-center rounded-full bg-black/50 text-white opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100"><Camera className="size-5" /></span></button>
          <input ref={pic} type="file" hidden accept="image/*" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) void act(async () => { const { file } = await upload<{ file: string }>('/api/sim/upload', [{ name: 'avatar', file: f }]); put(await send('PATCH', url, { avatar: file })) }) }} />
          <div className="grid flex-1 grid-cols-2 gap-3"><Field label="Name"><Input value={name} maxLength={40} onChange={(e) => setName(e.target.value)} onBlur={() => name.trim() && name !== m.name && set({ name })} /></Field><Field label="Username"><Input value={user} maxLength={33} onChange={(e) => setUser(e.target.value)} onBlur={() => user !== (m.username ?? '') && set({ username: user })} /></Field></div>
        </div>
        <div>
          <Toggle label="May be roasted" on={m.roast} disabled={busy} onChange={(roast) => set({ roast })} />
          <Toggle label="Likes stickers" on={m.stickers} disabled={busy} onChange={(stickers) => set({ stickers })} />
        </div>
        <Field label="How much contact they want"><Segmented label="Contact" value={m.contact} onChange={(contact) => set({ contact })} options={[{ value: 'normal', label: 'Normal' }, { value: 'less', label: 'Less' }, { value: 'none', label: 'Leave alone' }]} /></Field>
        <Field label="Memory about them"><Segmented label="Consent" value={m.consent} onChange={(consent) => set({ consent })} options={[{ value: 'unknown', label: 'Never asked' }, { value: 'granted', label: 'Agreed' }, { value: 'denied', label: 'Refused' }]} /></Field>
      </div>
    </Dialog>
  )
}

function ModelBox({ g, edit }: { g: SimGroup; edit: (c: object) => Promise<unknown> }) {
  const { models, ready } = useModelOptions()
  const value = g.meta.offline ? 'offline' : g.meta.provider && g.meta.model ? `${g.meta.provider}|${g.meta.model}` : 'live'
  const set = (v: string) => { const p = parseModel(v); void edit({ offline: p.offline, provider: p.provider ?? 0, model: p.model }) }
  return (
    <Section title="Model">
      <Select label="Model" value={value} onChange={set} options={[{ value: 'offline', label: 'Scripted', hint: 'Free, instant, works without internet' }, { value: 'live', label: 'As the live bot', hint: ready ? 'Your model setup, uses your quota' : 'No provider is connected yet, so it falls back to scripted' }, ...models]} />
      <label className="mt-3 flex items-start justify-between gap-3 text-[0.8125rem]"><span><span className="font-medium">Roll the dice like live</span><span className="block text-xs text-dim">Off: it thinks about every message. On: it often stays out of it, as in a real group.</span></span><Switch label="Roll the dice like live" on={g.meta.dice} onChange={(dice) => void edit({ dice })} /></label>
    </Section>
  )
}

function Saved({ index, open }: { index: SimIndex; open: (v: SimGroup) => void }) {
  const [act] = useAct()
  const drop = async (id: number, name: string) => {
    if (await confirm({ title: `Delete the saved simulation "${name}"?`, yes: 'Delete', bad: true })) await act(async () => (await send('DELETE', `/api/sim/scenarios/${id}`, undefined, { sure: true }), refresh('sim')))
  }
  if (!index.saved.length) return <p className="text-[0.8125rem] text-dim">Save a moment to come back to it later.</p>
  return (
    <ul className="flex flex-col gap-0.5">
      {index.saved.map((s) => (
        <li key={s.id} className="group flex items-center gap-1 rounded-lg hover:bg-hover">
          <button type="button" onClick={() => void act(async () => open(await send('POST', `/api/sim/scenarios/${s.id}`)))} className="flex min-w-0 grow items-center gap-2 px-2 py-1.5 text-left text-[0.8125rem]"><FolderOpen className="size-3.5 shrink-0 text-faint" /><span className="min-w-0 grow truncate">{s.name}</span><span className="shrink-0 text-2xs text-faint">{ago(s.at)}</span></button>
          <Button look="ghost" size="sm" icon={Trash2} aria-label={`Delete ${s.name}`} className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100" onClick={() => void drop(s.id, s.name)} />
        </li>
      ))}
    </ul>
  )
}
function LoadFile({ open }: { open: (v: SimGroup) => void }) {
  const input = useRef<HTMLInputElement>(null)
  const [act, busy] = useAct()
  return (
    <>
      <Button look="ghost" size="sm" icon={FileUp} busy={busy} tip="Load an exported JSON file" onClick={() => input.current?.click()} />
      <input ref={input} type="file" hidden accept="application/json,.json" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) void act(async () => { let d: unknown; try { d = JSON.parse(await f.text()) } catch { throw new Error('This is not an exported simulation') } open(await send('POST', '/api/sim/load', d)) }, 'Loaded') }} />
    </>
  )
}
