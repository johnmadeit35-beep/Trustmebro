//! Listening to Telegram: long polling, turning updates into plain messages, joining and leaving groups.
use crate::events::Level;
use crate::link::{Fail, Item, Link, To};
use crate::senses::Media;
use crate::worker::Item as Heard;
use crate::world::{TelegramCfg, World};
use crate::{automation, library, now, studio};
use anyhow::{Context, Result};
use rand::Rng;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use teloxide::RequestError;
use teloxide::prelude::*;
use teloxide::types::{
    AllowedUpdate, Chat, ChatMember, ChatMemberKind, ChatMemberUpdated, MaybeAnonymousUser, Me, Message, MessageEntityKind,
    MessageReactionUpdated, ReactionType, UpdateKind,
};
use teloxide::{ApiError, types::PhotoSize};
use tmb_brain::engine::Sent;
use tmb_brain::{Incoming, db, groups};

const UPDATES: [AllowedUpdate; 4] =
    [AllowedUpdate::Message, AllowedUpdate::EditedMessage, AllowedUpdate::MyChatMember, AllowedUpdate::MessageReaction];

/// The first message in a new group, as designed. It is also the notice that an AI reads, listens and looks along.
pub const INTRO: &str = "yo who added me 💀\n\nim trustmebro\n\ni drop memes videos and occasionally roast people\n\ni can read group messages hear voice messages and see pictures gifs and videos\n\ni use external ai for that and to reply\n\ntell me to leave you alone whenever you want\n\nno commands needed just let me cook\n\nsource? trust me bro";
const AGAIN: [&str; 8] = [
    "unemployment didnt last long",
    "my lawyer advised me against returning",
    "missed me already",
    "back by questionable demand",
    "i was gone for legal reasons",
    "you people have terrible judgement\nthank you",
    "the witness protection program let me go",
    "round two nobody learned anything",
];
const DISCLOSURE: &str = "same deal as before\ni can read group messages hear voice messages and see pictures gifs and videos\ni use external ai for that and to reply\ntell me to leave you alone whenever you want";

/// For groups that met him before he could see and hear.
pub const SENSES: &str = "heads up i got eyes and ears\n\ni can hear voice messages and see pictures gifs and videos in here now\n\ni use external ai for that same as for my replies\n\ntell me to leave you alone whenever you want";

/// The same notice for somebody who writes to him alone.
const JUST_US: &str = "yo its just us in here\n\nim trustmebro\n\nsend me text voice messages pictures gifs or videos\ni can see and hear\n\ni use external ai for that and to reply\n\nnothing from this chat goes to your groups\n\nsay forget everything about me whenever you want";

pub fn intro(joins: i64) -> String {
    if joins <= 1 { INTRO.into() } else { format!("{}\n\n{DISCLOSURE}", AGAIN[(joins - 2) as usize % AGAIN.len()]) }
}

pub async fn listen(w: Arc<World>) -> Result<()> {
    let Link::Telegram(tg) = &w.link else { return Ok(()) };
    let mut wait = 2;
    let me = loop {
        match tg.hello().await {
            Ok(me) => break me,
            Err(e) => {
                let first = std::mem::replace(&mut *w.problem.lock().expect("lock"), e.to_string()).is_empty();
                if first || e == Fail::Token {
                    w.log(Level::Error, "ONLINE", None, format!("Cannot connect: {e}"), Value::Null).await;
                }
                w.announce().await;
                if e == Fail::Token {
                    // Waiting will not fix a wrong token. Saving a new one restarts everything.
                    w.stop.cancelled().await;
                }
            }
        }
        w.nap(wait).await;
        wait = (wait * 2).min(60);
        if w.stop.is_cancelled() {
            return Ok(());
        }
    };
    online(&w, true, &format!("Telegram connected as @{}", me.username())).await;
    if !me.can_read_all_group_messages {
        w.log(Level::Warning, "ONLINE", None, "Privacy mode is on, so the bot only sees messages that mention it. Turn it off in BotFather with /setprivacy, then remove and re-add the bot", Value::Null).await;
    }
    for (g, _) in groups::active(&w.db).await? {
        refresh_group(&w, g.id).await;
    }
    let key = format!("tg_offset:{}", me.user.id.0);
    let mut offset: i32 = db::get(&w.db, &key).await?;
    let (mut wait, mut down) = (2, false);
    loop {
        let ask = tg.poll().get_updates().offset(offset).timeout(25).allowed_updates(UPDATES);
        let got = tokio::select! {
            _ = w.stop.cancelled() => return Ok(()),
            r = ask => r,
        };
        match got {
            Ok(updates) => {
                if std::mem::take(&mut down) {
                    online(&w, true, "Telegram connected again").await;
                }
                wait = 2;
                for u in updates {
                    offset = u.id.as_offset();
                    if let Err(e) = handle(&w, &me, u.kind).await {
                        w.log(Level::Error, "SYSTEM", None, format!("A message could not be processed: {e:#}"), Value::Null).await;
                    }
                }
                db::put(&w.db, &key, &offset).await?;
            }
            // An empty long poll that ran into the time limit is normal.
            Err(RequestError::Network(e)) if e.is_timeout() && !down => {}
            Err(e) => {
                let why = match &e {
                    RequestError::Api(ApiError::TerminatedByOtherGetUpdates) => "another program is using the same bot token".to_string(),
                    RequestError::Api(ApiError::CantGetUpdates) => {
                        "this bot has a webhook set by another service. Remove it there first".to_string()
                    }
                    _ => Fail::from(e).to_string(),
                };
                if !std::mem::replace(&mut down, true) {
                    online(&w, false, &format!("Telegram connection lost: {why}")).await;
                }
                *w.problem.lock().expect("lock") = why;
                w.nap(wait).await;
                wait = (wait * 2).min(60);
            }
        }
    }
}

