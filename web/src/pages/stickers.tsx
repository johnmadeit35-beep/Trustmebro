import { Boxes, Check, FlaskConical, FolderHeart, GitBranch, Layers, Link2, MoreHorizontal, Package, Plus, Power, PowerOff, Send, Star, Sticker as StickerIcon, Tag, Trash2, Users, X } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { type DragEvent, type ReactNode, useEffect, useMemo, useState } from 'react'
import { useNavigate, useSearchParams } from 'react-router'
import { send, upload, useAct, useApi } from '../lib/api.ts'
import { ago, cx, num, plural, title, when } from '../lib/format.ts'
import type { Sticker, StickerData } from '../lib/types.ts'
import { GroupChecks, SendNow, StickerView, useGroups } from '../parts.tsx'
import { Badge, Button, CheckBox, Chips, Dialog, Drop, Empty, Field, Input, Load, Menu, Notice, NumberInput, Page, Panel, SearchBox, Select, Skeleton, Slider, Switch, Toggle, confirm } from '../ui.tsx'

type Set_ = Partial<Pick<Sticker, 'name' | 'emoji' | 'collection' | 'emotions' | 'tags' | 'groups' | 'weight' | 'cooldown_min' | 'enabled' | 'favorite'>> & { add_tags?: string[] }
const edit = (ids: number[], set: Set_) => send('PATCH', '/api/stickers', { ids, set })
const FORMAT = { webp: 'Still', tgs: 'Animated', webm: 'Video' }
const ACCEPT = '.webp,.tgs,.webm,.png,.jpg,.jpeg,.gif,.mp4,image/webp,image/png,image/jpeg,video/webm'

export function TagInput({ value, onChange, label }: { value: string[]; onChange: (v: string[]) => void; label: string }) {
  const [text, setText] = useState('')
  const add = () => {
    const t = text.trim().toLowerCase()
    if (t && !value.includes(t)) onChange([...value, t])
    setText('')
  }
  return (
    <div className="field flex min-h-9 flex-wrap items-center gap-1.5 py-1.5">
      {value.map((t) => (
        <span key={t} className="inline-flex h-6 items-center gap-1 rounded-md bg-hover pr-1 pl-2 text-xs">
          {t}
          <button type="button" aria-label={`Remove ${t}`} onClick={() => onChange(value.filter((x) => x !== t))} className="rounded text-faint hover:text-bad"><X className="size-3" /></button>
        </span>
      ))}
      <input
        aria-label={label}
        value={text}
        maxLength={30}
        placeholder={value.length ? '' : 'Type and press Enter'}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ',') (e.preventDefault(), add())
          if (e.key === 'Backspace' && !text && value.length) onChange(value.slice(0, -1))
        }}
        onBlur={add}
        className="min-w-24 flex-1 bg-transparent text-[0.8125rem] outline-none"
      />
    </div>
  )
}

