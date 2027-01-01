//! Overview, controls, the event log, groups, members, memories and personality presets.
use super::*;
use crate::events::KINDS;
use crate::link::To;
use crate::world::World;
use crate::{demo, entertain, library, now, studio, telegram};
use anyhow::{Context, Result, bail};
use axum::extract::{Path, Query};
use axum::routing::{delete, patch, put};
use serde::Serialize;
use tmb_brain::db;
use tmb_brain::engine::Opts;
use tmb_brain::memory::{self, Memory};
use tmb_brain::settings::{PRESETS, deep_merge};
use tmb_brain::{Brain, DAY, GroupSettings, Incoming, Mood, Personality, groups, humor, schedule, text};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/overview", get(overview))
        .route("/api/control", post(control))
        .route("/api/events", get(events))
        .route("/api/events/export", get(export))
        .route("/api/groups", get(list))
        .route("/api/groups/{id}", patch(change).delete(forget_group))
        .route("/api/groups/{id}/reset", post(reset))
        .route("/api/groups/{id}/mood", post(mood))
        .route("/api/groups/{id}/pause", post(pause))
        .route("/api/groups/{id}/copy", post(copy))
        .route("/api/groups/{id}/refresh", post(refresh))
        .route("/api/groups/{id}/leave", post(leave))
        .route("/api/groups/{id}/photo", get(photo))
        .route("/api/groups/{id}/intelligence", get(intelligence))
        .route("/api/groups/{id}/weights", delete(unlearn))
        .route("/api/defaults", get(defaults).patch(set_defaults))
        .route("/api/presets", get(presets).post(save_preset))
        .route("/api/presets/{id}", delete(drop_preset))
        .route("/api/preview", post(preview))
        .route("/api/memories", get(memories).post(add_memory))
        .route("/api/memories/clear", post(clear))
        .route("/api/memories/{id}", patch(edit_memory).delete(drop_memory))
        .route("/api/members", get(members))
        .route("/api/members/{group}/{user}", patch(edit_member).delete(forget_member))
        .route("/api/send", put(quick_send))
}

// ------------------------------------------------------------ overview

pub async fn slots(w: &World, from: i64, to: i64, group: Option<i64>, limit: i64, only_pending: bool) -> Result<Vec<Value>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        s: entertain::Slot,
        group_title: String,
        c_title: Option<String>,
        c_body: Option<String>,
        c_kind: Option<String>,
        c_category: Option<String>,
        c_thumb: Option<bool>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT s.*, g.title AS group_title, c.title AS c_title, c.body AS c_body, c.kind AS c_kind, c.category AS c_category, (c.thumb IS NOT NULL OR c.mime LIKE 'image/%') AS c_thumb
         FROM schedule s JOIN groups g ON g.id = s.group_id LEFT JOIN content c ON c.id = s.content_id
         WHERE s.due_at >= ?1 AND s.due_at < ?2 AND (?3 IS NULL OR s.group_id = ?3) AND (?4 = 0 OR s.status = 'pending' AND g.status = 'active') ORDER BY s.due_at LIMIT ?5",
    )
    .bind(from)
    .bind(to)
    .bind(group)
    .bind(only_pending)
    .bind(limit)
    .fetch_all(&w.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let mut v = json!(r.s);
            v["group"] = json!(r.group_title);
            v["content"] = r.c_kind.map_or(Value::Null, |k| json!({"id": r.s.content_id, "kind": k, "title": r.c_title, "body": r.c_body, "category": r.c_category, "file": r.c_thumb}));
            v
        })
        .collect())
}