async fn online(w: &World, yes: bool, text: &str) {
    w.online.store(yes, Ordering::Relaxed);
    if yes {
        w.problem.lock().expect("lock").clear();
    }
    w.log(if yes { Level::Success } else { Level::Warning }, "ONLINE", None, text, Value::Null).await;
    w.announce().await;
}

async fn handle(w: &Arc<World>, me: &Me, u: UpdateKind) -> Result<()> {
    match u {
        UpdateKind::Message(m) => message(w, me, m).await,
        UpdateKind::EditedMessage(m) => {
            let text = m.text().or(m.caption()).unwrap_or("");
            w.brain.edited(m.chat.id.0, m.id.0 as i64, text).await
        }
        UpdateKind::MyChatMember(c) => membership(w, c).await,
        UpdateKind::MessageReaction(r) => reaction(w, r).await,
        _ => Ok(()),
    }
}

async fn message(w: &Arc<World>, me: &Me, m: Message) -> Result<()> {
    let id = m.chat.id.0;
    if m.chat.is_private() {
        return private(w, me, &m).await;
    }
    if !m.chat.is_group() && !m.chat.is_supergroup() {
        return Ok(());
    }
    if let Some(to) = m.migrate_to_chat_id() {
        moved(w, id, to.0).await;
        return Ok(());
    }
    if let Some(from) = m.migrate_from_chat_id() {
        moved(w, from.0, id).await;
        return Ok(());
    }
    if let Some(t) = m.new_chat_title() {
        sqlx::query("UPDATE groups SET title = ? WHERE id = ?").bind(t).bind(id).execute(&w.db).await?;
        w.core.hub.changed("groups");
        return Ok(());
    }
    if m.new_chat_photo().is_some() {
        refresh_group(w, id).await;
        return Ok(());
    }
    let Some(item) = convert(me, &m, now()) else { return Ok(()) };
    let known: Option<String> = sqlx::query_scalar("SELECT status FROM groups WHERE id = ?").bind(id).fetch_optional(&w.db).await?;
    if known.as_deref() != Some("active") {
        // Added while this program or its database was not around.
        joined(w, &m.chat).await?;
    }
    w.dispatch(item);
    Ok(())
}

