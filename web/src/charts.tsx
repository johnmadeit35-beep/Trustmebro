import { type ReactNode, useState } from 'react'
import { Area, AreaChart, Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts'
import { cx, num } from './lib/format.ts'
import { Segmented } from './ui.tsx'
import { ChartArea, Table2 } from 'lucide-react'

/** A color belongs to a thing, not to its place in the list, so hiding one series never repaints the others. */
export type Series = { key: string; name: string; color: string }
export const C = { bot: 'var(--c1)', chat: 'var(--c2)', ai: 'var(--c5)', bad: 'var(--c3)', extra: 'var(--c4)', six: 'var(--c6)' }
type Row = Record<string, number | string | null>

const axis = { stroke: 'var(--line)', tick: { fill: 'var(--faint)', fontSize: 11 }, tickLine: false as const }

function Hint({ active, payload, label, series, format, head }: { active?: boolean; payload?: readonly { payload?: Row }[]; label?: number | string; series: Series[]; format: (v: number) => string; head: (l: number | string) => string }) {
  const row = payload?.[0]?.payload
  if (!active || !row) return null
  return (
    <div className="float rounded-lg px-3 py-2 text-xs">
      <div className="mb-1 font-medium text-dim">{head(label ?? '')}</div>
      {series.map((s) => (
        <div key={s.key} className="flex items-center gap-2 py-px">
          <span className="h-0.5 w-3 rounded" style={{ background: s.color }} />
          <span className="font-semibold tabular-nums">{row[s.key] == null ? '–' : format(Number(row[s.key]))}</span>
          <span className="text-dim">{s.name}</span>
        </div>
      ))}
    </div>
  )
}
export function Legend({ series, off, toggle }: { series: Series[]; off?: Set<string>; toggle?: (k: string) => void }) {
  if (series.length < 2) return null
  return (
    <div className="flex flex-wrap gap-x-4 gap-y-1">
      {series.map((s) => {
        const hidden = off?.has(s.key)
        return (
          <button key={s.key} type="button" disabled={!toggle} aria-pressed={!hidden} onClick={() => toggle?.(s.key)} className={cx('flex items-center gap-1.5 text-xs text-dim enabled:hover:text-text', hidden && 'line-through opacity-50')}>
            <span className="size-2 rounded-[3px]" style={{ background: s.color }} />
            {s.name}
          </button>
        )
      })}
    </div>
  )
}

/** One time chart: areas or columns, legend that hides series, tooltip, and the same numbers as a table. */
export function TimeChart({ data, series, kind = 'area', height = 220, stacked, format = num, x = 'at', tick, head, empty }: { data: Row[]; series: Series[]; kind?: 'area' | 'bar'; height?: number; stacked?: boolean; format?: (v: number) => string; x?: string; tick: (v: number) => string; head?: (v: number) => string; empty?: ReactNode }) {
  const [off, setOff] = useState(new Set<string>())
  const [view, setView] = useState<'chart' | 'table'>('chart')
  const shown = series.filter((s) => !off.has(s.key))
  const toggle = (k: string) =>
    setOff((o) => {
      const n = new Set(o)
      if (!n.delete(k) && shown.length > 1) n.add(k)
      return n
    })
  if (!data.some((r) => series.some((s) => Number(r[s.key]) > 0))) return <div className="grid place-items-center text-[0.8125rem] text-dim" style={{ height }}>{empty ?? 'Nothing happened in this period.'}</div>
  const common = { data, margin: { top: 8, right: 8, bottom: 0, left: 0 } }
  const parts = [
    <CartesianGrid key="g" vertical={false} stroke="var(--line)" />,
    <XAxis key="x" dataKey={x} {...axis} tickFormatter={tick} minTickGap={36} axisLine={{ stroke: 'var(--line)' }} />,
    <YAxis key="y" {...axis} axisLine={false} width="auto" tickFormatter={(v: number) => format(v)} allowDecimals={false} />,
    <Tooltip key="t" cursor={kind === 'bar' ? { fill: 'var(--hover)' } : { stroke: 'var(--edge)' }} content={(p) => <Hint active={p.active} payload={p.payload as never} label={p.label as number} series={shown} format={format} head={(l) => (head ?? tick)(Number(l))} />} />,
  ]
  return (
    <div>
      <div className="mb-2 flex min-h-6 items-center justify-between gap-3">
        <Legend series={series} off={off} toggle={toggle} />
        <Segmented size="sm" className="ml-auto" label="Show as" value={view} onChange={setView} options={[{ value: 'chart', label: '', hint: 'Chart', icon: ChartArea }, { value: 'table', label: '', hint: 'Table', icon: Table2 }]} />
      </div>
      {view === 'chart' ? (
        <ResponsiveContainer width="100%" height={height}>
          {kind === 'area' ? (
            <AreaChart {...common}>
              {parts}
              {shown.map((s) => (
                <Area key={s.key} type="monotone" dataKey={s.key} name={s.name} stroke={s.color} strokeWidth={2} fill={s.color} fillOpacity={0.1} stackId={stacked ? 'a' : undefined} dot={false} activeDot={{ r: 4, stroke: 'var(--surface)', strokeWidth: 2 }} isAnimationActive={false} connectNulls />
              ))}
            </AreaChart>
          ) : (
            <BarChart {...common} barCategoryGap="22%">
              {parts}
              {shown.map((s, i) => (
                <Bar key={s.key} dataKey={s.key} name={s.name} fill={s.color} maxBarSize={24} stackId={stacked ? 'a' : undefined} stroke={stacked ? 'var(--surface)' : undefined} strokeWidth={stacked ? 1 : 0} radius={!stacked || i === shown.length - 1 ? [4, 4, 0, 0] : 0} isAnimationActive={false} />
              ))}
            </BarChart>
          )}
        </ResponsiveContainer>
      ) : (
        <div className="overflow-auto" style={{ height }}>
          <table className="w-full text-xs tabular-nums">
            <thead className="sticky top-0 bg-surface text-left text-faint">
              <tr>
                <th className="py-1.5 font-medium">Time</th>
                {shown.map((s) => (
                  <th key={s.key} className="py-1.5 text-right font-medium">{s.name}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.map((r) => (
                <tr key={String(r[x])} className="border-t border-line">
                  <td className="py-1 text-dim">{(head ?? tick)(Number(r[x]))}</td>
                  {shown.map((s) => (
                    <td key={s.key} className="py-1 text-right">{r[s.key] == null ? '–' : format(Number(r[s.key]))}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}

/** Ranked bars with the name, the value and an optional note. */
export function Ranks({ rows, color = 'var(--c1)', format = num, max, empty = 'Nothing yet.' }: { rows: { key: string; label: ReactNode; value: number; note?: ReactNode; title?: string }[]; color?: string; format?: (v: number) => string; max?: number; empty?: ReactNode }) {
  if (!rows.length) return <p className="py-6 text-center text-[0.8125rem] text-dim">{empty}</p>
  const top = max ?? Math.max(...rows.map((r) => r.value), 1e-9)
  return (
    <ul className="flex flex-col gap-2.5">
      {rows.map((r) => (
        <li key={r.key} title={r.title}>
          <div className="mb-1 flex items-baseline justify-between gap-3 text-[0.8125rem]">
            <span className="min-w-0 truncate">{r.label}</span>
            <span className="shrink-0 font-medium tabular-nums">
              {format(r.value)}
              {r.note && <span className="ml-1.5 text-xs font-normal text-faint">{r.note}</span>}
            </span>
          </div>
          <div className="h-1.5 rounded-r-[4px] bg-hover">
            <div className="h-full rounded-r-[4px] transition-[width] duration-500" style={{ width: `${Math.max(1, (r.value / top) * 100)}%`, background: color }} />
          </div>
        </li>
      ))}
    </ul>
  )
}

/** A tiny line without axes, for tiles. The tile's number carries the value. */
export function Spark({ values, color = 'var(--accent)', className }: { values: number[]; color?: string; className?: string }) {
  if (values.length < 2) return <div className={className} />
  const [lo, hi] = [Math.min(...values), Math.max(...values)]
  const pts = values.map((v, i) => `${(i / (values.length - 1)) * 100},${28 - ((v - lo) / (hi - lo || 1)) * 24}`)
  return (
    <svg viewBox="0 0 100 30" preserveAspectRatio="none" aria-hidden className={className}>
      <polyline points={`0,30 ${pts.join(' ')} 100,30`} fill={color} opacity={0.12} />
      <polyline points={pts.join(' ')} fill="none" stroke={color} strokeWidth={2} vectorEffect="non-scaling-stroke" strokeLinejoin="round" />
    </svg>
  )
}

/** 24 cells, darker means busier. */
export function Hours({ values, label }: { values: number[]; label: string }) {
  const top = Math.max(...values, 1)
  return (
    <div role="img" aria-label={`${label}: busiest at ${values.indexOf(Math.max(...values))}:00`}>
      <div className="grid grid-cols-[repeat(24,minmax(0,1fr))] gap-0.5">
        {values.map((v, h) => (
          <div key={h} title={`${String(h).padStart(2, '0')}:00, ${num(v)}`} className="h-8 rounded-[3px]" style={{ background: v ? `color-mix(in oklab, var(--c1) ${18 + (v / top) * 82}%, var(--surface))` : 'var(--hover)' }} />
        ))}
      </div>
      <div className="mt-1 flex justify-between text-2xs text-faint tabular-nums">
        {['00', '06', '12', '18', '23'].map((h) => (
          <span key={h}>{h}:00</span>
        ))}
      </div>
    </div>
  )
}
