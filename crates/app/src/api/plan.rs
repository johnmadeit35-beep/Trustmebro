//! Automation rules, the schedule and analytics.
use super::*;
use crate::world::World;
use crate::{entertain, now};
use anyhow::{Result, bail};
use axum::extract::{Path, Query};
use axum::routing::put;
use std::collections::BTreeMap;
use tmb_brain::rules::{self, Event, Rule, Spec};
use tmb_brain::{DAY, Mood, groups, schedule, text};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/rules", get(list).post(create))
        .route("/api/rules/order", post(order))
        .route("/api/rules/test", post(test))
        .route("/api/rules/{id}", put(update).patch(toggle).delete(remove))
        .route("/api/schedule", get(plan).post(add))
        .route("/api/schedule/{id}", axum::routing::patch(shift))
        .route("/api/schedule/{id}/skip", post(skip))
        .route("/api/schedule/{id}/replace", post(replace))
        .route("/api/schedule/{id}/send", post(send_now))
        .route("/api/analytics", get(analytics))
}

// ------------------------------------------------------------ rules

async fn list(State(app): S) -> R {
    let db = &app.world().db;
    let all = rules::load(db).await?;
    let fires: Vec<(i64, i64, i64)> = sqlx::query_as("SELECT rule_id, count(*), max(at) FROM rule_fires WHERE at > ? GROUP BY rule_id")
        .bind(now() - 7 * DAY)
        .fetch_all(db)
        .await?;
    let list: Vec<Value> = all
        .iter()
        .map(|r| {
            let f = fires.iter().find(|f| f.0 == r.id);
            let mut v = json!(r);
            (v["fires"], v["last"]) = (json!(f.map_or(0, |f| f.1)), json!(f.map(|f| f.2)));
            v
        })
        .collect();
    Ok(Json(
        json!({"rules": list, "conflicts": rules::conflicts(&all), "limits": {"per_minute": rules::MAX_PER_MINUTE, "depth": rules::MAX_DEPTH}}),
    ))
}
#[derive(Deserialize)]
struct RuleReq {
    name: String,
    #[serde(default = "yes")]
    enabled: bool,
    spec: Spec,
}
fn yes() -> bool {
    true
}
fn checked(r: &RuleReq) -> Result<String> {
    let name = text::clean(&r.name, 80);
    if name.is_empty() {
        bail!("give this rule a name");
    }
    r.spec.validate().map_err(|e| anyhow!("{e}"))?;
    Ok(name)
}
async fn create(State(app): S, Json(r): Json<RuleReq>) -> R {
    let w = app.world();
    let name = checked(&r)?;
    let id = sqlx::query(
        "INSERT INTO rules(name, enabled, position, spec, created_at) VALUES (?,?,(SELECT coalesce(max(position), 0) + 1 FROM rules),?,?)",
    )
    .bind(name)
    .bind(r.enabled)
    .bind(serde_json::to_string(&r.spec)?)
    .bind(now())
    .execute(&w.db)
    .await?
    .last_insert_rowid();
    w.core.hub.changed("rules");
    Ok(Json(json!({"id": id})))
}
async fn update(State(app): S, Path(id): Path<i64>, Json(r): Json<RuleReq>) -> R {
    let w = app.world();
    let name = checked(&r)?;
    if sqlx::query("UPDATE rules SET name = ?, enabled = ?, spec = ? WHERE id = ?")
        .bind(name)
        .bind(r.enabled)
        .bind(serde_json::to_string(&r.spec)?)
        .bind(id)
        .execute(&w.db)
        .await?
        .rows_affected()
        == 0
    {
        return Err(missing("This rule"));
    }
    w.core.hub.changed("rules");
    ok()
}
#[derive(Deserialize)]
struct Toggle {
    enabled: bool,
}
async fn toggle(State(app): S, Path(id): Path<i64>, Json(t): Json<Toggle>) -> R {
    let w = app.world();
    sqlx::query("UPDATE rules SET enabled = ? WHERE id = ?").bind(t.enabled).bind(id).execute(&w.db).await?;
    w.core.hub.changed("rules");
    ok()
}
async fn remove(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    sqlx::query("DELETE FROM rules WHERE id = ?").bind(id).execute(&w.db).await?;
    w.core.hub.changed("rules");
    ok()
}
#[derive(Deserialize)]
struct Ids {
    ids: Vec<i64>,
}
async fn order(State(app): S, Json(o): Json<Ids>) -> R {
    let w = app.world();
    let mut tx = w.db.begin().await?;
    for (i, id) in o.ids.iter().enumerate() {
        sqlx::query("UPDATE rules SET position = ? WHERE id = ?").bind(i as i64).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    w.core.hub.changed("rules");
    ok()
}

#[derive(Deserialize)]
#[serde(default)]
struct Try {
    /// `message`, `inactive`, `time`, `mood` or `reaction`.
    event: String,
    text: String,
    to_bot: bool,
    reply_to_bot: bool,
    media: Option<String>,
    hours: f32,
    /// Local time of day such as `22:30`.
    at: String,
    mood: Mood,
    emoji: String,
    per_minute: f32,
    posts_today: i64,
    group: i64,
    /// Test this unsaved rule instead of the saved ones.
    rule: Option<Spec>,
}
impl Default for Try {
    fn default() -> Self {
        Try {
            event: "message".into(),
            text: String::new(),
            to_bot: false,
            reply_to_bot: false,
            media: None,
            hours: 6.0,
            at: "20:00".into(),
            mood: Mood::Sarcastic,
            emoji: String::new(),
            per_minute: 0.0,
            posts_today: 0,
            group: 0,
            rule: None,
        }
    }
}
/// Walks through the rules for an imagined event. Nothing is sent and no cooldown starts.
async fn test(State(app): S, Json(t): Json<Try>) -> R {
    let w = app.world();
    let s = match groups::load(&w.db, t.group).await? {
        Some((_, s)) => s,
        None => groups::defaults(&w.db).await?,
    };
    let tz = s.tz();
    let class = tmb_brain::classify::classify(&t.text);
    let day = schedule::day_start(tz, schedule::local(tz, now()).0);
    let at = day + schedule::minutes(&t.at).ok_or_else(|| anyhow!("write the time like 22:30"))? as i64 * 60;
    let f = rules::Facts {
        group: t.group,
        now: at,
        prev: at - 30,
        tz,
        topic: class.topic.clone(),
        mood: t.mood,
        serious: class.seriousness >= 0.6,
        per_minute: t.per_minute,
        posts_today: t.posts_today,
        last_activity: Some(at - (t.hours * 3600.0) as i64),
    };
    let ev = match t.event.as_str() {
        "message" => Event::Message {
            text: t.text.clone(),
            to_bot: t.to_bot,
            reply_to_bot: t.reply_to_bot,
            media: t.media.clone().filter(|m| !m.is_empty()),
        },
        "inactive" => Event::Inactive { hours: t.hours },
        "time" => Event::Tick,
        "mood" => Event::MoodChange { mood: t.mood },
        "reaction" => Event::Reaction { emoji: t.emoji.clone() },
        _ => return Err(anyhow!("choose what happens").into()),
    };
    let all: Vec<Rule> = match t.rule {
        Some(spec) => {
            spec.validate().map_err(|e| anyhow!("{e}"))?;
            vec![Rule { id: 0, name: "This rule".into(), enabled: true, position: 0, spec }]
        }
        None => rules::load(&w.db).await?.into_iter().filter(|r| r.enabled).collect(),
    };
    // Dice always land in favour of the rule here, the page says how likely it is in real life.
    let out: Vec<Value> = all
        .iter()
        .map(|r| {
            let mut v = json!(rules::trace(r, &ev, &f, None, 0.0));
            v["probability"] = json!(r.spec.probability);
            v
        })
        .collect();
    Ok(Json(json!({"traces": out, "topic": class.topic, "serious": class.seriousness >= 0.6})))
}

// ------------------------------------------------------------ schedule

#[derive(Deserialize)]
struct Span {
    from: Option<i64>,
    to: Option<i64>,
    group: Option<i64>,
}
async fn plan(State(app): S, Query(q): Query<Span>) -> R {
    let w = app.world();
    let at = now();
    let (from, to) = (q.from.unwrap_or(at - DAY), q.to.unwrap_or(at + 7 * DAY));
    if to - from > 120 * DAY {
        return Err(anyhow!("choose a shorter period").into());
    }
    let mut all = super::bot::slots(&w, from, to, group_or_all(q.group), 2000, false).await?;
    for v in all.iter_mut().filter(|v| v["status"] == "pending") {
        let (id, g, due) = (v["id"].as_i64().unwrap_or(0), v["group_id"].as_i64().unwrap_or(0), v["due_at"].as_i64().unwrap_or(0));
        v["warnings"] = json!(entertain::warnings(&w, g, due, id).await?);
    }
    Ok(Json(json!({"slots": all, "now": at})))
}

/// Plans something by hand and says what is unusual about the time.
pub async fn add_slot(w: &World, group: i64, kind: &str, at: i64, content: Option<i64>, body: &str) -> Result<Vec<String>> {
    if at < now() - 60 || at > now() + 60 * DAY {
        bail!("choose a time within the next 60 days");
    }
    if groups::load(&w.db, group).await?.is_none_or(|g| g.0.status != "active") {
        bail!("the bot is not in this group");
    }
    let id = sqlx::query("INSERT INTO schedule(group_id, kind, due_at, auto, content_id, body) VALUES (?,?,?,0,?,?)")
        .bind(group)
        .bind(kind)
        .bind(at)
        .bind(content)
        .bind(body)
        .execute(&w.db)
        .await?
        .last_insert_rowid();
    w.kick.notify_one();
    w.core.hub.changed("schedule");
    w.core.hub.changed("overview");
    entertain::warnings(w, group, at, id).await
}

#[derive(Deserialize)]
struct NewSlot {
    groups: Vec<i64>,
    at: i64,
    /// Words of an announcement.
    #[serde(default)]
    body: String,
    content: Option<i64>,
}
async fn add(State(app): S, Json(n): Json<NewSlot>) -> R {
    let w = app.world();
    let body = text::clean(&n.body, 3500);
    if n.groups.is_empty() || body.is_empty() && n.content.is_none() {
        return Err(anyhow!("choose a group and write something").into());
    }
    if let Some(c) = n.content
        && crate::library::get(&w.db, c).await?.status != "approved"
    {
        return Err(anyhow!("approve this item before planning it").into());
    }
    let mut notes = vec![];
    for g in &n.groups {
        notes.extend(add_slot(&w, *g, if n.content.is_some() { "content" } else { "announcement" }, n.at, n.content, &body).await?);
    }
    Ok(Json(json!({"warnings": notes})))
}
#[derive(Deserialize)]
struct Shift {
    due_at: i64,
}
async fn shift(State(app): S, Path(id): Path<i64>, Json(s): Json<Shift>) -> R {
    let w = app.world();
    let notes = entertain::reschedule(&w, id, s.due_at).await?;
    w.core.hub.changed("overview");
    Ok(Json(json!({"warnings": notes})))
}
async fn skip(State(app): S, Path(id): Path<i64>) -> R {
    let w = app.world();
    entertain::skip(&w, id, "skipped by you").await?;
    w.core.hub.changed("overview");
    ok()
}
#[derive(Deserialize)]
struct Replace {
    content: Option<i64>,
}
async fn replace(State(app): S, Path(id): Path<i64>, Json(r): Json<Replace>) -> R {
    let w = app.world();
    entertain::replace(&w, id, r.content).await?;
    w.core.hub.changed("overview");
    ok()
}
async fn send_now(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    let s = entertain::slot(&w, id).await?;
    super::bot::ready(&w, s.group_id).await?;
    // Claimed first, so the scheduler cannot send the same post a moment later.
    if sqlx::query("UPDATE schedule SET status = 'sending' WHERE id = ? AND status = 'pending'")
        .bind(id)
        .execute(&w.db)
        .await?
        .rows_affected()
        == 0
    {
        return Err(anyhow!("that post is not planned any more").into());
    }
    entertain::post(&w, s).await;
    let s = entertain::slot(&w, id).await?;
    if s.status != "sent" {
        return Err(anyhow!("it could not be sent: {}", if s.note.is_empty() { "see the log" } else { &s.note }).into());
    }
    ok()
}

// ------------------------------------------------------------ analytics

async fn analytics(State(app): S, Query(q): Query<Span>) -> R {
    let w = app.world();
    let db = &w.db;
    let at = now();
    let (from, to) = (q.from.unwrap_or(at - 7 * DAY), q.to.unwrap_or(at).min(at));
    if from >= to || to - from > 100 * DAY {
        return Err(anyhow!("choose a period of up to 100 days").into());
    }
    let g = group_or_all(q.group);
    let tz = groups::defaults(db).await?.tz();
    // Hours for a day or two, days beyond that. Days follow the owner's clock.
    let hourly = to - from <= 2 * DAY;
    let bucket = |t: i64| if hourly { t / 3600 * 3600 } else { schedule::day_start(tz, schedule::local(tz, t).0) };
    let mut series: BTreeMap<i64, Value> = BTreeMap::new();
    let mut t = bucket(from);
    while t <= to {
        series.insert(
            t,
            json!({"at": t, "messages": 0, "sent": 0, "ai": 0, "tokens": 0, "failed": 0, "up": 0.0, "down": 0.0, "silent": 0, "spoken": 0}),
        );
        // Two hours extra step over a change to winter time.
        t = if hourly { t + 3600 } else { bucket(t + DAY + 2 * 3600) };
    }
    let mut add = |t: i64, k: &str, v: f64| {
        if let Some(e) = series.get_mut(&bucket(t)) {
            e[k] = json!(e[k].as_f64().unwrap_or(0.0) + v);
        }
    };
    let hours: Vec<(i64, i64)> =
        sqlx::query_as("SELECT hour, sum(n) FROM activity WHERE hour >= ?1 AND hour <= ?2 AND (?3 IS NULL OR group_id = ?3) GROUP BY hour")
            .bind(from / 3600)
            .bind(to / 3600)
            .bind(g)
            .fetch_all(db)
            .await?;
    hours.iter().for_each(|x| add(x.0 * 3600, "messages", x.1 as f64));
    let sent: Vec<(i64, String, String, i64)> = sqlx::query_as("SELECT at / 3600 AS h, kind, origin, count(*) FROM sent WHERE at >= ?1 AND at <= ?2 AND (?3 IS NULL OR group_id = ?3) AND kind <> 'attachment' GROUP BY h, kind, origin").bind(from).bind(to).bind(g).fetch_all(db).await?;
    let (mut kinds, mut origins): (BTreeMap<String, i64>, BTreeMap<String, i64>) = Default::default();
    for (h, k, o, n) in &sent {
        add(h * 3600, "sent", *n as f64);
        *kinds.entry(k.clone()).or_default() += n;
        *origins.entry(o.clone()).or_default() += n;
    }
    let usage: Vec<(i64, String, String, bool, i64, i64, i64, bool)> = sqlx::query_as("SELECT at, provider, model, ok, latency_ms, tokens_in, tokens_out, estimated FROM usage WHERE at >= ?1 AND at <= ?2 AND (?3 IS NULL OR group_id = ?3)").bind(from).bind(to).bind(g).fetch_all(db).await?;
    #[derive(Default)]
    struct Model {
        n: i64,
        failed: i64,
        tin: i64,
        tout: i64,
        ms: Vec<i64>,
        estimated: bool,
    }
    let mut models: BTreeMap<(String, String), Model> = BTreeMap::new();
    for (t, p, m, okay, ms, i, o, est) in &usage {
        add(*t, "ai", 1.0);
        add(*t, "tokens", (i + o) as f64);
        add(*t, "failed", !okay as u8 as f64);
        let e = models.entry((p.clone(), m.clone())).or_default();
        (e.n, e.failed, e.tin, e.tout, e.estimated) = (e.n + 1, e.failed + !okay as i64, e.tin + i, e.tout + o, e.estimated | est);
        if *okay {
            e.ms.push(*ms);
        }
    }
    let pct = |v: &mut Vec<i64>, p: f64| {
        v.sort_unstable();
        (!v.is_empty()).then(|| v[((v.len() - 1) as f64 * p).round() as usize])
    };
    let mut all_ms: Vec<i64> = models.values().flat_map(|m| m.ms.clone()).collect();
    let decisions: Vec<(i64, String, i64)> = sqlx::query_as("SELECT at / 3600 AS h, action, count(*) FROM decisions WHERE at >= ?1 AND at <= ?2 AND (?3 IS NULL OR group_id = ?3) GROUP BY h, action").bind(from).bind(to).bind(g).fetch_all(db).await?;
    let mut actions: BTreeMap<String, i64> = BTreeMap::new();
    for (h, a, n) in &decisions {
        let quiet = matches!(a.as_str(), "REMAIN_SILENT" | "IGNORE");
        add(h * 3600, if quiet { "silent" } else { "spoken" }, *n as f64);
        *actions.entry(a.clone()).or_default() += n;
    }
    let votes: Vec<(i64, f64, String)> =
        sqlx::query_as("SELECT at, value, source FROM feedback WHERE at >= ?1 AND at <= ?2 AND (?3 IS NULL OR group_id = ?3)")
            .bind(from)
            .bind(to)
            .bind(g)
            .fetch_all(db)
            .await?;
    let (mut up, mut down) = (0, 0);
    for (t, v, _) in &votes {
        add(*t, if *v > 0.0 { "up" } else { "down" }, 1.0);
        if *v > 0.0 { up += 1 } else { down += 1 }
    }
    let cats: Vec<(String, i64, f64)> = sqlx::query_as("SELECT category, count(*) AS n, sum(score) FROM sent WHERE at >= ?1 AND at <= ?2 AND (?3 IS NULL OR group_id = ?3) AND category <> '' GROUP BY category ORDER BY n DESC LIMIT 12").bind(from).bind(to).bind(g).fetch_all(db).await?;
    let topics: Vec<(String, i64)> = sqlx::query_as("SELECT topic, sum(n) AS n FROM topics WHERE day >= ?1 AND day <= ?2 AND (?3 IS NULL OR group_id = ?3) GROUP BY topic ORDER BY n DESC LIMIT 10").bind(from / DAY).bind(to / DAY).bind(g).fetch_all(db).await?;
    let stickers: Vec<(i64, String, i64)> = sqlx::query_as("SELECT s.id, s.name, count(*) AS n FROM sent x JOIN stickers s ON s.id = x.sticker_id WHERE x.at >= ?1 AND x.at <= ?2 AND (?3 IS NULL OR x.group_id = ?3) GROUP BY s.id ORDER BY n DESC LIMIT 8").bind(from).bind(to).bind(g).fetch_all(db).await?;
    let by_group: Vec<(i64, String, i64, i64)> = sqlx::query_as("SELECT g.id, g.title, (SELECT coalesce(sum(n), 0) FROM activity a WHERE a.group_id = g.id AND a.hour >= ?1 / 3600 AND a.hour <= ?2 / 3600) AS m, (SELECT count(*) FROM sent x WHERE x.group_id = g.id AND x.at >= ?1 AND x.at <= ?2 AND x.kind <> 'attachment') FROM groups g WHERE g.kind <> 'private' ORDER BY m DESC LIMIT 20").bind(from).bind(to).fetch_all(db).await?;
    let slots: Vec<(String, i64)> = sqlx::query_as(
        "SELECT status, count(*) FROM schedule WHERE due_at >= ?1 AND due_at <= ?2 AND (?3 IS NULL OR group_id = ?3) GROUP BY status",
    )
    .bind(from)
    .bind(to)
    .bind(g)
    .fetch_all(db)
    .await?;
    let step = ((to - from) / 240).max(60);
    let machine: Vec<(i64, f64, f64)> =
        sqlx::query_as("SELECT at / ?3 * ?3 AS t, avg(cpu), avg(ram) FROM metrics WHERE at >= ?1 AND at <= ?2 GROUP BY t ORDER BY t")
            .bind(from)
            .bind(to)
            .bind(step)
            .fetch_all(&app.core.db)
            .await?;
    let pairs = |m: BTreeMap<String, i64>| {
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by_key(|x| -x.1);
        v.into_iter().map(|(k, n)| json!({"key": k, "n": n})).collect::<Vec<_>>()
    };
    let estimated = models.values().any(|m| m.estimated);
    let total = |f: fn(&Model) -> i64| models.values().map(f).sum::<i64>();
    Ok(Json(json!({
        "from": from, "to": to, "hourly": hourly, "demo": w.mode == crate::world::Mode::Demo,
        "totals": {"messages": hours.iter().map(|x| x.1).sum::<i64>(), "sent": kinds.values().sum::<i64>(), "ai": total(|m| m.n), "failed": total(|m| m.failed), "tokens_in": total(|m| m.tin), "tokens_out": total(|m| m.tout), "estimated": estimated, "p50": pct(&mut all_ms, 0.5), "p95": pct(&mut all_ms, 0.95), "up": up, "down": down},
        "kinds": pairs(kinds), "origins": pairs(origins), "actions": pairs(actions),
        "models": models.into_iter().map(|((p, m), mut x)| json!({"provider": p, "model": m, "requests": x.n, "failed": x.failed, "tokens_in": x.tin, "tokens_out": x.tout, "estimated": x.estimated, "p50": pct(&mut x.ms, 0.5), "p95": pct(&mut x.ms, 0.95)})).collect::<Vec<_>>(),
        "categories": cats.iter().map(|c| json!({"key": c.0, "n": c.1, "score": c.2})).collect::<Vec<_>>(), "topics": topics.iter().map(|t| json!({"key": t.0, "n": t.1})).collect::<Vec<_>>(),
        "stickers": stickers.iter().map(|s| json!({"id": s.0, "name": s.1, "n": s.2})).collect::<Vec<_>>(), "groups": by_group.iter().map(|x| json!({"id": x.0, "title": x.1, "messages": x.2, "sent": x.3})).collect::<Vec<_>>(),
        "schedule": slots.iter().map(|s| json!({"key": s.0, "n": s.1})).collect::<Vec<_>>(), "machine": machine.iter().map(|m| json!({"at": m.0, "cpu": m.1, "ram": m.2})).collect::<Vec<_>>(),
        "series": series.into_values().collect::<Vec<_>>(),
    })))
}