async fn overview(State(app): S) -> R {
    let w = app.world();
    let (db, at) = (&w.db, now());
    let s = groups::defaults(db).await?;
    let day = schedule::day_start(s.tz(), schedule::local(s.tz(), at).0);
    let sent: Vec<(String, i64)> = sqlx::query_as("SELECT kind, count(*) FROM sent WHERE at >= ? AND kind <> 'attachment' GROUP BY kind")
        .bind(day)
        .fetch_all(db)
        .await?;
    let n = |ks: &[&str]| sent.iter().filter(|x| ks.contains(&x.0.as_str())).map(|x| x.1).sum::<i64>();
    let (replies, silent): (i64, i64) =
        sqlx::query_as("SELECT coalesce(sum(delivered), 0), coalesce(sum(1 - delivered), 0) FROM decisions WHERE at >= ?")
            .bind(day)
            .fetch_one(db)
            .await?;
    let (calls, tokens, latency, estimated): (i64, i64, Option<f64>, bool) =
        sqlx::query_as("SELECT count(*), coalesce(sum(tokens_in + tokens_out), 0), avg(CASE WHEN ok THEN latency_ms END), coalesce(max(estimated), 0) FROM usage WHERE at >= ?").bind(day).fetch_one(db).await?;
    let hours: Vec<(i64, i64)> = sqlx::query_as("SELECT hour, sum(n) FROM activity WHERE hour > ? GROUP BY hour ORDER BY hour")
        .bind(at / 3600 - 24)
        .fetch_all(db)
        .await?;
    let mine: Vec<(i64, i64)> =
        sqlx::query_as("SELECT at / 3600 AS h, count(*) FROM sent WHERE at > ? AND kind <> 'attachment' GROUP BY h")
            .bind(at - DAY)
            .fetch_all(db)
            .await?;
    let activity: Vec<Value> = (at / 3600 - 23..=at / 3600)
        .map(|h| {
            let of = |v: &[(i64, i64)]| v.iter().find(|x| x.0 == h).map_or(0, |x| x.1);
            json!({"at": h * 3600, "group": of(&hours), "bot": of(&mine)})
        })
        .collect();
    let health = app.core.ai.health().await?;
    let list = app.core.ai.list().await?;
    let ai = app.core.ai.settings().await?;
    let quota: Vec<Value> = list
        .iter()
        .zip(&health)
        .filter(|(p, _)| p.enabled)
        .map(|(p, h)| json!({"label": p.label, "status": h.status, "requests": h.requests_today, "max_requests": p.rpd, "tokens": h.tokens_today, "max_tokens": p.daily_tokens}))
        .collect();
    let first = list.iter().find(|p| p.enabled);
    let model = ai
        .roles
        .get(&tmb_brain::providers::Role::Primary)
        .filter(|r| !r.model.is_empty())
        .map(|r| r.model.clone())
        .or(first.and_then(|p| p.default_model(tmb_brain::providers::Role::Primary)));
    Ok(Json(json!({
        "status": w.status().await?, "usage": app.core.meter.last(), "uptime": at - app.core.started,
        "groups": sqlx::query_scalar::<_, i64>("SELECT count(*) FROM groups WHERE status = 'active' AND kind <> 'private'").fetch_one(db).await?,
        "today": {
            "sent": sent.iter().map(|x| x.1).sum::<i64>(), "replies": replies, "silent": silent, "memes": n(&["meme", "picture", "gif"]), "videos": n(&["video"]), "stickers": n(&["sticker"]),
            "ai_requests": calls, "tokens": tokens, "estimated": estimated, "latency_ms": latency.map(|l| l as i64),
        },
        "quota": quota, "model": if w.offline().await? { Some("scripted model".to_string()) } else { model }, "activity": activity,
        "next": slots(&w, at - 1800, at + 60 * DAY, None, 6, true).await?,
        "profile": db::get::<Value>(&app.core.db, "profile").await?,
    })))
}

#[derive(Deserialize)]
struct Do {
    action: String,
    value: Option<i64>,
}
async fn control(State(app): S, h: HeaderMap, Json(d): Json<Do>) -> R {
    if d.action == "emergency_stop" && h.get("x-confirm").is_none_or(|v| v != "yes") {
        return Err(Oops(StatusCode::PRECONDITION_REQUIRED, "This needs your confirmation".into()));
    }
    app.control(&d.action, d.value).await?;
    Ok(Json(app.world().status().await?))
}

#[derive(Deserialize)]
struct Quick {
    group: i64,
    sticker: Option<i64>,
    content: Option<i64>,
}
/// Sends a chosen sticker or library item right now. The dialog names the group before this is called.
async fn quick_send(State(app): S, _: Sure, Json(q): Json<Quick>) -> R {
    let w = app.world();
    ready(&w, q.group).await?;
    let to = To::chat(q.group);
    let done = match (q.sticker, q.content) {
        (Some(s), _) => studio::send(&w, to, &studio::get(&w, s).await?, "manual").await,
        (_, Some(c)) => {
            let c = library::get(&w.db, c).await?;
            if c.status != "approved" {
                return Err(anyhow!("approve this item before sending it").into());
            }
            library::send(&w, to, &c, "manual").await
        }
        _ => return Err(anyhow!("choose something to send").into()),
    };
    if let Err(f) = done {
        w.failed(q.group, "this", &f).await;
        return Err(anyhow!("{f}").into());
    }
    w.log(Level::Success, "MEDIA", Some(q.group), "Sent something you picked by hand", Value::Null).await;
    w.core.hub.changed("overview");
    ok()
}

/// Whether the owner can send something by hand right now.
pub async fn ready(w: &World, group: i64) -> Result<()> {
    let (g, _) = groups::load(&w.db, group).await?.ok_or_else(|| anyhow!("that group does not exist"))?;
    if g.status != "active" {
        bail!("the bot is not in this group any more");
    }
    if db::get::<bool>(&w.db, "stopped").await? {
        bail!("the bot is stopped. Press start first");
    }
    if !w.online.load(std::sync::atomic::Ordering::Relaxed) {
        bail!("the bot is not connected to Telegram");
    }
    Ok(())
}

// ------------------------------------------------------------ events

#[derive(Deserialize, Clone)]
struct Filter {
    limit: Option<i64>,
    before: Option<i64>,
    kind: Option<String>,
    level: Option<String>,
    group: Option<i64>,
    q: Option<String>,
    format: Option<String>,
}

