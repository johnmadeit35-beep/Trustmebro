import { ChevronsLeft, ChevronsRight, CircleUser, Command as Cmd, FlaskConical, LogOut, Menu as MenuIcon, Moon, Octagon, Play, RotateCcw, Search, VolumeX, WifiOff, X } from 'lucide-react'
import { Command } from 'cmdk'
import { AnimatePresence, motion } from 'motion/react'
import { Dialog as D } from 'radix-ui'
import { Suspense, useEffect, useState } from 'react'
import { NavLink, Outlet, useLocation, useNavigate } from 'react-router'
import { MOOD_NAMES, MainSwitch, STATE, control, moodName, setMood, stateText, useControls } from './control.tsx'
import { send, useAct, useApi } from './lib/api.ts'
import { bytes, cx, percent } from './lib/format.ts'
import { useLive } from './lib/live.ts'
import { LOOK, THEMES, applyLook, useLook } from './lib/look.ts'
import type { Group, Overview } from './lib/types.ts'
import { Mascot, faceOf } from './mascot.tsx'
import { NAV, ROUTES } from './nav.ts'
import { Badge, Button, Dot, Kbd, Menu, Meter, Skeleton, Tip } from './ui.tsx'

export const saveLook = (change: object) => {
  const look = { ...useLook.getState(), ...change }
  applyLook(look)
  return send('PUT', '/api/appearance', look)
}
export const signOut = async () => {
  await send('POST', '/api/logout').catch(() => {})
  location.reload()
}

function Sidebar({ icons, onPick, narrow }: { icons: boolean; onPick?: () => void; narrow?: () => void }) {
  const { status, metrics } = useLive()
  const look = useLook()
  const owner = useApi<Overview>('/api/overview').data?.profile?.name
  const tone = status ? STATE[status.state].tone : 'plain'
  const dense = look.sidebar === 'dense'
  return (
    <div className="flex h-full flex-col">
      <div className={cx('flex items-center gap-3 px-3 pt-4 pb-3', icons && 'flex-col px-0')}>
        <NavLink to="/" onClick={onPick} aria-label="TrustMeBro HQ, overview" className="relative shrink-0">
          {look.mascot === 'off' ? (
            <span className="grid size-10 place-items-center rounded-xl bg-solid text-sm font-bold text-on">T</span>
          ) : (
            <span className={cx('grid place-items-end overflow-hidden rounded-xl border border-line bg-[radial-gradient(circle_at_50%_20%,color-mix(in_srgb,var(--accent)_38%,transparent),transparent_75%)]', look.mascot === 'full' && !icons ? 'size-12' : 'size-10')}>
              <Mascot mood={faceOf(status)} className="h-[92%] w-full" />
            </span>
          )}
          <Dot tone={tone} live={status?.state === 'online'} className="absolute -right-0.5 -bottom-0.5 size-2.5 ring-2 ring-side" />
        </NavLink>
        {!icons && (
          <div className="min-w-0 grow">
            <div className="truncate font-semibold tracking-tight">
              TrustMeBro <span className="text-accent2">HQ</span>
            </div>
            <div className="truncate text-xs text-dim">{stateText(status)}</div>
          </div>
        )}
        {narrow && <Button look="ghost" size="sm" icon={icons ? ChevronsRight : ChevronsLeft} aria-label={icons ? 'Show the names' : 'Show icons only'} onClick={narrow} />}
      </div>
      <nav aria-label="Main" className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
        {NAV.map((s) => (
          <div key={s.section} className={dense ? 'mt-2' : 'mt-4'}>
            {icons ? <div className="mx-3 mb-1.5 h-px bg-line first:hidden" /> : <div className="label px-2.5 pb-1">{s.section}</div>}
            {s.items.map((r) => {
              const link = (
                <NavLink
                  key={r.path}
                  to={r.path}
                  end={r.path === '/'}
                  onClick={onPick}
                  className={({ isActive }) =>
                    cx(
                      'group relative flex items-center gap-2.5 rounded-lg text-[0.8125rem] font-medium transition-colors',
                      icons ? 'mx-auto size-10 justify-center' : cx('px-2.5', dense ? 'h-7.5' : 'h-9'),
                      isActive ? 'text-text' : 'text-dim hover:bg-hover hover:text-text',
                    )
                  }
                >
                  {({ isActive }) => (
                    <>
                      {isActive && <motion.span layoutId={onPick ? 'nav-m' : 'nav'} transition={{ type: 'spring', stiffness: 480, damping: 40 }} className="absolute inset-0 rounded-lg border border-line bg-[linear-gradient(100deg,color-mix(in_srgb,var(--accent)_20%,transparent),color-mix(in_srgb,var(--accent)_5%,transparent))]" />}
                      <r.icon className={cx('relative size-4 shrink-0 transition-colors', isActive ? 'text-accent2' : 'text-faint group-hover:text-dim')} />
                      {!icons && <span className="relative truncate">{r.name}</span>}
                    </>
                  )}
                </NavLink>
              )
              return icons ? (
                <Tip key={r.path} text={r.name} side="right">
                  <span className="block">{link}</span>
                </Tip>
              ) : (
                link
              )
            })}
          </div>
        ))}
      </nav>
      <div className={cx('border-t border-line p-3', icons && 'px-0')}>
        {!icons && metrics && (
          <NavLink to="/analytics" onClick={onPick} className="mb-2.5 grid grid-cols-2 gap-3 rounded-lg px-1 py-1 text-2xs text-dim hover:text-text">
            <span>
              <span className="mb-1 flex justify-between"><span>CPU</span><span className="tabular-nums">{Math.round(metrics.cpu)}%</span></span>
              <Meter value={metrics.cpu} max={100} label="CPU use" />
            </span>
            <span>
              <span className="mb-1 flex justify-between gap-1 whitespace-nowrap"><span className="truncate">Memory</span><span className="tabular-nums">{bytes(metrics.ram)}</span></span>
              <Meter value={metrics.ram} max={metrics.ram_total} label="Memory use" />
            </span>
          </NavLink>
        )}
        <Menu
          align="start"
          trigger={
            <button type="button" aria-label="Owner menu" className={cx('row-hover flex w-full items-center gap-2.5 rounded-lg p-1.5 text-left', icons && 'justify-center')}>
              <span className="grid size-8 shrink-0 place-items-center rounded-full bg-[linear-gradient(135deg,var(--solid),var(--accent2))] text-xs font-bold text-on">{(owner || 'O').slice(0, 1).toUpperCase()}</span>
              {!icons && (
                <span className="min-w-0">
                  <span className="block truncate text-[0.8125rem] font-medium">{owner || 'Owner'}</span>
                  <span className="block text-2xs text-faint">{status?.mode === 'demo' ? 'Demo mode' : 'Production'}</span>
                </span>
              )}
            </button>
          }
          items={[
            { label: 'Profile and settings', icon: CircleUser, run: () => (onPick?.(), GO.to('/settings')) },
            { label: 'Next theme', icon: Moon, run: () => void saveLook({ theme: THEMES[(THEMES.findIndex((t) => t.key === look.theme) + 1) % 5].key, accent: '' }) },
            'line',
            { label: 'Sign out', icon: LogOut, run: () => void signOut() },
          ]}
        />
      </div>
    </div>
  )
}
/** Lets menus outside React's tree of links move to another page. */
const GO = { to: (_: string) => {} }

