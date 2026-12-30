import { Bell, Bot, Brain, CalendarClock, CircleSlash, Clapperboard, Cog, Film, ImageIcon, Laugh, MemoryStick, Plug, Radio, Shield, Sparkles, Sticker as StickerIcon, Text, Users, Workflow, type LucideIcon, ImagePlay } from 'lucide-react'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { useApi, send, useAct } from './lib/api.ts'
import { ago, clock, countdown, cx, now, title, when } from './lib/format.ts'
import { useLook } from './lib/look.ts'
import type { Content, Event, Group, Personality, Settings, SettingsPatch, Slot, Sticker, StickerData, ContentPage } from './lib/types.ts'
import { Badge, Button, Dialog, Empty, SearchBox, Segmented, Select, Skeleton, Slider, Switch, Tip, confirm } from './ui.tsx'

/** The current second. Everything with a countdown shares this. */
export function useNow(every = 1000) {
  const [t, set] = useState(now)
  useEffect(() => {
    const i = setInterval(() => set(now()), every)
    return () => clearInterval(i)
  }, [every])
  return t
}
export const useGroups = () => useApi<Group[]>('/api/groups')
export const patchGroup = (id: number, change: SettingsPatch) => send('PATCH', `/api/groups/${id}`, change)

export function GroupSelect({ value, onChange, all, className, size, live }: { value: number | null; onChange: (id: number | null) => void; all?: string; className?: string; size?: 'sm' | 'md'; live?: boolean }) {
  const groups = (useGroups().data ?? []).filter((g) => !live || g.status === 'active')
  return (
    <Select
      label="Group"
      size={size}
      className={className}
      value={value === null ? '' : String(value)}
      onChange={(v) => onChange(v === '' ? null : Number(v))}
      options={[...(all ? [{ value: '', label: all }] : []), ...groups.map((g) => ({ value: String(g.id), label: g.title }))]}
      placeholder="Choose a group"
    />
  )
}
export function GroupChecks({ value, onChange, skip }: { value: number[]; onChange: (v: number[]) => void; skip?: number }) {
  const groups = (useGroups().data ?? []).filter((g) => g.id !== skip && g.status === 'active')
  if (!groups.length) return <p className="text-[0.8125rem] text-dim">The bot is not in any group yet.</p>
  return (
    <div className="flex flex-col divide-y divide-line rounded-lg border border-line">
      {groups.map((g) => (
        <label key={g.id} className="row-hover flex cursor-pointer items-center gap-3 px-3 py-2 text-[0.8125rem]">
          <input type="checkbox" className="size-4 accent-[var(--solid)]" checked={value.includes(g.id)} onChange={(e) => onChange(e.target.checked ? [...value, g.id] : value.filter((x) => x !== g.id))} />
          <Avatar name={g.title} src={g.photo ? `/api/groups/${g.id}/photo` : undefined} className="size-6 rounded-md text-2xs" />
          <span className="min-w-0 truncate">{g.title}</span>
          {g.paused && <Badge tone="warn">Paused</Badge>}
        </label>
      ))}
    </div>
  )
}

const TINTS = ['#8b5cf6', '#2e9be0', '#e24d8b', '#7fb010', '#e76624', '#00a888', '#d28e05']
export function Avatar({ name, src, className }: { name: string; src?: string | null; className?: string }) {
  const [bad, setBad] = useState(false)
  useEffect(() => setBad(false), [src])
  const n = [...name].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7)
  const c = TINTS[n % TINTS.length]
  if (src && !bad) return <img src={src} alt="" onError={() => setBad(true)} className={cx('shrink-0 rounded-full object-cover', className)} />
  return (
    <span aria-hidden className={cx('grid shrink-0 place-items-center rounded-full font-semibold text-white', className)} style={{ background: `linear-gradient(140deg, ${c}, color-mix(in oklab, ${c} 60%, black))` }}>
      {(name.match(/[\p{L}\p{N}]/u)?.[0] ?? '?').toUpperCase()}
    </span>
  )
}

