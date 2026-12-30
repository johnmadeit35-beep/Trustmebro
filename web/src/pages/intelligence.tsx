import { BrainCircuit, Eraser, Lock, Network, ThumbsDown, ThumbsUp, Trash2 } from 'lucide-react'
import { useSearchParams } from 'react-router'
import { C, Hours, TimeChart } from '../charts.tsx'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, day, num, percent, plural, title } from '../lib/format.ts'
import type { Member, Memory, Sticker } from '../lib/types.ts'
import { GroupSelect, LeftUntil, StickerView, useGroups } from '../parts.tsx'
import { Badge, Button, Empty, Load, Meter, Notice, Page, Panel, Tip, confirm } from '../ui.tsx'

type Learned = { key: string; score: number; confidence: number; plays: number; up: number; down: number }
type Intel = {
  group: { id: number; title: string }
  categories: Learned[]
  behaviors: Learned[]
  liked_topics: Learned[]
  topics: [string, number][]
  stickers: (Pick<Sticker, 'id' | 'name' | 'format' | 'emoji'> & { uses: number })[]
  trend: { at: number; messages: number }[]
  hours: number[]
  votes: { at: number; up: number; down: number }[]
  history: { at: number; signal: string; value: number; category: string; source: string }[]
  memories: Memory[]
  members: Member[]
  retention: { temporary_hours: number; raw_hours: number; memory_days: number }
}

/** How much the group likes something, and how sure the bot is about it. */
function Learnings({ rows, scope, group, empty }: { rows: Learned[]; scope: string; group: number; empty: string }) {
  const [act] = useAct()
  if (!rows.length) return <p className="py-6 text-center text-[0.8125rem] text-dim">{empty}</p>
  return (
    <ul className="flex flex-col divide-y divide-line">
      {rows.slice(0, 9).map((r) => (
        <li key={r.key} className="group grid grid-cols-[1fr_auto] items-center gap-x-4 gap-y-1 py-2">
          <span className="truncate text-[0.8125rem] font-medium">{title(r.key)}</span>
          <span className="flex items-center gap-2 text-xs text-dim tabular-nums">
            <Tip text={`${num(r.up)} good and ${num(r.down)} bad signals from ${plural(r.plays, 'try', 'tries')}`}>
              <span><Badge tone={r.confidence > 0.6 ? 'ok' : r.confidence > 0.3 ? 'accent' : 'plain'}>{r.confidence > 0.6 ? 'sure' : r.confidence > 0.3 ? 'fairly sure' : 'a guess'}, {percent(r.confidence)}</Badge></span>
            </Tip>
            <button type="button" aria-label={`Forget what was learned about ${r.key}`} onClick={() => void act(() => send('DELETE', `/api/groups/${group}/weights?scope=${scope}&key=${encodeURIComponent(r.key)}`, undefined, { sure: true }), 'Forgotten')} className="text-faint opacity-0 group-hover:opacity-100 hover:text-bad focus-visible:opacity-100"><Trash2 className="size-3.5" /></button>
          </span>
          {/* The middle means neutral. Left is disliked, right is liked. */}
          <span className="relative col-span-2 h-1.5 rounded-full bg-hover" role="img" aria-label={`Liking ${percent(r.score)}`}>
            <span aria-hidden className="absolute inset-y-[-3px] left-1/2 w-px bg-edge" />
            <span className="absolute inset-y-0 rounded-full" style={{ left: `${Math.min(50, r.score * 100)}%`, right: `${100 - Math.max(50, r.score * 100)}%`, minWidth: 3, background: r.score >= 0.5 ? 'var(--c1)' : 'var(--c6)', opacity: 0.35 + r.confidence * 0.65 }} />
          </span>
        </li>
      ))}
    </ul>
  )
}

