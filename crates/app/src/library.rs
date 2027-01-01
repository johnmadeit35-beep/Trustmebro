//! The media library: what may be sent, what was sent, and never the same thing twice.
use crate::link::{Fail, File, Item, Link, To};
use crate::media::Ready;
use crate::world::{Mode, World};
use crate::{demo, now, sources, studio, sys};
use anyhow::{Result, bail};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tmb_brain::db::{self, Db};
use tmb_brain::engine::Sent;
use tmb_brain::{GroupSettings, dedupe, groups, humor, persona, text};

pub const KINDS: [&str; 5] = ["video", "picture", "meme", "gif", "joke"];

#[derive(Clone, Debug, Default, Serialize, sqlx::FromRow)]
pub struct Content {
    pub id: i64,
    pub kind: String,
    pub title: String,
    /// The joke itself, or the caption of a picture or video.
    pub body: String,
    pub category: String,
    pub source_id: Option<i64>,
    #[serde(skip)]
    pub source_key: Option<String>,
    pub url: Option<String>,
    pub license: String,
    pub attribution: String,
    #[serde(skip)]
    pub file: Option<String>,
    #[serde(skip)]
    pub thumb: Option<String>,
    pub mime: String,
    pub size: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration: Option<f64>,
    #[serde(skip)]
    pub sha256: Option<String>,
    #[serde(skip)]
    pub phash: Option<String>,
    #[serde(skip)]
    pub tg_file_id: Option<String>,
    /// `pending`, `approved`, `rejected`, `blacklisted`, `broken`, or `deleted` to remember what must not come back.
    pub status: String,
    pub favorite: bool,
    pub rating: i64,
    pub resend: bool,
    pub created_at: i64,
    pub sends: i64,
    pub last_sent: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct New {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub category: String,
    pub source_id: Option<i64>,
    pub source_key: Option<String>,
    pub url: Option<String>,
    pub license: String,
    pub attribution: String,
    pub approved: bool,
    pub ready: Option<Ready>,
    /// The owner looked at the duplicate warning and wants it anyway.
    pub force: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "result")]
pub enum Added {
    Added { id: i64 },
    Duplicate { of: i64, why: &'static str },
}

/// Limits the owner can change. Stored in `app.db`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub disk_mb: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Limits { disk_mb: 4096 }
    }
}

/// One spelling per page: lower-case host, no tracking parameters, no fragment, no trailing slash.
pub fn canonical(link: &str) -> Option<String> {
    let mut u = url::Url::parse(link.trim()).ok()?;
    let host = u.host_str()?.trim_start_matches("www.").trim_start_matches("m.").to_string();
    u.set_host(Some(&host)).ok()?;
    u.set_fragment(None);
    let junk = |k: &str| {
        k.starts_with("utm_")
            || ["igsh", "igshid", "_r", "_t", "si", "feature", "share_id", "is_from_webapp", "sender_device", "fbclid", "gclid", "ref"]
                .contains(&k)
    };
    let keep: Vec<(String, String)> = u.query_pairs().filter(|(k, _)| !junk(k)).map(|(k, v)| (k.into(), v.into())).collect();
    u.set_query(None);
    if !keep.is_empty() {
        u.query_pairs_mut().extend_pairs(keep);
    }
    Some(u.to_string().replacen("http://", "https://", 1).trim_end_matches('/').to_string())
}

fn is_clip(kind: &str) -> bool {
    matches!(kind, "video" | "gif")
}

/// Looks for the same thing in the whole library, including what was rejected or deleted before.
/// Meme cards carry their words inside the picture. The title keeps them, line by line.
fn is_card(kind: &str, title: &str) -> bool {
    kind == "meme" && title.contains(" / ")
}

/// What an item says, inside the picture or as the caption that goes along.
fn says<'a>(kind: &str, title: &'a str, body: &'a str) -> &'a str {
    if is_card(kind, title) { title } else { body }
}

