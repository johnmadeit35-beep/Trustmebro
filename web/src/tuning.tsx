import { Clock, Plus, Trash2 } from 'lucide-react'
import { useApi } from './lib/api.ts'
import { cx } from './lib/format.ts'
import type { ContentPage, MoodPlan, Settings, SettingsPatch, Source } from './lib/types.ts'
import { MOOD_NAMES, moodName } from './control.tsx'
import { Mascot } from './mascot.tsx'
import { Button, Chips, Field, Input, NumberInput, Range, Segmented, Select, Slider, Toggle } from './ui.tsx'

/** Every editor below shows one part of a group's settings and reports only what changed. */
export type Edit = { s: Settings; set: (change: SettingsPatch) => void }
const DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
const h = (n: number) => `${Number(n.toFixed(1))} h`

export function TimingEditor({ s, set }: Edit) {
  const zones = useApi<{ zones: string[] }>('/api/settings').data?.zones ?? []
  const types = [
    { on: 'videos', hours: 'video_hours', weight: 'video_weight', name: 'Videos' },
    { on: 'pictures', hours: 'picture_hours', weight: 'picture_weight', name: 'Memes and pictures' },
    { on: 'jokes', hours: 'joke_hours', weight: 'joke_weight', name: 'Jokes' },
  ] as const
  return (
    <div className="flex flex-col gap-6">
      <div>
        <h3 className="label mb-1">How often</h3>
        <p className="mb-3 text-xs text-dim">The wait between two posts of one kind is a new random time in this range, every time.</p>
        <div className="flex flex-col divide-y divide-line">
          {types.map((t) => (
            <div key={t.on} className={cx('grid items-center gap-x-6 gap-y-2 py-3 sm:grid-cols-[11rem_1fr_11rem]', !s[t.on] && 'opacity-55')}>
              <Toggle label={t.name} on={s[t.on]} onChange={(v) => set({ [t.on]: v })} />
              <div>
                <Range labels={[`${t.name}, shortest wait`, `${t.name}, longest wait`]} min={0.5} max={48} value={s[t.hours]} onDone={(v) => set({ [t.hours]: v })} />
                <div className="mt-1 flex justify-between text-xs text-dim tabular-nums"><span>{h(s[t.hours][0])}</span><span>{h(s[t.hours][1])}</span></div>
              </div>
              <div>
                <Slider label={`${t.name}, chance that a planned post is kept`} value={s[t.weight]} onDone={(v) => set({ [t.weight]: v })} />
                <div className="mt-1 text-xs text-dim tabular-nums">{s[t.weight]}% are really sent</div>
              </div>
            </div>
          ))}
        </div>
      </div>
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <Field label="Most posts a day"><NumberInput label="Most posts a day" value={s.max_posts_per_day} min={0} max={48} onDone={(v) => set({ max_posts_per_day: v })} /></Field>
        <Field label="Pause between posts"><NumberInput label="Pause between posts" value={s.min_gap_min} min={0} max={1440} unit="min" onDone={(v) => set({ min_gap_min: v })} /></Field>
        <Field label="Wake the chat after"><NumberInput label="Wake the chat after" value={s.starter_after_hours} min={1} max={336} unit="h quiet" onDone={(v) => set({ starter_after_hours: v })} /></Field>
        <Field label="Time zone"><Select label="Time zone" value={s.timezone} onChange={(v) => set({ timezone: v })} options={[...new Set([s.timezone, ...zones])].map((z) => ({ value: z, label: z.replace('_', ' ') }))} /></Field>
      </div>
      <div className="grid gap-6 lg:grid-cols-2">
        <div>
          <h3 className="label mb-2">Quiet hours</h3>
          <div className="flex items-center gap-2">
            <Input type="time" aria-label="Quiet from" value={s.quiet_from} onChange={(e) => e.target.value && set({ quiet_from: e.target.value })} className="w-32" />
            <span className="text-dim">to</span>
            <Input type="time" aria-label="Quiet until" value={s.quiet_to} onChange={(e) => e.target.value && set({ quiet_to: e.target.value })} className="w-32" />
          </div>
          <p className="mt-2 text-xs text-dim">{s.quiet_from === s.quiet_to ? 'Off. The two times are the same.' : 'Nothing is posted in this time, and the bot does not speak unasked.'}</p>
        </div>
        <div>
          <h3 className="label mb-2">Active days</h3>
          <Chips label="Active days" options={DAYS.map((d, i) => ({ value: String(i), label: d }))} value={s.active_days.flatMap((on, i) => (on ? [String(i)] : []))} onChange={(v) => set({ active_days: DAYS.map((_, i) => v.includes(String(i))) })} />
          <div className="mt-3 flex flex-wrap items-center gap-3">
            <span className="text-xs text-dim">Weekend</span>
            <Segmented size="sm" label="Weekend" value={s.weekend} onChange={(v) => set({ weekend: v })} options={[{ value: 'same', label: 'Same' }, { value: 'relaxed', label: 'Fewer' }, { value: 'more', label: 'More' }, { value: 'off', label: 'Off' }]} />
          </div>
        </div>
      </div>
    </div>
  )
}

