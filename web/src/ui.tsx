import { cx } from './lib/format.ts'
import { useToasts } from './lib/toast.ts'
import { AlertTriangle, Check, CheckCircle2, ChevronDown, Info, Loader2, Search, Upload, X, XCircle, type LucideIcon } from 'lucide-react'
import { AnimatePresence, motion } from 'motion/react'
import { AlertDialog, Dialog as D, DropdownMenu, Select as S, Slider as SL, Switch as SW, ToggleGroup, Tooltip as T } from 'radix-ui'
import { type ComponentProps, type ReactNode, useEffect, useId, useRef, useState } from 'react'
import { create } from 'zustand'

type Kind = 'solid' | 'soft' | 'ghost' | 'line' | 'bad' | 'frog'
const LOOKS: Record<Kind, string> = {
  solid: 'bg-solid text-on shadow-[inset_0_1px_0_rgb(255_255_255/0.18),0_6px_18px_-8px_var(--accent)] hover:brightness-110',
  soft: 'bg-[color-mix(in_srgb,var(--accent)_15%,transparent)] text-accent2 hover:bg-[color-mix(in_srgb,var(--accent)_24%,transparent)]',
  ghost: 'text-dim hover:bg-hover hover:text-text',
  line: 'border border-line bg-hover text-text hover:border-edge',
  bad: 'bg-[color-mix(in_srgb,var(--bad)_14%,transparent)] text-bad hover:bg-[color-mix(in_srgb,var(--bad)_24%,transparent)]',
  frog: 'bg-frog text-[#0b0f06] hover:brightness-105 [[data-tone=light]_&]:text-white',
}
type ButtonProps = ComponentProps<'button'> & { look?: Kind; size?: 'sm' | 'md' | 'lg'; icon?: LucideIcon; busy?: boolean; tip?: string }
export function Button({ look = 'line', size = 'md', icon: I, busy, tip, className, children, disabled, ...rest }: ButtonProps) {
  const b = (
    <button
      type="button"
      disabled={disabled || busy}
      aria-busy={busy || undefined}
      aria-label={!children && tip ? tip : undefined}
      className={cx(
        'inline-flex shrink-0 select-none items-center justify-center gap-1.5 rounded-lg font-medium whitespace-nowrap transition-[background,border-color,color,filter,transform] duration-150 active:scale-[0.975] disabled:pointer-events-none disabled:opacity-45',
        size === 'sm' ? (children ? 'h-7 px-2.5 text-xs' : 'size-7') : size === 'lg' ? (children ? 'h-11 px-5 text-[0.9375rem]' : 'size-11') : children ? 'h-9 px-3.5 text-[0.8125rem]' : 'size-9',
        LOOKS[look],
        className,
      )}
      {...rest}
    >
      {busy ? <Loader2 className="size-4 animate-spin" /> : I && <I className={size === 'sm' ? 'size-3.5' : 'size-4'} strokeWidth={2} />}
      {children}
    </button>
  )
  return tip ? <Tip text={tip}>{b}</Tip> : b
}

export function Tip({ text, children, side = 'top' }: { text: ReactNode; children: ReactNode; side?: 'top' | 'right' | 'bottom' | 'left' }) {
  return (
    <T.Root>
      <T.Trigger asChild>{children}</T.Trigger>
      <T.Portal>
        <T.Content side={side} sideOffset={6} collisionPadding={8} className="float z-[90] max-w-64 rounded-lg px-2.5 py-1.5 text-xs leading-snug text-text">
          {text}
        </T.Content>
      </T.Portal>
    </T.Root>
  )
}