async fn find_events(app: &App, f: &Filter, limit: i64) -> Result<Vec<Value>> {
    let w = app.world();
    let mut out = vec![];
    for (scope, db) in [(w.mode.name(), &w.db), ("app", &app.core.db)] {
        let rows: Vec<(i64, i64, String, String, Option<i64>, String, String)> = sqlx::query_as(
            "SELECT id, at, level, kind, group_id, message, data FROM events WHERE at <= ?1 AND (?2 IS NULL OR kind = ?2) AND (?3 IS NULL OR instr(?3, level)) AND (?4 IS NULL OR group_id = ?4)
             AND (?5 IS NULL OR instr(lower(message), lower(?5))) ORDER BY at DESC, id DESC LIMIT ?6",
        )
        .bind(f.before.unwrap_or(i64::MAX))
        .bind(f.kind.as_deref().filter(|k| KINDS.contains(k)))
        .bind(f.level.as_deref().filter(|l| !l.is_empty()))
        .bind(group_or_all(f.group))
        .bind(f.q.as_deref().filter(|q| !q.is_empty()))
        .bind(limit)
        .fetch_all(db)
        .await?;
        out.extend(rows.into_iter().map(|r| json!({"key": format!("{scope}-{}", r.0), "at": r.1, "level": r.2, "kind": r.3, "group": r.4, "message": r.5, "data": serde_json::from_str::<Value>(&r.6).unwrap_or_default()})));
    }
    out.sort_by_key(|e| std::cmp::Reverse(e["at"].as_i64()));
    out.truncate(limit as usize);
    Ok(out)
}
async fn events(State(app): S, Query(f): Query<Filter>) -> R {
    Ok(Json(json!({"events": find_events(&app, &f, f.limit.unwrap_or(200).clamp(1, 1000)).await?, "kinds": KINDS})))
}
async fn export(State(app): S, Query(f): Query<Filter>) -> R<Response> {
    let all = find_events(&app, &f, 20_000).await?;
    let time = |e: &Value| {
        chrono::DateTime::from_timestamp(e["at"].as_i64().unwrap_or(0), 0)
            .map(|t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string())
            .unwrap_or_default()
    };
    let t = |e: &Value, k: &str| {
        e[k].as_str().map(String::from).unwrap_or_else(|| if e[k].is_null() { String::new() } else { e[k].to_string() })
    };
    Ok(match f.format.as_deref() {
        Some("csv") => {
            let mut s = String::from("time,level,kind,group,message\r\n");
            for e in &all {
                s += &format!(
                    "{},{},{},{},{}\r\n",
                    cell(&time(e)),
                    cell(&t(e, "level")),
                    cell(&t(e, "kind")),
                    cell(&t(e, "group")),
                    cell(&t(e, "message"))
                );
            }
            download("trustmebro-log.csv", "text/csv; charset=utf-8", s)
        }
        Some("txt") => download(
            "trustmebro-log.txt",
            "text/plain; charset=utf-8",
            all.iter().map(|e| format!("{} {:7} {:8} {}\n", time(e), t(e, "level"), t(e, "kind"), t(e, "message"))).collect(),
        ),
        _ => download("trustmebro-log.json", "application/json", serde_json::to_string_pretty(&all)?),
    })
}

// ------------------------------------------------------------ groups

async fn describe(w: &World, g: &groups::Group, s: &GroupSettings, at: i64) -> Result<Value> {
    let day = schedule::day_start(s.tz(), schedule::local(s.tz(), at).0);
    let (sent, asked): (i64, i64) = sqlx::query_as(
        "SELECT count(*), coalesce(sum(origin = 'spontaneous'), 0) FROM sent WHERE group_id = ? AND at >= ? AND kind <> 'attachment'",
    )
    .bind(g.id)
    .bind(day)
    .fetch_one(&w.db)
    .await?;
    let paused = groups::is_paused(g.paused, at);
    let blocked = w.may_post(g, at).await?.err();
    Ok(json!({
        "id": g.id, "title": g.title, "username": g.username, "kind": g.kind, "status": g.status, "permissions": g.permissions, "photo": g.photo.is_some(),
        "mood": g.mood(s, at), "mood_fixed": g.mood.as_deref().filter(|_| g.mood_until.is_none_or(|t| t > at)), "mood_until": g.mood_until.filter(|t| *t > at),
        "paused": paused, "paused_until": (paused && g.paused > 1).then_some(g.paused), "joined_at": g.joined_at, "last_activity": g.last_activity,
        "serious_until": (g.serious_until > at).then_some(g.serious_until), "observe_until": (g.observe_until > at).then_some(g.observe_until), "blocked": blocked,
        "settings": s, "own": g.settings, "open": schedule::open(s, at), "next": slots(w, at - 1800, at + 60 * DAY, Some(g.id), 1, true).await?.pop(),
        "today": {"sent": sent, "spontaneous": asked},
        "members": sqlx::query_scalar::<_, i64>("SELECT count(*) FROM members WHERE group_id = ?").bind(g.id).fetch_one(&w.db).await?,
    }))
}

async fn list(State(app): S) -> R {
    let w = app.world();
    let d = groups::defaults(&w.db).await?;
    let all: Vec<groups::Group> =
        sqlx::query_as("SELECT * FROM groups WHERE kind <> 'private' ORDER BY status, last_activity DESC").fetch_all(&w.db).await?;
    let mut out = vec![];
    for g in &all {
        out.push(describe(&w, g, &GroupSettings::merged(&d, &g.settings), now()).await?);
    }
    Ok(Json(json!(out)))
}

/// Takes values out of a patch that say the same as nothing, so the group follows the defaults again.
fn prune(v: &mut Value) {
    if let Value::Object(o) = v {
        o.retain(|_, x| {
            prune(x);
            !x.is_null() && !x.as_object().is_some_and(|o| o.is_empty())
        });
    }
}

