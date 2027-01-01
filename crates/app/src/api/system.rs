//! AI providers, settings, appearance, security and backups.
use super::*;
use crate::library::Limits;
use crate::link::Tg;
use crate::world::{Mode, TelegramCfg};
use crate::{backup, media, now};
use anyhow::{Context, Result, bail};
use axum::extract::{Multipart, Path};
use axum::routing::{delete, patch, put};
use tmb_brain::providers::{AiSettings, Call, Chat, PRESETS, Role};
use tmb_brain::{db, text};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/providers", get(providers).post(add))
        .route("/api/providers/order", post(order))
        .route("/api/providers/benchmark", post(benchmark))
        .route("/api/providers/{id}", patch(edit).delete(remove))
        .route("/api/providers/{id}/test", post(test))
        .route("/api/providers/{id}/discover", post(discover))
        .route("/api/providers/{id}/reset", post(reset))
        .route("/api/ai", put(set_ai))
        .route("/api/settings", get(settings).put(set_settings))
        .route("/api/telegram", put(set_telegram).delete(drop_telegram))
        .route("/api/telegram/test", post(test_telegram))
        .route("/api/mode", post(mode))
        .route("/api/demo/reset", post(reset_demo))
        .route("/api/backups", get(backups).post(make_backup))
        .route("/api/backups/{name}", delete(drop_backup))
        .route("/api/backups/{name}/restore", post(restore))
        .route("/api/appearance", put(set_look))
        .route("/api/mascot", get(mascot).post(set_mascot).delete(drop_mascot))
        .route("/api/security", get(security))
        .route("/api/security/password", post(password))
        .route("/api/security/sessions", delete(end_others))
        .route("/api/security/sessions/{id}", delete(end_one))
}

// ------------------------------------------------------------ AI