export function Panel({ className, title, hint, actions, children, flush, icon: I, ...rest }: Omit<ComponentProps<'section'>, 'title'> & { title?: ReactNode; hint?: ReactNode; actions?: ReactNode; flush?: boolean; icon?: LucideIcon }) {
  return (
    <section className={cx('panel flex min-w-0 flex-col', className)} {...rest}>
      {(title || actions) && (
        <header className="flex min-h-12 flex-wrap items-center justify-between gap-x-4 gap-y-2 px-4 pt-3 pb-2">
          <div className="flex min-w-0 items-center gap-2.5">
            {I && <I className="size-4 shrink-0 text-accent2" />}
            <div className="min-w-0">
              <h2 className="truncate text-[0.9375rem] font-semibold tracking-tight">{title}</h2>
              {hint && <p className="text-xs text-dim">{hint}</p>}
            </div>
          </div>
          {actions && <div className="flex flex-wrap items-center gap-1.5">{actions}</div>}
        </header>
      )}
      <div className={cx('min-h-0 flex-1', !flush && (title || actions ? 'px-4 pb-4' : 'p-4'))}>{children}</div>
    </section>
  )
}

export function Page({ title, about, actions, children, wide }: { title: string; about?: ReactNode; actions?: ReactNode; children: ReactNode; wide?: boolean }) {
  useEffect(() => {
    document.title = `${title} · TrustMeBro HQ`
  }, [title])
  return (
    <div className={cx('mx-auto flex w-full flex-col gap-5', wide ? 'max-w-[1720px]' : 'max-w-[1360px]')}>
      <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-3">
        <div className="min-w-0">
          <h1 className="text-[1.375rem] leading-tight font-semibold tracking-[-0.02em]">{title}</h1>
          {about && <p className="mt-1 max-w-2xl text-[0.8125rem] text-dim">{about}</p>}
        </div>
        {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
      </div>
      {children}
    </div>
  )
}

export type Tone = 'plain' | 'accent' | 'ok' | 'warn' | 'bad' | 'frog'
const TONES: Record<Tone, string> = {
  plain: 'bg-hover text-dim',
  accent: 'bg-[color-mix(in_srgb,var(--accent)_16%,transparent)] text-accent2',
  ok: 'bg-[color-mix(in_srgb,var(--ok)_14%,transparent)] text-ok',
  warn: 'bg-[color-mix(in_srgb,var(--warn)_14%,transparent)] text-warn',
  bad: 'bg-[color-mix(in_srgb,var(--bad)_14%,transparent)] text-bad',
  frog: 'bg-[color-mix(in_srgb,var(--frog)_14%,transparent)] text-frog',
}
export function Badge({ tone = 'plain', children, className, icon: I }: { tone?: Tone; children: ReactNode; className?: string; icon?: LucideIcon }) {
  return (
    <span className={cx('inline-flex h-5 shrink-0 items-center gap-1 rounded-md px-1.5 text-2xs font-semibold whitespace-nowrap', TONES[tone], className)}>
      {I && <I className="size-3" />}
      {children}
    </span>
  )
}
export function Dot({ tone = 'ok', live, className }: { tone?: Tone; live?: boolean; className?: string }) {
  const c = { plain: 'bg-faint text-faint', accent: 'bg-accent text-accent', ok: 'bg-ok text-ok', warn: 'bg-warn text-warn', bad: 'bg-bad text-bad', frog: 'bg-frog text-frog' }[tone]
  return <span aria-hidden className={cx('inline-block size-2 shrink-0 rounded-full', c, live && 'animate-breathe', className)} />
}

export function Field({ label, hint, error, children, className }: { label: ReactNode; hint?: ReactNode; error?: string; children: ReactNode; className?: string }) {
  return (
    <label className={cx('flex min-w-0 flex-col gap-1.5', className)}>
      <span className="text-[0.8125rem] font-medium">{label}</span>
      {children}
      {error ? <span className="text-xs text-bad">{error}</span> : hint && <span className="text-xs text-dim">{hint}</span>}
    </label>
  )
}
export const Input = ({ className, ...p }: ComponentProps<'input'>) => <input autoComplete="off" spellCheck={false} className={cx('field h-9', className)} {...p} />
export const Area = ({ className, ...p }: ComponentProps<'textarea'>) => <textarea className={cx('field min-h-20 resize-y', className)} {...p} />
/** Keeps what is typed until the field is left or Enter is pressed, then reports the number. */
export function NumberInput({ value, onDone, min, max, step, unit, className, label }: { value: number; onDone: (n: number) => void; min?: number; max?: number; step?: number; unit?: string; className?: string; label: string }) {
  const [text, setText] = useState(String(value))
  useEffect(() => setText(String(value)), [value])
  const done = () => {
    const n = Number(text)
    if (text === '' || !Number.isFinite(n)) return setText(String(value))
    const v = Math.min(max ?? Infinity, Math.max(min ?? -Infinity, n))
    setText(String(v))
    if (v !== value) onDone(v)
  }
  return (
    <span className={cx('field flex h-9 items-center gap-1.5 py-0', className)}>
      <input aria-label={label} type="number" inputMode="decimal" min={min} max={max} step={step} value={text} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => e.key === 'Enter' && done()} className="w-full min-w-0 bg-transparent tabular-nums outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none" />
      {unit && <span className="shrink-0 text-xs text-faint">{unit}</span>}
    </span>
  )
}
export function SearchBox({ value, onChange, placeholder = 'Search', className }: { value: string; onChange: (v: string) => void; placeholder?: string; className?: string }) {
  return (
    <div className={cx('relative', className)}>
      <Search className="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-faint" />
      <input type="search" aria-label={placeholder} placeholder={placeholder} value={value} onChange={(e) => onChange(e.target.value)} className="field h-9 pr-8 pl-8.5 [&::-webkit-search-cancel-button]:hidden" />
      {value && (
        <button type="button" aria-label="Clear the search" onClick={() => onChange('')} className="absolute top-1/2 right-2 -translate-y-1/2 rounded p-1 text-faint hover:text-text">
          <X className="size-3.5" />
        </button>
      )}
    </div>
  )
}