function Palette({ open, close }: { open: boolean; close: () => void }) {
  const go = useNavigate()
  const c = useControls()
  const [act] = useAct()
  const groups = useApi<Group[]>(open ? '/api/groups' : null).data
  const pick = (f: () => void) => () => (close(), f())
  const item = 'flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-[0.8125rem] data-[selected=true]:bg-[color-mix(in_srgb,var(--accent)_18%,transparent)]'
  const head = '[&_[cmdk-group-heading]]:label [&_[cmdk-group-heading]]:px-3 [&_[cmdk-group-heading]]:pt-3 [&_[cmdk-group-heading]]:pb-1.5'
  return (
    <D.Root open={open} onOpenChange={(o) => !o && close()}>
      <D.Portal>
        <D.Overlay className="fixed inset-0 z-[70] bg-black/50 backdrop-blur-[3px]" />
        <D.Content aria-describedby={undefined} className="float fixed inset-x-3 top-[12vh] z-[70] mx-auto max-w-xl overflow-hidden rounded-2xl outline-none">
          <D.Title className="sr-only">Command palette</D.Title>
          <Command loop>
            <div className="flex items-center gap-3 border-b border-line px-4">
              <Search className="size-4 text-faint" />
              <Command.Input autoFocus placeholder="Go somewhere or do something" className="h-13 grow bg-transparent outline-none" />
              <Kbd>Esc</Kbd>
            </div>
            <Command.List className="max-h-[52vh] overflow-y-auto p-1.5">
              <Command.Empty className="py-10 text-center text-dim">Nothing matches. Skill issue.</Command.Empty>
              <Command.Group heading="Actions" className={head}>
                {c.status?.stopped || c.status?.paused ? (
                  <Command.Item className={item} onSelect={pick(() => void act(() => control(c.status!.stopped ? 'start' : 'resume'), 'The bot is back'))}><Play className="size-4 text-ok" />{c.status.stopped ? 'Start the bot' : 'Resume the bot'}</Command.Item>
                ) : (
                  <Command.Item className={item} onSelect={pick(() => void act(() => control('pause', 60), 'Paused for an hour'))}><Moon className="size-4 text-faint" />Pause for an hour</Command.Item>
                )}
                <Command.Item className={item} onSelect={pick(c.silent)}><VolumeX className="size-4 text-faint" />{c.status?.silent ? 'End silent mode' : 'Silent mode'}</Command.Item>
                <Command.Item className={item} onSelect={pick(c.restart)}><RotateCcw className="size-4 text-faint" />Restart the connection</Command.Item>
                <Command.Item className={item} onSelect={pick(c.stop)}><Octagon className="size-4 text-bad" />Emergency stop</Command.Item>
                <Command.Item className={item} value="sign out log out" onSelect={pick(() => void signOut())}><LogOut className="size-4 text-faint" />Sign out</Command.Item>
              </Command.Group>
              <Command.Group heading="Pages" className={head}>
                {ROUTES.map((r) => (
                  <Command.Item key={r.path} value={`${r.name} ${r.words}`} className={item} onSelect={pick(() => void go(r.path))}><r.icon className="size-4 text-faint" />{r.name}</Command.Item>
                ))}
              </Command.Group>
              {!!groups?.length && (
                <Command.Group heading="Groups" className={head}>
                  {groups.map((g) => (
                    <Command.Item key={g.id} value={`group ${g.title} ${g.id}`} className={item} onSelect={pick(() => void go(`/groups?id=${g.id}`))}><span className="size-4 text-center text-faint">#</span>{g.title}</Command.Item>
                  ))}
                </Command.Group>
              )}
              <Command.Group heading="Mood, everywhere, for 6 hours" className={head}>
                {MOOD_NAMES.map((m) => (
                  <Command.Item key={m} value={`mood ${m}`} className={item} onSelect={pick(() => void act(() => setMood(0, m, 6), `The mood is ${moodName(m)} for 6 hours`))}><Mascot mood={m} still drawn className="-my-1 size-7" />{moodName(m)}</Command.Item>
                ))}
              </Command.Group>
              <Command.Group heading="Themes" className={head}>
                {THEMES.map((t) => (
                  <Command.Item key={t.key} value={`theme ${t.name}`} className={item} onSelect={pick(() => void saveLook({ theme: t.key, accent: t.key === 'custom' ? '#8b5cf6' : '' }))}><span className="size-4 rounded-full border border-edge" style={{ background: `linear-gradient(135deg, ${t.colors[0]} 50%, ${t.colors[2]} 50%)` }} />{t.name}</Command.Item>
                ))}
              </Command.Group>
            </Command.List>
          </Command>
        </D.Content>
      </D.Portal>
    </D.Root>
  )
}