/// Reduces a Telegram message to what the brain needs. `None` for other bots, commands for other bots and service messages.
pub fn convert(me: &Me, m: &Message, at: i64) -> Option<Heard> {
    let from = m.from.as_ref()?;
    // Admins who post as the group itself arrive as a bot account with the group as the sender.
    let anonymous = m.sender_chat.as_ref().filter(|c| c.id == m.chat.id);
    if from.is_bot && anonymous.is_none() || m.is_automatic_forward() {
        return None;
    }
    let (user_id, name, username) = match anonymous {
        Some(c) => (c.id.0, "an admin".to_string(), None),
        None => (from.id.0 as i64, from.full_name(), from.username.clone()),
    };
    let media = media_of(m);
    let private = m.chat.is_private();
    let mut text = m.text().or(m.caption()).map(str::to_string).unwrap_or_default();
    let kind = media.as_ref().map_or("text", Media::stored);
    if let Some(s) = m.sticker() {
        text = s.emoji.clone().unwrap_or_default();
    }
    if text.trim().is_empty() && kind == "text" {
        return None;
    }
    let mine = me.username();
    let (mut to_bot, mut to_other) = (private, false);
    let ents = m.parse_entities().or_else(|| m.parse_caption_entities()).unwrap_or_default();
    for e in &ents {
        match e.kind() {
            MessageEntityKind::Mention if e.text().trim_start_matches('@').eq_ignore_ascii_case(mine) => to_bot = true,
            MessageEntityKind::Mention => to_other = true,
            MessageEntityKind::TextMention { user } if user.id == me.user.id => to_bot = true,
            MessageEntityKind::TextMention { .. } => to_other = true,
            _ => {}
        }
    }
    if text.starts_with('/') {
        // Commands are not needed, but someone who types /start@me still wants an answer.
        let (cmd, rest) = text.split_once(char::is_whitespace).unwrap_or((&text, ""));
        let mine = cmd.split_once('@').map_or(private, |(_, n)| n.eq_ignore_ascii_case(mine));
        if !mine {
            return None;
        }
        (to_bot, text) = (true, if rest.trim().is_empty() { "hey".into() } else { rest.to_string() });
    }
    // In forums every message hangs below the one that opened the topic. That is not a reply.
    let parent = m.reply_to_message().filter(|r| r.forum_topic_created().is_none());
    if let Some(p) = parent {
        match &p.from {
            Some(u) if u.id == me.user.id => to_bot = true,
            Some(_) => to_other = true,
            None => {}
        }
    }
    let sent = m.date.timestamp();
    Some(Heard {
        msg: Incoming {
            group: m.chat.id.0,
            tg_id: m.id.0 as i64,
            user_id,
            name,
            username,
            text,
            kind: kind.into(),
            about: media.as_ref().map(|x| x.name.clone()).unwrap_or_default(),
            quote: m.quote().filter(|q| q.is_manual).map(|q| q.text.clone()).unwrap_or_default(),
            parent_text: parent.and_then(|p| p.text().or(p.caption())).unwrap_or_default().to_string(),
            reply_to: parent.map(|p| p.id.0 as i64),
            at: sent.min(at),
            to_bot,
            to_other: to_other && !to_bot,
        },
        media,
        parent: parent.and_then(media_of),
        topic: m.thread_id.filter(|_| m.is_topic_message).map(|t| t.0.0),
        // Anything older was sent while the bot was away. It is context, not something to answer.
        fresh: at - sent <= 120,
    })
}

fn media_of(m: &Message) -> Option<Media> {
    let make = |kind, f: &teloxide::types::FileMeta, seconds: u32| {
        Some(Media { kind, file_id: f.id.0.clone(), unique: f.unique_id.0.clone(), size: f.size as usize, seconds, name: String::new() })
    };
    if let Some(p) = m.photo() {
        let best = p.iter().filter(|x| x.width.max(x.height) <= 1280).max_by_key(|x| x.width * x.height).or(p.first())?;
        return make("photo", &best.file, 0);
    }
    if let Some(s) = m.sticker() {
        // Animated stickers are drawings in a format of their own. Telegram's small preview shows what they are about.
        let preview = s.thumbnail.as_ref().filter(|_| s.is_animated()).map_or(&s.file, |t: &PhotoSize| &t.file);
        return make("sticker", preview, 0);
    }
    if let Some(a) = m.animation() {
        return make("gif", &a.file, a.duration.seconds());
    }
    if let Some(v) = m.video() {
        return make("video", &v.file, v.duration.seconds());
    }
    if let Some(v) = m.video_note() {
        return make("round", &v.file, v.duration.seconds());
    }
    if let Some(v) = m.voice() {
        return make("voice", &v.file, v.duration.seconds());
    }
    let named = |name: String| move |f: Media| Media { name: name.chars().take(80).collect(), ..f };
    if let Some(a) = m.audio() {
        let title = [&a.performer, &a.title].into_iter().flatten().cloned().collect::<Vec<_>>().join(" - ");
        let name = if title.is_empty() { a.file_name.clone().unwrap_or_default() } else { title };
        return make("audio", &a.file, a.duration.seconds()).map(named(name));
    }
    let d = m.document()?;
    let mime = d.mime_type.as_ref().map(|m| m.to_string()).unwrap_or_default();
    let kind = match mime.split('/').next().unwrap_or("") {
        _ if mime == "image/gif" => "gif",
        // Drawings like SVG are text files and cannot be looked at.
        "image" if !mime.contains("svg") => "photo",
        "video" => "video",
        "audio" => "audio",
        _ => "file",
    };
    make(kind, &d.file, 0).map(named(d.file_name.clone().unwrap_or_default()))
}

