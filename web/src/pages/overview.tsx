import { CalendarClock, Drama, Laugh, Replace, SkipForward, Sticker as StickerIcon } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { useState } from 'react'
import { Link } from 'react-router'
import { C, Spark, TimeChart } from '../charts.tsx'
import { MOOD_NAMES, MainSwitch, RestartButton, STATE, SilentButton, StopButton, moodName, setMood, stateText } from '../control.tsx'
import { useAct, useApi } from '../lib/api.ts'
import { bytes, clock, cx, ms, nf, num, span, when } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import type { Content, Event, Overview, Slot, Sticker } from '../lib/types.ts'
import { Mascot, faceOf } from '../mascot.tsx'
import { Chooser, Countdown, EventRow, SendNow, Stat, Thumb, kindOf, slotTitle, useGroups, useNow } from '../parts.tsx'
import { canReplace, useSlotActions } from '../slots.tsx'
import { Badge, Button, Dialog, Dot, Empty, Load, Meter, Page, Panel, Skeleton, Tip } from '../ui.tsx'

function NextDrop({ slots }: { slots: Slot[] }) {
  const a = useSlotActions()
  const s = slots[0]
  const live = useLive((l) => l.status)
  if (!s)
    return (
      <Panel className="xl:col-span-8">
        <Empty icon={CalendarClock} title="Nothing planned" action={<Link to="/groups" className="text-[0.8125rem] font-medium text-accent2 hover:underline">Look at the groups</Link>}>
          The schedule fills itself as soon as the bot is in a group and there is content to post.
        </Empty>
      </Panel>
    )
  const { icon: I, name } = kindOf(s.kind)
  const held = live && live.state !== 'online'
  return (
    <section aria-label="Next entertainment drop" className="panel overflow-hidden xl:col-span-8">
      <div aria-hidden className="absolute inset-0 bg-[radial-gradient(70%_130%_at_100%_0%,color-mix(in_srgb,var(--accent)_22%,transparent),transparent_70%)]" />
      <div className="relative grid gap-6 p-5 md:grid-cols-[1fr_13rem]">
        <div className="flex min-w-0 flex-col">
          <div className="flex items-center gap-2 text-xs font-medium text-dim">
            <span className="label">Next entertainment drop</span>
            {held && <Badge tone="warn">{live.state === 'silent' || live.state === 'paused' ? 'Waits until the bot is back' : STATE[live.state].text}</Badge>}
          </div>
          <Countdown to={s.due_at} className="mt-2 block text-[clamp(2.75rem,8vw,4.75rem)] leading-none font-semibold tracking-[-0.05em]" />
          <div className="mt-4 flex items-center gap-2.5">
            <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-[color-mix(in_srgb,var(--accent)_18%,transparent)]"><I className="size-4.5 text-accent2" /></span>
            <div className="min-w-0">
              <div className="truncate font-medium">{slotTitle(s) === name ? name : `${name}: ${slotTitle(s)}`}</div>
              <div className="truncate text-xs text-dim">{s.group}, {when(s.due_at)}</div>
            </div>
          </div>
          <div className="mt-5 flex flex-wrap gap-2">
            <Button icon={SkipForward} onClick={() => a.skip(s)}>Skip</Button>
            <Button icon={CalendarClock} onClick={() => a.move(s)}>Reschedule</Button>
            {canReplace(s) && <Button icon={Replace} onClick={() => a.swap(s)}>Replace</Button>}
            <Button look="ghost" onClick={() => void a.fire(s)}>Send now</Button>
          </div>
        </div>
        <AnimatePresence mode="popLayout">
          <motion.div key={`${s.id}-${s.content_id}`} initial={{ opacity: 0, scale: 0.94 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0 }} className="hidden md:block">
            {s.content ? <Thumb item={s.content} className="aspect-square w-full rounded-xl border border-line" /> : <div className="grid aspect-square w-full place-items-center rounded-xl border border-dashed border-edge p-4 text-center text-xs text-dim">{s.kind === 'rare' ? 'Written in the moment, so there is no preview.' : 'Chosen when the time comes.'}</div>}
          </motion.div>
        </AnimatePresence>
      </div>
      {slots.length > 1 && (
        <ol className="relative flex gap-px overflow-x-auto border-t border-line bg-line [scrollbar-width:none]">
          {slots.slice(1, 5).map((x) => {
            const K = kindOf(x.kind).icon
            return (
              <li key={x.id} className="flex min-w-48 grow basis-0 items-center gap-2.5 bg-[color-mix(in_srgb,var(--surface)_94%,transparent)] py-2.5 pr-1 pl-4">
                <K className="size-3.5 shrink-0 text-faint" />
                <div className="min-w-0 grow">
                  <div className="truncate text-xs font-medium">{slotTitle(x)}</div>
                  <div className="truncate text-2xs text-faint tabular-nums">{when(x.due_at)}, {x.group}</div>
                </div>
                {a.menu(x)}
              </li>
            )
          })}
        </ol>
      )}
      {a.dialogs}
    </section>
  )
}