/** Everything about one sticker. Each change is saved at once. */
function Details({ s, data, onClose, onSend }: { s: Sticker; data: StickerData; onClose: () => void; onSend: () => void }) {
  const [act] = useAct()
  const go = useNavigate()
  const history = useApi<{ at: number; group: string; origin: string; score: number }[]>(`/api/stickers/${s.id}/history`)
  const [name, setName] = useState(s.name)
  const [emoji, setEmoji] = useState(s.emoji)
  const [some, setSome] = useState(s.groups.length > 0)
  const set = (change: Set_) => void act(() => edit([s.id], change))
  const pack = data.packs.find((p) => p.id === s.pack_id)
  const remove = async () => {
    if (!(await confirm({ title: `Delete "${s.name}"?`, body: 'The file is removed from this computer. The bot stops using it in every group.', yes: 'Delete', bad: true }))) return
    // Closed first, or this window asks once more for a sticker that is gone.
    onClose()
    await act(() => send('POST', '/api/stickers/delete', { ids: [s.id] }, { sure: true }), 'Sticker deleted')
  }
  return (
    <div className="flex flex-col gap-5">
      <div className="checker relative grid place-items-center rounded-2xl border border-line p-6">
        <StickerView sticker={s} play className="size-52" />
        <div className="absolute top-3 left-3 flex gap-1.5">
          <Badge>{FORMAT[s.format]}</Badge>
          {!s.enabled && <Badge tone="warn">Off</Badge>}
        </div>
        <Button look="ghost" size="sm" className="absolute! top-2 right-2" icon={Star} aria-pressed={s.favorite} tip={s.favorite ? 'Remove from favorites' : 'Add to favorites'} onClick={() => set({ favorite: !s.favorite })}>{s.favorite ? 'Favorite' : ''}</Button>
      </div>
      <div className="grid grid-cols-2 gap-2">
        <Button icon={FlaskConical} onClick={() => void go(`/simulator?sticker=${s.id}`)}>Test in simulator</Button>
        <Button look="solid" icon={Send} onClick={onSend}>Send now</Button>
      </div>
      <div className="grid grid-cols-[1fr_5rem] gap-3">
        <Field label="Name"><Input value={name} maxLength={60} onChange={(e) => setName(e.target.value)} onBlur={() => name.trim() && name !== s.name && set({ name })} /></Field>
        <Field label="Emoji"><Input value={emoji} maxLength={16} onChange={(e) => setEmoji(e.target.value)} onBlur={() => emoji !== s.emoji && set({ emoji })} /></Field>
        <Field label="Collection"><Select label="Collection" value={s.collection} onChange={(collection) => set({ collection })} options={data.collections.map((c) => ({ value: c, label: c }))} /></Field>
      </div>
      <p className="-mt-2 text-xs text-dim">{pack ? <>From the pack <b className="font-medium text-text">{pack.title}</b></> : 'Added on its own'}, {ago(s.added_at)}.</p>
      <Toggle label="The bot may use it" hint="Sending by hand still works when this is off." on={s.enabled} onChange={(enabled) => set({ enabled })} />
      <div>
        <h3 className="label mb-2">Emotions</h3>
        <Chips label="Emotions" options={data.collections.filter((c) => c !== 'Custom').map((c) => ({ value: c, label: c }))} value={s.emotions} onChange={(emotions) => set({ emotions })} />
        <p className="mt-2 text-xs text-dim">The AI names a feeling, then one of the enabled stickers with that feeling is drawn.</p>
      </div>
      <div>
        <h3 className="label mb-2">Tags</h3>
        <TagInput label="Add a tag" value={s.tags} onChange={(tags) => set({ tags })} />
      </div>
      <div>
        <div className="mb-1 flex justify-between text-[0.8125rem]"><span className="font-medium">Chance compared with others</span><output className="font-mono tabular-nums">{s.weight.toFixed(1)}×</output></div>
        <Slider label="Chance compared with others" min={0} max={5} step={0.1} base={1} value={s.weight} onDone={(weight) => set({ weight })} />
        <p className="mt-1 text-xs text-dim">1 is normal, 3 is three times as likely, 0 is never by chance.</p>
      </div>
      <Field label="Rest after use" hint="Counted for each group. 60 minutes is an hour, 1440 a day."><NumberInput label="Rest after use" value={s.cooldown_min} min={0} max={43200} unit="min" onDone={(cooldown_min) => set({ cooldown_min })} /></Field>
      <div>
        <Toggle label="Only in some groups" on={some} onChange={(v) => (setSome(v), !v && set({ groups: [] }))} />
        {some && <GroupChecks value={s.groups} onChange={(groups) => set({ groups })} />}
        {some && !s.groups.length && <p className="mt-1.5 text-xs text-warn">Nothing is chosen, so it still counts for every group.</p>}
      </div>
      <div>
        <h3 className="label mb-2">Last used</h3>
        <Load of={history} skeleton={<Skeleton className="h-20" />}>
          {(h) =>
            h.length ? (
              <ul className="flex flex-col text-[0.8125rem]">
                {h.slice(0, 12).map((x, i) => (
                  <li key={i} className="flex items-baseline justify-between gap-3 border-t border-line py-1.5 first:border-0">
                    <span className="min-w-0 truncate">{x.group}</span>
                    <span className="shrink-0 text-xs text-faint">{title(x.origin)}, {when(x.at)}</span>
                  </li>
                ))}
              </ul>
            ) : <p className="text-[0.8125rem] text-dim">Never sent so far.</p>
          }
        </Load>
      </div>
      <Button look="bad" icon={Trash2} className="self-start" onClick={() => void remove()}>Delete sticker</Button>
    </div>
  )
}

