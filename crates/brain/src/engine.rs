//! Puts the parts together: hear a message, consider it, speak or stay quiet, remember what was said.
//!
//! The ten stages from the design are recorded as `Step`s on every outcome: preprocess, context,
//! classification, memory, social decision, generation, personality, quality, safety, delivery.
use crate::classify::{Class, Intent, Tone, classify};
use crate::context::{self, Msg, Session};
use crate::db::Db;
use crate::gate::{self, Cooldowns, Gate, Trigger};
use crate::groups;
use crate::lexicon::Situation;
use crate::memory::{self, Member, Memory};
use crate::offline::{self, Post};
use crate::providers::{Call, Providers, Reply, Role, json_in};
use crate::settings::{GroupSettings, Mood};
use crate::stickers::{self, Sticker};
use crate::{humor, persona, prompt, quality, safety, secrets, text};
use anyhow::{Result, anyhow};
use rand::{Rng, SeedableRng, rngs::StdRng};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, LazyLock};
use std::time::Instant;

pub const BOT_NAME: &str = "TrustMeBro";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Ignore,
    Reply,
    Answer,
    PlayfulRoast,
    Sticker,
    Gif,
    Meme,
    Reaction,
    Question,
    Callback,
    #[default]
    RemainSilent,
}
impl Action {
    pub fn name(self) -> &'static str {
        ["IGNORE", "REPLY", "ANSWER", "PLAYFUL_ROAST", "STICKER", "GIF", "MEME", "REACTION", "QUESTION", "CALLBACK", "REMAIN_SILENT"]
            [self as usize]
    }
    /// How it is stored in `sent.kind`.
    pub fn kind(self) -> String {
        self.name().to_lowercase()
    }
    pub fn silent(self) -> bool {
        matches!(self, Action::Ignore | Action::RemainSilent)
    }
}

/// Reactions every Telegram chat accepts from a bot.
pub const REACTIONS: [&str; 21] =
    ["👍", "👎", "❤", "🔥", "🎉", "😁", "🤔", "🤯", "😱", "😢", "👏", "🤣", "💔", "🤨", "👀", "🤡", "🥱", "😐", "🫡", "🗿", "🙏"];

/// What a model proposes. Nothing in it is trusted until `polish` has been through it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Decision {
    pub action: Action,
    pub confidence: f32,
    pub context_relevance: f32,
    pub humor_score: f32,
    pub sensitivity_risk: f32,
    pub reply_target: Option<i64>,
    pub response: String,
    pub emotion: String,
    pub delay_seconds: f32,
    pub topic: String,
    pub tone: String,
    pub summary: String,
}

impl Decision {
    /// Weak models send numbers as strings, odd casing and missing fields. A missing score counts as
    /// "not convinced", which keeps the bot quiet rather than loud.
    fn parse(v: &Value) -> Option<Decision> {
        let num = |k: &str| v[k].as_f64().or_else(|| v[k].as_str()?.trim().parse().ok());
        let score = |k: &str, d: f64| {
            num(k).map_or(d, |x| if x > 1.0 && x <= 100.0 { x / if x > 10.0 { 100.0 } else { 10.0 } } else { x }).clamp(0.0, 1.0) as f32
        };
        let word = |k: &str, n: usize| text::clean(v[k].as_str().unwrap_or(""), n);
        let action = v["action"].as_str()?.trim().to_uppercase().replace([' ', '-'], "_");
        Some(Decision {
            action: serde_json::from_value(json!(action)).ok()?,
            confidence: score("confidence", 0.4),
            context_relevance: score("context_relevance", 0.4),
            humor_score: score("humor_score", 0.3),
            sensitivity_risk: score("sensitivity_risk", 0.3),
            reply_target: num("reply_target").map(|x| x as i64),
            response: word("response", 2000),
            emotion: word("emotion", 40),
            delay_seconds: num("delay_seconds").unwrap_or(3.0).clamp(0.0, 60.0) as f32,
            topic: word("topic", 40).to_lowercase(),
            tone: word("tone", 30).to_lowercase(),
            summary: secrets::redact(&word("summary", 140)).into_owned(),
        })
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Incoming {
    pub group: i64,
    pub tg_id: i64,
    pub user_id: i64,
    pub name: String,
    pub username: Option<String>,
    pub text: String,
    /// `text`, `photo`, `gif`, `video`, `sticker`, `voice` or `file`.
    pub kind: String,
    /// What is known about the file: its name, or what was seen or heard in it.
    pub about: String,
    /// The passage they marked while replying.
    pub quote: String,
    /// What they reply to, for messages that are too old to be remembered.
    pub parent_text: String,
    pub reply_to: Option<i64>,
    pub at: i64,
    /// Mentioned by username, or a reply to a message of the bot. The bot's name in the text is detected here too.
    pub to_bot: bool,
    /// A reply to or a mention of another member.
    pub to_other: bool,
}

/// A stored message and everything learned from it locally.
#[derive(Clone, Debug, Serialize)]
pub struct Heard {
    pub msg: Msg,
    pub class: Class,
    pub direct: bool,
    pub reply_to_bot: bool,
    /// Ready-made answer to a memory or boundary request. No model needed.
    pub answer: Option<String>,
    pub request: Option<memory::Request>,
    /// Something they said earlier that this contradicts.
    pub claim: Option<Memory>,
    pub feedback: Option<f64>,
    /// A phrase that several members keep repeating, now waiting for the owner's approval.
    pub suggested: Option<String>,
    pub turned_serious: bool,
    pub steps: Vec<Step>,
}

impl Heard {
    /// Joins a quick follow-up by the same person, so "yo" + "trustmebro" + "best pizza?" gets one reply.
    pub fn merge(self, next: Heard) -> Heard {
        let body = format!("{}\n{}", self.msg.text, next.msg.text);
        let mut class = classify(&strip_label(&body));
        class.empty &= self.class.empty && next.class.empty;
        class.seriousness = class.seriousness.max(self.class.seriousness).max(next.class.seriousness);
        class.crisis |= self.class.crisis || next.class.crisis;
        Heard {
            class,
            direct: self.direct || next.direct,
            reply_to_bot: self.reply_to_bot || next.reply_to_bot,
            answer: next.answer.or(self.answer),
            request: next.request.or(self.request),
            claim: next.claim.or(self.claim),
            feedback: next.feedback.or(self.feedback),
            suggested: next.suggested.or(self.suggested),
            turned_serious: self.turned_serious || next.turned_serious,
            steps: next.steps,
            msg: Msg { text: body, ..next.msg },
        }
    }
}

static LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(photo|gif|video|sticker|voice|file|about|quoting)[^\]]*\]").expect("valid pattern"));

/// What they said themselves, without the notes about files and quotes.
pub fn strip_label(s: &str) -> String {
    LABEL.replace_all(s, "").trim().to_string()
}

