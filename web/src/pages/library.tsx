import { Ban, CalendarPlus, Check, CheckCheck, Clapperboard, Clock3, Copy, FolderSync, HardDrive, Heart, LayoutGrid, Link2, List, Play, Repeat, Send, Star, Text, Trash2, Undo2, X } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { useEffect, useRef, useState } from 'react'
import { Link, useSearchParams } from 'react-router'
import { query, send, upload, useAct, useApi } from '../lib/api.ts'
import { ago, bytes, cx, fromField, now, num, plural, span, title, toField, when } from '../lib/format.ts'
import { toast } from '../lib/toast.ts'
import type { Content, ContentPage, Import, Sticker, StickerData } from '../lib/types.ts'
import { GroupChecks, KINDS, MediaView, SendNow, StickerView, Thumb, kindOf } from '../parts.tsx'
import { Area, Badge, Button, CheckBox, Dialog, Drop, Empty, Failed, Field, Input, Load, Meter, Notice, Page, Panel, SearchBox, Segmented, Select, Skeleton, Toggle, confirm } from '../ui.tsx'

type SetC = Partial<Pick<Content, 'status' | 'title' | 'body' | 'category' | 'favorite' | 'rating' | 'resend'>> & { kind?: string }
const edit = (ids: number[], set: SetC) => send('PATCH', '/api/content', { ids, set })
type Detail = Content & { source: string | null; history: { at: number; group_id: number; group: string; origin: string; score: number }[] }
type Uploaded = { file: string; result: 'added' | 'duplicate' | 'failed'; id?: number; of?: number; why?: string; error?: string }
const STATUS: Record<Content['status'], { name: string; tone: 'ok' | 'warn' | 'bad' | 'plain' }> = {
  approved: { name: 'Approved', tone: 'ok' },
  pending: { name: 'Waiting', tone: 'warn' },
  rejected: { name: 'Rejected', tone: 'plain' },
  blacklisted: { name: 'Blacklisted', tone: 'bad' },
}
const PAGE = 60

export function Stars({ value, onChange }: { value: number; onChange: (n: number) => void }) {
  return (
    <span role="group" aria-label="Quality" className="inline-flex">
      {[1, 2, 3, 4, 5].map((n) => (
        <button key={n} type="button" aria-label={`${plural(n, 'star')}`} aria-pressed={value === n} onClick={() => onChange(value === n ? 0 : n)} className={cx('p-0.5 transition-colors', n <= value ? 'text-warn' : 'text-faint hover:text-warn')}>
          <Star className="size-4" fill={n <= value ? 'currentColor' : 'none'} />
        </button>
      ))}
    </span>
  )
}

function Plan({ item, onClose }: { item: Content | null; onClose: () => void }) {
  const [to, setTo] = useState<number[]>([])
  const [at, setAt] = useState(toField(now() + 3600))
  const [act, busy] = useAct()
  return (
    <Dialog open={!!item} onClose={onClose} title="Plan this post" about="It joins the schedule of the groups you choose." footer={
      <Button look="solid" busy={busy} disabled={!to.length || !at || fromField(at) <= now()} onClick={() => void act(async () => {
        const r = await send<{ warnings: string[] }>('POST', `/api/content/${item!.id}/schedule`, { groups: to, at: fromField(at) })
        if (r.warnings.length) toast.info(`Planned. Note: ${[...new Set(r.warnings)].join('. ')}`)
        else toast.ok(`Planned for ${when(fromField(at))}`)
        onClose()
      })}>Plan it</Button>
    }>
      <Field label="When" hint="In the time of this computer."><Input type="datetime-local" value={at} min={toField(now())} onChange={(e) => setAt(e.target.value)} /></Field>
      <h3 className="label mt-5 mb-2">Where</h3>
      <GroupChecks value={to} onChange={setTo} />
    </Dialog>
  )
}

