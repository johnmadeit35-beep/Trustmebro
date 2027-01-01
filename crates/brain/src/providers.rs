//! The only way to reach an AI model. Every service here speaks the OpenAI chat format, so there is one client.
//!
//! This module uses the wall clock, unlike the rest of the brain: rate limits and budgets are real even when
//! the simulator's time is not.
use crate::db::{self, Db};
use crate::secrets::{Vault, mask, redact};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Semaphore, broadcast};

fn wall() -> i64 {
    chrono::Utc::now().timestamp()
}

// ---------------------------------------------------------------- presets

#[derive(Clone, Debug, Serialize)]
pub struct Preset {
    pub kind: &'static str,
    pub label: &'static str,
    pub base_url: &'static str,
    pub key_url: &'static str,
    pub needs_key: bool,
    /// Models that cost nothing on this service. `*` is a wildcard. Checked against official docs, see AGENTS.md.
    pub free_models: &'static [&'static str],
    /// Suggested model for primary, fast, vision, audio, embeddings and a second audio model. Empty when the service has none.
    pub suggest: [&'static str; 6],
    pub rpm: i64,
    pub rpd: i64,
    pub daily_tokens: i64,
    pub limits: &'static str,
    pub privacy: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        kind: "inferway",
        label: "Inferway (Qwen4)",
        base_url: "https://api.inferway.ai/v1",
        key_url: "https://inferway.ai/console",
        needs_key: true,
        free_models: &["qwen/qwen4-35b-a3b-uncensored"],
        suggest: ["qwen/qwen4-35b-a3b-uncensored", "qwen/qwen4-35b-a3b-uncensored", "qwen/qwen4-35b-a3b-uncensored", "", "", ""],
        rpm: 60,
        rpd: 0,
        daily_tokens: 1_400_000,
        limits: "1.5M tokens a day free on the uncensored Qwen4 model. The regular Qwen4 needs wallet credit.",
        privacy: "States that self-hosted text prompts stay in memory and metadata is kept up to 90 days. Funded accounts may be routed to other hosts.",
    },
    Preset {
        kind: "gemini",
        label: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        key_url: "https://aistudio.google.com/apikey",
        needs_key: true,
        free_models: &[
            "gemini-helium",
            "gemini-4-hydrogen",
            "gemini-3.8-flash",
            "gemini-3.6-flash",
            "gemini-3.5-flash-lite",
            "gemini-3.1-flash-lite",
            "gemini-embedding-001",
            "gemini-embedding-2",
        ],
        suggest: [
            "gemini-helium",
            "gemini-3.5-flash-lite",
            "gemini-helium",
            "gemini-helium",
            "gemini-embedding-001",
            "gemini-3.5-flash-lite",
        ],
        rpm: 5,
        rpd: 0,
        daily_tokens: 0,
        limits: "Free daily limits differ per model and are only shown in your AI Studio rate limit page. Keep billing off on the project to stay free.",
        privacy: "On the free tier Google uses prompts and answers to improve its products and people may review them.",
    },
    Preset {
        kind: "groq",
        label: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        key_url: "https://console.groq.com/keys",
        needs_key: true,
        free_models: &["openai/gpt-oss-120b", "openai/gpt-oss-20b", "qwen/qwen3.8-27b", "whisper-large-v3-turbo", "whisper-large-v3"],
        suggest: ["openai/gpt-oss-120b", "openai/gpt-oss-20b", "qwen/qwen3.8-27b", "whisper-large-v3-turbo", "", "whisper-large-v3"],
        rpm: 10,
        rpd: 100,
        daily_tokens: 200_000,
        limits: "Free plan: 10 requests a minute and 100 a day per model, 200K tokens a day.",
        privacy: "See Groq's data controls page. The free plan has no billing attached.",
    },
    Preset {
        kind: "openrouter",
        label: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        key_url: "https://openrouter.ai/settings/keys",
        needs_key: true,
        free_models: &["*:free", "openrouter/free"],
        suggest: ["openrouter/free", "liquid/lfm-3-1.7b:free", "google/gemma-4-31b-it:free", "", "", ""],
        rpm: 20,
        rpd: 50,
        daily_tokens: 0,
        limits: "Free models: 20 requests a minute and 50 a day, or 1,000 a day after buying 10 credits once.",
        privacy: "Free models are run by third parties and some may train on prompts. Check your OpenRouter privacy settings.",
    },
    Preset {
        kind: "mistral",
        label: "Mistral",
        base_url: "https://api.mistral.ai/v1",
        key_url: "https://console.mistral.ai/api-keys",
        needs_key: true,
        free_models: &["*"],
        suggest: ["mistral-medium-latest", "mistral-small-latest", "mistral-medium-latest", "", "mistral-embed", ""],
        rpm: 50,
        rpd: 0,
        daily_tokens: 0,
        limits: "Free mode: about 1 request a second. Only free while your workspace stays in free mode.",
        privacy: "Free mode may use your data for training unless you opt out in the console.",
    },
    Preset {
        kind: "ollama",
        label: "Ollama (this PC)",
        base_url: "http://localhost:11434/v1",
        key_url: "https://ollama.com/download",
        needs_key: false,
        free_models: &["*"],
        suggest: ["", "", "", "", "", ""],
        rpm: 600,
        rpd: 0,
        daily_tokens: 0,
        limits: "No limits. Runs on your own GPU.",
        privacy: "Nothing leaves this computer.",
    },
    Preset {
        kind: "lmstudio",
        label: "LM Studio (this PC)",
        base_url: "http://localhost:1234/v1",
        key_url: "https://lmstudio.ai",
        needs_key: false,
        free_models: &["*"],
        suggest: ["", "", "", "", "", ""],
        rpm: 600,
        rpd: 0,
        daily_tokens: 0,
        limits: "No limits. Start the local server inside LM Studio first.",
        privacy: "Nothing leaves this computer.",
    },
    Preset {
        kind: "custom",
        label: "Custom (OpenAI-compatible)",
        base_url: "",
        key_url: "",
        needs_key: false,
        free_models: &[],
        suggest: ["", "", "", "", "", ""],
        rpm: 20,
        rpd: 0,
        daily_tokens: 0,
        limits: "Set your own. While free-only mode is on, list which models are free.",
        privacy: "Depends on the service.",
    },
];

pub fn preset(kind: &str) -> &'static Preset {
    PRESETS.iter().find(|p| p.kind == kind).unwrap_or(&PRESETS[PRESETS.len() - 1])
}