pub async fn duplicate(db: &Db, n: &New) -> Result<Option<(i64, &'static str)>> {
    let by = |sql: &'static str, v: Option<String>| async move {
        match v {
            Some(v) => sqlx::query_scalar::<_, i64>(sql).bind(v).fetch_optional(db).await,
            None => Ok(None),
        }
    };
    if let (Some(s), Some(k)) = (n.source_id, &n.source_key)
        && let Some(id) =
            sqlx::query_scalar("SELECT id FROM content WHERE source_id = ? AND source_key = ?").bind(s).bind(k).fetch_optional(db).await?
    {
        return Ok(Some((id, "the source already delivered it")));
    }
    if let Some(id) = by("SELECT id FROM content WHERE url = ? LIMIT 1", n.url.as_deref().and_then(canonical)).await? {
        return Ok(Some((id, "same link")));
    }
    let s = groups::defaults(db).await?;
    if let Some(r) = &n.ready {
        if let Some(id) = by("SELECT id FROM content WHERE sha256 = ? LIMIT 1", Some(r.sha256.clone())).await? {
            return Ok(Some((id, "identical file")));
        }
        let mine = dedupe::decode(&r.phash);
        let clip = is_clip(&n.kind);
        let limit = if clip { s.video_distance } else { s.image_distance };
        let new = says(&n.kind, &n.title, &n.body);
        let all: Vec<(i64, String, String, String, String)> =
            sqlx::query_as("SELECT id, kind, phash, title, body FROM content WHERE phash IS NOT NULL").fetch_all(db).await?;
        for (id, kind, p, title, body) in all.iter().filter(|x| is_clip(&x.1) == clip) {
            let Some(d) = dedupe::distance(&mine, &dedupe::decode(p)) else { continue };
            // Memes share a template, so a different caption makes a different meme.
            let old = says(kind, title, body);
            let captions = !new.is_empty() && !old.is_empty();
            let alike = captions && text::similarity(new, old) >= s.text_similarity;
            let cards = is_card(&n.kind, &n.title) && is_card(kind, title);
            if d <= limit && (!captions || alike || d <= 1 && !cards) {
                return Ok(Some((*id, "looks the same")));
            }
            if d <= limit * 2 && alike {
                return Ok(Some((*id, "same caption on nearly the same picture")));
            }
        }
    }
    if n.kind == "joke" {
        let all: Vec<(i64, String)> = sqlx::query_as("SELECT id, body FROM content WHERE kind = 'joke'").fetch_all(db).await?;
        if let Some((id, _)) = all.iter().find(|(_, b)| text::similarity(b, &n.body) >= s.text_similarity) {
            return Ok(Some((*id, "same joke in other words")));
        }
    }
    Ok(None)
}

pub fn path(w: &World, name: &str) -> PathBuf {
    // Names are made by `media::unique`. Anything else in the column must not lead out of the folder.
    w.files.join(std::path::Path::new(name).file_name().unwrap_or_default())
}

fn drop_files(w: &World, file: Option<&str>, thumb: Option<&str>) {
    for f in [file, thumb].into_iter().flatten() {
        std::fs::remove_file(path(w, f)).ok();
    }
}

pub async fn room_for(w: &World, bytes: u64) -> Result<()> {
    let limit: Limits = db::get(&w.core.db, "limits").await?;
    let files = w.files.clone();
    let (used, (free, total)) = tokio::task::spawn_blocking(move || (sys::folder_size(&files), sys::disk(&files))).await?;
    if used + bytes > limit.disk_mb << 20 {
        bail!("the media folder has reached its {} MB limit. Clean up the library or raise the limit", limit.disk_mb);
    }
    let reserve = sys::reserve(total);
    if free < bytes + reserve {
        bail!("this computer has less than {} MB of free space left", reserve >> 20);
    }
    Ok(())
}

