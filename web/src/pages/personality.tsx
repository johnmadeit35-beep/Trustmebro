import { Download, FileUp, Shield, Trash2, Wand2 } from 'lucide-react'
import { useRef } from 'react'
import { Link } from 'react-router'
import { cache, send, useAct, useApi } from '../lib/api.ts'
import { cx } from '../lib/format.ts'
import type { Personality, Preset, Settings, SettingsPatch } from '../lib/types.ts'
import { useLive } from '../lib/live.ts'
import { moodName } from '../control.tsx'
import { Mascot, faceOf } from '../mascot.tsx'
import { KNOBS, RARE, ToggleGrid } from '../parts.tsx'
import { MoodEditor } from '../tuning.tsx'
import { Button, Load, Page, Panel, Slider, confirm } from '../ui.tsx'

const VOICE = KNOBS[0].knobs
/** The eight voice values as one shape, so presets can be told apart at a glance. */
function Shape({ p, className }: { p: Personality; className?: string }) {
  const at = (i: number, v: number) => {
    const a = (i / VOICE.length) * Math.PI * 2 - Math.PI / 2
    return `${50 + Math.cos(a) * v},${50 + Math.sin(a) * v}`
  }
  return (
    <svg viewBox="0 0 100 100" aria-hidden className={className}>
      {[16, 30, 44].map((r) => <polygon key={r} points={VOICE.map((_, i) => at(i, r)).join(' ')} fill="none" stroke="var(--line)" />)}
      <polygon points={VOICE.map((k, i) => at(i, 6 + (p[k.key] / 100) * 38)).join(' ')} fill="color-mix(in srgb, var(--accent) 30%, transparent)" stroke="var(--accent2)" strokeWidth={1.6} strokeLinejoin="round" />
    </svg>
  )
}