/// Somebody writes to him alone. The owner and people he knows from his groups get a real conversation that stays
/// separate from every group. Strangers get one hint a day, so nobody else uses up the owner's free limits.
async fn private(w: &Arc<World>, me: &Me, m: &Message) -> Result<()> {
    static TOLD: LazyLock<Mutex<HashMap<i64, i64>>> = LazyLock::new(Mutex::default);
    let Some(u) = m.from.as_ref().filter(|u| !u.is_bot) else { return Ok(()) };
    let (id, chat, at) = (u.id.0 as i64, m.chat.id.0, now());
    let owner = TelegramCfg::load(&w.core).await?.owner_id == id;
    let say = async |text: &str| drop(w.link.send(To::chat(chat), Item::Text(text)).await);
    if owner && matches!(m.text().map(|t| t.trim().to_lowercase()).as_deref(), Some("status" | "/status")) {
        let s = w.status().await?;
        let (n, state) = (groups::active(&w.db).await?.len(), s["state"].as_str().unwrap_or("unknown").replace('_', " "));
        say(&format!("hey boss\nstatus {state}\ngroups {n}\neverything else lives in the dashboard")).await;
        return Ok(());
    }
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM members m JOIN groups g ON g.id = m.group_id WHERE m.user_id = ? AND g.kind <> 'private' AND g.status = 'active')",
    )
    .bind(id)
    .fetch_one(&w.db)
    .await?;
    if !owner && !known {
        let first = {
            let mut told = TOLD.lock().expect("lock");
            told.retain(|_, t| at - *t < tmb_brain::DAY);
            told.insert(id, at).is_none()
        };
        if first {
            say("i only talk to people from my groups\nadd me to one and let me cook").await;
        }
        return Ok(());
    }
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM groups WHERE id = ?").bind(chat).fetch_optional(&w.db).await?;
    if status.as_deref() != Some("active") {
        let joins = groups::join(&w.db, chat, &u.full_name(), u.username.as_deref(), "private", at, 0).await?;
        // A real conversation needs more answers in ten minutes than somebody in a busy group.
        sqlx::query("UPDATE groups SET settings = '{\"direct_limit\":60}' WHERE id = ? AND settings = '{}'")
            .bind(chat)
            .execute(&w.db)
            .await?;
        if joins == 1 && !db::get::<bool>(&w.db, "stopped").await? {
            say(JUST_US).await;
        }
        if m.text().is_some_and(|t| t.starts_with("/start")) {
            return Ok(());
        }
    }
    if let Some(item) = convert(me, m, at) {
        w.dispatch(item);
    }
    Ok(())
}

async fn membership(w: &Arc<World>, c: ChatMemberUpdated) -> Result<()> {
    let (was, is) = (c.old_chat_member.is_present(), c.new_chat_member.is_present());
    let id = c.chat.id.0;
    if c.chat.is_private() && !is {
        // Blocked. Whatever is remembered expires like in a group he was removed from.
        sqlx::query("UPDATE groups SET status = 'left' WHERE id = ?").bind(id).execute(&w.db).await?;
    }
    if !c.chat.is_group() && !c.chat.is_supergroup() {
        return Ok(());
    }
    match (was, is) {
        (false, true) => {
            let cfg = TelegramCfg::load(&w.core).await?;
            if cfg.owner_adds_only && cfg.owner_id != 0 && c.from.id.0 as i64 != cfg.owner_id {
                w.log(
                    Level::Warning,
                    "SECURITY",
                    None,
                    format!("Left {} because someone other than you added the bot", c.chat.title().unwrap_or("a group")),
                    Value::Null,
                )
                .await;
                if let Some(t) = w.link.tg() {
                    t.poll().leave_chat(c.chat.id).await.ok();
                }
                return Ok(());
            }
            joined(w, &c.chat).await
        }
        (true, false) => {
            sqlx::query("UPDATE groups SET status = 'left' WHERE id = ?").bind(id).execute(&w.db).await?;
            w.log(Level::Warning, "GROUP", Some(id), format!("Removed from {}", c.chat.title().unwrap_or("a group")), Value::Null).await;
            w.core.hub.changed("groups");
            Ok(())
        }
        (true, true) => permissions(w, id).await.map(drop),
        _ => Ok(()),
    }
}