/// Merges a change into what is stored, refusing unknown fields and wrong types with a readable message.
pub fn merge(old: &Value, change: &Value) -> Result<Value> {
    let known = serde_json::to_value(GroupSettings::default())?;
    fn check(known: &Value, v: &Value, at: &str) -> Result<()> {
        let Value::Object(o) = v else { return Ok(()) };
        let Value::Object(k) = known else { return Ok(()) };
        for (name, x) in o {
            let path = if at.is_empty() { name.clone() } else { format!("{at}.{name}") };
            match k.get(name) {
                Some(d) => check(d, x, &path)?,
                None => bail!("unknown setting {path}"),
            }
        }
        Ok(())
    }
    if !change.is_object() {
        bail!("nothing to change");
    }
    check(&known, change, "")?;
    let mut v = if old.is_object() { old.clone() } else { json!({}) };
    deep_merge(&mut v, change);
    prune(&mut v);
    let mut full = known;
    deep_merge(&mut full, &v);
    let s: GroupSettings = serde_json::from_value(full).context("one of the values does not fit")?;
    // Store clamped numbers, so the page shows what the engine really uses.
    let safe = serde_json::to_value(s.clamped())?;
    fn follow(v: &mut Value, safe: &Value) {
        match v {
            Value::Object(o) => o.iter_mut().for_each(|(k, x)| follow(x, &safe[k])),
            x => *x = safe.clone(),
        }
    }
    follow(&mut v, &safe);
    Ok(v)
}

pub async fn save_settings(w: &World, id: i64, change: &Value) -> Result<()> {
    let (g, _) = groups::load(&w.db, id).await?.ok_or_else(|| anyhow!("that group does not exist"))?;
    let v = merge(&g.settings, change)?;
    sqlx::query("UPDATE groups SET settings = ? WHERE id = ?").bind(v.to_string()).bind(id).execute(&w.db).await?;
    w.kick.notify_one();
    w.core.hub.changed("groups");
    Ok(())
}

async fn one(w: &World, id: i64) -> R {
    let (g, s) = groups::load(&w.db, id).await?.ok_or_else(|| missing("This group"))?;
    Ok(Json(describe(w, &g, &s, now()).await?))
}
async fn change(State(app): S, Path(id): Path<i64>, Json(v): Json<Value>) -> R {
    let w = app.world();
    save_settings(&w, id, &v).await?;
    one(&w, id).await
}
async fn reset(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    sqlx::query("UPDATE groups SET settings = '{}' WHERE id = ?").bind(id).execute(&w.db).await?;
    w.core.hub.changed("groups");
    one(&w, id).await
}

#[derive(Deserialize)]
struct MoodReq {
    mood: Option<Mood>,
    hours: Option<f64>,
}
async fn mood(State(app): S, Path(id): Path<i64>, Json(m): Json<MoodReq>) -> R {
    let w = app.world();
    let until = m.hours.filter(|h| *h > 0.0).map(|h| now() + (h.min(24.0 * 30.0) * 3600.0) as i64);
    // 0 means every group.
    if id == 0 {
        for (g, _) in groups::active(&w.db).await? {
            w.set_mood(g.id, m.mood, until, 0).await?;
        }
        w.announce().await;
        return ok();
    }
    w.set_mood(id, m.mood, until, 0).await?;
    one(&w, id).await
}

#[derive(Deserialize)]
struct PauseReq {
    /// Minutes, 0 until resumed, or nothing to resume.
    minutes: Option<i64>,
}
async fn pause(State(app): S, Path(id): Path<i64>, Json(p): Json<PauseReq>) -> R {
    let w = app.world();
    let v = match p.minutes {
        None => 0,
        Some(0) => 1,
        Some(m) => now() + m.clamp(1, 60 * 24 * 90) * 60,
    };
    sqlx::query("UPDATE groups SET paused = ? WHERE id = ?").bind(v).bind(id).execute(&w.db).await?;
    w.log(Level::Info, "GROUP", Some(id), if v == 0 { "This group is active again" } else { "This group is paused" }, Value::Null).await;
    w.kick.notify_one();
    w.core.hub.changed("groups");
    one(&w, id).await
}

#[derive(Deserialize)]
struct CopyReq {
    from: i64,
    to: Vec<i64>,
}
/// Settings only. Memories, members and history belong to the group they came from.
async fn copy(State(app): S, _: Sure, Path(_): Path<i64>, Json(c): Json<CopyReq>) -> R {
    let w = app.world();
    let (g, _) = groups::load(&w.db, c.from).await?.ok_or_else(|| missing("This group"))?;
    for id in c.to.iter().filter(|i| **i != c.from) {
        sqlx::query("UPDATE groups SET settings = ? WHERE id = ?").bind(g.settings.to_string()).bind(id).execute(&w.db).await?;
    }
    w.kick.notify_one();
    w.core.hub.changed("groups");
    ok()
}
async fn refresh(State(app): S, Path(id): Path<i64>) -> R {
    let w = app.world();
    telegram::refresh_group(&w, id).await;
    one(&w, id).await
}
async fn leave(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    use teloxide::prelude::Requester;
    let w = app.world();
    if let Some(t) = w.link.tg() {
        t.poll().leave_chat(teloxide::types::ChatId(id)).await.map_err(|e| anyhow!("{}", crate::link::Fail::from(e)))?;
    }
    sqlx::query("UPDATE groups SET status = 'left' WHERE id = ?").bind(id).execute(&w.db).await?;
    w.log(Level::Warning, "GROUP", Some(id), "The bot left this group because you asked for it", Value::Null).await;
    w.core.hub.changed("groups");
    ok()
}
/// Forgets a group the bot is no longer in, with everything it learned there.
async fn forget_group(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    let (g, _) = groups::load(&w.db, id).await?.ok_or_else(|| missing("This group"))?;
    if g.status == "active" {
        return Err(anyhow!("leave the group first").into());
    }
    sqlx::query("DELETE FROM groups WHERE id = ?").bind(id).execute(&w.db).await?;
    for q in [
        "DELETE FROM decisions WHERE group_id = ?",
        "DELETE FROM weights WHERE group_id = ?",
        "DELETE FROM activity WHERE group_id = ?",
        "DELETE FROM topics WHERE group_id = ?",
        "DELETE FROM feedback WHERE group_id = ?",
        "DELETE FROM events WHERE group_id = ?",
    ] {
        sqlx::query(q).bind(id).execute(&w.db).await?;
    }
    if let Some(p) = g.photo {
        std::fs::remove_file(library::path(&w, &p)).ok();
    }
    w.core.hub.changed("groups");
    ok()
}
async fn photo(State(app): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    let w = app.world();
    let p: Option<Option<String>> = sqlx::query_scalar("SELECT photo FROM groups WHERE id = ?").bind(id).fetch_optional(&w.db).await?;
    file(library::path(&w, &p.flatten().ok_or_else(|| missing("This picture"))?), req).await
}