export function LimitsEditor({ s, set }: Edit) {
  const n = (label: string, hint: string, key: keyof Settings, unit: string, min = 0, max = 1000, step = 1) => (
    <Field label={label} hint={hint}>
      <NumberInput label={label} value={s[key] as number} min={min} max={max} step={step} unit={unit} onDone={(v) => set({ [key]: v })} />
    </Field>
  )
  return (
    <div className="grid gap-x-6 gap-y-5 sm:grid-cols-2 lg:grid-cols-3">
      {n('Chance to join in', 'Per ordinary message nobody asked it about.', 'reply_chance', '%', 0, 100, 0.5)}
      {n('Chance to roast', 'Per message that invites it.', 'roast_chance', '%', 0, 100, 0.5)}
      {n('Chance of a sticker', 'Per ordinary message.', 'sticker_chance', '%', 0, 100, 0.5)}
      {n('Unasked messages a day', 'Replies to people who talk to it do not count.', 'max_spontaneous_per_day', 'a day', 0, 200)}
      {n('Pause between them', 'The shortest time between two unasked messages.', 'spontaneous_cooldown_min', 'min', 0, 1440)}
      {n('Replies to one person', 'In ten minutes, before it leaves them alone for a bit.', 'direct_limit', 'replies', 1, 60)}
      {n('Roast pause per person', 'Nobody becomes the target of the day.', 'roast_cooldown_hours', 'h', 0, 168)}
      {n('Roast pause per group', 'Between any two roasts.', 'group_roast_cooldown_min', 'min', 0, 1440)}
      {n('Temporary memory', 'How long "today I have an exam" stays known.', 'temp_context_hours', 'h', 1, 336)}
      {n('Raw messages', 'How long recent messages are kept for context, then deleted.', 'raw_retention_hours', 'h', 1, 336)}
    </div>
  )
}
export function DuplicatesEditor({ s, set }: Edit) {
  return (
    <div className="grid gap-x-8 gap-y-4 sm:grid-cols-3">
      {([['image_distance', 'Pictures', 0, 24, 1], ['video_distance', 'Videos', 0, 24, 1]] as const).map(([k, name, min, max, step]) => (
        <div key={k}>
          <div className="mb-1 flex justify-between text-[0.8125rem]"><span className="font-medium">{name}</span><span className="font-mono tabular-nums">{s[k]} of 64</span></div>
          <Slider label={`${name}, how different they may be and still count as the same`} min={min} max={max} step={step} value={s[k]} onDone={(v) => set({ [k]: v })} />
          <p className="mt-1 text-xs text-dim">Higher also catches crops and recompressed copies, but may confuse similar ones.</p>
        </div>
      ))}
      <div>
        <div className="mb-1 flex justify-between text-[0.8125rem]"><span className="font-medium">Jokes and captions</span><span className="font-mono tabular-nums">{Math.round(s.text_similarity * 100)}% alike</span></div>
        <Slider label="Jokes, how alike two may be" min={30} max={100} value={Math.round(s.text_similarity * 100)} onDone={(v) => set({ text_similarity: v / 100 })} />
        <p className="mt-1 text-xs text-dim">Above this, two texts count as the same joke.</p>
      </div>
    </div>
  )
}