// ------------------------------------------------------------ stickers and media

/** Shows any sticker format. Animated ones move on hover, or always with `play`. */
export function StickerView({ sticker, play, className }: { sticker: Pick<Sticker, 'id' | 'format' | 'name' | 'emoji'>; play?: boolean; className?: string }) {
  const src = `/api/stickers/${sticker.id}/file`
  const box = useRef<HTMLDivElement>(null)
  const video = useRef<HTMLVideoElement>(null)
  const player = useRef<{ goToAndStop: (n: number, f: boolean) => void; play: () => void; pause: () => void; totalFrames: number; destroy: () => void } | null>(null)
  const [bad, setBad] = useState(false)
  const off = useLook((l) => l.reduced || l.motion === 0)
  const live = useRef(false)
  live.current = !!play && !off
  useEffect(() => {
    if (sticker.format !== 'tgs') return
    let gone = false
    void (async () => {
      try {
        // The light player has no scripting inside animations, and the server refuses files that contain any.
        const [{ default: lottie }, animationData] = await Promise.all([import('lottie-web/build/player/lottie_light'), send<object>('GET', src)])
        if (gone || !box.current) return
        const p = lottie.loadAnimation({ container: box.current, renderer: 'svg', loop: true, autoplay: false, animationData })
        player.current = p
        if (live.current) p.play()
        else p.goToAndStop(p.totalFrames * 0.45, true)
      } catch {
        setBad(true)
      }
    })()
    return () => {
      gone = true
      player.current?.destroy()
      player.current = null
    }
  }, [src, sticker.format])
  const run = (on: boolean) => {
    if (off) return
    if (on) {
      player.current?.play()
      void video.current?.play().catch(() => {})
    } else if (!play) {
      player.current?.pause()
      video.current?.pause()
    }
  }
  useEffect(() => run(!!play), [play, off]) // eslint-disable-line
  if (bad) return <div className={cx('grid place-items-center text-3xl', className)}>{sticker.emoji || '🐸'}</div>
  const label = `${sticker.name} ${sticker.emoji}`
  return (
    <div className={className} onMouseEnter={() => run(true)} onMouseLeave={() => run(false)}>
      {sticker.format === 'webp' ? (
        <img src={src} alt={label} loading="lazy" draggable={false} onError={() => setBad(true)} className="size-full object-contain" />
      ) : sticker.format === 'webm' ? (
        <video ref={video} src={src} aria-label={label} muted loop playsInline autoPlay={!!play && !off} preload="metadata" onError={() => setBad(true)} className="size-full object-contain" />
      ) : (
        <div ref={box} role="img" aria-label={label} className="size-full" />
      )}
    </div>
  )
}

export const KINDS: Record<string, { name: string; many: string; icon: LucideIcon }> = {
  video: { name: 'Video', many: 'Videos', icon: Film },
  picture: { name: 'Picture', many: 'Pictures', icon: ImageIcon },
  meme: { name: 'Meme', many: 'Memes', icon: Laugh },
  gif: { name: 'GIF', many: 'GIFs', icon: ImagePlay },
  joke: { name: 'Joke', many: 'Jokes', icon: Text },
  sticker: { name: 'Sticker', many: 'Stickers', icon: StickerIcon },
  rare: { name: 'Rare event', many: 'Rare events', icon: Sparkles },
  starter: { name: 'Conversation starter', many: 'Conversation starters', icon: Radio },
  announcement: { name: 'Announcement', many: 'Announcements', icon: Bell },
  text: { name: 'Message', many: 'Messages', icon: Text },
}
export const kindOf = (k: string) => KINDS[k] ?? { name: title(k), many: title(k), icon: Clapperboard }

