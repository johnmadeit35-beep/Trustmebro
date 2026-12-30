import { Bot, CheckCircle2, CircleAlert, Database, Download, ExternalLink, FlaskConical, HardDrive, History, Radio, RotateCcw, Save, Send, Server, Trash2, Wrench } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { Link } from 'react-router'
import { MainSwitch, RestartButton, StopButton } from '../control.tsx'
import { cache, send, useAct, useApi } from '../lib/api.ts'
import { bytes, cx, span, when } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import { useNow } from '../parts.tsx'
import { Badge, Button, Field, Input, Load, Notice, NumberInput, Page, Panel, Skeleton, Toggle, confirm } from '../ui.tsx'

type BotInfo = { name: string; username: string; reads_all: boolean; can_join: boolean }
type Settings = {
  mode: 'demo' | 'production'; demo_ai: boolean
  telegram: { has_token: boolean; hint: string; owner_id: number; owner_adds_only: boolean; bot: BotInfo | null }
  limits: { disk_mb: number }; profile: { name?: string } | null
  server: { host: string; port: number; public: boolean; allowed_hosts: string[]; data: string; version: string; started: number }
  tools: Record<'ffmpeg' | 'ffprobe' | 'ytdlp', string | null>
}
type Backup = { name: string; at: number; size: number }

export default function SettingsPage() {
  const s = useApi<Settings>('/api/settings')
  return (
    <Page title="Settings" about="The connection to Telegram, the storage and the program itself.">
      <Load of={s} skeleton={<Skeleton className="h-96" />}>
        {(s) => (
          <>
            <Modes s={s} />
            <div className="grid items-start gap-5 xl:grid-cols-2">
              <Telegram s={s} />
              <div className="flex flex-col gap-5"><General s={s} /><Tools s={s} /></div>
            </div>
            <Backups />
            <ServerFacts s={s} />
          </>
        )}
      </Load>
    </Page>
  )
}

function Modes({ s }: { s: Settings }) {
  const [act, busy] = useAct()
  const to = async (mode: Settings['mode']) => {
    if (mode === s.mode) return
    const live = mode === 'production'
    if (!(await confirm({ title: live ? 'Go live?' : 'Switch to demo mode?', body: live ? 'The bot connects to Telegram and may answer in the groups that have added it.' : 'The bot leaves Telegram at once. You see invented groups and numbers. Your real data stays untouched in its own file.', yes: live ? 'Go live' : 'Switch to demo' }))) return
    await act(async () => { await send('POST', '/api/mode', { mode }, { sure: true }); await cache.invalidateQueries() }, live ? 'Production mode' : 'Demo mode')
  }
  const card = (mode: Settings['mode'], name: string, icon: typeof Radio, text: string) => {
    const I = icon
    const on = s.mode === mode
    return (
      <button type="button" role="radio" aria-checked={on} disabled={busy} onClick={() => void to(mode)} className={cx('flex items-start gap-3.5 rounded-2xl border p-4 text-left transition-colors', on ? 'border-accent bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]' : 'border-line hover:border-edge hover:bg-hover')}>
        <span className={cx('grid size-10 shrink-0 place-items-center rounded-xl', on ? 'bg-solid text-on' : 'bg-hover text-dim')}><I className="size-5" /></span>
        <span><span className="flex items-center gap-2 font-semibold tracking-tight">{name}{on && <Badge tone="accent">Active</Badge>}</span><span className="mt-0.5 block text-[0.8125rem] text-dim">{text}</span></span>
      </button>
    )
  }
  const reset = async () => {
    if (await confirm({ title: 'Build the demo again?', body: 'Everything you changed in demo mode is thrown away. Real data is in another file and is not touched.', yes: 'Reset the demo', bad: true })) await act(async () => { await send('POST', '/api/demo/reset', undefined, { sure: true }); await cache.invalidateQueries() }, 'The demo is fresh again')
  }
  return (
    <Panel title="Operating mode">
      <div role="radiogroup" aria-label="Operating mode" className="grid gap-3 md:grid-cols-2">
        {card('production', 'Production', Radio, 'The real bot in real groups. Needs a bot token.')}
        {card('demo', 'Demo', FlaskConical, 'Invented groups to look around in. It never connects to Telegram and never mixes with real data.')}
      </div>
      {s.mode === 'demo' && (
        <div className="mt-4 flex flex-wrap items-center justify-between gap-x-8 gap-y-3 border-t border-line pt-4">
          <Toggle label="Use the real AI providers in the demo" hint="Otherwise the demo uses the scripted model and costs nothing." on={s.demo_ai} onChange={(demo_ai) => void act(() => send('PUT', '/api/settings', { demo_ai }), demo_ai ? 'The demo now uses your AI quota' : 'The demo is scripted again')} />
          <Button icon={RotateCcw} busy={busy} onClick={() => void reset()}>Reset the demo</Button>
        </div>
      )}
    </Panel>
  )
}