export function Switch({ on, onChange, label, disabled, small }: { on: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean; small?: boolean }) {
  return (
    <SW.Root
      checked={on}
      onCheckedChange={onChange}
      disabled={disabled}
      aria-label={label}
      className={cx('relative shrink-0 rounded-full border border-line bg-[color-mix(in_srgb,var(--text)_9%,transparent)] transition-colors data-[state=checked]:border-transparent data-[state=checked]:bg-solid disabled:opacity-45', small ? 'h-4.5 w-8' : 'h-5.5 w-10')}
    >
      <SW.Thumb className={cx('block translate-x-0.5 rounded-full bg-white shadow-sm transition-transform duration-200 ease-spring', small ? 'size-3.5 data-[state=checked]:translate-x-[0.9375rem]' : 'size-4.5 data-[state=checked]:translate-x-[1.1875rem]')} />
    </SW.Root>
  )
}
export function Toggle({ label, hint, on, onChange, disabled, badge }: { label: ReactNode; hint?: ReactNode; on: boolean; onChange: (v: boolean) => void; disabled?: boolean; badge?: ReactNode }) {
  const id = useId()
  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <div className="min-w-0" id={id}>
        <div className="flex items-center gap-2 text-[0.8125rem] font-medium">
          {label} {badge}
        </div>
        {hint && <div className="text-xs text-dim">{hint}</div>}
      </div>
      <Switch on={on} onChange={onChange} disabled={disabled} label={typeof label === 'string' ? label : 'Turn on or off'} />
    </div>
  )
}