/** What the engine may decide, in words. */
export const ACTIONS: Record<string, { name: string; done: string }> = {
  REPLY: { name: 'Reply', done: 'Replied' }, ANSWER: { name: 'Answer', done: 'Answered a question' }, PLAYFUL_ROAST: { name: 'Playful roast', done: 'Roasted, playfully' }, STICKER: { name: 'Sticker', done: 'Sent a sticker' },
  GIF: { name: 'GIF', done: 'Sent a GIF' }, MEME: { name: 'Meme', done: 'Sent a meme' }, REACTION: { name: 'Reaction', done: 'Reacted with an emoji' }, QUESTION: { name: 'Question', done: 'Asked something' },
  CALLBACK: { name: 'Callback', done: 'Brought up an old joke' }, REMAIN_SILENT: { name: 'Remain silent', done: 'Stayed silent' }, IGNORE: { name: 'Ignore', done: 'Ignored' },
}

/** The small picture of a library item. */
export function Thumb({ item, className }: { item: Pick<Content, 'id' | 'kind' | 'title' | 'body'> & { has_thumb?: boolean; mime?: string; file?: boolean }; className?: string }) {
  const [bad, setBad] = useState(false)
  const file = item.file ?? (item.has_thumb || item.mime?.startsWith('image/'))
  const I = kindOf(item.kind).icon
  if (item.kind === 'joke' || !file || bad)
    return (
      <div className={cx('grid place-items-center overflow-hidden bg-[linear-gradient(140deg,color-mix(in_srgb,var(--accent)_24%,var(--surface)),var(--surface))] p-3', className)}>
        {item.kind === 'joke' ? <p className="clamp-2 text-center text-xs leading-snug whitespace-pre-line">{item.body}</p> : <I className="size-6 text-accent2" />}
      </div>
    )
  return <img src={`/api/content/${item.id}/thumb`} alt={item.title || kindOf(item.kind).name} loading="lazy" draggable={false} onError={() => setBad(true)} className={cx('bg-black/40 object-cover', className)} />
}
export function MediaView({ item, className }: { item: Content; className?: string }) {
  const src = `/api/content/${item.id}/file`
  if (item.kind === 'joke' || !item.has_file) return <blockquote className={cx('rounded-xl border border-line bg-hover p-4 whitespace-pre-line', className)}>{item.body}</blockquote>
  if (item.mime.startsWith('video/')) return <video src={src} controls loop playsInline preload="metadata" poster={item.has_thumb ? `/api/content/${item.id}/thumb` : undefined} className={cx('w-full rounded-xl bg-black', className)} />
  return <img src={src} alt={item.title} className={cx('w-full rounded-xl bg-black/40 object-contain', className)} />
}

// ------------------------------------------------------------ events