function Telegram({ s }: { s: Settings }) {
  const t = s.telegram
  const [token, setToken] = useState('')
  const [owner, setOwner] = useState(t.owner_id ? String(t.owner_id) : '')
  const [bot, setBot] = useState<BotInfo | null>(t.bot)
  const [act, busy] = useAct()
  const save = () => void act(async () => {
    const r = await send<{ bot: BotInfo | null }>('PUT', '/api/telegram', { token: token.trim() || undefined })
    if (r.bot) setBot(r.bot)
    setToken('')
  }, 'The token works and is saved')
  const saveOwner = () => void act(() => send('PUT', '/api/telegram', { owner_id: Number(owner) || 0 }), 'Owner saved')
  const drop = async () => {
    if (await confirm({ title: 'Remove the bot token?', body: 'The bot goes offline until you enter a token again.', yes: 'Remove', bad: true })) await act(async () => (await send('DELETE', '/api/telegram', undefined, { sure: true }), setBot(null)), 'The token is gone')
  }
  return (
    <Panel title="Telegram" icon={Send} actions={t.has_token && <Badge tone="ok" icon={CheckCircle2}>Token saved</Badge>}>
      <div className="flex flex-col gap-5">
        {bot && (
          <div className="rounded-xl border border-line p-3.5 text-[0.8125rem]">
            <div className="flex items-center gap-3"><span className="grid size-9 place-items-center rounded-full bg-hover"><Bot className="size-4.5 text-accent2" /></span><div className="min-w-0 grow"><p className="font-semibold">{bot.name}</p><a className="text-dim hover:text-text" href={`https://t.me/${bot.username}`} target="_blank" rel="noreferrer">@{bot.username}</a></div></div>
            <ul className="mt-3 flex flex-col gap-1.5 border-t border-line pt-3">
              <Fact ok={bot.can_join}>{bot.can_join ? 'Can be added to groups' : 'Cannot be added to groups. Send /setjoingroups to @BotFather and choose Enable'}</Fact>
              <Fact ok={bot.reads_all}>{bot.reads_all ? 'Reads the group chat, so it can follow the conversation' : 'Privacy mode is on. It only sees messages that mention it. Send /setprivacy to @BotFather, choose Disable, then add the bot to its groups again'}</Fact>
            </ul>
          </div>
        )}
        <form className="flex flex-col gap-2" onSubmit={(e) => (e.preventDefault(), save())}>
          <Field label={t.has_token ? 'New bot token' : 'Bot token'} hint={t.has_token ? `Saved now: ${t.hint}. The token is encrypted on this computer and never shown again.` : 'From @BotFather. It is encrypted on this computer and never shown again.'}><Input type="password" autoComplete="new-password" value={token} placeholder="123456789:ABC…" onChange={(e) => setToken(e.target.value)} /></Field>
          <div className="flex flex-wrap gap-2"><Button type="submit" look="solid" icon={Save} busy={busy} disabled={!token.trim()}>Check and save</Button>{t.has_token && <><Button icon={CheckCircle2} busy={busy} onClick={() => void act(async () => setBot(await send<BotInfo>('POST', '/api/telegram/test')), 'Telegram knows this bot')}>Test the connection</Button><Button look="bad" icon={Trash2} onClick={() => void drop()}>Remove</Button></>}{!t.has_token && <a className="inline-flex items-center gap-1.5 px-2 text-[0.8125rem] font-medium text-accent2 hover:underline" href="https://t.me/BotFather" target="_blank" rel="noreferrer">Open @BotFather<ExternalLink className="size-3" /></a>}</div>
        </form>
        <form className="flex flex-col gap-2 border-t border-line pt-5" onSubmit={(e) => (e.preventDefault(), saveOwner())}>
          <Field label="Your Telegram ID" hint="Only this person can use the owner commands of the bot. Write to @userinfobot to see yours."><Input inputMode="numeric" value={owner} onChange={(e) => setOwner(e.target.value.replace(/\D/g, ''))} placeholder="123456789" /></Field>
          {(Number(owner) || 0) !== t.owner_id && <Button type="submit" className="self-start" icon={Save} busy={busy}>Save the ID</Button>}
        </form>
        <Toggle label="Only you may add the bot to groups" hint="It leaves on its own when somebody else adds it." disabled={!t.owner_id} on={t.owner_adds_only} onChange={(owner_adds_only) => void act(() => send('PUT', '/api/telegram', { owner_adds_only }), 'Saved')} />
      </div>
    </Panel>
  )
}
const Fact = ({ ok, children }: { ok: boolean; children: ReactNode }) => <li className="flex items-start gap-2">{ok ? <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-ok" /> : <CircleAlert className="mt-0.5 size-4 shrink-0 text-warn" />}<span>{children}</span></li>

function General({ s }: { s: Settings }) {
  const [act] = useAct()
  const [name, setName] = useState(s.profile?.name ?? '')
  const save = (body: object) => void act(() => send('PUT', '/api/settings', body), 'Saved')
  return (
    <Panel title="Storage and profile" icon={HardDrive}>
      <div className="flex flex-col gap-4">
        <Field label="What the dashboard calls you"><Input value={name} maxLength={40} placeholder="Bro" onChange={(e) => setName(e.target.value)} onBlur={() => name !== (s.profile?.name ?? '') && save({ profile: { name } })} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} /></Field>
        <Field label="Space for media" hint={<>When it is full, new downloads wait and you get a notice. Nothing is deleted on its own. See the <Link to="/library" className="font-medium text-accent2 hover:underline">Media Library</Link> to clean up.</>}><NumberInput label="Space for media" unit="MB" min={200} max={2_000_000} step={500} value={s.limits.disk_mb} onDone={(disk_mb) => save({ disk_mb })} /></Field>
      </div>
    </Panel>
  )
}