async fn providers(State(app): S) -> R {
    let ai = &app.core.ai;
    let health = ai.health().await?;
    let list: Vec<Value> = ai
        .list()
        .await?
        .iter()
        .map(|p| {
            let mut v = json!(p);
            v["health"] = json!(health.iter().find(|h| h.id == p.id));
            v["defaults"] = json!(
                Role::ALL.iter().filter_map(|r| Some((r.name(), p.default_model(*r)?))).collect::<std::collections::BTreeMap<_, _>>()
            );
            v
        })
        .collect();
    Ok(Json(
        json!({"presets": PRESETS, "providers": list, "ai": ai.settings().await?, "roles": Role::ALL.iter().map(|r| r.name()).collect::<Vec<_>>()}),
    ))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ProviderReq {
    kind: String,
    label: Option<String>,
    base_url: Option<String>,
    key: Option<String>,
    enabled: Option<bool>,
    hearing_only: Option<bool>,
    free_models: Option<Vec<String>>,
    rpm: Option<i64>,
    rpd: Option<i64>,
    daily_tokens: Option<i64>,
    timeout_s: Option<i64>,
}
async fn add(State(app): S, Json(p): Json<ProviderReq>) -> R {
    let id = app.core.ai.add(&p.kind, p.label.as_deref(), p.base_url.as_deref(), p.key.as_deref()).await?;
    app.core.hub.app(Level::Success, "PROVIDER", "An AI provider was added").await;
    app.core.hub.changed("providers");
    Ok(Json(json!({"id": id})))
}
async fn edit(State(app): S, Path(id): Path<i64>, Json(p): Json<ProviderReq>) -> R {
    let ai = &app.core.ai;
    let old = ai.get(id).await?;
    let key = p.key.as_deref().map(str::trim);
    // A stored key must never be sent to an address it was not entered for.
    let base =
        match p.base_url.as_deref().map(|b| b.trim().trim_end_matches('/').to_string()).filter(|b| !b.is_empty() && *b != old.base_url) {
            Some(b) => {
                if !old.key_hint.is_empty() && key.is_none_or(str::is_empty) {
                    return Err(anyhow!("enter the API key again when you change the address").into());
                }
                ai.check_address(&b, key.is_some())?;
                b
            }
            None => old.base_url.clone(),
        };
    let models = |v: Vec<String>| v.iter().map(|m| text::clean(m, 120)).filter(|m| !m.is_empty()).take(200).collect::<Vec<_>>();
    let (enc, hint) = match key {
        Some("") => (None, String::new()),
        Some(k) => (Some(ai.vault.seal(k)?), tmb_brain::secrets::mask(k)),
        None => (old.key_enc, old.key_hint),
    };
    sqlx::query("UPDATE providers SET label = ?, base_url = ?, key_enc = ?, key_hint = ?, enabled = ?, hearing_only = ?, free_models = ?, rpm = ?, rpd = ?, daily_tokens = ?, timeout_s = ? WHERE id = ?")
        .bind(p.label.map(|l| text::clean(&l, 40)).filter(|l| !l.is_empty()).unwrap_or(old.label)).bind(base).bind(enc).bind(hint).bind(p.enabled.unwrap_or(old.enabled)).bind(p.hearing_only.unwrap_or(old.hearing_only))
        .bind(json!(p.free_models.map(models).unwrap_or(old.free_models)).to_string())
        .bind(p.rpm.unwrap_or(old.rpm).clamp(0, 10_000)).bind(p.rpd.unwrap_or(old.rpd).max(0)).bind(p.daily_tokens.unwrap_or(old.daily_tokens).max(0)).bind(p.timeout_s.unwrap_or(old.timeout_s).clamp(5, 300)).bind(id).execute(&ai.db).await?;
    ai.reset(id);
    app.core.hub.changed("providers");
    ok()
}
async fn remove(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    let ai = &app.core.ai;
    sqlx::query("DELETE FROM providers WHERE id = ?").bind(id).execute(&ai.db).await?;
    let mut s = ai.settings().await?;
    s.roles.retain(|_, r| r.provider != id);
    db::put(&ai.db, "ai", &s).await?;
    app.core.hub.app(Level::Warning, "PROVIDER", "An AI provider and its key were removed").await;
    app.core.hub.changed("providers");
    ok()
}
#[derive(Deserialize)]
struct Ids {
    ids: Vec<i64>,
}
async fn order(State(app): S, Json(o): Json<Ids>) -> R {
    for (i, id) in o.ids.iter().enumerate() {
        sqlx::query("UPDATE providers SET priority = ? WHERE id = ?").bind(i as i64 + 1).bind(id).execute(&app.core.db).await?;
    }
    app.core.hub.changed("providers");
    ok()
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct One {
    model: String,
}
/// One small real request.
async fn test(State(app): S, Path(id): Path<i64>, Json(o): Json<One>) -> R {
    let p = app.core.ai.get(id).await?;
    let model = Some(o.model)
        .filter(|m| !m.is_empty())
        .or(p.default_model(Role::Primary))
        .ok_or_else(|| anyhow!("load the model list first, then choose a model"))?;
    let w = app.world();
    app.core.ai.reset(id);
    let chat = Chat {
        system: "Answer with one short lower case sentence.".into(),
        user: "say that you are working, in the voice of a slightly bored frog".into(),
        temperature: 0.8,
        max_tokens: 60,
        ..Default::default()
    };
    let r = app.core.ai.chat(Role::Primary, &chat, Call { world: &w.db, at: now(), group: None, only: Some((id, &model)) }).await;
    app.core.hub.changed("providers");
    Ok(Json(match r {
        Ok(r) => {
            json!({"ok": true, "text": text::clean(&r.text, 300), "model": r.model, "ms": r.latency_ms, "tokens": r.tokens_in + r.tokens_out, "estimated": r.estimated})
        }
        Err(e) => json!({"ok": false, "error": tmb_brain::secrets::redact(&format!("{e:#}")), "model": model}),
    }))
}
async fn discover(State(app): S, Path(id): Path<i64>) -> R {
    let m = app.core.ai.discover(id).await?;
    app.core.hub.changed("providers");
    Ok(Json(json!({"models": m})))
}
async fn reset(State(app): S, Path(id): Path<i64>) -> R {
    app.core.ai.reset(id);
    app.core.hub.changed("providers");
    ok()
}
async fn set_ai(State(app): S, Json(v): Json<Value>) -> R {
    let ai = &app.core.ai;
    let mut s = serde_json::to_value(ai.settings().await?)?;
    // Roles are replaced as a whole, so one can also be cleared.
    if let Some(r) = v.get("roles") {
        s["roles"] = r.clone();
    }
    tmb_brain::settings::deep_merge(&mut s, &v);
    let mut s: AiSettings = serde_json::from_value(s).context("one of the values does not fit")?;
    (s.group_daily_requests, s.max_tokens) = (s.group_daily_requests.clamp(0, 100_000), s.max_tokens.clamp(100, 4000));
    db::put(&ai.db, "ai", &s).await?;
    app.core.hub.changed("providers");
    app.core.hub.changed("overview");
    ok()
}

#[derive(Deserialize)]
struct Bench {
    models: Vec<BenchOne>,
}
#[derive(Deserialize)]
struct BenchOne {
    provider: i64,
    model: String,
}
/// The same three small tasks for each model, one after the other. Uses the free quota sparingly.
async fn benchmark(State(app): S, Json(b): Json<Bench>) -> R {
    if b.models.is_empty() || b.models.len() > 4 {
        return Err(anyhow!("choose one to four models").into());
    }
    let w = app.world();
    let ai = &app.core.ai;
    let tasks = [
        ("answer", "Answer in at most ten words.", "whats the difference between ram and storage", 60),
        (
            "roast",
            "You are a dry frog in a suit. One short lower case line, friendly, no insults about looks.",
            "i just lost 15 ranked games",
            60,
        ),
        ("json", "Answer only with JSON like {\"topic\": \"...\", \"funny\": true}.", "classify: my pc crashed again", 60),
    ];
    let mut out = vec![];
    for m in &b.models {
        let p = ai.get(m.provider).await?;
        let mut runs = vec![];
        for (name, system, user, max) in tasks {
            let wait = ai.wait_for(m.provider, &m.model).await?;
            if wait > 65 {
                runs.push(json!({"task": name, "error": format!("paused for {wait} seconds")}));
                continue;
            }
            tokio::time::sleep(Duration::from_secs(wait as u64)).await;
            let c = Chat { system: system.into(), user: user.into(), temperature: 0.7, max_tokens: max, ..Default::default() };
            runs.push(match ai.chat(Role::Primary, &c, Call { world: &w.db, at: now(), group: None, only: Some((m.provider, &m.model)) }).await {
                Ok(r) => json!({"task": name, "text": text::clean(&r.text, 300), "ms": r.latency_ms, "tokens_in": r.tokens_in, "tokens_out": r.tokens_out, "estimated": r.estimated, "ok": name != "json" || tmb_brain::providers::json_in(&r.text).is_some()}),
                Err(e) => json!({"task": name, "error": tmb_brain::secrets::redact(&format!("{e:#}"))}),
            });
        }
        let ms: Vec<i64> = runs.iter().filter_map(|r| r["ms"].as_i64()).collect();
        let (tout, secs) = (runs.iter().filter_map(|r| r["tokens_out"].as_i64()).sum::<i64>(), ms.iter().sum::<i64>() as f64 / 1000.0);
        out.push(json!({"provider": p.label, "provider_id": p.id, "model": m.model, "runs": runs, "ms": (!ms.is_empty()).then(|| ms.iter().sum::<i64>() / ms.len() as i64), "tokens_per_s": (secs > 0.0).then_some(tout as f64 / secs)}));
    }
    app.core.hub.changed("providers");
    Ok(Json(json!(out)))
}

// ------------------------------------------------------------ settings

async fn settings(State(app): S) -> R {
    let (c, t) = (&app.core, TelegramCfg::load(&app.core).await?);
    let w = app.world();
    let me = w.link.tg().and_then(|t| t.me.get());
    Ok(Json(json!({
        "mode": w.mode, "demo_ai": db::get::<bool>(&w.db, "demo_ai").await?,
        "telegram": {"has_token": !t.token.is_empty(), "hint": t.hint, "owner_id": t.owner_id, "owner_adds_only": t.owner_adds_only, "bot": me.map(|m| json!({"name": m.user.first_name, "username": m.username(), "reads_all": m.can_read_all_group_messages, "can_join": m.can_join_groups}))},
        "limits": db::get::<Limits>(&c.db, "limits").await?, "profile": db::get::<Value>(&c.db, "profile").await?,
        "server": {"host": c.cfg.host, "port": c.cfg.port, "public": !c.cfg.host.is_loopback(), "allowed_hosts": c.cfg.allowed_hosts, "data": c.cfg.data, "version": env!("CARGO_PKG_VERSION"), "started": c.started},
        "tools": {"ffmpeg": c.media.ffmpeg, "ffprobe": c.media.ffprobe, "ytdlp": c.media.ytdlp},
        "zones": ["Europe/Istanbul", "Europe/London", "Europe/Berlin", "Europe/Paris", "Europe/Madrid", "Europe/Moscow", "Asia/Dubai", "Asia/Kolkata", "Asia/Singapore", "Asia/Tokyo", "Asia/Seoul", "Australia/Sydney", "America/New_York", "America/Chicago", "America/Denver", "America/Los_Angeles", "America/Sao_Paulo", "UTC"],
    })))
}
#[derive(Deserialize)]
struct SettingsReq {
    disk_mb: Option<u64>,
    demo_ai: Option<bool>,
    profile: Option<Value>,
}
async fn set_settings(State(app): S, Json(p): Json<SettingsReq>) -> R {
    if let Some(mb) = p.disk_mb {
        db::put(&app.core.db, "limits", &Limits { disk_mb: mb.clamp(200, 2_000_000) }).await?;
    }
    if let Some(on) = p.demo_ai {
        let w = app.world();
        if w.mode != Mode::Demo {
            return Err(anyhow!("this switch only exists in demo mode").into());
        }
        db::put(&w.db, "demo_ai", &on).await?;
    }
    if let Some(v) = p.profile {
        db::put(&app.core.db, "profile", &json!({"name": text::clean(v["name"].as_str().unwrap_or(""), 40)})).await?;
    }
    app.core.hub.changed("settings");
    settings(State(app)).await
}

#[derive(Deserialize)]
struct TelegramReq {
    token: Option<String>,
    owner_id: Option<i64>,
    owner_adds_only: Option<bool>,
}
async fn who(app: &App, token: &str) -> Result<Value> {
    let me = Tg::new(token, app.core.cfg.telegram_api.as_deref())?.hello().await.map_err(|e| match e {
        crate::link::Fail::Token => anyhow!("Telegram does not know this token. Copy it again from @BotFather"),
        e => anyhow!("{e}"),
    })?;
    Ok(
        json!({"name": me.user.first_name, "username": me.username(), "reads_all": me.can_read_all_group_messages, "can_join": me.can_join_groups}),
    )
}
/// A new token is tried before it replaces the old one.
async fn set_telegram(State(app): S, Json(p): Json<TelegramReq>) -> R {
    let mut t = TelegramCfg::load(&app.core).await?;
    let mut bot = Value::Null;
    let token = p.token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if let Some(k) = &token {
        let shape = k.split_once(':').is_some_and(|(a, b)| {
            a.parse::<u64>().is_ok() && b.len() >= 30 && b.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        });
        if !shape {
            return Err(anyhow!("this does not look like a bot token. @BotFather gives you one like 123456:ABC…").into());
        }
        bot = who(&app, k).await?;
        t.set(&app.core, k)?;
    }
    if let Some(o) = p.owner_id {
        if o < 0 {
            return Err(anyhow!("your Telegram id is a positive number").into());
        }
        t.owner_id = o;
    }
    t.owner_adds_only = p.owner_adds_only.unwrap_or(t.owner_adds_only);
    db::put(&app.core.db, "telegram", &t).await?;
    app.core.hub.changed("settings");
    if token.is_some() {
        app.core.hub.app(Level::Success, "SECURITY", "A new bot token was saved").await;
        if app.world().mode == Mode::Production {
            app.reopen(Mode::Production).await?;
        }
    }
    Ok(Json(json!({"bot": bot})))
}
async fn drop_telegram(State(app): S, _: Sure) -> R {
    let mut t = TelegramCfg::load(&app.core).await?;
    (t.token, t.hint) = Default::default();
    db::put(&app.core.db, "telegram", &t).await?;
    app.core.hub.changed("settings");
    app.core.hub.app(Level::Warning, "SECURITY", "The bot token was removed").await;
    if app.world().mode == Mode::Production {
        app.reopen(Mode::Production).await?;
    }
    ok()
}
async fn test_telegram(State(app): S) -> R {
    let t = TelegramCfg::load(&app.core).await?.open(&app.core)?.ok_or_else(|| anyhow!("save a bot token first"))?;
    Ok(Json(who(&app, &t).await?))
}

#[derive(Deserialize)]
struct ModeReq {
    mode: Mode,
}
async fn mode(State(app): S, _: Sure, Json(m): Json<ModeReq>) -> R {
    if m.mode == Mode::Production && TelegramCfg::load(&app.core).await?.token.is_empty() {
        return Err(anyhow!("save a bot token first").into());
    }
    app.reopen(m.mode).await?;
    app.core.hub.app(Level::Info, "SYSTEM", format!("Switched to {} mode", m.mode.name())).await;
    Ok(Json(app.world().status().await?))
}
/// Builds the demo from scratch. Production data is in another file and stays out of this.
async fn reset_demo(State(app): S, _: Sure) -> R {
    let w = app.world();
    if w.mode != Mode::Demo {
        return Err(anyhow!("switch to demo mode first").into());
    }
    app.fresh_demo().await?;
    ok()
}

// ------------------------------------------------------------ backups

async fn backups(State(app): S) -> R {
    let d = app.core.cfg.data.clone();
    Ok(Json(json!({"backups": tokio::task::spawn_blocking(move || backup::list(&d)).await?, "keep": 7})))
}
async fn make_backup(State(app): S) -> R {
    let b = backup::create(&app.core.cfg.data).await?;
    app.core.hub.app(Level::Success, "SYSTEM", format!("Backup {} is ready", b.name)).await;
    Ok(Json(json!(b)))
}
async fn drop_backup(State(app): S, _: Sure, Path(name): Path<String>) -> R {
    backup::remove(&app.core.cfg.data, &name)?;
    ok()
}
/// Databases cannot be swapped while they are open. The program closes, puts the backup in place and starts again.
async fn restore(State(app): S, _: Sure, Path(name): Path<String>) -> R {
    if !backup::list(&app.core.cfg.data).iter().any(|b| b.name == name) {
        return Err(missing("This backup"));
    }
    std::fs::write(app.core.cfg.data.join("restore"), &name)?;
    app.again.store(true, std::sync::atomic::Ordering::Relaxed);
    let q = app.quit.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        q.cancel();
    });
    ok()
}

