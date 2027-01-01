//! Sticker Studio, media library, sources, imports and storage.
use super::bot::ready;
use super::*;
use crate::library::{self, Added, Content, Limits, New};
use crate::link::To;
use crate::media::{self, Temp};
use crate::world::World;
use crate::{now, sources, studio, sys};
use anyhow::{Context, Result, bail};
use axum::extract::multipart::Field;
use axum::extract::{Multipart, Path, Query};
use axum::routing::{delete, patch};
use std::io::Read;
use tmb_brain::stickers::{self, Associations, COLLECTIONS, Sticker};
use tmb_brain::{DAY, db, humor, text};
use tokio::io::AsyncWriteExt;

pub fn routes() -> Router<Arc<App>> {
    let big = DefaultBodyLimit::max(media::MAX_INPUT as usize + (4 << 20));
    Router::new()
        .route("/api/stickers", get(list_stickers).patch(edit_stickers))
        .route("/api/stickers/upload", post(upload_stickers).layer(DefaultBodyLimit::max(60 << 20)))
        .route("/api/stickers/import", post(import_pack))
        .route("/api/stickers/order", post(order_stickers))
        .route("/api/stickers/delete", post(delete_stickers))
        .route("/api/stickers/associations", get(associations).put(set_associations))
        .route("/api/stickers/{id}/file", get(sticker_file))
        .route("/api/stickers/{id}/history", get(sticker_history))
        .route("/api/packs/{id}", delete(delete_pack))
        .route("/api/content", get(list).patch(edit))
        .route("/api/content/upload", post(upload).layer(big))
        .route("/api/content/joke", post(joke))
        .route("/api/content/link", post(link))
        .route("/api/content/delete", post(remove))
        .route("/api/content/{id}", get(detail))
        .route("/api/content/{id}/file", get(item_file))
        .route("/api/content/{id}/thumb", get(thumb))
        .route("/api/content/{id}/send", post(send))
        .route("/api/content/{id}/schedule", post(schedule))
        .route("/api/storage", get(storage))
        .route("/api/storage/cleanup", post(cleanup))
        .route("/api/sources", get(list_sources).post(add_source))
        .route("/api/sources/{id}", patch(edit_source).delete(delete_source))
        .route("/api/sources/{id}/test", post(test_source))
        .route("/api/sources/{id}/refresh", post(refresh_source))
        .route("/api/imports/{id}/retry", post(retry))
        .route("/api/imports/{id}", delete(drop_import))
        .route("/api/imports", delete(clear_imports))
}

// ------------------------------------------------------------ stickers

fn sticker(s: &Sticker) -> Value {
    let mut v = json!(s);
    if let Some(o) = v.as_object_mut() {
        o.remove("file");
        o.remove("tg_file_id");
    }
    v
}

async fn list_stickers(State(app): S) -> R {
    let w = app.world();
    let all: Vec<Sticker> = sqlx::query_as("SELECT * FROM stickers ORDER BY position, id").fetch_all(&w.db).await?;
    let packs: Vec<(i64, String, String, i64)> =
        sqlx::query_as("SELECT id, name, title, added_at FROM packs ORDER BY title").fetch_all(&w.db).await?;
    Ok(Json(json!({
        "stickers": all.iter().map(sticker).collect::<Vec<_>>(), "collections": COLLECTIONS, "associations": stickers::associations(&w.db).await?,
        "packs": packs.iter().map(|p| json!({"id": p.0, "name": p.1, "title": p.2, "added_at": p.3})).collect::<Vec<_>>(),
    })))
}

async fn small(f: Field<'_>, max: usize) -> Result<Vec<u8>> {
    let b = f.bytes().await.map_err(|e| anyhow!("the upload was interrupted: {}", e.body_text()))?;
    if b.len() > max {
        bail!("this file is larger than {} MB", max >> 20);
    }
    Ok(b.to_vec())
}

