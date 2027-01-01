export type Level = 'debug' | 'info' | 'success' | 'warning' | 'error'
export type Event = { key: string; at: number; level: Level; kind: string; group: number | null; message: string; data?: Record<string, unknown> }
export type Status = {
  mode: 'demo' | 'production'
  state: 'stopped' | 'no_token' | 'connecting' | 'paused' | 'silent' | 'online'
  problem: string
  stopped: boolean
  silent: boolean
  paused: boolean
  paused_until: number | null
  mood: string
  bot: { name: string; username: string; reads_all: boolean } | null
  started: number
}
export type Metrics = { cpu: number; ram: number; ram_total: number; disk: number; disk_free: number }
export type Job = { job: string; title: string; done: number; total: number }

export type Personality = Record<
  'creativity' | 'sarcasm' | 'humor' | 'chaos' | 'roast' | 'brainrot' | 'seriousness' | 'curiosity' | 'reply_frequency' | 'sticker_frequency' | 'emoji_frequency' | 'response_length' | 'context_window' | 'typing_delay' | 'memory_days',
  number
>
export type MoodPlan = { mode: 'rotate' | 'fixed' | 'schedule'; fixed: string; slots: { from: string; mood: string }[]; pool: string[] }
export type Rare = { chance: number } & Record<'caught_in_4k' | 'dead_chat' | 'fourth_wall' | 'patch_notes' | 'group_lore' | 'perfect_timing' | 'corporate' | 'anti_joke' | 'existential' | 'achievements', boolean>
export type Settings = {
  preset: string
  personality: Personality
  mood: MoodPlan
  rare: Rare
  replies: boolean
  roasts: boolean
  stickers: boolean
  gifs: boolean
  reactions: boolean
  videos: boolean
  pictures: boolean
  jokes: boolean
  starters: boolean
  memory: boolean
  reply_chance: number
  roast_chance: number
  sticker_chance: number
  max_spontaneous_per_day: number
  spontaneous_cooldown_min: number
  roast_cooldown_hours: number
  group_roast_cooldown_min: number
  direct_limit: number
  timezone: string
  quiet_from: string
  quiet_to: string
  active_days: boolean[]
  weekend: 'same' | 'relaxed' | 'more' | 'off'
  video_hours: [number, number]
  picture_hours: [number, number]
  joke_hours: [number, number]
  video_weight: number
  picture_weight: number
  joke_weight: number
  min_gap_min: number
  max_posts_per_day: number
  starter_after_hours: number
  sources: number[]
  blocked_categories: string[]
  raw_retention_hours: number
  temp_context_hours: number
  image_distance: number
  video_distance: number
  text_similarity: number
}
export type DeepPartial<T> = T extends unknown[] ? T : T extends object ? { [K in keyof T]?: DeepPartial<T[K]> | null } : T
export type SettingsPatch = DeepPartial<Settings>

export type Slot = {
  id: number
  group_id: number
  kind: string
  due_at: number
  status: string
  auto: boolean
  content_id: number | null
  body: string
  note: string
  done_at: number | null
  group: string
  content: { id: number; kind: Content['kind']; title: string; body: string; category: string; file: boolean } | null
  warnings?: string[]
}
export type Quota = { label: string; status: string; requests: number; max_requests: number | null; tokens: number; max_tokens: number | null }
export type Overview = {
  status: Status
  usage: Metrics
  uptime: number
  groups: number
  today: { sent: number; replies: number; silent: number; memes: number; videos: number; stickers: number; ai_requests: number; tokens: number; estimated: boolean; latency_ms: number | null }
  quota: Quota[]
  model: { provider: string; model: string } | string | null
  activity: { at: number; group: number; bot: number }[]
  next: Slot[]
  profile: { name?: string } | null
}
export type Group = {
  id: number
  title: string
  username: string | null
  kind: string
  status: string
  permissions: Record<'text' | 'photos' | 'videos' | 'stickers' | 'gifs' | 'admin' | 'reads_all' | 'sees_reactions', boolean> & { checked: number }
  photo: boolean
  mood: string
  mood_fixed: string | null
  mood_until: number | null
  paused: boolean
  paused_until: number | null
  joined_at: number
  last_activity: number
  serious_until: number
  observe_until: number
  blocked: string | null
  settings: Settings
  own: Record<string, unknown>
  open: boolean
  next: Slot | null
  today: { sent: number; spontaneous: number }
  members: number
}
export type Preset = { id?: number; name: string; about: string; personality: Personality }
export type Sticker = {
  id: number
  pack_id: number | null
  name: string
  format: 'webp' | 'tgs' | 'webm'
  emoji: string
  collection: string
  position: number
  tags: string[]
  emotions: string[]
  groups: number[]
  weight: number
  cooldown_min: number
  enabled: boolean
  favorite: boolean
  uses: number
  last_used: number | null
  added_at: number
}
export type StickerData = { stickers: Sticker[]; collections: string[]; associations: Record<string, string[]>; packs: { id: number; name: string; title: string; added_at: number }[] }
export type Content = {
  id: number
  kind: 'video' | 'picture' | 'meme' | 'gif' | 'joke'
  title: string
  body: string
  category: string
  source_id: number | null
  url: string | null
  license: string
  attribution: string
  mime: string
  size: number
  width: number | null
  height: number | null
  duration: number | null
  status: 'pending' | 'approved' | 'rejected' | 'blacklisted'
  favorite: boolean
  rating: number
  resend: boolean
  created_at: number
  sends: number
  last_sent: number | null
  has_file: boolean
  has_thumb: boolean
}
export type ContentPage = { items: Content[]; total: number; counts: { kind: string; status: string; n: number }[]; categories: { key: string; label: string }[] }
export type SourceKind = { kind: string; label: string; gives: string[]; discovery: 'automatic' | 'live' | 'manual'; key_url: string | null; about: string; rights: string; /** JSON text with the default options. */ config: string; many: boolean }
export type Source = {
  id: number
  kind: string
  name: string
  config: Record<string, string | boolean | string[]>
  key_hint: string
  enabled: boolean
  auto_approve: boolean
  priority: number
  category: string
  refresh_minutes: number
  last_run: number | null
  last_ok: number | null
  last_error: string | null
  imported: number
  health: 'off' | 'needs_key' | 'error' | 'ok' | 'manual' | 'untested'
  stock: number
  waiting: number
}
export type Import = { id: number; source: number | null; url: string; status: string; error: string | null; content: number | null; attempts: number; at: number }
export type Memory = {
  id: number
  group_id: number
  member_id: number | null
  kind: string
  key: string
  value: string
  consent: string
  confidence: number
  created_at: number
  confirmed_at: number
  expires_at: number | null
  group_title: string
  member_name: string | null
}
export type Member = { group_id: number; user_id: number; name: string; username: string | null; avatar: string | null; consent: string; roast: boolean; stickers: boolean; contact: 'normal' | 'less' | 'none'; last_seen: number | null; memories: number }