// ------------------------------------------------------------ appearance

async fn set_look(State(app): S, Json(v): Json<Value>) -> R {
    // Only the page reads this. Its size and shape are limited so it cannot be used as storage.
    if !v.is_object() || v.to_string().len() > 4096 {
        return Err(anyhow!("these appearance settings cannot be saved").into());
    }
    db::put(&app.core.db, "appearance", &v).await?;
    app.core.hub.push("appearance", &v);
    ok()
}
fn own_mascot(app: &App) -> std::path::PathBuf {
    app.core.cfg.data.join("files").join("mascot.png")
}
async fn mascot(State(app): S, req: Request) -> R<Response> {
    let p = own_mascot(&app);
    if p.is_file() {
        let mut r = file(p, req).await?;
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return Ok(r);
    }
    let f = crate::originals::Assets::get("mascot.svg").ok_or_else(|| missing("The mascot"))?;
    Ok(([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "no-cache")], f.data.into_owned()).into_response())
}
async fn set_mascot(State(app): S, mut form: Multipart) -> R {
    let f = form.next_field().await.map_err(|e| anyhow!("{}", e.body_text()))?.ok_or_else(|| anyhow!("choose a picture first"))?;
    let b = f.bytes().await.map_err(|e| anyhow!("{}", e.body_text()))?.to_vec();
    // Drawn again from its pixels, so nothing hidden in the file survives.
    let png = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        if !media::sniff(&b).is_some_and(|s| s.is_image()) {
            bail!("use a PNG, JPG or WEBP picture");
        }
        let img = media::decode(&b)?.thumbnail(512, 512);
        let mut out = std::io::Cursor::new(vec![]);
        img.write_to(&mut out, image::ImageFormat::Png)?;
        Ok(out.into_inner())
    })
    .await??;
    tokio::fs::write(own_mascot(&app), png).await?;
    app.core.hub.changed("mascot");
    ok()
}
async fn drop_mascot(State(app): S) -> R {
    std::fs::remove_file(own_mascot(&app)).ok();
    app.core.hub.changed("mascot");
    ok()
}

