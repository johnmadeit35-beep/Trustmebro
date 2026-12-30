import { ArrowLeft, CheckCircle2, CircleSlash, Copy, Eye, LogOut, Pause, Play, RefreshCw, RotateCcw, Trash2, Users } from 'lucide-react'
import { useState } from 'react'
import { Link, useSearchParams } from 'react-router'
import { MOOD_NAMES, moodName, setMood } from '../control.tsx'
import { send, useAct, useApi } from '../lib/api.ts'
import { ago, cx, num, plural, when } from '../lib/format.ts'
import { useLive } from '../lib/live.ts'
import type { Group, Preset, SettingsPatch } from '../lib/types.ts'
import { Avatar, FEATURES, GroupChecks, KNOBS, KnobRow, LeftUntil, RARE, Stat, ToggleGrid, kindOf, merge, patchGroup, slotTitle, useGroups } from '../parts.tsx'
import { useSlotActions } from '../slots.tsx'
import { DuplicatesEditor, LimitsEditor, MoodEditor, SourcesEditor, TimingEditor } from '../tuning.tsx'
import { Badge, Button, Dialog, Dot, Empty, Load, Menu, Notice, Page, Panel, SearchBox, Segmented, Select, Slider, Tip, confirm } from '../ui.tsx'
import { Mascot } from '../mascot.tsx'

export const groupState = (g: Group): { text: string; tone: 'ok' | 'warn' | 'bad' | 'plain' | 'accent' } =>
  g.status !== 'active' ? { text: g.status === 'kicked' ? 'Removed' : 'Left', tone: 'bad' }
  : g.paused ? { text: g.paused_until ? `Paused, back ${ago(g.paused_until)}` : 'Paused', tone: 'warn' }
  : g.serious_until * 1000 > Date.now() ? { text: 'Being serious', tone: 'accent' }
  : g.observe_until * 1000 > Date.now() ? { text: 'Observing first', tone: 'accent' }
  : g.open ? { text: 'Active', tone: 'ok' } : { text: 'Quiet hours', tone: 'plain' }