/// What the bot learned about a group as a whole. Nothing here describes a single person.
async fn intelligence(State(app): S, Path(id): Path<i64>) -> R {
    let w = app.world();
    let (g, s) = groups::load(&w.db, id).await?.ok_or_else(|| missing("This group"))?;
    let (db, at) = (&w.db, now());
    let row = |x: &humor::Weight| json!({"key": x.key, "score": x.score(), "confidence": x.confidence(), "plays": x.plays, "up": x.up, "down": x.down});
    let scope = async |k: &str| -> Result<Vec<Value>> {
        let mut v = humor::weights(db, id, k).await?;
        v.sort_by(|a, b| b.score().total_cmp(&a.score()));
        Ok(v.iter().map(row).collect())
    };
    let stickers: Vec<(i64, String, i64, String, String)> = sqlx::query_as("SELECT s.id, s.name, count(*) AS n, s.format, s.emoji FROM sent x JOIN stickers s ON s.id = x.sticker_id WHERE x.group_id = ? GROUP BY s.id ORDER BY n DESC LIMIT 12").bind(id).fetch_all(db).await?;
    let trend: Vec<(i64, i64)> =
        sqlx::query_as("SELECT hour / 24 AS d, sum(n) FROM activity WHERE group_id = ? AND hour > ? GROUP BY d ORDER BY d")
            .bind(id)
            .bind(at / 3600 - 24 * 30)
            .fetch_all(db)
            .await?;
    let votes: Vec<(i64, f64, f64)> = sqlx::query_as(
        "SELECT at / 86400 AS d, total(max(value, 0)), total(max(-value, 0)) FROM feedback WHERE group_id = ? AND at > ? GROUP BY d ORDER BY d",
    )
    .bind(id)
    .bind(at - 30 * DAY)
    .fetch_all(db)
    .await?;
    let hours: Vec<(i64, i64)> = sqlx::query_as("SELECT hour, n FROM activity WHERE group_id = ? AND hour > ?")
        .bind(id)
        .bind(at / 3600 - 24 * 14)
        .fetch_all(db)
        .await?;
    let mut by_hour = [0i64; 24];
    for (h, n) in hours {
        by_hour[(schedule::local(s.tz(), h * 3600).1 / 60) as usize] += n;
    }
    let history: Vec<(i64, String, f64, String, String)> =
        sqlx::query_as("SELECT at, signal, value, category, source FROM feedback WHERE group_id = ? ORDER BY at DESC, id DESC LIMIT 40")
            .bind(id)
            .fetch_all(db)
            .await?;
    let mems: Vec<Memory> =
        sqlx::query_as("SELECT * FROM memories WHERE group_id = ? ORDER BY confirmed_at DESC LIMIT 200").bind(id).fetch_all(db).await?;
    let people = crate::api::bot::people(&w, Some(id)).await?;
    Ok(Json(json!({
        "group": {"id": g.id, "title": g.title}, "categories": scope("category").await?, "behaviors": scope("behavior").await?, "liked_topics": scope("topic").await?,
        "topics": w.brain.top_topics(id, at, 14, 12).await?, "stickers": stickers.iter().map(|x| json!({"id": x.0, "name": x.1, "uses": x.2, "format": x.3, "emoji": x.4})).collect::<Vec<_>>(),
        "trend": trend.iter().map(|x| json!({"at": x.0 * DAY, "messages": x.1})).collect::<Vec<_>>(), "hours": by_hour,
        "votes": votes.iter().map(|x| json!({"at": x.0 * DAY, "up": x.1, "down": x.2})).collect::<Vec<_>>(),
        "history": history.iter().map(|x| json!({"at": x.0, "signal": x.1, "value": x.2, "category": x.3, "source": x.4})).collect::<Vec<_>>(),
        "memories": mems, "members": people, "retention": {"temporary_hours": s.temp_context_hours, "raw_hours": s.raw_retention_hours, "memory_days": s.personality.memory_days},
    })))
}

#[derive(Deserialize)]
struct Unlearn {
    scope: Option<String>,
    key: Option<String>,
}
async fn unlearn(State(app): S, _: Sure, Path(id): Path<i64>, Query(u): Query<Unlearn>) -> R {
    let w = app.world();
    sqlx::query("DELETE FROM weights WHERE group_id = ?1 AND (?2 IS NULL OR scope = ?2) AND (?3 IS NULL OR key = ?3)")
        .bind(id)
        .bind(u.scope)
        .bind(u.key)
        .execute(&w.db)
        .await?;
    w.log(Level::Info, "MEMORY", Some(id), "Learned preferences were reset", Value::Null).await;
    w.core.hub.changed("memories");
    ok()
}

