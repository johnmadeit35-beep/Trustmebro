import { Check, ImageUp, Laugh, Moon, Paintbrush, RotateCcw, Sparkles, Trash2, Type } from 'lucide-react'
import { type ReactNode, useRef, useState } from 'react'
import { C, TimeChart } from '../charts.tsx'
import { cache, send, upload, useAct } from '../lib/api.ts'
import { clock, cx } from '../lib/format.ts'
import { LOOK, type Look, THEMES, applyLook, useLook } from '../lib/look.ts'
import { Mascot, useOwnMascot } from '../mascot.tsx'
import { saveLook } from '../shell.tsx'
import { Badge, Button, Page, Panel, Segmented, Slider, Toggle } from '../ui.tsx'

const ACCENTS = ['#8b5cf6', '#6d5dfc', '#4f8bff', '#22b8cf', '#2dd4a7', '#a3e635', '#f5b83d', '#ff8a4c', '#fb6f92', '#e25bd6']
const demo = Array.from({ length: 24 }, (_, i) => ({ at: 1_767_000_000 + i * 3600, a: Math.round(9 + 7 * Math.sin(i / 3.2)), b: Math.round(30 + 18 * Math.sin(i / 4 + 1)) }))

const Line = ({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) => (
  <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 py-3"><div className="min-w-0"><p className="text-[0.8125rem] font-medium">{label}</p>{hint && <p className="text-xs text-dim">{hint}</p>}</div><div className="w-full sm:w-72">{children}</div></div>
)
function Swatch({ color, on, pick }: { color: string; on: boolean; pick: () => void }) {
  return <button type="button" aria-label={`Accent ${color}`} aria-pressed={on} onClick={pick} className={cx('grid size-8 place-items-center rounded-full ring-offset-2 ring-offset-[var(--surface)] transition-shadow', on && 'ring-2 ring-[var(--text)]')} style={{ background: color }}>{on && <Check className="size-4 text-black/70" strokeWidth={3} />}</button>
}

export default function AppearancePage() {
  const look = useLook()
  const [act] = useAct()
  const set = (c: Partial<Look>) => void act(() => saveLook(c))
  /** Shows a change while a slider moves. It is saved when you let go. */
  const show = (c: Partial<Look>) => applyLook({ ...look, ...c })
  return (
    <Page title="Appearance" about="Make the headquarters yours. Everything is saved with the bot, so every browser looks the same." actions={<Button icon={RotateCcw} onClick={() => set(LOOK)}>Back to the original</Button>}>
      <section aria-label="Theme" role="radiogroup" className="grid grid-cols-2 gap-3 md:grid-cols-3 2xl:grid-cols-6">
        {THEMES.map((t) => {
          const [bg, panel, accent, second] = t.key === 'custom' ? [look.base, `color-mix(in oklab, ${look.base} 92%, white)`, look.accent || '#8b5cf6', look.accent || '#a78bfa'] : t.colors
          const on = look.theme === t.key
          return (
            <button key={t.key} type="button" role="radio" aria-checked={on} onClick={() => set({ theme: t.key, accent: t.key === 'custom' ? look.accent || '#8b5cf6' : '' })} className={cx('panel overflow-hidden p-0 text-left transition-colors', on ? 'border-accent' : 'hover:border-edge')}>
              <span aria-hidden className="flex h-24 gap-1.5 p-2" style={{ background: bg }}>
                <span className="w-1/4 rounded-md" style={{ background: panel }} />
                <span className="flex flex-1 flex-col gap-1.5"><span className="h-4 rounded-md" style={{ background: panel }} /><span className="relative flex-1 overflow-hidden rounded-md" style={{ background: panel }}><span className="absolute top-2 left-2 h-1.5 w-1/2 rounded-full" style={{ background: accent }} /><span className="absolute top-5 left-2 h-1.5 w-1/3 rounded-full opacity-70" style={{ background: second }} /><span className="absolute right-2 bottom-2 size-4 rounded-full" style={{ background: accent }} /></span></span>
              </span>
              <span className="block p-3"><span className="flex items-center justify-between gap-1 text-[0.8125rem] font-semibold">{t.name}{on && <Check className="size-4 text-accent2" />}</span><span className="mt-0.5 block text-xs text-dim">{t.about}</span></span>
            </button>
          )
        })}
      </section>
      <div className="grid items-start gap-5 xl:grid-cols-[minmax(0,1fr)_24rem]">
        <div className="flex flex-col gap-5">
          <Panel title="Colors" icon={Paintbrush}>
            <div className="divide-y divide-line">
              <Line label="Accent color" hint="Buttons, highlights and your own charts."><div className="flex flex-wrap items-center gap-2.5">{ACCENTS.map((c) => <Swatch key={c} color={c} on={look.accent.toLowerCase() === c} pick={() => set({ accent: c })} />)}<ColorBox label="Own accent" value={look.accent || '#8b5cf6'} onShow={(accent) => show({ accent })} onDone={(accent) => set({ accent })} />{look.accent && look.theme !== 'custom' && <Button size="sm" look="ghost" onClick={() => set({ accent: '' })}>Theme color</Button>}</div></Line>
              {look.theme === 'custom' && <Line label="Background color" hint="Panels follow it, light or dark."><ColorBox label="Background color" value={look.base} onShow={(base) => show({ base })} onDone={(base) => set({ base })} /></Line>}
              <Line label="Background"><Segmented className="w-full" label="Background" value={look.back} onChange={(back) => set({ back })} options={[{ value: 'aurora', label: 'Aurora' }, { value: 'grid', label: 'Grid' }, { value: 'dots', label: 'Dots' }, { value: 'plain', label: 'Plain' }]} /></Line>
              <Line label="Glass transparency" hint="How much of the background shines through."><Slider label="Glass transparency" value={look.glass} base={LOOK.glass} onChange={(glass) => show({ glass })} onDone={(glass) => set({ glass })} /></Line>
              <Line label="Chart colors" hint="Brand and High contrast also work with color blindness."><Segmented className="w-full" label="Chart colors" value={look.charts} onChange={(charts) => set({ charts })} options={[{ value: 'brand', label: 'Brand' }, { value: 'safe', label: 'High contrast' }, { value: 'accent', label: 'Accent' }]} /></Line>
            </div>
          </Panel>
          <Panel title="Layout and text" icon={Type}>
            <div className="divide-y divide-line">
              <Line label="Sidebar"><Segmented className="w-full" label="Sidebar" value={look.sidebar} onChange={(sidebar) => set({ sidebar })} options={[{ value: 'roomy', label: 'Roomy' }, { value: 'dense', label: 'Dense' }, { value: 'icons', label: 'Icons' }]} /></Line>
              <Line label="Font"><Segmented className="w-full" label="Font" value={look.font} onChange={(font) => set({ font })} options={[{ value: 'inter', label: 'Inter' }, { value: 'geist', label: 'Geist' }]} /></Line>
              <Line label="Font size" hint={`${look.size} pixels`}><Slider label="Font size" min={13} max={20} value={look.size} base={LOOK.size} onChange={(size) => show({ size })} onDone={(size) => set({ size })} /></Line>
              <Toggle label="Compact mode" hint="Less air, more information on one screen." on={look.compact} onChange={(compact) => set({ compact })} />
            </div>
          </Panel>
          <Panel title="Motion" icon={Sparkles}>
            <div className="divide-y divide-line">
              <Line label="Animation intensity" hint={look.motion === 0 ? 'Off' : `${look.motion} %`}><Slider label="Animation intensity" min={0} max={200} step={10} value={look.motion} base={LOOK.motion} disabled={look.reduced} onChange={(motion) => show({ motion })} onDone={(motion) => set({ motion })} /></Line>
              <Toggle label="Reduced motion" hint="No movement at all. Also on by itself when your system asks for it." on={look.reduced} onChange={(reduced) => set({ reduced })} />
            </div>
          </Panel>
        </div>
        <div className="flex flex-col gap-5 xl:sticky xl:top-20">
          <Panel title="Preview">
            <div className="flex flex-col gap-4">
              <div className="flex items-center gap-3">{look.mascot !== 'off' && <Mascot mood="chill" className="size-16 shrink-0" />}<div className="min-w-0"><p className="font-semibold tracking-tight">Trust me, it looks good</p><p className="text-[0.8125rem] text-dim">Normal text, <span className="text-faint">quiet text</span> and <a href="#preview" onClick={(e) => e.preventDefault()} className="font-medium text-accent2 underline-offset-2 hover:underline">a link</a>.</p></div></div>
              <div className="flex flex-wrap gap-2"><Button look="solid">Main</Button><Button look="soft">Soft</Button><Button>Line</Button><Button look="bad">Delete</Button></div>
              <div className="flex flex-wrap gap-1.5"><Badge tone="ok">Online</Badge><Badge tone="warn">Paused</Badge><Badge tone="bad">Failed</Badge><Badge tone="accent">Sarcastic</Badge></div>
              <TimeChart height={130} data={demo} tick={(t) => clock(t)} series={[{ key: 'b', name: 'Members', color: C.chat }, { key: 'a', name: 'Bot', color: C.bot }]} />
              <p className="text-2xs text-faint">Example numbers, only for this preview.</p>
            </div>
          </Panel>
          <MascotBox look={look} set={set} />
        </div>
      </div>
    </Page>
  )
}

function ColorBox({ value, onShow, onDone, label }: { value: string; onShow: (c: string) => void; onDone: (c: string) => void; label: string }) {
  const [v, setV] = useState<string | null>(null)
  return (
    <label className="flex h-8 cursor-pointer items-center gap-2 rounded-lg border border-line px-2 text-xs focus-within:border-accent">
      <input type="color" aria-label={label} value={value} className="size-5 cursor-pointer rounded border-0 bg-transparent p-0" onChange={(e) => (setV(e.target.value), onShow(e.target.value))} onBlur={() => (v && onDone(v), setV(null))} />
      <span className="font-mono">{value}</span>
    </label>
  )
}
function MascotBox({ look, set }: { look: Look; set: (c: Partial<Look>) => void }) {
  const own = useOwnMascot()
  const pick = useRef<HTMLInputElement>(null)
  const [act, busy] = useAct()
  const again = () => cache.invalidateQueries({ queryKey: ['/api/mascot'] })
  return (
    <Panel title="Mascot" icon={Laugh}>
      <Segmented className="w-full" label="Mascot" value={look.mascot} onChange={(mascot) => set({ mascot })} options={[{ value: 'full', label: 'Everywhere' }, { value: 'small', label: 'Small' }, { value: 'off', label: 'Hidden', icon: Moon }]} />
      <div className="mt-4 flex items-center gap-4">
        <Mascot mood="overconfident" className="size-20 shrink-0" />
        <div className="min-w-0 text-[0.8125rem]"><p className="text-dim">{own ? 'Your own picture is in use.' : 'The original frog changes its face with the mood of the bot. Your own picture always keeps one face.'}</p>
          <div className="mt-2 flex flex-wrap gap-2"><Button size="sm" icon={ImageUp} busy={busy} onClick={() => pick.current?.click()}>{own ? 'Replace' : 'Use my picture'}</Button>{own && <Button size="sm" look="ghost" icon={Trash2} onClick={() => void act(async () => (await send('DELETE', '/api/mascot'), again()), 'The frog is back')}>Remove</Button>}</div>
        </div>
      </div>
      <input ref={pick} type="file" hidden accept="image/png,image/jpeg,image/webp" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) void act(async () => (await upload('/api/mascot', [{ name: 'file', file: f }]), again()), 'New face, same attitude') }} />
    </Panel>
  )
}