/** Moves freely while dragging and reports the final value once. */
export function Slider({ value, onChange, onDone, min = 0, max = 100, step = 1, label, disabled, base, className }: { value: number; onChange?: (v: number) => void; onDone?: (v: number) => void; min?: number; max?: number; step?: number; label: string; disabled?: boolean; base?: number; className?: string }) {
  const [v, setV] = useState(value)
  const dragging = useRef(false)
  useEffect(() => {
    if (!dragging.current) setV(value)
  }, [value])
  return (
    <SL.Root
      value={[v]}
      min={min}
      max={max}
      step={step}
      disabled={disabled}
      onValueChange={([x]) => {
        dragging.current = true
        setV(x)
        onChange?.(x)
      }}
      onValueCommit={([x]) => {
        dragging.current = false
        onDone?.(x)
      }}
      className={cx('group relative flex h-5 w-full touch-none items-center select-none data-disabled:opacity-45', className)}
    >
      <SL.Track className="relative h-1.5 grow rounded-full bg-[color-mix(in_srgb,var(--text)_10%,transparent)]">
        <SL.Range className="absolute h-full rounded-full bg-[linear-gradient(90deg,var(--solid),var(--accent2))]" />
        {base !== undefined && <span aria-hidden className="absolute top-1/2 h-3 w-0.5 -translate-y-1/2 rounded bg-edge" style={{ left: `${((base - min) / (max - min)) * 100}%` }} />}
      </SL.Track>
      <SL.Thumb aria-label={label} className="block size-4 rounded-full border-2 border-[var(--solid)] bg-white shadow-md transition-transform group-hover:scale-110 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent2" />
    </SL.Root>
  )
}
/** Two handles for "between A and B". */
export function Range({ value, onDone, min, max, step = 0.5, labels }: { value: [number, number]; onDone: (v: [number, number]) => void; min: number; max: number; step?: number; labels: [string, string] }) {
  const [v, setV] = useState(value)
  const [a, b] = value
  useEffect(() => setV([a, b]), [a, b])
  return (
    <SL.Root value={v} min={min} max={max} step={step} onValueChange={(x) => setV(x as [number, number])} onValueCommit={(x) => onDone(x as [number, number])} className="group relative flex h-5 w-full touch-none items-center select-none">
      <SL.Track className="relative h-1.5 grow rounded-full bg-[color-mix(in_srgb,var(--text)_10%,transparent)]">
        <SL.Range className="absolute h-full rounded-full bg-[linear-gradient(90deg,var(--solid),var(--accent2))]" />
      </SL.Track>
      {labels.map((l) => (
        <SL.Thumb key={l} aria-label={l} className="block size-4 rounded-full border-2 border-[var(--solid)] bg-white shadow-md transition-transform group-hover:scale-110" />
      ))}
    </SL.Root>
  )
}

export type Option<V extends string = string> = { value: V; label: ReactNode; hint?: ReactNode; icon?: LucideIcon; disabled?: boolean }
export function Select<V extends string>({ value, onChange, options, label, placeholder = 'Choose', className, size = 'md', disabled }: { value: V | ''; onChange: (v: V) => void; options: Option<V>[]; label: string; placeholder?: string; className?: string; size?: 'sm' | 'md'; disabled?: boolean }) {
  // Radix reserves the empty value for "nothing chosen", so an empty option travels as "~".
  const wrap = (v: string) => v || '~'
  const has = options.some((o) => o.value === value)
  return (
    <S.Root value={has ? wrap(value) : ''} onValueChange={(v) => onChange((v === '~' ? '' : v) as V)} disabled={disabled}>
      <S.Trigger aria-label={label} className={cx('field flex items-center justify-between gap-2 py-0 text-left disabled:opacity-45', size === 'sm' ? 'h-7 rounded-md px-2 text-xs' : 'h-9', className)}>
        <span className="truncate">
          <S.Value placeholder={<span className="text-faint">{placeholder}</span>} />
        </span>
        <ChevronDown className="size-3.5 shrink-0 text-faint" />
      </S.Trigger>
      <S.Portal>
        <S.Content position="popper" sideOffset={5} collisionPadding={10} className="float z-[80] max-h-(--radix-select-content-available-height) min-w-(--radix-select-trigger-width) overflow-hidden">
          <S.Viewport className="p-1">
            {options.map((o) => (
              <S.Item key={o.value} value={wrap(o.value)} disabled={o.disabled} className="relative flex cursor-pointer items-center gap-2 rounded-md py-1.5 pr-8 pl-2.5 text-[0.8125rem] outline-none data-disabled:opacity-40 data-highlighted:bg-hover data-[state=checked]:text-accent2">
                {o.icon && <o.icon className="size-3.5 shrink-0 text-faint" />}
                <div className="min-w-0">
                  <S.ItemText>{o.label}</S.ItemText>
                  {o.hint && <div className="max-w-72 text-xs whitespace-normal text-dim">{o.hint}</div>}
                </div>
                <S.ItemIndicator className="absolute right-2">
                  <Check className="size-3.5" />
                </S.ItemIndicator>
              </S.Item>
            ))}
          </S.Viewport>
        </S.Content>
      </S.Portal>
    </S.Root>
  )
}