function AddDialog({ open, onClose, data, dropped }: { open: boolean; onClose: () => void; data: StickerData; dropped: File[] | null }) {
  const [link, setLink] = useState('')
  const [emoji, setEmoji] = useState('')
  const [collection, setCollection] = useState('Custom')
  const [share, setShare] = useState<number | null>(null)
  const [result, setResult] = useState<{ file: string; id?: number; error?: string }[]>([])
  const [act, busy] = useAct()
  const files = (f: File[]) =>
    void act(async () => {
      setShare(0)
      try {
        const r = await upload<typeof result>('/api/stickers/upload', f.map((file) => ({ name: 'files', file })), { emoji, collection }, setShare)
        setResult(r)
        return r
      } finally {
        setShare(null)
      }
    }, (r) => { const n = r.filter((x) => x.id).length; return n ? `${plural(n, 'sticker')} added` : undefined })
  useEffect(() => {
    if (dropped?.length) files(dropped)
  }, [dropped]) // eslint-disable-line
  const pack = () => void act(() => send<{ title?: string; added?: number }>('POST', '/api/stickers/import', { link }), (r) => `${r.title ?? 'The pack'}: ${plural(r.added ?? 0, 'new sticker')}`).then((r) => r && setLink(''))
  return (
    <Dialog open={open} onClose={() => (setResult([]), onClose())} title="Add stickers" size="lg">
      <form onSubmit={(e) => (e.preventDefault(), pack())}>
        <Field label="A Telegram sticker pack" hint="Open the pack in Telegram, press Share and paste the link. Only sharing inside Telegram is covered by this, so keep to packs you like to use there.">
          <span className="flex gap-2">
            <Input value={link} onChange={(e) => setLink(e.target.value)} placeholder="https://t.me/addstickers/..." inputMode="url" />
            <Button type="submit" look="solid" icon={Link2} busy={busy && share === null} disabled={!link.trim()}>Import</Button>
          </span>
        </Field>
      </form>
      <div className="my-5 h-px bg-line" />
      <div className="mb-3 grid grid-cols-[1fr_7rem] gap-3">
        <Field label="Collection for new files"><Select label="Collection for new files" value={collection} onChange={setCollection} options={data.collections.map((c) => ({ value: c, label: c }))} /></Field>
        <Field label="Emoji"><Input value={emoji} maxLength={16} placeholder="🐸" onChange={(e) => setEmoji(e.target.value)} /></Field>
      </div>
      <Drop accept={ACCEPT} onFiles={files} busy={share}>
        <span className="text-[0.8125rem] font-medium">Drop sticker files here or click to choose</span>
        <span className="text-xs text-dim">WEBP, TGS and WEBM. Pictures, GIFs and short clips are converted to fit Telegram's limits.</span>
      </Drop>
      {result.length > 0 && (
        <ul className="mt-4 flex flex-col gap-1.5 text-[0.8125rem]">
          {result.map((r, i) => (
            <li key={i} className="flex items-start gap-2">
              {r.error ? <X className="mt-0.5 size-4 shrink-0 text-bad" /> : <Check className="mt-0.5 size-4 shrink-0 text-ok" />}
              <span className="min-w-0"><b className="font-medium break-all">{r.file}</b> {r.error && <span className="text-dim">{r.error}</span>}</span>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  )
}

const SITUATION: Record<string, string> = {
  loss: 'Somebody keeps losing', absurd: 'Somebody says something ridiculous', brag: 'Somebody shows off', achievement: 'Somebody achieves something', win: 'Somebody wins', trust_me: '"Trust me"', return: 'Somebody is back after quitting',
  quit: 'Somebody quits forever', bot_doubt: 'Somebody doubts the bot', bot_praise: 'Somebody praises the bot', purchase: 'A questionable purchase', tech_fail: 'The computer gives up', procrastinate: 'Work is avoided', late: 'Somebody is late',
  awake: 'Somebody should be asleep', bored: 'The chat is bored', food: 'Food appears', build: 'Somebody builds something', learn: 'Somebody learns something',
}
function Associations({ open, onClose }: { open: boolean; onClose: () => void }) {
  const d = useApi<{ associations: Record<string, string[]>; factory: Record<string, string[]>; emotions: string[] }>(open ? '/api/stickers/associations' : null)
  const [map, setMap] = useState<Record<string, string[]>>({})
  const [act, busy] = useAct()
  useEffect(() => {
    if (d.data) setMap(d.data.associations)
  }, [d.data])
  const save = () => void act(async () => (await send('PUT', '/api/stickers/associations', map), true), 'Associations saved').then((ok) => ok && onClose())
  return (
    <Dialog open={open} onClose={onClose} size="xl" title="Which feeling fits which moment" about="When the bot recognizes one of these moments, it prefers stickers with these feelings, the first one most of all." footer={<><Button look="ghost" onClick={() => d.data && setMap(d.data.factory)}>Back to the original</Button><Button look="solid" busy={busy} onClick={save}>Save</Button></>}>
      <Load of={d}>
        {({ factory, emotions }) => (
          <div className="flex flex-col divide-y divide-line">
            {Object.keys(factory).map((k) => (
              <div key={k} className="grid gap-x-6 gap-y-2 py-3 md:grid-cols-[14rem_1fr]">
                <div className="text-[0.8125rem] font-medium">{SITUATION[k] ?? title(k)}</div>
                <Chips label={SITUATION[k] ?? title(k)} options={emotions.filter((e) => e !== 'Custom').map((e) => ({ value: e, label: (map[k] ?? []).length > 1 && map[k].includes(e) ? <>{e}<span className="ml-1 text-2xs opacity-60">{map[k].indexOf(e) + 1}</span></> : e }))} value={map[k] ?? []} onChange={(v) => setMap({ ...map, [k]: v })} />
              </div>
            ))}
          </div>
        )}
      </Load>
    </Dialog>
  )
}

type Where = 'all' | 'favorites' | 'off' | 'own' | number
type Sort = 'own' | 'used' | 'new' | 'name'

export default function StickersPage() {
  const all = useApi<StickerData>('/api/stickers')
  return (
    <Page wide title="Sticker Studio" about="Everything the bot can answer with when words are too much effort.">
      <Load of={all} skeleton={<div className="grid grid-cols-3 gap-3 sm:grid-cols-5 xl:grid-cols-8">{Array.from({ length: 24 }, (_, i) => <Skeleton key={i} className="aspect-square" />)}</div>}>
        {(d) => <Studio data={d} />}
      </Load>
    </Page>
  )
}

function Studio({ data }: { data: StickerData }) {
  const [params, setParams] = useSearchParams()
  const [where, setWhere] = useState<Where>('all')
  const [coll, setColl] = useState('')
  const [q, setQ] = useState('')
  const [sort, setSort] = useState<Sort>('own')
  const [picked, setPicked] = useState<number[]>([])
  const [last, setLast] = useState<number | null>(null)
  const [adding, setAdding] = useState(false)
  const [dropped, setDropped] = useState<File[] | null>(null)
  const [links, setLinks] = useState(false)
  const [sending, setSending] = useState<Sticker | null>(null)
  const [drag, setDrag] = useState<number[]>([])
  const [over, setOver] = useState<string | null>(null)
  const [act] = useAct()
  const { stickers, packs } = data
  const open = stickers.find((s) => s.id === Number(params.get('id')))
  const show = (id: number | null) => setParams(id ? { id: String(id) } : {}, { replace: true })

  const inPlace = useMemo(() => stickers.filter((s) => (where === 'all' ? true : where === 'favorites' ? s.favorite : where === 'off' ? !s.enabled : where === 'own' ? s.pack_id === null : s.pack_id === where)), [stickers, where])
  const list = useMemo(() => {
    const t = q.trim().toLowerCase()
    const l = inPlace.filter((s) => (!coll || s.collection === coll || s.emotions.includes(coll)) && (!t || `${s.name} ${s.emoji} ${s.collection} ${s.tags.join(' ')} ${s.emotions.join(' ')}`.toLowerCase().includes(t)))
    if (sort === 'used') l.sort((a, b) => b.uses - a.uses)
    if (sort === 'new') l.sort((a, b) => b.added_at - a.added_at || b.id - a.id)
    if (sort === 'name') l.sort((a, b) => a.name.localeCompare(b.name))
    return l
  }, [inPlace, coll, q, sort])
  const count = (c: string) => inPlace.filter((s) => s.collection === c || s.emotions.includes(c)).length
  const chosen = picked.filter((id) => stickers.some((s) => s.id === id))

  const pick = (id: number, range: boolean) => {
    if (range && last !== null) {
      const ids = list.map((s) => s.id)
      const [a, b] = [ids.indexOf(last), ids.indexOf(id)].sort((x, y) => x - y)
      if (a >= 0) return setPicked([...new Set([...chosen, ...ids.slice(a, b + 1)])])
    }
    setLast(id)
    setPicked(chosen.includes(id) ? chosen.filter((x) => x !== id) : [...chosen, id])
  }
  const bulk = (change: Set_, text: string) => void act(() => edit(chosen, change), text)
  const remove = async () => {
    if (await confirm({ title: `Delete ${plural(chosen.length, 'sticker')}?`, body: 'Their files are removed from this computer.', yes: 'Delete', bad: true })) {
      await act(() => send('POST', '/api/stickers/delete', { ids: chosen }, { sure: true }), 'Deleted')
      setPicked([])
    }
  }
  const dropPack = async (id: number, name: string) => {
    if (await confirm({ title: `Remove the pack "${name}"?`, body: 'All of its stickers are deleted from this computer. The pack in Telegram stays as it is.', yes: 'Remove pack', bad: true })) {
      await act(() => send('DELETE', `/api/packs/${id}`, undefined, { sure: true }), 'Pack removed')
      setWhere('all')
    }
  }

  // Dragging: onto another sticker changes the order, onto a collection moves it there.
  const startDrag = (e: DragEvent, id: number) => {
    const ids = chosen.includes(id) ? chosen : [id]
    setDrag(ids)
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('text/plain', ids.join())
  }
  const endDrag = () => (setDrag([]), setOver(null))
  const reorder = (before: number, ids: number[]) => {
    if (ids.includes(before)) return
    const rest = stickers.map((s) => s.id).filter((x) => !ids.includes(x))
    rest.splice(rest.indexOf(before), 0, ...ids)
    void act(() => send('POST', '/api/stickers/order', { ids: rest }))
  }
  const target = (key: string, run: () => void) => ({
    onDragOver: (e: DragEvent) => drag.length && (e.preventDefault(), setOver(key)),
    onDragLeave: () => setOver((o) => (o === key ? null : o)),
    onDrop: (e: DragEvent) => drag.length && (e.preventDefault(), run(), endDrag()),
  })
  const toFavorites = target('favorites', () => void act(() => edit(drag, { favorite: true }), 'Added to favorites'))

  const place = (key: Where, name: string, I: typeof Star, n: number, more?: ReactNode, extra = {}) => (
    <li key={String(key)} className="group relative" {...extra}>
      <button type="button" aria-current={where === key} onClick={() => setWhere(key)} className={cx('flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-[0.8125rem] font-medium transition-colors', where === key ? 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-accent2' : 'text-dim hover:bg-hover hover:text-text', over === String(key) && 'ring-2 ring-accent')}>
        <I className="size-4 shrink-0" />
        <span className="min-w-0 grow truncate">{name}</span>
        <span className={cx('text-xs tabular-nums opacity-70', !!more && 'group-hover:invisible group-focus-within:invisible')}>{n}</span>
      </button>
      {more && <span className="absolute top-1 right-1 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100">{more}</span>}
    </li>
  )

  return (
    <div
      className="grid gap-5 lg:grid-cols-[14.5rem_1fr]"
      onDragOver={(e) => [...e.dataTransfer.types].includes('Files') && e.preventDefault()}
      onDrop={(e) => {
        if (!e.dataTransfer.files.length || e.defaultPrevented) return
        e.preventDefault()
        setDropped([...e.dataTransfer.files])
        setAdding(true)
      }}
    >
      <aside className="flex flex-col gap-4 lg:sticky lg:top-20 lg:self-start">
        <Button look="solid" icon={Plus} onClick={() => (setDropped(null), setAdding(true))}>Add stickers</Button>
        <nav aria-label="Sticker packs">
          <ul className="flex flex-col gap-0.5">
            {place('all', 'All stickers', Layers, stickers.length)}
            {place('favorites', 'Favorites', FolderHeart, stickers.filter((s) => s.favorite).length, undefined, toFavorites)}
            {place('off', 'Turned off', PowerOff, stickers.filter((s) => !s.enabled).length)}
            {place('own', 'Single stickers', StickerIcon, stickers.filter((s) => s.pack_id === null).length)}
          </ul>
          {packs.length > 0 && (
            <>
              <h2 className="label mt-4 mb-1 px-2.5">Packs</h2>
              <ul className="flex max-h-64 flex-col gap-0.5 overflow-y-auto">
                {packs.map((p) => place(p.id, p.title, Package, stickers.filter((s) => s.pack_id === p.id).length, (
                  <Menu trigger={<Button look="ghost" size="sm" icon={MoreHorizontal} aria-label={`Actions for the pack ${p.title}`} />} items={[
                    { label: 'Turn all on', icon: Power, run: () => void act(() => edit(stickers.filter((s) => s.pack_id === p.id).map((s) => s.id), { enabled: true }), 'The pack is on') },
                    { label: 'Turn all off', icon: PowerOff, run: () => void act(() => edit(stickers.filter((s) => s.pack_id === p.id).map((s) => s.id), { enabled: false }), 'The pack is off') },
                    'line',
                    { label: 'Remove pack', icon: Trash2, bad: true, run: () => void dropPack(p.id, p.title) },
                  ]} />
                )))}
              </ul>
            </>
          )}
        </nav>
        <Panel className="hidden lg:flex">
          <p className="text-[0.8125rem] font-medium">How it chooses</p>
          <p className="mt-1 mb-3 text-xs text-dim">The bot recognizes the moment, takes a fitting feeling, and draws one enabled sticker by its chance.</p>
          <Button size="sm" icon={GitBranch} onClick={() => setLinks(true)}>Moments and feelings</Button>
        </Panel>
      </aside>

      <div className="min-w-0">
        <div className="mb-3 flex flex-wrap items-center gap-2">
          <SearchBox value={q} onChange={setQ} placeholder="Search by name, emoji, tag or feeling" className="min-w-52 grow sm:max-w-sm" />
          <Select label="Sort by" className="w-40" value={sort} onChange={setSort} options={[{ value: 'own', label: 'My order' }, { value: 'used', label: 'Most used' }, { value: 'new', label: 'Newest' }, { value: 'name', label: 'Name' }]} />
          <Button className="lg:hidden!" icon={GitBranch} onClick={() => setLinks(true)}>Moments</Button>
          <span className="ml-auto flex items-center gap-2 text-xs text-dim">
            {plural(list.length, 'sticker')}
            <CheckBox label="Select all of these" on={!!list.length && list.every((s) => chosen.includes(s.id))} some={chosen.length > 0 && !list.every((s) => chosen.includes(s.id))} onChange={(v) => setPicked(v ? list.map((s) => s.id) : [])} />
          </span>
        </div>
        <div role="group" aria-label="Collections" className="mb-4 flex gap-1.5 overflow-x-auto pb-1 [scrollbar-width:none]">
          {['', ...data.collections].map((c) => {
            const n = c ? count(c) : inPlace.length
            return (
              <button
                key={c || 'all'}
                type="button"
                aria-pressed={coll === c}
                onClick={() => setColl(coll === c ? '' : c)}
                {...(c ? target(`c-${c}`, () => void act(() => edit(drag, { collection: c }), `Moved to ${c}`)) : {})}
                className={cx('flex h-8 shrink-0 items-center gap-1.5 rounded-full border px-3 text-xs font-medium transition-[color,background,transform]', coll === c ? 'border-transparent bg-solid text-on' : 'border-line text-dim hover:border-edge hover:text-text', !n && coll !== c && !drag.length && 'opacity-45', over === `c-${c}` && 'scale-105 border-accent! text-text ring-2 ring-accent')}
              >
                {c || 'All'}<span className="tabular-nums opacity-65">{n}</span>
              </button>
            )
          })}
        </div>
        {drag.length > 0 && <p className="mb-3 text-xs text-accent2">Drop on a collection to move {drag.length === 1 ? 'it' : 'them'} there{sort === 'own' ? ', or on another sticker to change the order' : ''}.</p>}

        {!stickers.length ? (
          <Panel><Empty icon={Boxes} title="No stickers yet" action={<Button look="solid" icon={Plus} onClick={() => setAdding(true)}>Add stickers</Button>}>Import a Telegram pack with its link, or drop your own files anywhere on this page.</Empty></Panel>
        ) : !list.length ? (
          <Panel><Empty icon={StickerIcon} title="No sticker fits" action={<Button onClick={() => (setQ(''), setColl(''), setWhere('all'))}>Show all</Button>}>Try fewer filters.</Empty></Panel>
        ) : (
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(8.25rem,1fr))] gap-3">
            {list.map((s) => (
              <Card key={s.id} s={s} on={chosen.includes(s.id)} choosing={chosen.length > 0} dragged={drag.includes(s.id)} over={over === `s-${s.id}`}
                pick={(range) => pick(s.id, range)} open={() => show(s.id)}
                drag={{ draggable: true, onDragStart: (e: DragEvent) => startDrag(e, s.id), onDragEnd: endDrag, ...(sort === 'own' ? target(`s-${s.id}`, () => reorder(s.id, drag)) : {}) }} />
            ))}
          </ul>
        )}
      </div>

      <AnimatePresence>
        {chosen.length > 0 && (
          <motion.div initial={{ y: 60, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: 60, opacity: 0 }} role="toolbar" aria-label="Actions for the chosen stickers" className="float fixed inset-x-3 bottom-4 z-40 mx-auto flex max-w-max flex-wrap items-center justify-center gap-1.5 rounded-2xl p-2">
            <span className="px-2 text-[0.8125rem] font-medium tabular-nums">{chosen.length} chosen</span>
            <Button size="sm" icon={Power} onClick={() => bulk({ enabled: true }, 'Turned on')}>On</Button>
            <Button size="sm" icon={PowerOff} onClick={() => bulk({ enabled: false }, 'Turned off')}>Off</Button>
            <Button size="sm" icon={Star} onClick={() => bulk({ favorite: true }, 'Added to favorites')}>Favorite</Button>
            <Select size="sm" label="Move to a collection" placeholder="Collection" className="w-36" value="" onChange={(collection) => bulk({ collection }, `Moved to ${collection}`)} options={data.collections.map((c) => ({ value: c, label: c }))} />
            <TagButton onAdd={(t) => bulk({ add_tags: [t] }, `Tagged "${t}"`)} />
            <GroupsButton onSave={(groups) => bulk({ groups }, groups.length ? 'Groups saved' : 'Allowed in every group')} />
            <Button size="sm" look="bad" icon={Trash2} aria-label="Delete the chosen stickers" onClick={() => void remove()} />
            <Button size="sm" look="ghost" icon={X} aria-label="Clear the selection" onClick={() => setPicked([])} />
          </motion.div>
        )}
      </AnimatePresence>

      <Dialog side open={!!open} onClose={() => show(null)} title={open?.name ?? 'Sticker'}>
        {open && <Details key={open.id} s={open} data={data} onClose={() => show(null)} onSend={() => setSending(open)} />}
      </Dialog>
      <AddDialog open={adding} onClose={() => (setAdding(false), setDropped(null))} data={data} dropped={dropped} />
      <Associations open={links} onClose={() => setLinks(false)} />
      <SendNow item={sending && { sticker: sending }} onClose={() => setSending(null)} />
    </div>
  )
}

function Card({ s, on, choosing, dragged, over, pick, open, drag }: { s: Sticker; on: boolean; choosing: boolean; dragged: boolean; over: boolean; pick: (range: boolean) => void; open: () => void; drag: object }) {
  const [act] = useAct()
  return (
    <li {...drag} className={cx('group relative rounded-2xl border bg-surface transition-[border-color,transform,opacity,box-shadow] duration-200', on ? 'border-accent ring-1 ring-accent' : 'border-line hover:border-edge', dragged && 'scale-95 opacity-40', over && 'translate-x-1 border-accent shadow-[-4px_0_0_var(--accent)]')}>
      <button type="button" onClick={(e) => (choosing || e.ctrlKey || e.metaKey || e.shiftKey ? pick(e.shiftKey) : open())} aria-label={`${s.name}, ${s.collection}${s.enabled ? '' : ', turned off'}`} className="block w-full rounded-2xl p-2.5 pb-1 text-left">
        <StickerView sticker={s} className={cx('mx-auto aspect-square w-full transition-[transform,filter] duration-300 ease-spring group-hover:scale-105', !s.enabled && 'opacity-35 grayscale')} />
        <span className="mt-1.5 block truncate text-xs font-medium">{s.name}</span>
      </button>
      <div className="flex items-center justify-between gap-1 px-2.5 pb-2">
        <span className="truncate text-2xs text-faint">{s.collection}{s.uses > 0 && `, ${num(s.uses)}×`}</span>
        <Switch small label={`The bot may use ${s.name}`} on={s.enabled} onChange={(enabled) => void act(() => edit([s.id], { enabled }))} />
      </div>
      <span className={cx('absolute top-2 left-2 transition-opacity', on || choosing ? '' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100')}><CheckBox label={`Choose ${s.name}`} on={on} onChange={() => pick(false)} /></span>
      <button type="button" aria-label={s.favorite ? `Remove ${s.name} from favorites` : `Add ${s.name} to favorites`} aria-pressed={s.favorite} onClick={() => void act(() => edit([s.id], { favorite: !s.favorite }))} className={cx('absolute top-1.5 right-1.5 rounded-md p-1 transition-opacity', s.favorite ? 'text-warn' : 'text-faint opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 hover:text-warn')}>
        <Star className="size-3.5" fill={s.favorite ? 'currentColor' : 'none'} />
      </button>
    </li>
  )
}
function TagButton({ onAdd }: { onAdd: (t: string) => void }) {
  const [open, setOpen] = useState(false)
  const [t, setT] = useState('')
  return (
    <>
      <Button size="sm" icon={Tag} onClick={() => setOpen(true)}>Tag</Button>
      <Dialog open={open} onClose={() => setOpen(false)} size="sm" title="Add a tag" footer={<Button look="solid" disabled={!t.trim()} onClick={() => (onAdd(t.trim().toLowerCase()), setT(''), setOpen(false))}>Add</Button>}>
        <Field label="Tag"><Input value={t} maxLength={30} autoFocus onChange={(e) => setT(e.target.value)} placeholder="friday night" /></Field>
      </Dialog>
    </>
  )
}
function GroupsButton({ onSave }: { onSave: (g: number[]) => void }) {
  const [open, setOpen] = useState(false)
  const [g, setG] = useState<number[]>([])
  const n = useGroups().data?.length ?? 0
  return (
    <>
      <Button size="sm" icon={Users} onClick={() => setOpen(true)}>Groups</Button>
      <Dialog open={open} onClose={() => setOpen(false)} title="Where may these be used?" footer={<Button look="solid" onClick={() => (onSave(g), setOpen(false))}>{g.length ? `Only in ${plural(g.length, 'group')}` : 'In every group'}</Button>}>
        {n > 0 && <div className="mb-3"><Notice>Choose nothing to allow them everywhere.</Notice></div>}
        <GroupChecks value={g} onChange={setG} />
      </Dialog>
    </>
  )
}