/// Registers the group and introduces the bot. Safe to call twice, only the first call finds the group inactive.
async fn joined(w: &Arc<World>, chat: &Chat) -> Result<()> {
    let id = chat.id.0;
    let active: Option<bool> =
        sqlx::query_scalar("SELECT status = 'active' FROM groups WHERE id = ?").bind(id).fetch_optional(&w.db).await?;
    if active == Some(true) {
        return Ok(());
    }
    let title = chat.title().unwrap_or("a group");
    let observe = rand::rng().random_range(10..=15);
    let kind = if chat.is_supergroup() { "supergroup" } else { "group" };
    let joins = groups::join(&w.db, id, title, chat.username(), kind, now(), observe).await?;
    w.log(Level::Success, "GROUP", Some(id), format!("Joined {title}. Watching quietly for {observe} minutes first"), Value::Null).await;
    refresh_group(w, id).await;
    let w2 = w.clone();
    w.tasks.spawn(async move {
        if let Err(e) = introduce(&w2, id, joins).await {
            w2.failed(id, "the introduction", &e).await;
        }
        w2.kick.notify_one();
        w2.core.hub.changed("groups");
    });
    Ok(())
}

pub async fn introduce(w: &Arc<World>, id: i64, joins: i64) -> Result<(), Fail> {
    if db::get::<bool>(&w.db, "stopped").await.unwrap_or(false) {
        return Ok(());
    }
    let text = intro(joins);
    w.link.acting(To::chat(id), teloxide::types::ChatAction::Typing).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let (tg, _) = w.link.send(To::chat(id), Item::Text(&text)).await?;
    w.brain.record(Sent { group: id, tg_id: tg, at: now(), kind: "intro", origin: "intro", text: &text, ..Default::default() }).await.ok();
    let stickers = matches!(groups::load(&w.db, id).await, Ok(Some((_, s))) if s.stickers);
    if stickers {
        let want: Vec<String> = ["Laughing", "Suspicious", "NPC"].iter().map(|s| s.to_string()).collect();
        let pick = {
            let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::from_os_rng();
            tmb_brain::stickers::choose(&w.db, id, &want, "", now(), &mut rng).await
        };
        if let Ok(Some(s)) = pick {
            tokio::time::sleep(Duration::from_secs(2)).await;
            studio::send(w, To::chat(id), &s, "intro").await.ok();
        }
    }
    Ok(())
}

async fn reaction(w: &Arc<World>, r: MessageReactionUpdated) -> Result<()> {
    if matches!(&r.actor, MaybeAnonymousUser::User(u) if u.is_bot) {
        return Ok(());
    }
    let id = r.chat.id.0;
    let fresh: Vec<&String> = r
        .new_reaction
        .iter()
        .filter(|x| !r.old_reaction.contains(x))
        .filter_map(|x| if let ReactionType::Emoji { emoji } = x { Some(emoji) } else { None })
        .collect();
    for e in fresh {
        let v = if "👍❤🔥🎉🤩😁🤣👏💯🏆😍🥰⚡".contains(e.trim_end_matches('\u{FE0F}')) {
            1.0
        } else if "👎💩🤮🥱🖕😡".contains(e.as_str()) {
            -1.0
        } else {
            0.0
        };
        if v != 0.0 {
            w.brain.feedback_on(id, r.message_id.0 as i64, v, "reaction", now()).await?;
        }
        automation::on_reaction(w, id, e).await?;
    }
    Ok(())
}

