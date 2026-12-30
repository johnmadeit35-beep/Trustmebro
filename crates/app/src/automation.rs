//! Carries out what the owner's rules decided. The rules themselves are evaluated in the brain crate.
use crate::events::Level;
use crate::link::{Item, To};
use crate::world::World;
use crate::{entertain, library, now, studio, worker};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;
use tmb_brain::Mood;
use tmb_brain::engine::{Heard, Sent};
use tmb_brain::offline::Post;
use tmb_brain::rules::{self, Act, Event, Facts, Trace};
use tmb_brain::{groups, schedule};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Nothing,
    /// A rule sends something itself, so the brain should not answer the same message too.
    Acted,
    /// A rule wants the brain to consider this message.
    Reply,
    Silent,
}

/// The state rules are checked against.
pub async fn facts(w: &World, group: i64, topic: &str, prev: i64) -> Result<Option<Facts>> {
    let Some((g, s)) = groups::load(&w.db, group).await? else { return Ok(None) };
    let at = now();
    let day = schedule::day_start(s.tz(), schedule::local(s.tz(), at).0);
    let recent: i64 = sqlx::query_scalar("SELECT count(*) FROM messages WHERE group_id = ? AND at > ? AND bot = 0")
        .bind(group)
        .bind(at - 300)
        .fetch_one(&w.db)
        .await?;
    let topic = if topic.is_empty() {
        w.brain.top_topics(group, at, 1, 1).await?.into_iter().next().map(|t| t.0).unwrap_or_default()
    } else {
        topic.into()
    };
    Ok(Some(Facts {
        group,
        now: at,
        prev,
        tz: s.tz(),
        mood: g.mood(&s, at),
        topic,
        serious: at < g.serious_until,
        per_minute: recent as f32 / 5.0,
        posts_today: posts_today(w, group, day).await?,
        last_activity: g.last_activity,
    }))
}

pub async fn posts_today(w: &World, group: i64, since: i64) -> Result<i64> {
    Ok(sqlx::query_scalar("SELECT count(*) FROM sent WHERE group_id = ? AND at >= ? AND origin IN ('schedule', 'rule', 'manual', 'event') AND kind NOT IN ('reaction', 'attachment')")
        .bind(group)
        .bind(since)
        .fetch_one(&w.db)
        .await?)
}

fn evaluate(w: &Arc<World>, ev: Event, f: Facts, depth: u8) -> impl Future<Output = Result<Vec<Trace>>> + Send + use<> {
    let db = w.db.clone();
    async move {
        let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::from_os_rng();
        rules::fire(&db, &ev, &f, depth, &mut rng).await
    }
}

pub async fn on_message(w: &Arc<World>, group: i64, ev: Event, h: &Heard, topic: Option<i32>) -> Result<Did> {
    let Some(f) = facts(w, group, &h.class.topic, 0).await? else { return Ok(Did::Nothing) };
    let traces = evaluate(w, ev, f, 0).await?;
    if traces.is_empty() {
        return Ok(Did::Nothing);
    }
    note(w, group, &traces).await;
    let acts: Vec<Act> = traces.into_iter().flat_map(|t| t.actions).collect();
    let did = if acts.contains(&Act::Silent) {
        Did::Silent
    } else if acts.contains(&Act::Reply) {
        Did::Reply
    } else if acts.iter().any(Act::sends) {
        Did::Acted
    } else {
        Did::Nothing
    };
    // Jokes and stickers have no place next to somebody's bad news, whatever a rule says.
    let calm = h.class.seriousness < 0.5;
    run(w, To { chat: group, reply_to: Some(h.msg.tg_id), topic }, acts, 0, calm);
    Ok(did)
}

pub async fn on_event(w: &Arc<World>, group: i64, ev: Event, prev: i64, depth: u8) -> Result<()> {
    let Some(f) = facts(w, group, "", prev).await? else { return Ok(()) };
    let traces = evaluate(w, ev, f, depth).await?;
    if !traces.is_empty() {
        note(w, group, &traces).await;
        run(w, To::chat(group), traces.into_iter().flat_map(|t| t.actions).collect(), depth, true);
    }
    Ok(())
}

pub async fn on_mood(w: &Arc<World>, group: i64, mood: Mood, depth: u8) -> Result<()> {
    Box::pin(on_event(w, group, Event::MoodChange { mood }, 0, depth)).await
}
pub async fn on_reaction(w: &Arc<World>, group: i64, emoji: &str) -> Result<()> {
    on_event(w, group, Event::Reaction { emoji: emoji.into() }, 0, 0).await
}