const TOOLS = [['ffmpeg', 'FFmpeg', 'Converts videos, GIFs and stickers'], ['ffprobe', 'FFprobe', 'Reads the size and length of media'], ['ytdlp', 'yt-dlp', 'Downloads videos from links you own']] as const
function Tools({ s }: { s: Settings }) {
  const missing = TOOLS.filter(([k]) => !s.tools[k])
  return (
    <Panel title="Helper programs" icon={Wrench}>
      <ul className="flex flex-col gap-2.5 text-[0.8125rem]">{TOOLS.map(([k, name, about]) => <li key={k} className="flex items-start gap-2.5">{s.tools[k] ? <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-ok" /> : <CircleAlert className="mt-0.5 size-4 shrink-0 text-warn" />}<div className="min-w-0"><p><b className="font-medium">{name}</b> <span className="text-dim">{about}</span></p><p className="truncate font-mono text-2xs text-faint" title={s.tools[k] ?? ''}>{s.tools[k] ?? 'not found'}</p></div></li>)}</ul>
      {missing.length > 0 && <div className="mt-4"><Notice tone="warn">Run setup.bat again to download what is missing. Text, stickers and pictures work without them.</Notice></div>}
    </Panel>
  )
}

function Backups() {
  const b = useApi<{ backups: Backup[]; keep: number }>('/api/backups')
  const [act, busy] = useAct()
  const make = () => void act(async () => (await send('POST', '/api/backups'), b.refetch()), 'The backup is ready')
  const drop = async (x: Backup) => {
    if (await confirm({ title: 'Delete this backup?', body: x.name, yes: 'Delete', bad: true })) await act(async () => (await send('DELETE', `/api/backups/${x.name}`, undefined, { sure: true }), b.refetch()))
  }
  const restore = async (x: Backup) => {
    if (!(await confirm({ title: `Go back to ${when(x.at)}?`, body: 'Settings, groups, memories and history are replaced with that state. The current state is saved as a backup first. The program restarts, which takes a few seconds.', yes: 'Restore', bad: true }))) return
    await act(async () => {
      await send('POST', `/api/backups/${x.name}/restore`, undefined, { sure: true })
      for (let i = 0; i < 60; i++) {
        await new Promise((r) => setTimeout(r, 1000))
        if (await fetch('/health').then((r) => r.ok, () => false) && i > 1) return location.reload()
      }
      throw new Error('The program did not come back. Start it again with start.bat')
    })
  }
  return (
    <Panel title="Backups" icon={Database} hint={b.data && `The newest ${b.data.keep} automatic backups are kept, one per day.`} actions={<Button look="soft" size="sm" icon={Save} busy={busy} onClick={make}>Back up now</Button>}>
      <Load of={b} skeleton={<Skeleton className="h-24" />}>
        {(d) => d.backups.length ? (
          <ul className="divide-y divide-line">{d.backups.map((x) => <li key={x.name} className="flex flex-wrap items-center gap-x-4 gap-y-1 py-2.5 text-[0.8125rem]"><History className="size-4 shrink-0 text-faint" /><div className="min-w-48 grow"><p className="font-medium">{when(x.at)}</p><p className="font-mono text-2xs text-faint">{x.name}</p></div><span className="text-dim tabular-nums">{bytes(x.size)}</span><Button size="sm" icon={RotateCcw} busy={busy} onClick={() => void restore(x)}>Restore</Button><Button look="ghost" size="sm" icon={Trash2} aria-label={`Delete the backup of ${when(x.at)}`} onClick={() => void drop(x)} /></li>)}</ul>
        ) : <p className="py-3 text-[0.8125rem] text-dim">No backup yet. The first automatic one is made during the first day.</p>}
      </Load>
      <p className="mt-3 text-xs text-faint">A backup holds the databases and the key that unlocks your saved credentials, so treat it like a password. Media files are not part of it. Copy the whole data folder if you move to another computer.</p>
    </Panel>
  )
}

function ServerFacts({ s }: { s: Settings }) {
  const now = useNow(60_000)
  const m = useLive((l) => l.metrics)
  const rows: [string, ReactNode][] = [
    ['Version', s.server.version], ['Running for', span(now - s.server.started, 2)], ['Address', `http://${s.server.host === '0.0.0.0' ? 'this-computer' : s.server.host}:${s.server.port}`],
    ['Reachable from', s.server.public ? 'your network' : 'this computer only'], ['Memory used', m ? bytes(m.ram) : '–'], ['Data on disk', m ? bytes(m.disk) : '–'], ['Data folder', <span key="d" className="font-mono text-xs break-all">{s.server.data}</span>],
  ]
  return (
    <Panel title="The program" icon={Server} actions={<div className="flex flex-wrap gap-2"><MainSwitch /><RestartButton /><StopButton /></div>}>
      <dl className="grid gap-x-10 gap-y-3 text-[0.8125rem] sm:grid-cols-2 lg:grid-cols-3">{rows.map(([k, v]) => <div key={k}><dt className="text-xs text-faint">{k}</dt><dd className="font-medium">{v}</dd></div>)}</dl>
      <div className="mt-5 flex flex-wrap gap-2 border-t border-line pt-4"><Button icon={Download} size="sm" onClick={() => { location.href = '/api/events/export?format=txt' }}>Download the log</Button></div>
      <p className="mt-3 text-xs text-faint">Close the whole program with stop.bat or by closing its window. {s.server.public && `Allowed names: ${s.server.allowed_hosts.join(', ') || 'none set'}.`}</p>
    </Panel>
  )
}