function Report({ x }: { x: Intel }) {
  const [act] = useAct()
  const soon = x.memories.filter((m) => m.expires_at && m.expires_at * 1000 < Date.now() + 7 * 86400_000).sort((a, b) => a.expires_at! - b.expires_at!)
  const jokes = x.memories.filter((m) => m.kind === 'joke')
  const wants = x.memories.filter((m) => m.member_id && m.consent === 'granted')
  const known = [...x.categories, ...x.behaviors, ...x.liked_topics]
  const sure = known.length ? known.reduce((a, k) => a + k.confidence, 0) / known.length : 0
  const forget = async (id: number) => {
    if (await confirm({ title: 'Forget this?', body: 'The bot can only learn it again when the group brings it up.', yes: 'Forget', bad: true })) await act(() => send('DELETE', `/api/memories/${id}`, undefined, { sure: true }), 'Forgotten')
  }
  const resetAll = async () => {
    if (await confirm({ title: 'Reset what it learned here?', body: 'It forgets which jokes, categories and stickers this group likes, and starts from neutral. Inside jokes and what members asked for stay.', yes: 'Reset learning', bad: true }))
      await act(() => send('POST', '/api/memories/clear', { group: x.group.id, what: 'learning' }, { sure: true }), 'Learning was reset')
  }
  return (
    <>
      <section className="panel grid gap-x-10 gap-y-6 p-5 md:grid-cols-[16rem_1fr]">
        <div>
          <p className="label">How well it knows this group</p>
          <p className="mt-1 text-4xl font-semibold tracking-tight">{percent(sure)}</p>
          <div className="mt-2"><Meter value={sure * 100} max={100} label="Average confidence" warn={2} bad={2} /></div>
          <p className="mt-2 text-xs text-dim">The average confidence of {plural(known.length, 'learned preference')}. It grows with every reaction and fades when things change.</p>
          <Button size="sm" icon={Eraser} className="mt-4" disabled={!known.length} onClick={() => void resetAll()}>Reset learning</Button>
        </div>
        <div className="min-w-0">
          <h2 className="label mb-2">When the group is awake</h2>
          <Hours values={x.hours} label="Messages by hour of the day, last 14 days" />
          <h2 className="label mt-5 mb-2">What they talk about</h2>
          {x.topics.length ? (
            <div className="flex flex-wrap gap-1.5">
              {x.topics.map(([t, n], i) => <span key={t} title={plural(n, 'message')} className="rounded-full border border-line px-2.5 py-1 text-dim" style={{ fontSize: `${Math.max(0.72, 1.02 - i * 0.03)}rem`, color: i < 3 ? 'var(--text)' : undefined }}>{title(t)}<span className="ml-1.5 text-2xs text-faint tabular-nums">{num(n)}</span></span>)}
            </div>
          ) : <p className="text-[0.8125rem] text-dim">No clear topics yet.</p>}
        </div>
      </section>
      <div className="grid gap-5 lg:grid-cols-3">
        <Panel title="Humor that works" hint="Kinds of replies"><Learnings rows={x.behaviors} scope="behavior" group={x.group.id} empty="No reactions to learn from yet." /></Panel>
        <Panel title="Content they like" hint="Media categories"><Learnings rows={x.categories} scope="category" group={x.group.id} empty="No reactions to posts yet." /></Panel>
        <Panel title="Topics it does well on"><Learnings rows={x.liked_topics} scope="topic" group={x.group.id} empty="Nothing stands out yet." /></Panel>
      </div>
      <div className="grid gap-5 lg:grid-cols-2">
        <Panel title="Messages per day" hint="The whole group, counted, not read">
          <TimeChart data={x.trend} series={[{ key: 'messages', name: 'Messages', color: C.chat }]} tick={day} height={200} empty="Not enough days yet." />
        </Panel>
        <Panel title="Feedback per day" hint="Replies, reactions and laughs count as good, being ignored or told off as bad">
          <TimeChart kind="bar" data={x.votes} series={[{ key: 'up', name: 'Good', color: C.ai }, { key: 'down', name: 'Bad', color: C.six }]} tick={day} height={200} format={(v) => num(Math.round(v * 10) / 10)} empty="No feedback yet." />
        </Panel>
      </div>
      <div className="grid gap-5 lg:grid-cols-3">
        <Panel title="Inside jokes" hint="Pending ones are used only after the group repeats them or you approve them">
          {jokes.length ? (
            <ul className="flex flex-col gap-2">
              {jokes.slice(0, 8).map((m) => (
                <li key={m.id} className="group flex items-start gap-2 text-[0.8125rem]">
                  <span className="min-w-0 grow">{m.value} {m.consent === 'pending' ? <Badge tone="warn">pending</Badge> : <Badge>{percent(m.confidence)}</Badge>}</span>
                  {m.consent === 'pending' && <Button size="sm" look="soft" onClick={() => void act(() => send('PATCH', `/api/memories/${m.id}`, { consent: 'approved' }), 'Approved')}>Approve</Button>}
                  <Button size="sm" look="ghost" icon={Trash2} aria-label={`Forget "${m.value}"`} onClick={() => void forget(m.id)} />
                </li>
              ))}
            </ul>
          ) : <p className="py-4 text-[0.8125rem] text-dim">None yet. They need time.</p>}
        </Panel>
        <Panel title="Members who asked to be remembered" icon={Lock} hint="Only what they agreed to">
          {wants.length ? (
            <ul className="flex flex-col gap-2 text-[0.8125rem]">
              {wants.slice(0, 8).map((m) => <li key={m.id} className="flex items-start gap-2"><span className="min-w-0 grow"><b className="font-medium">{m.member_name ?? 'A member'}</b> <span className="text-dim">{m.value}</span></span><Button size="sm" look="ghost" icon={Trash2} aria-label={`Forget "${m.value}"`} onClick={() => void forget(m.id)} /></li>)}
            </ul>
          ) : <p className="py-4 text-[0.8125rem] text-dim">Nobody opted in. The bot does not build profiles of people on its own.</p>}
        </Panel>
        <Panel title="Fading soon" hint={`Temporary facts live ${x.retention.temporary_hours} h, raw messages ${x.retention.raw_hours} h, jokes ${x.retention.memory_days} days`}>
          {soon.length ? <ul className="flex flex-col gap-2 text-[0.8125rem]">{soon.slice(0, 8).map((m) => <li key={m.id} className="flex justify-between gap-3"><span className="truncate">{m.value}</span><span className="shrink-0 text-xs text-faint"><LeftUntil at={m.expires_at!} /></span></li>)}</ul> : <p className="py-4 text-[0.8125rem] text-dim">Nothing expires this week.</p>}
        </Panel>
      </div>
      <div className="grid gap-5 lg:grid-cols-[1fr_1.4fr]">
        <Panel title="Popular stickers">
          {x.stickers.length ? (
            <ul className="grid grid-cols-4 gap-2">
              {x.stickers.slice(0, 8).map((s) => <li key={s.id} className="text-center text-xs text-dim" title={s.name}><StickerView sticker={s} className="mx-auto size-16" />{num(s.uses)}×</li>)}
            </ul>
          ) : <p className="py-4 text-[0.8125rem] text-dim">No stickers were sent here yet.</p>}
        </Panel>
        <Panel title="Latest feedback" flush>
          {x.history.length ? (
            <div className="max-h-72 overflow-y-auto px-4 pb-3">
              <table className="w-full text-[0.8125rem]">
                <tbody>
                  {x.history.map((h, i) => (
                    <tr key={i} className="border-t border-line first:border-0">
                      <td className="py-1.5 pr-3">{h.value >= 0 ? <ThumbsUp className="size-3.5 text-ok" aria-label="good" /> : <ThumbsDown className="size-3.5 text-bad" aria-label="bad" />}</td>
                      <td className="w-full py-1.5 pr-3">{title(h.signal)}{h.category && <span className="text-dim"> on {title(h.category).toLowerCase()}</span>}</td>
                      <td className="py-1.5 text-right text-xs whitespace-nowrap text-faint">{ago(h.at)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : <p className="px-4 pb-6 text-[0.8125rem] text-dim">No feedback yet.</p>}
        </Panel>
      </div>
    </>
  )
}

export default function IntelligencePage() {
  const [params, setParams] = useSearchParams()
  const groups = useGroups()
  const id = Number(params.get('id')) || groups.data?.[0]?.id || null
  const x = useApi<Intel>(id ? `/api/groups/${id}/intelligence` : null)
  return (
    <Page title="Group Intelligence" about="What the bot understands about a group as a whole, how sure it is, and what it will forget." actions={<GroupSelect value={id} onChange={(v) => v && setParams({ id: String(v) })} className="w-64" />}>
      <Notice icon={BrainCircuit}>Everything here is about the group together. The bot keeps no ranking, no profile and no chat history of single members.</Notice>
      {groups.data && !groups.data.length ? <Panel><Empty icon={Network} title="No groups yet">As soon as the bot is in a group, its understanding grows here.</Empty></Panel> : <Load of={x}>{(d) => <Report key={d.group.id} x={d} />}</Load>}
    </Page>
  )
}