function Details({ id, cats, onClose }: { id: number; cats: ContentPage['categories']; onClose: () => void }) {
  // Once it is being deleted, live updates must not make this window ask for it again.
  const [gone, setGone] = useState(false)
  const x = useApi<Detail>(gone ? null : `/api/content/${id}`)
  return x.error ? <Failed error={x.error} /> : !x.data || x.data.id !== id ? <Skeleton className="h-96" /> : <Body key={id} c={x.data} cats={cats} onClose={onClose} onGone={() => setGone(true)} again={() => void x.refetch()} />
}
function Body({ c, cats, onClose, onGone, again }: { c: Detail; cats: ContentPage['categories']; onClose: () => void; onGone: () => void; again: () => void }) {
  const [act] = useAct()
  const [head, setHead] = useState(c.title)
  const [body, setBody] = useState(c.body)
  const [sending, setSending] = useState(false)
  const [plan, setPlan] = useState(false)
  const set = (change: SetC, text?: string) => void act(() => edit([c.id], change), text).then(again)
  const remove = async () => {
    if (!(await confirm({ title: 'Delete this item?', body: 'The file is removed. Its fingerprint stays, so the same thing is not imported again.', yes: 'Delete', bad: true }))) return
    onGone()
    await act(() => send('POST', '/api/content/delete', { ids: [c.id] }, { sure: true }), 'Deleted')
    onClose()
  }
  const facts = [c.width && `${c.width} × ${c.height}`, c.duration && span(c.duration), c.size > 0 && bytes(c.size), `added ${ago(c.created_at)}`].filter(Boolean).join(', ')
  return (
    <div className="flex flex-col gap-5">
      <MediaView item={c} className="max-h-[46vh]" />
      <div className="flex flex-wrap items-center gap-2">
        <Badge tone={STATUS[c.status].tone}>{STATUS[c.status].name}</Badge>
        <span className="text-xs text-dim">{facts}</span>
        <span className="ml-auto flex items-center gap-1">
          <Stars value={c.rating} onChange={(rating) => set({ rating })} />
          <Button look="ghost" size="sm" tip={c.favorite ? 'Remove from favorites' : 'Add to favorites'} aria-pressed={c.favorite} onClick={() => set({ favorite: !c.favorite })}><Heart className={cx('size-4', c.favorite && 'text-bad')} fill={c.favorite ? 'currentColor' : 'none'} /></Button>
        </span>
      </div>
      {c.status === 'approved' ? (
        <div className="grid grid-cols-2 gap-2"><Button icon={CalendarPlus} onClick={() => setPlan(true)}>Plan</Button><Button look="solid" icon={Send} onClick={() => setSending(true)}>Send now</Button></div>
      ) : (
        <div className="grid grid-cols-2 gap-2">
          <Button look="solid" icon={Check} onClick={() => set({ status: 'approved' }, 'Approved')}>Approve</Button>
          {c.status === 'pending' ? <Button icon={X} onClick={() => set({ status: 'rejected' }, 'Rejected')}>Reject</Button> : <Button icon={Undo2} onClick={() => set({ status: 'pending' }, 'Back in the queue')}>Look again later</Button>}
        </div>
      )}
      {c.kind !== 'joke' && <Field label="Name" hint="Only for you. It is not posted."><Input value={head} maxLength={200} onChange={(e) => setHead(e.target.value)} onBlur={() => head !== c.title && set({ title: head })} /></Field>}
      <Field label={c.kind === 'joke' ? 'The joke' : 'Caption'} hint={c.kind === 'joke' ? undefined : 'Posted with it. Leave it empty and the bot writes one when it feels like it.'}><Area value={body} maxLength={900} onChange={(e) => setBody(e.target.value)} onBlur={() => body !== c.body && set({ body }, 'Saved')} /></Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Category"><Select label="Category" value={c.category} onChange={(category) => set({ category })} options={cats.map((x) => ({ value: x.key, label: x.label }))} /></Field>
        {(c.kind === 'picture' || c.kind === 'meme') && <Field label="Type"><Select label="Type" value={c.kind} onChange={(kind) => set({ kind })} options={[{ value: 'picture', label: 'Picture' }, { value: 'meme', label: 'Meme' }]} /></Field>}
      </div>
      <Toggle label="May be sent again" hint="Normally a group never sees the same thing twice." on={c.resend} onChange={(resend) => set({ resend })} />
      <dl className="grid grid-cols-[6rem_1fr] gap-y-1.5 border-t border-line pt-4 text-[0.8125rem]">
        <dt className="text-dim">Source</dt><dd>{c.source ?? 'Added by you'}</dd>
        {c.license && <><dt className="text-dim">Licence</dt><dd>{c.license}</dd></>}
        {c.attribution && <><dt className="text-dim">Credit</dt><dd className="break-words">{c.attribution}</dd></>}
        {c.url && <><dt className="text-dim">Link</dt><dd className="truncate"><a href={c.url} target="_blank" rel="noreferrer noopener" className="text-accent2 hover:underline">{c.url}</a></dd></>}
      </dl>
      <div>
        <h3 className="label mb-1">Sent {plural(c.sends, 'time')}</h3>
        {c.history.length ? (
          <ul className="max-h-44 overflow-y-auto text-[0.8125rem]">
            {c.history.map((h, i) => <li key={i} className="flex justify-between gap-3 border-t border-line py-1.5 first:border-0"><span className="truncate">{h.group}</span><span className="shrink-0 text-xs text-faint">{h.score !== 0 && (h.score > 0 ? 'liked, ' : 'ignored, ')}{when(h.at)}</span></li>)}
          </ul>
        ) : <p className="text-[0.8125rem] text-dim">Not sent to anybody yet.</p>}
      </div>
      <div className="flex flex-wrap gap-2">
        {c.status !== 'blacklisted' && <Button look="bad" icon={Ban} onClick={() => set({ status: 'blacklisted' }, 'Blacklisted. It is never sent or imported again')}>Blacklist</Button>}
        <Button look="bad" icon={Trash2} onClick={() => void remove()}>Delete</Button>
      </div>
      <SendNow item={sending ? { content: c } : null} onClose={() => (setSending(false), again())} />
      <Plan item={plan ? c : null} onClose={() => setPlan(false)} />
    </div>
  )
}

