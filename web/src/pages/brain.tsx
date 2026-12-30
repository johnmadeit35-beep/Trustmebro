import { Check, Eye, Globe, RotateCcw, Save, Undo2, Users } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { Link } from 'react-router'
import { Preview } from '../lab.tsx'
import { cache, send, useAct, useApi } from '../lib/api.ts'
import { cx } from '../lib/format.ts'
import type { Personality, Preset, Provider, Settings } from '../lib/types.ts'
import { GroupChecks, KNOBS, KnobRow, useGroups, words } from '../parts.tsx'
import { AiEditor, type Ai } from '../models.tsx'
import { Badge, Button, Dialog, Field, Input, Load, Notice, Page, Panel, Tip } from '../ui.tsx'

const same = (a: Personality, b: Personality) => (Object.keys(b) as (keyof Personality)[]).every((k) => a[k] === b[k])

function Lab({ saved, factory }: { saved: Settings; factory: Settings }) {
  const presets = useApi<Preset[]>('/api/presets').data ?? []
  const [p, setP] = useState(saved.personality)
  const [past, setPast] = useState<Personality[]>([])
  const [scope, setScope] = useState<'all' | 'some' | null>(null)
  const [some, setSome] = useState<number[]>([])
  const [name, setName] = useState<string | null>(null)
  const [act, busy] = useAct()
  const groups = useGroups().data ?? []
  const base = JSON.stringify(saved.personality)
  // Another window may have saved something new. Take it over unless this one has unsaved changes.
  useEffect(() => {
    if (!past.length) setP(JSON.parse(base) as Personality)
  }, [base]) // eslint-disable-line
  const change = (next: Partial<Personality>) => {
    setPast((h) => [...h.slice(-40), p])
    setP({ ...p, ...next })
  }
  const undo = () => {
    const last = past.at(-1)
    if (last) (setP(last), setPast(past.slice(0, -1)))
  }
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === 'z' && !(e.target as HTMLElement).closest('input:not([type=range]),textarea')) (e.preventDefault(), undo())
    }
    addEventListener('keydown', key)
    return () => removeEventListener('keydown', key)
  })
  const preset = presets.find((x) => same(p, x.personality))?.name ?? 'Custom'
  const dirty = !same(p, saved.personality)
  const w = words(p)
  const differing = groups.filter((g) => 'personality' in g.own)
  const apply = async (everywhere: boolean) => {
    const settings = { personality: p, preset }
    const ok = await act(async () => {
      if (everywhere) {
        await send('PATCH', '/api/defaults', { settings, groups: differing.map((g) => g.id), defaults: true })
        // Groups follow the defaults again, instead of keeping an old copy.
        for (const g of differing) await send('PATCH', `/api/groups/${g.id}`, { personality: null, preset: null })
      } else await send('PATCH', '/api/defaults', { settings, groups: some, defaults: false })
      await cache.invalidateQueries({ queryKey: ['/api/defaults'] })
      return true
    }, everywhere ? 'Live in every group' : 'Applied')
    if (ok) (setScope(null), everywhere && setPast([]))
  }
  return (
    <div className="grid gap-5 xl:grid-cols-[1fr_24rem]">
      <Panel
        title="Behavior"
        hint={<>Preset: <b className="text-text">{preset}</b>. Changes stay here until you apply them.</>}
        actions={
          <>
            <Button size="sm" icon={Undo2} disabled={!past.length} onClick={undo} tip="Undo the last change (Ctrl Z)">Undo</Button>
            <Button size="sm" icon={RotateCcw} disabled={same(p, factory.personality)} onClick={() => change(factory.personality)}>Defaults</Button>
            <Button size="sm" icon={Save} onClick={() => setName('')}>Save as preset</Button>
          </>
        }
      >
        <div className="mb-5 flex gap-1.5 overflow-x-auto pb-1">
          {[...presets.map((x) => x.name), 'Custom'].map((n) => (
            <Tip key={n} text={n === 'Custom' ? 'Your own mix. It appears as soon as you move a slider.' : presets.find((x) => x.name === n)!.about}>
              <button type="button" disabled={n === 'Custom'} onClick={() => change(presets.find((x) => x.name === n)!.personality)} className={cx('h-8 shrink-0 rounded-full border px-3 text-xs font-medium transition-colors', preset === n ? 'border-transparent bg-solid text-on' : 'border-line text-dim enabled:hover:border-edge enabled:hover:text-text disabled:opacity-50')}>{n}</button>
            </Tip>
          ))}
        </div>
        <div className="grid gap-x-10 gap-y-6 lg:grid-cols-2">
          {KNOBS.map((s, i) => (
            <fieldset key={s.title} className={i === 0 ? 'lg:row-span-2' : ''}>
              <legend className="label mb-1">{s.title}</legend>
              {s.knobs.map((k) => (
                <KnobRow key={k.key} knob={k} value={p[k.key]} base={saved.personality[k.key]} onDone={(v) => change({ [k.key]: v })} />
              ))}
            </fieldset>
          ))}
        </div>
      </Panel>
      <div className="flex min-w-0 flex-col gap-5 xl:sticky xl:top-20 xl:self-start">
        <Panel title="Preview" icon={Eye}>
          <Preview personality={p} />
        </Panel>
        <Panel title="What this does right now">
          <ul className="flex flex-col gap-1.5 text-[0.8125rem] text-dim">
            <li>Remarks up to <b className="text-text">{w.remark} words</b>, real answers up to <b className="text-text">{w.answer}</b></li>
            <li>Speaks unasked at <b className="text-text">{((saved.reply_chance * (p.reply_frequency / 50) ** 2)).toFixed(1)}%</b> of ordinary messages</li>
            <li>Sticker chance <b className="text-text">{((saved.sticker_chance * (p.sticker_frequency / 50) ** 2)).toFixed(1)}%</b>, model temperature <b className="text-text">{(0.2 + p.creativity / 100).toFixed(2)}</b></li>
            <li>Reads the last <b className="text-text">{p.context_window} messages</b> and types for up to <b className="text-text">{p.typing_delay} s</b></li>
          </ul>
          <p className="mt-3 border-t border-line pt-3 text-xs text-faint">No slider can touch privacy, safety or what a member asked for. Those rules live in the code.</p>
        </Panel>
        <div className={cx('float flex flex-wrap items-center gap-2 p-3 transition-opacity', !dirty && 'opacity-60')}>
          <span className="grow text-[0.8125rem] font-medium">{dirty ? 'Not applied yet' : 'Same as live'}</span>
          <Button icon={Users} onClick={() => setScope('some')}>Some groups</Button>
          <Button look="solid" icon={Globe} disabled={!dirty && !differing.length} onClick={() => setScope('all')}>Everywhere</Button>
        </div>
      </div>
      <Dialog open={scope === 'all'} onClose={() => setScope(null)} size="sm" title="Apply everywhere?" footer={<Button look="solid" icon={Check} busy={busy} onClick={() => void apply(true)}>Apply to all groups</Button>}>
        <p className="text-dim">This becomes the default for every group, also for new ones.{differing.length > 0 && <> It replaces the own personality of <b className="text-text">{differing.map((g) => g.title).join(', ')}</b>.</>}</p>
      </Dialog>
      <Dialog open={scope === 'some'} onClose={() => setScope(null)} title="Apply to groups" about="The other groups and the defaults stay as they are." footer={<Button look="solid" icon={Check} busy={busy} disabled={!some.length} onClick={() => void apply(false)}>Apply to {some.length}</Button>}>
        <GroupChecks value={some} onChange={setSome} />
      </Dialog>
      <Dialog
        open={name !== null}
        onClose={() => setName(null)}
        size="sm"
        title="Save as a preset"
        footer={<Button look="solid" icon={Save} busy={busy} disabled={!name?.trim()} onClick={() => void act(async () => (await send('POST', '/api/presets', { name, about: 'Your own preset', personality: p }), await cache.invalidateQueries({ queryKey: ['/api/presets'] })), 'Preset saved').then(() => setName(null))}>Save</Button>}
      >
        <Field label="Name"><Input autoFocus value={name ?? ''} maxLength={40} onChange={(e) => setName(e.target.value)} placeholder="Tuesday energy" /></Field>
      </Dialog>
    </div>
  )
}

export default function BrainPage() {
  const d = useApi<{ settings: Settings; factory: Settings }>('/api/defaults')
  const ai = useApi<{ providers: Provider[]; ai: Ai; roles: string[] }>('/api/providers')
  const none = useMemo(() => ai.data && !ai.data.providers.some((p) => p.enabled), [ai.data])
  return (
    <Page wide title="AI Brain" about="How the bot thinks and how it sounds. Every control here changes real behavior.">
      {none && <Notice tone="warn" action={<Link to="/providers" className="shrink-0 font-medium text-accent2 hover:underline">Add a provider</Link>}>No AI model is connected, so the bot answers from its scripted lines. It works, but it is not very clever.</Notice>}
      <Load of={d}>{(d) => <Lab saved={d.settings} factory={d.factory} />}</Load>
      <Panel title="Model, reasoning and limits" hint="Intelligence is not a slider. It is the model you choose, how much it may read and how much it may spend.">
        <Load of={ai}>{(a) => <AiEditor data={a} />}</Load>
      </Panel>
      {ai.data?.ai.free_only === false && <Badge tone="warn">Paid models are allowed</Badge>}
    </Page>
  )
}