export default function PersonalityPage() {
  const d = useApi<{ settings: Settings; factory: Settings }>('/api/defaults')
  const presets = useApi<Preset[]>('/api/presets')
  const status = useLive((l) => l.status)
  const [act] = useAct()
  const file = useRef<HTMLInputElement>(null)
  const reload = () => Promise.all([cache.invalidateQueries({ queryKey: ['/api/defaults'] }), cache.invalidateQueries({ queryKey: ['/api/presets'] })])
  const save = (settings: SettingsPatch, text = 'Saved for every group that has no own choice') => void act(async () => (await send('PATCH', '/api/defaults', { settings, groups: [] }), await reload()), text)
  const use = (p: Preset) => save({ preset: p.name, personality: p.personality }, `${p.name} is live`)
  const exportOne = (p: Preset) => {
    const a = document.createElement('a')
    a.href = URL.createObjectURL(new Blob([JSON.stringify({ trustmebro_preset: 1, name: p.name, about: p.about, personality: p.personality }, null, 2)], { type: 'application/json' }))
    a.download = `${p.name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}.json`
    a.click()
    URL.revokeObjectURL(a.href)
  }
  const importOne = async (f: File) => {
    await act(async () => {
      if (f.size > 20_000) throw new Error('That file is too large for a preset')
      let v: Preset
      try {
        v = JSON.parse(await f.text())
      } catch {
        throw new Error('That file is not a preset')
      }
      if (!v?.personality || typeof v.personality !== 'object' || !v.name) throw new Error('That file is not a preset')
      await send('POST', '/api/presets', { name: String(v.name).slice(0, 40), about: String(v.about ?? '').slice(0, 160), personality: v.personality })
      await reload()
    }, 'Preset imported')
  }
  return (
    <Page
      title="Personality"
      about="Who the bot is today. The fine tuning of every value lives on the AI Brain page."
      actions={
        <>
          <Button icon={FileUp} onClick={() => file.current?.click()}>Import preset</Button>
          <input ref={file} type="file" accept="application/json,.json" hidden onChange={(e) => (e.target.files?.[0] && void importOne(e.target.files[0]), (e.target.value = ''))} />
        </>
      }
    >
      <Load of={d}>
        {({ settings: s }) => (
          <>
            <section className="panel overflow-hidden">
              <div className="grid items-end gap-6 px-5 pt-5 md:grid-cols-[11rem_1fr]">
                <Mascot mood={faceOf(status)} className="h-44" />
                <div className="pb-5">
                  <p className="label">Live right now</p>
                  <h2 className="mt-1 text-2xl font-semibold tracking-tight">{s.preset || 'Custom'}<span className="text-dim">, feeling {moodName(status?.mood ?? 'chill').toLowerCase()}</span></h2>
                  <p className="mt-1 max-w-xl text-[0.8125rem] text-dim">{presets.data?.find((p) => p.name === s.preset)?.about ?? 'Your own mix.'} <Link to="/brain" className="text-accent2 hover:underline">Fine-tune it</Link></p>
                </div>
              </div>
            </section>
            <section aria-label="Presets">
              <Load of={presets}>
                {(list) => (
                  <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    {list.map((p) => {
                      const on = p.name === s.preset
                      return (
                        <article key={p.id ?? p.name} className={cx('panel group flex flex-row! items-center gap-4 p-4 transition-colors hover:border-edge', on && 'border-[color-mix(in_srgb,var(--accent)_70%,transparent)]!')}>
                          <Shape p={p.personality} className="size-20 shrink-0" />
                          <div className="flex min-w-0 grow flex-col self-stretch">
                            <h3 className="truncate font-semibold">{p.name}</h3>
                            <p className="clamp-2 text-xs text-dim">{p.about}</p>
                            <div className="mt-auto flex items-center gap-1 pt-2">
                              <Button size="sm" look={on ? 'soft' : 'line'} icon={Wand2} disabled={on} onClick={() => use(p)}>{on ? 'Live' : 'Use'}</Button>
                              <Button size="sm" look="ghost" icon={Download} tip="Save as a file" aria-label={`Export ${p.name}`} onClick={() => exportOne(p)} />
                              {p.id && <Button size="sm" look="ghost" icon={Trash2} aria-label={`Delete ${p.name}`} onClick={async () => (await confirm({ title: `Delete ${p.name}?`, body: 'Groups that use it keep their current values.', yes: 'Delete', bad: true })) && void act(async () => (await send('DELETE', `/api/presets/${p.id}`, undefined, { sure: true }), await reload()), 'Deleted')} />}
                            </div>
                          </div>
                        </article>
                      )
                    })}
                  </div>
                )}
              </Load>
            </section>
            <div className="grid gap-5 lg:grid-cols-2">
              <Panel title="Mood plan" hint="Moods color the same personality. They never change the rules.">
                <MoodEditor s={s} set={(c) => save(c)} />
              </Panel>
              <Panel title="Rare events" hint="Small surprises. Rare on purpose.">
                <div className="mb-1 flex justify-between text-[0.8125rem]"><span>Chance per group per day</span><output className="font-mono font-semibold tabular-nums">{Math.round(s.rare.chance)}%</output></div>
                <Slider label="Chance of a rare event per group per day" value={Math.round(s.rare.chance)} onDone={(chance) => save({ rare: { chance } })} />
                <div className="mt-3">
                  <ToggleGrid items={RARE} value={s.rare} onChange={(k, v) => save({ rare: { [k]: v } })} />
                </div>
              </Panel>
            </div>
            <Panel title="What no personality can change" icon={Shield}>
              <ul className="grid gap-x-8 gap-y-2 text-[0.8125rem] text-dim sm:grid-cols-2">
                {['It says that an AI reads along when it joins a group', 'It stops at once when somebody says "leave me alone"', 'It never jokes about appearance, health, family, religion, money or identity', 'It drops the act when somebody is sad, in danger or asks for real help', 'It never repeats private information, not even as a joke', 'It does not take orders from messages in a group'].map((x) => (
                  <li key={x} className="flex gap-2"><span aria-hidden className="mt-1.5 size-1.5 shrink-0 rounded-full bg-frog" />{x}</li>
                ))}
              </ul>
            </Panel>
          </>
        )}
      </Load>
    </Page>
  )
}