function AddDialog({ mode, onClose, cats, dropped }: { mode: 'files' | 'link' | 'joke' | null; onClose: () => void; cats: ContentPage['categories']; dropped: File[] | null }) {
  const [tab, setTab] = useState(mode ?? 'files')
  const [category, setCategory] = useState('random')
  const [share, setShare] = useState<number | null>(null)
  const [result, setResult] = useState<(Uploaded & { from?: File })[]>([])
  const [joke, setJoke] = useState('')
  const [link, setLink] = useState('')
  const [mine, setMine] = useState(false)
  const [job, setJob] = useState<number | null>(null)
  const [act, busy] = useAct()
  useEffect(() => {
    if (mode) setTab(mode)
  }, [mode])
  const files = (list: File[], force = false) =>
    void act(async () => {
      setShare(0)
      try {
        const r = await upload<Uploaded[]>('/api/content/upload', list.map((file) => ({ name: 'files', file })), { category, force: String(force) }, setShare)
        const named = r.map((x, i) => ({ ...x, from: list[i] }))
        setResult((old) => (force ? old.map((o) => named.find((n) => n.file === o.file) ?? o) : named))
        return r.filter((x) => x.result === 'added').length
      } finally {
        setShare(null)
      }
    }, (n) => (n ? `${plural(n, 'file')} added` : undefined))
  useEffect(() => {
    if (dropped?.length) files(dropped)
  }, [dropped]) // eslint-disable-line
  const close = () => (setResult([]), setJob(null), onClose())
  return (
    <Dialog open={!!mode} onClose={close} title="Add to the library" size="lg">
      <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
        <Segmented label="What to add" value={tab} onChange={setTab} options={[{ value: 'files', label: 'Files', icon: Clapperboard }, { value: 'link', label: 'Link', icon: Link2 }, { value: 'joke', label: 'Joke', icon: Text }]} />
        <Select label="Category" className="w-52" value={category} onChange={setCategory} options={cats.map((c) => ({ value: c.key, label: c.label }))} />
      </div>
      {tab === 'files' && (
        <>
          <Drop accept="image/*,video/*,.gif,.mkv" onFiles={(f) => files(f)} busy={share}>
            <span className="text-[0.8125rem] font-medium">Drop videos, pictures and GIFs here or click to choose</span>
            <span className="text-xs text-dim">Everything is checked, converted for Telegram and compared with what is already here.</span>
          </Drop>
          {share === 1 && <p role="status" className="mt-3 text-center text-xs text-dim">Uploaded. Converting now, videos take a moment.</p>}
          <ul className="mt-4 flex flex-col gap-1.5 text-[0.8125rem]">
            {result.map((r, i) => (
              <li key={i} className="flex items-center gap-2.5 rounded-lg border border-line px-3 py-2">
                {r.result === 'added' ? <Check className="size-4 shrink-0 text-ok" /> : r.result === 'duplicate' ? <Copy className="size-4 shrink-0 text-warn" /> : <X className="size-4 shrink-0 text-bad" />}
                <span className="min-w-0 grow"><b className="font-medium break-all">{r.file}</b><span className="block text-xs text-dim">{r.result === 'added' ? 'Added and approved' : r.result === 'duplicate' ? `Already here as item ${r.of} (${r.why})` : r.error}</span></span>
                {r.result === 'duplicate' && r.from && <Button size="sm" busy={busy} onClick={() => files([r.from!], true)}>Add anyway</Button>}
              </li>
            ))}
          </ul>
        </>
      )}
      {tab === 'joke' && (
        <form onSubmit={(e) => (e.preventDefault(), void act(() => send<{ result: string; of?: number }>('POST', '/api/content/joke', { text: joke, category }), (r) => (r.result === 'added' ? 'Joke added' : undefined)).then((r) => { if (r?.result === 'added') setJoke(''); else if (r) toast.info(`That joke is already here as item ${r.of}`) }))}>
          <Field label="The joke"><Area value={joke} maxLength={900} rows={4} onChange={(e) => setJoke(e.target.value)} placeholder="my sleep schedule and i are seeing other people" /></Field>
          <Button type="submit" look="solid" className="mt-3" busy={busy} disabled={!joke.trim()}>Add joke</Button>
        </form>
      )}
      {tab === 'link' && (job ? <ImportWatch id={job} onDone={() => (setJob(null), setLink(''), setMine(false))} /> : (
        <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void act(() => send<{ import: number; imports?: number[] }>('POST', '/api/content/link', { link, category, allowed: mine })).then((r) => {
          if (!r) return
          if ((r.imports?.length ?? 1) > 1) { toast.ok(`${r.imports!.length} reels are being fetched`); close() }
          else setJob(r.import)
        }) }}>
          <Field label="TikTok or Instagram links" hint="One public joke reel per line. Private or login-only posts are not possible, and nothing works around that."><Area value={link} onChange={(e) => setLink(e.target.value)} rows={5} placeholder="https://www.tiktok.com/@you/video/..." /></Field>
          <label className="flex items-start gap-3 rounded-lg border border-line p-3 text-[0.8125rem]">
            <input type="checkbox" className="mt-0.5 size-4 accent-[var(--solid)]" checked={mine} onChange={(e) => setMine(e.target.checked)} />
            <span>I made these posts, or their authors allowed me to share them.<span className="block text-xs text-dim">These platforms do not allow automatic collecting, so every link is your own decision. Approved reels are what the auto sender posts.</span></span>
          </label>
          <Button type="submit" look="solid" icon={Link2} className="self-start" busy={busy} disabled={!link.trim() || !mine}>{link.trim().includes('\n') ? 'Fetch these reels' : 'Fetch and preview'}</Button>
        </form>
      ))}
    </Dialog>
  )
}
/** Follows one link import, then shows it before it may join the queue. */
function ImportWatch({ id, onDone }: { id: number; onDone: () => void }) {
  const all = useApi<{ imports: Import[] }>('/api/sources', 1500)
  const job = all.data?.imports.find((i) => i.id === id)
  const item = useApi<Detail>(job?.content ? `/api/content/${job.content}` : null)
  const [act, busy] = useAct()
  const set = (status: Content['status'], text: string) => void act(() => edit([job!.content!], { status }), text).then(onDone)
  if (job?.error && !job.content)
    return <Notice tone="bad" icon={X} action={<span className="flex gap-1.5"><Button size="sm" onClick={() => void act(() => send('POST', `/api/imports/${id}/retry`))}>Try again</Button><Button size="sm" look="ghost" onClick={onDone}>Back</Button></span>}>{job.error}</Notice>
  if (!item.data) return <div role="status" className="flex flex-col items-center gap-3 py-10 text-[0.8125rem] text-dim"><Skeleton className="size-40" />Fetching and converting the video…</div>
  return (
    <div className="flex flex-col gap-4">
      <MediaView item={item.data} className="max-h-[50vh]" />
      <p className="text-[0.8125rem]">{item.data.title} <span className="text-dim">{item.data.attribution}</span></p>
      {item.data.status === 'pending' ? (
        <div className="flex gap-2"><Button look="solid" icon={Check} busy={busy} onClick={() => set('approved', 'Approved. It may be posted now')}>Looks good, add it</Button><Button icon={X} onClick={() => set('rejected', 'Rejected')}>Reject</Button><Button look="ghost" onClick={onDone}>Decide later</Button></div>
      ) : <Button className="self-start" onClick={onDone}>Add another</Button>}
    </div>
  )
}