export function Segmented<V extends string>({ value, onChange, options, label, size = 'md', className }: { value: V; onChange: (v: V) => void; options: Option<V>[]; label: string; size?: 'sm' | 'md'; className?: string }) {
  const id = useId()
  return (
    <ToggleGroup.Root type="single" value={value} onValueChange={(v) => v && onChange(v as V)} aria-label={label} className={cx('inline-flex max-w-full overflow-x-auto rounded-lg border border-line bg-[color-mix(in_srgb,var(--bg)_55%,transparent)] p-0.5 [scrollbar-width:none]', className)}>
      {options.map((o) => (
        <ToggleGroup.Item key={o.value} value={o.value} disabled={o.disabled} aria-label={[o.label, o.hint].find((x): x is string => !!x && typeof x === 'string')} title={o.label ? undefined : String(o.hint ?? '')} className={cx('relative flex grow items-center justify-center gap-1.5 rounded-md font-medium whitespace-nowrap text-dim transition-colors hover:text-text data-[state=on]:text-text disabled:opacity-40', size === 'sm' ? 'h-6 px-2 text-xs' : 'h-7.5 px-3 text-[0.8125rem]')}>
          {value === o.value && <motion.span layoutId={id} transition={{ type: 'spring', stiffness: 520, damping: 38 }} className="absolute inset-0 rounded-md border border-line bg-raised shadow-sm" />}
          {o.icon && <o.icon className="relative size-3.5" />}
          {o.label && <span className="relative">{o.label}</span>}
        </ToggleGroup.Item>
      ))}
    </ToggleGroup.Root>
  )
}

export function Chips({ options, value, onChange, label }: { options: Option[]; value: string[]; onChange: (v: string[]) => void; label: string }) {
  return (
    <ToggleGroup.Root type="multiple" value={value} onValueChange={onChange} aria-label={label} className="flex flex-wrap gap-1.5">
      {options.map((o) => (
        <ToggleGroup.Item key={o.value} value={o.value} disabled={o.disabled} className="inline-flex h-7 items-center gap-1.5 rounded-full border border-line px-2.5 text-xs font-medium text-dim transition-colors hover:border-edge hover:text-text data-[state=on]:border-transparent data-[state=on]:bg-[color-mix(in_srgb,var(--accent)_22%,transparent)] data-[state=on]:text-accent2">
          {o.icon && <o.icon className="size-3" />}
          {o.label}
        </ToggleGroup.Item>
      ))}
    </ToggleGroup.Root>
  )
}

