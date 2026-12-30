import { Download, Pause, Play, Radio } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { useState } from 'react'
import { LEVELS, useEvents } from '../events.ts'
import { cx, day, num, title } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import { EVENT, EventRow, GroupSelect, useGroups } from '../parts.tsx'
import { Button, Dot, Empty, Failed, Menu, Page, Panel, SearchBox, Skeleton } from '../ui.tsx'

export default function ActivityPage() {
  const [q, setQ] = useState('')
  const [kind, setKind] = useState('')
  const [group, setGroup] = useState<number | null>(null)
  const [frozen, setFrozen] = useState(false)
  const connected = useLive((l) => l.connected)
  const e = useEvents({ q, kind, level: LEVELS.filter((l) => l !== 'debug').join(','), group }, frozen)
  const names = Object.fromEntries((useGroups().data ?? []).map((g) => [g.id, g.title]))
  const days = Object.entries(Object.groupBy(e.events, (x) => day(x.at)))
  const counts = Object.groupBy(e.events, (x) => x.kind)
  const hold = (on: boolean) => (e.freeze(on), setFrozen(on))
  return (
    <Page
      title="Live Activity"
      about="Everything the bot decides, sends and skips, the moment it happens. Group messages themselves are never written here."
      actions={
        <>
          <span className="mr-1 flex items-center gap-2 text-xs text-dim"><Dot tone={frozen ? 'warn' : connected ? 'ok' : 'bad'} live={connected && !frozen} />{frozen ? 'Held' : connected ? 'Streaming' : 'Disconnected'}</span>
          <Button icon={frozen ? Play : Pause} look={frozen ? 'soft' : 'line'} onClick={() => hold(!frozen)}>{frozen ? `Continue${e.waiting ? ` (${num(e.waiting)} new)` : ''}` : 'Pause'}</Button>
          <Menu trigger={<Button icon={Download}>Export</Button>} items={['json', 'csv', 'txt'].map((f) => ({ label: f.toUpperCase(), run: () => location.assign(e.exportAs(f)) }))} />
        </>
      }
    >
      <div className="grid gap-5 lg:grid-cols-[13rem_1fr]">
        <nav aria-label="Kind of event" className="flex gap-1 overflow-x-auto lg:flex-col">
          {[['', 'Everything', Radio] as const, ...Object.entries(EVENT).filter(([k]) => e.kinds.includes(k) || counts[k]).map(([k, v]) => [k, v.name, v.icon] as const)].map(([k, name, I]) => (
            <button key={k} type="button" aria-pressed={kind === k} onClick={() => setKind(k)} className={cx('flex h-9 shrink-0 items-center gap-2.5 rounded-lg px-3 text-[0.8125rem] font-medium', kind === k ? 'bg-hover text-text' : 'text-dim hover:text-text')}>
              <I className={cx('size-3.5', kind === k ? 'text-accent2' : 'text-faint')} />
              <span className="grow text-left">{name}</span>
            </button>
          ))}
        </nav>
        <Panel>
          <div className="mb-4 flex flex-wrap gap-2">
            <SearchBox value={q} onChange={setQ} placeholder="Search events" className="min-w-52 grow" />
            <GroupSelect value={group} onChange={setGroup} all="All groups" className="w-52" />
          </div>
          {e.error ? <Failed error={e.error} /> : e.loading ? <Skeleton className="h-96" /> : !days.length ? (
            <Empty icon={Radio} title="Nothing here">{q || kind || group ? 'No event fits these filters.' : 'Events appear here as soon as something happens.'}</Empty>
          ) : (
            <>
              {days.map(([d, list]) => (
                <section key={d}>
                  <h2 className="label sticky top-14 z-10 -mx-1 mb-3 bg-[color-mix(in_srgb,var(--surface)_96%,transparent)] px-1 py-1.5">{d}</h2>
                  <ol>
                    <AnimatePresence initial={false}>
                      {list!.map((x, i) => (
                        <motion.div key={x.key} layout="position" initial={{ opacity: 0, x: -14 }} animate={{ opacity: 1, x: 0 }} transition={{ type: 'spring', stiffness: 420, damping: 38 }}>
                          <EventRow e={x} group={x.group ? (names[x.group] ?? title('a group it left')) : undefined} last={i === list!.length - 1} />
                        </motion.div>
                      ))}
                    </AnimatePresence>
                  </ol>
                </section>
              ))}
              {!e.end && <Button className="w-full" look="ghost" onClick={() => void e.loadMore()}>Load older events</Button>}
            </>
          )}
        </Panel>
      </div>
    </Page>
  )
}