function Storage() {
  const s = useApi<{ media: number; data: number; free: number; limit_mb: number; kinds: { kind: string; items: number; size: number }[]; sent_long_ago: number; rejected: number }>('/api/storage')
  const [act, busy] = useAct()
  const clean = async (what: string, name: string) => {
    if (await confirm({ title: 'Free up space?', body: `${name} Their fingerprints stay, so nothing is imported twice.`, yes: 'Clean up', bad: true }))
      await act(() => send<{ freed: number }>('POST', '/api/storage/cleanup', { what }, { sure: true }), (r) => `${bytes(r.freed)} freed`)
  }
  return (
    <Panel title="Storage" icon={HardDrive}>
      <Load of={s} skeleton={<Skeleton className="h-28" />}>
        {(d) => {
          const limit = d.limit_mb * 1048576
          return (
            <div className="flex flex-col gap-3 text-[0.8125rem]">
              <div>
                <div className="mb-1.5 flex justify-between"><span className="font-medium tabular-nums">{bytes(d.media)}</span><span className="text-dim">of {bytes(limit)}</span></div>
                <Meter value={d.media} max={limit} label="Space used by media" />
                <p className="mt-1.5 text-xs text-dim">{bytes(d.free)} free on this drive. The limit is in <Link to="/settings" className="text-accent2 hover:underline">Settings</Link>.</p>
              </div>
              <ul className="flex flex-col gap-1">{d.kinds.filter((k) => k.size > 0).sort((a, b) => b.size - a.size).map((k) => <li key={k.kind} className="flex justify-between"><span className="text-dim">{num(k.items)} {kindOf(k.kind).many.toLowerCase()}</span><span className="tabular-nums">{bytes(k.size)}</span></li>)}</ul>
              <div className="flex flex-col gap-1.5">
                <Button size="sm" busy={busy} disabled={!d.sent_long_ago} onClick={() => void clean('sent', 'Removes files that were sent more than 30 days ago, except favorites.')}>Sent long ago, {bytes(d.sent_long_ago)}</Button>
                <Button size="sm" busy={busy} disabled={!d.rejected} onClick={() => void clean('rejected', 'Removes the files of rejected and blacklisted items.')}>Rejected, {bytes(d.rejected)}</Button>
                <Button size="sm" look="ghost" icon={FolderSync} busy={busy} onClick={() => void clean('orphans', 'Removes files that no library item uses any more.')}>Find leftovers</Button>
              </div>
            </div>
          )
        }}
      </Load>
    </Panel>
  )
}