// ------------------------------------------------------------ personality

async fn defaults(State(app): S) -> R {
    let w = app.world();
    Ok(Json(json!({"settings": groups::defaults(&w.db).await?, "factory": GroupSettings::default()})))
}
#[derive(Deserialize)]
struct Spread {
    settings: Value,
    /// Also write it into these groups. Without it they keep what was set for them.
    #[serde(default)]
    groups: Vec<i64>,
    #[serde(default = "yes")]
    defaults: bool,
}
fn yes() -> bool {
    true
}
async fn set_defaults(State(app): S, Json(p): Json<Spread>) -> R {
    let w = app.world();
    if p.defaults {
        let old = serde_json::to_value(groups::defaults(&w.db).await?)?;
        db::put(&w.db, "defaults", &merge(&old, &p.settings)?).await?;
    }
    for g in &p.groups {
        save_settings(&w, *g, &p.settings).await?;
    }
    w.kick.notify_one();
    w.core.hub.changed("groups");
    w.announce().await;
    defaults(State(app)).await
}

async fn presets(State(app): S) -> R {
    let own: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT id, name, personality FROM presets ORDER BY name").fetch_all(&app.world().db).await?;
    let mut all: Vec<Value> = PRESETS.iter().map(|p| json!({"name": p.0, "about": p.1, "personality": p.2})).collect();
    all.extend(own.into_iter().map(|p| json!({"id": p.0, "name": p.1, "about": "Your own preset", "personality": serde_json::from_str::<Value>(&p.2).unwrap_or_default()})));
    Ok(Json(json!(all)))
}
#[derive(Deserialize, Serialize)]
struct PresetReq {
    name: String,
    personality: Personality,
}
async fn save_preset(State(app): S, Json(p): Json<PresetReq>) -> R {
    let name = text::clean(&p.name, 40);
    if name.is_empty() || PRESETS.iter().any(|x| x.0.eq_ignore_ascii_case(&name)) || name.eq_ignore_ascii_case("custom") {
        return Err(anyhow!("choose another name for this preset").into());
    }
    sqlx::query("INSERT INTO presets(name, personality, created_at) VALUES (?1,?2,?3) ON CONFLICT(name) DO UPDATE SET personality = ?2")
        .bind(name)
        .bind(serde_json::to_string(&p.personality.clamped())?)
        .bind(now())
        .execute(&app.world().db)
        .await?;
    presets(State(app)).await
}
async fn drop_preset(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    sqlx::query("DELETE FROM presets WHERE id = ?").bind(id).execute(&app.world().db).await?;
    presets(State(app)).await
}

#[derive(Deserialize)]
struct Preview {
    personality: Value,
    mood: Option<Mood>,
    /// Ask the configured model instead of the scripted one. Costs a few requests.
    #[serde(default)]
    ai: bool,
    say: Option<String>,
}
/// Shows how these sliders sound, in a database that exists only for this request.
async fn preview(State(app): S, Json(p): Json<Preview>) -> R {
    let b = Brain::new(db::memory().await?, app.core.ai.clone());
    let at = now() / DAY * DAY - DAY + 15 * 3600;
    let mut s = serde_json::to_value(demo::preview_settings(p.personality))?;
    if let Some(m) = p.mood {
        s["mood"] = json!({"mode": "fixed", "fixed": m});
    }
    let lines = match p.say.map(|t| text::clean(&t, 300)).filter(|t| !t.is_empty()) {
        Some(t) => vec![t],
        None => [
            "i just lost 15 ranked games",
            "im learning rust this weekend trust me bro",
            "whats the best programming language",
            "you are not even funny",
        ]
        .map(String::from)
        .to_vec(),
    };
    let mut out = vec![];
    for (i, t) in lines.into_iter().enumerate() {
        let g = i as i64 + 1;
        groups::join(&b.db, g, "preview", None, "simulated", at - 9 * DAY, 0).await?;
        sqlx::query("UPDATE groups SET settings = ? WHERE id = ?").bind(s.to_string()).bind(g).execute(&b.db).await?;
        let h = b
            .hear(Incoming {
                group: g,
                tg_id: 1,
                user_id: 1,
                name: "waffle".into(),
                text: t.clone(),
                kind: "text".into(),
                at,
                to_bot: true,
                ..Default::default()
            })
            .await?
            .context("the preview could not be prepared")?;
        let o = b.think(&h, at, &Opts { always_roll: true, offline: !p.ai, ..Default::default() }).await?;
        out.push(json!({"said": t, "reply": o.reaction.as_ref().unwrap_or(&o.response), "action": o.action, "offline": o.offline, "error": o.error, "model": o.model, "mood": o.mood}));
    }
    b.db.close().await;
    Ok(Json(json!(out)))
}

// ------------------------------------------------------------ memories and members

#[derive(Deserialize)]
struct Seek {
    q: Option<String>,
    group: Option<i64>,
    member: Option<i64>,
    kind: Option<String>,
    consent: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}
