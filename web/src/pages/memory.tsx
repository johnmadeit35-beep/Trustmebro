import { CalendarX2, Check, Database, Eraser, Pencil, Plus, ShieldOff, Trash2, UserX } from 'lucide-react'
import { useState } from 'react'
import { query, send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, day, percent, plural, title } from '../lib/format.ts'
import type { Member, Memory } from '../lib/types.ts'
import { Avatar, GroupSelect } from '../parts.tsx'
import { Area, Badge, Button, Dialog, Empty, Field, Load, Menu, Notice, NumberInput, Page, Panel, SearchBox, Segmented, Select, Switch, confirm } from '../ui.tsx'

const KIND: Record<string, { name: string; about: string }> = {
  joke: { name: 'Inside jokes', about: 'Something the group keeps repeating' },
  fact: { name: 'Group facts', about: 'What the group approved or you wrote' },
  preference: { name: 'Member preferences', about: 'Only with the consent of that member' },
  claim: { name: 'Things people said', about: 'Promises and plans, forgotten after a few days' },
  event: { name: 'Temporary', about: 'True for a few days, then gone' },
}
const kindName = (k: string) => KIND[k]?.name ?? title(k)
const CONSENT: Record<string, { text: string; tone: 'ok' | 'warn' | 'plain' | 'accent' }> = {
  approved: { text: 'approved', tone: 'ok' },
  granted: { text: 'member agreed', tone: 'ok' },
  pending: { text: 'waiting for approval', tone: 'warn' },
  temporary: { text: 'temporary', tone: 'accent' },
}

function EditDialog({ m, onClose }: { m: Memory | null; onClose: () => void }) {
  const [value, setValue] = useState(m?.value ?? '')
  const [days, setDays] = useState(m?.expires_at ? Math.max(1, Math.round((m.expires_at * 1000 - Date.now()) / 86400_000)) : 0)
  const [act, busy] = useAct()
  return (
    <Dialog open={!!m} onClose={onClose} title="Correct this memory" about={m && `${kindName(m.kind)} in ${m.group_title}`} footer={<Button look="solid" busy={busy} disabled={!value.trim()} onClick={() => void act(async () => (await send('PATCH', `/api/memories/${m!.id}`, { value, days }), true), 'Saved').then((ok) => ok && onClose())}>Save</Button>}>
      <Field label="What it remembers"><Area value={value} maxLength={300} onChange={(e) => setValue(e.target.value)} /></Field>
      <Field label="Forget it after" hint="0 keeps it until you delete it." className="mt-4 w-44"><NumberInput label="Days until it is forgotten" value={days} min={0} max={3650} unit="days" onDone={setDays} /></Field>
    </Dialog>
  )
}
function AddDialog({ open, onClose, group }: { open: boolean; onClose: () => void; group: number | null }) {
  const [g, setG] = useState(group)
  const [kind, setKind] = useState('joke')
  const [value, setValue] = useState('')
  const [act, busy] = useAct()
  return (
    <Dialog open={open} onClose={onClose} title="Teach it something" about="About the group, not about a person. People decide for themselves what is remembered about them." footer={<Button look="solid" busy={busy} disabled={!g || !value.trim()} onClick={() => void act(async () => (await send('POST', '/api/memories', { group: g, kind, value }), true), 'Remembered').then((ok) => ok && (setValue(''), onClose()))}>Remember</Button>}>
      <div className="flex flex-col gap-4">
        <Field label="Group"><GroupSelect value={g} onChange={setG} /></Field>
        <Segmented label="Kind" value={kind} onChange={setKind} options={[{ value: 'joke', label: 'Inside joke' }, { value: 'fact', label: 'Group fact' }, { value: 'event', label: 'Temporary' }]} />
        <Field label="What should it know?" hint="Passwords, phone numbers and other private details are refused."><Area value={value} maxLength={300} onChange={(e) => setValue(e.target.value)} placeholder="Ahmet has been five minutes away since 2024" /></Field>
      </div>
    </Dialog>
  )
}