async fn upload_stickers(State(app): S, mut form: Multipart) -> R {
    let w = app.world();
    let (mut emoji, mut coll) = (String::new(), None);
    let mut out = vec![];
    while let Some(f) = form.next_field().await.map_err(|e| anyhow!("{}", e.body_text()))? {
        match f.name().unwrap_or("") {
            "emoji" => emoji = text::clean(&f.text().await.unwrap_or_default(), 16),
            "collection" => coll = Some(f.text().await.unwrap_or_default()).filter(|c| COLLECTIONS.contains(&c.as_str())),
            _ => {
                let name = text::clean(f.file_name().unwrap_or("sticker"), 80);
                let r = match small(f, 20 << 20).await {
                    Ok(b) => studio::upload(&w, &name, b, &emoji, coll.as_deref()).await,
                    Err(e) => Err(e),
                };
                out.push(match r {
                    Ok(id) => json!({"file": name, "id": id}),
                    Err(e) => json!({"file": name, "error": format!("{e:#}")}),
                });
            }
        }
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct LinkReq {
    link: String,
    #[serde(default)]
    category: String,
    /// The owner says they may share this.
    #[serde(default)]
    allowed: bool,
}
async fn import_pack(State(app): S, Json(l): Json<LinkReq>) -> R {
    Ok(Json(studio::import_pack(&app.world(), &l.link).await?))
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct StickerSet {
    name: Option<String>,
    emoji: Option<String>,
    collection: Option<String>,
    emotions: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    add_tags: Vec<String>,
    groups: Option<Vec<i64>>,
    weight: Option<f64>,
    cooldown_min: Option<i64>,
    enabled: Option<bool>,
    favorite: Option<bool>,
}
#[derive(Deserialize)]
struct Many<T> {
    ids: Vec<i64>,
    set: T,
}
async fn edit_stickers(State(app): S, Json(m): Json<Many<StickerSet>>) -> R {
    let w = app.world();
    let p = m.set;
    if p.collection.as_deref().is_some_and(|c| !COLLECTIONS.contains(&c)) {
        return Err(anyhow!("unknown collection").into());
    }
    let tidy = |v: Vec<String>| {
        let mut out: Vec<String> = vec![];
        for t in v.iter().map(|t| text::clean(t, 30).to_lowercase()).filter(|t| !t.is_empty()) {
            if !out.contains(&t) && out.len() < 20 {
                out.push(t);
            }
        }
        out
    };
    for id in &m.ids {
        let s = studio::get(&w, *id).await?;
        let mut tags = p.tags.clone().unwrap_or(s.tags);
        tags.extend(p.add_tags.clone());
        let emotions: Vec<String> =
            p.emotions.clone().unwrap_or(s.emotions).into_iter().filter(|e| COLLECTIONS.contains(&e.as_str())).collect();
        sqlx::query("UPDATE stickers SET name = ?, emoji = ?, collection = ?, emotions = ?, tags = ?, groups = ?, weight = ?, cooldown_min = ?, enabled = ?, favorite = ? WHERE id = ?")
            .bind(p.name.as_ref().map(|n| text::clean(n, 60)).filter(|n| !n.is_empty()).unwrap_or(s.name))
            .bind(p.emoji.as_ref().map(|n| text::clean(n, 16)).unwrap_or(s.emoji))
            .bind(p.collection.clone().unwrap_or(s.collection))
            .bind(json!(emotions).to_string())
            .bind(json!(tidy(tags)).to_string())
            .bind(json!(p.groups.clone().unwrap_or(s.groups)).to_string())
            .bind(p.weight.unwrap_or(s.weight).clamp(0.0, 10.0))
            .bind(p.cooldown_min.unwrap_or(s.cooldown_min).clamp(0, 60 * 24 * 30))
            .bind(p.enabled.unwrap_or(s.enabled))
            .bind(p.favorite.unwrap_or(s.favorite))
            .bind(id)
            .execute(&w.db)
            .await?;
    }
    w.core.hub.changed("stickers");
    ok()
}

#[derive(Deserialize)]
struct Ids {
    ids: Vec<i64>,
}
async fn order_stickers(State(app): S, Json(o): Json<Ids>) -> R {
    let w = app.world();
    let mut tx = w.db.begin().await?;
    for (i, id) in o.ids.iter().enumerate() {
        sqlx::query("UPDATE stickers SET position = ? WHERE id = ?").bind(i as i64).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    w.core.hub.changed("stickers");
    ok()
}
async fn drop_sticker(w: &World, id: i64) -> Result<()> {
    let s = studio::get(w, id).await?;
    sqlx::query("DELETE FROM stickers WHERE id = ?").bind(id).execute(&w.db).await?;
    std::fs::remove_file(library::path(w, &s.file)).ok();
    Ok(())
}
async fn delete_stickers(State(app): S, _: Sure, Json(o): Json<Ids>) -> R {
    let w = app.world();
    for id in &o.ids {
        drop_sticker(&w, *id).await?;
    }
    w.core.hub.changed("stickers");
    ok()
}
async fn delete_pack(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM stickers WHERE pack_id = ?").bind(id).fetch_all(&w.db).await?;
    for s in ids {
        drop_sticker(&w, s).await?;
    }
    sqlx::query("DELETE FROM packs WHERE id = ?").bind(id).execute(&w.db).await?;
    w.core.hub.changed("stickers");
    ok()
}

async fn associations(State(app): S) -> R {
    Ok(Json(
        json!({"associations": stickers::associations(&app.world().db).await?, "factory": stickers::default_associations(), "emotions": COLLECTIONS}),
    ))
}
async fn set_associations(State(app): S, Json(a): Json<Associations>) -> R {
    let w = app.world();
    let a: Associations =
        a.into_iter().map(|(k, v)| (k, v.into_iter().filter(|e| COLLECTIONS.contains(&e.as_str())).take(8).collect())).collect();
    db::put(&w.db, "sticker_associations", &a).await?;
    w.core.hub.changed("stickers");
    ok()
}

/// Pictures and clips as they are. Animations are unpacked here, after the check, so the page never opens an archive.
async fn sticker_file(State(app): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    let w = app.world();
    let s = studio::get(&w, id).await?;
    let p = library::path(&w, &s.file);
    if s.format != "tgs" {
        return file(p, req).await;
    }
    let b = tokio::fs::read(p).await.map_err(|_| missing("This file"))?;
    studio::read_tgs(&b)?;
    let mut raw = String::new();
    flate2::read::GzDecoder::new(&b[..]).take(4 << 20).read_to_string(&mut raw)?;
    Ok(([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "private, max-age=86400")], raw).into_response())
}
async fn sticker_history(State(app): S, Path(id): Path<i64>) -> R {
    let rows: Vec<(i64, String, String, f64)> = sqlx::query_as("SELECT x.at, g.title, x.origin, x.score FROM sent x JOIN groups g ON g.id = x.group_id WHERE g.kind <> 'private' AND x.sticker_id = ? ORDER BY x.at DESC LIMIT 50").bind(id).fetch_all(&app.world().db).await?;
    Ok(Json(json!(rows.iter().map(|r| json!({"at": r.0, "group": r.1, "origin": r.2, "score": r.3})).collect::<Vec<_>>())))
}

// ------------------------------------------------------------ library

#[derive(Deserialize)]
struct Find {
    q: Option<String>,
    kind: Option<String>,
    status: Option<String>,
    category: Option<String>,
    source: Option<i64>,
    favorite: Option<bool>,
    sort: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

fn item(c: &Content) -> Value {
    let mut v = json!(c);
    (v["has_file"], v["has_thumb"]) = (json!(c.file.is_some()), json!(c.thumb.is_some()));
    v
}

async fn list(State(app): S, Query(f): Query<Find>) -> R {
    let w = app.world();
    let some = |s: &Option<String>| s.clone().filter(|x| !x.is_empty());
    let order = match f.sort.as_deref() {
        Some("oldest") => "created_at, id",
        Some("sent") => "sends DESC, id DESC",
        Some("rating") => "rating DESC, favorite DESC, id DESC",
        Some("size") => "size DESC",
        Some("recent") => "last_sent IS NULL, last_sent DESC",
        _ => "created_at DESC, id DESC",
    };
    let cond = "status <> 'deleted' AND (?1 IS NULL OR instr(lower(title || ' ' || body || ' ' || attribution), lower(?1))) AND (?2 IS NULL OR kind = ?2) AND (?3 IS NULL OR status = ?3)
        AND (?4 IS NULL OR category = ?4) AND (?5 IS NULL OR source_id = ?5) AND (?6 = 0 OR favorite = 1)";
    let rows: Vec<Content> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT * FROM content WHERE {cond} ORDER BY {order} LIMIT ?7 OFFSET ?8")))
            .bind(some(&f.q))
            .bind(some(&f.kind))
            .bind(some(&f.status))
            .bind(some(&f.category))
            .bind(f.source)
            .bind(f.favorite.unwrap_or(false))
            .bind(f.limit.unwrap_or(60).clamp(1, 200))
            .bind(f.offset.unwrap_or(0).max(0))
            .fetch_all(&w.db)
            .await?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM content WHERE {cond}")))
        .bind(some(&f.q))
        .bind(some(&f.kind))
        .bind(some(&f.status))
        .bind(some(&f.category))
        .bind(f.source)
        .bind(f.favorite.unwrap_or(false))
        .fetch_one(&w.db)
        .await?;
    let counts: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT kind, status, count(*) FROM content WHERE status <> 'deleted' GROUP BY kind, status")
            .fetch_all(&w.db)
            .await?;
    Ok(Json(
        json!({"items": rows.iter().map(item).collect::<Vec<_>>(), "total": total, "counts": counts.iter().map(|c| json!({"kind": c.0, "status": c.1, "n": c.2})).collect::<Vec<_>>(), "categories": humor::CATEGORIES.iter().map(|c| json!({"key": c.0, "label": c.1})).collect::<Vec<_>>()}),
    ))
}

async fn detail(State(app): S, Path(id): Path<i64>) -> R {
    let w = app.world();
    let c = library::get(&w.db, id).await?;
    let sent: Vec<(i64, i64, String, String, f64)> = sqlx::query_as("SELECT x.at, x.group_id, g.title, x.origin, x.score FROM sent x JOIN groups g ON g.id = x.group_id WHERE g.kind <> 'private' AND x.content_id = ? ORDER BY x.at DESC LIMIT 60").bind(id).fetch_all(&w.db).await?;
    let source: Option<String> =
        sqlx::query_scalar("SELECT name FROM sources WHERE id = ?").bind(c.source_id).fetch_optional(&w.db).await?;
    let mut v = item(&c);
    v["source"] = json!(source);
    v["history"] =
        json!(sent.iter().map(|s| json!({"at": s.0, "group_id": s.1, "group": s.2, "origin": s.3, "score": s.4})).collect::<Vec<_>>());
    Ok(Json(v))
}

/// Writes an upload to disk piece by piece, so a large video never sits in memory.
async fn to_disk(app: &App, mut f: Field<'_>) -> Result<Temp> {
    let t = app.core.media.temp("in");
    let mut out = tokio::fs::File::create(&t.0).await?;
    let mut size = 0;
    while let Some(c) = f.chunk().await.map_err(|e| anyhow!("the upload was interrupted: {}", e.body_text()))? {
        size += c.len() as u64;
        if size > media::MAX_INPUT {
            bail!("this file is larger than {} MB", media::MAX_INPUT >> 20);
        }
        out.write_all(&c).await?;
    }
    out.flush().await?;
    if size == 0 {
        bail!("this file is empty");
    }
    Ok(t)
}

async fn upload(State(app): S, mut form: Multipart) -> R {
    let w = app.world();
    let (mut category, mut force) = (String::new(), false);
    let mut out = vec![];
    while let Some(f) = form.next_field().await.map_err(|e| anyhow!("{}", e.body_text()))? {
        match f.name().unwrap_or("") {
            "category" => category = f.text().await.unwrap_or_default(),
            "force" => force = f.text().await.unwrap_or_default() == "true",
            _ => {
                let name = text::clean(f.file_name().unwrap_or("file"), 120);
                let r: Result<Added> = async {
                    let t = to_disk(&app, f).await?;
                    let kind = match media::sniff_file(&t.0).await? {
                        media::Sniffed::Gif => "gif",
                        k if k.is_image() => "picture",
                        k if k.is_clip() => "video",
                        _ => bail!("use a picture, GIF or video"),
                    };
                    library::room_for(&w, std::fs::metadata(&t.0)?.len()).await?;
                    let ready = sources::convert(&w, &t.0, kind).await?;
                    // Marked as a meme when the owner files it under a meme category; both go out as photos.
                    let title = name.rsplit_once('.').map_or(name.as_str(), |x| x.0).replace(['_', '-'], " ");
                    library::add(
                        &w,
                        New {
                            kind: kind.into(),
                            title,
                            category: category.clone(),
                            license: "uploaded by you".into(),
                            approved: true,
                            ready: Some(ready),
                            force,
                            ..Default::default()
                        },
                    )
                    .await
                }
                .await;
                out.push(match r {
                    Ok(a) => {
                        let mut v = json!(a);
                        v["file"] = json!(name);
                        v
                    }
                    Err(e) => json!({"file": name, "result": "failed", "error": Oops::from(e).1}),
                });
            }
        }
    }
    if out.is_empty() {
        return Err(anyhow!("choose a file first").into());
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct Joke {
    text: String,
    #[serde(default)]
    category: String,
}
async fn joke(State(app): S, Json(j): Json<Joke>) -> R {
    let a = library::add(
        &app.world(),
        New {
            kind: "joke".into(),
            body: j.text,
            category: j.category,
            license: "written by you".into(),
            approved: true,
            ..Default::default()
        },
    )
    .await?;
    Ok(Json(json!(a)))
}

async fn link(State(app): S, Json(l): Json<LinkReq>) -> R {
    if !l.allowed {
        return Err(anyhow!("confirm that you made this post or have permission to share it").into());
    }
    let w = app.world();
    let mut links = sources::parse_links(&l.link);
    if links.is_empty() {
        links.push(l.link.clone());
    }
    if links.len() > 30 {
        return Err(anyhow!("paste at most 30 links at a time").into());
    }
    let mut ids = vec![];
    for link in &links {
        ids.push(sources::queue_link(&w, link, &l.category).await?);
    }
    for id in ids.iter().copied() {
        let w2 = w.clone();
        w.tasks.spawn(async move {
            if let Err(e) = sources::run_import(&w2, id).await {
                w2.log(Level::Error, "MEDIA", None, format!("An import failed: {e:#}"), Value::Null).await;
            }
        });
    }
    Ok(Json(json!({"import": ids[0], "imports": ids})))
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ContentSet {
    status: Option<String>,
    kind: Option<String>,
    title: Option<String>,
    body: Option<String>,
    category: Option<String>,
    favorite: Option<bool>,
    rating: Option<i64>,
    resend: Option<bool>,
}
async fn edit(State(app): S, Json(m): Json<Many<ContentSet>>) -> R {
    let w = app.world();
    let p = m.set;
    if p.status.as_deref().is_some_and(|s| !["pending", "approved", "rejected", "blacklisted"].contains(&s))
        || p.category.as_deref().is_some_and(|c| !humor::CATEGORIES.iter().any(|x| x.0 == c))
    {
        return Err(anyhow!("unknown status or category").into());
    }
    for id in &m.ids {
        let c = library::get(&w.db, *id).await?;
        // Pictures and memes go out the same way, so the owner may sort them. Other kinds are what they are.
        let kind = p
            .kind
            .clone()
            .filter(|k| ["picture", "meme"].contains(&k.as_str()) && ["picture", "meme"].contains(&c.kind.as_str()))
            .unwrap_or(c.kind.clone());
        let body = p.body.as_ref().map(|b| text::clean(b, 900)).unwrap_or(c.body);
        if c.kind == "joke" && body.is_empty() {
            return Err(anyhow!("a joke needs some text").into());
        }
        sqlx::query(
            "UPDATE content SET status = ?, kind = ?, title = ?, body = ?, category = ?, favorite = ?, rating = ?, resend = ? WHERE id = ?",
        )
        .bind(p.status.as_ref().unwrap_or(&c.status))
        .bind(kind)
        .bind(p.title.as_ref().map(|t| text::clean(t, 200)).unwrap_or(c.title))
        .bind(body)
        .bind(p.category.as_ref().unwrap_or(&c.category))
        .bind(p.favorite.unwrap_or(c.favorite))
        .bind(p.rating.unwrap_or(c.rating).clamp(0, 5))
        .bind(p.resend.unwrap_or(c.resend))
        .bind(id)
        .execute(&w.db)
        .await?;
        if p.status.as_deref().is_some_and(|s| s != "approved") {
            sqlx::query("UPDATE schedule SET content_id = NULL WHERE content_id = ? AND status = 'pending' AND auto = 1")
                .bind(id)
                .execute(&w.db)
                .await?;
        }
    }
    w.core.hub.changed("content");
    ok()
}
async fn remove(State(app): S, _: Sure, Json(o): Json<Ids>) -> R {
    let w = app.world();
    for id in &o.ids {
        library::remove(&w, *id).await?;
    }
    w.core.hub.changed("content");
    w.core.hub.changed("schedule");
    ok()
}

async fn item_file(State(app): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    let w = app.world();
    let c = library::get(&w.db, id).await?;
    file(library::path(&w, &c.file.ok_or_else(|| missing("This file"))?), req).await
}
async fn thumb(State(app): S, Path(id): Path<i64>, req: Request) -> R<Response> {
    let w = app.world();
    let c = library::get(&w.db, id).await?;
    let f = c.thumb.or(c.file.filter(|_| c.mime.starts_with("image/"))).ok_or_else(|| missing("A preview"))?;
    file(library::path(&w, &f), req).await
}

#[derive(Deserialize)]
struct SendReq {
    groups: Vec<i64>,
}
async fn send(State(app): S, _: Sure, Path(id): Path<i64>, Json(r): Json<SendReq>) -> R {
    let w = app.world();
    let c = library::get(&w.db, id).await?;
    if c.status != "approved" {
        return Err(anyhow!("approve this item before sending it").into());
    }
    let mut out = vec![];
    for g in r.groups.iter().take(50) {
        let r: Result<()> = async {
            ready(&w, *g).await?;
            if let Err(f) = library::send(&w, To::chat(*g), &c, "manual").await {
                w.failed(*g, "this item", &f).await;
                bail!("{f}");
            }
            Ok(())
        }
        .await;
        out.push(json!({"group": g, "error": r.err().map(|e| Oops::from(e).1)}));
    }
    w.core.hub.changed("content");
    w.core.hub.changed("overview");
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct PlanReq {
    groups: Vec<i64>,
    at: i64,
}
async fn schedule(State(app): S, Path(id): Path<i64>, Json(p): Json<PlanReq>) -> R {
    let w = app.world();
    let c = library::get(&w.db, id).await?;
    if c.status != "approved" {
        return Err(anyhow!("approve this item before planning it").into());
    }
    let mut notes = vec![];
    for g in &p.groups {
        notes.extend(super::plan::add_slot(&w, *g, "content", p.at, Some(id), "").await?);
    }
    Ok(Json(json!({"warnings": notes})))
}

// ------------------------------------------------------------ storage

async fn storage(State(app): S) -> R {
    let w = app.world();
    let limits: Limits = db::get(&app.core.db, "limits").await?;
    let kinds: Vec<(String, i64, i64)> =
        sqlx::query_as("SELECT kind, count(*), coalesce(sum(size), 0) FROM content WHERE status <> 'deleted' GROUP BY kind")
            .fetch_all(&w.db)
            .await?;
    let (files, data) = (w.files.clone(), app.core.cfg.data.clone());
    let (used, all, free) =
        tokio::task::spawn_blocking(move || (sys::folder_size(&files), sys::folder_size(&data), sys::disk(&data).0)).await?;
    let (old, bad): (i64, i64) = sqlx::query_as("SELECT coalesce(sum(CASE WHEN last_sent < ? AND favorite = 0 AND resend = 0 AND file IS NOT NULL THEN size END), 0), coalesce(sum(CASE WHEN status IN ('rejected', 'blacklisted', 'broken') THEN size END), 0) FROM content").bind(now() - 30 * DAY).fetch_one(&w.db).await?;
    Ok(Json(
        json!({"media": used, "data": all, "free": free, "limit_mb": limits.disk_mb, "kinds": kinds.iter().map(|k| json!({"kind": k.0, "items": k.1, "size": k.2})).collect::<Vec<_>>(), "sent_long_ago": old, "rejected": bad}),
    ))
}
#[derive(Deserialize)]
struct Clean {
    /// `sent` removes files delivered more than 30 days ago, `rejected` those the owner turned down or that broke, `orphans` files nothing refers to.
    what: String,
}
async fn cleanup(State(app): S, _: Sure, Json(c): Json<Clean>) -> R {
    let w = app.world();
    let files = w.files.clone();
    let before = tokio::task::spawn_blocking(move || sys::folder_size(&files)).await?;
    let ids: Vec<i64> =
        match c.what.as_str() {
            "sent" => sqlx::query_scalar(
                "SELECT id FROM content WHERE last_sent < ? AND favorite = 0 AND resend = 0 AND file IS NOT NULL AND status <> 'deleted'",
            )
            .bind(now() - 30 * DAY)
            .fetch_all(&w.db)
            .await?,
            "rejected" => {
                sqlx::query_scalar("SELECT id FROM content WHERE status IN ('rejected', 'blacklisted', 'broken') AND file IS NOT NULL")
                    .fetch_all(&w.db)
                    .await?
            }
            "orphans" => vec![],
            _ => return Err(anyhow!("choose what to clean up").into()),
        };
    for id in ids {
        // The row stays without its files, so duplicates are still recognized.
        let (f, t): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT file, thumb FROM content WHERE id = ?").bind(id).fetch_one(&w.db).await?;
        sqlx::query("UPDATE content SET status = CASE WHEN status = 'approved' THEN 'deleted' ELSE status END, file = NULL, thumb = NULL, size = 0 WHERE id = ?").bind(id).execute(&w.db).await?;
        for x in [f, t].into_iter().flatten() {
            std::fs::remove_file(library::path(&w, &x)).ok();
        }
    }
    if c.what == "orphans" {
        let known: std::collections::HashSet<String> = sqlx::query_scalar("SELECT file FROM content WHERE file IS NOT NULL UNION SELECT thumb FROM content WHERE thumb IS NOT NULL UNION SELECT file FROM stickers UNION SELECT photo FROM groups WHERE photo IS NOT NULL").fetch_all(&w.db).await?.into_iter().collect();
        for f in std::fs::read_dir(&w.files).context("the media folder cannot be read")?.flatten() {
            let fresh =
                f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|a| a < Duration::from_secs(3600));
            if !fresh && !known.contains(f.file_name().to_string_lossy().as_ref()) {
                std::fs::remove_file(f.path()).ok();
            }
        }
    }
    let files = w.files.clone();
    let after = tokio::task::spawn_blocking(move || sys::folder_size(&files)).await?;
    let freed = before.saturating_sub(after);
    w.log(Level::Info, "MEDIA", None, format!("Cleaned up {:.1} MB", freed as f64 / 1048576.0), Value::Null).await;
    w.core.hub.changed("content");
    Ok(Json(json!({"freed": freed})))
}

// ------------------------------------------------------------ sources

fn health(s: &sources::Source) -> &'static str {
    let k = sources::kind(&s.kind);
    match () {
        _ if !s.enabled => "off",
        _ if k.is_some_and(|k| k.key_url.is_some()) && s.key_enc.is_none() => "needs_key",
        _ if s.last_error.is_some() => "error",
        _ if s.last_ok.is_some() => "ok",
        _ if s.kind == "link" => "manual",
        _ => "untested",
    }
}
async fn list_sources(State(app): S) -> R {
    let w = app.world();
    let stock: Vec<(i64, i64, i64)> = sqlx::query_as("SELECT source_id, coalesce(sum(status = 'approved' AND sends = 0), 0), coalesce(sum(status = 'pending'), 0) FROM content WHERE source_id IS NOT NULL GROUP BY source_id").fetch_all(&w.db).await?;
    let all = sources::list(&w.db).await?;
    let list: Vec<Value> = all
        .iter()
        .map(|s| {
            let mut v = json!(s);
            let n = stock.iter().find(|x| x.0 == s.id).map_or((0, 0), |x| (x.1, x.2));
            (v["health"], v["stock"], v["waiting"]) = (json!(health(s)), json!(n.0), json!(n.1));
            v
        })
        .collect();
    let imports: Vec<(i64, Option<i64>, String, String, Option<String>, Option<i64>, i64, i64)> =
        sqlx::query_as("SELECT id, source_id, url, status, error, content_id, attempts, at FROM imports ORDER BY id DESC LIMIT 60")
            .fetch_all(&w.db)
            .await?;
    Ok(Json(json!({
        "sources": list, "kinds": sources::KINDS, "categories": humor::CATEGORIES.iter().map(|c| json!({"key": c.0, "label": c.1})).collect::<Vec<_>>(),
        "imports": imports.iter().map(|i| json!({"id": i.0, "source": i.1, "url": i.2, "status": i.3, "error": i.4, "content": i.5, "attempts": i.6, "at": i.7})).collect::<Vec<_>>(),
        "tools": {"ffmpeg": app.core.media.ffmpeg.is_some(), "ytdlp": app.core.media.ytdlp.is_some()}, "automatic": w.mode == crate::world::Mode::Production,
    })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SourceReq {
    kind: String,
    name: Option<String>,
    config: Option<Value>,
    key: Option<String>,
    enabled: Option<bool>,
    auto_approve: Option<bool>,
    priority: Option<i64>,
    category: Option<String>,
    refresh_minutes: Option<i64>,
}
async fn write_source(app: &App, w: &World, id: i64, p: SourceReq) -> Result<()> {
    let s = sources::get(&w.db, id).await?;
    let k = sources::kind(&s.kind).ok_or_else(|| anyhow!("unknown kind of source"))?;
    let mut cfg = s.config.clone();
    if let Some(Value::Object(new)) = p.config {
        let known: Value = serde_json::from_str(k.config)?;
        for (f, v) in new {
            // Same field, same type as in the catalogue.
            let fits = known.get(&f).is_some_and(|d| std::mem::discriminant(d) == std::mem::discriminant(&v));
            if !fits {
                bail!("{f} does not fit this source");
            }
            cfg[f] = v;
        }
    }
    if s.kind == "rss" && cfg["url"].as_str().is_some_and(|u| !u.is_empty()) {
        app.core.net.check(cfg["url"].as_str().unwrap_or(""))?;
    }
    if s.kind == "link" {
        let raw = cfg["links"].as_str().unwrap_or("");
        let links = sources::parse_links(raw);
        if !raw.trim().is_empty() && links.is_empty() {
            bail!("paste https links to public TikTok or Instagram posts, one per line");
        }
        for u in &links {
            app.core.net.check(u)?;
        }
        cfg["links"] = json!(links.join("\n"));
    }
    if s.kind == "folder" && cfg["path"].as_str().is_some_and(|p| !p.is_empty() && !std::path::Path::new(p).is_dir()) {
        bail!("that folder does not exist on this computer");
    }
    let (key, hint) = match p.key.as_deref().map(str::trim) {
        Some("") => (None, String::new()),
        Some(k) => (Some(app.core.ai.vault.seal(k)?), tmb_brain::secrets::mask(k)),
        None => (s.key_enc, s.key_hint),
    };
    let cat = p.category.filter(|c| humor::CATEGORIES.iter().any(|x| x.0 == c)).unwrap_or(s.category);
    let every = match p.refresh_minutes {
        Some(0) => 0,
        Some(m) => m.clamp(30, 60 * 24 * 14),
        None => s.refresh_minutes,
    };
    sqlx::query("UPDATE sources SET name = ?, config = ?, key_enc = ?, key_hint = ?, enabled = ?, auto_approve = ?, priority = ?, category = ?, refresh_minutes = ? WHERE id = ?")
        .bind(p.name.map(|n| text::clean(&n, 60)).filter(|n| !n.is_empty()).unwrap_or(s.name)).bind(cfg.to_string()).bind(key).bind(hint).bind(p.enabled.unwrap_or(s.enabled)).bind(p.auto_approve.unwrap_or(s.auto_approve))
        .bind(p.priority.unwrap_or(s.priority).clamp(1, 10)).bind(cat).bind(every).bind(id).execute(&w.db).await?;
    w.core.hub.changed("sources");
    Ok(())
}
async fn add_source(State(app): S, Json(p): Json<SourceReq>) -> R {
    let w = app.world();
    let k = sources::kind(&p.kind).ok_or_else(|| anyhow!("unknown kind of source"))?;
    if !k.many && sources::list(&w.db).await?.iter().any(|s| s.kind == k.kind) {
        return Err(anyhow!("{} is already in the list", k.label).into());
    }
    let id = sqlx::query("INSERT INTO sources(kind, name, config, enabled, refresh_minutes) VALUES (?,?,?,0,720)")
        .bind(k.kind)
        .bind(k.label)
        .bind(k.config)
        .execute(&w.db)
        .await?
        .last_insert_rowid();
    if let Err(e) = write_source(&app, &w, id, p).await {
        sqlx::query("DELETE FROM sources WHERE id = ?").bind(id).execute(&w.db).await?;
        return Err(e.into());
    }
    Ok(Json(json!({"id": id})))
}
async fn edit_source(State(app): S, Path(id): Path<i64>, Json(p): Json<SourceReq>) -> R {
    write_source(&app, &app.world(), id, p).await?;
    ok()
}
async fn delete_source(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let w = app.world();
    // What it brought stays in the library.
    sqlx::query("UPDATE content SET source_id = NULL, source_key = NULL WHERE source_id = ?").bind(id).execute(&w.db).await?;
    sqlx::query("DELETE FROM sources WHERE id = ?").bind(id).execute(&w.db).await?;
    w.core.hub.changed("sources");
    ok()
}
async fn test_source(State(app): S, Path(id): Path<i64>) -> R {
    Ok(Json(sources::test(&app.world(), id).await?))
}
async fn refresh_source(State(app): S, Path(id): Path<i64>) -> R {
    // It goes on by itself: some sites need minutes, and closing the page must not cut it off.
    let w = app.world();
    let w2 = w.clone();
    let run = w.tasks.spawn(async move {
        let r = sources::refresh(&w2, id, true).await;
        w2.core.hub.changed("sources");
        r
    });
    match tokio::time::timeout(std::time::Duration::from_secs(12), run).await {
        Ok(r) => Ok(Json(json!(r.map_err(anyhow::Error::from)??))),
        Err(_) => Ok(Json(json!({"running": true}))),
    }
}
async fn retry(State(app): S, Path(id): Path<i64>) -> R {
    let w = app.world();
    let w2 = w.clone();
    w.tasks.spawn(async move { sources::run_import(&w2, id).await.ok() });
    ok()
}
async fn drop_import(State(app): S, Path(id): Path<i64>) -> R {
    let w = app.world();
    sqlx::query("DELETE FROM imports WHERE id = ?").bind(id).execute(&w.db).await?;
    w.core.hub.changed("sources");
    ok()
}
async fn clear_imports(State(app): S) -> R {
    let w = app.world();
    sqlx::query("DELETE FROM imports WHERE status <> 'running'").execute(&w.db).await?;
    w.core.hub.changed("sources");
    ok()
}