export function SourcesEditor({ s, set }: Edit) {
  const sources = useApi<{ sources: Source[] }>('/api/sources').data?.sources.filter((x) => x.enabled) ?? []
  const cats = useApi<ContentPage>('/api/content?limit=1').data?.categories ?? []
  return (
    <div className="flex flex-col gap-6">
      <div>
        <h3 className="label mb-2">Sources</h3>
        <Chips label="Sources" options={sources.map((x) => ({ value: String(x.id), label: x.name }))} value={(s.sources.length ? s.sources : sources.map((x) => x.id)).map(String)} onChange={(v) => v.length && set({ sources: v.length === sources.length ? [] : v.map(Number) })} />
        <p className="mt-2 text-xs text-dim">{s.sources.length ? 'Only the highlighted sources, plus what you upload yourself.' : 'Every enabled source, plus what you upload yourself.'}</p>
      </div>
      <div>
        <h3 className="label mb-2">Categories to leave out</h3>
        <Chips label="Categories to leave out" options={cats.map((c) => ({ value: c.key, label: c.label }))} value={s.blocked_categories} onChange={(v) => set({ blocked_categories: v })} />
      </div>
    </div>
  )
}

export function MoodEditor({ s, set }: Edit) {
  const m = s.mood
  const put = (change: Partial<MoodPlan>) => set({ mood: change as SettingsPatch['mood'] })
  const options = MOOD_NAMES.map((x) => ({ value: x, label: moodName(x) }))
  const pool = m.pool.length ? m.pool : MOOD_NAMES
  return (
    <div>
      <Segmented label="How the mood is chosen" value={m.mode} onChange={(mode) => put({ mode, ...(mode === 'schedule' && !m.slots.length && { slots: [{ from: '08:00', mood: 'chill' }, { from: '12:00', mood: 'sarcastic' }, { from: '18:00', mood: 'chaotic' }, { from: '23:30', mood: 'sleepy' }] }) })} options={[{ value: 'rotate', label: 'Surprise' }, { value: 'schedule', label: 'By time of day' }, { value: 'fixed', label: 'Always the same' }]} />
      <p className="mt-2 mb-4 text-xs text-dim">
        {m.mode === 'rotate' ? 'A new mood every day, picked from the ones below. It stays the same for the whole day.' : m.mode === 'fixed' ? 'One mood, forever.' : 'The mood follows the clock of the group.'}
      </p>
      {m.mode === 'schedule' ? (
        <div className="flex flex-col gap-2">
          {m.slots.map((x, i) => (
            <div key={i} className="flex items-center gap-2">
              <Clock className="size-3.5 text-faint" />
              <Input type="time" aria-label="From" className="w-32" value={x.from} onChange={(e) => e.target.value && put({ slots: m.slots.map((y, j) => (j === i ? { ...y, from: e.target.value } : y)) })} />
              <Select label="Mood" className="w-44" value={x.mood} options={options} onChange={(mood) => put({ slots: m.slots.map((y, j) => (j === i ? { ...y, mood } : y)) })} />
              <Button look="ghost" size="sm" icon={Trash2} aria-label="Remove this time" disabled={m.slots.length < 2} onClick={() => put({ slots: m.slots.filter((_, j) => j !== i) })} />
            </div>
          ))}
          <Button size="sm" icon={Plus} className="self-start" onClick={() => put({ slots: [...m.slots, { from: '15:00', mood: 'chill' }] })}>Add a time</Button>
        </div>
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(5.5rem,1fr))] gap-2">
          {MOOD_NAMES.map((x) => {
            const on = m.mode === 'fixed' ? m.fixed === x : pool.includes(x)
            return (
              <button
                key={x}
                type="button"
                aria-pressed={on}
                onClick={() => {
                  if (m.mode === 'fixed') return put({ fixed: x })
                  const next = on ? pool.filter((y) => y !== x) : [...pool, x]
                  if (next.length) put({ pool: next.length === MOOD_NAMES.length ? [] : next })
                }}
                className={cx('flex flex-col items-center rounded-xl border p-1.5 text-xs font-medium transition-colors hover:border-edge', on ? 'border-[color-mix(in_srgb,var(--accent)_60%,transparent)] bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]' : 'border-line text-faint opacity-60')}
              >
                <Mascot mood={x} still drawn className="size-14" />
                {moodName(x)}
              </button>
            )
          })}
        </div>
      )}
    </div>
  )
}
