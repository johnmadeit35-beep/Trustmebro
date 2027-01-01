import { AudioLines, Cpu, Ear, Eye, Gauge, LifeBuoy, type LucideIcon, ScanSearch, Sparkles } from 'lucide-react'
import { send, useAct } from './lib/api.ts'
import type { Provider } from './lib/types.ts'
import { Badge, Field, NumberInput, Select, Toggle } from './ui.tsx'

export type RoleCfg = { provider: number; model: string; effort: string }
export type Ai = {
  free_only: boolean
  roles: Record<string, RoleCfg>
  group_daily_requests: number
  max_tokens: number
  quality_check: boolean
  offline_fallback: boolean
  see_images: boolean
  see_stickers: boolean
  see_gifs: boolean
  see_videos: boolean
  hear_voice: boolean
}
export type AiData = { providers: Provider[]; ai: Ai; roles: string[] }

const ROLE: Record<string, { name: string; about: string; icon: LucideIcon }> = {
  primary: { name: 'Main model', about: 'Writes the replies and the jokes.', icon: Sparkles },
  fast: { name: 'Fast model', about: 'Quick decisions and the second look at risky replies.', icon: Gauge },
  vision: { name: 'Vision model', about: 'Looks at pictures, GIFs, videos and stickers, when you allow it.', icon: Eye },
  audio: { name: 'Audio model', about: 'Turns voices into text, when you allow it.', icon: AudioLines },
  audio_backup: { name: 'Second audio model', about: 'Listens again when the first one is not sure.', icon: Ear },
  embed: { name: 'Embedding model', about: 'Finds memories by meaning instead of by word.', icon: ScanSearch },
  fallback: { name: 'Backup model', about: 'Steps in when the main model fails.', icon: LifeBuoy },
  local: { name: 'Local model', about: 'Runs on this computer. Nothing leaves it.', icon: Cpu },
}
const free = (p: Provider, model: string) =>
  p.free_models.some((f) => {
    const [a, b] = f.split('*')
    return b === undefined ? f === model : model.length >= a.length + b.length && model.startsWith(a) && model.endsWith(b)
  })
export const isFree = free
export const modelsOf = (p: Provider) => [...new Set([...p.free_models.filter((m) => !m.includes('*')), ...Object.values(p.defaults), ...p.models])]

export const saveAi = (change: Partial<Ai>) => send('PUT', '/api/ai', change)