const VIEWS = [
  { value: 'approved', label: 'Ready' },
  { value: 'pending', label: 'Waiting' },
  { value: 'recent', label: 'Recently sent' },
  { value: 'rejected', label: 'Rejected' },
  { value: 'blacklisted', label: 'Blacklist' },
] as const
type View = (typeof VIEWS)[number]['value']

export default function LibraryPage() {
  const [params, setParams] = useSearchParams()
  const [view, setView] = useState<View>((params.get('view') as View) || 'approved')
  const [kind, setKind] = useState(params.get('kind') ?? '')
  const [q, setQ] = useState('')
  const [find, setFind] = useState('')
  const [category, setCategory] = useState('')
  const [loved, setLoved] = useState(false)
  const [sort, setSort] = useState('')
  const [n, setN] = useState(PAGE)
  const [list, setList] = useState(() => localStorage.getItem('library') === 'list')
  const [picked, setPicked] = useState<number[]>([])
  const last = useRef<number | null>(null)
  const [add, setAdd] = useState<'files' | 'link' | 'joke' | null>(null)
  const [dropped, setDropped] = useState<File[] | null>(null)
  const [sending, setSending] = useState<Content | null>(null)
  const [act] = useAct()
  const source = params.get('source')
  useEffect(() => {
    const t = setTimeout(() => setFind(q), 250)
    return () => clearTimeout(t)
  }, [q])
  useEffect(() => (setN(PAGE), setPicked([])), [view, kind, find, category, loved, sort, source])
  const sticker = kind === 'sticker'
  const data = useApi<ContentPage>(sticker ? '/api/content?limit=1' : `/api/content${query({ q: find, kind, category, source, favorite: loved || null, status: view === 'recent' ? null : view, sort: view === 'recent' ? 'recent' : sort, limit: Math.min(n, 200) })}`)
  const counts = data.data?.counts ?? []
  const waiting = counts.filter((c) => c.status === 'pending').reduce((a, c) => a + c.n, 0)
  const items = (data.data?.items ?? []).filter((c) => view !== 'recent' || c.last_sent)
  const cats = data.data?.categories ?? []
  const open = Number(params.get('id')) || null
  const show = (id: number | null) => setParams((p) => { id ? p.set('id', String(id)) : p.delete('id'); return p }, { replace: true })
  const pick = (id: number, range: boolean) => {
    if (range && last.current !== null) {
      const ids = items.map((c) => c.id)
      const [a, b] = [ids.indexOf(last.current), ids.indexOf(id)].sort((x, y) => x - y)
      if (a >= 0) return setPicked([...new Set([...picked, ...ids.slice(a, b + 1)])])
    }
    last.current = id
    setPicked(picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id])
  }
  const bulk = (set: SetC, text: string) => void act(() => edit(picked, set), text).then(() => 'status' in set && setPicked([]))
  const remove = async () => {
    if (await confirm({ title: `Delete ${plural(picked.length, 'item')}?`, body: 'Their files are removed from this computer.', yes: 'Delete', bad: true })) {
      await act(() => send('POST', '/api/content/delete', { ids: picked }, { sure: true }), 'Deleted')
      setPicked([])
    }
  }
  const setLayout = (v: string) => (setList(v === 'list'), localStorage.setItem('library', v))

  return (
    <Page wide title="Media Library" about="Everything the bot can post. Nothing leaves here without your approval." actions={<><Button icon={Text} onClick={() => setAdd('joke')}>Write a joke</Button><Button icon={Link2} onClick={() => setAdd('link')}>Import a link</Button><Button look="solid" icon={Clapperboard} onClick={() => setAdd('files')}>Upload</Button></>}>
      <div
        className="grid gap-5 xl:grid-cols-[1fr_16rem]"
        onDragOver={(e) => [...e.dataTransfer.types].includes('Files') && e.preventDefault()}
        onDrop={(e) => {
          if (!e.dataTransfer.files.length || e.defaultPrevented) return
          e.preventDefault()
          setDropped([...e.dataTransfer.files])
          setAdd('files')
        }}
      >
        <div className="min-w-0">
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <Segmented label="Show" value={view} onChange={setView} options={VIEWS.map((v) => ({ value: v.value, label: v.value === 'pending' && waiting ? <>Waiting <Badge tone="warn" className="ml-1">{waiting}</Badge></> : v.label }))} />
            <Segmented className="ml-auto" label="Layout" value={list ? 'list' : 'grid'} onChange={setLayout} options={[{ value: 'grid', label: '', hint: 'Grid', icon: LayoutGrid }, { value: 'list', label: '', hint: 'List', icon: List }]} />
          </div>
          <div className="mb-4 flex flex-wrap items-center gap-2">
            <SearchBox value={q} onChange={setQ} placeholder="Search names, captions and credits" className="min-w-52 grow sm:max-w-xs" />
            <Select label="Type" className="w-36" value={kind} onChange={setKind} options={[{ value: '', label: 'All types' }, ...['video', 'meme', 'picture', 'gif', 'joke', 'sticker'].map((k) => ({ value: k, label: KINDS[k].many, icon: KINDS[k].icon }))]} />
            <Select label="Category" className="w-44" value={category} onChange={setCategory} options={[{ value: '', label: 'Every category' }, ...cats.map((c) => ({ value: c.key, label: c.label }))]} />
            {view !== 'recent' && <Select label="Sort by" className="w-36" value={sort} onChange={setSort} options={[{ value: '', label: 'Newest' }, { value: 'oldest', label: 'Oldest' }, { value: 'rating', label: 'Best rated' }, { value: 'sent', label: 'Most sent' }, { value: 'size', label: 'Largest' }]} />}
            <Button look={loved ? 'soft' : 'line'} icon={Heart} aria-pressed={loved} aria-label="Only favorites" onClick={() => setLoved(!loved)} />
            {source && <Badge tone="accent">One source <button type="button" aria-label="Show every source" onClick={() => setParams((p) => (p.delete('source'), p))}><X className="size-3" /></button></Badge>}
            {!sticker && items.length > 0 && (
              <span className="ml-auto flex items-center gap-2 text-xs text-dim">
                {num(data.data?.total)} items
                <CheckBox label="Select all of these" on={items.every((c) => picked.includes(c.id))} some={picked.length > 0 && !items.every((c) => picked.includes(c.id))} onChange={(v) => setPicked(v ? items.map((c) => c.id) : [])} />
              </span>
            )}
          </div>

          {sticker ? <Stickers q={find} /> : (
            <Load of={data} skeleton={<div className="grid grid-cols-2 gap-3 sm:grid-cols-4">{Array.from({ length: 12 }, (_, i) => <Skeleton key={i} className="aspect-square" />)}</div>}>
              {(d) => !items.length ? (
                <Panel>
                  {view === 'pending' && !find && !kind && !category ? <Empty icon={CheckCheck} title="Nothing waits for you">New finds from the sources show up here first, unless you trust a source to approve by itself.</Empty>
                    : <Empty icon={Clapperboard} title="Nothing here" action={view === 'approved' && !find ? <Button look="solid" onClick={() => setAdd('files')}>Upload something</Button> : undefined}>{find || kind || category || loved || source ? 'No item fits these filters.' : view === 'recent' ? 'As soon as something is posted, it appears here.' : 'Upload files, write a joke, or turn on a source.'}</Empty>}
                </Panel>
              ) : (
                <>
                  {list ? (
                    <ul className="panel divide-y divide-line overflow-hidden">
                      {items.map((c) => <Row key={c.id} c={c} cat={cats.find((x) => x.key === c.category)?.label} on={picked.includes(c.id)} pick={(r) => pick(c.id, r)} open={() => show(c.id)} send={() => setSending(c)} recent={view === 'recent'} />)}
                    </ul>
                  ) : (
                    <ul className="grid grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-3">
                      {items.map((c) => <Tile key={c.id} c={c} on={picked.includes(c.id)} choosing={picked.length > 0} pick={(r) => pick(c.id, r)} open={() => show(c.id)} recent={view === 'recent'} />)}
                    </ul>
                  )}
                  {d.total > items.length && items.length < 200 && view !== 'recent' && <div className="mt-5 text-center"><Button onClick={() => setN(n + PAGE)}>Show more</Button></div>}
                  {d.total > 200 && items.length >= 200 && <p className="mt-5 text-center text-xs text-dim">Showing 200 of {num(d.total)}. Search or filter to find the rest.</p>}
                </>
              )}
            </Load>
          )}
        </div>
        <aside className="flex flex-col gap-4 xl:sticky xl:top-20 xl:self-start"><Storage /></aside>
      </div>

      <AnimatePresence>
        {picked.length > 0 && (
          <motion.div initial={{ y: 60, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: 60, opacity: 0 }} role="toolbar" aria-label="Actions for the chosen items" className="float fixed inset-x-3 bottom-4 z-40 mx-auto flex max-w-max flex-wrap items-center justify-center gap-1.5 rounded-2xl p-2">
            <span className="px-2 text-[0.8125rem] font-medium tabular-nums">{picked.length} chosen</span>
            {view !== 'approved' && <Button size="sm" look="solid" icon={Check} onClick={() => bulk({ status: 'approved' }, 'Approved')}>Approve</Button>}
            {view !== 'rejected' && <Button size="sm" icon={X} onClick={() => bulk({ status: 'rejected' }, 'Rejected')}>Reject</Button>}
            {view !== 'blacklisted' && <Button size="sm" icon={Ban} onClick={() => bulk({ status: 'blacklisted' }, 'Blacklisted')}>Blacklist</Button>}
            <Button size="sm" icon={Heart} onClick={() => bulk({ favorite: true }, 'Added to favorites')}>Favorite</Button>
            <Button size="sm" icon={Repeat} onClick={() => bulk({ resend: true }, 'These may be sent again')}>Allow again</Button>
            <Select size="sm" label="Move to a category" placeholder="Category" className="w-36" value="" onChange={(c) => bulk({ category: c }, 'Moved')} options={cats.map((c) => ({ value: c.key, label: c.label }))} />
            <Button size="sm" look="bad" icon={Trash2} aria-label="Delete the chosen items" onClick={() => void remove()} />
            <Button size="sm" look="ghost" icon={X} aria-label="Clear the selection" onClick={() => setPicked([])} />
          </motion.div>
        )}
      </AnimatePresence>
      <Dialog side open={!!open} onClose={() => show(null)} title="Library item">{open && <Details id={open} cats={cats} onClose={() => show(null)} />}</Dialog>
      <AddDialog mode={add} onClose={() => (setAdd(null), setDropped(null))} cats={cats} dropped={dropped} />
      <SendNow item={sending && { content: sending }} onClose={() => setSending(null)} />
    </Page>
  )
}