export const EVENT: Record<string, { icon: LucideIcon; name: string }> = {
  ONLINE: { icon: Radio, name: 'Connection' },
  AI: { icon: Brain, name: 'AI' },
  SKIP: { icon: CircleSlash, name: 'Skipped' },
  STICKER: { icon: StickerIcon, name: 'Stickers' },
  MEDIA: { icon: Film, name: 'Media' },
  SCHEDULE: { icon: CalendarClock, name: 'Schedule' },
  MEMORY: { icon: MemoryStick, name: 'Memory' },
  PROVIDER: { icon: Plug, name: 'AI providers' },
  GROUP: { icon: Users, name: 'Groups' },
  RULE: { icon: Workflow, name: 'Rules' },
  SOURCE: { icon: Clapperboard, name: 'Sources' },
  SECURITY: { icon: Shield, name: 'Security' },
  SYSTEM: { icon: Cog, name: 'System' },
}
export const LEVEL: Record<Event['level'], { text: string; ring: string }> = {
  debug: { text: 'text-faint', ring: 'border-line' },
  info: { text: 'text-accent2', ring: 'border-line' },
  success: { text: 'text-ok', ring: 'border-[color-mix(in_srgb,var(--ok)_40%,transparent)]' },
  warning: { text: 'text-warn', ring: 'border-[color-mix(in_srgb,var(--warn)_45%,transparent)]' },
  error: { text: 'text-bad', ring: 'border-[color-mix(in_srgb,var(--bad)_50%,transparent)]' },
}
export function EventRow({ e, group, last }: { e: Event; group?: string; last?: boolean }) {
  const { icon: I, name } = EVENT[e.kind] ?? { icon: Bot, name: title(e.kind) }
  return (
    <li className="relative flex gap-3 pb-3.5">
      {!last && <span aria-hidden className="absolute top-7 bottom-0 left-[0.8125rem] w-px bg-line" />}
      <span className={cx('relative z-10 grid size-6.5 shrink-0 place-items-center rounded-full border bg-surface', LEVEL[e.level].ring)}>
        <I className={cx('size-3', LEVEL[e.level].text)} />
      </span>
      <div className="min-w-0 grow pt-0.5">
        <p className="text-[0.8125rem] break-words">{e.message}</p>
        <p className="flex flex-wrap gap-x-2 text-xs text-faint">
          <time dateTime={new Date(e.at * 1000).toISOString()} title={when(e.at)} className="tabular-nums">{clock(e.at, true)}</time>
          <span>{name}</span>
          {group && <span className="truncate">{group}</span>}
        </p>
      </div>
    </li>
  )
}

// ------------------------------------------------------------ sending by hand

/** Choose one approved item or one enabled sticker. */
export function Chooser({ what, open, onClose, onPick, title: head }: { what: 'sticker' | 'media' | 'meme'; open: boolean; onClose: () => void; onPick: (x: { sticker?: Sticker; content?: Content }) => void; title?: string }) {
  const [q, setQ] = useState('')
  const [kind, setKind] = useState(what === 'meme' ? 'meme' : '')
  const stickers = useApi<StickerData>(open && what === 'sticker' ? '/api/stickers' : null)
  const media = useApi<ContentPage>(open && what !== 'sticker' ? `/api/content?status=approved&limit=60&kind=${kind}&q=${encodeURIComponent(q)}` : null)
  const found = stickers.data?.stickers.filter((s) => s.enabled && `${s.name} ${s.collection} ${s.tags.join(' ')} ${s.emoji}`.toLowerCase().includes(q.toLowerCase()))
  const cell = 'group overflow-hidden rounded-xl border border-line text-left transition-colors hover:border-accent'
  return (
    <Dialog open={open} onClose={onClose} title={head ?? (what === 'sticker' ? 'Choose a sticker' : 'Choose something to send')} size="lg">
      <div className="mb-4 flex flex-wrap gap-2">
        <SearchBox value={q} onChange={setQ} className="min-w-48 grow" />
        {what !== 'sticker' && <Segmented label="Type" value={kind} onChange={setKind} options={[{ value: '', label: 'All' }, ...['video', 'meme', 'picture', 'gif', 'joke'].map((k) => ({ value: k, label: KINDS[k].many }))]} />}
      </div>
      {what === 'sticker' ? (
        !found ? <Skeleton className="h-60" /> : !found.length ? <Empty icon={StickerIcon} title="No sticker fits" /> : (
          <div className="grid grid-cols-4 gap-2 sm:grid-cols-6">
            {found.map((s) => (
              <button key={s.id} type="button" className={cx(cell, 'checker aspect-square p-1.5')} onClick={() => onPick({ sticker: s })} title={s.name}>
                <StickerView sticker={s} className="size-full" />
              </button>
            ))}
          </div>
        )
      ) : !media.data ? <Skeleton className="h-60" /> : !media.data.items.length ? <Empty icon={Clapperboard} title="Nothing approved here yet">Approve something in the Media Library first.</Empty> : (
        <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
          {media.data.items.map((c) => (
            <button key={c.id} type="button" className={cell} onClick={() => onPick({ content: c })}>
              <Thumb item={c} className="aspect-square w-full" />
              <span className="block truncate px-2 py-1.5 text-xs text-dim">{c.title || c.body}</span>
            </button>
          ))}
        </div>
      )}
    </Dialog>
  )
}
/** Asks for the groups, then for a yes, then sends. */
export function SendNow({ item, onClose }: { item: { sticker?: Sticker; content?: Content } | null; onClose: () => void }) {
  const [to, setTo] = useState<number[]>([])
  const [act, busy] = useAct()
  const groups = useGroups().data ?? []
  const name = item?.sticker ? `the sticker "${item.sticker.name}"` : item?.content?.title ? `"${item.content.title}"` : `this ${item?.content?.kind ?? 'item'}`
  const go = async () => {
    const names = groups.filter((g) => to.includes(g.id)).map((g) => g.title).join(', ')
    if (!(await confirm({ title: 'Send it now?', body: <>Real people in <b className="text-text">{names}</b> will see {name}.</>, yes: 'Send' }))) return
    const failed = await act(async () => {
      if (item!.content) return (await send<{ group: number; error?: string }[]>('POST', `/api/content/${item!.content.id}/send`, { groups: to }, { sure: true })).filter((r) => r.error).map((r) => r.error!)
      const bad: string[] = []
      for (const group of to) await send('PUT', '/api/send', { group, sticker: item!.sticker!.id }, { sure: true }).catch((e: Error) => bad.push(e.message))
      return bad
    }, (bad) => (bad.length ? undefined : 'Sent'))
    if (failed?.length) await act(() => Promise.reject(new Error(failed[0])))
    else if (failed) onClose()
  }
  return (
    <Dialog open={!!item} onClose={onClose} title="Send now" about="This does not wait for the schedule, and it counts toward the daily limit." footer={<Button look="solid" busy={busy} disabled={!to.length} onClick={() => void go()}>Send to {to.length || 'no'} {to.length === 1 ? 'group' : 'groups'}</Button>}>
      <div className="mb-4 flex justify-center">
        {item?.sticker ? <StickerView sticker={item.sticker} play className="size-36" /> : item?.content && <MediaView item={item.content} className="max-h-56" />}
      </div>
      <GroupChecks value={to} onChange={setTo} />
    </Dialog>
  )
}