// ------------------------------------------------------------ security

async fn security(State(app): S, Extension(me): Who) -> R {
    let mine = me.map_or(0, |s| s.id);
    let list: Vec<Value> = app
        .auth
        .sessions()
        .await?
        .iter()
        .map(|s| {
            let mut v = json!(s);
            v["current"] = json!(s.id == mine);
            v
        })
        .collect();
    let log: Vec<(i64, String, String)> =
        sqlx::query_as("SELECT at, level, message FROM events WHERE kind = 'SECURITY' ORDER BY id DESC LIMIT 30")
            .fetch_all(&app.core.db)
            .await?;
    let c = &app.core.cfg;
    Ok(Json(json!({
        "sessions": list, "events": log.iter().map(|l| json!({"at": l.0, "level": l.1, "message": l.2})).collect::<Vec<_>>(),
        "facts": {"local_only": c.host.is_loopback(), "host": c.host, "port": c.port, "allowed_hosts": c.allowed_hosts, "key_file": c.data.join("secret.key").is_file()},
    })))
}
#[derive(Deserialize)]
struct NewPass {
    old: String,
    new: String,
}
async fn password(State(app): S, Extension(me): Who, ConnectInfo(ip): ConnectInfo<SocketAddr>, Json(p): Json<NewPass>) -> R {
    if !app.auth.check(&p.old, ip.ip()).await? {
        return Err(Oops(StatusCode::FORBIDDEN, "The old password is not right".into()));
    }
    app.auth.set_password(&p.new).await?;
    // Whoever knew the old one is out.
    app.auth.end(None, me.map_or(0, |s| s.id)).await?;
    app.core.hub.app(Level::Warning, "SECURITY", "The password was changed and all other sessions were signed out").await;
    ok()
}
async fn end_others(State(app): S, _: Sure, Extension(me): Who) -> R {
    app.auth.end(None, me.map_or(0, |s| s.id)).await?;
    app.core.hub.app(Level::Info, "SECURITY", "All other sessions were signed out").await;
    ok()
}
async fn end_one(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    app.auth.end(Some(id), 0).await?;
    ok()
}
