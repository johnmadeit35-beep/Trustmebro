import { ArrowDownToLine, Copy, Download, Pause, Play, ScrollText } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { type Filter, LEVELS, useEvents } from '../events.ts'
import { cx, num } from '../lib/format.ts'
import { toast } from '../lib/toast.ts'
import type { Event } from '../lib/types.ts'
import { GroupSelect, LEVEL } from '../parts.tsx'
import { Button, Chips, Empty, Failed, Menu, Page, SearchBox, Select, Skeleton, Tip } from '../ui.tsx'

const stamp = (t: number) => {
  const d = new Date(t * 1000)
  return `${d.toLocaleDateString('sv')} ${d.toLocaleTimeString('en-GB')}`
}
export default function LogsPage() {
  const [q, setQ] = useState('')
  const [kind, setKind] = useState('')
  const [levels, setLevels] = useState<string[]>(LEVELS.filter((l) => l !== 'debug'))
  const [group, setGroup] = useState<number | null>(null)
  const [frozen, setFrozen] = useState(false)
  const [open, setOpen] = useState<string | null>(null)
  const f: Filter = { q, kind, level: levels.length === LEVELS.length ? '' : levels.join(',') || 'none', group }
  const e = useEvents(f, frozen)
  const box = useRef<HTMLDivElement>(null)
  // A terminal reads from top to bottom, so the newest line is last.
  const lines = [...e.events].reverse()
  const newest = e.events[0]?.key
  useEffect(() => {
    if (!frozen && box.current) box.current.scrollTop = box.current.scrollHeight
  }, [newest, frozen])
  const hold = (on: boolean) => (e.freeze(on), setFrozen(on))
  const copy = async (x: Event) => {
    await navigator.clipboard.writeText(`${stamp(x.at)} ${x.level.toUpperCase()} [${x.kind}] ${x.message}`)
    toast.ok('Copied')
  }
  return (
    <Page
      wide
      title="System Logs"
      about="The raw record for finding problems. Tokens, keys and passwords are removed before a line is written, and messages from groups are not stored here."
      actions={<Menu trigger={<Button icon={Download}>Export</Button>} items={['json', 'csv', 'txt'].map((x) => ({ label: x.toUpperCase(), run: () => location.assign(e.exportAs(x)) }))} />}
    >
      <div className="panel flex flex-col overflow-hidden">
        <div className="flex flex-wrap items-center gap-2 border-b border-line p-3">
          <SearchBox value={q} onChange={setQ} placeholder="Search the log" className="min-w-56 grow" />
          <Select label="Kind" className="w-40" value={kind} onChange={setKind} options={[{ value: '', label: 'All kinds' }, ...e.kinds.map((k) => ({ value: k, label: k }))]} />
          <GroupSelect value={group} onChange={setGroup} all="All groups" className="w-48" />
          <Chips label="Severity" value={levels} onChange={setLevels} options={LEVELS.map((l) => ({ value: l, label: l }))} />
          <Tip text="Stops the scrolling. New lines are kept and counted."><span><Button icon={frozen ? Play : Pause} look={frozen ? 'soft' : 'line'} onClick={() => hold(!frozen)}>{frozen ? `Continue${e.waiting ? ` (${num(e.waiting)})` : ''}` : 'Pause scrolling'}</Button></span></Tip>
        </div>
        <div
          ref={box}
          tabIndex={0}
          aria-label="Log lines"
          onWheel={(ev) => ev.deltaY < 0 && !frozen && box.current && box.current.scrollHeight > box.current.clientHeight && hold(true)}
          className="h-[max(24rem,calc(100dvh-21rem))] overflow-auto bg-[color-mix(in_srgb,var(--bg)_70%,transparent)] font-mono text-xs leading-relaxed"
        >
          {e.error ? <Failed error={e.error} /> : e.loading ? <Skeleton className="m-3 h-72" /> : !lines.length ? <Empty icon={ScrollText} title="No lines">Nothing fits these filters.</Empty> : (
            <table className="w-full border-collapse">
              <caption className="sr-only">Log lines, oldest first</caption>
              <tbody>
                <tr>
                  <td colSpan={4} className="p-2 text-center font-sans">{!e.end && <Button size="sm" look="ghost" onClick={() => void e.loadMore()}>Load older lines</Button>}</td>
                </tr>
                {lines.map((x) => {
                  const more = x.data && Object.keys(x.data).length > 0
                  return [
                    <tr key={x.key} onClick={() => more && setOpen(open === x.key ? null : x.key)} className={cx('group align-top hover:bg-hover max-sm:flex max-sm:flex-wrap max-sm:pb-1', more && 'cursor-pointer', x.level === 'error' && 'bg-[color-mix(in_srgb,var(--bad)_7%,transparent)]')}>
                      <td className="py-0.5 pr-3 pl-4 whitespace-nowrap text-faint">{stamp(x.at)}</td>
                      <td className={cx('py-0.5 pr-3 font-semibold whitespace-nowrap uppercase', LEVEL[x.level].text)}>{x.level.slice(0, 4)}</td>
                      <td className="py-0.5 pr-3 whitespace-nowrap text-dim">[{x.kind}]</td>
                      <td className="relative w-full py-0.5 pr-10 break-words max-sm:pl-4">
                        {x.message}
                        <button type="button" aria-label="Copy this line" onClick={(ev) => (ev.stopPropagation(), void copy(x))} className="absolute top-0.5 right-3 text-faint opacity-0 group-hover:opacity-100 hover:text-text focus-visible:opacity-100"><Copy className="size-3.5" /></button>
                      </td>
                    </tr>,
                    open === x.key && (
                      <tr key={`${x.key}-d`}>
                        <td />
                        <td colSpan={3} className="pr-4 pb-2"><pre className="overflow-x-auto rounded-lg border border-line bg-surface p-3 text-2xs text-dim">{JSON.stringify(x.data, null, 2)}</pre></td>
                      </tr>
                    ),
                  ]
                })}
              </tbody>
            </table>
          )}
        </div>
        <div className="flex items-center justify-between border-t border-line px-4 py-2 text-xs text-dim">
          <span>{num(lines.length)} lines, times in your local zone</span>
          <button type="button" onClick={() => (hold(false), box.current && (box.current.scrollTop = box.current.scrollHeight))} className="flex items-center gap-1.5 hover:text-text"><ArrowDownToLine className="size-3.5" />Newest</button>
        </div>
      </div>
    </Page>
  )
}
