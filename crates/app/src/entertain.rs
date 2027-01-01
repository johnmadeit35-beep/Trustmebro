//! The entertainment scheduler. Plans live in the database, so a restart changes nothing,
//! and whatever came due while the program was off is replanned instead of sent in a burst.
use crate::events::Level;
use crate::library::{self, Content};
use crate::link::{Fail, To};
use crate::world::{Mode, World};
use crate::{automation, backup, now, sources};
use anyhow::{Result, anyhow, bail};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::IndexedRandom};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tmb_brain::offline::Post;
use tmb_brain::rules::Event;
use tmb_brain::{DAY, GroupSettings, db, groups, memory, schedule};

/// Later than this and a post is not on time any more.
const LATE: i64 = 30 * 60;

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct Slot {
    pub id: i64,
    pub group_id: i64,
    /// `video`, `picture`, `joke`, `content`, `announcement`, `starter` or `rare`.
    pub kind: String,
    pub due_at: i64,
    /// `pending`, `sending`, `sent`, `skipped`, `missed`, `failed`.
    pub status: String,
    pub auto: bool,
    pub content_id: Option<i64>,
    pub body: String,
    pub note: String,
    pub done_at: Option<i64>,
}

pub fn rng() -> StdRng {
    StdRng::from_os_rng()
}

pub async fn slot(w: &World, id: i64) -> Result<Slot> {
    sqlx::query_as("SELECT * FROM schedule WHERE id = ?")
        .bind(id)
        .fetch_optional(&w.db)
        .await?
        .ok_or_else(|| anyhow!("that post is not planned any more"))
}

pub async fn run(w: Arc<World>) -> Result<()> {
    let mut prev = now();
    loop {
        for (g, s) in groups::active(&w.db).await? {
            if w.stop.is_cancelled() {
                return Ok(());
            }
            if let Err(e) = visit(&w, &g, &s, prev).await {
                w.log(Level::Error, "SCHEDULE", Some(g.id), format!("Planning failed: {e:#}"), Value::Null).await;
            }
        }
        prev = now();
        tokio::select! {
            _ = w.stop.cancelled() => return Ok(()),
            _ = w.kick.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(15)) => {}
        }
    }
}

async fn visit(w: &Arc<World>, g: &groups::Group, s: &GroupSettings, prev: i64) -> Result<()> {
    let at = now();
    late(w, g.id, at).await?;
    plan(w, g.id, s, at).await?;
    rare_day(w, g.id, s, at).await?;
    let quiet = at - g.last_activity.unwrap_or(g.joined_at);
    if w.may_post(g, at).await?.is_ok() {
        starter(w, g, s, quiet, at).await?;
        let due: Vec<Slot> =
            sqlx::query_as("SELECT * FROM schedule WHERE group_id = ? AND status = 'pending' AND due_at <= ? ORDER BY due_at LIMIT 1")
                .bind(g.id)
                .bind(at)
                .fetch_all(&w.db)
                .await?;
        for slot in due {
            // Manual announcements were given a time on purpose. Everything else keeps to the group's hours.
            if slot.auto && !schedule::open(s, at) {
                replan(w, &slot, s, at).await?;
                continue;
            }
            // A reel dropped into a live conversation is noise. Wait until the chat has been quiet for two minutes.
            if slot.auto && slot.kind == "video" && quiet < 120 {
                sqlx::query("UPDATE schedule SET due_at = ?, note = 'waiting until the chat is quiet' WHERE id = ?")
                    .bind(at + 180)
                    .bind(slot.id)
                    .execute(&w.db)
                    .await?;
                w.core.hub.changed("schedule");
                continue;
            }
            let w = w.clone();
            // Uploading may take a minute, and other groups should not wait for it.
            sqlx::query("UPDATE schedule SET status = 'sending' WHERE id = ?").bind(slot.id).execute(&w.db).await?;
            w.tasks.clone().spawn(async move { post(&w, slot).await });
        }
    }
    // Clock and silence rules run even while posting is not possible: they may change the mood.
    automation::on_event(w, g.id, Event::Inactive { hours: quiet as f32 / 3600.0 }, prev, 0).await?;
    automation::on_event(w, g.id, Event::Tick, prev, 0).await
}