async fn memories(State(app): S, Query(f): Query<Seek>) -> R {
    #[derive(sqlx::FromRow, Serialize)]
    struct Row {
        #[sqlx(flatten)]
        #[serde(flatten)]
        m: Memory,
        group_title: String,
        member_name: Option<String>,
    }
    let w = app.world();
    // Every word has to start one in the memory. Quotes keep search operators from being read as such.
    let q =
        f.q.as_deref().map(|q| text::words(q).iter().map(|x| format!("\"{x}\"*")).collect::<Vec<_>>().join(" ")).filter(|q| !q.is_empty());
    let sql = "FROM memories m JOIN groups g ON g.id = m.group_id LEFT JOIN members p ON p.group_id = m.group_id AND p.user_id = m.member_id
         WHERE g.kind <> 'private' AND (?1 IS NULL OR m.id IN (SELECT rowid FROM memories_fts WHERE memories_fts MATCH ?1)) AND (?2 IS NULL OR m.group_id = ?2) AND (?3 IS NULL OR m.member_id = ?3) AND (?4 IS NULL OR m.kind = ?4) AND (?5 IS NULL OR m.consent = ?5)";
    let some = |s: &Option<String>| s.clone().filter(|x| !x.is_empty());
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT m.id, m.group_id, m.member_id, m.kind, m.key, m.value, m.consent, m.confidence, m.created_at, m.confirmed_at, m.expires_at, g.title AS group_title, p.name AS member_name {sql} ORDER BY m.consent = 'pending' DESC, m.confirmed_at DESC LIMIT ?6 OFFSET ?7")))
        .bind(&q)
        .bind(group_or_all(f.group))
        .bind(f.member)
        .bind(some(&f.kind))
        .bind(some(&f.consent))
        .bind(f.limit.unwrap_or(100).clamp(1, 500))
        .bind(f.offset.unwrap_or(0).max(0))
        .fetch_all(&w.db)
        .await?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {sql}")))
        .bind(&q)
        .bind(group_or_all(f.group))
        .bind(f.member)
        .bind(some(&f.kind))
        .bind(some(&f.consent))
        .fetch_one(&w.db)
        .await?;
    let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM memories WHERE consent = 'pending'").fetch_one(&w.db).await?;
    Ok(Json(json!({"memories": rows, "total": total, "pending": pending})))
}

#[derive(Deserialize)]
struct NewMemory {
    group: i64,
    kind: String,
    value: String,
    days: Option<i64>,
}
/// The owner can add things about a group. Facts about a person have to come from that person.
async fn add_memory(State(app): S, Json(m): Json<NewMemory>) -> R {
    let w = app.world();
    if !["joke", "fact", "event"].contains(&m.kind.as_str()) {
        return Err(anyhow!("choose joke, fact or event").into());
    }
    let id = memory::store(
        &w.db,
        memory::New {
            group: m.group,
            member: None,
            kind: &m.kind,
            key: "",
            value: &m.value,
            consent: "approved",
            confidence: 1.0,
            expires_at: m.days.filter(|d| *d > 0).map(|d| now() + d.min(3650) * DAY),
        },
        now(),
    )
    .await?;
    let id = id.ok_or_else(|| anyhow!("this cannot be remembered. It is empty, or it looks like a credential or something private"))?;
    w.core.hub.changed("memories");
    Ok(Json(json!({"id": id})))
}

#[derive(Deserialize)]
struct MemoryPatch {
    value: Option<String>,
    consent: Option<String>,
    /// Days from now, 0 for never.
    days: Option<i64>,
}
async fn edit_memory(State(app): S, Path(id): Path<i64>, Json(p): Json<MemoryPatch>) -> R {
    let w = app.world();
    let m: Memory = sqlx::query_as("SELECT * FROM memories WHERE id = ?")
        .bind(id)
        .fetch_optional(&w.db)
        .await?
        .ok_or_else(|| missing("This memory"))?;
    let value = p.value.map(|v| text::clean(&v, 200)).unwrap_or(m.value.clone());
    if value.is_empty() || !memory::storable(&value) {
        return Err(anyhow!("this cannot be remembered. It is empty, or it looks like a credential or something private").into());
    }
    // Only a suggestion about the group can be approved here. Consent of a person comes from that person.
    let consent = match p.consent.as_deref() {
        Some("approved") if m.member_id.is_none() => "approved".to_string(),
        Some(_) => return Err(anyhow!("only the member can decide about this one").into()),
        None => m.consent,
    };
    let expires = match p.days {
        Some(0) if m.member_id.is_none() => None,
        Some(0) => return Err(anyhow!("memories about a person always have an end").into()),
        Some(d) => Some(now() + d.clamp(1, 3650) * DAY),
        // An approved joke stays.
        None if consent == "approved" => m.expires_at.filter(|_| m.kind == "event"),
        None => m.expires_at,
    };
    // The meaning changed, so the old vector is useless.
    sqlx::query("UPDATE memories SET value = ?1, consent = ?2, expires_at = ?3, confirmed_at = ?4, confidence = CASE WHEN ?2 = 'approved' THEN max(confidence, 0.9) ELSE confidence END, embedding = CASE WHEN value = ?1 THEN embedding END WHERE id = ?5")
        .bind(value).bind(consent).bind(expires).bind(now()).bind(id).execute(&w.db).await?;
    w.core.hub.changed("memories");
    ok()
}
async fn drop_memory(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(&w.db).await?;
    w.core.hub.changed("memories");
    ok()
}

