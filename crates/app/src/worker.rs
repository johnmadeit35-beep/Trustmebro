//! One worker per group: hears every message in order, groups quick ones together, answers one thing at a time.
use crate::automation::{self, Did};
use crate::events::Level;
use crate::link::{Fail, Item as Out, Link, To};
use crate::world::World;
use crate::{library, media, now, sources, studio};
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use teloxide::types::ChatAction;
use tmb_brain::engine::{Caps, Heard, Opts, Sent};
use tmb_brain::providers::{Call, Role};
use tmb_brain::{Action, GroupSettings, Incoming, Outcome, groups, rules, stickers, text};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// A file somebody posted. Nothing is downloaded until the bot decides it matters.
#[derive(Clone, Debug)]
pub struct Media {
    pub kind: &'static str,
    pub file_id: String,
    pub size: usize,
    pub seconds: u32,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub msg: Incoming,
    pub media: Option<Media>,
    /// The picture the message replies to.
    pub parent: Option<Media>,
    pub topic: Option<i32>,
    pub fresh: bool,
}

/// Something that may get an answer once its author has stopped typing.
struct Turn {
    heard: Heard,
    media: Option<Media>,
    parent: Option<Media>,
    topic: Option<i32>,
    rule: bool,
    first: Instant,
    due: Instant,
}

pub async fn run(w: Arc<World>, group: i64, mut rx: mpsc::Receiver<Item>) {
    let mut waiting: VecDeque<Turn> = VecDeque::new();
    let mut busy: Option<JoinHandle<()>> = None;
    loop {
        let due = waiting.front().filter(|_| busy.is_none()).map(|t| t.due);
        tokio::select! {
            biased;
            _ = w.stop.cancelled() => break,
            _ = async { busy.as_mut().expect("checked").await.ok() }, if busy.is_some() => busy = None,
            item = rx.recv() => {
                let Some(item) = item else { break };
                if let Err(e) = hear(&w, item, &mut waiting, busy.is_some()).await {
                    w.log(Level::Error, "SYSTEM", Some(group), format!("A message could not be processed: {e:#}"), Value::Null).await;
                }
            }
            _ = tokio::time::sleep_until(due.unwrap_or_else(Instant::now).into()), if due.is_some() => {
                if let Some(t) = waiting.pop_front() {
                    let w = w.clone();
                    busy = Some(tokio::spawn(async move {
                        if let Err(e) = answer(&w, t).await {
                            w.log(Level::Error, "AI", Some(group), format!("A reply failed: {e:#}"), Value::Null).await;
                        }
                    }));
                }
            }
            // Quiet groups give their memory back.
            _ = tokio::time::sleep(Duration::from_secs(1800)), if busy.is_none() && waiting.is_empty() => {
                rx.close();
                while let Ok(item) = rx.try_recv() {
                    hear(&w, item, &mut waiting, false).await.ok();
                }
                for t in waiting.drain(..) {
                    answer(&w, t).await.ok();
                }
                return;
            }
        }
    }
    if let Some(b) = busy {
        b.abort();
    }
}