function Presence({ o }: { o: Overview }) {
  const s = useLive((l) => l.status) ?? o.status
  const t = useNow()
  const model = typeof o.model === 'string' ? o.model : (o.model?.model ?? 'none')
  const [mood, pickMood] = useState(false)
  const [act] = useAct()
  return (
    <Panel className="overflow-hidden xl:col-span-4" flush>
      <div className="flex h-full flex-col">
        <div className="relative flex items-end gap-1 overflow-hidden px-4 pt-3">
          <Mascot mood={faceOf(s)} className="h-32 w-32 shrink-0" />
          <div className="min-w-0 pb-4">
            <div className="flex items-center gap-2">
              <Dot tone={STATE[s.state].tone} live={s.state === 'online'} />
              <span className="truncate font-semibold">{stateText(s)}</span>
            </div>
            <p className="mt-0.5 truncate text-xs text-dim">{s.bot ? `@${s.bot.username}` : s.mode === 'demo' ? 'Demo world, no Telegram' : 'Not connected to Telegram'}</p>
          </div>
        </div>
        <dl className="grid grow grid-cols-2 gap-px border-y border-line bg-line text-[0.8125rem]">
          {[
            ['Mood', <button key="m" type="button" onClick={() => pickMood(true)} className="flex items-center gap-1.5 font-medium hover:text-accent2"><Drama className="size-3.5 text-accent2" />{moodName(s.mood)}</button>],
            ['Model', <span key="x" className="block truncate font-medium" title={model}>{model.split('/').pop()}</span>],
            ['Up for', <span key="u" className="font-medium tabular-nums">{span(t - s.started, 2)}</span>],
            ['Groups', <Link key="g" to="/groups" className="font-medium hover:text-accent2">{nf.format(o.groups)}</Link>],
          ].map(([k, v]) => (
            <div key={String(k)} className="min-w-0 bg-[color-mix(in_srgb,var(--surface)_96%,transparent)] px-4 py-2.5">
              <dt className="text-2xs text-faint">{k}</dt>
              <dd className="mt-0.5">{v}</dd>
            </div>
          ))}
        </dl>
        <div className="flex flex-wrap gap-2 p-3">
          <MainSwitch />
          <SilentButton />
        </div>
      </div>
      <Dialog open={mood} onClose={() => pickMood(false)} title="Change the mood" about="For all groups, for the next 6 hours. After that the plan on the Personality page takes over again.">
        <div className="grid grid-cols-3 gap-2 sm:grid-cols-4">
          {MOOD_NAMES.map((m) => (
            <button key={m} type="button" onClick={() => void act(() => setMood(0, m, 6), `The mood is ${moodName(m)}`).then(() => pickMood(false))} className={cx('flex flex-col items-center rounded-xl border p-2 text-xs font-medium transition-colors hover:border-accent', m === s.mood ? 'border-accent bg-hover' : 'border-line text-dim')}>
              <Mascot mood={m} still drawn className="size-16" />
              {moodName(m)}
            </button>
          ))}
        </div>
      </Dialog>
    </Panel>
  )
}

function Numbers({ o }: { o: Overview }) {
  const { metrics, trail } = useLive()
  const m = metrics ?? o.usage
  const t = o.today
  const tiles: [string, string, string?][] = [
    ['Messages sent today', num(t.sent)],
    ['AI responses', num(t.replies), `${num(t.silent)} times it chose silence`],
    ['Memes', num(t.memes)],
    ['Videos', num(t.videos)],
    ['Stickers', num(t.stickers)],
    ['AI requests', num(t.ai_requests), `${num(t.tokens)} tokens${t.estimated ? ', estimated' : ''}`],
    ['Response time', ms(t.latency_ms), 'average today'],
  ]
  const quota = o.quota.filter((q) => q.max_requests || q.max_tokens)
  return (
    <Panel flush>
      <div className="grid grid-cols-2 gap-x-6 gap-y-5 p-5 sm:grid-cols-4 lg:grid-cols-7">
        {tiles.map(([l, v, n]) => (
          <Stat key={l} label={l} value={v} note={n} />
        ))}
      </div>
      <div className="grid gap-x-8 gap-y-5 border-t border-line p-5 sm:grid-cols-2 lg:grid-cols-4">
        <Stat label="CPU" value={`${m.cpu.toFixed(m.cpu < 10 ? 1 : 0)}%`} note="of this computer">
          <Spark values={trail.map((x) => x.cpu)} className="mt-2 h-7 w-full" />
        </Stat>
        <Stat label="Memory" value={bytes(m.ram)} note={`of ${bytes(m.ram_total)}`}>
          <Spark values={trail.map((x) => x.ram)} color="var(--c5)" className="mt-2 h-7 w-full" />
        </Stat>
        <Stat label="Storage" value={bytes(m.disk)} note={`${bytes(m.disk_free)} free on the drive`} />
        <div className="min-w-0">
          <div className="text-xs text-dim">Free AI quota today</div>
          {quota.length ? (
            quota.slice(0, 3).map((q) => {
              const [n, of, unit] = q.max_tokens ? [q.tokens, q.max_tokens, 'tokens'] : [q.requests, q.max_requests!, 'requests']
              return (
                <div key={q.label} className="mt-2">
                  <div className="mb-1 flex justify-between gap-2 text-xs"><span className="truncate">{q.label}</span><span className="text-dim tabular-nums">{num(n)} / {num(of)} {unit}</span></div>
                  <Meter value={n} max={of} label={`${q.label} quota`} />
                </div>
              )
            })
          ) : (
            <p className="mt-1 text-[0.8125rem] text-faint">No provider with a known limit yet. <Link to="/providers" className="text-accent2 hover:underline">Add one</Link></p>
          )}
        </div>
      </div>
    </Panel>
  )
}