export function AiEditor({ data }: { data: AiData }) {
  const [act] = useAct()
  const { ai, providers } = data
  const on = providers.filter((p) => p.enabled)
  const save = (change: Partial<Ai>, text?: string) => void act(() => saveAi(change), text ?? 'Saved')
  const setRole = (role: string, cfg: RoleCfg | null) => {
    const roles = { ...ai.roles }
    if (cfg) roles[role] = cfg
    else delete roles[role]
    save({ roles })
  }
  return (
    <div className="flex flex-col gap-7">
      <div className="overflow-hidden rounded-xl border border-line">
        {data.roles.map((r) => {
          const { name, about, icon: I } = ROLE[r] ?? { name: r, about: '', icon: Sparkles }
          const cfg = ai.roles[r]
          const ears = r.startsWith('audio')
          // The same order as in the program: services made for listening first, and some get nothing but recordings.
          const able = ears ? [...on].sort((a, b) => +(a.kind === 'gemini') - +(b.kind === 'gemini')) : on.filter((p) => !p.hearing_only)
          const auto = able.map((p) => p.defaults[r] && `${p.label}: ${p.defaults[r]}`).find(Boolean)
          const options = able.flatMap((p) =>
            modelsOf(p).map((m) => ({ value: `${p.id}|${m}`, label: m, hint: `${p.label}${free(p, m) ? ', free' : ', paid'}`, disabled: ai.free_only && !free(p, m) })),
          )
          return (
            <div key={r} className="grid items-center gap-x-4 gap-y-2 border-b border-line px-4 py-3 last:border-0 md:grid-cols-[1fr_20rem_11.5rem]">
              <div className="flex min-w-0 items-center gap-3">
                <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-hover"><I className="size-4 text-accent2" /></span>
                <div className="min-w-0"><div className="text-[0.8125rem] font-medium">{name}</div><div className="text-xs text-dim">{about}</div></div>
              </div>
              <Select
                label={name}
                value={cfg ? `${cfg.provider}|${cfg.model}` : ''}
                onChange={(v) => {
                  const [id, ...m] = v.split('|')
                  setRole(r, v ? { provider: Number(id), model: m.join('|'), effort: cfg?.effort ?? 'auto' } : null)
                }}
                options={[{ value: '', label: 'Automatic', hint: auto ?? (on.length ? 'No provider offers one' : 'Add a provider first') }, ...options]}
              />
              <Select label={`Reasoning of the ${name.toLowerCase()}`} disabled={!cfg || ears || r === 'embed'} value={cfg?.effort ?? 'auto'} onChange={(effort) => cfg && setRole(r, { ...cfg, effort })} options={[['auto', 'Reasoning: auto'], ['none', 'No reasoning'], ['minimal', 'Minimal'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High']].map(([value, label]) => ({ value, label }))} />
            </div>
          )
        })}
      </div>
      <p className="-mt-4 text-xs text-faint">Reasoning is sent only to models that support it. The others ignore this choice. The model's private reasoning is never shown or stored.</p>
      <div className="grid gap-x-10 gap-y-6 lg:grid-cols-3">
        <div>
          <h3 className="label mb-1">Budget</h3>
          <Toggle label="Free models only" hint="Blocks every model that is not on a provider's free list. There is no silent switch to a paid one." on={ai.free_only} onChange={(free_only) => save({ free_only }, free_only ? 'Only free models from now on' : 'Paid models are allowed now')} />
          <div className="mt-2 grid grid-cols-2 gap-3">
            <Field label="Requests a day" hint="Per group, 0 = no limit"><NumberInput label="Requests a day per group" value={ai.group_daily_requests} min={0} max={100000} onDone={(group_daily_requests) => save({ group_daily_requests })} /></Field>
            <Field label="Longest answer" hint="In tokens"><NumberInput label="Longest answer in tokens" value={ai.max_tokens} min={100} max={4000} step={50} onDone={(max_tokens) => save({ max_tokens })} /></Field>
          </div>
        </div>
        <div>
          <h3 className="label mb-1">Safety net</h3>
          <Toggle label="Second look at risky replies" hint="The fast model checks roasts and risky lines before they go out." on={ai.quality_check} onChange={(quality_check) => save({ quality_check })} />
          <Toggle label="Scripted replies when AI is down" hint="People who talk to the bot still get an answer when no provider works." on={ai.offline_fallback} onChange={(offline_fallback) => save({ offline_fallback })} />
        </div>
        <div>
          <h3 className="label mb-1">What may leave this computer</h3>
          <Toggle label="Pictures" hint="Only when the bot is about to answer or react to one." on={ai.see_images} onChange={(see_images) => save({ see_images })} />
          <Toggle label="Stickers" on={ai.see_stickers} onChange={(see_stickers) => save({ see_stickers })} />
          <Toggle label="GIFs" on={ai.see_gifs} onChange={(see_gifs) => save({ see_gifs })} />
          <Toggle label="Videos" hint="A few still frames and the sound, not the whole video." on={ai.see_videos} onChange={(see_videos) => save({ see_videos })} />
          <Toggle label="Voices" hint="Voice messages to everybody too, or the bot would not notice that it was called. Not from people who want to be left alone." on={ai.hear_voice} onChange={(hear_voice) => save({ hear_voice })} />
        </div>
      </div>
      {!on.length && <Badge tone="warn" className="self-start">No provider is connected yet</Badge>}
    </div>
  )
}