/// Goes inside such a note, so it cannot close it.
fn note(s: &str, max: usize) -> String {
    text::clean(&s.replace(['[', ']'], "").split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// Where he is and what time it is there. He has no other way to know.
fn place(g: &groups::Group, s: &GroupSettings, now: i64) -> String {
    let t = chrono::DateTime::from_timestamp(now, 0).unwrap_or_default().with_timezone(&s.tz()).format("%A %-d %B %Y, %H:%M");
    let here = if g.private() { "a private chat, just the two of you" } else { "a group chat" };
    let since = match (now - g.joined_at) / crate::DAY {
        0 => "since today".into(),
        1 => "since yesterday".into(),
        n => format!("for {n} days"),
    };
    format!("It is {t}. This is {here}. You have been part of it {since}.")
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub name: &'static str,
    pub ms: f32,
    pub note: String,
}

/// What can be delivered right now, given permissions, keys and the media library.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    pub stickers: bool,
    pub gifs: bool,
    pub memes: bool,
    pub reactions: bool,
    /// The owner allows and a provider is able to look at or listen to what this message contains.
    pub sees: bool,
}
impl Default for Caps {
    fn default() -> Self {
        Caps { stickers: true, gifs: false, memes: false, reactions: true, sees: false }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Opts {
    /// Skip the dice. Every other rule still applies. Used by the simulator.
    pub always_roll: bool,
    /// Use the scripted model.
    pub offline: bool,
    /// Ask exactly this provider and model.
    pub only: Option<(i64, String)>,
    /// An automation rule asked for a reply.
    pub rule: bool,
    /// Pretend every provider failed with this message. Used by the simulator.
    pub fail: Option<String>,
    pub caps: Caps,
    pub seed: Option<u64>,
}

/// Everything known before a model is involved.
#[derive(Clone, Debug)]
pub struct Plan {
    pub target: Msg,
    pub class: Class,
    pub session: Session,
    pub recent: Vec<Msg>,
    pub member: Option<Member>,
    pub settings: GroupSettings,
    pub mood: Mood,
    pub cooldowns: Cooldowns,
    pub claim: Option<Memory>,
    pub memories: Vec<(Memory, f32)>,
    pub gate: Gate,
    pub direct: bool,
    pub private: bool,
    pub place: String,
    pub now: i64,
    pub steps: Vec<Step>,
}
impl Plan {
    pub fn go(&self) -> bool {
        matches!(self.gate, Gate::Go { .. })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Used {
    pub id: i64,
    pub value: String,
    pub score: f32,
    pub consent: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub decision_id: i64,
    pub group: i64,
    pub target: i64,
    pub target_user: i64,
    pub target_name: String,
    pub trigger: Trigger,
    pub action: Action,
    pub response: String,
    pub reply_to: Option<i64>,
    pub delay: f32,
    pub sticker: Option<Sticker>,
    /// Search words when the action is a GIF or a meme.
    pub query: Option<String>,
    pub reaction: Option<String>,
    pub summary: String,
    pub confidence: f32,
    pub relevance: f32,
    pub humor: f32,
    pub risk: f32,
    pub topic: String,
    pub tone: Tone,
    pub intent: Intent,
    pub situation: Option<Situation>,
    pub emotion: String,
    pub mood: Mood,
    pub sincere: bool,
    pub memories: Vec<Used>,
    pub claim: Option<i64>,
    pub provider: String,
    pub model: String,
    pub latency_ms: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub estimated: bool,
    pub fallback: bool,
    /// Written by the built-in scripted model.
    pub offline: bool,
    /// Why no AI model answered, if one was tried.
    pub error: Option<String>,
    pub cooldowns: Cooldowns,
    pub session: Session,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Created {
    pub text: String,
    pub kind: Post,
    pub provider: String,
    pub model: String,
    pub offline: bool,
}

/// One delivered message, for the bot's own memory.
#[derive(Clone, Debug, Default)]
pub struct Sent<'a> {
    pub group: i64,
    pub tg_id: i64,
    pub at: i64,
    pub kind: &'a str,
    pub origin: &'a str,
    pub text: &'a str,
    pub content_id: Option<i64>,
    pub sticker_id: Option<i64>,
    pub target_user: Option<i64>,
    pub reply_to: Option<i64>,
    pub topic: &'a str,
    pub category: &'a str,
    pub score: f64,
    pub memory_ids: Vec<i64>,
}

pub struct Brain {
    pub db: Db,
    pub ai: Arc<Providers>,
}

static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btrustmebr(o|0)(bot)?\b|\btmb\b|^(hey|yo+|hi|ok|okay|oi|sup|so|bro|and) bot\b|^bot\b[ ,?!]|\b(ask|asking|tell) the bot\b|, ?bot\b").expect("valid pattern")
});
/// How his name comes back from a listener. Typed like this it is only a figure of speech.
static SPOKEN_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btr[ua]st[ -]?m[eiy],?[ -]?br(o|oh|u|uh)\b|تر?ا?ست م[يیى] برو").expect("valid pattern"));
static YOU: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(you|u|ur|your|youre|yours|bot|frog)\b").expect("valid pattern"));

fn ms(t: Instant) -> f32 {
    t.elapsed().as_secs_f32() * 1000.0
}

impl Brain {
    pub fn new(db: Db, ai: Arc<Providers>) -> Brain {
        Brain { db, ai }
    }

    // ------------------------------------------------------------ hearing

    /// Stores a message and updates everything that can be learned from it without a model.
    /// `None` when the message was already processed or the group is unknown.
    pub async fn hear(&self, m: Incoming) -> Result<Option<Heard>> {
        self.take_in(m, None).await
    }

    /// The words of a recording became known. `m` is the same message again with those words as its text. From here on
    /// they count exactly like typed ones: a name that was called, a wish to be left alone, a claim, a sad moment.
    pub async fn listened(&self, m: Incoming, before: &Heard) -> Result<Heard> {
        let mut h = self.take_in(m, Some(before.msg.id)).await?.ok_or_else(|| anyhow!("unknown group"))?;
        h.direct |= before.direct;
        h.reply_to_bot |= before.reply_to_bot;
        Ok(h)
    }

    async fn take_in(&self, m: Incoming, row: Option<i64>) -> Result<Option<Heard>> {
        let db = &self.db;
        let t = Instant::now();
        let Some((g, s)) = groups::load(db, m.group).await? else { return Ok(None) };
        let body = text::clean(&m.text, 1200);
        let name = Some(text::clean(&m.name, 64)).filter(|n| !n.is_empty()).unwrap_or_else(|| "someone".into());
        let media = !m.kind.is_empty() && m.kind != "text";
        let mut steps = vec![Step { name: "preprocess", ms: ms(t), note: format!("{} characters", body.chars().count()) }];

        let t = Instant::now();
        let class = classify(&body);
        steps.push(Step { name: "classification", ms: ms(t), note: format!("{:?}, {:?}", class.intent, class.tone).to_lowercase() });

        let mut recent = context::recent(db, m.group, s.personality.context_window as i64).await?;
        if let Some(row) = row {
            recent.retain(|x| x.id < row);
        }
        let by_tg = |id: i64| recent.iter().find(|x| x.tg_id == id);
        let parent = m.reply_to.and_then(by_tg);
        let quoted = if m.quote.is_empty() && parent.is_none() { &m.parent_text } else { &m.quote };
        let shown = [
            if !media {
                String::new()
            } else if m.about.is_empty() {
                format!("[{}]", m.kind)
            } else {
                format!("[{}: {}]", m.kind, note(&m.about, 900))
            },
            if quoted.is_empty() { String::new() } else { format!("[quoting: {}]", note(quoted, 200)) },
            body.clone(),
        ]
        .join(" ")
        .trim()
        .replace("]  ", "] ");
        let reply_to_bot = parent.is_some_and(|p| p.bot) || (m.to_bot && m.reply_to.is_some() && parent.is_none());
        let n = text::norm(&body);
        let named = NAMED.is_match(&n) || row.is_some() && SPOKEN_NAME.is_match(&n);
        let to_other = m.to_other && !named && !m.to_bot && !reply_to_bot;
        let last_bot = recent.iter().rev().find(|x| x.bot);
        // The bot just answered this person and they carry on without using Telegram's reply button.
        let shy = memory::member(db, m.group, m.user_id).await?.is_some_and(|m| m.contact == "none");
        let follow_up = !to_other
            && !shy
            && m.reply_to.is_none()
            && recent.last().is_some_and(|l| {
                let wait = if media { 180 } else { 60 };
                l.bot && m.at - l.at < wait && l.reply_to.and_then(by_tg).is_some_and(|q| q.user_id == m.user_id)
            })
            && (class.question || media || YOU.is_match(&n));
        let about_me = !to_other
            && !shy
            && matches!(class.situation, Some(Situation::BotDoubt | Situation::BotPraise))
            && last_bot.is_none_or(|l| m.at - l.at > 120);
        let direct = m.to_bot || reply_to_bot || named || follow_up || about_me;

        let thread = context::thread_for(&recent, m.user_id, &body, &class.topic, m.reply_to, m.at);
        memory::touch_member(db, m.group, m.user_id, &name, m.username.as_deref(), m.at).await?;
        let id = if let Some(id) = row {
            sqlx::query("UPDATE messages SET text = ?, thread = ?, topic = ? WHERE id = ?")
                .bind(&shown)
                .bind(thread)
                .bind(&class.topic)
                .bind(id)
                .execute(db)
                .await?;
            id
        } else {
            let stored = sqlx::query("INSERT OR IGNORE INTO messages(group_id, tg_id, user_id, name, text, kind, reply_to, thread, topic, at) VALUES (?,?,?,?,?,?,?,?,?,?)")
                .bind(m.group)
                .bind(m.tg_id)
                .bind(m.user_id)
                .bind(&name)
                .bind(&shown)
                .bind(if media { &m.kind } else { "text" })
                .bind(m.reply_to)
                .bind(thread)
                .bind(&class.topic)
                .bind(m.at)
                .execute(db)
                .await?;
            if stored.rows_affected() == 0 {
                return Ok(None);
            }
            stored.last_insert_rowid()
        };
        let msg = Msg {
            id,
            group_id: m.group,
            tg_id: m.tg_id,
            user_id: m.user_id,
            name,
            text: shown,
            kind: if media { m.kind.clone() } else { "text".into() },
            reply_to: m.reply_to,
            thread,
            topic: class.topic.clone(),
            at: m.at,
            bot: false,
        };
        if row.is_none() {
            sqlx::query("INSERT INTO activity VALUES (?,?,1) ON CONFLICT DO UPDATE SET n = n + 1")
                .bind(m.group)
                .bind(m.at / 3600)
                .execute(db)
                .await?;
        }
        if !class.topic.is_empty() {
            sqlx::query("INSERT INTO topics VALUES (?,?,?,1) ON CONFLICT DO UPDATE SET n = n + 1")
                .bind(m.group)
                .bind(m.at / crate::DAY)
                .bind(&class.topic)
                .execute(db)
                .await?;
        }
        // A serious moment keeps jokes away for a while, for the whole group.
        let calm = class.calm();
        sqlx::query(
            "UPDATE groups SET last_activity = max(coalesce(last_activity, 0), ?1), serious_until = max(serious_until, ?2) WHERE id = ?3",
        )
        .bind(m.at)
        .bind(if calm > 0 { m.at + calm } else { 0 })
        .bind(m.group)
        .execute(db)
        .await?;

        let member = memory::member(db, m.group, m.user_id).await?;
        // "leave me alone" shouted at a friend is not for the bot, unless the bot was just talking to them.
        let spoke_recently =
            last_bot.is_some_and(|l| m.at - l.at < 600 && l.reply_to.and_then(by_tg).is_none_or(|q| q.user_id == m.user_id));
        let request = memory::parse_request(&body, direct, to_other, s.tz(), m.at).filter(|r| {
            let vague = matches!(
                r,
                memory::Request::LeaveAlone | memory::Request::LessContact | memory::Request::Outdated | memory::Request::ForgetSaid { .. }
            );
            direct || !vague || spoke_recently
        });
        let answer = match &request {
            Some(r) => Some(memory::apply_request(db, m.group, m.user_id, r, &s, m.at).await?),
            None => None,
        };

        let (mut claim, mut suggested) = (None, None);
        if s.memory && answer.is_none() && class.seriousness < 0.5 {
            claim = memory::contradiction(db, m.group, m.user_id, &body, m.at).await?;
            let consent = member.as_ref().map_or("unknown", |m| m.consent.as_str());
            if let Some((key, value)) = memory::claim_of(&body, class.situation).filter(|_| consent != "denied") {
                // Without consent only a short-lived hint is kept.
                let (consent, keep) = if consent == "granted" {
                    ("granted", s.personality.memory_days as i64 * crate::DAY)
                } else {
                    ("temporary", s.temp_context_hours as i64 * 3600)
                };
                memory::store(
                    db,
                    memory::New {
                        group: m.group,
                        member: Some(m.user_id),
                        kind: "claim",
                        key: &key,
                        value: &value,
                        consent,
                        confidence: 0.7,
                        expires_at: Some(m.at + keep),
                    },
                    m.at,
                )
                .await?;
            }
            if !direct && !media && !g.private() {
                suggested = memory::note_phrase(db, m.group, m.user_id, &body, m.at).await?;
            }
        }

        // Replies to the bot are its feedback, because reaction updates need admin rights.
        let mut feedback = None;
        if let Some((v, label)) = humor::signal(&body).filter(|_| !to_other && answer.is_none()) {
            let on = if reply_to_bot { m.reply_to } else { recent.last().filter(|l| l.bot && m.at - l.at < 120).map(|l| l.tg_id) };
            if let Some(tg) = on {
                // Said next to the message rather than in reply to it, so count it half.
                let v = if reply_to_bot { v } else { v * 0.5 };
                if self.feedback_on(m.group, tg, v, label, m.at).await? {
                    feedback = Some(v);
                }
            }
        }
        Ok(Some(Heard {
            msg,
            class,
            direct,
            reply_to_bot,
            answer,
            request,
            claim,
            feedback,
            suggested,
            turned_serious: calm >= 3600,
            steps,
        }))
    }

    /// A member edited a message. The memory follows, no new reaction happens.
    pub async fn edited(&self, group: i64, tg_id: i64, body: &str) -> Result<()> {
        let body = text::clean(body, 1200);
        // What is known about a file stays. The words of a voice message are not the caption that was edited.
        sqlx::query("UPDATE messages SET text = CASE WHEN kind = 'text' THEN ?1 ELSE substr(text, 1, instr(text, ']')) || ' ' || ?1 END, topic = ?2 WHERE group_id = ?3 AND tg_id = ?4 AND bot = 0 AND kind <> 'voice'").bind(&body).bind(crate::classify::topic_of(&body)).bind(group).bind(tg_id).execute(&self.db).await?;
        Ok(())
    }

    /// Records feedback for the bot message `tg_id` and shifts the weights it belongs to.
    pub async fn feedback_on(&self, group: i64, tg_id: i64, value: f64, signal: &str, at: i64) -> Result<bool> {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM sent WHERE group_id = ? AND tg_id = ? ORDER BY id DESC LIMIT 1")
            .bind(group)
            .bind(tg_id)
            .fetch_optional(&self.db)
            .await?;
        match id {
            Some(id) => self.rate(id, value, signal, "member", at).await.map(|_| true),
            None => Ok(false),
        }
    }

    /// Rates something the bot sent. Owner ratings count double.
    pub async fn rate(&self, sent_id: i64, value: f64, signal: &str, source: &str, at: i64) -> Result<()> {
        let db = &self.db;
        let row: Option<(i64, String, String, String, String, Option<i64>)> =
            sqlx::query_as("SELECT group_id, kind, origin, topic, category, sticker_id FROM sent WHERE id = ?")
                .bind(sent_id)
                .fetch_optional(db)
                .await?;
        let (group, kind, origin, topic, category, sticker) = row.ok_or_else(|| anyhow!("that message is no longer in the history"))?;
        sqlx::query("INSERT INTO feedback(at, group_id, sent_id, signal, value, category, source) VALUES (?,?,?,?,?,?,?)")
            .bind(at)
            .bind(group)
            .bind(sent_id)
            .bind(signal)
            .bind(value)
            .bind(&category)
            .bind(source)
            .execute(db)
            .await?;
        sqlx::query("UPDATE sent SET score = score + ? WHERE id = ?").bind(value).bind(sent_id).execute(db).await?;
        let mut keys: Vec<(&str, String)> = vec![("behavior", kind)];
        if origin == "spontaneous" {
            keys.push(("behavior", origin));
        }
        if !topic.is_empty() {
            keys.push(("topic", topic));
        }
        if !category.is_empty() {
            keys.push(("category", category));
        }
        if let Some(s) = sticker {
            keys.push(("sticker", s.to_string()));
        }
        for (scope, key) in keys {
            for _ in 0..if source == "owner" { 2 } else { 1 } {
                humor::learn(db, group, scope, &key, value).await?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ considering

    /// The free half: context, memory and the social decision. No model is called.
    pub async fn consider(&self, h: &Heard, now: i64, o: &Opts) -> Result<Plan> {
        let db = &self.db;
        let group = h.msg.group_id;
        let (g, mut s) = groups::load(db, group).await?.ok_or_else(|| anyhow!("unknown group"))?;
        let mut steps = h.steps.clone();

        let t = Instant::now();
        let recent = context::recent(db, group, s.personality.context_window as i64).await?;
        let session = context::session(&recent, h.msg.thread, now);
        let member = memory::member(db, group, h.msg.user_id).await?;
        steps.push(Step { name: "context", ms: ms(t), note: format!("{} messages, {} conversations", recent.len(), session.threads) });

        let t = Instant::now();
        let query = format!("{} {}", strip_label(&h.msg.text), session.topic);
        let memories = if s.memory && h.class.seriousness < 0.6 {
            memory::recall(db, group, Some(h.msg.user_id), &query, None, 5, now).await?
        } else {
            vec![]
        };
        steps.push(Step { name: "memory", ms: ms(t), note: format!("{} relevant", memories.len()) });

        let t = Instant::now();
        let mut class = h.class.clone();
        if h.msg.kind != "text" && class.empty {
            // A picture without words is only worth a look when something can look at it.
            class.empty = !o.caps.sees;
            class.humor = if o.caps.sees { 0.45 } else { 0.05 };
        }
        // Shown approval or annoyance moves the odds of speaking unasked, between a quarter and double.
        let mut liking = self.liking(group, "behavior", "spontaneous").await?;
        if !class.topic.is_empty() {
            liking *= self.liking(group, "topic", &class.topic).await?.sqrt();
        }
        s.reply_chance *= liking.clamp(0.25, 2.0);
        s.roast_chance *= self.liking(group, "behavior", "playful_roast").await?.clamp(0.25, 2.0);
        s.sticker_chance *= self.liking(group, "behavior", "sticker").await?.clamp(0.25, 2.0);

        let cooldowns = gate::cooldowns(db, group, h.msg.user_id, &s, now).await?;
        let mut cd = cooldowns.clone();
        if o.rule {
            // The rule brings its own cooldown. Everything about people and mood still applies.
            (cd.spontaneous_in, cd.spontaneous_today) = (0, 0);
        }
        let global: i64 = crate::db::get(db, "paused").await?;
        let mut rng = rng(o);
        let mut gate = gate::decide(
            gate::In {
                s: &s,
                c: &class,
                session: &session,
                member: member.as_ref(),
                cd: &cd,
                direct: h.direct,
                contradiction: h.claim.is_some(),
                paused: groups::is_paused(g.paused, now) || groups::is_paused(global, now) || g.status != "active",
                observing: now < g.observe_until,
                somber: now < g.serious_until,
                always_roll: o.always_roll || o.rule,
            },
            &mut rng,
        );
        if !h.direct && crate::db::get::<bool>(db, "silent").await? {
            gate = Gate::Silent("silent mode is on".into());
        }
        if let Gate::Go { trigger, actions, .. } = &mut gate {
            if o.rule && *trigger == Trigger::Spontaneous {
                *trigger = Trigger::Rule;
            }
            let c = o.caps;
            let has_stickers = c.stickers
                && sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM stickers WHERE enabled = 1)").fetch_one(db).await?;
            actions.retain(|a| match a {
                Action::Sticker => has_stickers,
                Action::Gif => c.gifs,
                Action::Meme => c.memes,
                Action::Reaction => c.reactions,
                _ => true,
            });
            if actions.iter().all(|a| a.silent()) {
                gate = Gate::Silent("nothing it could send here".into());
            }
        }
        steps.push(Step {
            name: "social decision",
            ms: ms(t),
            note: match &gate {
                Gate::Silent(why) => why.clone(),
                Gate::Go { trigger, actions, .. } => format!("{trigger:?}, {} options", actions.len()).to_lowercase(),
            },
        });
        let mood = g.mood(&s, now);
        Ok(Plan {
            private: g.private(),
            place: place(&g, &s, now),
            target: h.msg.clone(),
            class,
            session,
            recent,
            member,
            settings: s,
            mood,
            cooldowns,
            claim: h.claim.clone(),
            memories,
            gate,
            direct: h.direct,
            now,
            steps,
        })
    }

    /// 1.0 is neutral. Grows or shrinks with feedback, and only as fast as evidence builds up.
    async fn liking(&self, group: i64, scope: &str, key: &str) -> Result<f64> {
        Ok(humor::weights(&self.db, group, scope)
            .await?
            .iter()
            .find(|w| w.key == key)
            .map_or(1.0, |w| 1.0 + (w.score() - 0.5) * 2.0 * w.confidence()))
    }

    // ------------------------------------------------------------ speaking

    pub async fn think(&self, h: &Heard, now: i64, o: &Opts) -> Result<Outcome> {
        let p = self.consider(h, now, o).await?;
        self.speak(p, o).await
    }

    /// Generates, checks and logs a decision for a plan. Never sends anything.
    pub async fn speak(&self, p: Plan, o: &Opts) -> Result<Outcome> {
        let mut out = outcome(&p);
        let (trigger, mut actions, sincere) = match &p.gate {
            Gate::Silent(why) => {
                out.summary = why.clone();
                return self.log(out, p.now).await;
            }
            Gate::Go { trigger, actions, sincere } => (*trigger, actions.clone(), *sincere),
        };
        (out.trigger, out.sincere) = (trigger, sincere);
        let mut rng = rng(o);
        let ai = self.ai.settings().await?;
        let only = o.only.as_ref().map(|(id, m)| (*id, m.as_str()));
        let call = Call { world: &self.db, at: p.now, group: Some(p.target.group_id), only };
        let online = !o.offline && (o.fail.is_some() || only.is_some() || self.ai.available(Role::Primary).await);
        let mine = self.mine(p.target.group_id, 60).await?;
        let gen_started = Instant::now();

        if online
            && trigger == Trigger::Spontaneous
            && p.claim.is_none()
            && o.fail.is_none()
            && only.is_none()
            && self.ai.has_separate_fast().await
        {
            // The small model screens first, so the good one is only used on real openings.
            if let Ok(r) = self.ai.chat(Role::Fast, &prompt::triage(&p.recent, &p.target), call).await {
                spend(&mut out, &r);
                let v = json_in(&r.text).unwrap_or_default();
                if v["worth_it"] == false || v["score"].as_f64().is_some_and(|s| s < 0.45) {
                    out.summary = format!(
                        "not worth interrupting: {}",
                        secrets::redact(&text::clean(v["reason"].as_str().unwrap_or("weak opening"), 80))
                    );
                    return self.log(out, p.now).await;
                }
            }
        }

        let mut chosen: Option<Decision> = None;
        let mut note = String::new();
        if online {
            let facts = self.facts(&p).await?;
            let why = match trigger {
                Trigger::Direct if p.claim.is_some() => "they spoke to you, and they contradict something they said earlier",
                Trigger::Direct if p.class.wants_meme && actions.contains(&Action::Meme) => {
                    "they spoke to you and seem to want a meme or picture. If they do, pick MEME, which sends one. A joke instead of it is a refusal"
                }
                Trigger::Direct => "they spoke to you",
                Trigger::Rule => "the owner set up a rule that wants you to consider this one",
                Trigger::Spontaneous if p.claim.is_some() => "they contradict something they said earlier",
                Trigger::Spontaneous => "it looked like a possible opening",
            };
            // A second try only happens when the first one was rejected, never to talk a model out of silence.
            for _ in 0..2 {
                let mut chat = prompt::decide(&prompt::Ctx {
                    place: &p.place,
                    private: p.private,
                    s: &p.settings,
                    mood: p.mood,
                    recent: &p.recent,
                    target: &p.target,
                    facts: &facts,
                    mine: &mine,
                    actions: &actions,
                    trigger: why,
                    sincere,
                    max_tokens: ai.max_tokens,
                });
                if !note.is_empty() {
                    chat.user += &format!("\n\nYour last attempt was rejected because it {note}. Write something clearly different.");
                }
                let got = match &o.fail {
                    Some(e) => Err(anyhow!("{e}")),
                    None => self.ai.chat(Role::Primary, &chat, call).await,
                };
                let r = match got {
                    Ok(r) => r,
                    Err(e) => {
                        out.error = Some(secrets::redact(&e.to_string()).into_owned());
                        break;
                    }
                };
                spend(&mut out, &r);
                let Some(d) = json_in(&r.text).as_ref().and_then(Decision::parse) else {
                    note = "was not valid JSON".into();
                    continue;
                };
                match self.polish(&p, trigger, sincere, &actions, d, &mine) {
                    Ok(d) => {
                        let facts = p.target.kind != "text" && d.action == Action::Answer;
                        if ai.quality_check && (d.action == Action::PlayfulRoast || facts || d.sensitivity_risk > 0.3 && !d.action.silent())
                        {
                            // A second opinion on anything with an edge. If it cannot be had, the local checks stand.
                            let check = prompt::check(&p.target.text, &d.response, facts);
                            if let Ok(r) = self.ai.chat(Role::Fast, &check, call).await {
                                spend(&mut out, &r);
                                let v = json_in(&r.text).unwrap_or_default();
                                if v["ok"] == false {
                                    note = format!(
                                        "did not pass review: {}",
                                        secrets::redact(&text::clean(v["reason"].as_str().unwrap_or("too harsh"), 80))
                                    );
                                    actions.retain(|a| *a != Action::PlayfulRoast);
                                    continue;
                                }
                            }
                        }
                        if d.action == Action::Sticker {
                            out.sticker = self.sticker(&p, &d.emotion, &mut rng).await?;
                            if out.sticker.is_none() {
                                note = "picked a sticker but none that fits is free right now, so use words".into();
                                actions.retain(|a| *a != Action::Sticker);
                                continue;
                            }
                        }
                        chosen = Some(d);
                        break;
                    }
                    Err(why) => note = why,
                }
            }
        }

        // The scripted model covers for a missing provider, but only when somebody is waiting for an answer.
        let waiting = trigger != Trigger::Spontaneous;
        if chosen.is_none() && (o.offline || waiting && ai.offline_fallback) {
            let ask = offline::Ask {
                text: &strip_label(&p.target.text),
                class: &p.class,
                mood: p.mood,
                actions: &actions,
                direct: waiting,
                sincere,
                claim: p.claim.as_ref(),
                now: p.now,
            };
            for d in offline::decide(&ask, &mut rng) {
                let Ok(d) = self.polish(&p, trigger, sincere, &actions, d, &mine) else { continue };
                if d.action == Action::Sticker {
                    out.sticker = self.sticker(&p, &d.emotion, &mut rng).await?;
                    if out.sticker.is_none() {
                        continue;
                    }
                }
                out.offline = true;
                chosen = Some(d);
                break;
            }
        }
        out.steps.push(Step {
            name: "generation",
            ms: ms(gen_started),
            note: if out.offline {
                "scripted model".into()
            } else if out.model.is_empty() {
                "nothing generated".into()
            } else {
                out.model.clone()
            },
        });
        out.steps.push(Step { name: "personality", ms: 0.0, note: p.mood.name() });
        out.steps.push(Step {
            name: "quality",
            ms: 0.0,
            note: if note.is_empty() { "passed".into() } else { format!("retry: it {note}") },
        });

        let Some(d) = chosen else {
            out.summary = match (&out.error, note.is_empty()) {
                (Some(_), _) => "no AI provider could answer".into(),
                (None, false) => format!("dropped its reply because it {note}"),
                _ => "nothing worth saying".into(),
            };
            out.steps.push(Step { name: "safety", ms: 0.0, note: "stayed silent".into() });
            return self.log(out, p.now).await;
        };
        out.steps.push(Step { name: "safety", ms: 0.0, note: format!("risk {:.0}%", d.sensitivity_risk * 100.0) });
        (out.confidence, out.relevance, out.humor, out.risk) = (d.confidence, d.context_relevance, d.humor_score, d.sensitivity_risk);
        (out.action, out.summary, out.emotion) = (d.action, d.summary, d.emotion.clone());
        if out.topic.is_empty() {
            out.topic = d.topic;
        }
        match d.action {
            Action::Reaction => out.reaction = Some(d.response),
            Action::Gif | Action::Meme => {
                out.query = Some([d.emotion.as_str(), &out.topic].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" "));
                out.response = d.response;
            }
            Action::Sticker => {}
            _ => out.response = d.response,
        }
        // People type longer for longer messages. The model's own suggestion only adds to that.
        let (lo, hi) = p.settings.personality.typing_range();
        let typing = 0.8 + text::words(&out.response).len() as f32 * 0.35 + rng.random_range(0.0..1.5);
        out.delay = typing.max(d.delay_seconds.min(hi)).clamp(lo, hi);
        // Reply to the exact message whenever it could be unclear who is meant.
        let aimed = d
            .reply_target
            .filter(|t| p.recent.iter().any(|m| m.tg_id == *t && !m.bot && m.thread == p.target.thread))
            .unwrap_or(p.target.tg_id);
        out.reply_to =
            (trigger == Trigger::Direct || p.session.threads > 1 || p.recent.last().is_some_and(|l| l.tg_id != aimed)).then_some(aimed);
        out.steps.push(Step {
            name: "delivery",
            ms: 0.0,
            note: if out.action.silent() { "stays silent".into() } else { format!("in {:.0}s", out.delay) },
        });
        self.log(out, p.now).await
    }

    /// Personality, quality and safety. Returns why a proposal cannot be used, worded to follow "it".
    fn polish(
        &self,
        p: &Plan,
        trigger: Trigger,
        sincere: bool,
        actions: &[Action],
        mut d: Decision,
        mine: &[String],
    ) -> Result<Decision, String> {
        let per = &p.settings.personality;
        if !actions.contains(&d.action) {
            // The model picked something it was not offered. Keep the words if someone is waiting, otherwise drop it.
            d.action = if trigger != Trigger::Spontaneous && !d.response.is_empty() && !d.action.silent() {
                Action::Reply
            } else {
                Action::RemainSilent
            };
        }
        if d.action.silent() {
            d.response.clear();
            return Ok(d);
        }
        let joke = !sincere && d.action != Action::Answer;
        // Congratulations and good nights are welcome without being funny.
        let warm = matches!(
            p.class.situation,
            Some(Situation::Achievement | Situation::Thanks | Situation::Apology | Situation::Greeting | Situation::Sleep)
        ) || p.target.kind != "text";
        if trigger == Trigger::Spontaneous
            && (d.context_relevance < 0.55 || d.confidence < 0.5 || joke && !warm && d.humor_score < 0.45 || d.sensitivity_risk > 0.35)
        {
            d.action = Action::RemainSilent;
            d.summary = "the idea was not good enough to interrupt for".into();
            d.response.clear();
            return Ok(d);
        }
        if joke && d.sensitivity_risk > 0.6 {
            return Err("was too risky".into());
        }
        if d.action == Action::Reaction {
            let e = d.response.replace('\u{FE0F}', "");
            return match REACTIONS.iter().find(|r| e.contains(**r)) {
                Some(r) => {
                    d.response = r.to_string();
                    Ok(d)
                }
                None => Err("used a reaction Telegram does not have".into()),
            };
        }
        let picture = matches!(d.action, Action::Sticker | Action::Gif | Action::Meme);
        if picture && d.response.is_empty() {
            return Ok(d);
        }
        // Somebody who asked for short replies gets short replies.
        let short = p.memories.iter().any(|(m, _)| m.key == "response_length");
        let words = match d.action {
            Action::Answer if short => 25,
            Action::Answer => per.max_answer_words(),
            _ if sincere => 40,
            _ if short => per.max_words().min(8),
            _ => per.max_words(),
        };
        let raw = persona::casual(&d.response, if sincere { 0 } else { per.max_emojis() });
        d.response = persona::fit(&raw, words).ok_or("was too long")?;
        let asked = strip_label(&p.target.text);
        quality::judge(quality::Check { reply: &d.response, asked: &asked, mine: if sincere { &[] } else { mine }, joke })?;
        safety::check(&d.response, &asked, joke)?;
        if p.class.crisis && !safety::supportive(&d.response) {
            // Too important to leave to a small model's phrasing.
            d.response = safety::CARE.into();
        }
        Ok(d)
    }

    async fn sticker(&self, p: &Plan, emotion: &str, rng: &mut StdRng) -> Result<Option<Sticker>> {
        let mut want = vec![];
        if !emotion.is_empty() {
            want.push(emotion.to_string());
        }
        if let Some(s) = p.class.situation {
            want.extend(stickers::associations(&self.db).await?.get(&s).cloned().unwrap_or_default());
        }
        stickers::choose(&self.db, p.target.group_id, &want, &p.class.topic, p.now, rng).await
    }

    /// Permitted memories, worded for the prompt. Uses embeddings when a provider offers them.
    async fn facts(&self, p: &Plan) -> Result<Vec<String>> {
        let mut found = p.memories.clone();
        if p.settings.memory && p.class.seriousness < 0.6 && self.ai.available(Role::Embed).await {
            let q = strip_label(&p.target.text);
            let call = Call { world: &self.db, at: p.now, group: Some(p.target.group_id), only: None };
            if text::keywords(&q).len() > 1
                && let Ok((v, model)) = self.ai.embed(std::slice::from_ref(&q), call).await
            {
                found = memory::recall(&self.db, p.target.group_id, Some(p.target.user_id), &q, Some((&model, &v[0])), 5, p.now).await?;
            }
        }
        let mut out: Vec<String> = vec![];
        if let Some(c) = &p.claim {
            out.push(format!("{} ago {} {}", offline::ago(p.now - c.confirmed_at), p.target.name, c.value));
        }
        for (m, _) in found.iter().filter(|(m, _)| p.claim.as_ref().is_none_or(|c| c.id != m.id)) {
            out.push(match (m.member_id, m.kind.as_str()) {
                (Some(_), "claim") => format!("{} ago {} {}", offline::ago(p.now - m.confirmed_at), p.target.name, m.value),
                (Some(_), _) if m.confidence < 0.5 => format!("{} maybe {} (not confirmed)", p.target.name, m.value),
                (Some(_), _) => format!("{} {}", p.target.name, m.value),
                (None, "joke") => format!("running joke in this group: {}", m.value),
                (None, _) => format!("about this group: {}", m.value),
            });
        }
        Ok(out)
    }

    /// The bot's own recent texts in a group, newest first.
    pub async fn mine(&self, group: i64, limit: i64) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT text FROM sent WHERE group_id = ? AND text <> '' ORDER BY id DESC LIMIT ?")
            .bind(group)
            .bind(limit)
            .fetch_all(&self.db)
            .await?)
    }

    async fn log(&self, mut o: Outcome, now: i64) -> Result<Outcome> {
        o.decision_id = sqlx::query("INSERT INTO decisions(group_id, at, trigger, action, summary, confidence, relevance, humor, risk, topic, tone, provider, model, latency_ms) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(o.group)
            .bind(now)
            .bind(serde_json::to_value(o.trigger)?.as_str().unwrap_or(""))
            .bind(o.action.name())
            .bind(&o.summary)
            .bind(o.confidence)
            .bind(o.relevance)
            .bind(o.humor)
            .bind(o.risk)
            .bind(&o.topic)
            .bind(serde_json::to_value(o.tone)?.as_str().unwrap_or(""))
            .bind(Some(&o.provider).filter(|p| !p.is_empty()))
            .bind(Some(&o.model).filter(|m| !m.is_empty()))
            .bind(Some(o.latency_ms).filter(|l| *l > 0))
            .execute(&self.db)
            .await?
            .last_insert_rowid();
        Ok(o)
    }

    /// Checked right before sending: a reply that made sense some seconds ago may not any more.
    pub async fn cancelled(&self, o: &Outcome, now: i64) -> Result<Option<&'static str>> {
        let db = &self.db;
        let Some((g, _)) = groups::load(db, o.group).await? else { return Ok(Some("no longer in this group")) };
        if g.status != "active" {
            return Ok(Some("no longer in this group"));
        }
        let global: i64 = crate::db::get(db, "paused").await?;
        if groups::is_paused(g.paused, now) || groups::is_paused(global, now) {
            return Ok(Some("paused"));
        }
        let target: Option<(i64, i64)> = sqlx::query_as("SELECT id, thread FROM messages WHERE group_id = ? AND tg_id = ?")
            .bind(o.group)
            .bind(o.target)
            .fetch_optional(db)
            .await?;
        let Some((id, thread)) = target else { return Ok(Some("the message was withdrawn")) };
        if let Some(m) = memory::member(db, o.group, o.target_user).await? {
            if m.contact == "none" && o.trigger != Trigger::Direct {
                return Ok(Some("they asked to be left alone"));
            }
            if !m.roast && o.action == Action::PlayfulRoast {
                return Ok(Some("they asked not to be roasted"));
            }
        }
        let since: Vec<Msg> =
            sqlx::query_as("SELECT * FROM messages WHERE group_id = ? AND id > ? ORDER BY id").bind(o.group).bind(id).fetch_all(db).await?;
        if !o.sincere && since.iter().any(|m| !m.bot && m.thread == thread && classify(&m.text).seriousness >= 0.6) {
            return Ok(Some("the conversation turned serious"));
        }
        if o.trigger == Trigger::Spontaneous && since.iter().filter(|m| m.thread == thread).count() > 4 {
            return Ok(Some("the conversation moved on"));
        }
        Ok(None)
    }

    /// Records a delivered outcome.
    pub async fn commit(&self, o: &Outcome, tg_id: i64, now: i64) -> Result<i64> {
        let mut ids: Vec<i64> = o.claim.into_iter().collect();
        ids.extend(o.memories.iter().map(|m| m.id).filter(|i| Some(*i) != o.claim));
        let shown = o.reaction.as_deref().unwrap_or(&o.response);
        let origin = match o.trigger {
            Trigger::Direct => "direct",
            Trigger::Spontaneous => "spontaneous",
            Trigger::Rule => "rule",
        };
        let id = self
            .record(Sent {
                group: o.group,
                tg_id,
                at: now,
                kind: &o.action.kind(),
                origin,
                text: shown,
                sticker_id: o.sticker.as_ref().map(|s| s.id),
                target_user: Some(o.target_user),
                reply_to: Some(o.reply_to.unwrap_or(o.target)),
                topic: &o.topic,
                memory_ids: ids,
                ..Default::default()
            })
            .await?;
        sqlx::query("UPDATE decisions SET delivered = 1 WHERE id = ?").bind(o.decision_id).execute(&self.db).await?;
        if let Some(c) = o.claim.filter(|_| o.action == Action::Callback) {
            // One callback per contradiction. Repeating it would stop being funny.
            sqlx::query("UPDATE memories SET key = 'used:' || key WHERE id = ? AND key NOT LIKE 'used:%'")
                .bind(c)
                .execute(&self.db)
                .await?;
        }
        Ok(id)
    }

    /// Records anything the bot sent: replies, scheduled posts, stickers, introductions.
    pub async fn record(&self, s: Sent<'_>) -> Result<i64> {
        let db = &self.db;
        let id = sqlx::query("INSERT INTO sent(group_id, tg_id, at, kind, origin, text, content_id, sticker_id, target_user, topic, category, memory_ids) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(s.group)
            .bind(s.tg_id)
            .bind(s.at)
            .bind(s.kind)
            .bind(s.origin)
            .bind(s.text)
            .bind(s.content_id)
            .bind(s.sticker_id)
            .bind(s.target_user)
            .bind(s.topic)
            .bind(s.category)
            .bind(serde_json::to_string(&s.memory_ids)?)
            .execute(db)
            .await?
            .last_insert_rowid();
        if let Some(st) = s.sticker_id {
            sqlx::query("UPDATE stickers SET uses = uses + 1, last_used = ? WHERE id = ?").bind(s.at).bind(st).execute(db).await?;
            humor::played(db, s.group, "sticker", &st.to_string()).await?;
        }
        if !s.category.is_empty() {
            humor::played(db, s.group, "category", s.category).await?;
        }
        if s.kind != "reaction" {
            let thread: i64 = match s.reply_to {
                Some(r) => sqlx::query_scalar("SELECT thread FROM messages WHERE group_id = ? AND tg_id = ?")
                    .bind(s.group)
                    .bind(r)
                    .fetch_optional(db)
                    .await?
                    .unwrap_or(0),
                None => 0,
            };
            let shown = if s.text.is_empty() { format!("[{}]", s.kind) } else { s.text.to_string() };
            sqlx::query("INSERT OR IGNORE INTO messages(group_id, tg_id, user_id, name, text, kind, reply_to, thread, topic, at, bot) VALUES (?,?,0,?,?,?,?,?,?,?,1)")
                .bind(s.group)
                .bind(s.tg_id)
                .bind(BOT_NAME)
                .bind(shown)
                .bind(s.kind)
                .bind(s.reply_to)
                .bind(thread)
                .bind(s.topic)
                .bind(s.at)
                .execute(db)
                .await?;
        }
        Ok(id)
    }

    // ------------------------------------------------------------ creating posts

    /// Writes an unprompted post: a starter or one of the rare events. `None` when nothing passed the checks.
    pub async fn create(&self, group: i64, kind: Post, now: i64, o: &Opts) -> Result<Option<Created>> {
        let db = &self.db;
        let (g, s) = groups::load(db, group).await?.ok_or_else(|| anyhow!("unknown group"))?;
        let mine = self.mine(group, 80).await?;
        let day = crate::schedule::day_start(s.tz(), crate::schedule::local(s.tz(), now).0);
        let count = |from: i64, to: i64| {
            sqlx::query_scalar::<_, i64>("SELECT coalesce(sum(n), 0) FROM activity WHERE group_id = ? AND hour >= ? AND hour < ?")
                .bind(group)
                .bind(from / 3600)
                .bind(to / 3600)
                .fetch_one(db)
        };
        let f = offline::Facts {
            topic: self.top_topics(group, now, 7, 1).await?.into_iter().next().map(|t| t.0).unwrap_or_default(),
            jokes: sqlx::query_scalar("SELECT value FROM memories WHERE group_id = ? AND member_id IS NULL AND kind = 'joke' AND consent = 'approved' AND (expires_at IS NULL OR expires_at > ?) ORDER BY random() LIMIT 4").bind(group).bind(now).fetch_all(db).await?,
            messages_today: count(day, now + 3600).await?,
            night_messages: count(day, day + 6 * 3600).await?,
        };
        if kind == Post::GroupLore && f.jokes.is_empty() {
            return Ok(None);
        }
        self.compose(&s, g.mood(&s, now), kind, &f, &mine, Some(group), now, o).await
    }

    /// The same for no group in particular, such as captions for the library. `None` when nothing passed the checks.
    #[allow(clippy::too_many_arguments)]
    pub async fn compose(
        &self,
        s: &GroupSettings,
        mood: Mood,
        kind: Post,
        f: &offline::Facts,
        mine: &[String],
        group: Option<i64>,
        now: i64,
        o: &Opts,
    ) -> Result<Option<Created>> {
        let ok = |t: &str| -> Option<String> {
            let t = persona::fit(&persona::casual(t, s.personality.max_emojis()), kind.max_words())?;
            quality::judge(quality::Check { reply: &t, asked: "", mine, joke: false }).ok()?;
            safety::check(&t, "", true).ok()?;
            Some(t)
        };
        if !o.offline && self.ai.available(Role::Primary).await {
            let mut facts: Vec<String> = f.jokes.iter().map(|j| format!("running joke: {j}")).collect();
            if !f.topic.is_empty() {
                facts.push(format!("they mostly talk about {}", f.topic));
            }
            if f.messages_today > 20 {
                facts.push(format!("{} messages today, {} of them after midnight", f.messages_today, f.night_messages));
            }
            let chat = prompt::create(s, mood, kind.task(), &facts, mine, kind.max_words(), self.ai.settings().await?.max_tokens);
            let call = Call { world: &self.db, at: now, group, only: o.only.as_ref().map(|(id, m)| (*id, m.as_str())) };
            for _ in 0..2 {
                let Ok(r) = self.ai.chat(Role::Primary, &chat, call).await else { break };
                if let Some(t) = json_in(&r.text).and_then(|v| ok(v["response"].as_str()?)) {
                    return Ok(Some(Created { text: t, kind, provider: r.provider, model: r.model, offline: false }));
                }
            }
        }
        Ok(offline::post(kind, f, &mut rng(o)).iter().find_map(|t| ok(t)).map(|text| Created {
            text,
            kind,
            provider: String::new(),
            model: String::new(),
            offline: true,
        }))
    }

    pub async fn top_topics(&self, group: i64, now: i64, days: i64, limit: i64) -> Result<Vec<(String, i64)>> {
        Ok(sqlx::query_as("SELECT topic, sum(n) FROM topics WHERE group_id = ? AND day > ? GROUP BY topic ORDER BY 2 DESC, 1 LIMIT ?")
            .bind(group)
            .bind(now / crate::DAY - days)
            .bind(limit)
            .fetch_all(&self.db)
            .await?)
    }

    /// Looks at JPEG frames and says in a few words what they show. `what` names the file, for example `video of 12 seconds`,
    /// and `question` is what they wrote with it.
    pub async fn describe(&self, group: i64, what: &str, question: &str, frames: Vec<Vec<u8>>, now: i64) -> Result<String> {
        let chat = prompt::see(what, question, frames);
        let r = self.ai.chat(Role::Vision, &chat, Call { world: &self.db, at: now, group: Some(group), only: None }).await?;
        Some(note(&r.text, 700)).filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("nothing could be made out"))
    }

    /// Writes down what a file shows, in the stored message too, so later replies know it as well.
    pub async fn note_media(&self, h: &mut Heard, seen: &str) -> Result<()> {
        let rest = h.msg.text.split_once(']').map_or("", |(_, r)| r.trim());
        let text = format!("[{}: {}] {rest}", h.msg.kind, note(seen, 900)).trim().to_string();
        self.rewrite(h, text).await
    }

    /// The same for the file of somebody else that they are replying to.
    pub async fn note_parent(&self, h: &mut Heard, kind: &str, seen: &str) -> Result<()> {
        let text = format!("[about the {kind} they reply to: {}] {}", note(seen, 900), h.msg.text);
        self.rewrite(h, text).await
    }

    async fn rewrite(&self, h: &mut Heard, text: String) -> Result<()> {
        h.msg.text = text;
        sqlx::query("UPDATE messages SET text = ? WHERE id = ?").bind(&h.msg.text).bind(h.msg.id).execute(&self.db).await?;
        Ok(())
    }

    /// What he says when he was spoken to but could not see or hear it. Never a guess, and not the same line twice in a row.
    pub async fn excuse(&self, group: i64, kind: &str, why: offline::Missed) -> Result<String> {
        let mine = self.mine(group, 8).await?;
        let mut lines = offline::missed(kind, why).to_vec();
        rand::seq::SliceRandom::shuffle(&mut lines[..], &mut rand::rng());
        let last_said = |l: &&&str| mine.iter().position(|m| m == **l).unwrap_or(usize::MAX);
        Ok(lines.iter().max_by_key(last_said).copied().unwrap_or_default().to_string())
    }

    /// Computes vectors for memories that do not have one yet. Returns how many were done.
    pub async fn embed_missing(&self, now: i64) -> Result<usize> {
        if !self.ai.available(Role::Embed).await {
            return Ok(0);
        }
        let rows: Vec<(i64, String)> =
            sqlx::query_as("SELECT id, value FROM memories WHERE embedding IS NULL AND consent <> 'pending' LIMIT 32")
                .fetch_all(&self.db)
                .await?;
        if rows.is_empty() {
            return Ok(0);
        }
        let texts: Vec<String> = rows.iter().map(|r| r.1.clone()).collect();
        let (vectors, model) = self.ai.embed(&texts, Call { world: &self.db, at: now, group: None, only: None }).await?;
        for ((id, _), e) in rows.iter().zip(&vectors) {
            sqlx::query("UPDATE memories SET embedding = ?, embed_model = ? WHERE id = ?")
                .bind(memory::pack(e))
                .bind(&model)
                .bind(id)
                .execute(&self.db)
                .await?;
        }
        Ok(rows.len())
    }
}

/// Everything the engine does must be able to run on any worker thread. Fails to compile if that breaks.
#[allow(dead_code)]
fn assert_send(b: &'static Brain, h: Heard, m: Incoming, o: &'static Opts) {
    fn is<T: Send>(_: T) {}
    is(b.hear(m));
    is(async move { b.think(&h, 0, o).await });
    is(b.create(0, Post::Starter, 0, o));
    is(b.embed_missing(0));
    is(b.describe(0, "", "", vec![], 0));
}

fn rng(o: &Opts) -> StdRng {
    o.seed.map_or_else(|| StdRng::from_rng(&mut rand::rng()), StdRng::seed_from_u64)
}

fn spend(o: &mut Outcome, r: &Reply) {
    (o.provider, o.model) = (r.provider.clone(), r.model.clone());
    o.latency_ms += r.latency_ms;
    o.tokens_in += r.tokens_in;
    o.tokens_out += r.tokens_out;
    o.estimated |= r.estimated;
    o.fallback |= r.fallback;
}

fn outcome(p: &Plan) -> Outcome {
    let c = &p.class;
    Outcome {
        decision_id: 0,
        group: p.target.group_id,
        target: p.target.tg_id,
        target_user: p.target.user_id,
        target_name: p.target.name.clone(),
        trigger: if p.direct { Trigger::Direct } else { Trigger::Spontaneous },
        action: Action::RemainSilent,
        response: String::new(),
        reply_to: None,
        delay: 0.0,
        sticker: None,
        query: None,
        reaction: None,
        summary: String::new(),
        confidence: 0.0,
        relevance: 0.0,
        humor: c.humor,
        risk: 0.0,
        topic: if c.topic.is_empty() { p.session.topic.clone() } else { c.topic.clone() },
        tone: c.tone,
        intent: c.intent,
        situation: c.situation,
        emotion: String::new(),
        mood: p.mood,
        sincere: false,
        memories: p
            .memories
            .iter()
            .map(|(m, s)| Used { id: m.id, value: m.value.clone(), score: *s, consent: m.consent.clone() })
            .collect(),
        claim: p.claim.as_ref().map(|c| c.id),
        provider: String::new(),
        model: String::new(),
        latency_ms: 0,
        tokens_in: 0,
        tokens_out: 0,
        estimated: false,
        fallback: false,
        offline: false,
        error: None,
        cooldowns: p.cooldowns.clone(),
        session: p.session.clone(),
        steps: p.steps.clone(),
    }
}