pub async fn add(w: &World, n: New) -> Result<Added> {
    if !KINDS.contains(&n.kind.as_str()) {
        bail!("unknown kind of content");
    }
    if n.kind == "joke" && n.body.trim().is_empty() {
        bail!("a joke needs some text");
    }
    let files = n.ready.as_ref().map(|r| (r.file.clone(), r.thumb.clone()));
    let undo = || {
        if let Some((f, t)) = &files {
            drop_files(w, Some(f), t.as_deref());
        }
    };
    if !n.force
        && let Some((of, why)) = duplicate(&w.db, &n).await?
    {
        undo();
        return Ok(Added::Duplicate { of, why });
    }
    let r = n.ready.as_ref();
    let category = if humor::CATEGORIES.iter().any(|c| c.0 == n.category) { n.category.as_str() } else { "random" };
    let done = sqlx::query("INSERT INTO content(kind, title, body, category, source_id, source_key, url, license, attribution, file, thumb, mime, size, width, height, duration, sha256, phash, status, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(&n.kind)
        .bind(text::clean(&n.title, 200))
        .bind(text::clean(&n.body, 900))
        .bind(category)
        .bind(n.source_id)
        .bind(&n.source_key)
        .bind(n.url.as_deref().and_then(canonical))
        .bind(text::clean(&n.license, 80))
        .bind(text::clean(&n.attribution, 200))
        .bind(r.map(|r| &r.file))
        .bind(r.and_then(|r| r.thumb.as_ref()))
        .bind(r.map_or("text/plain", |r| r.mime))
        .bind(r.map_or(n.body.len() as i64, |r| r.size))
        .bind(r.map(|r| r.width))
        .bind(r.map(|r| r.height))
        .bind(r.and_then(|r| r.duration))
        .bind(r.map(|r| &r.sha256))
        .bind(r.map(|r| &r.phash))
        .bind(if n.approved { "approved" } else { "pending" })
        .bind(now())
        .execute(&w.db)
        .await;
    match done {
        Ok(d) => {
            w.core.hub.changed("content");
            Ok(Added::Added { id: d.last_insert_rowid() })
        }
        Err(e) => {
            undo();
            Err(e.into())
        }
    }
}

pub async fn get(db: &Db, id: i64) -> Result<Content> {
    match sqlx::query_as("SELECT * FROM content WHERE id = ? AND status <> 'deleted'").bind(id).fetch_optional(db).await? {
        Some(c) => Ok(c),
        None => bail!("that item is not in the library any more"),
    }
}

/// Deletes the files. Discovered items leave a marker behind, so the source cannot bring them back.
pub async fn remove(w: &World, id: i64) -> Result<()> {
    let c = get(&w.db, id).await?;
    if c.source_key.is_some() {
        sqlx::query("UPDATE content SET status = 'deleted', file = NULL, thumb = NULL, size = 0 WHERE id = ?")
            .bind(id)
            .execute(&w.db)
            .await?;
    } else {
        sqlx::query("DELETE FROM content WHERE id = ?").bind(id).execute(&w.db).await?;
    }
    sqlx::query("UPDATE schedule SET content_id = NULL WHERE content_id = ? AND status = 'pending' AND auto = 1")
        .bind(id)
        .execute(&w.db)
        .await?;
    sqlx::query("UPDATE schedule SET status = 'skipped', note = 'its content was deleted' WHERE content_id = ? AND status = 'pending'")
        .bind(id)
        .execute(&w.db)
        .await?;
    drop_files(w, c.file.as_deref(), c.thumb.as_deref());
    Ok(())
}

/// Which content kinds a planned post of this type may use.
pub fn kinds_for(slot: &str) -> &'static [&'static str] {
    match slot {
        "video" => &["video"],
        "picture" => &["picture", "meme"],
        "gif" => &["gif"],
        "joke" => &["joke"],
        _ => &["meme", "picture", "gif"],
    }
}

/// Auto reels are short joke clips. Animal films and vintage archive cuts stay in the library for hand-picked posts.
pub fn fits_reel(c: &Content) -> bool {
    if c.kind != "video" || matches!(c.category.as_str(), "animals" | "context" | "facts" | "technology") {
        return false;
    }
    c.duration.is_none_or(|d| (3.0..=75.0).contains(&d))
}