// ---------------------------------------------------------------- settings

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Primary,
    Fast,
    Vision,
    Audio,
    /// Listens again when the first audio model was not sure.
    AudioBackup,
    Embed,
    Fallback,
    Local,
}
impl Role {
    pub const ALL: [Role; 8] =
        [Role::Primary, Role::Fast, Role::Vision, Role::Audio, Role::AudioBackup, Role::Embed, Role::Fallback, Role::Local];
    fn suggestion(self, p: &Preset) -> &'static str {
        match self {
            Role::Fast => p.suggest[1],
            Role::Vision => p.suggest[2],
            Role::Audio => p.suggest[3],
            Role::Embed => p.suggest[4],
            Role::AudioBackup => p.suggest[5],
            _ => p.suggest[0],
        }
    }
    fn hearing(self) -> bool {
        matches!(self, Role::Audio | Role::AudioBackup)
    }
    pub fn name(self) -> &'static str {
        ["primary", "fast", "vision", "audio", "audio_backup", "embed", "fallback", "local"][self as usize]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoleCfg {
    pub provider: i64,
    pub model: String,
    /// `auto`, `none`, `minimal`, `low`, `medium` or `high`.
    #[serde(default = "auto")]
    pub effort: String,
}
fn auto() -> String {
    "auto".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AiSettings {
    pub free_only: bool,
    pub roles: BTreeMap<Role, RoleCfg>,
    pub group_daily_requests: i64,
    pub max_tokens: u32,
    /// A second look by the fast model at roasts and risky replies.
    pub quality_check: bool,
    /// Answer people who speak to the bot with the built-in scripted model when no provider works.
    pub offline_fallback: bool,
    pub see_images: bool,
    pub see_stickers: bool,
    pub see_gifs: bool,
    pub see_videos: bool,
    pub hear_voice: bool,
}
impl Default for AiSettings {
    fn default() -> Self {
        AiSettings {
            free_only: true,
            roles: BTreeMap::new(),
            group_daily_requests: 150,
            max_tokens: 400,
            quality_check: true,
            offline_fallback: true,
            see_images: true,
            see_stickers: true,
            see_gifs: true,
            see_videos: true,
            hear_voice: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct Provider {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub base_url: String,
    #[serde(skip)]
    pub key_enc: Option<Vec<u8>>,
    pub key_hint: String,
    pub enabled: bool,
    /// Only ever gets recordings, never chat text or pictures.
    pub hearing_only: bool,
    pub priority: i64,
    #[sqlx(json)]
    pub free_models: Vec<String>,
    #[sqlx(json)]
    pub models: Vec<String>,
    pub rpm: i64,
    pub rpd: i64,
    pub daily_tokens: i64,
    pub timeout_s: i64,
    pub last_ok: Option<i64>,
    pub last_error: Option<String>,
    pub created_at: i64,
}

impl Provider {
    /// The single free-only check. Nothing else decides whether a model may be called.
    pub fn allows(&self, model: &str, free_only: bool) -> bool {
        !free_only || self.free_models.iter().any(|p| glob(p, model))
    }
    pub fn default_model(&self, role: Role) -> Option<String> {
        let s = role.suggestion(preset(&self.kind));
        if !s.is_empty() {
            return Some(s.to_string());
        }
        // Audio and embeddings need a purpose-built model, so never guess one.
        if role.hearing() || role == Role::Embed {
            return None;
        }
        self.free_models.iter().find(|m| !m.contains('*')).or(self.models.first()).cloned()
    }
    /// What shares one set of limits: the whole service, or each model where the service counts that way.
    fn lane(&self, model: &str) -> (i64, String) {
        (self.id, if matches!(self.kind.as_str(), "groq" | "gemini") { model.into() } else { String::new() })
    }
}

fn glob(pattern: &str, s: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == s,
        Some((a, b)) => s.len() >= a.len() + b.len() && s.starts_with(a) && s.ends_with(b),
    }
}

// ---------------------------------------------------------------- requests

#[derive(Clone, Default)]
pub struct Chat {
    pub system: String,
    pub user: String,
    /// JPEG frames for the vision role.
    pub images: Vec<Vec<u8>>,
    /// Name and JSON schema of the wanted answer.
    pub schema: Option<(&'static str, Value)>,
    pub temperature: f32,
    pub max_tokens: u32,
}

/// Where usage is recorded and whether one exact model is wanted (benchmarks, model battle).
#[derive(Clone, Copy)]
pub struct Call<'a> {
    pub world: &'a Db,
    pub at: i64,
    pub group: Option<i64>,
    pub only: Option<(i64, &'a str)>,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct Reply {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub latency_ms: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub estimated: bool,
    pub fallback: bool,
    #[serde(skip)]
    pub speech: Speech,
}

/// A recording put into words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Speech {
    pub text: String,
    /// Its English name, for example `Turkish`. Empty when unknown.
    pub language: String,
    /// What it means in English, if the listener says so.
    pub english: String,
    /// 0 to 1.
    pub sure: f32,
}
impl Speech {
    /// From here on the words can be taken as said.
    pub const CLEAR: f32 = 0.7;
    /// Below this it is guesswork, and guesses are never repeated as if somebody had said them.
    pub const ROUGH: f32 = 0.4;
}

#[derive(Clone, Debug, Serialize)]
pub struct Notice {
    pub level: &'static str,
    pub message: String,
}

#[derive(Default)]
struct Live {
    fails: u32,
    open_until: i64,
    sent: VecDeque<i64>,
    latency: Option<f64>,
    remaining: Option<(i64, i64)>,
    /// Features a model has refused, so they are not sent again.
    no_schema: HashMap<String, u8>,
    no_effort: Vec<String>,
}

#[derive(Serialize)]
pub struct Health {
    pub id: i64,
    pub status: &'static str,
    pub latency_ms: Option<i64>,
    pub cooling_s: i64,
    pub remaining: Option<(i64, i64)>,
    pub requests_today: i64,
    pub tokens_today: i64,
}

enum Fail {
    /// Try the same provider again after a pause.
    Transient(String),
    /// Leave this provider alone for a while.
    Cool(String, i64),
    /// This request will not work here, but the provider is fine.
    Skip(String),
}

pub struct Providers {
    pub db: Db,
    pub vault: Vault,
    http: reqwest::Client,
    live: Mutex<HashMap<(i64, String), Live>>,
    slots: Semaphore,
    /// Recordings wait in a line of their own, so a slow listener never holds up the answers.
    ears: Semaphore,
    pub notices: broadcast::Sender<Notice>,
}

impl Providers {
    pub fn new(app_db: Db, vault: Vault) -> Result<Arc<Self>> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .user_agent(concat!("TrustMeBro/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Arc::new(Providers {
            db: app_db,
            vault,
            http,
            live: Default::default(),
            slots: Semaphore::new(4),
            ears: Semaphore::new(4),
            notices: broadcast::channel(64).0,
        }))
    }

    pub async fn settings(&self) -> Result<AiSettings> {
        db::get(&self.db, "ai").await
    }

    pub async fn list(&self) -> Result<Vec<Provider>> {
        Ok(sqlx::query_as("SELECT * FROM providers ORDER BY priority, id").fetch_all(&self.db).await?)
    }

    pub async fn get(&self, id: i64) -> Result<Provider> {
        sqlx::query_as("SELECT * FROM providers WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.db)
            .await?
            .ok_or_else(|| anyhow!("that provider no longer exists"))
    }

    /// A key must not travel unencrypted, except to this machine or a private network.
    pub fn check_address(&self, base: &str, with_key: bool) -> Result<()> {
        let url = reqwest::Url::parse(base).context("the base URL is not valid")?;
        if !matches!(url.scheme(), "http" | "https") {
            bail!("the base URL must start with http or https");
        }
        if with_key && url.scheme() == "http" && !local_host(&url) {
            bail!("use https for a remote service so your key is not sent in the clear");
        }
        Ok(())
    }

    /// Adds a provider from a preset, or updates one of the same kind and address.
    pub async fn add(&self, kind: &str, label: Option<&str>, base_url: Option<&str>, key: Option<&str>) -> Result<i64> {
        let p = preset(kind);
        let base = base_url.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(p.base_url).trim_end_matches('/');
        let key = key.map(str::trim).filter(|s| !s.is_empty());
        self.check_address(base, key.is_some())?;
        if p.needs_key && key.is_none() {
            bail!("{} needs an API key", p.label);
        }
        let sealed = key.map(|k| self.vault.seal(k)).transpose()?;
        let next: i64 = sqlx::query_scalar("SELECT coalesce(max(priority), 0) + 1 FROM providers").fetch_one(&self.db).await?;
        let id = sqlx::query("INSERT INTO providers(kind, label, base_url, key_enc, key_hint, priority, free_models, rpm, rpd, daily_tokens, timeout_s, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(p.kind)
            .bind(label.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(p.label))
            .bind(base)
            .bind(sealed)
            .bind(key.map(mask).unwrap_or_default())
            .bind(next)
            .bind(json!(p.free_models).to_string())
            .bind(p.rpm)
            .bind(p.rpd)
            .bind(p.daily_tokens)
            .bind(if matches!(p.kind, "ollama" | "lmstudio") { 120 } else { 30 })
            .bind(wall())
            .execute(&self.db)
            .await?
            .last_insert_rowid();
        Ok(id)
    }

    fn key(&self, p: &Provider) -> Result<Option<String>> {
        p.key_enc.as_deref().map(|k| self.vault.open_sealed(k)).transpose()
    }

    /// Requests and tokens used today: by one lane, or by the busiest one.
    async fn quota(&self, id: i64, model: Option<&str>) -> Result<(i64, i64)> {
        let sql = "SELECT coalesce(max(requests), 0), coalesce(max(tokens), 0) FROM quota WHERE provider_id = ? AND day = ? AND model = coalesce(?, model)";
        Ok(sqlx::query_as(sql).bind(id).bind(wall() / crate::DAY).bind(model).fetch_one(&self.db).await?)
    }

    pub async fn health(&self) -> Result<Vec<Health>> {
        let mut out = vec![];
        for p in self.list().await? {
            let (requests_today, tokens_today) = self.quota(p.id, None).await?;
            let live = self.live.lock().expect("lock");
            let lanes: Vec<&Live> = live.iter().filter(|(k, _)| k.0 == p.id).map(|(_, l)| l).collect();
            let cooling_s = lanes.iter().map(|l| (l.open_until - wall()).max(0)).max().unwrap_or(0);
            let status = if !p.enabled {
                "disabled"
            } else if p.rpd > 0 && requests_today >= p.rpd || p.daily_tokens > 0 && tokens_today >= p.daily_tokens {
                "budget"
            } else if cooling_s > 0 {
                "cooling"
            } else if lanes.iter().any(|l| l.fails > 0) {
                "degraded"
            } else if p.last_ok.is_some() {
                "ok"
            } else {
                "untested"
            };
            out.push(Health {
                id: p.id,
                status,
                latency_ms: lanes.iter().filter_map(|l| l.latency).map(|x| x as i64).max(),
                cooling_s,
                remaining: lanes.iter().filter_map(|l| l.remaining).min(),
                requests_today,
                tokens_today,
            });
        }
        Ok(out)
    }

    /// Whether anything could answer right now. Used to decide between a real call and the offline model.
    pub async fn available(&self, role: Role) -> bool {
        match (self.settings().await, self.list().await) {
            (Ok(s), Ok(l)) => !candidates(&l, &s, role, None).is_empty(),
            _ => false,
        }
    }

    /// Whether a model for this role has plenty of today's requests left. What nobody asked for is only done then.
    pub async fn roomy(&self, role: Role) -> bool {
        let (Ok(s), Ok(l)) = (self.settings().await, self.list().await) else { return false };
        for (p, c) in candidates(&l, &s, role, None) {
            let used = self.quota(p.id, Some(&p.lane(&c.model).1)).await.map_or(i64::MAX, |q| q.0);
            if p.rpd == 0 || used < p.rpd * 6 / 10 {
                return true;
            }
        }
        false
    }

    /// True when `fast` would use a different model than `primary`, so asking it first saves quota.
    pub async fn has_separate_fast(&self) -> bool {
        let (Ok(s), Ok(l)) = (self.settings().await, self.list().await) else { return false };
        let first = |r| candidates(&l, &s, r, None).into_iter().next().map(|(p, c)| (p.id, c.model));
        matches!((first(Role::Fast), first(Role::Primary)), (Some(a), Some(b)) if a != b)
    }

    fn state<R>(&self, p: &Provider, model: &str, f: impl FnOnce(&mut Live) -> R) -> R {
        f(self.live.lock().expect("lock").entry(p.lane(model)).or_default())
    }

    /// Asks the role's model, then the fallbacks in order. Fails only when every permitted option did.
    pub async fn chat(&self, role: Role, req: &Chat, call: Call<'_>) -> Result<Reply> {
        Ok(self.run(role, call, Job::Chat(req)).await?.0)
    }

    async fn run(&self, role: Role, call: Call<'_>, job: Job<'_>) -> Result<Done> {
        let s = self.settings().await?;
        let list = self.list().await?;
        let cands = candidates(&list, &s, role, call.only);
        if cands.is_empty() {
            bail!("no AI provider is set up for this");
        }
        if let Some(g) = call.group
            && call.only.is_none()
        {
            let today = call.at - crate::DAY;
            // Listening has limits of its own and must not use up the answers.
            let used: i64 = sqlx::query_scalar("SELECT count(*) FROM usage WHERE group_id = ? AND at > ? AND (role = 'audio') = ?")
                .bind(g)
                .bind(today)
                .bind(role == Role::Audio)
                .fetch_one(call.world)
                .await?;
            if used >= s.group_daily_requests {
                bail!("this group used its daily AI requests");
            }
        }
        let _slot = if role == Role::Audio { &self.ears } else { &self.slots }.acquire().await?;
        let mut why = vec![];
        // The best of several listeners, when none of them was sure.
        let mut best: Option<Reply> = None;
        for (i, (p, cfg)) in cands.iter().enumerate() {
            // Whisper does not know this language, so its other models do not either.
            if best.as_ref().is_some_and(|b| b.speech.sure == 0.0 && b.model.contains("whisper"))
                && cfg.model.contains("whisper")
                && cands[i..].iter().any(|c| !c.1.model.contains("whisper"))
            {
                continue;
            }
            if let Some(r) = self.refusal(p, &cfg.model, call.only.is_some()).await? {
                why.push(format!("{}: {r}", p.label));
                continue;
            }
            let began = std::time::Instant::now();
            for attempt in 0..3u32 {
                self.state(p, &cfg.model, |l| l.sent.push_back(wall()));
                let t0 = std::time::Instant::now();
                let res = match job {
                    Job::Chat(req) => self.chat_once(p, cfg, req).await,
                    Job::Embed(texts) => self.embed_once(p, cfg, texts).await,
                    Job::Hear(audio) => self.hear_once(p, cfg, audio).await,
                };
                let ms = t0.elapsed().as_millis() as i64;
                let (ok, usage, err) = match &res {
                    Ok((_, u)) => (true, u.clone(), None),
                    Err(Fail::Transient(e) | Fail::Cool(e, _) | Fail::Skip(e)) => (false, Usage::default(), Some(redact(e).into_owned())),
                };
                self.record(p, cfg, role, call, ok, ms, &usage, err.as_deref()).await?;
                match res {
                    Ok(((mut r, vectors), u)) => {
                        self.state(p, &cfg.model, |l| {
                            l.fails = 0;
                            l.latency = Some(l.latency.map_or(ms as f64, |x| x * 0.7 + ms as f64 * 0.3));
                        });
                        if i > 0 && best.is_none() {
                            let first = &cands[0];
                            let (a, b) = if first.0.id == p.id { (&cfg.model, &first.1.model) } else { (&p.label, &first.0.label) };
                            let message = format!("Fallback activated: {a} answered instead of {b}");
                            self.notices.send(Notice { level: "warn", message }).ok();
                        }
                        (r.provider, r.model, r.latency_ms, r.fallback) = (p.label.clone(), cfg.model.clone(), ms, i > 0);
                        (r.tokens_in, r.tokens_out, r.estimated) = (u.tokens_in, u.tokens_out, u.estimated);
                        if matches!(job, Job::Hear(_)) && r.speech.sure < Speech::CLEAR {
                            why.push(format!("{}: not sure what was said", p.label));
                            if best.as_ref().is_none_or(|b| r.speech.sure > b.speech.sure) {
                                best = Some(r);
                            }
                            break;
                        }
                        return Ok((r, vectors));
                    }
                    Err(Fail::Transient(e)) => {
                        // Worth up to two more tries with growing pauses, unless the failure itself took long.
                        if attempt < 2 && began.elapsed() < Duration::from_secs(12) {
                            let wait = 400 * 3u64.pow(attempt) + rand::random_range(0..300);
                            tokio::time::sleep(Duration::from_millis(wait)).await;
                            continue;
                        }
                        let open = self.state(p, &cfg.model, |l| {
                            l.fails += 1;
                            // Third failure in a row opens the breaker; each further one doubles the pause.
                            if l.fails >= 3 {
                                l.open_until = wall() + (15 * 2i64.pow((l.fails - 3).min(6))).min(600);
                            }
                            l.fails >= 3
                        });
                        if open {
                            self.notices
                                .send(Notice { level: "error", message: format!("{} keeps failing and is paused for a moment", p.label) })
                                .ok();
                        }
                        why.push(format!("{}: {e}", p.label));
                    }
                    Err(Fail::Cool(e, secs)) => {
                        if secs <= 8 && attempt == 0 && i + 1 == cands.len() {
                            // Nobody else to ask and a short wait: wait exactly as long as we were told to.
                            tokio::time::sleep(Duration::from_secs(secs.max(1) as u64)).await;
                            continue;
                        }
                        self.state(p, &cfg.model, |l| {
                            l.fails += 1;
                            l.open_until = wall() + secs;
                        });
                        self.notices
                            .send(Notice { level: "warn", message: format!("{} is paused for {}: {}", p.label, human(secs), redact(&e)) })
                            .ok();
                        why.push(format!("{}: {e}", p.label));
                    }
                    Err(Fail::Skip(e)) => why.push(format!("{}: {e}", p.label)),
                }
                break;
            }
        }
        match best {
            Some(r) => Ok((r, vec![])),
            None => bail!("{}", redact(&why.join("; "))),
        }
    }

    /// Seconds until this model may be asked again. Lets long test runs wait instead of failing.
    pub async fn wait_for(&self, id: i64, model: &str) -> Result<i64> {
        let p = self.get(id).await?;
        Ok(self.state(&p, model, |l| {
            let now = wall();
            let busy = p.rpm > 0 && l.sent.iter().filter(|t| now - **t < 60).count() as i64 >= (p.rpm - 1).max(1);
            let free = if busy { l.sent.iter().find(|t| now - **t < 60).map_or(0, |t| 61 - (now - t)) } else { 0 };
            free.max(l.open_until - now).max(0)
        }))
    }

    /// Reasons not to send a request at all. Our own limits sit below the provider's, so we never push past them.
    async fn refusal(&self, p: &Provider, model: &str, forced: bool) -> Result<Option<String>> {
        let (requests, tokens) = self.quota(p.id, Some(&p.lane(model).1)).await?;
        if p.rpd > 0 && requests >= p.rpd {
            return Ok(Some("daily request limit reached".into()));
        }
        if p.daily_tokens > 0 && tokens >= p.daily_tokens {
            return Ok(Some("daily token budget reached".into()));
        }
        Ok(self.state(p, model, |l| {
            let now = wall();
            while l.sent.front().is_some_and(|t| now - t >= 60) {
                l.sent.pop_front();
            }
            if l.open_until > now && !forced {
                Some(format!("paused for {}", human(l.open_until - now)))
            } else if p.rpm > 0 && l.sent.len() as i64 >= p.rpm {
                Some("requests per minute limit reached".into())
            } else {
                None
            }
        }))
    }

    #[allow(clippy::too_many_arguments)]
    async fn record(
        &self,
        p: &Provider,
        cfg: &RoleCfg,
        role: Role,
        call: Call<'_>,
        ok: bool,
        ms: i64,
        u: &Usage,
        err: Option<&str>,
    ) -> Result<()> {
        sqlx::query("INSERT INTO usage(at, provider, model, role, ok, latency_ms, tokens_in, tokens_out, estimated, group_id, error) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(call.at)
            .bind(&p.label)
            .bind(&cfg.model)
            .bind(role.name())
            .bind(ok)
            .bind(ms)
            .bind(u.tokens_in)
            .bind(u.tokens_out)
            .bind(u.estimated)
            .bind(call.group)
            .bind(err)
            .execute(call.world)
            .await?;
        sqlx::query("INSERT INTO quota(provider_id, day, model, requests, tokens) VALUES (?1,?2,?3,1,?4) ON CONFLICT DO UPDATE SET requests = requests + 1, tokens = tokens + ?4")
            .bind(p.id)
            .bind(wall() / crate::DAY)
            .bind(p.lane(&cfg.model).1)
            .bind(u.tokens_in + u.tokens_out)
            .execute(&self.db)
            .await?;
        sqlx::query("UPDATE providers SET last_ok = CASE WHEN ?2 THEN ?3 ELSE last_ok END, last_error = ?4 WHERE id = ?1")
            .bind(p.id)
            .bind(ok)
            .bind(wall())
            .bind(err)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    fn request(&self, p: &Provider, method: reqwest::Method, path: &str) -> Result<reqwest::RequestBuilder, Fail> {
        let mut r =
            self.http.request(method, format!("{}{path}", p.base_url)).timeout(Duration::from_secs(p.timeout_s.clamp(3, 300) as u64));
        if let Some(k) = self.key(p).map_err(|e| Fail::Cool(e.to_string(), 600))? {
            r = r.bearer_auth(k);
        }
        Ok(r)
    }

    async fn chat_once(&self, p: &Provider, cfg: &RoleCfg, req: &Chat) -> Result<(Done, Usage), Fail> {
        loop {
            let (level, no_effort) =
                self.state(p, &cfg.model, |l| (l.no_schema.get(&cfg.model).copied().unwrap_or(0), l.no_effort.contains(&cfg.model)));
            let content: Value = if req.images.is_empty() {
                json!(req.user)
            } else {
                let mut parts = vec![json!({"type": "text", "text": req.user})];
                parts.extend(req.images.iter().map(|b| json!({"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))}})));
                Value::Array(parts)
            };
            let mut body = json!({
                "model": cfg.model, "temperature": req.temperature, "max_tokens": req.max_tokens, "stream": false,
                "messages": [{"role": "system", "content": req.system}, {"role": "user", "content": content}],
            });
            if let Some((name, schema)) = &req.schema {
                match level {
                    0 => {
                        body["response_format"] =
                            json!({"type": "json_schema", "json_schema": {"name": name, "strict": true, "schema": schema}})
                    }
                    1 => body["response_format"] = json!({"type": "json_object"}),
                    _ => {}
                }
            }
            let effort = if no_effort { None } else { effort_for(&p.kind, &cfg.model, &cfg.effort) };
            if let Some(e) = effort {
                body["reasoning_effort"] = json!(e);
                if e != "none" {
                    // Thinking shares the output limit on most services. Leave room or the answer is cut off.
                    body["max_tokens"] = json!(req.max_tokens + 800);
                }
            }
            let res = self.request(p, reqwest::Method::POST, "/chat/completions")?.json(&body).send().await.map_err(net)?;
            let status = res.status();
            let headers = res.headers().clone();
            self.read_quota(p, &cfg.model, &headers);
            let bytes = read_capped(res, 4 << 20).await?;
            if status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY {
                let e = String::from_utf8_lossy(&bytes).to_lowercase();
                // Some models reject a feature. Remember that and ask again without it.
                if effort.is_some() && (e.contains("reasoning") || e.contains("thinking")) {
                    self.state(p, &cfg.model, |l| l.no_effort.push(cfg.model.clone()));
                    continue;
                }
                if req.schema.is_some()
                    && level < 2
                    && (e.contains("response_format") || e.contains("schema") || e.contains("json") || e.contains("structured"))
                {
                    self.state(p, &cfg.model, |l| l.no_schema.insert(cfg.model.clone(), level + 1));
                    continue;
                }
            }
            check(status, &headers, &bytes)?;
            if let Some(tier) = headers.get("x-inferway-tier").and_then(|v| v.to_str().ok())
                && tier != "free"
                && preset(&p.kind).kind == "inferway"
                && self.settings().await.is_ok_and(|s| s.free_only)
            {
                self.notices
                    .send(Notice {
                        level: "error",
                        message: format!("{} served a request outside the free tier, so it is paused until tomorrow", p.label),
                    })
                    .ok();
                self.state(p, &cfg.model, |l| l.open_until = (wall() / crate::DAY + 1) * crate::DAY);
            }
            let v: Value = serde_json::from_slice(&bytes).map_err(|_| Fail::Transient("sent an unreadable answer".into()))?;
            let text = strip_thinking(v["choices"][0]["message"]["content"].as_str().unwrap_or_default());
            if text.is_empty() {
                return Err(Fail::Skip(
                    if v["choices"][0]["finish_reason"] == "length" { "ran out of room before answering" } else { "sent an empty answer" }
                        .into(),
                ));
            }
            let mut u = Usage {
                tokens_in: v["usage"]["prompt_tokens"].as_i64().unwrap_or(0),
                tokens_out: v["usage"]["completion_tokens"].as_i64().unwrap_or(0),
                estimated: false,
            };
            if u.tokens_in == 0 {
                u = Usage {
                    tokens_in: crate::text::est_tokens(&(req.system.clone() + &req.user)) as i64,
                    tokens_out: crate::text::est_tokens(&text) as i64,
                    estimated: true,
                };
            }
            return Ok(((Reply { text, ..Default::default() }, vec![]), u));
        }
    }

    fn read_quota(&self, p: &Provider, model: &str, h: &reqwest::header::HeaderMap) {
        let num = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i64>().ok());
        let pair = num("x-ratelimit-remaining-requests")
            .zip(num("x-ratelimit-limit-requests"))
            .or(num("x-ratelimit-remaining").zip(num("x-ratelimit-limit")));
        if pair.is_some() {
            self.state(p, model, |l| l.remaining = pair);
        }
    }

    /// Vectors for the texts and the model that made them.
    pub async fn embed(&self, texts: &[String], call: Call<'_>) -> Result<(Vec<Vec<f32>>, String)> {
        let (r, v) = self.run(Role::Embed, call, Job::Embed(texts)).await?;
        Ok((v, r.model))
    }

    async fn embed_once(&self, p: &Provider, cfg: &RoleCfg, texts: &[String]) -> Result<(Done, Usage), Fail> {
        let res = self
            .request(p, reqwest::Method::POST, "/embeddings")?
            .json(&json!({"model": cfg.model, "input": texts}))
            .send()
            .await
            .map_err(net)?;
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = read_capped(res, 32 << 20).await?;
        check(status, &headers, &bytes)?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| Fail::Skip("sent unreadable vectors".into()))?;
        let vectors: Vec<Vec<f32>> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| d["embedding"].as_array().into_iter().flatten().filter_map(|x| x.as_f64().map(|f| f as f32)).collect())
            .collect();
        if vectors.len() != texts.len() || vectors.iter().any(Vec::is_empty) {
            return Err(Fail::Skip("sent the wrong number of vectors".into()));
        }
        let est = texts.iter().map(|t| crate::text::est_tokens(t) as i64).sum();
        Ok((
            (Reply::default(), vectors),
            Usage {
                tokens_in: v["usage"]["prompt_tokens"].as_i64().unwrap_or(est),
                tokens_out: 0,
                estimated: v["usage"]["prompt_tokens"].is_null(),
            },
        ))
    }

    /// Puts a WAV recording into words. Asks the next listener when one is not sure, and returns the best try.
    pub async fn transcribe(&self, wav: &[u8], call: Call<'_>) -> Result<Speech> {
        Ok(self.run(Role::Audio, call, Job::Hear(wav)).await?.0.speech)
    }

    async fn hear_once(&self, p: &Provider, cfg: &RoleCfg, wav: &[u8]) -> Result<(Done, Usage), Fail> {
        let chatty = p.kind == "gemini";
        let plain = self.state(p, &cfg.model, |l| l.no_schema.contains_key(&cfg.model));
        let req = if chatty {
            // Gemini has no transcription endpoint in its OpenAI-style API, but its chat models listen.
            let data = base64::engine::general_purpose::STANDARD.encode(wav);
            let mut body = json!({"model": cfg.model, "temperature": 0, "max_tokens": 2500, "messages": [{"role": "user", "content": [
                {"type": "text", "text": LISTEN}, {"type": "input_audio", "input_audio": {"data": data, "format": "wav"}}]}]});
            if let Some(e) = effort_for(&p.kind, &cfg.model, &cfg.effort) {
                body["reasoning_effort"] = json!(e);
            }
            self.request(p, reqwest::Method::POST, "/chat/completions")?.json(&body)
        } else {
            let part = reqwest::multipart::Part::bytes(wav.to_vec())
                .file_name("voice.wav")
                .mime_str("audio/wav")
                .map_err(|e| Fail::Skip(e.to_string()))?;
            self.request(p, reqwest::Method::POST, "/audio/transcriptions")?.multipart(
                reqwest::multipart::Form::new()
                    .text("model", cfg.model.clone())
                    .text("response_format", if plain { "json" } else { "verbose_json" })
                    .text("temperature", "0")
                    .part("file", part),
            )
        };
        // Uploading and listening take longer than reading a chat message. A busy chat model is not worth a long wait.
        let secs = wav.len() as u64 / 32_000;
        let limit = if chatty { 25 + secs / 4 } else { p.timeout_s.clamp(45, 300) as u64 };
        let res = req.timeout(Duration::from_secs(limit)).send().await.map_err(net)?;
        let (status, headers) = (res.status(), res.headers().clone());
        self.read_quota(p, &cfg.model, &headers);
        let bytes = read_capped(res, 4 << 20).await?;
        if status == StatusCode::BAD_REQUEST && !chatty && !plain && String::from_utf8_lossy(&bytes).contains("response_format") {
            self.state(p, &cfg.model, |l| l.no_schema.insert(cfg.model.clone(), 1));
            return Err(Fail::Transient("does not say how sure it is".into()));
        }
        check(status, &headers, &bytes)?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| Fail::Skip("sent an unreadable transcript".into()))?;
        let speech = if chatty {
            told(&strip_thinking(v["choices"][0]["message"]["content"].as_str().unwrap_or_default()), &cfg.model)
        } else {
            whispered(&v)
        };
        let u = Usage {
            tokens_in: v["usage"]["prompt_tokens"].as_i64().unwrap_or(0),
            tokens_out: v["usage"]["completion_tokens"].as_i64().unwrap_or(0),
            estimated: false,
        };
        Ok(((Reply { speech, ..Default::default() }, vec![]), u))
    }

    /// Asks the service which models it has and saves the list.
    pub async fn discover(&self, id: i64) -> Result<Vec<String>> {
        let p = self.get(id).await?;
        let say = |f: Fail| match f {
            Fail::Transient(e) | Fail::Cool(e, _) | Fail::Skip(e) => anyhow!("{}", redact(&e)),
        };
        let res = self.request(&p, reqwest::Method::GET, "/models").map_err(say)?.send().await.map_err(|e| say(net(e)))?;
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = read_capped(res, 16 << 20).await.map_err(say)?;
        check(status, &headers, &bytes).map_err(say)?;
        let v: Value = serde_json::from_slice(&bytes).context("the service did not return a model list")?;
        let mut ids: Vec<String> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str())
            .map(|s| s.trim_start_matches("models/").to_string())
            .collect();
        ids.sort();
        ids.dedup();
        ids.truncate(1000);
        sqlx::query("UPDATE providers SET models = ?, last_error = NULL WHERE id = ?")
            .bind(serde_json::to_string(&ids)?)
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(ids)
    }

    pub fn reset(&self, id: i64) {
        self.live.lock().expect("lock").retain(|k, _| k.0 != id);
    }
}

#[derive(Clone, Default)]
struct Usage {
    tokens_in: i64,
    tokens_out: i64,
    estimated: bool,
}
/// What a request produced: text, or vectors for embeddings.
type Done = (Reply, Vec<Vec<f32>>);
#[derive(Clone, Copy)]
enum Job<'a> {
    Chat(&'a Chat),
    Embed(&'a [String]),
    Hear(&'a [u8]),
}

/// Who to ask, in order: the role's own model, the fallback, the local model, then every other enabled
/// provider by priority. Anything free-only mode forbids is left out here and nowhere else.
fn candidates(list: &[Provider], s: &AiSettings, role: Role, only: Option<(i64, &str)>) -> Vec<(Provider, RoleCfg)> {
    let mut out: Vec<(Provider, RoleCfg)> = vec![];
    let mut push = |cfg: RoleCfg| {
        if let Some(p) = list.iter().find(|p| p.id == cfg.provider)
            && (p.enabled && (role.hearing() || !p.hearing_only) || only.is_some())
            && !cfg.model.is_empty()
            && p.allows(&cfg.model, s.free_only)
            && !out.iter().any(|(q, c)| q.id == p.id && c.model == cfg.model)
        {
            out.push((p.clone(), cfg));
        }
    };
    if let Some((provider, model)) = only {
        let effort = s.roles.values().find(|r| r.provider == provider && r.model == model).map_or_else(auto, |r| r.effort.clone());
        push(RoleCfg { provider, model: model.into(), effort });
        return out;
    }
    let text = matches!(role, Role::Primary | Role::Fast | Role::Fallback | Role::Local);
    let wanted = match role {
        Role::Audio => vec![role, Role::AudioBackup],
        _ if text => vec![role, Role::Fallback, Role::Local],
        _ => vec![role],
    };
    for c in wanted.iter().filter_map(|r| s.roles.get(r)) {
        push(c.clone());
    }
    // Services made for listening come first. A chat model only hears what they could not make out.
    let mut order: Vec<&Provider> = list.iter().collect();
    order.sort_by_key(|p| role == Role::Audio && p.kind == "gemini");
    for p in order {
        for r in if role == Role::Audio { vec![role, Role::AudioBackup] } else { vec![role] } {
            if let Some(model) = p.default_model(r) {
                push(RoleCfg { provider: p.id, model, effort: auto() });
            }
        }
    }
    out
}

/// Short chat replies need little or no thinking. Values follow each service's documentation.
fn effort_for(kind: &str, model: &str, wanted: &str) -> Option<&'static str> {
    match wanted {
        "none" => Some("none"),
        "minimal" => Some("minimal"),
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        _ => match kind {
            "gemini" if model.contains("helium") || model.contains("flash-lite") => Some("minimal"),
            "gemini" => Some("low"),
            "groq" if model.contains("gpt-oss") => Some("low"),
            "groq" | "inferway" | "ollama" | "lmstudio" => Some("none"),
            "openrouter" => Some("low"),
            _ => None,
        },
    }
}

const LISTEN: &str = include_str!("../../../prompts/listen.md");

/// Languages Whisper writes down well, with the confidence it has to beat. The first three are spoken here every day.
const WHISPER: [(&str, f32); 26] = [
    ("english", 0.2),
    // Kurdish is easily taken for these two.
    ("arabic", -0.1),
    ("turkish", -0.1),
    ("german", -0.05),
    ("french", -0.05),
    ("spanish", -0.05),
    ("italian", -0.05),
    ("portuguese", -0.05),
    ("dutch", -0.05),
    ("russian", -0.05),
    ("ukrainian", -0.05),
    ("polish", -0.05),
    ("swedish", -0.05),
    ("norwegian", -0.05),
    ("danish", -0.05),
    ("finnish", -0.05),
    ("czech", -0.05),
    ("greek", -0.05),
    ("romanian", -0.05),
    ("hungarian", -0.05),
    ("hindi", -0.05),
    ("indonesian", -0.05),
    ("vietnamese", -0.05),
    ("chinese", -0.05),
    ("japanese", -0.05),
    ("korean", -0.05),
];

/// What Whisper makes up when there is music, noise or nothing at all. Learned from film subtitles.
const PHANTOMS: [&str; 12] = [
    "thank you",
    "thanks for watching",
    "thank you for watching",
    "please subscribe",
    "subtitles by the amara org community",
    "you",
    "bye",
    "altyazi m k",
    "altyazı m k",
    "izlediğiniz için teşekkür ederim",
    "ترجمة نانسي قنقر",
    "اشتركوا في القناة",
];

/// Whisper's own numbers turned into one. Kurdish is not among its languages: it writes confident nonsense and
/// calls it Icelandic, Persian or Kazakh, so a language it does not know well counts as not understood.
fn whispered(v: &Value) -> Speech {
    // Noise comes back as a lonely full stop.
    let text = v["text"].as_str().filter(|t| t.chars().any(char::is_alphanumeric)).unwrap_or_default().trim().to_string();
    let language = v["language"].as_str().unwrap_or_default().to_lowercase();
    let segments = v["segments"].as_array().map(Vec::as_slice).unwrap_or_default();
    let of = |s: &Value, k: &str, d: f64| s[k].as_f64().unwrap_or(d);
    let long = |s: &Value| (of(s, "end", 1.0) - of(s, "start", 0.0)).max(0.1);
    let sure = if text.is_empty() {
        0.01
    } else if segments.is_empty() {
        // This service only returns the words.
        Speech::CLEAR
    } else {
        let all: f64 = segments.iter().map(long).sum();
        let mean = segments.iter().map(|s| of(s, "avg_logprob", -1.0) * long(s)).sum::<f64>() / all;
        let silent = segments.iter().map(|s| of(s, "no_speech_prob", 0.0) * long(s)).sum::<f64>() / all;
        let looping = segments.iter().any(|s| of(s, "compression_ratio", 1.0) > 2.4);
        // Lowercasing the Turkish İ leaves a stray dot behind that would split the word.
        let plain = crate::text::words(&text.replace('İ', "i")).join(" ");
        match WHISPER.iter().find(|w| w.0 == language) {
            Some(_) if looping || silent > 0.6 || PHANTOMS.contains(&plain.as_str()) && silent > 0.05 => 0.01,
            Some((_, bonus)) => (mean.exp() as f32 + bonus).clamp(0.01, 1.0),
            None => 0.0,
        }
    };
    let name = language.chars().next().map(|c| c.to_uppercase().collect::<String>() + &language[c.len_utf8()..]).unwrap_or_default();
    Speech { text, language: name, english: String::new(), sure }
}

/// The four lines a chat model answers with.
fn told(s: &str, model: &str) -> Speech {
    let line = |k: &str| {
        s.lines()
            .filter_map(|l| l.trim().trim_matches('*').split_once(':'))
            .find(|(a, _)| a.trim().trim_matches('*').eq_ignore_ascii_case(k))
            .map(|(_, b)| b.trim().trim_matches('*').trim().to_string())
            .unwrap_or_default()
    };
    let (text, language) = (line("words"), line("language"));
    let kurdish = ["sorani", "kurmanji", "badini", "kurdish"].iter().any(|k| language.to_lowercase().contains(k));
    let sure = line("sure").trim_end_matches('%').parse::<f32>().unwrap_or(50.0) / 100.0;
    let sure = match (text.is_empty(), kurdish && model.contains("lite")) {
        (true, _) => 0.01,
        // The small model mixes up the dialects while claiming to be certain.
        (_, true) => sure.min(0.6),
        _ => sure.clamp(0.01, 1.0),
    };
    Speech { text, language, english: line("english"), sure }
}

fn local_host(u: &reqwest::Url) -> bool {
    u.host_str().is_some_and(|h| {
        h == "localhost"
            || h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| match ip {
                std::net::IpAddr::V4(v) => v.is_loopback() || v.is_private(),
                std::net::IpAddr::V6(v) => v.is_loopback(),
            })
            || h == "host.docker.internal"
            || !h.contains('.')
    })
}

fn net(e: reqwest::Error) -> Fail {
    Fail::Transient(if e.is_timeout() {
        "took too long to answer".into()
    } else if e.is_connect() {
        "could not be reached".into()
    } else {
        e.without_url().to_string()
    })
}

async fn read_capped(mut res: reqwest::Response, max: usize) -> Result<Vec<u8>, Fail> {
    let mut out = vec![];
    while let Some(c) = res.chunk().await.map_err(net)? {
        if out.len() + c.len() > max {
            return Err(Fail::Skip("sent an answer that is far too large".into()));
        }
        out.extend_from_slice(&c);
    }
    Ok(out)
}

fn check(status: StatusCode, h: &reqwest::header::HeaderMap, body: &[u8]) -> Result<(), Fail> {
    if status.is_success() {
        return Ok(());
    }
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    // Gemini wraps errors in an array.
    let e = if v.is_array() { &v[0]["error"] } else { &v["error"] };
    let msg: String = e["message"].as_str().or(e.as_str()).or(v["message"].as_str()).unwrap_or("").chars().take(200).collect();
    let say = |s: &str| if msg.is_empty() { s.to_string() } else { format!("{s} ({msg})") };
    Err(match status.as_u16() {
        429 => {
            let wait =
                h.get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<f64>().ok()).map_or(60, |s| s.ceil() as i64);
            let daily = msg.to_lowercase().contains("per day") || msg.to_lowercase().contains("daily");
            Fail::Cool(say("rate limit reached"), if daily { wait.max(3600) } else { wait.clamp(1, 6 * 3600) })
        }
        401 | 403 => Fail::Cool(say("rejected the API key"), 600),
        402 => Fail::Cool(say("wants payment"), 3600),
        404 => Fail::Skip(say("does not have that model")),
        408 | 500..=599 => Fail::Transient(say(&format!("had a server problem, HTTP {status}"))),
        _ => Fail::Skip(say(&format!("refused the request, HTTP {status}"))),
    })
}

fn human(s: i64) -> String {
    if s < 90 {
        format!("{s}s")
    } else if s < 5400 {
        format!("{}m", s / 60)
    } else {
        format!("{}h", s / 3600)
    }
}

/// Private reasoning never leaves this function.
fn strip_thinking(s: &str) -> String {
    let s = match (s.find("<think>"), s.rfind("</think>")) {
        (_, Some(b)) => &s[b + 8..],
        (Some(a), None) => &s[..a],
        _ => s,
    };
    s.trim().to_string()
}

/// Finds the JSON object in a model answer, with or without code fences and chatter around it.
pub fn json_in(s: &str) -> Option<Value> {
    let (a, b) = (s.find('{')?, s.rfind('}')?);
    (a < b).then(|| serde_json::from_str(&s[a..=b]).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, extract::State, http::HeaderMap, routing::post};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    type Handler = Arc<dyn Fn(usize, Value) -> (u16, Vec<(&'static str, String)>, Value) + Send + Sync>;
    #[derive(Clone)]
    struct Srv(Handler, Arc<AtomicUsize>);

    async fn serve(
        h: impl Fn(usize, Value) -> (u16, Vec<(&'static str, String)>, Value) + Send + Sync + 'static,
    ) -> (String, Arc<AtomicUsize>) {
        let hits = Arc::new(AtomicUsize::new(0));
        let answer = async |State(s): State<Srv>, b: axum::body::Bytes| {
            let (code, hs, v) = (s.0)(s.1.fetch_add(1, SeqCst), serde_json::from_slice(&b).unwrap_or_else(|_| form(&b)));
            let mut m = HeaderMap::new();
            for (k, v) in hs {
                m.insert(k, v.parse().unwrap());
            }
            (axum::http::StatusCode::from_u16(code).unwrap(), m, Json(v))
        };
        let app = Router::new()
            .route("/chat/completions", post(answer))
            .route("/audio/transcriptions", post(answer))
            .with_state(Srv(Arc::new(h), hits.clone()));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        (url, hits)
    }
    /// An uploaded recording, as far as the tests care.
    fn form(b: &[u8]) -> Value {
        let s = String::from_utf8_lossy(b);
        let field = |k: &str| s.split(&format!("name=\"{k}\"\r\n\r\n")).nth(1).and_then(|x| x.split("\r\n").next()).map(String::from);
        json!({"model": field("model"), "detail": field("response_format"), "wav": s.contains("filename=\"voice.wav\"")})
    }
    fn whisper(language: &str, text: &str, logprob: f64) -> Value {
        json!({"language": language, "text": text, "segments": [
            {"start": 0.0, "end": 3.0, "avg_logprob": logprob, "no_speech_prob": 0.0, "compression_ratio": 1.1}]})
    }
    fn ok(text: &str) -> (u16, Vec<(&'static str, String)>, Value) {
        (200, vec![], json!({"choices": [{"message": {"content": text}}], "usage": {"prompt_tokens": 10, "completion_tokens": 5}}))
    }
    async fn setup(urls: &[&str]) -> (Arc<Providers>, Db, Vec<i64>) {
        let (app, world) = (db::memory().await.unwrap(), db::memory().await.unwrap());
        let f = std::env::temp_dir().join(format!("tmb-prov-{}-{}", std::process::id(), rand::random::<u32>()));
        let p = Providers::new(app, Vault::open(&f).unwrap()).unwrap();
        std::fs::remove_file(&f).ok();
        let mut ids = vec![];
        for (i, u) in urls.iter().enumerate() {
            let id = p.add("custom", Some(&format!("p{i}")), Some(u), Some("sk-testkey-1234567890")).await.unwrap();
            sqlx::query("UPDATE providers SET free_models = '[\"m\"]' WHERE id = ?").bind(id).execute(&p.db).await.unwrap();
            ids.push(id);
        }
        (p, world, ids)
    }
    fn call(w: &Db) -> Call<'_> {
        Call { world: w, at: wall(), group: Some(1), only: None }
    }
    fn ask() -> Chat {
        Chat {
            system: "s".into(),
            user: "u".into(),
            schema: Some(("d", json!({"type": "object"}))),
            temperature: 0.5,
            max_tokens: 50,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn fails_over_and_opens_the_breaker() {
        let (bad, bad_hits) = serve(|_, _| (500, vec![], json!({"error": {"message": "boom"}}))).await;
        let (good, _) = serve(|_, _| ok("{\"a\":1}")).await;
        let (p, w, _) = setup(&[&bad, &good]).await;
        let mut notes = p.notices.subscribe();
        for _ in 0..3 {
            let r = p.chat(Role::Primary, &ask(), call(&w)).await.unwrap();
            assert_eq!((r.provider.as_str(), r.fallback, r.tokens_out), ("p1", true, 5));
        }
        assert_eq!(bad_hits.load(SeqCst), 9, "two retries per request");
        p.chat(Role::Primary, &ask(), call(&w)).await.unwrap();
        assert_eq!(bad_hits.load(SeqCst), 9, "breaker is open, no more traffic");
        assert!(notes.recv().await.unwrap().message.contains("Fallback activated"));
        assert_eq!(p.health().await.unwrap()[0].status, "cooling");
    }

    #[tokio::test]
    async fn respects_retry_after_and_budgets() {
        let (limited, hits) = serve(|_, _| (429, vec![("retry-after", "120".into())], json!({"error": {"message": "slow down"}}))).await;
        let (p, w, ids) = setup(&[&limited]).await;
        assert!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap_err().to_string().contains("rate limit"));
        assert!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap_err().to_string().contains("paused"));
        assert_eq!(hits.load(SeqCst), 1, "a 429 is never retried early");

        let (good, hits) = serve(|_, _| ok("{}")).await;
        let (p, w, ids2) = setup(&[&good]).await;
        sqlx::query("UPDATE providers SET daily_tokens = 30").execute(&p.db).await.unwrap();
        for _ in 0..2 {
            p.chat(Role::Primary, &ask(), call(&w)).await.unwrap();
        }
        assert!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap_err().to_string().contains("token budget"));
        assert_eq!(hits.load(SeqCst), 2);
        sqlx::query("UPDATE providers SET daily_tokens = 0, rpm = 2").execute(&p.db).await.unwrap();
        assert!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap_err().to_string().contains("per minute"));
        let _ = (ids, ids2);
    }

    #[tokio::test]
    async fn free_only_blocks_paid_models() {
        let (good, hits) = serve(|_, _| ok("{}")).await;
        let (p, w, ids) = setup(&[&good]).await;
        let mut s = AiSettings::default();
        s.roles.insert(Role::Primary, RoleCfg { provider: ids[0], model: "paid-model".into(), effort: auto() });
        db::put(&p.db, "ai", &s).await.unwrap();
        assert_eq!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap().model, "m", "uses the free model instead");
        let forced = Call { only: Some((ids[0], "paid-model")), ..call(&w) };
        assert!(p.chat(Role::Primary, &ask(), forced).await.is_err());
        assert_eq!(hits.load(SeqCst), 1);
        s.free_only = false;
        db::put(&p.db, "ai", &s).await.unwrap();
        assert_eq!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap().model, "paid-model");
    }

    #[tokio::test]
    async fn drops_features_a_model_rejects() {
        let (srv, hits) = serve(|_, b| match b["response_format"]["type"].as_str() {
            Some("json_schema") => (400, vec![], json!({"error": {"message": "response_format json_schema is not supported"}})),
            _ => ok("<think>secret plan</think>```json\n{\"a\":1}\n```"),
        })
        .await;
        let (p, w, _) = setup(&[&srv]).await;
        let r = p.chat(Role::Primary, &ask(), call(&w)).await.unwrap();
        assert!(!r.text.contains("secret plan"));
        assert_eq!(json_in(&r.text).unwrap()["a"], 1);
        p.chat(Role::Primary, &ask(), call(&w)).await.unwrap();
        assert_eq!(hits.load(SeqCst), 3, "remembers after the first rejection");
    }

    #[tokio::test]
    async fn keys_are_encrypted_masked_and_not_sent_in_the_clear() {
        let (p, _, ids) = setup(&["http://localhost:1"]).await;
        let row = p.get(ids[0]).await.unwrap();
        assert_eq!(row.key_hint, "sk-…7890");
        assert!(!String::from_utf8_lossy(row.key_enc.as_ref().unwrap()).contains("testkey"));
        assert!(!serde_json::to_string(&row).unwrap().contains("key_enc"));
        assert!(p.add("custom", None, Some("http://example.com/v1"), Some("sk-abc")).await.is_err());
        assert!(p.add("groq", None, None, None).await.is_err());
    }

    /// Groq first, Gemini second, each with its own pretend server. Returns who was asked, in order.
    async fn listeners(
        groq: impl Fn(&str) -> (u16, Vec<(&'static str, String)>, Value) + Send + Sync + 'static,
        gemini: &'static str,
    ) -> (Arc<Providers>, Db, Arc<Mutex<Vec<String>>>) {
        let asked = Arc::new(Mutex::new(vec![]));
        let (a, b) = (asked.clone(), asked.clone());
        let (groq, _) = serve(move |_, q| {
            let m = q["model"].as_str().unwrap();
            assert!(m == "openai/gpt-oss-120b" || q["wav"] == true && q["detail"] == "verbose_json");
            a.lock().unwrap().push(m.into());
            groq(m)
        })
        .await;
        let (google, _) = serve(move |_, q| {
            assert_eq!(q["messages"][0]["content"][1]["input_audio"]["format"], "wav");
            b.lock().unwrap().push(q["model"].as_str().unwrap().into());
            ok(gemini)
        })
        .await;
        let (p, w, ids) = setup(&[&groq, &google]).await;
        // Gemini stands first in the list, and still only gets what Whisper could not make out.
        sqlx::query("UPDATE providers SET priority = -1 WHERE id = ?").bind(ids[1]).execute(&p.db).await.unwrap();
        for (id, kind, rpd) in [(ids[0], "groq", 100), (ids[1], "gemini", 0)] {
            let free = serde_json::to_string(preset(kind).free_models).unwrap();
            sqlx::query("UPDATE providers SET kind = ?, free_models = ?, rpd = ?, hearing_only = ? WHERE id = ?")
                .bind(kind)
                .bind(free)
                .bind(rpd)
                .bind(kind == "gemini")
                .bind(id)
                .execute(&p.db)
                .await
                .unwrap();
        }
        (p, w, asked)
    }
    const SORANI: &str = "language: Sorani\nsure: 92\nwords: سڵاو، چۆنی؟\nenglish: Hi, how are you?";

    #[tokio::test]
    async fn another_listener_helps_when_the_first_is_not_sure() {
        // Clear English needs one look.
        let (p, w, asked) = listeners(|_| (200, vec![], whisper("English", " hello there", -0.2)), SORANI).await;
        let s = p.transcribe(b"RIFF", call(&w)).await.unwrap();
        assert_eq!((s.text.as_str(), s.language.as_str(), s.sure >= Speech::CLEAR), ("hello there", "English", true));
        assert_eq!(*asked.lock().unwrap(), ["whisper-large-v3-turbo"]);

        // Kurdish: Whisper calls it something else, so its bigger brother is not asked either.
        let (p, w, asked) = listeners(|_| (200, vec![], whisper("icelandic", "Slao choni", -0.3)), SORANI).await;
        let s = p.transcribe(b"RIFF", call(&w)).await.unwrap();
        assert_eq!((s.language.as_str(), s.english.as_str()), ("Sorani", "Hi, how are you?"));
        assert_eq!(*asked.lock().unwrap(), ["whisper-large-v3-turbo", "gemini-helium"]);

        // A difficult recording in a language it knows: the bigger model comes first.
        let hard = |m: &str| (200, vec![], whisper("turkish", "merhaba", if m.ends_with("turbo") { -0.9 } else { -0.1 }));
        let (p, w, asked) = listeners(hard, SORANI).await;
        assert_eq!(p.transcribe(b"RIFF", call(&w)).await.unwrap().text, "merhaba");
        assert_eq!(*asked.lock().unwrap(), ["whisper-large-v3-turbo", "whisper-large-v3"]);

        // Nobody is sure: the best try comes back, marked as what it is.
        let (p, w, _) =
            listeners(|_| (200, vec![], whisper("turkish", "belki", -0.6)), "language: Turkish\nsure: 30\nwords: bilmem\nenglish: x").await;
        let s = p.transcribe(b"RIFF", call(&w)).await.unwrap();
        assert!(s.text == "belki" && s.sure > Speech::ROUGH && s.sure < Speech::CLEAR, "{s:?}");
    }

    #[tokio::test]
    async fn limits_count_per_model_and_hearing_only_means_it() {
        let full = |m: &str| match m {
            "whisper-large-v3-turbo" => (429, vec![("retry-after", "600".to_string())], json!({"error": {"message": "RPD: Limit 100"}})),
            "whisper-large-v3" => (200, vec![], whisper("english", "still here", -0.1)),
            _ => ok("{}"),
        };
        let (p, w, asked) = listeners(full, SORANI).await;
        for _ in 0..2 {
            assert_eq!(p.transcribe(b"RIFF", call(&w)).await.unwrap().text, "still here");
        }
        assert_eq!(
            *asked.lock().unwrap(),
            ["whisper-large-v3-turbo", "whisper-large-v3", "whisper-large-v3"],
            "a full model is left alone"
        );
        assert_eq!(p.chat(Role::Primary, &ask(), call(&w)).await.unwrap().model, "openai/gpt-oss-120b", "its text model is not full");

        let groq = p.list().await.unwrap().iter().find(|p| p.kind == "groq").unwrap().id;
        sqlx::query("UPDATE providers SET enabled = 0 WHERE id = ?").bind(groq).execute(&p.db).await.unwrap();
        assert!(p.available(Role::Audio).await && !p.available(Role::Primary).await && !p.available(Role::Vision).await);
        assert!(p.chat(Role::Primary, &ask(), call(&w)).await.is_err(), "Gemini may listen and nothing else");
        assert_eq!(p.transcribe(b"RIFF", call(&w)).await.unwrap().language, "Sorani");
    }

    #[tokio::test]
    async fn a_short_pause_is_waited_out_when_nobody_else_can_help() {
        let (busy, hits) = serve(|n, _| match n {
            0 => (429, vec![("retry-after", "1".into())], json!({"error": {"message": "slow down"}})),
            _ => ok("{}"),
        })
        .await;
        let (p, w, _) = setup(&[&busy]).await;
        let t = std::time::Instant::now();
        p.chat(Role::Primary, &ask(), call(&w)).await.unwrap();
        assert!(hits.load(SeqCst) == 2 && t.elapsed() >= Duration::from_secs(1));
    }

    #[test]
    fn transcripts_are_judged_before_they_are_believed() {
        let sure = |v: Value| whispered(&v).sure;
        assert!(sure(whisper("Arabic", "مرحبا كيف حالك", -0.1)) > Speech::CLEAR);
        assert_eq!(sure(whisper("kazakh", "бір екі", -0.1)), 0.0, "what it calls Kurdish");
        assert!(sure(whisper("english", "mumble", -1.6)) < Speech::CLEAR);
        let quiet = |language: &str, text: &str, silent: f64| {
            let mut v = whisper(language, text, -0.1);
            v["segments"][0]["no_speech_prob"] = json!(silent);
            sure(v)
        };
        for (l, t) in [("english", " Thank you."), ("turkish", "İzlediğiniz için teşekkür ederim."), ("turkish", "Altyazı M.K.")] {
            assert!(quiet(l, t, 0.2) < Speech::ROUGH, "{t} is what it writes when it hears nothing");
        }
        assert!(quiet("english", "Thank you.", 0.0) > Speech::CLEAR, "people do say thank you");
        assert!(quiet("english", "anything at all", 0.9) < Speech::ROUGH);
        assert!(whispered(&whisper("english", " .", -0.1)).text.is_empty(), "noise");
        let mut v = whisper("english", "no no no no no no no no no", -0.1);
        v["segments"][0]["compression_ratio"] = json!(9.0);
        assert!(sure(v) < Speech::ROUGH, "it got stuck");

        let s = told("**language:** Kurmanji\n**sure:** 95%\n**words:** tu çawa yî?\n**english:** how are you?", "gemini-helium");
        assert_eq!((s.text.as_str(), s.language.as_str(), s.english.as_str(), s.sure), ("tu çawa yî?", "Kurmanji", "how are you?", 0.95));
        assert!(told("language: Kurmanji\nsure: 95\nwords: a\nenglish: b", "gemini-3.5-flash-lite").sure < Speech::CLEAR);
        assert!(told("language: Music\nsure: 99\nwords:\nenglish:", "gemini-helium").sure < Speech::ROUGH, "nobody spoke");
        assert!(told("I am sorry, I cannot do that.", "gemini-helium").sure < Speech::ROUGH);
    }

    #[test]
    fn wildcards() {
        assert!(glob("*:free", "z-ai/glm:free") && !glob("*:free", "z-ai/glm") && glob("*", "x") && glob("a", "a") && !glob("a", "ab"));
    }
}