function Detail({ g }: { g: Group }) {
  const [tab, setTab] = useState<'now' | 'do' | 'voice' | 'when' | 'limits' | 'content'>('now')
  const [copy, setCopy] = useState(false)
  const [to, setTo] = useState<number[]>([])
  const [act, busy] = useAct()
  const presets = useApi<Preset[]>('/api/presets').data ?? []
  const slots = useSlotActions()
  const demo = useLive((l) => l.status?.mode === 'demo')
  const s = g.settings
  const gone = g.status !== 'active'
  // Show the change at once. The server's answer replaces it a moment later.
  const [ahead, setAhead] = useState<SettingsPatch | null>(null)
  const shown = ahead ? merge(s, ahead) : s
  const set = (change: SettingsPatch) => {
    setAhead((a) => merge(a ?? {}, change) as SettingsPatch)
    void act(() => patchGroup(g.id, change)).then(() => setTimeout(() => setAhead(null), 400))
  }
  const own = Object.keys(g.own).length
  const pause = (minutes: number | null, text: string) => void act(() => send('POST', `/api/groups/${g.id}/pause`, { minutes }), text)
  const perms: [string, boolean, string][] = [
    ['Messages', g.permissions.text, 'Without this it can only read.'],
    ['Photos', g.permissions.photos, 'Needed for pictures and memes.'],
    ['Videos', g.permissions.videos, 'Needed for videos.'],
    ['Stickers and GIFs', g.permissions.stickers && g.permissions.gifs, 'Needed for stickers and GIFs.'],
    ['Reads the chat', g.permissions.reads_all, 'Privacy mode in BotFather is on. It sees only messages that address it.'],
    ['Sees reactions', g.permissions.sees_reactions, 'Telegram shows reactions only to bots that are admins.'],
  ]
  return (
    <div className="flex min-w-0 flex-col gap-5">
      <section className="panel overflow-hidden">
        <div className="flex flex-wrap items-center gap-4 p-5">
          <Avatar name={g.title} src={g.photo ? `/api/groups/${g.id}/photo` : undefined} className="size-14 rounded-2xl text-xl" />
          <div className="min-w-0 grow basis-52">
            <h2 className="truncate text-lg font-semibold tracking-tight">{g.title}</h2>
            <p className="flex flex-wrap items-center gap-x-2 text-xs text-dim"><Dot tone={groupState(g).tone} />{groupState(g).text}<span aria-hidden>·</span>{plural(g.members, 'known member')}<span aria-hidden>·</span>joined {ago(g.joined_at)}</p>
          </div>
          <div className="flex flex-wrap gap-2">
            {gone ? (
              <Button look="bad" icon={Trash2} onClick={async () => (await confirm({ title: `Forget ${g.title}?`, body: 'Deletes its settings, memories and history from this computer.', yes: 'Delete', bad: true })) && void act(() => send('DELETE', `/api/groups/${g.id}`, undefined, { sure: true }), 'Deleted')}>Delete its data</Button>
            ) : g.paused ? (
              <Button look="solid" icon={Play} onClick={() => pause(null, 'Back in this group')}>Resume</Button>
            ) : (
              <Menu trigger={<Button icon={Pause}>Pause</Button>} items={[[60, 'For 1 hour'], [480, 'For 8 hours'], [1440, 'For a day'], [0, 'Until I resume it']].map(([m, l]) => ({ label: String(l), run: () => pause(Number(m), 'Paused in this group') }))} />
            )}
            <Menu
              trigger={<Button look="ghost" aria-label="More for this group">More</Button>}
              items={[
                { label: 'Copy settings to other groups', icon: Copy, run: () => setCopy(true) },
                { label: 'Check permissions again', icon: RefreshCw, disabled: gone || demo, run: () => void act(() => send('POST', `/api/groups/${g.id}/refresh`, {}), 'Checked') },
                { label: 'Reset to the defaults', icon: RotateCcw, disabled: !own, run: async () => (await confirm({ title: 'Reset this group?', body: 'All its own settings go back to the defaults. Memories stay.', yes: 'Reset', bad: true })) && void act(() => send('POST', `/api/groups/${g.id}/reset`, {}, { sure: true }), 'Back to the defaults') },
                'line',
                { label: 'Leave the group', icon: LogOut, bad: true, disabled: gone || demo, run: async () => (await confirm({ title: `Leave ${g.title}?`, body: 'The bot leaves on Telegram. Somebody has to add it again.', yes: 'Leave', bad: true })) && void act(() => send('POST', `/api/groups/${g.id}/leave`, {}, { sure: true }), 'It left the group') },
              ]}
            />
          </div>
        </div>
        <div className="grid grid-cols-2 gap-px border-t border-line bg-line sm:grid-cols-4 [&>*]:bg-[color-mix(in_srgb,var(--surface)_96%,transparent)] [&>*]:px-5 [&>*]:py-3">
          <Stat label="Sent today" value={num(g.today.sent)} note={`${num(g.today.spontaneous)} unasked`} />
          <Stat label="Last activity" value={<span className="text-base">{ago(g.last_activity)}</span>} />
          <Stat label="Mood" value={<span className="flex items-center gap-1.5 text-base"><Mascot mood={g.mood} still drawn className="-my-2 size-8" />{moodName(g.mood)}</span>} note={g.mood_until ? <>until <LeftUntil at={g.mood_until} /></> : undefined} />
          <Stat label="Next post" value={<span className="text-base">{g.next ? <LeftUntil at={g.next.due_at} /> : 'none'}</span>} note={g.next ? kindOf(g.next.kind).name : 'nothing planned'} />
        </div>
      </section>
      {g.blocked && !gone && <Notice tone="warn" icon={CircleSlash}>The bot holds back here: {g.blocked}</Notice>}
      <Segmented label="Part of the settings" value={tab} onChange={setTab} options={[{ value: 'now', label: 'Status' }, { value: 'do', label: 'What it does' }, { value: 'voice', label: 'Voice' }, { value: 'when', label: 'Schedule' }, { value: 'limits', label: 'Limits' }, { value: 'content', label: 'Content' }]} />
      {tab === 'now' && (
        <div className="grid gap-5 lg:grid-cols-2">
          <Panel title="Permissions" hint={`Checked ${ago(g.permissions.checked)}`}>
            <ul className="flex flex-col divide-y divide-line text-[0.8125rem]">
              {perms.map(([n, ok, why]) => (
                <li key={n} className="flex items-start gap-2.5 py-2">
                  {ok ? <CheckCircle2 className="mt-0.5 size-4 shrink-0 text-ok" /> : <CircleSlash className="mt-0.5 size-4 shrink-0 text-warn" />}
                  <span className="min-w-0"><span className="font-medium">{n}</span>{!ok && <span className="block text-xs text-dim">{why}</span>}</span>
                </li>
              ))}
            </ul>
          </Panel>
          <Panel title="Right now">
            <div className="flex flex-col gap-4 text-[0.8125rem]">
              {g.next && (
                <div className="flex items-center gap-3 rounded-lg border border-line p-3">
                  <div className="min-w-0 grow"><div className="truncate font-medium">{slotTitle({ ...g.next, group: g.title })}</div><div className="text-xs text-dim">{when(g.next.due_at)}</div></div>
                  {slots.menu({ ...g.next, group: g.title })}
                </div>
              )}
              <div className="flex items-center justify-between gap-3">
                <span>Mood for the next 6 hours</span>
                <Select label="Mood" className="w-44" value={g.mood_fixed ?? ''} onChange={(m) => void act(() => setMood(g.id, m || null, 6), m ? `${moodName(m)} for 6 hours` : 'Back to the mood plan')} options={[{ value: '', label: 'Follow the plan' }, ...MOOD_NAMES.map((m) => ({ value: m, label: moodName(m) }))]} />
              </div>
              <p className="text-dim">Personality: <b className="text-text">{s.preset || 'Custom'}</b>. {own ? <>This group has {plural(own, 'own choice')}, everything else follows the defaults.</> : 'Everything follows the defaults.'}</p>
              <Link to={`/intelligence?id=${g.id}`} className="flex items-center gap-1.5 text-accent2 hover:underline"><Eye className="size-3.5" />What it learned about this group</Link>
            </div>
          </Panel>
        </div>
      )}
      {tab === 'do' && (
        <Panel title="What it does here" hint="A dot marks a choice that differs from the defaults.">
          <ToggleGrid items={FEATURES} value={shown} own={g.own} onChange={(k, v) => set({ [k]: v })} />
          <div className="mt-5 mb-1 flex justify-between text-[0.8125rem]"><span className="font-medium">Rare events, chance per day</span><output className="font-mono tabular-nums">{Math.round(shown.rare.chance)}%</output></div>
          <Slider label="Chance of a rare event per day" value={Math.round(shown.rare.chance)} onDone={(chance) => set({ rare: { chance } })} />
          <div className="mt-2"><ToggleGrid items={RARE} value={shown.rare} own={g.own.rare as Record<string, unknown>} onChange={(k, v) => set({ rare: { [k]: v } })} /></div>
        </Panel>
      )}
      {tab === 'voice' && (
        <Panel title="Voice in this group" actions={'personality' in g.own && <Button size="sm" icon={RotateCcw} onClick={() => set({ personality: null, preset: null } as SettingsPatch)}>Follow the defaults</Button>}>
          <div className="mb-5 flex gap-1.5 overflow-x-auto pb-1">
            {presets.map((p) => <Tip key={p.name} text={p.about}><button type="button" onClick={() => set({ preset: p.name, personality: p.personality })} className={cx('h-8 shrink-0 rounded-full border px-3 text-xs font-medium', shown.preset === p.name ? 'border-transparent bg-solid text-on' : 'border-line text-dim hover:text-text')}>{p.name}</button></Tip>)}
          </div>
          <div className="grid gap-x-10 lg:grid-cols-2">
            {KNOBS.map((k) => <div key={k.title} className="mb-4"><h3 className="label mb-1">{k.title}</h3>{k.knobs.map((x) => <KnobRow key={x.key} knob={x} value={shown.personality[x.key]} onDone={(v) => set({ preset: 'Custom', personality: { [x.key]: v } })} />)}</div>)}
          </div>
          <h3 className="label mb-3">Mood plan</h3>
          <MoodEditor s={shown} set={set} />
        </Panel>
      )}
      {tab === 'when' && <Panel title="Schedule of this group"><TimingEditor s={shown} set={set} /></Panel>}
      {tab === 'limits' && <Panel title="Cooldowns and limits" hint="How present the bot may be. The safest way to keep it welcome."><LimitsEditor s={shown} set={set} /></Panel>}
      {tab === 'content' && (
        <>
          <Panel title="Allowed content"><SourcesEditor s={shown} set={set} /></Panel>
          <Panel title="Duplicates" hint="What this group already saw is never sent again, unless you allow it for one item."><DuplicatesEditor s={shown} set={set} /></Panel>
        </>
      )}
      <Dialog open={copy} onClose={() => setCopy(false)} title="Copy settings" about="Copies only the settings. Memories, members and history never move between groups." footer={<Button look="solid" busy={busy} disabled={!to.length} onClick={() => void act(() => send('POST', `/api/groups/${g.id}/copy`, { from: g.id, to }, { sure: true }), 'Settings copied').then(() => setCopy(false))}>Copy to {to.length}</Button>}>
        <GroupChecks value={to} onChange={setTo} skip={g.id} />
      </Dialog>
      {slots.dialogs}
    </div>
  )
}

