import { MessageSquareQuote, Play } from 'lucide-react'
import { useState } from 'react'
import { MOOD_NAMES, moodName } from './control.tsx'
import { send, useAct } from './lib/api.ts'
import { ms, title } from './lib/format.ts'
import type { Personality } from './lib/types.ts'
import { Mascot } from './mascot.tsx'
import { Badge, Button, Input, Select, Switch } from './ui.tsx'

type Line = { said: string; reply: string; action: string; offline: boolean; error: string | null; model: string; mood: string; latency_ms?: number }
/** Shows how a personality would answer, before anybody else gets to see it. */
export function Preview({ personality }: { personality: Personality }) {
  const [lines, setLines] = useState<Line[] | null>(null)
  const [say, setSay] = useState('')
  const [mood, setMood] = useState('')
  const [ai, setAi] = useState(false)
  const [act, busy] = useAct()
  const run = () => void act(async () => setLines(await send<Line[]>('POST', '/api/preview', { personality, mood: mood || undefined, ai, say: say || undefined })))
  return (
    <div className="flex flex-col gap-3">
      <form className="flex gap-2" onSubmit={(e) => (e.preventDefault(), run())}>
        <Input aria-label="Say something to the bot" value={say} onChange={(e) => setSay(e.target.value)} placeholder="Say something, or leave it empty for a few examples" maxLength={300} />
        <Button type="submit" look="soft" icon={Play} busy={busy}>Preview</Button>
      </form>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-xs text-dim">
        <Select size="sm" label="Mood" className="w-36" value={mood} onChange={setMood} options={[{ value: '', label: 'Any mood' }, ...MOOD_NAMES.map((m) => ({ value: m, label: moodName(m) }))]} />
        <label className="flex items-center gap-2"><Switch small label="Use the AI model" on={ai} onChange={setAi} /> Use the AI model (costs quota)</label>
      </div>
      {lines ? (
        <ol className="flex flex-col gap-3">
          {lines.map((l, i) => (
            <li key={i} className="flex flex-col gap-1.5">
              <p className="max-w-[85%] self-start rounded-2xl rounded-bl-md bg-hover px-3 py-1.5 text-[0.8125rem]">{l.said}</p>
              <div className="flex max-w-[92%] items-end gap-2 self-end">
                <p className="rounded-2xl rounded-br-md bg-[color-mix(in_srgb,var(--accent)_24%,var(--surface))] px-3 py-1.5 text-[0.8125rem] whitespace-pre-line">{l.reply || <i className="text-dim">{l.error ?? (l.action === 'REMAIN_SILENT' ? 'stays silent' : title(l.action))}</i>}</p>
                <Mascot mood={l.mood} still className="size-7 shrink-0" />
              </div>
              <span className="self-end text-2xs text-faint">{l.offline ? 'scripted reply' : l.model}{l.latency_ms ? `, ${ms(l.latency_ms)}` : ''}</span>
            </li>
          ))}
        </ol>
      ) : (
        <div className="flex items-center gap-3 rounded-xl border border-dashed border-edge p-4 text-[0.8125rem] text-dim">
          <MessageSquareQuote className="size-5 shrink-0 text-accent2" />
          <span>Move a few sliders, then preview. This runs in a private corner. Nothing is sent or saved. <Badge>Not live</Badge></span>
        </div>
      )}
    </div>
  )
}