// ------------------------------------------------------------ schedule bits

export const slotTitle = (s: Slot) => s.content?.title || s.content?.body || (s.kind === 'rare' ? title(s.body) : s.body) || kindOf(s.kind).name
export function Countdown({ to, className }: { to: number; className?: string }) {
  const [h, m, s] = countdown(to - useNow())
  return (
    <time role="timer" aria-label={`${h} hours ${m} minutes`} className={cx('font-mono tabular-nums', className)}>
      {h}<i className="not-italic opacity-35">:</i>{m}<i className="not-italic opacity-35">:</i>{s}
    </time>
  )
}
export const LeftUntil = ({ at }: { at: number }) => {
  const t = useNow(20_000)
  return <>{ago(at, t)}</>
}

// ------------------------------------------------------------ settings

export type Knob = { key: keyof Personality; name: string; about: string; low: string; high: string; min?: number; max?: number; show?: (v: number) => string }
export const KNOBS: { title: string; knobs: Knob[] }[] = [
  {
    title: 'Voice',
    knobs: [
      { key: 'creativity', name: 'Creativity', about: 'How far the model may wander from the obvious answer. Sets its temperature.', low: 'predictable', high: 'unhinged' },
      { key: 'sarcasm', name: 'Sarcasm', about: 'How often it says the opposite of what is obviously true.', low: 'earnest', high: 'dripping' },
      { key: 'humor', name: 'Humor', about: 'How hard it looks for the joke before answering plainly.', low: 'dry', high: 'stand-up' },
      { key: 'chaos', name: 'Chaos', about: 'Room for absurd turns nobody asked for.', low: 'orderly', high: 'feral' },
      { key: 'roast', name: 'Playful roast intensity', about: 'How sharp the teasing gets. It never touches sensitive topics, at any value.', low: 'gentle', high: 'surgical' },
      { key: 'brainrot', name: 'Brainrot', about: 'Internet slang and memes of questionable value.', low: 'literate', high: 'terminal' },
      { key: 'seriousness', name: 'Seriousness', about: 'How quickly it drops the act when a topic is real.', low: 'never serious', high: 'mostly serious' },
      { key: 'curiosity', name: 'Curiosity', about: 'How often it asks something back.', low: 'does not care', high: 'interrogates' },
    ],
  },
  {
    title: 'Rhythm',
    knobs: [
      { key: 'reply_frequency', name: 'Reply frequency', about: 'Scales the chance of speaking unasked. 50 keeps the base chance, 100 is four times, 0 is never. Direct questions are always considered.', low: 'when spoken to', high: 'always around' },
      { key: 'sticker_frequency', name: 'Sticker frequency', about: 'The same scale for stickers sent on its own initiative.', low: 'none', high: 'many' },
      { key: 'emoji_frequency', name: 'Emoji frequency', about: 'The most emojis one message may carry: none at 0, one up to 60, two up to 85, three above.', low: 'none', high: 'three at once' },
      { key: 'response_length', name: 'Response length', about: 'Word limit of a reply. Real questions get more room than remarks.', low: 'one-liners', high: 'short paragraphs' },
      { key: 'typing_delay', name: 'Typing delay', about: 'The longest time it pretends to type before a message appears.', low: 'instant', high: 'thinks about it', min: 2, max: 20, show: (v) => `${v} s` },
    ],
  },
  {
    title: 'Memory',
    knobs: [
      { key: 'context_window', name: 'Context window', about: 'How many recent messages the model reads before it answers. More costs more tokens.', low: 'short', high: 'long', min: 10, max: 60, show: (v) => `${v} msgs` },
      { key: 'memory_days', name: 'Memory duration', about: 'How long inside jokes and preferences live before they must be confirmed again.', low: 'goldfish', high: 'elephant', min: 1, max: 180, show: (v) => (v === 1 ? '1 day' : `${v} days`) },
    ],
  },
]
export const words = (p: Personality) => ({ remark: 4 + Math.floor((p.response_length * 25) / 100), answer: 25 + p.response_length })
export function KnobRow({ knob: k, value, base, onChange, onDone, tight }: { knob: Knob; value: number; base?: number; onChange?: (v: number) => void; onDone?: (v: number) => void; tight?: boolean }) {
  const changed = base !== undefined && base !== value
  const show = k.show ?? String
  return (
    <div className={tight ? 'py-1' : 'py-2.5'}>
      <div className="mb-1 flex items-baseline justify-between gap-3">
        {tight ? (
          <Tip text={k.about} side="left"><span className="text-xs font-medium">{k.name}</span></Tip>
        ) : (
          <span className="text-[0.8125rem] font-medium">{k.name}</span>
        )}
        <span className="flex items-baseline gap-1.5 tabular-nums">
          {changed && <span className="text-2xs text-faint line-through">{show(base)}</span>}
          <output className={cx(tight ? 'text-xs' : 'text-[0.8125rem]', 'font-mono font-semibold', changed ? 'text-accent2' : 'text-text')}>{show(value)}</output>
        </span>
      </div>
      <Slider label={k.name} value={value} min={k.min} max={k.max} base={base} onChange={onChange} onDone={onDone} />
      {!tight && (
        <>
          <div className="mt-1 flex justify-between text-2xs text-faint"><span>{k.low}</span><span>{k.high}</span></div>
          <p className="mt-0.5 text-xs text-dim">{k.about}</p>
        </>
      )}
    </div>
  )
}