/// Reads what the bot may do in a group and stores it for the dashboard and the decision engine.
pub async fn permissions(w: &World, id: i64) -> Result<Value> {
    let Some(tg) = w.link.tg() else { return Ok(Value::Null) };
    let me = tg.me.get().context("not connected yet")?;
    let chat = tg.poll().get_chat(ChatId(id)).await.map_err(Fail::from)?;
    let member: ChatMember = tg.poll().get_chat_member(ChatId(id), me.user.id).await.map_err(Fail::from)?;
    let base = chat.permissions();
    let has = |p: teloxide::types::ChatPermissions| base.as_ref().is_none_or(|b| b.contains(p));
    use teloxide::types::ChatPermissions as P;
    let admin = member.is_privileged();
    let (text, photos, videos, stickers) = match &member.kind {
        ChatMemberKind::Restricted(r) => (r.can_send_messages, r.can_send_photos, r.can_send_videos, r.can_send_other_messages),
        _ if admin => (true, true, true, true),
        _ => (has(P::SEND_MESSAGES), has(P::SEND_PHOTOS), has(P::SEND_VIDEOS), has(P::SEND_OTHER_MESSAGES)),
    };
    let p = json!({
        "text": text, "photos": photos, "videos": videos, "stickers": stickers, "gifs": stickers, "admin": admin,
        "reads_all": me.can_read_all_group_messages || admin, "sees_reactions": admin, "checked": now(),
    });
    sqlx::query("UPDATE groups SET permissions = ?, title = coalesce(?, title), username = ? WHERE id = ?")
        .bind(p.to_string())
        .bind(chat.title())
        .bind(chat.username())
        .bind(id)
        .execute(&w.db)
        .await?;
    if let Some(photo) = &chat.photo {
        let name = format!("group{id}.jpg");
        let b = tg.fetch(&photo.big_file_id.0, 2 << 20).await?;
        let small = crate::media::jpeg(&crate::media::decode(&b)?, 256, 85)?;
        tokio::fs::write(library::path(w, &name), small).await?;
        sqlx::query("UPDATE groups SET photo = ? WHERE id = ?").bind(name).bind(id).execute(&w.db).await?;
    }
    if !text {
        w.log(Level::Warning, "GROUP", Some(id), "The bot may not write in this group", Value::Null).await;
    }
    Ok(p)
}

/// Updates name, picture and permissions. Never fatal.
pub async fn refresh_group(w: &Arc<World>, id: i64) {
    if let Err(e) = permissions(w, id).await {
        match e.downcast_ref::<Fail>() {
            Some(f @ (Fail::Gone(_) | Fail::Moved(_))) => Box::pin(w.failed(id, "anything", f)).await,
            _ => tracing::debug!("group {id} not refreshed: {e:#}"),
        }
    }
    w.core.hub.changed("groups");
}

/// A group that became a supergroup gets a new id. Everything known about it moves along.
pub async fn moved(w: &World, old: i64, new: i64) {
    let r: Result<()> = async {
        let mut tx = w.db.begin().await?;
        let have: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM groups WHERE id = ?)").bind(old).fetch_one(&mut *tx).await?;
        if !have {
            return Ok(());
        }
        // A message from the new id may have been faster and created an empty twin.
        sqlx::query("DELETE FROM groups WHERE id = ?").bind(new).execute(&mut *tx).await?;
        sqlx::query("UPDATE groups SET id = ?, kind = 'supergroup' WHERE id = ?").bind(new).bind(old).execute(&mut *tx).await?;
        for t in ["decisions", "usage", "events", "feedback", "rule_fires"] {
            sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {t} SET group_id = ? WHERE group_id = ?")))
                .bind(new)
                .bind(old)
                .execute(&mut *tx)
                .await?;
        }
        for t in ["activity", "topics", "weights"] {
            sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE OR REPLACE {t} SET group_id = ? WHERE group_id = ?")))
                .bind(new)
                .bind(old)
                .execute(&mut *tx)
                .await?;
        }
        // Ids inside sticker and rule settings.
        sqlx::query("UPDATE stickers SET groups = replace(groups, ?1, ?2) WHERE instr(groups, ?1)")
            .bind(old.to_string())
            .bind(new.to_string())
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE rules SET spec = replace(spec, ?1, ?2) WHERE instr(spec, ?1)")
            .bind(old.to_string())
            .bind(new.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    match r {
        Ok(()) => {
            w.log(Level::Info, "GROUP", Some(new), "This group became a supergroup. Settings and memories moved along", Value::Null).await
        }
        Err(e) => w.log(Level::Error, "GROUP", Some(old), format!("Could not move the group to its new id: {e:#}"), Value::Null).await,
    }
    w.core.hub.changed("groups");
}