async fn hear(w: &Arc<World>, item: Item, waiting: &mut VecDeque<Turn>, busy: bool) -> Result<()> {
    let group = item.msg.group;
    let (text, kind) = (item.msg.text.clone(), item.msg.kind.clone());
    let Some(h) = w.brain.hear(item.msg).await? else { return Ok(()) };
    if h.suggested.is_some() {
        w.log(
            Level::Info,
            "MEMORY",
            Some(group),
            "The group keeps repeating a phrase. It waits for your approval as an inside joke",
            Value::Null,
        )
        .await;
        w.core.hub.changed("memories");
    }
    if h.turned_serious {
        w.log(Level::Info, "AI", Some(group), "The conversation turned serious. Jokes are off for a while", Value::Null).await;
        waiting.retain(|t| t.heard.direct);
    }
    if let Some(v) = h.feedback {
        w.log(Level::Debug, "AI", Some(group), if v > 0.0 { "A member liked that" } else { "A member did not like that" }, Value::Null)
            .await;
    }
    if !item.fresh {
        return Ok(());
    }
    if let Some(a) = h.answer.clone() {
        // Memory and boundary requests are handled here, without any model, even while the bot is paused.
        w.log(Level::Info, "MEMORY", Some(group), "Answered a memory or privacy request", Value::Null).await;
        w.core.hub.changed("memories");
        let to = To { chat: group, reply_to: Some(h.msg.tg_id), topic: item.topic };
        w.link.acting(to, ChatAction::Typing).await;
        w.nap(1).await;
        match w.link.send(to, Out::Text(&a)).await {
            Ok((tg, _)) => drop(
                w.brain
                    .record(Sent {
                        group,
                        tg_id: tg,
                        at: now(),
                        kind: "reply",
                        origin: "direct",
                        text: &a,
                        target_user: Some(h.msg.user_id),
                        reply_to: Some(h.msg.tg_id),
                        ..Default::default()
                    })
                    .await?,
            ),
            Err(f) => w.failed(group, "a reply", &f).await,
        }
        return Ok(());
    }
    let ev = rules::Event::Message { text, to_bot: h.direct, reply_to_bot: h.reply_to_bot, media: (kind != "text").then_some(kind) };
    let rule = match automation::on_message(w, group, ev, &h, item.topic).await? {
        Did::Silent | Did::Acted => return Ok(()),
        Did::Reply => true,
        Did::Nothing => false,
    };
    let now = Instant::now();
    let wait = Duration::from_millis(if h.direct { 1200 } else { 2500 });
    if let Some(t) = waiting.iter_mut().find(|t| t.heard.msg.user_id == h.msg.user_id && t.topic == item.topic) {
        // The same person kept typing. Join the lines, but never wait longer than six seconds in total.
        t.heard = t.heard.clone().merge(h);
        t.media = item.media.or(t.media.take());
        t.parent = item.parent.or(t.parent.take());
        t.rule |= rule;
        t.due = (now + wait).min(t.first + Duration::from_secs(6));
        return Ok(());
    }
    if !h.direct && !rule && (busy || waiting.iter().any(|t| t.heard.direct)) {
        return Ok(()); // Somebody else is being answered. Unasked remarks can wait for another day.
    }
    if waiting.len() >= 4 {
        match waiting.iter().position(|t| !t.heard.direct) {
            Some(i) => drop(waiting.remove(i)),
            None => return Ok(()),
        }
    }
    waiting.push_back(Turn { heard: h, media: item.media, parent: item.parent, topic: item.topic, rule, first: now, due: now + wait });
    Ok(())
}

/// Shows "typing…" until dropped.
struct Typing(JoinHandle<()>);
impl Typing {
    fn start(w: &Arc<World>, to: To, what: ChatAction) -> Typing {
        let w = w.clone();
        Typing(tokio::spawn(async move {
            loop {
                w.link.acting(to, what).await;
                tokio::time::sleep(Duration::from_millis(4500)).await;
            }
        }))
    }
}
impl Drop for Typing {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl World {
    /// The demo runs on the scripted model, so trying it out never spends anybody's quota.
    pub async fn offline(&self) -> Result<bool> {
        Ok(self.mode == crate::world::Mode::Demo && !tmb_brain::db::get::<bool>(&self.db, "demo_ai").await?)
    }