export const FEATURES: { key: keyof Settings; name: string; about: string }[] = [
  { key: 'replies', name: 'AI replies', about: 'Answers and joins in. Off means it only posts media.' },
  { key: 'roasts', name: 'Playful roasts', about: 'Teasing, always optional for each member.' },
  { key: 'stickers', name: 'Stickers', about: 'Sends stickers that fit the moment.' },
  { key: 'gifs', name: 'GIFs', about: 'Answers with a GIF when a source provides them.' },
  { key: 'reactions', name: 'Reactions', about: 'Reacts with an emoji instead of a message.' },
  { key: 'videos', name: 'Videos', about: 'Posts videos on its schedule.' },
  { key: 'pictures', name: 'Memes and pictures', about: 'Posts memes and pictures on its schedule.' },
  { key: 'jokes', name: 'Jokes', about: 'Posts jokes on its schedule.' },
  { key: 'starters', name: 'Conversation starters', about: 'Wakes the chat up after a long silence.' },
  { key: 'memory', name: 'Memory', about: 'Learns inside jokes and what the group likes.' },
]
export const RARE: { key: Exclude<keyof Settings['rare'], 'chance'>; name: string; about: string }[] = [
  { key: 'caught_in_4k', name: 'Caught in 4K', about: 'Points out a contradiction, only when the earlier message is really there.' },
  { key: 'dead_chat', name: 'Dead chat resurrection', about: 'Checks for a pulse after hours of silence.' },
  { key: 'fourth_wall', name: 'Fourth wall break', about: 'Admits it is a bot with bills.' },
  { key: 'patch_notes', name: 'Patch notes', about: 'Fake release notes for the group.' },
  { key: 'group_lore', name: 'Group lore', about: 'Brings back an approved inside joke.' },
  { key: 'perfect_timing', name: 'Perfect timing', about: 'One line at exactly the right moment.' },
  { key: 'corporate', name: 'Corporate mode', about: 'Per my last message.' },
  { key: 'anti_joke', name: 'Anti joke', about: 'A joke with the joke removed.' },
  { key: 'existential', name: 'Existential crisis', about: 'Brief, unprompted, soon over.' },
  { key: 'achievements', name: 'Achievements', about: 'Unlocks an achievement nobody wanted.' },
]
export function ToggleGrid<K extends string>({ items, value, onChange, own }: { items: { key: K; name: string; about: string }[]; value: Record<K, unknown>; onChange: (k: K, v: boolean) => void; own?: Record<string, unknown> }) {
  return (
    <div className="grid gap-x-8 sm:grid-cols-2">
      {items.map((f) => (
        <div key={f.key} className="flex items-center justify-between gap-4 border-b border-line py-2.5">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 text-[0.8125rem] font-medium">
              {f.name}
              {own && f.key in own && <Tip text="Differs from the defaults"><span className="size-1.5 rounded-full bg-accent2" /></Tip>}
            </div>
            <div className="text-xs text-dim">{f.about}</div>
          </div>
          <Switch label={f.name} on={!!value[f.key]} onChange={(v) => onChange(f.key, v)} />
        </div>
      ))}
    </div>
  )
}
export function Stat({ label, value, note, children, className }: { label: ReactNode; value: ReactNode; note?: ReactNode; children?: ReactNode; className?: string }) {
  return (
    <div className={cx('min-w-0', className)}>
      <div className="truncate text-xs text-dim">{label}</div>
      <div className="mt-0.5 truncate text-xl leading-tight font-semibold tracking-tight">{value}</div>
      {note && <div className="truncate text-xs text-faint">{note}</div>}
      {children}
    </div>
  )
}
/** Sets nested values without changing the original. */
export function merge<T>(a: T, b: unknown): T {
  if (!b || typeof b !== 'object' || Array.isArray(b) || !a || typeof a !== 'object') return (b === undefined ? a : b) as T
  const out = { ...a } as Record<string, unknown>
  for (const [k, v] of Object.entries(b)) out[k] = merge(out[k], v)
  return out as T
}