/// Posts that came due while the bot was off, paused or in a serious conversation are dropped, not caught up on.
async fn late(w: &World, group: i64, at: i64) -> Result<()> {
    let n = sqlx::query("UPDATE schedule SET status = 'missed', done_at = ?1, note = 'the bot was off or paused at the time' WHERE group_id = ?2 AND status = 'pending' AND due_at < ?3").bind(at).bind(group).bind(at - LATE).execute(&w.db).await?.rows_affected();
    if n > 0 {
        w.log(
            Level::Info,
            "SCHEDULE",
            Some(group),
            format!("Skipped {n} posts that were due while the bot was away. New ones are planned"),
            Value::Null,
        )
        .await;
        w.core.hub.changed("schedule");
    }
    Ok(())
}

/// Times other posts already take, planned and sent, so spacing and the daily cap hold across all kinds.
async fn taken(w: &World, group: i64, at: i64, except: i64) -> Result<Vec<i64>> {
    let mut t: Vec<i64> =
        sqlx::query_scalar("SELECT due_at FROM schedule WHERE group_id = ? AND status IN ('pending', 'sending') AND id <> ?")
            .bind(group)
            .bind(except)
            .fetch_all(&w.db)
            .await?;
    t.extend(
        sqlx::query_scalar::<_, i64>("SELECT at FROM sent WHERE group_id = ? AND at > ? AND origin IN ('schedule', 'rule', 'manual', 'event') AND kind NOT IN ('reaction', 'attachment')").bind(group).bind(at - DAY).fetch_all(&w.db).await?,
    );
    Ok(t)
}