export default function GroupsPage() {
  const groups = useGroups()
  const [params, setParams] = useSearchParams()
  const [q, setQ] = useState('')
  const id = Number(params.get('id'))
  const bot = useLive((l) => l.status?.bot)
  return (
    <Page wide title="Groups" about="Every group is its own world, with its own rules, mood and memories.">
      <Load of={groups}>
        {(all) => {
          if (!all.length)
            return (
              <Panel>
                <Empty icon={Users} title="No groups yet" action={bot ? <a className="font-medium text-accent2 hover:underline" href={`https://t.me/${bot.username}?startgroup=true`} target="_blank" rel="noreferrer">Add @{bot.username} to a group</a> : <Link to="/settings" className="font-medium text-accent2 hover:underline">Connect the bot first</Link>}>
                  Add the bot to a group in Telegram and it shows up here by itself.
                </Empty>
              </Panel>
            )
          const g = all.find((x) => x.id === id)
          const list = all.filter((x) => x.title.toLowerCase().includes(q.toLowerCase()))
          const pick = g ?? all[0]
          return (
            <div className="grid gap-5 lg:grid-cols-[19rem_1fr]">
              <div className={cx('flex-col gap-3 lg:sticky lg:top-20 lg:flex lg:max-h-[calc(100dvh-7rem)] lg:self-start', g ? 'hidden' : 'flex')}>
                {all.length > 5 && <SearchBox value={q} onChange={setQ} placeholder="Find a group" />}
                <ul className="flex flex-col gap-1.5 overflow-y-auto">
                  {list.map((x) => (
                    <li key={x.id}>
                      <button type="button" aria-current={x.id === pick.id} onClick={() => setParams({ id: String(x.id) })} className={cx('flex w-full items-center gap-3 rounded-xl border p-2.5 text-left transition-colors', x.id === pick.id ? 'border-line bg-surface lg:border-[color-mix(in_srgb,var(--accent)_50%,transparent)]' : 'border-transparent hover:bg-hover')}>
                        <span className="relative">
                          <Avatar name={x.title} src={x.photo ? `/api/groups/${x.id}/photo` : undefined} className="size-10 rounded-xl" />
                          <Dot tone={groupState(x).tone} className="absolute -right-0.5 -bottom-0.5 size-2.5 ring-2 ring-bg" />
                        </span>
                        <span className="min-w-0 grow">
                          <span className="block truncate text-[0.8125rem] font-medium">{x.title}</span>
                          <span className="block truncate text-xs text-dim">{groupState(x).text}{x.next && <>, next {ago(x.next.due_at)}</>}</span>
                        </span>
                        {x.today.sent > 0 && <Badge>{x.today.sent}</Badge>}
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
              <div className={cx('min-w-0', !g && 'hidden lg:block')}>
                <Button look="ghost" icon={ArrowLeft} className="mb-3 lg:hidden!" onClick={() => setParams({})}>All groups</Button>
                <Detail key={pick.id} g={pick} />
              </div>
            </div>
          )
        }}
      </Load>
    </Page>
  )
}
