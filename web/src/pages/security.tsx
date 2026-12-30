import { Fingerprint, KeyRound, Laptop, LogOut, MonitorSmartphone, ScrollText, ShieldAlert, ShieldCheck, X } from 'lucide-react'
import { useState } from 'react'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, when } from '../lib/format.ts'
import { signOut } from '../shell.tsx'
import { Badge, Button, Field, Input, Load, Notice, Page, Panel, Skeleton, confirm } from '../ui.tsx'

type Data = {
  sessions: { id: number; created_at: number; seen_at: number; expires_at: number; agent: string; ip: string; current: boolean }[]
  events: { at: number; level: string; message: string }[]
  facts: { local_only: boolean; host: string; port: number; allowed_hosts: string[]; key_file: boolean }
}
const device = (a: string) => {
  const b = /Edg\//.test(a) ? 'Edge' : /OPR\//.test(a) ? 'Opera' : /Firefox\//.test(a) ? 'Firefox' : /Chrome\//.test(a) ? 'Chrome' : /Safari\//.test(a) ? 'Safari' : 'Unknown browser'
  const o = /Windows/.test(a) ? 'Windows' : /Android/.test(a) ? 'Android' : /iPhone|iPad/.test(a) ? 'iOS' : /Mac OS/.test(a) ? 'macOS' : /Linux/.test(a) ? 'Linux' : 'unknown system'
  return `${b} on ${o}`
}
const DOT: Record<string, string> = { success: 'bg-ok', warning: 'bg-warn', error: 'bg-bad', info: 'bg-accent' }
const PROTECTIONS = [
  ['Chat is never an instruction', 'Everything people write, and every picture and file, is handed to the AI as untrusted text. It cannot change settings, read keys or run anything.'],
  ['Keys stay here', 'The bot token and the API keys are encrypted on this computer. The browser only gets the last characters, and logs are cleaned of them.'],
  ['Groups stay apart', 'Memories, jokes and statistics of one group are never used in another one.'],
  ['Downloads are checked', 'Addresses inside your own network are blocked, redirects are followed carefully, and files are judged by their content, not by their name.'],
  ['One owner', 'There is no registration. Wrong passwords are slowed down and then locked out for a while.'],
  ['Deleting asks first', 'The program itself refuses destructive requests without a confirmation, not only this page.'],
]

export default function SecurityPage() {
  const d = useApi<Data>('/api/security')
  const [act, busy] = useAct()
  const end = async (id?: number) => {
    if (!(await confirm({ title: id ? 'Sign this browser out?' : 'Sign out all other browsers?', yes: 'Sign out', bad: true }))) return
    await act(async () => (await send('DELETE', id ? `/api/security/sessions/${id}` : '/api/security/sessions', undefined, { sure: true }), d.refetch()), 'Signed out')
  }
  return (
    <Page title="Security" about="Who can get in, and what protects the bot." actions={<Button icon={LogOut} onClick={() => void signOut()}>Sign out</Button>}>
      <Load of={d} skeleton={<Skeleton className="h-96" />}>
        {(d) => (
          <>
            {d.facts.local_only ? <Notice tone="ok" icon={ShieldCheck}>The dashboard only answers on this computer ({d.facts.host}:{d.facts.port}). Nobody else in your network can open it.</Notice>
              : <Notice tone="warn" icon={ShieldAlert}>The dashboard can be reached from your network ({d.facts.host}:{d.facts.port}). Put HTTPS in front of it and use a long password. {d.facts.allowed_hosts.length ? `Allowed names: ${d.facts.allowed_hosts.join(', ')}.` : ''}</Notice>}
            <div className="grid items-start gap-5 lg:grid-cols-2">
              <Password />
              <Panel title="Signed-in browsers" icon={MonitorSmartphone} hint="A session ends by itself after a while without use." actions={d.sessions.length > 1 && <Button size="sm" busy={busy} onClick={() => void end()}>Sign out others</Button>}>
                <ul className="divide-y divide-line">
                  {d.sessions.map((s) => (
                    <li key={s.id} className="flex items-center gap-3 py-2.5 text-[0.8125rem] first:pt-0 last:pb-0">
                      <Laptop className="size-4 shrink-0 text-faint" />
                      <div className="min-w-0 grow"><p className="flex items-center gap-2 font-medium">{device(s.agent)}{s.current && <Badge tone="accent">This one</Badge>}</p><p className="text-xs text-dim">{s.ip}, active {ago(s.seen_at)}, ends {ago(s.expires_at)}</p></div>
                      {!s.current && <Button look="ghost" size="sm" icon={X} aria-label={`Sign out ${device(s.agent)}`} onClick={() => void end(s.id)} />}
                    </li>
                  ))}
                </ul>
              </Panel>
            </div>
            <Panel title="What protects the bot" icon={Fingerprint}>
              <ul className="grid gap-x-10 gap-y-4 text-[0.8125rem] md:grid-cols-2 xl:grid-cols-3">{PROTECTIONS.map(([t, a]) => <li key={t} className="flex gap-3"><ShieldCheck className="mt-0.5 size-4 shrink-0 text-ok" /><div><p className="font-medium">{t}</p><p className="text-dim">{a}</p></div></li>)}</ul>
            </Panel>
            <Panel title="Security events" icon={ScrollText} hint="Newest first">
              {d.events.length ? <ul className="flex flex-col gap-2 text-[0.8125rem]">{d.events.map((e, i) => <li key={i} className="flex items-baseline gap-3"><span className={cx('mt-1.5 size-1.5 shrink-0 self-start rounded-full', DOT[e.level] ?? 'bg-faint')} /><span className="grow">{e.message}</span><time className="shrink-0 text-xs text-faint" dateTime={new Date(e.at * 1000).toISOString()}>{when(e.at)}</time></li>)}</ul> : <p className="text-[0.8125rem] text-dim">Quiet so far.</p>}
            </Panel>
          </>
        )}
      </Load>
    </Page>
  )
}

function Password() {
  const [v, setV] = useState({ old: '', a: '', b: '' })
  const [act, busy] = useAct()
  const short = v.a.length > 0 && v.a.length < 10
  const differs = v.b.length > 0 && v.a !== v.b
  const save = () => void act(async () => (await send('POST', '/api/security/password', { old: v.old, new: v.a }), setV({ old: '', a: '', b: '' })), 'Password changed. Other browsers were signed out')
  return (
    <Panel title="Change the password" icon={KeyRound}>
      <form className="flex flex-col gap-4" onSubmit={(e) => (e.preventDefault(), save())}>
        <Field label="Old password"><Input type="password" autoComplete="current-password" value={v.old} onChange={(e) => setV({ ...v, old: e.target.value })} /></Field>
        <Field label="New password" hint="At least 10 characters. A short sentence is easy to remember and hard to guess." error={short ? 'A little longer, please' : undefined}><Input type="password" autoComplete="new-password" value={v.a} onChange={(e) => setV({ ...v, a: e.target.value })} /></Field>
        <Field label="Again" error={differs ? 'The two are different' : undefined}><Input type="password" autoComplete="new-password" value={v.b} onChange={(e) => setV({ ...v, b: e.target.value })} /></Field>
        <Button type="submit" look="solid" className="self-start" busy={busy} disabled={!v.old || v.a.length < 10 || v.a !== v.b}>Change password</Button>
      </form>
    </Panel>
  )
}