async fn note(w: &World, group: i64, traces: &[Trace]) {
    for t in traces {
        w.log(
            Level::Info,
            "RULE",
            Some(group),
            format!("Rule \"{}\" ran", t.name),
            json!({"rule": t.rule, "branch": t.branch, "actions": t.actions}),
        )
        .await;
    }
}

/// Works through a rule's actions in the background, because a delay may be among them.
fn run(w: &Arc<World>, to: To, acts: Vec<Act>, depth: u8, calm: bool) {
    let w = w.clone();
    w.tasks.clone().spawn(async move {
        for a in acts {
            if w.stop.is_cancelled() {
                return;
            }
            if let Act::Delay { seconds } = a {
                w.nap(seconds as u64).await;
                continue;
            }
            if let Err(e) = act(&w, to, &a, depth, calm).await {
                w.log(Level::Warning, "RULE", Some(to.chat), format!("A rule action failed: {e:#}"), Value::Null).await;
            }
        }
    });
}

async fn act(w: &Arc<World>, to: To, a: &Act, depth: u8, calm: bool) -> Result<()> {
    let group = to.chat;
    let Some((g, s)) = groups::load(&w.db, group).await? else { return Ok(()) };
    if a.sends() {
        let ok = if calm { w.may_post(&g, now()).await? } else { Err("the message is serious") };
        if let Err(why) = ok {
            w.log(Level::Info, "SKIP", Some(group), format!("A rule stayed quiet: {why}"), Value::Null).await;
            return Ok(());
        }
    }
    let to_chat = To { reply_to: None, ..to };
    let sent = match a {
        Act::Sticker { emotion } if s.stickers => match worker::sticker_for(w, group, emotion).await? {
            Some(st) => studio::send(w, to, &st, "rule").await.map(drop),
            None => return skip(w, group, &format!("no free {emotion} sticker")).await,
        },
        Act::Meme { category } if s.pictures => {
            let c = category.as_deref().filter(|c| !c.is_empty());
            match library::pick(w, group, &s, library::kinds_for("meme"), c).await? {
                Some((c, _)) => library::send(w, to_chat, &c, "rule").await.map(drop),
                None => return skip(w, group, "no unseen meme left").await,
            }
        }
        Act::Joke if s.jokes => return entertain::joke(w, to_chat, &s, "rule").await.map(drop),
        // A message trigger hands replies to the worker. Here nobody said anything, so the bot starts.
        Act::Reply if to.reply_to.is_none() => return entertain::write(w, group, Post::Starter, "rule").await.map(drop),
        Act::Mood { mood, hours } => {
            let until = (*hours > 0).then(|| now() + *hours as i64 * 3600);
            return w.set_mood(group, Some(*mood), until, depth + 1).await;
        }
        Act::SkipPost { kind } => {
            let id: Option<i64> = sqlx::query_scalar(
                "SELECT id FROM schedule WHERE group_id = ?1 AND status = 'pending' AND (?2 IS NULL OR kind = ?2) ORDER BY due_at LIMIT 1",
            )
            .bind(group)
            .bind(kind.as_deref())
            .fetch_optional(&w.db)
            .await?;
            if let Some(id) = id {
                entertain::skip(w, id, "skipped by a rule").await?;
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    if let Err(f) = sent {
        w.failed(group, "what a rule asked for", &f).await;
    }
    Ok(())
}

async fn skip(w: &World, group: i64, why: &str) -> Result<()> {
    w.log(Level::Info, "SKIP", Some(group), format!("A rule had nothing to send: {why}"), Value::Null).await;
    Ok(())
}

/// Sends a plain text and records it.
pub async fn text(w: &World, to: To, words: &str, kind: &str, origin: &str) -> Result<i64, crate::link::Fail> {
    let (tg, _) = tokio::select! {
        _ = w.stop.cancelled() => return Err(crate::link::Fail::Other("the bot was stopped".into())),
        r = w.link.send(to, Item::Text(words)) => r?,
    };
    let sent = Sent { group: to.chat, tg_id: tg, at: now(), kind, origin, text: words, reply_to: to.reply_to, ..Default::default() };
    Ok(w.brain.record(sent).await.unwrap_or(0))
}