fn reel(c: &Content) -> bool {
    matches!(c.category.as_str(), "tiktok" | "reels")
}

/// Picks something this group has not seen, close to what it likes.
pub async fn pick(
    w: &World,
    group: i64,
    s: &GroupSettings,
    kinds: &[&str],
    category: Option<&str>,
) -> Result<Option<(Content, humor::Why)>> {
    let db = &w.db;
    let all: Vec<Content> = sqlx::query_as(
        "SELECT * FROM content c WHERE status = 'approved' AND (resend = 1 AND coalesce(last_sent, 0) < ?2 OR NOT EXISTS (SELECT 1 FROM sent x WHERE x.group_id = ?1 AND x.content_id = c.id))
         AND NOT EXISTS (SELECT 1 FROM schedule q WHERE q.group_id = ?1 AND q.content_id = c.id AND q.status IN ('pending', 'sending'))",
    )
    .bind(group)
    .bind(now() - 3 * tmb_brain::DAY)
    .fetch_all(db)
    .await?;
    let srcs: HashMap<i64, (bool, i64)> = sqlx::query_as::<_, (i64, bool, i64)>("SELECT id, enabled, priority FROM sources")
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|x| (x.0, (x.1, x.2)))
        .collect();
    let past: Vec<(String, Option<String>, String, String)> =
        sqlx::query_as("SELECT c.kind, c.phash, c.title, c.body FROM sent x JOIN content c ON c.id = x.content_id WHERE x.group_id = ? ORDER BY x.id DESC LIMIT 400")
            .bind(group)
            .fetch_all(db)
            .await?;
    let past: Vec<(bool, Vec<u64>, String)> =
        past.into_iter().map(|(k, p, t, b)| (is_clip(&k), dedupe::decode(&p.unwrap_or_default()), says(&k, &t, &b).to_string())).collect();
    let seen = |c: &Content| {
        let (clip, h) = (is_clip(&c.kind), dedupe::decode(c.phash.as_deref().unwrap_or("")));
        let limit = if clip { s.video_distance } else { s.image_distance };
        let now = says(&c.kind, &c.title, &c.body);
        past.iter().any(|(k, p, b)| {
            let alike = !b.is_empty() && !now.is_empty() && text::similarity(b, now) >= s.text_similarity;
            alike && c.kind == "joke"
                || *k == clip && dedupe::distance(p, &h).is_some_and(|d| d <= limit && (alike || b.is_empty() || now.is_empty()))
        })
    };
    let ok: Vec<Content> = all
        .into_iter()
        .filter(|c| kinds.contains(&c.kind.as_str()) && !s.blocked_categories.contains(&c.category))
        .filter(|c| category.is_none_or(|k| k == c.category))
        .filter(|c| c.source_id.is_none_or(|i| srcs.get(&i).is_none_or(|x| x.0) && (s.sources.is_empty() || s.sources.contains(&i))))
        .filter(|c| c.kind == "joke" || c.file.as_deref().is_some_and(|f| path(w, f).is_file()))
        .filter(|c| c.resend || !seen(c))
        .filter(|c| kinds != ["video"] || fits_reel(c))
        .collect();
    // Real TikTok and Reel jokes beat a short upload of something else, as long as any are left.
    let ok = if kinds == ["video"] && ok.iter().any(reel) { ok.into_iter().filter(reel).collect() } else { ok };
    let cats: Vec<String> = ok.iter().map(|c| c.category.clone()).collect::<HashSet<_>>().into_iter().collect();
    let weights = humor::weights(db, group, "category").await?;
    let mut rng = rand::rng();
    let Some((cat, why)) = humor::pick_category(&cats, &weights, &mut rng) else { return Ok(None) };
    let pool: Vec<(f64, Content)> = ok
        .into_iter()
        .filter(|c| c.category == cat)
        .map(|c| {
            let stars = [1.0, 0.3, 0.6, 1.0, 1.6, 2.4][c.rating.clamp(0, 5) as usize];
            let prio = c.source_id.and_then(|i| srcs.get(&i)).map_or(5, |x| x.1).clamp(1, 10) as f64 / 5.0;
            (stars * prio * if c.favorite { 1.8 } else { 1.0 }, c)
        })
        .collect();
    let mut r = rng.random_range(0.0..pool.iter().map(|x| x.0).sum::<f64>());
    let i = pool
        .iter()
        .position(|(v, _)| {
            r -= v;
            r <= 0.0
        })
        .unwrap_or(0);
    Ok(pool.into_iter().nth(i).map(|(_, c)| (c, why)))
}