export type Provider = {
  id: number
  kind: string
  label: string
  base_url: string
  key_hint: string
  enabled: boolean
  /** Gets recordings only, never chat text or pictures. */
  hearing_only: boolean
  priority: number
  models: string[]
  free_models: string[]
  rpm: number
  rpd: number
  daily_tokens: number
  timeout_s: number
  last_ok: number | null
  last_error: string | null
  health: { status: string; latency_ms: number | null; cooling_s: number; /** Requests and tokens left, as the provider reports them. */ remaining: [number | null, number | null] | null; requests_today: number; tokens_today: number }
  defaults: Record<string, string>
}
export type ProviderPreset = { kind: string; label: string; base_url: string; key_url: string; needs_key: boolean; free_models: string[]; suggest: string[]; rpm: number; rpd: number; daily_tokens: number; limits: string; privacy: string }

export type SimMessage = {
  tg_id: number
  user_id: number | null
  name: string
  text: string
  kind: string
  reply_to: number | null
  at: number
  bot: boolean
  sticker_id: number | null
  sent_id: number | null
  data: SimData | null
}
export type SimData = {
  file?: string | null
  sticker_id?: number | null
  suggested?: number | null
  feedback?: string | null
  seen?: string
  content?: { id: number; title: string }
  outcome?: Outcome | null
  post?: string
  name?: string
  provider?: string
  model?: string
  offline?: boolean
}
export type Outcome = {
  action: string
  trigger: string
  response: string
  reaction: string | null
  sticker: Sticker | null
  delay: number
  summary: string
  confidence: number
  relevance: number
  humor: number
  risk: number
  topic: string
  tone: string
  intent: string
  situation: string
  emotion: string
  mood: string
  sincere: boolean
  memories: { id: number; value: string; score: number; consent: string }[]
  provider: string
  model: string
  latency_ms: number
  tokens_in: number
  tokens_out: number
  estimated: boolean
  fallback: boolean
  offline: boolean
  error: string | null
  cooldowns: Record<string, number>
  session: { topic: string; momentum: number; participants: number; threads: number; since_bot: number | null }
  steps: { name: string; ms: number; note: string }[]
}
export type SimMember = Member & { avatar: string | null }
export type SimGroup = {
  id: number
  title: string
  kind: string
  settings: Settings
  mood: string
  mood_fixed: string | null
  serious_until: number
  meta: { now: number; offline: boolean; provider: number | null; model: string; dice: boolean }
  members: SimMember[]
  memories: Memory[]
  messages: SimMessage[]
  cooldowns: Record<string, number>
  open: boolean
}
export type SimJob = { kind: 'run' | 'battle'; name: string; group: number | null; done: number; total: number; state: 'running' | 'done' | 'stopped' | 'failed'; note: string; result: unknown }
export type RunResult = {
  id?: number
  scenario: string
  name: string
  group: number
  length: number
  messages: number
  replies: number
  silent: number
  actions: Record<string, number>
  seconds: number
  ai_calls: number
  tokens: number
  estimated: boolean
  latency_ms: number
  scripted: number
  errors: number
  offline: boolean
  model: string
  checks: { label: string; ok: boolean; detail: string }[]
  examples: { said: string; reply: string; action: string }[]
}
export type BattleResult = {
  id: number
  models: string[]
  contestants: { provider: number | null; model: string }[]
  cases: { kind: string; lines: string[]; answers: { action: string; text: string; sticker_id: number | null; ms: number; tokens: number; failed: string | null; ok: boolean | null; summary: string }[] }[]
  scores: { latency_ms: number | null; tokens: number | null; failed: number; facts: number | null; context: number | null; silence: number | null; repetition: number | null }[]
  votes: { case: number; metric: string; winner: number | null }[]
}