export function Dialog({ open, onClose, title, about, children, footer, size = 'md', side }: { open: boolean; onClose: () => void; title: string; about?: ReactNode; children: ReactNode; footer?: ReactNode; size?: 'sm' | 'md' | 'lg' | 'xl'; side?: boolean }) {
  return (
    <D.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <AnimatePresence>
        {open && (
          <D.Portal forceMount>
            <D.Overlay forceMount asChild>
              <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.16 }} className="fixed inset-0 z-50 bg-black/55 backdrop-blur-[3px]" />
            </D.Overlay>
            <D.Content forceMount asChild aria-describedby={undefined}>
              <motion.div
                initial={side ? { x: '100%' } : { opacity: 0, y: 14, scale: 0.98 }}
                animate={side ? { x: 0 } : { opacity: 1, y: 0, scale: 1 }}
                exit={side ? { x: '100%' } : { opacity: 0, y: 8, scale: 0.985 }}
                transition={{ type: 'spring', stiffness: 420, damping: 40 }}
                className={cx(
                  'float fixed z-50 flex flex-col outline-none',
                  side
                    ? 'inset-y-0 right-0 w-full rounded-none rounded-l-2xl sm:max-w-md'
                    : cx('inset-x-3 top-[max(1rem,6vh)] mx-auto max-h-[88vh] rounded-2xl', size === 'sm' ? 'max-w-sm' : size === 'lg' ? 'max-w-2xl' : size === 'xl' ? 'max-w-5xl' : 'max-w-lg'),
                )}
              >
                <header className="flex items-start justify-between gap-4 px-5 pt-4 pb-3">
                  <div className="min-w-0">
                    <D.Title className="text-base font-semibold tracking-tight">{title}</D.Title>
                    {about && <p className="mt-0.5 text-[0.8125rem] text-dim">{about}</p>}
                  </div>
                  <D.Close asChild>
                    <Button look="ghost" size="sm" icon={X} aria-label="Close" />
                  </D.Close>
                </header>
                <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-5">{children}</div>
                {footer && <footer className="flex flex-wrap items-center justify-end gap-2 border-t border-line px-5 py-3">{footer}</footer>}
              </motion.div>
            </D.Content>
          </D.Portal>
        )}
      </AnimatePresence>
    </D.Root>
  )
}

export function Menu({ trigger, items, align = 'end' }: { trigger: ReactNode; align?: 'start' | 'end'; items: ({ label: string; icon?: LucideIcon; run: () => void; bad?: boolean; disabled?: boolean; hint?: string } | 'line' | false | null | undefined)[] }) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>{trigger}</DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content align={align} sideOffset={5} collisionPadding={10} className="float z-[80] min-w-44 p-1">
          {items.map((i, n) =>
            !i ? null : i === 'line' ? (
              <DropdownMenu.Separator key={n} className="my-1 h-px bg-line" />
            ) : (
              <DropdownMenu.Item key={i.label} disabled={i.disabled} onSelect={i.run} className={cx('flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-1.5 text-[0.8125rem] outline-none data-disabled:opacity-40 data-highlighted:bg-hover', i.bad && 'text-bad')}>
                {i.icon && <i.icon className={cx('size-3.5', !i.bad && 'text-faint')} />}
                <span className="grow">{i.label}</span>
                {i.hint && <span className="text-xs text-faint">{i.hint}</span>}
              </DropdownMenu.Item>
            ),
          )}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}

// ------------------------------------------------------------ asking first

type Ask = { title: string; body?: ReactNode; yes: string; bad?: boolean; done: (v: boolean) => void }
const useAsk = create<{ ask: Ask | null }>(() => ({ ask: null }))
/** `if (await confirm({...}))` before anything that cannot be undone or that other people will see. */
export const confirm = (a: Omit<Ask, 'done'>) => new Promise<boolean>((done) => useAsk.setState({ ask: { ...a, done } }))
export function Confirmer() {
  const { ask } = useAsk()
  const close = (v: boolean) => {
    ask?.done(v)
    useAsk.setState({ ask: null })
  }
  return (
    <AlertDialog.Root open={!!ask} onOpenChange={(o) => !o && close(false)}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-[60] bg-black/60 backdrop-blur-[3px]" />
        <AlertDialog.Content className="float fixed inset-x-4 top-[24vh] z-[60] mx-auto max-w-md rounded-2xl p-5 outline-none">
          <div className="flex gap-3.5">
            <span className={cx('grid size-9 shrink-0 place-items-center rounded-full', TONES[ask?.bad ? 'bad' : 'accent'])}>{ask?.bad ? <AlertTriangle className="size-4.5" /> : <Info className="size-4.5" />}</span>
            <div className="min-w-0">
              <AlertDialog.Title className="font-semibold tracking-tight">{ask?.title}</AlertDialog.Title>
              <AlertDialog.Description asChild>
                <div className="mt-1 text-[0.8125rem] text-dim">{ask?.body ?? 'Please confirm.'}</div>
              </AlertDialog.Description>
            </div>
          </div>
          <div className="mt-5 flex justify-end gap-2">
            <AlertDialog.Cancel asChild>
              <Button look="ghost">Cancel</Button>
            </AlertDialog.Cancel>
            <AlertDialog.Action asChild>
              <Button look={ask?.bad ? 'bad' : 'solid'} onClick={() => close(true)}>
                {ask?.yes}
              </Button>
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  )
}