function Jobs() {
  const jobs = Object.values(useLive((l) => l.jobs))
  const sim = useLive((l) => l.sim)
  const at = useLocation().pathname
  const all = [...jobs.map((j) => ({ key: j.job, title: j.title, done: j.done, total: j.total }))]
  if (sim?.state === 'running' && at !== '/simulator') all.push({ key: 'sim', title: sim.kind === 'battle' ? 'Model battle' : `Simulation: ${sim.name}`, done: sim.done, total: sim.total })
  return (
    <AnimatePresence>
      {all.map((j) => (
        <motion.div key={j.key} initial={{ opacity: 0, y: -8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} className="hidden w-44 md:block" role="status">
          <div className="flex justify-between gap-2 text-2xs text-dim">
            <span className="truncate">{j.title}</span>
            <span className="tabular-nums">{percent(j.total ? j.done / j.total : 0)}</span>
          </div>
          <Meter value={j.done} max={j.total || 1} label={j.title} warn={2} bad={2} />
        </motion.div>
      ))}
    </AnimatePresence>
  )
}

export function Shell() {
  const { connected, tried, status } = useLive()
  const look = useLook()
  const [menu, setMenu] = useState(false)
  const [palette, setPalette] = useState(false)
  const at = useLocation()
  const go = useNavigate()
  GO.to = (p) => void go(p)
  const here = ROUTES.find((r) => r.path === at.pathname)
  const icons = look.sidebar === 'icons'
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setPalette((p) => !p)
      }
    }
    addEventListener('keydown', key)
    return () => removeEventListener('keydown', key)
  }, [])
  // With braces: scrollTo returns a promise in current browsers, and React would call it as a cleanup function.
  useEffect(() => { scrollTo(0, 0) }, [at.pathname])
  return (
    <div className="min-h-dvh">
      <div className="ambient" aria-hidden />
      <a href="#main" className="fixed top-2 left-2 z-[110] -translate-y-20 rounded-lg bg-solid px-3 py-2 text-on focus:translate-y-0">Skip to the content</a>
      <aside className={cx('fixed inset-y-0 left-0 z-30 hidden border-r border-line bg-[color-mix(in_srgb,var(--side)_92%,transparent)] backdrop-blur-xl transition-[width] duration-300 ease-spring lg:block', icons ? 'w-16' : 'w-[15rem]')}>
        <Sidebar icons={icons} narrow={() => void saveLook({ sidebar: icons ? LOOK.sidebar : 'icons' })} />
      </aside>
      <D.Root open={menu} onOpenChange={setMenu}>
        <AnimatePresence>
          {menu && (
            <D.Portal forceMount>
              <D.Overlay asChild forceMount><motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="fixed inset-0 z-40 bg-black/60 lg:hidden" /></D.Overlay>
              <D.Content asChild forceMount aria-describedby={undefined}>
                <motion.div initial={{ x: '-100%' }} animate={{ x: 0 }} exit={{ x: '-100%' }} transition={{ type: 'spring', stiffness: 420, damping: 42 }} className="fixed inset-y-0 left-0 z-40 w-72 border-r border-line bg-side lg:hidden">
                  <D.Title className="sr-only">Menu</D.Title>
                  <Button look="ghost" icon={X} aria-label="Close the menu" onClick={() => setMenu(false)} className="absolute top-4 right-2 z-10" />
                  <Sidebar icons={false} onPick={() => setMenu(false)} />
                </motion.div>
              </D.Content>
            </D.Portal>
          )}
        </AnimatePresence>
      </D.Root>
      <div className={cx('flex min-h-dvh flex-col transition-[padding] duration-300 ease-spring', icons ? 'lg:pl-16' : 'lg:pl-[15rem]')}>
        <header className="sticky top-0 z-20 flex h-14 items-center gap-3 border-b border-line bg-[color-mix(in_srgb,var(--bg)_72%,transparent)] px-3 backdrop-blur-xl sm:px-6">
          <Button look="ghost" icon={MenuIcon} aria-label="Open the menu" className="lg:hidden" onClick={() => setMenu(true)} />
          <span className="truncate text-[0.8125rem] font-medium text-dim">{here?.name ?? 'TrustMeBro HQ'}</span>
          {status?.mode === 'demo' && (
            <Tip text="Everything here is made up. Nothing reaches Telegram. Switch to production in Settings.">
              <span><Badge tone="frog" icon={FlaskConical}>Demo</Badge></span>
            </Tip>
          )}
          <div className="ml-auto flex items-center gap-2 sm:gap-3">
            <Jobs />
            <button type="button" onClick={() => setPalette(true)} aria-label="Open the command palette" className="field hidden h-9 w-60 items-center gap-2 py-0 text-faint md:flex">
              <Search className="size-3.5" />
              <span className="grow truncate text-left text-[0.8125rem]">Search or jump to</span>
              <Kbd>Ctrl K</Kbd>
            </button>
            <Button look="ghost" icon={Cmd} aria-label="Open the command palette" className="md:hidden" onClick={() => setPalette(true)} />
            <MainSwitch />
          </div>
        </header>
        {tried && !connected && (
          <div role="alert" className="flex items-center justify-center gap-2 bg-[color-mix(in_srgb,var(--warn)_16%,var(--bg))] px-4 py-2 text-[0.8125rem] text-warn">
            <WifiOff className="size-4" /> The connection to TrustMeBro is gone. Trying again.
          </div>
        )}
        {status?.problem && connected && status.state !== 'no_token' && (
          <div role="alert" className="bg-[color-mix(in_srgb,var(--bad)_14%,var(--bg))] px-4 py-2 text-center text-[0.8125rem] text-bad">{status.problem}</div>
        )}
        <main id="main" tabIndex={-1} className="flex-1 px-3 py-5 outline-none sm:px-6 sm:py-6">
          <Suspense fallback={<Skeleton className="mx-auto h-[60vh] max-w-[1360px]" />}>
            <motion.div key={at.pathname} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.22, ease: [0.32, 0.72, 0, 1] }}>
              <Outlet />
            </motion.div>
          </Suspense>
        </main>
      </div>
      <Palette open={palette} close={() => setPalette(false)} />
    </div>
  )
}