/// The text that goes along: the caption or joke, then the credit the licence asks for.
pub fn wording(c: &Content) -> String {
    let body = if c.kind == "joke" { persona::casual(&c.body, 1) } else { c.body.trim().to_string() };
    [body.as_str(), c.attribution.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\n\n")
}

/// Sends a library item and remembers that this group has seen it.
pub async fn send(w: &World, to: To, c: &Content, origin: &str) -> Result<i64, Fail> {
    let words = wording(c);
    let file = c.file.as_deref().map(|f| path(w, f)).unwrap_or_default();
    let thumb = c.thumb.as_deref().map(|f| path(w, f));
    let f = File { id: c.tg_file_id.as_deref(), path: &file };
    let size = (c.width.unwrap_or(0), c.height.unwrap_or(0));
    let item = match c.kind.as_str() {
        "joke" => Item::Text(&words),
        "video" => Item::Video { file: f, caption: &words, thumb: thumb.as_deref(), size, seconds: c.duration.unwrap_or(0.0) },
        "gif" => Item::Gif { file: f, caption: &words, size, seconds: c.duration.unwrap_or(0.0) },
        _ => Item::Photo { file: f, caption: &words },
    };
    let sent = tokio::select! {
        _ = w.stop.cancelled() => return Err(Fail::Other("the bot was stopped".into())),
        r = w.link.send(to, item) => r,
    };
    if let Err(Fail::BadFile(_)) = &sent {
        sqlx::query("UPDATE content SET status = 'broken' WHERE id = ?").bind(c.id).execute(&w.db).await.ok();
    }
    let (tg, id) = sent?;
    let at = now();
    let keep = id.filter(|_| matches!(w.link, Link::Telegram(_)));
    let saved = async {
        sqlx::query("UPDATE content SET sends = sends + 1, last_sent = ?, tg_file_id = coalesce(?, tg_file_id) WHERE id = ?")
            .bind(at)
            .bind(keep)
            .bind(c.id)
            .execute(&w.db)
            .await?;
        w.brain
            .record(Sent {
                group: to.chat,
                tg_id: tg,
                at,
                kind: &c.kind,
                origin,
                text: if c.kind == "joke" { &words } else { says(&c.kind, &c.title, &c.body) },
                content_id: Some(c.id),
                reply_to: to.reply_to,
                category: &c.category,
                ..Default::default()
            })
            .await
    };
    // It is delivered. A database problem now must not make the caller send it again.
    match saved.await {
        Ok(id) => Ok(id),
        Err(e) => {
            tracing::error!("sent, but could not be recorded: {e}");
            Ok(0)
        }
    }
}

/// Default sources, rules and the original sticker set. Runs once per database.
pub async fn first_run(w: &World) -> Result<()> {
    if db::get::<bool>(&w.db, "prepared").await? {
        return Ok(());
    }
    sources::defaults(&w.db).await?;
    studio::starter_pack(w).await?;
    let rules = [
        (
            "Trust me bro",
            true,
            json!({"when": {"type": "text", "contains": "trust me bro"}, "then": [{"type": "reply"}], "probability": 60, "cooldown_min": 30}),
        ),
        (
            "Roblox gets a gaming sticker",
            w.mode == Mode::Demo,
            json!({"when": {"type": "keyword", "any": ["roblox"]}, "then": [{"type": "sticker", "emotion": "Gaming"}], "probability": 40, "cooldown_min": 120}),
        ),
        (
            "Wake up a dead chat",
            w.mode == Mode::Demo,
            json!({"when": {"type": "inactive", "hours": 6.0}, "then": [{"type": "meme", "category": null}], "window": {"from": "11:00", "to": "23:00"}, "cooldown_min": 720}),
        ),
        (
            "Midnight makes it sleepy",
            w.mode == Mode::Demo,
            json!({"when": {"type": "time", "at": "00:00"}, "then": [{"type": "mood", "mood": "sleepy", "hours": 8}]}),
        ),
    ];
    for (i, (name, on, spec)) in rules.iter().enumerate() {
        serde_json::from_value::<tmb_brain::rules::Spec>(spec.clone())?;
        sqlx::query("INSERT INTO rules(name, enabled, position, spec, created_at) VALUES (?,?,?,?,?)")
            .bind(name)
            .bind(on)
            .bind(i as i64)
            .bind(spec.to_string())
            .bind(now())
            .execute(&w.db)
            .await?;
    }
    if w.mode == Mode::Demo {
        demo::fill(w).await?;
    }
    db::put(&w.db, "prepared", &true).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_same_frog_with_other_words_is_another_meme() {
        let db = tmb_brain::db::memory().await.unwrap();
        for (i, (kind, title)) in [("meme", "one more game / said the man at 4am"), ("picture", "cat on a fence")].into_iter().enumerate() {
            sqlx::query("INSERT INTO content(kind, title, body, category, status, sha256, phash, created_at) VALUES (?, ?, '', 'random', 'approved', ?, ?, 1)")
                .bind(kind)
                .bind(title)
                .bind(format!("file {i}"))
                .bind(dedupe::encode(&[[0u64, u64::MAX][i]]))
                .execute(&db)
                .await
                .unwrap();
        }
        let find = async |kind: &str, title: &str, hash: u64| {
            let ready = Ready { sha256: "new".into(), phash: dedupe::encode(&[hash]), ..Default::default() };
            duplicate(&db, &New { kind: kind.into(), title: title.into(), ready: Some(ready), ..Default::default() })
                .await
                .unwrap()
                .map(|x| x.0)
        };
        assert_eq!(find("meme", "fixing one bug / meeting his eleven cousins", 0).await, None, "same card, other words");
        assert_eq!(find("meme", "one more game / said the man at 4 am", 0b111).await, Some(1), "same words, saved again");
        assert_eq!(find("meme", "funny frog", 0b111).await, Some(1), "an upload that looks like the card");
        assert_eq!(find("picture", "another name", u64::MAX - 7).await, Some(2), "the same photo under another name");
        assert_eq!(find("picture", "another name", 0xffff).await, None, "another photo");
    }

    #[test]
    fn auto_reels_are_short_joke_clips() {
        let clip = |kind: &str, category: &str, duration: Option<f64>| Content {
            kind: kind.into(),
            category: category.into(),
            duration,
            ..Default::default()
        };
        assert!(fits_reel(&clip("video", "tiktok", Some(12.0))));
        assert!(fits_reel(&clip("video", "reels", Some(28.0))));
        assert!(fits_reel(&clip("video", "absurd", Some(4.0))));
        assert!(!fits_reel(&clip("video", "animals", Some(18.0))), "a cat film is not a reel");
        assert!(!fits_reel(&clip("video", "context", Some(16.0))), "a vintage cut is not a reel");
        assert!(!fits_reel(&clip("video", "tiktok", Some(120.0))), "too long for a reel");
        assert!(!fits_reel(&clip("picture", "tiktok", None)));
        assert!(reel(&clip("video", "tiktok", Some(9.0))) && !reel(&clip("video", "absurd", Some(9.0))));
    }
}