function People({ group }: { group: number | null }) {
  const members = useApi<Member[]>(`/api/members${query({ group })}`)
  const [act] = useAct()
  const [q, setQ] = useState('')
  const edit = (m: Member, change: object, done: string) => void act(() => send('PATCH', `/api/members/${m.group_id}/${m.user_id}`, change), done)
  return (
    <Panel title="Members and their choices" hint="You can make the bot more careful with somebody. Only that person can allow more again, by telling the bot." actions={<SearchBox value={q} onChange={setQ} placeholder="Find a member" className="w-52" />}>
      <Load of={members}>
        {(all) => {
          const list = all.filter((m) => m.name.toLowerCase().includes(q.toLowerCase()))
          return list.length ? (
            <div className="overflow-x-auto">
              <table className="w-full min-w-[44rem] text-[0.8125rem]">
                <thead className="text-left text-xs text-faint">
                  <tr>{['Member', 'Contact', 'Roasts', 'Stickers', 'Memory', 'Stored', ''].map((h) => <th key={h} className="py-2 pr-4 font-medium">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {list.map((m) => (
                    <tr key={`${m.group_id}-${m.user_id}`} className="border-t border-line">
                      <td className="py-2 pr-4"><span className="flex items-center gap-2.5"><Avatar name={m.name} className="size-7 text-xs" /><span className="min-w-0"><span className="block truncate font-medium">{m.name}</span><span className="block text-xs text-faint">seen {ago(m.last_seen)}</span></span></span></td>
                      <td className="py-2 pr-4">
                        <Select size="sm" className="w-32" label={`Contact with ${m.name}`} value={m.contact} onChange={(contact) => edit(m, { contact }, 'Saved')} options={[{ value: 'normal', label: 'Normal', disabled: m.contact !== 'normal' }, { value: 'less', label: 'Less', disabled: m.contact === 'none' }, { value: 'none', label: 'Leave alone' }]} />
                      </td>
                      <td className="py-2 pr-4"><Switch small label={`Roasts for ${m.name}`} on={m.roast} disabled={!m.roast} onChange={(roast) => edit(m, { roast }, 'No more roasts for them')} /></td>
                      <td className="py-2 pr-4"><Switch small label={`Stickers for ${m.name}`} on={m.stickers} disabled={!m.stickers} onChange={(stickers) => edit(m, { stickers }, 'No more stickers for them')} /></td>
                      <td className="py-2 pr-4">{m.consent === 'granted' ? <Badge tone="ok">agreed</Badge> : m.consent === 'denied' ? <Badge tone="warn">refused</Badge> : <Badge>not asked</Badge>}</td>
                      <td className="py-2 pr-4 tabular-nums">{m.memories}</td>
                      <td className="py-2 text-right">
                        <Menu
                          trigger={<Button look="ghost" size="sm" aria-label={`More for ${m.name}`}>More</Button>}
                          items={[
                            { label: 'Never remember anything', icon: ShieldOff, disabled: m.consent === 'denied', run: () => edit(m, { consent: 'denied' }, 'Nothing is remembered about them any more') },
                            { label: 'Delete what is stored', icon: UserX, bad: true, run: async () => (await confirm({ title: `Forget ${m.name}?`, body: 'Deletes memories and recent messages of this person. What they asked for, like no roasts, stays.', yes: 'Forget', bad: true })) && void act(() => send('DELETE', `/api/members/${m.group_id}/${m.user_id}`, undefined, { sure: true }), 'Forgotten') },
                          ]}
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : <Empty icon={UserX} title="Nobody here" />
        }}
      </Load>
    </Panel>
  )
}

export default function MemoryPage() {
  const [tab, setTab] = useState<'memories' | 'people'>('memories')
  const [q, setQ] = useState('')
  const [group, setGroup] = useState<number | null>(null)
  const [kind, setKind] = useState('')
  const [consent, setConsent] = useState('')
  const [edit, setEdit] = useState<Memory | null>(null)
  const [add, setAdd] = useState(false)
  const [n, setN] = useState(60)
  const [act] = useAct()
  const list = useApi<{ memories: Memory[]; total: number; pending: number }>(tab === 'memories' ? `/api/memories${query({ q, group, kind, consent, limit: n })}` : null)
  const clear = async (what: 'temporary' | 'learning' | 'memories', text: string, body: string) => {
    if (await confirm({ title: `${text}?`, body, yes: 'Delete', bad: true })) await act(() => send('POST', '/api/memories/clear', { group: group ?? undefined, what }, { sure: true }), 'Done')
  }
  const forget = async (m: Memory) => {
    if (await confirm({ title: 'Forget this?', body: `"${m.value}" is deleted for good.`, yes: 'Forget', bad: true })) await act(() => send('DELETE', `/api/memories/${m.id}`, undefined, { sure: true }), 'Forgotten')
  }
  const where = group ? 'in this group' : 'in every group'
  return (
    <Page
      title="Memory Explorer"
      about="Everything the bot keeps, in plain words. Correct it, let it expire or delete it."
      actions={
        <>
          <Button icon={Plus} onClick={() => setAdd(true)}>Teach it something</Button>
          <Menu
            trigger={<Button icon={Eraser}>Clean up</Button>}
            items={[
              { label: 'Clear temporary context', run: () => void clear('temporary', 'Clear temporary context', `Deletes short-lived facts and recent raw messages ${where}.`) },
              { label: 'Reset what it learned', run: () => void clear('learning', 'Reset the learning', `Likes and dislikes ${where} go back to neutral.`) },
              'line',
              { label: 'Delete all memories', bad: true, run: () => void clear('memories', 'Delete all memories', `Deletes inside jokes, facts and preferences ${where}. Opt-outs of members stay.`) },
            ]}
          />
        </>
      }
    >
      <div className="flex flex-wrap items-center gap-2">
        <Segmented label="Show" value={tab} onChange={setTab} options={[{ value: 'memories', label: 'Memories' }, { value: 'people', label: 'Members' }]} />
        <GroupSelect value={group} onChange={setGroup} all="All groups" className="w-56" />
        {tab === 'memories' && (
          <>
            <Select label="Status" className="w-44" value={consent} onChange={setConsent} options={[{ value: '', label: 'Any status' }, ...Object.entries(CONSENT).map(([value, c]) => ({ value, label: title(c.text) }))]} />
            <SearchBox value={q} onChange={setQ} placeholder="Search memories" className="min-w-52 grow" />
          </>
        )}
      </div>
      {tab === 'people' ? <People group={group} /> : (
        <div className="grid gap-5 lg:grid-cols-[13rem_1fr]">
          <nav aria-label="Kind of memory" className="flex gap-1 overflow-x-auto lg:flex-col">
            {[['', { name: 'Everything', about: '' }] as const, ...Object.entries(KIND)].map(([k, v]) => (
              <button key={k} type="button" aria-pressed={kind === k} onClick={() => setKind(k)} className={cx('shrink-0 rounded-lg px-3 py-2 text-left', kind === k ? 'bg-hover text-text' : 'text-dim hover:text-text')}>
                <span className="block text-[0.8125rem] font-medium">{v.name}</span>
                {v.about && <span className="hidden text-xs text-faint lg:block">{v.about}</span>}
              </button>
            ))}
          </nav>
          <Load of={list}>
            {(d) => (
              <div className="flex min-w-0 flex-col gap-3">
                {d.pending > 0 && !consent && <Notice tone="warn" action={<Button size="sm" onClick={() => setConsent('pending')}>Review</Button>}>{plural(d.pending, 'memory waits', 'memories wait')} for approval. The bot does not use {d.pending === 1 ? 'it' : 'them'} yet.</Notice>}
                {!d.memories.length ? <Panel><Empty icon={Database} title="Nothing remembered">{q || kind || consent || group ? 'No memory fits these filters.' : 'The bot starts with an empty head. Inside jokes appear here when a group repeats them.'}</Empty></Panel> : (
                  <ul className="panel divide-y divide-line">
                    {d.memories.map((m) => (
                      <li key={m.id} className="row-hover flex items-start gap-4 px-4 py-3">
                        <div className="min-w-0 grow">
                          <p className="break-words">{m.value}</p>
                          <p className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-xs text-dim">
                            <Badge tone={CONSENT[m.consent]?.tone}>{CONSENT[m.consent]?.text ?? m.consent}</Badge>
                            <span>{kindName(m.kind)}</span>
                            {m.member_name && <span>about {m.member_name}</span>}
                            <span className="truncate">{m.group_title}</span>
                            <span title={`Learned ${day(m.created_at)}`}>{percent(m.confidence)} sure</span>
                            <span className="flex items-center gap-1"><CalendarX2 className="size-3" />{m.expires_at ? `forgotten ${ago(m.expires_at)}` : 'kept until deleted'}</span>
                          </p>
                        </div>
                        <div className="flex shrink-0">
                          {m.consent === 'pending' && !m.member_id && <Button size="sm" look="soft" icon={Check} onClick={() => void act(() => send('PATCH', `/api/memories/${m.id}`, { consent: 'approved' }), 'Approved')}>Approve</Button>}
                          <Button size="sm" look="ghost" icon={Pencil} aria-label="Correct" onClick={() => setEdit(m)} />
                          <Button size="sm" look="ghost" icon={Trash2} aria-label="Delete" onClick={() => void forget(m)} />
                        </div>
                      </li>
                    ))}
                  </ul>
                )}
                {d.memories.length < d.total && <Button look="ghost" onClick={() => setN(n + 100)}>Show more ({d.total - d.memories.length} left)</Button>}
              </div>
            )}
          </Load>
        </div>
      )}
      <EditDialog key={edit?.id ?? 0} m={edit} onClose={() => setEdit(null)} />
      {add && <AddDialog open onClose={() => setAdd(false)} group={group} />}
    </Page>
  )
}