    /// What can be delivered in this group: owner settings, Telegram rights and what the library holds.
    pub async fn opts(&self, g: &groups::Group, s: &GroupSettings) -> Result<Opts> {
        let may = |k: &str| g.permissions[k] != false;
        let ai = self.core.ai.settings().await?;
        let stock: (bool, bool) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM content WHERE status = 'approved' AND kind IN ('meme', 'picture')),
                    EXISTS(SELECT 1 FROM content WHERE status = 'approved' AND kind = 'gif') OR EXISTS(SELECT 1 FROM sources WHERE kind = 'giphy' AND enabled = 1 AND key_enc IS NOT NULL)",
        )
        .fetch_one(&self.db)
        .await?;
        Ok(Opts {
            offline: self.offline().await?,
            caps: Caps {
                stickers: s.stickers && may("stickers"),
                gifs: s.gifs && may("gifs") && stock.1,
                memes: s.pictures && may("photos") && stock.0,
                reactions: s.reactions,
                sees: ai.see_images && self.core.ai.available(Role::Vision).await,
            },
            ..Default::default()
        })
    }
}

async fn answer(w: &Arc<World>, mut t: Turn) -> Result<()> {
    let group = t.heard.msg.group_id;
    let Some((g, s)) = groups::load(&w.db, group).await? else { return Ok(()) };
    let mut opts = w.opts(&g, &s).await?;
    opts.rule = t.rule;
    let began = Instant::now();
    let mut plan = w.brain.consider(&t.heard, now(), &opts).await?;
    if let tmb_brain::gate::Gate::Silent(why) = &plan.gate {
        w.log(Level::Debug, "SKIP", Some(group), capital(why), Value::Null).await;
        return Ok(());
    }
    let to = To { chat: group, reply_to: None, topic: t.topic };
    let _typing = plan.direct.then(|| Typing::start(w, to, ChatAction::Typing));
    // Only now, with a reason to answer, is anybody's file looked at.
    if look(w, group, &mut t).await? {
        opts.always_roll = true;
        plan = w.brain.consider(&t.heard, now(), &opts).await?;
        if !plan.go() {
            return Ok(());
        }
    }
    let direct = plan.direct;
    let out = w.brain.speak(plan, &opts).await?;
    evaluated(w, &out).await;
    if out.action.silent() {
        return Ok(());
    }
    let what = match out.action {
        Action::Gif | Action::Meme => ChatAction::UploadPhoto,
        _ => ChatAction::Typing,
    };
    let _typing2 = (!direct && out.action != Action::Reaction).then(|| Typing::start(w, to, what));
    let left = Duration::from_secs_f32(out.delay.max(0.0)).saturating_sub(began.elapsed());
    tokio::select! {
        _ = w.stop.cancelled() => return Ok(()),
        _ = tokio::time::sleep(left) => {}
    }
    if let Some(why) = w.brain.cancelled(&out, now()).await? {
        w.log(Level::Info, "SKIP", Some(group), format!("Reply cancelled: {why}"), Value::Null).await;
        return Ok(());
    }
    match deliver(w, &out, t.topic).await {
        Ok(Some(tg)) => {
            w.brain.commit(&out, tg, now()).await?;
            w.core.hub.changed("overview");
        }
        Ok(None) => w.log(Level::Info, "SKIP", Some(group), "Had an idea but nothing fitting to send", Value::Null).await,
        Err(f) => w.failed(group, &format!("a {}", out.action.kind().replace('_', " ")), &f).await,
    }
    Ok(())
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// One line per decision. The words that were said stay out of the log.
async fn evaluated(w: &World, o: &Outcome) {
    let data = json!({
        "decision": o.decision_id, "action": o.action, "trigger": o.trigger, "confidence": o.confidence, "relevance": o.relevance, "humor": o.humor,
        "risk": o.risk, "topic": o.topic, "mood": o.mood, "provider": o.provider, "model": o.model, "latency_ms": o.latency_ms,
        "tokens": o.tokens_in + o.tokens_out, "offline": o.offline, "summary": o.summary,
    });
    if o.fallback {
        w.log(Level::Warning, "PROVIDER", Some(o.group), format!("Fallback activated, {} answered", o.provider), Value::Null).await;
    }
    if let Some(e) = &o.error {
        w.log(Level::Warning, "PROVIDER", Some(o.group), format!("No provider answered: {e}"), Value::Null).await;
    }
    if o.action.silent() {
        w.log(Level::Info, "SKIP", Some(o.group), format!("Stayed silent: {}", o.summary), data).await;
    } else {
        let by = if o.offline { "the scripted model" } else { o.model.as_str() };
        w.log(
            Level::Info,
            "AI",
            Some(o.group),
            format!("{} with {:.0}% confidence, by {by}", capital(&o.action.kind().replace('_', " ")), o.confidence * 100.0),
            data,
        )
        .await;
        if let Some(s) = &o.sticker {
            w.log(Level::Info, "STICKER", Some(o.group), format!("{} sticker selected", s.collection), Value::Null).await;
        }
    }
}

/// Looks at a picture, a few frames or listens to a voice message, if the owner allows it and a provider can.
/// Returns whether the message now says more than before.
async fn look(w: &Arc<World>, group: i64, t: &mut Turn) -> Result<bool> {
    let ai = w.core.ai.settings().await?;
    // A question about somebody else's picture is about that picture.
    let Some(m) = t.media.clone().or_else(|| t.parent.clone().filter(|_| t.heard.direct)) else { return Ok(false) };
    let own = t.media.is_some();
    let allowed = match m.kind {
        "photo" => ai.see_images,
        "sticker" => ai.see_stickers,
        "gif" => ai.see_gifs,
        "video" => ai.see_videos,
        "voice" => ai.hear_voice,
        _ => false,
    };
    let role = if m.kind == "voice" { Role::Audio } else { Role::Vision };
    if !allowed || w.offline().await? || !w.core.ai.available(role).await || m.size > 15 << 20 || m.seconds > 180 {
        return Ok(false);
    }
    let seen: Result<Option<String>> = async {
        let bytes = w.link.download(&m.file_id, 15 << 20).await?;
        if m.kind == "voice" {
            let r = w.core.ai.transcribe(&bytes, Call { world: &w.db, at: now(), group: Some(group), only: None }).await?;
            return Ok(Some(text::clean(&r.text, 600)).filter(|s| !s.is_empty()));
        }
        let frames = match media::sniff(&bytes) {
            Some(k) if k.is_image() => vec![tokio::task::spawn_blocking(move || media::jpeg(&media::decode(&bytes)?, 1024, 82)).await??],
            Some(k) if k.is_clip() => {
                let f = w.core.media.temp("in");
                tokio::fs::write(&f.0, bytes).await?;
                let d = w.core.media.probe(&f.0).await?.duration;
                w.core.media.frames(&f.0, d, 4, 640).await?
            }
            _ => return Ok(None),
        };
        w.brain.describe(group, m.kind, frames, now()).await
    }
    .await;
    match seen {
        Ok(Some(s)) => {
            w.log(
                Level::Info,
                "MEDIA",
                Some(group),
                format!("Looked at a {} because it mattered for a reply", if m.kind == "photo" { "picture" } else { m.kind }),
                Value::Null,
            )
            .await;
            if m.kind == "voice" && own {
                let next = tmb_brain::classify::classify(&s);
                t.heard.class = next;
            }
            if own {
                w.brain.note_media(&mut t.heard, &s).await?;
            } else {
                t.heard.msg.text = format!("[about a {}: {}] {}", m.kind, s.replace(['[', ']'], ""), t.heard.msg.text);
            }
            Ok(true)
        }
        Ok(None) => Ok(false),
        Err(e) => {
            w.log(Level::Debug, "MEDIA", Some(group), format!("Could not look at a {}: {e:#}", m.kind), Value::Null).await;
            Ok(false)
        }
    }
}

/// Sends what the brain decided on. `None` when there was nothing suitable to send after all.
async fn deliver(w: &Arc<World>, o: &Outcome, topic: Option<i32>) -> Result<Option<i64>, Fail> {
    let to = To { chat: o.group, reply_to: o.reply_to, topic };
    match o.action {
        Action::Reaction => {
            let Some(e) = &o.reaction else { return Ok(None) };
            w.link.react(o.group, o.target, e).await?;
            Ok(Some(o.target))
        }
        Action::Sticker => match &o.sticker {
            Some(s) => studio::deliver(w, to, s).await.map(Some),
            None => Ok(None),
        },
        Action::Gif | Action::Meme => {
            if let Some(tg) = picture(w, o, to).await? {
                return Ok(Some(tg));
            }
            say(w, to, &o.response).await
        }
        _ => say(w, to, &o.response).await,
    }
}

async fn say(w: &World, to: To, words: &str) -> Result<Option<i64>, Fail> {
    if words.is_empty() {
        return Ok(None);
    }
    tokio::select! {
        _ = w.stop.cancelled() => Ok(None),
        r = w.link.send(to, Out::Text(words)) => r.map(|x| Some(x.0)),
    }
}

async fn picture(w: &Arc<World>, o: &Outcome, to: To) -> Result<Option<i64>, Fail> {
    let q = o.query.clone().unwrap_or_default();
    let other = |e: anyhow::Error| Fail::Other(format!("{e:#}"));
    if o.action == Action::Gif && matches!(w.link, Link::Telegram(_)) {
        match sources::live_gif(w, &q).await {
            Ok(Some(f)) => {
                let caption =
                    if o.response.is_empty() { "powered by giphy".to_string() } else { format!("{}\n\npowered by giphy", o.response) };
                let item = Out::Gif { file: crate::link::File { id: None, path: &f.0 }, caption: &caption, size: (0, 0), seconds: 0.0 };
                return w.link.send(to, item).await.map(|x| Some(x.0));
            }
            Ok(None) => {}
            Err(e) => w.log(Level::Warning, "SOURCE", Some(o.group), format!("GIPHY did not answer: {e:#}"), Value::Null).await,
        }
    }
    let Some((_, s)) = groups::load(&w.db, o.group).await.map_err(other)? else { return Ok(None) };
    let kinds = library::kinds_for(if o.action == Action::Gif { "gif" } else { "picture" });
    // A meme about the topic if there is one, otherwise whatever this group likes.
    let topical = library::pick(w, o.group, &s, kinds, Some(&o.topic)).await.map_err(other)?;
    let got = match topical {
        Some(x) => Some(x),
        None => library::pick(w, o.group, &s, kinds, None).await.map_err(other)?,
    };
    let Some((mut c, _)) = got else { return Ok(None) };
    if c.body.is_empty() {
        c.body = o.response.clone();
    }
    let file = c.file.as_deref().map(|f| library::path(w, f)).unwrap_or_default();
    let words = library::wording(&c);
    let f = crate::link::File { id: c.tg_file_id.as_deref(), path: &file };
    let item = if c.kind == "gif" {
        Out::Gif { file: f, caption: &words, size: (c.width.unwrap_or(0), c.height.unwrap_or(0)), seconds: c.duration.unwrap_or(0.0) }
    } else {
        Out::Photo { file: f, caption: &words }
    };
    let (tg, id) = w.link.send(to, item).await?;
    sqlx::query("UPDATE content SET sends = sends + 1, last_sent = ?, tg_file_id = coalesce(?, tg_file_id) WHERE id = ?")
        .bind(now())
        .bind(id)
        .bind(c.id)
        .execute(&w.db)
        .await
        .ok();
    // `commit` records the words. This row keeps the same picture from coming back.
    sqlx::query("INSERT INTO sent(group_id, tg_id, at, kind, origin, content_id, category) VALUES (?,?,?,'attachment','direct',?,?)")
        .bind(o.group)
        .bind(tg)
        .bind(now())
        .bind(c.id)
        .bind(&c.category)
        .execute(&w.db)
        .await
        .ok();
    Ok(Some(tg))
}

/// A sticker for a situation, or `None` when nothing enabled fits.
pub async fn sticker_for(w: &World, group: i64, emotion: &str) -> Result<Option<stickers::Sticker>> {
    let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::from_os_rng();
    stickers::choose(&w.db, group, &[emotion.to_string()], "", now(), &mut rng).await
}