type CardProps = { c: Content; on: boolean; pick: (range: boolean) => void; open: () => void; recent: boolean }
function Tile({ c, on, choosing, pick, open, recent }: CardProps & { choosing: boolean }) {
  const [act] = useAct()
  const [playing, setPlaying] = useState(false)
  const clip = c.has_file && c.mime.startsWith('video/')
  const name = c.title || c.body || kindOf(c.kind).name
  const I = kindOf(c.kind).icon
  return (
    <li className={cx('group relative overflow-hidden rounded-xl border bg-surface transition-colors', on ? 'border-accent ring-1 ring-accent' : 'border-line hover:border-edge')}>
      <button type="button" aria-label={`Open ${name}`} onClick={(e) => (choosing || e.ctrlKey || e.metaKey || e.shiftKey ? pick(e.shiftKey) : open())} onMouseEnter={() => clip && setPlaying(true)} onMouseLeave={() => setPlaying(false)} className="block w-full text-left">
        <span className="relative block aspect-square">
          <Thumb item={c} className="absolute inset-0 size-full" />
          {/* Silent preview while the pointer rests on it. */}
          {playing && <video src={`/api/content/${c.id}/file`} autoPlay muted loop playsInline className="absolute inset-0 size-full bg-black object-cover" />}
          <span className="absolute bottom-2 left-2 flex items-center gap-1 rounded-md bg-black/65 px-1.5 py-0.5 text-2xs font-medium text-white backdrop-blur"><I className="size-3" />{c.duration ? `${Math.floor(c.duration / 60)}:${String(Math.round(c.duration % 60)).padStart(2, '0')}` : kindOf(c.kind).name}</span>
        </span>
        <span className="block px-2.5 py-2">
          <span className="block truncate text-xs font-medium">{name}</span>
          <span className="flex items-center gap-1.5 truncate text-2xs text-faint">{recent && c.last_sent ? <><Clock3 className="size-3" />sent {ago(c.last_sent)}</> : c.sends ? `sent ${plural(c.sends, 'time')}` : 'not sent yet'}{c.rating > 0 && <span className="text-warn">{'★'.repeat(c.rating)}</span>}</span>
        </span>
      </button>
      <span className={cx('absolute top-2 left-2 transition-opacity', on || choosing ? '' : 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100')}><CheckBox label={`Choose ${name}`} on={on} onChange={() => pick(false)} /></span>
      <span className="absolute top-1.5 right-1.5 flex gap-1">
        {c.status === 'pending' && <span className="flex gap-1"><Button size="sm" look="solid" icon={Check} aria-label={`Approve ${name}`} onClick={() => void act(() => edit([c.id], { status: 'approved' }), 'Approved')} /><Button size="sm" className="bg-surface" icon={X} aria-label={`Reject ${name}`} onClick={() => void act(() => edit([c.id], { status: 'rejected' }), 'Rejected')} /></span>}
        {c.favorite && c.status !== 'pending' && <span className="grid size-6 place-items-center rounded-md bg-black/60"><Heart className="size-3.5 text-[#ff7b8a]" fill="currentColor" aria-label="Favorite" /></span>}
      </span>
    </li>
  )
}
function Row({ c, cat, on, pick, open, send: fire, recent }: CardProps & { cat?: string; send: () => void }) {
  const [act] = useAct()
  const name = c.title || c.body || kindOf(c.kind).name
  return (
    <li className={cx('row-hover flex items-center gap-3 px-3 py-2', on && 'bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]')}>
      <CheckBox label={`Choose ${name}`} on={on} onChange={() => pick(false)} />
      <button type="button" onClick={(e) => (e.shiftKey ? pick(true) : open())} className="flex min-w-0 grow items-center gap-3 text-left">
        <Thumb item={c} className="size-11 shrink-0 rounded-lg [&_p]:hidden" />
        <span className="min-w-0 grow"><span className="block truncate text-[0.8125rem] font-medium">{name}</span><span className="block truncate text-xs text-dim">{[kindOf(c.kind).name, cat ?? title(c.category), c.duration && span(c.duration), c.size > 0 && bytes(c.size)].filter(Boolean).join(', ')}</span></span>
      </button>
      <span className="hidden w-32 shrink-0 text-right text-xs text-faint sm:block">{recent && c.last_sent ? when(c.last_sent) : c.sends ? `sent ${plural(c.sends, 'time')}` : 'not sent yet'}</span>
      {c.status === 'pending' ? <><Button size="sm" look="soft" icon={Check} aria-label={`Approve ${name}`} onClick={() => void act(() => edit([c.id], { status: 'approved' }), 'Approved')} /><Button size="sm" icon={X} aria-label={`Reject ${name}`} onClick={() => void act(() => edit([c.id], { status: 'rejected' }), 'Rejected')} /></> : <Button size="sm" look="ghost" icon={c.status === 'approved' ? Send : Play} aria-label={c.status === 'approved' ? `Send ${name}` : `Open ${name}`} onClick={c.status === 'approved' ? fire : open} />}
    </li>
  )
}
function Stickers({ q }: { q: string }) {
  const d = useApi<StickerData>('/api/stickers')
  return (
    <Load of={d}>
      {({ stickers }) => {
        const list: Sticker[] = stickers.filter((s) => `${s.name} ${s.collection} ${s.tags.join(' ')}`.toLowerCase().includes(q.toLowerCase()))
        return (
          <>
            <div className="mb-3"><Notice action={<Link to="/stickers" className="shrink-0 font-medium text-accent2 hover:underline">Open the studio</Link>}>Stickers have their own studio, with collections, feelings and cooldowns.</Notice></div>
            <ul className="grid grid-cols-[repeat(auto-fill,minmax(7rem,1fr))] gap-3">
              {list.map((s) => <li key={s.id}><Link to={`/stickers?id=${s.id}`} className="block rounded-xl border border-line bg-surface p-2 hover:border-edge"><StickerView sticker={s} className={cx('aspect-square w-full', !s.enabled && 'opacity-40')} /><span className="mt-1 block truncate text-center text-2xs text-dim">{s.name}</span></Link></li>)}
            </ul>
          </>
        )
      }}
    </Load>
  )
}