function Quick() {
  const [choose, setChoose] = useState<'meme' | 'sticker' | null>(null)
  const [item, setItem] = useState<{ sticker?: Sticker; content?: Content } | null>(null)
  return (
    <Panel title="Quick controls" hint="Anything other people will see asks for a yes first.">
      <div className="flex flex-wrap gap-2">
        <Button icon={Laugh} onClick={() => setChoose('meme')}>Send a meme</Button>
        <Button icon={StickerIcon} onClick={() => setChoose('sticker')}>Send a sticker</Button>
        <RestartButton />
        <StopButton />
      </div>
      <Chooser what={choose ?? 'meme'} open={!!choose} onClose={() => setChoose(null)} onPick={(x) => (setChoose(null), setItem(x))} />
      <SendNow item={item} onClose={() => setItem(null)} />
    </Panel>
  )
}

export default function OverviewPage() {
  const o = useApi<Overview>('/api/overview', 60_000)
  const past = useApi<{ events: Event[] }>('/api/events?limit=14&level=info,success,warning,error')
  const live = useLive((l) => l.events)
  const names = Object.fromEntries((useGroups().data ?? []).map((g) => [g.id, g.title]))
  const events = [...live, ...(past.data?.events ?? [])].filter((e, i, a) => e.level !== 'debug' && a.findIndex((x) => x.key === e.key) === i).slice(0, 9)
  return (
    <Page title={greet(o.data?.profile?.name)} about="What the frog is up to right now.">
      <Load of={o} skeleton={<div className="grid gap-5 xl:grid-cols-12"><Skeleton className="h-72 xl:col-span-8" /><Skeleton className="h-72 xl:col-span-4" /><Skeleton className="h-56 xl:col-span-12" /></div>}>
        {(o) => (
          <>
            <div className="grid gap-5 xl:grid-cols-12">
              <NextDrop slots={o.next} />
              <Presence o={o} />
            </div>
            <Numbers o={o} />
            <div className="grid gap-5 xl:grid-cols-12">
              <Panel className="xl:col-span-5" title="Live activity" actions={<Link to="/live" className="text-xs font-medium text-accent2 hover:underline">See everything</Link>}>
                {events.length ? (
                  <ol aria-live="polite">
                    <AnimatePresence initial={false}>
                      {events.map((e, i) => (
                        <motion.div key={e.key} layout initial={{ opacity: 0, x: -12 }} animate={{ opacity: 1, x: 0 }} transition={{ type: 'spring', stiffness: 420, damping: 38 }}>
                          <EventRow e={e} group={e.group ? names[e.group] : undefined} last={i === events.length - 1} />
                        </motion.div>
                      ))}
                    </AnimatePresence>
                  </ol>
                ) : (
                  <p className="py-10 text-center text-[0.8125rem] text-dim">Quiet so far.</p>
                )}
              </Panel>
              <div className="flex min-w-0 flex-col gap-5 xl:col-span-7">
                <Panel title="Last 24 hours" hint={<Tip text="Counted per hour. The text of the messages is not used here."><span>Group messages next to what the bot sent</span></Tip>}>
                  <TimeChart data={o.activity} kind="bar" height={214} series={[{ key: 'group', name: 'Group messages', color: C.chat }, { key: 'bot', name: 'Sent by the bot', color: C.bot }]} tick={(t) => clock(t)} head={(t) => when(t)} empty="No messages in the last 24 hours." />
                </Panel>
                <Quick />
              </div>
            </div>
          </>
        )}
      </Load>
    </Page>
  )
}
function greet(name?: string) {
  const h = new Date().getHours()
  return `${h < 5 ? 'Still awake' : h < 12 ? 'Good morning' : h < 18 ? 'Good afternoon' : 'Good evening'}${name ? `, ${name}` : ''}`
}