#[derive(Deserialize)]
struct Clear {
    group: Option<i64>,
    /// `temporary`, `learning` or `memories`.
    what: String,
}
/// Clears knowledge, never the choices people made about themselves: opt-outs live in `members` and stay.
async fn clear(State(app): S, _: Sure, Json(c): Json<Clear>) -> R {
    let w = app.world();
    let g = group_or_all(c.group);
    let run = async |sql: &'static str| sqlx::query(sql).bind(g).execute(&w.db).await;
    let what = match c.what.as_str() {
        "temporary" => {
            run("DELETE FROM memories WHERE consent IN ('temporary', 'pending') AND (?1 IS NULL OR group_id = ?1)").await?;
            run("DELETE FROM messages WHERE (?1 IS NULL OR group_id = ?1)").await?;
            run("DELETE FROM phrases WHERE (?1 IS NULL OR group_id = ?1)").await?;
            "Temporary context was cleared"
        }
        "learning" => {
            run("DELETE FROM weights WHERE (?1 IS NULL OR group_id = ?1)").await?;
            run("DELETE FROM feedback WHERE (?1 IS NULL OR group_id = ?1)").await?;
            "Learned preferences were reset"
        }
        "memories" => {
            run("DELETE FROM memories WHERE (?1 IS NULL OR group_id = ?1)").await?;
            "All memories were deleted. Opt-outs stay in place"
        }
        _ => return Err(anyhow!("choose what to clear").into()),
    };
    w.log(Level::Warning, "MEMORY", g, what, Value::Null).await;
    w.core.hub.changed("memories");
    ok()
}

pub async fn people(w: &World, group: Option<i64>) -> Result<Vec<Value>> {
    let all: Vec<memory::Member> =
        sqlx::query_as("SELECT * FROM members WHERE (?1 IS NULL OR group_id = ?1) AND group_id NOT IN (SELECT id FROM groups WHERE kind = 'private') ORDER BY last_seen DESC LIMIT 500")
            .bind(group)
            .fetch_all(&w.db)
            .await?;
    let counts: Vec<(i64, i64, i64)> =
        sqlx::query_as("SELECT group_id, member_id, count(*) FROM memories WHERE member_id IS NOT NULL GROUP BY group_id, member_id")
            .fetch_all(&w.db)
            .await?;
    Ok(all
        .into_iter()
        .map(|m| {
            let n = counts.iter().find(|c| c.0 == m.group_id && c.1 == m.user_id).map_or(0, |c| c.2);
            let mut v = json!(m);
            v["memories"] = json!(n);
            v
        })
        .collect())
}
async fn members(State(app): S, Query(f): Query<Seek>) -> R {
    Ok(Json(json!(people(&app.world(), group_or_all(f.group)).await?)))
}
#[derive(Deserialize)]
struct MemberPatch {
    roast: Option<bool>,
    stickers: Option<bool>,
    contact: Option<String>,
    consent: Option<String>,
}
/// The owner can make the bot more careful with somebody, but cannot undo what that person decided.
async fn edit_member(State(app): S, Path((group, user)): Path<(i64, i64)>, Json(p): Json<MemberPatch>) -> R {
    let w = app.world();
    let m = memory::member(&w.db, group, user).await?.ok_or_else(|| missing("This member"))?;
    let rank = |c: &str| ["normal", "less", "none"].iter().position(|x| *x == c);
    let contact = p.contact.unwrap_or(m.contact.clone());
    let looser = p.roast == Some(true) && !m.roast
        || p.stickers == Some(true) && !m.stickers
        || rank(&contact) < rank(&m.contact)
        || rank(&contact).is_none();
    if looser || p.consent.as_deref().is_some_and(|c| c != "denied") {
        return Err(anyhow!("only {} can change that, by telling the bot in the group", m.name).into());
    }
    let consent = p.consent.unwrap_or(m.consent);
    sqlx::query("UPDATE members SET roast = ?, stickers = ?, contact = ?, consent = ? WHERE group_id = ? AND user_id = ?")
        .bind(p.roast.unwrap_or(m.roast))
        .bind(p.stickers.unwrap_or(m.stickers))
        .bind(contact)
        .bind(&consent)
        .bind(group)
        .bind(user)
        .execute(&w.db)
        .await?;
    if consent == "denied" {
        sqlx::query("DELETE FROM memories WHERE group_id = ? AND member_id = ?").bind(group).bind(user).execute(&w.db).await?;
    }
    w.core.hub.changed("memories");
    ok()
}
/// Deletes what is remembered about somebody. What they asked for (no roasts, no contact) stays.
async fn forget_member(State(app): S, _: Sure, Path((group, user)): Path<(i64, i64)>) -> R {
    let w = app.world();
    sqlx::query("DELETE FROM memories WHERE group_id = ? AND member_id = ?").bind(group).bind(user).execute(&w.db).await?;
    sqlx::query("DELETE FROM messages WHERE group_id = ? AND user_id = ?").bind(group).bind(user).execute(&w.db).await?;
    w.log(Level::Info, "MEMORY", Some(group), "Everything remembered about a member was deleted", Value::Null).await;
    w.core.hub.changed("memories");
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_checked_and_pruned() {
        let v = merge(&json!({"roasts": false}), &json!({"roasts": null, "personality": {"roast": 200}, "quiet_from": "02:00"})).unwrap();
        assert_eq!(v, json!({"personality": {"roast": 100}, "quiet_from": "02:00"}));
        assert!(merge(&json!({}), &json!({"nope": 1})).unwrap_err().to_string().contains("nope"));
        assert!(merge(&json!({}), &json!({"personality": {"nope": 1}})).is_err());
        assert!(merge(&json!({}), &json!({"roasts": "maybe"})).is_err());
        assert!(merge(&json!({}), &json!([1])).is_err());
    }
}