export function Toaster() {
  const { list, drop } = useToasts()
  return (
    <div role="region" aria-label="Notifications" className="pointer-events-none fixed inset-x-3 bottom-3 z-[100] flex flex-col items-end gap-2 sm:left-auto sm:w-96">
      <AnimatePresence initial={false}>
        {list.map((t) => {
          const I = { ok: CheckCircle2, bad: XCircle, info: Info }[t.kind]
          return (
            <motion.div key={t.id} layout initial={{ opacity: 0, y: 18, scale: 0.96 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, x: 40 }} transition={{ type: 'spring', stiffness: 460, damping: 36 }} role={t.kind === 'bad' ? 'alert' : 'status'} className="float pointer-events-auto flex w-full items-start gap-3 rounded-xl px-3.5 py-3">
              <I className={cx('mt-0.5 size-4 shrink-0', t.kind === 'ok' ? 'text-ok' : t.kind === 'bad' ? 'text-bad' : 'text-accent2')} />
              <p className="min-w-0 grow text-[0.8125rem] break-words">{t.text}</p>
              {t.action && (
                <button type="button" className="shrink-0 text-xs font-semibold text-accent2 hover:underline" onClick={() => (t.action!.run(), drop(t.id))}>
                  {t.action.label}
                </button>
              )}
              <button type="button" aria-label="Dismiss" onClick={() => drop(t.id)} className="shrink-0 text-faint hover:text-text">
                <X className="size-3.5" />
              </button>
            </motion.div>
          )
        })}
      </AnimatePresence>
    </div>
  )
}

// ------------------------------------------------------------ states