fn kinds(s: &GroupSettings) -> [(&'static str, bool, [f32; 2], u8); 3] {
    [
        ("video", s.videos, s.video_hours, s.video_weight),
        ("picture", s.pictures, s.picture_hours, s.picture_weight),
        ("joke", s.jokes, s.joke_hours, s.joke_weight),
    ]
}

/// Keeps exactly one planned post per enabled kind.
async fn plan(w: &Arc<World>, group: i64, s: &GroupSettings, at: i64) -> Result<()> {
    for (kind, on, hours, weight) in kinds(s) {
        let have: Option<i64> =
            sqlx::query_scalar("SELECT id FROM schedule WHERE group_id = ? AND kind = ? AND auto = 1 AND status IN ('pending', 'sending')")
                .bind(group)
                .bind(kind)
                .fetch_optional(&w.db)
                .await?;
        match have {
            Some(id) if !on || weight == 0 => {
                sqlx::query("DELETE FROM schedule WHERE id = ? AND status = 'pending'").bind(id).execute(&w.db).await?;
            }
            None if on => {
                let due = schedule::next_slot(s, hours, weight, at, &taken(w, group, at, 0).await?, &mut rng());
                if let Some(due) = due {
                    add(w, group, s, kind, due, true).await?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

async fn add(w: &World, group: i64, s: &GroupSettings, kind: &str, due: i64, auto: bool) -> Result<i64> {
    // Choosing the content now is what makes the preview on the dashboard possible.
    let c = library::pick(w, group, s, library::kinds_for(kind), None).await?.map(|x| x.0.id);
    let id = sqlx::query("INSERT INTO schedule(group_id, kind, due_at, auto, content_id) VALUES (?,?,?,?,?)")
        .bind(group)
        .bind(kind)
        .bind(due)
        .bind(auto)
        .bind(c)
        .execute(&w.db)
        .await?
        .last_insert_rowid();
    w.log(Level::Info, "SCHEDULE", Some(group), format!("Next {kind} in {}", span(due - now())), Value::Null).await;
    w.core.hub.changed("schedule");
    Ok(id)
}

pub fn span(secs: i64) -> String {
    match secs.max(0) {
        s @ 0..5400 => format!("{} minutes", (s + 30) / 60),
        s => format!("{:.1} hours", s as f64 / 3600.0),
    }
}

async fn replan(w: &World, slot: &Slot, s: &GroupSettings, at: i64) -> Result<()> {
    let hours = kinds(s).iter().find(|k| k.0 == slot.kind).map_or([0.5, 2.0], |k| k.2);
    let due = schedule::next_slot(s, [0.05, hours[0].min(1.0)], 100, at, &taken(w, slot.group_id, at, slot.id).await?, &mut rng());
    match due {
        Some(d) => {
            sqlx::query("UPDATE schedule SET due_at = ?, note = 'moved out of the quiet hours' WHERE id = ?")
                .bind(d)
                .bind(slot.id)
                .execute(&w.db)
                .await?
        }
        None => sqlx::query("DELETE FROM schedule WHERE id = ?").bind(slot.id).execute(&w.db).await?,
    };
    w.core.hub.changed("schedule");
    Ok(())
}

/// Rolls once per group and day whether something rare happens, and when.
async fn rare_day(w: &World, group: i64, s: &GroupSettings, at: i64) -> Result<()> {
    let (day, _) = schedule::local(s.tz(), at);
    let key = format!("rare_day:{group}");
    if db::get::<i64>(&w.db, &key).await? == day {
        return Ok(());
    }
    db::put(&w.db, &key, &day).await?;
    let r = &s.rare;
    let pool: Vec<&str> = [
        (r.fourth_wall, "fourth_wall"),
        (r.patch_notes, "patch_notes"),
        (r.group_lore, "group_lore"),
        (r.corporate, "corporate"),
        (r.anti_joke, "anti_joke"),
        (r.existential, "existential"),
        (r.achievements, "achievement"),
    ]
    .iter()
    .filter(|x| x.0)
    .map(|x| x.1)
    .collect();
    let mut rng = rng();
    if !rng.random_bool((r.chance as f64 / 100.0).clamp(0.0, 1.0)) {
        return Ok(());
    }
    let Some(kind) = pool.choose(&mut rng) else { return Ok(()) };
    let end = schedule::day_start(s.tz(), day + 1);
    let left = (end - at) as f32 / 3600.0;
    if let Some(due) = schedule::next_slot(s, [0.2, left.max(0.3)], 100, at, &taken(w, group, at, 0).await?, &mut rng) {
        sqlx::query("INSERT INTO schedule(group_id, kind, due_at, body) VALUES (?,'rare',?,?)")
            .bind(group)
            .bind(due)
            .bind(kind)
            .execute(&w.db)
            .await?;
        w.core.hub.changed("schedule");
    }
    Ok(())
}

/// Tries to revive a silent group, at most once per silence and not every time.
async fn starter(w: &Arc<World>, g: &groups::Group, s: &GroupSettings, quiet: i64, at: i64) -> Result<()> {
    let last = g.last_activity.unwrap_or(0);
    if !(s.starters || s.rare.dead_chat) || last == 0 || (quiet as f32) < s.starter_after_hours * 3600.0 || !schedule::open(s, at) {
        return Ok(());
    }
    let key = format!("quiet:{}", g.id);
    if db::get::<i64>(&w.db, &key).await? == last {
        return Ok(());
    }
    let near = taken(w, g.id, at, 0).await?.iter().any(|t| (t - at).abs() < s.min_gap_min as i64 * 60);
    if near {
        return Ok(());
    }
    db::put(&w.db, &key, &last).await?;
    let mut rng = rng();
    if !rng.random_bool(0.5) {
        return Ok(());
    }
    let kind = match (s.starters, s.rare.dead_chat) {
        (true, true) if rng.random_bool(0.35) => Post::DeadChat,
        (false, true) => Post::DeadChat,
        _ => Post::Starter,
    };
    write(w, g.id, kind, "event").await.map(drop)
}

/// Lets the brain write a post and sends it. `false` when nothing good came out.
pub async fn write(w: &Arc<World>, group: i64, kind: Post, origin: &str) -> Result<bool> {
    let Some((g, s)) = groups::load(&w.db, group).await? else { return Ok(false) };
    let o = w.opts(&g, &s).await?;
    let Some(c) = w.brain.create(group, kind, now(), &o).await? else { return Ok(false) };
    let to = To::chat(group);
    w.link.acting(to, teloxide::types::ChatAction::Typing).await;
    w.nap(2).await;
    match automation::text(w, to, &c.text, if matches!(kind, Post::Starter | Post::DeadChat) { "starter" } else { "event" }, origin).await {
        Ok(_) => {
            w.log(Level::Success, "AI", Some(group), format!("Sent a {}", kind.name()), json!({"offline": c.offline, "model": c.model}))
                .await;
            w.core.hub.changed("overview");
            Ok(true)
        }
        Err(f) => {
            w.failed(group, &format!("a {}", kind.name()), &f).await;
            Err(f.into())
        }
    }
}

/// An unseen joke from the library, or a fresh one when the library is empty.
pub async fn joke(w: &Arc<World>, to: To, s: &GroupSettings, origin: &str) -> Result<bool> {
    match library::pick(w, to.chat, s, &["joke"], None).await? {
        Some((c, _)) => match library::send(w, to, &c, origin).await {
            Ok(_) => Ok(true),
            Err(f) => {
                w.failed(to.chat, "a joke", &f).await;
                Err(f.into())
            }
        },
        None => write(w, to.chat, Post::AntiJoke, origin).await,
    }
}

fn post_kind(name: &str) -> Option<Post> {
    serde_json::from_value(json!(name)).ok()
}

/// Sends one planned post and settles its row.
pub async fn post(w: &Arc<World>, slot: Slot) {
    let origin = if slot.auto { "schedule" } else { "manual" };
    let group = slot.group_id;
    let to = To::chat(group);
    let done: Result<&'static str> = async {
        let (_, s) = groups::load(&w.db, group).await?.ok_or_else(|| anyhow!("unknown group"))?;
        Ok(match slot.kind.as_str() {
            "announcement" => {
                automation::text(w, to, &slot.body, "announcement", origin).await?;
                "announcement"
            }
            "rare" => {
                let k = post_kind(&slot.body).unwrap_or(Post::FourthWall);
                if !write(w, group, k, "event").await? {
                    bail!("nothing good came to mind");
                }
                "rare event"
            }
            "starter" => {
                write(w, group, Post::Starter, origin).await?;
                "conversation starter"
            }
            kind => {
                let planned = match slot.content_id {
                    Some(id) => library::get(&w.db, id).await.ok().filter(|c| c.status == "approved"),
                    None => None,
                };
                // An older plan may still point at a cat film. Auto reels swap that for a real joke clip.
                let planned = planned.filter(|c| !(slot.auto && kind == "video") || library::fits_reel(c));
                let c: Option<Content> = match planned {
                    Some(c) => Some(c),
                    None if slot.auto => library::pick(w, group, &s, library::kinds_for(kind), None).await?.map(|x| x.0),
                    None => bail!("the chosen content is not available any more"),
                };
                match c {
                    Some(c) => {
                        library::send(w, to, &c, origin).await?;
                        "library item"
                    }
                    None if kind == "joke" => {
                        write(w, group, Post::AntiJoke, origin).await?;
                        "joke"
                    }
                    None if kind == "video" => bail!("the library has no unseen TikTok joke reel for this group"),
                    None => bail!("the library has no unseen {kind} for this group"),
                }
            }
        })
    }
    .await;
    let at = now();
    let (status, note, next) = match done {
        Ok(_) => {
            w.log(Level::Success, "SCHEDULE", Some(group), format!("Delivered the planned {}", slot.kind), Value::Null).await;
            ("sent", String::new(), at)
        }
        Err(e) => {
            let fail = e.downcast_ref::<Fail>();
            if let Some(f) = fail {
                w.failed(group, &format!("the planned {}", slot.kind), f).await;
            } else {
                w.log(Level::Warning, "SCHEDULE", Some(group), format!("The planned {} was skipped: {e:#}", slot.kind), Value::Null).await;
            }
            let tries = slot.note.strip_prefix("attempt ").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1);
            // A lost connection is worth two more tries. A missing right or file is not.
            match fail {
                Some(Fail::Other(_)) if tries < 3 && !w.stop.is_cancelled() => ("pending", format!("attempt {}", tries + 1), at + 300),
                Some(Fail::Moved(_)) => ("pending", String::new(), at + 5),
                _ => ("failed", format!("{e:#}"), at),
            }
        }
    };
    sqlx::query("UPDATE schedule SET status = ?1, note = ?2, due_at = CASE WHEN ?1 = 'pending' THEN ?3 ELSE due_at END, done_at = CASE WHEN ?1 = 'pending' THEN NULL ELSE ?3 END, content_id = CASE WHEN ?1 = 'pending' THEN NULL ELSE content_id END WHERE id = ?4")
        .bind(status)
        .bind(tmb_brain::secrets::redact(&note).as_ref())
        .bind(next)
        .bind(slot.id)
        .execute(&w.db)
        .await
        .ok();
    w.core.hub.changed("schedule");
    w.core.hub.changed("overview");
    w.kick.notify_one();
}

// ------------------------------------------------------------ what the owner can do with the plan

pub async fn skip(w: &World, id: i64, note: &str) -> Result<()> {
    let n = sqlx::query("UPDATE schedule SET status = 'skipped', done_at = ?, note = ? WHERE id = ? AND status = 'pending'")
        .bind(now())
        .bind(note)
        .bind(id)
        .execute(&w.db)
        .await?
        .rows_affected();
    if n == 0 {
        bail!("that post is not planned any more");
    }
    w.core.hub.changed("schedule");
    w.kick.notify_one();
    Ok(())
}

/// Moves a post. Returns what the owner should know about the new time.
pub async fn reschedule(w: &World, id: i64, due: i64) -> Result<Vec<String>> {
    let s = slot(w, id).await?;
    if s.status != "pending" {
        bail!("that post is not planned any more");
    }
    if due < now() - 60 || due > now() + 60 * DAY {
        bail!("choose a time within the next 60 days");
    }
    sqlx::query("UPDATE schedule SET due_at = ?, note = '' WHERE id = ?").bind(due).bind(id).execute(&w.db).await?;
    w.core.hub.changed("schedule");
    warnings(w, s.group_id, due, id).await
}

pub async fn warnings(w: &World, group: i64, due: i64, except: i64) -> Result<Vec<String>> {
    let Some((_, s)) = groups::load(&w.db, group).await? else { return Ok(vec![]) };
    let mut out = vec![];
    if !schedule::open(&s, due) {
        out.push("This is inside the group's quiet hours or an inactive day, so an automatic post will move out of it".to_string());
    }
    let near = taken(w, group, now(), except).await?;
    if near.iter().any(|t| (t - due).abs() < s.min_gap_min as i64 * 60) {
        out.push(format!("Another post is less than {} minutes away", s.min_gap_min));
    }
    let day = schedule::local(s.tz(), due).0;
    let same = near.iter().filter(|t| schedule::local(s.tz(), **t).0 == day).count();
    if same >= s.max_posts_per_day as usize {
        out.push(format!("That day already has {same} posts, the limit is {}", s.max_posts_per_day));
    }
    Ok(out)
}

/// Swaps the chosen content for another one, or for a specific one.
pub async fn replace(w: &World, id: i64, content: Option<i64>) -> Result<()> {
    let s = slot(w, id).await?;
    if s.status != "pending" {
        bail!("that post is not planned any more");
    }
    let (_, set) = groups::load(&w.db, s.group_id).await?.ok_or_else(|| anyhow!("unknown group"))?;
    let c = match content {
        Some(c) => {
            let c = library::get(&w.db, c).await?;
            if c.status != "approved" {
                bail!("approve this item before planning it");
            }
            c.id
        }
        None => {
            // The current one is excluded because it is planned.
            let kinds = match s.kind.as_str() {
                "content" => match s.content_id {
                    Some(c) => vec![library::get(&w.db, c).await?.kind],
                    None => vec![],
                },
                k => library::kinds_for(k).iter().map(|s| s.to_string()).collect(),
            };
            let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
            library::pick(w, s.group_id, &set, &kinds, None)
                .await?
                .ok_or_else(|| anyhow!("the library has nothing else this group has not seen"))?
                .0
                .id
        }
    };
    sqlx::query("UPDATE schedule SET content_id = ? WHERE id = ?").bind(c).bind(id).execute(&w.db).await?;
    w.core.hub.changed("schedule");
    Ok(())
}

// ------------------------------------------------------------ upkeep

/// Slow background chores: forgetting on time, fetching new content, measuring, backing up.
pub async fn upkeep(w: Arc<World>) -> Result<()> {
    let mut minute: u64 = 0;
    loop {
        w.nap(if minute == 0 { 5 } else { 60 }).await;
        if w.stop.is_cancelled() {
            return Ok(());
        }
        let at = now();
        if minute.is_multiple_of(60) {
            for (g, s) in groups::everywhere(&w.db).await? {
                let n = memory::sweep(&w.db, g.id, &s, at).await?;
                if n.memories > 0 {
                    w.log(
                        Level::Info,
                        "MEMORY",
                        Some(g.id),
                        format!("{} temporary or expired memories were deleted", n.memories),
                        Value::Null,
                    )
                    .await;
                    w.core.hub.changed("memories");
                }
            }
            prune(&w, at).await?;
        }
        if minute % 10 == 3
            && let Err(e) = w.brain.embed_missing(at).await
        {
            tracing::debug!("embedding postponed: {e:#}");
        }
        if w.mode == Mode::Production && minute % 5 == 1 {
            fetch(&w, at).await?;
        }
        if minute % 60 == 30 {
            backup::daily(&w.core).await.unwrap_or_else(|e| tracing::error!("backup failed: {e:#}"));
        }
        minute += 1;
    }
}

async fn fetch(w: &Arc<World>, at: i64) -> Result<()> {
    for s in sources::list(&w.db).await? {
        let every = s.refresh_minutes * 60;
        // Failing sources are asked less and less often, up to once a day.
        let slow = if s.last_error.is_some() { (every * 2).min(DAY) } else { every };
        if !s.enabled || every == 0 || s.last_run.is_some_and(|t| at - t < slow) || w.stop.is_cancelled() {
            continue;
        }
        let r = tokio::select! {
            _ = w.stop.cancelled() => return Ok(()),
            r = sources::refresh(w, s.id, false) => r,
        };
        if let Err(e) = r {
            tracing::debug!("{}: {e:#}", s.name);
        }
    }
    Ok(())
}

async fn prune(w: &World, at: i64) -> Result<()> {
    let q = |sql: &'static str, days: i64| sqlx::query(sql).bind(at - days * DAY).execute(&w.db);
    q("DELETE FROM events WHERE at < ?", 30).await?;
    q("DELETE FROM decisions WHERE at < ?", 90).await?;
    q("DELETE FROM usage WHERE at < ?", 90).await?;
    q("DELETE FROM schedule WHERE status NOT IN ('pending', 'sending') AND due_at < ?", 60).await?;
    q("DELETE FROM imports WHERE status <> 'running' AND at < ?", 30).await?;
    sqlx::query("DELETE FROM events WHERE id < (SELECT max(id) FROM events) - 50000").execute(&w.db).await?;
    sqlx::query("DELETE FROM events WHERE at < ?").bind(at - 90 * DAY).execute(&w.core.db).await?;
    sqlx::query("DELETE FROM metrics WHERE at < ?").bind(at - 30 * DAY).execute(&w.core.db).await?;
    // Files nobody refers to any more.
    let known: Vec<String> = sqlx::query_scalar("SELECT file FROM content WHERE file IS NOT NULL UNION SELECT thumb FROM content WHERE thumb IS NOT NULL UNION SELECT file FROM stickers UNION SELECT photo FROM groups WHERE photo IS NOT NULL UNION SELECT avatar FROM members WHERE avatar IS NOT NULL").fetch_all(&w.db).await?;
    let known: std::collections::HashSet<String> = known.into_iter().collect();
    let dir = w.files.clone();
    let n = tokio::task::spawn_blocking(move || {
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                !known.contains(&*e.file_name().to_string_lossy()) && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old)
            })
            .filter(|e| std::fs::remove_file(e.path()).is_ok())
            .count()
    })
    .await?;
    if n > 0 {
        w.log(Level::Info, "MEDIA", None, format!("Cleaned up {n} unused files"), Value::Null).await;
    }
    Ok(())
}