export const Skeleton = ({ className }: { className?: string }) => (
  <div aria-hidden className={cx('animate-shine rounded-lg bg-[linear-gradient(100deg,var(--hover)_40%,color-mix(in_srgb,var(--text)_10%,transparent)_50%,var(--hover)_60%)] bg-[length:200%_100%]', className)} />
)
export function Empty({ icon: I, title, children, action, className }: { icon: LucideIcon; title: string; children?: ReactNode; action?: ReactNode; className?: string }) {
  return (
    <div className={cx('flex flex-col items-center justify-center gap-1 px-6 py-12 text-center', className)}>
      <span className="mb-3 grid size-12 place-items-center rounded-2xl border border-line bg-[radial-gradient(circle_at_30%_20%,color-mix(in_srgb,var(--accent)_26%,transparent),transparent_70%)]">
        <I className="size-5 text-accent2" />
      </span>
      <p className="font-medium">{title}</p>
      {children && <div className="max-w-sm text-[0.8125rem] text-dim">{children}</div>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  )
}
export function Failed({ error, retry }: { error: Error; retry?: () => void }) {
  return (
    <Empty icon={AlertTriangle} title="This did not load" action={retry && <Button onClick={retry}>Try again</Button>}>
      {error.message}
    </Empty>
  )
}
/** Loading, error and data in one place, so no page forgets one of them. */
export function Load<T>({ of, children, skeleton }: { of: { data?: T; error: Error | null; refetch: () => unknown }; children: (d: T) => ReactNode; skeleton?: ReactNode }) {
  if (of.data !== undefined) return <>{children(of.data)}</>
  if (of.error) return <Failed error={of.error} retry={() => void of.refetch()} />
  return (
    <div role="status" aria-label="Loading">
      {skeleton ?? (
        <div className="flex flex-col gap-3">
          <Skeleton className="h-24" />
          <Skeleton className="h-40" />
          <Skeleton className="h-24" />
        </div>
      )}
    </div>
  )
}
export function Notice({ tone = 'accent', icon: I = Info, children, action }: { tone?: Tone; icon?: LucideIcon; children: ReactNode; action?: ReactNode }) {
  return (
    <div className={cx('flex items-start gap-2.5 rounded-lg border border-line px-3 py-2.5 text-[0.8125rem]', TONES[tone])}>
      <I className="mt-0.5 size-4 shrink-0" />
      <div className="min-w-0 grow text-text">{children}</div>
      {action}
    </div>
  )
}
export function Meter({ value, max, label, warn = 0.75, bad = 0.92 }: { value: number; max: number; label: string; warn?: number; bad?: number }) {
  const x = max > 0 ? Math.min(1, value / max) : 0
  const c = x >= bad ? 'var(--bad)' : x >= warn ? 'var(--warn)' : 'var(--accent)'
  return (
    <div role="meter" aria-label={label} aria-valuenow={value} aria-valuemin={0} aria-valuemax={max} className="h-1.5 w-full overflow-hidden rounded-full" style={{ background: `color-mix(in srgb, ${c} 18%, transparent)` }}>
      <div className="h-full rounded-full transition-[width] duration-500" style={{ width: `${Math.max(x * 100, value > 0 ? 2 : 0)}%`, background: c }} />
    </div>
  )
}

/** A place to drop files. Works with a click and with the keyboard too. */
export function Drop({ accept, onFiles, children, multiple = true, className, busy }: { accept: string; onFiles: (f: File[]) => void; children?: ReactNode; multiple?: boolean; className?: string; busy?: number | null }) {
  const [over, setOver] = useState(false)
  const input = useRef<HTMLInputElement>(null)
  return (
    <div
      onDragOver={(e) => {
        if (![...e.dataTransfer.types].includes('Files')) return
        e.preventDefault()
        setOver(true)
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        if (!e.dataTransfer.files.length) return
        e.preventDefault()
        setOver(false)
        onFiles([...e.dataTransfer.files])
      }}
      className={className}
    >
      <button type="button" onClick={() => input.current?.click()} className={cx('flex w-full flex-col items-center gap-1.5 rounded-xl border border-dashed px-4 py-6 text-center transition-colors', over ? 'border-accent bg-[color-mix(in_srgb,var(--accent)_10%,transparent)]' : 'border-edge hover:border-accent hover:bg-hover')}>
        <Upload className="size-5 text-accent2" />
        {children ?? <span className="text-[0.8125rem] font-medium">Drop files here or click to choose</span>}
        {busy != null && (
          <span className="mt-2 w-full max-w-56">
            <Meter value={busy * 100} max={100} label="Upload progress" warn={2} bad={2} />
          </span>
        )}
      </button>
      <input
        ref={input}
        type="file"
        hidden
        accept={accept}
        multiple={multiple}
        onChange={(e) => {
          if (e.target.files?.length) onFiles([...e.target.files])
          e.target.value = ''
        }}
      />
    </div>
  )
}
export const Kbd = ({ children }: { children: ReactNode }) => <kbd className="shrink-0 whitespace-nowrap rounded border border-line bg-hover px-1.5 py-px text-2xs text-dim">{children}</kbd>
export function CheckBox({ on, onChange, label, some }: { on: boolean; onChange: (v: boolean) => void; label: string; some?: boolean }) {
  return (
    <button type="button" role="checkbox" aria-checked={some ? 'mixed' : on} aria-label={label} onClick={(e) => (e.stopPropagation(), onChange(!on))} className={cx('grid size-4.5 shrink-0 place-items-center rounded-[5px] border transition-colors', on || some ? 'border-transparent bg-solid text-on' : 'border-edge bg-[color-mix(in_srgb,var(--bg)_60%,transparent)] hover:border-accent')}>
      {on ? <Check className="size-3" strokeWidth={3} /> : some ? <span className="h-0.5 w-2 rounded bg-current" /> : null}
    </button>
  )
}
