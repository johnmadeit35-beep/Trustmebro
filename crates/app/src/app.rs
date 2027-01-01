//! Ties everything together: builds the parts, switches between demo and production, starts and stops.
use crate::auth::Auth;
use crate::config::{Config, flag, var};
use crate::events::{Hub, Level};
use crate::media::{Media, sha256};
use crate::net::Net;
use crate::now;
use crate::sim::Sim;
use crate::sys::Meter;
use crate::world::{Core, Mode, TelegramCfg, World};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tmb_brain::db;
use tmb_brain::providers::{Providers, Role, RoleCfg};
use tmb_brain::secrets::Vault;
use tokio_util::sync::CancellationToken;

pub struct App {
    pub core: Arc<Core>,
    pub auth: Auth,
    pub sim: Arc<Sim>,
    pub quit: CancellationToken,
    /// Lets the `stop` command of the same user end this process.
    pub run_key: String,
    /// Start again after closing, for example to put a backup in place.
    pub again: std::sync::atomic::AtomicBool,
    world: RwLock<Arc<World>>,
    /// One switch at a time. Reading waits for it too, instead of failing on a world that is just being replaced.
    pub switching: tokio::sync::Mutex<()>,
    /// Changes read a row, merge and write it back. One at a time, or two quick clicks would undo each other.
    pub editing: tokio::sync::Mutex<()>,
    /// Held until `close`, so two copies cannot share one data folder.
    lock: std::fs::File,
}

impl App {
    pub async fn boot(cfg: Config) -> Result<Arc<App>> {
        std::fs::create_dir_all(&cfg.data).with_context(|| format!("cannot create {}", cfg.data.display()))?;
        let lock = std::fs::File::create(cfg.data.join("lock"))?;
        if lock.try_lock().is_err() {
            bail!("TrustMeBro is already running with this data folder");
        }
        // Leftovers of an earlier run belong to nobody. Only now, because the lock proves that no other copy is running.
        std::fs::remove_dir_all(cfg.data.join("tmp")).ok();
        let app_db = db::open(&cfg.data.join("app.db")).await?;
        let ai = Providers::new(app_db.clone(), Vault::open(&cfg.data.join("secret.key"))?)?;
        let mut media = Media::new(&cfg.home, &cfg.data)?;
        media.keep = !cfg.delete_temp;
        let core = Arc::new(Core {
            hub: Hub::new(app_db.clone()),
            net: Net::new(cfg.allow_private, &cfg.contact)?,
            media,
            meter: Meter::new(&cfg.data),
            started: now(),
            db: app_db.clone(),
            ai,
            cfg,
        });
        import_env(&core).await?;
        let mode = match var("TMB_MODE").as_deref() {
            Some("production") => Mode::Production,
            Some("demo") => Mode::Demo,
            Some(other) => bail!("TMB_MODE must be demo or production, not {other}"),
            None => db::get(&core.db, "mode").await?,
        };
        let world = World::open(core.clone(), mode).await?;
        let sim = Sim::open(core.clone()).await?;
        let app = Arc::new(App {
            auth: Auth::new(app_db),
            sim,
            quit: CancellationToken::new(),
            run_key: crate::auth::token(),
            again: Default::default(),
            world: RwLock::new(world.clone()),
            switching: Default::default(),
            editing: Default::default(),
            lock,
            core,
        });
        app.background();
        world.start().await?;
        Ok(app)
    }

    pub fn world(&self) -> Arc<World> {
        self.world.read().expect("lock").clone()
    }

    /// Notices of the provider layer become events, and the machine is measured once a minute.
    fn background(self: &Arc<Self>) {
        let app = self.clone();
        tokio::spawn(async move {
            let mut rx = app.core.ai.notices.subscribe();
            loop {
                let n = tokio::select! {
                    _ = app.quit.cancelled() => return,
                    n = rx.recv() => n,
                };
                match n {
                    Ok(n) => {
                        let level = match n.level {
                            "error" => Level::Error,
                            "warn" => Level::Warning,
                            "success" => Level::Success,
                            _ => Level::Info,
                        };
                        app.world().log(level, "PROVIDER", None, &n.message, Value::Null).await;
                        app.core.hub.changed("providers");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(_) => return,
                }
            }
        });
        let app = self.clone();
        tokio::spawn(async move {
            let mut n: u32 = 0;
            loop {
                let a = app.clone();
                let u = tokio::task::spawn_blocking(move || a.core.meter.read(n.is_multiple_of(120))).await.unwrap_or_default();
                app.core.hub.push("metrics", u);
                if n % 12 == 1 {
                    sqlx::query("INSERT OR REPLACE INTO metrics VALUES (?,?,?,?)")
                        .bind(now())
                        .bind(u.cpu)
                        .bind(u.ram as i64)
                        .bind(u.disk as i64)
                        .execute(&app.core.db)
                        .await
                        .ok();
                }
                n = n.wrapping_add(1);
                tokio::select! {
                    _ = app.quit.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        });
    }

    /// Replaces the running world. Used for restart, for mode changes and after a new token.
    pub async fn reopen(&self, mode: Mode) -> Result<()> {
        let _one = self.switching.lock().await;
        let old = self.world();
        // The new one must work before the old one goes, except that both cannot listen at once.
        let new = World::open(self.core.clone(), mode).await?;
        old.close().await;
        db::put(&self.core.db, "mode", &mode).await?;
        *self.world.write().expect("lock") = new.clone();
        new.start().await?;
        self.core.hub.push("status", new.status().await?);
        self.core.hub.changed("everything");
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(5)).await;
            old.db.close().await;
        });
        Ok(())
    }

    /// Throws the demo's data away and invents it again.
    pub async fn fresh_demo(&self) -> Result<()> {
        {
            let _one = self.switching.lock().await;
            let w = self.world();
            w.close().await;
            w.db.close().await;
            for end in ["", "-wal", "-shm"] {
                std::fs::remove_file(self.core.cfg.data.join(format!("demo.db{end}"))).ok();
            }
            std::fs::remove_dir_all(&w.files).ok();
            let new = World::open(self.core.clone(), Mode::Demo).await?;
            *self.world.write().expect("lock") = new.clone();
            new.start().await?;
        }
        self.core.hub.changed("everything");
        Ok(())
    }

    pub async fn control(&self, action: &str, value: Option<i64>) -> Result<()> {
        let w = self.world();
        let say = |level, text: String| async move { self.world().log(level, "SYSTEM", None, text, Value::Null).await };
        match action {
            "start" => {
                db::put(&w.db, "stopped", &false).await?;
                db::put(&w.db, "paused", &0).await?;
                self.reopen(w.mode).await?;
                say(Level::Success, "The bot was started".into()).await;
            }
            // Minutes, or until resumed.
            "pause" => {
                let until = value.filter(|m| *m > 0).map_or(1, |m| now() + m.min(7 * 24 * 60) * 60);
                db::put(&w.db, "paused", &until).await?;
                say(Level::Warning, "The bot is paused. It still listens but says nothing".into()).await;
            }
            "resume" => {
                db::put(&w.db, "paused", &0).await?;
                w.kick.notify_one();
                say(Level::Success, "The bot is back".into()).await;
            }
            "silent" => {
                let on = value.map_or(!db::get::<bool>(&w.db, "silent").await?, |v| v != 0);
                db::put(&w.db, "silent", &on).await?;
                say(Level::Info, if on { "Silent mode is on. It only answers when spoken to" } else { "Silent mode is off" }.into()).await;
            }
            "restart" => {
                self.reopen(w.mode).await?;
                say(Level::Success, "The bot was restarted".into()).await;
            }
            // Written down first: even if everything after this fails, it stays off after a restart.
            "emergency_stop" => {
                db::put(&w.db, "stopped", &true).await?;
                w.close().await;
                self.reopen(w.mode).await?;
                say(Level::Error, "Emergency stop. Nothing is sent until you press start".into()).await;
            }
            _ => bail!("unknown action"),
        }
        self.world().announce().await;
        Ok(())
    }

    pub async fn close(&self) {
        self.quit.cancel();
        self.sim.close();
        let w = self.world();
        w.close().await;
        w.db.close().await;
        self.sim.db.close().await;
        self.core.db.close().await;
        // Given back by hand: a slow request may still hold this struct while the program starts again.
        self.lock.unlock().ok();
    }
}

/// Reads credentials from `.env` into the encrypted store. A value is taken over once; a later change in the
/// dashboard wins until the value in `.env` changes again.
async fn import_env(core: &Core) -> Result<()> {
    let mut seen: HashMap<String, String> = db::get(&core.db, "env_seen").await?;
    let mut fresh = |name: &str| -> Option<String> {
        let v = var(name)?;
        let mark = sha256(format!("{name}={v}").as_bytes())[..20].to_string();
        (seen.insert(name.into(), mark.clone()) != Some(mark)).then_some(v)
    };
    let (token, owner) = (fresh("TELEGRAM_BOT_TOKEN"), fresh("TELEGRAM_OWNER_ID"));
    if token.is_some() || owner.is_some() {
        let mut t = TelegramCfg::load(core).await?;
        if let Some(v) = token {
            t.set(core, &v)?;
        }
        if let Some(v) = owner {
            t.owner_id = v.parse().context("TELEGRAM_OWNER_ID must be a number")?;
        }
        db::put(&core.db, "telegram", &t).await?;
    }
    let mut added: HashMap<&str, i64> = HashMap::new();
    for (name, url, kind) in [
        ("QWEN_API_KEY", "QWEN_BASE_URL", "inferway"),
        ("GEMINI_API_KEY", "", "gemini"),
        ("GROQ_API_KEY", "GROQ_BASE_URL", "groq"),
        ("OPENROUTER_API_KEY", "", "openrouter"),
        ("MISTRAL_API_KEY", "", "mistral"),
    ] {
        let Some(key) = fresh(name) else { continue };
        let base = var(url);
        // A Qwen key from somewhere else is an ordinary OpenAI-compatible service.
        let kind = if kind == "inferway" && base.as_deref().is_some_and(|b| !b.contains("inferway")) { "custom" } else { kind };
        sqlx::query("DELETE FROM providers WHERE kind = ? AND key_hint = ?")
            .bind(kind)
            .bind(tmb_brain::secrets::mask(&key))
            .execute(&core.db)
            .await?;
        match core.ai.add(kind, None, base.as_deref(), Some(&key)).await {
            Ok(id) => drop(added.insert(name, id)),
            Err(e) => tracing::warn!("{name} could not be used: {e:#}"),
        }
    }
    let list = core.ai.list().await?;
    let mut ai = core.ai.settings().await?;

    // Eyes: an own service if one is given, otherwise whoever offers that model already.
    let (key, model) = (fresh("VISION_API_KEY"), fresh("VISION_MODEL"));
    let own = match &key {
        Some(k) => {
            let base = var("VISION_BASE_URL").or(var("QWEN_BASE_URL"));
            let kind = if base.as_deref().is_none_or(|b| b.contains("inferway")) { "inferway" } else { "custom" };
            sqlx::query("DELETE FROM providers WHERE label = 'Eyes'").execute(&core.db).await?;
            core.ai
                .add(kind, Some("Eyes"), base.as_deref(), Some(k))
                .await
                .inspect_err(|e| tracing::warn!("VISION_API_KEY could not be used: {e:#}"))
                .ok()
        }
        None => None,
    };
    if let (Some(id), Some(m)) = (own, var("VISION_MODEL")) {
        // Naming a model for an own service is the owner's decision to use it, whatever it costs there.
        sqlx::query("UPDATE providers SET free_models = json_insert(free_models, '$[#]', ?) WHERE id = ? AND kind = 'custom'")
            .bind(m)
            .bind(id)
            .execute(&core.db)
            .await?;
    }
    if let Some(wanted) = model.or_else(|| own.and(var("VISION_MODEL"))) {
        let p = match own {
            Some(id) => vec![core.ai.get(id).await?],
            None => list.iter().filter(|p| p.enabled && !p.hearing_only).cloned().collect(),
        };
        // Services put the maker in front of the name: qwen/qwen4-35b instead of qwen4-35b.
        let named = |m: &&String| **m == wanted || m.rsplit('/').next() == Some(wanted.as_str());
        match p
            .iter()
            .find_map(|p| p.free_models.iter().chain(&p.models).find(named).map(|m| (p.id, m.clone())))
            .or(own.map(|id| (id, wanted.clone())))
        {
            Some((provider, model)) => drop(ai.roles.insert(Role::Vision, RoleCfg { provider, model, effort: "auto".into() })),
            None => tracing::warn!("no AI provider offers the VISION_MODEL {wanted}, so the suggested one is used"),
        }
    }
    // Ears.
    for (name, role) in [("GROQ_WHISPER_MODEL", Role::Audio), ("GROQ_WHISPER_FALLBACK_MODEL", Role::AudioBackup)] {
        let new = fresh(name);
        let Some(provider) = added.get("GROQ_API_KEY").copied().or(list.iter().find(|p| p.kind == "groq").map(|p| p.id)) else { continue };
        if let Some(model) = new.or_else(|| added.get("GROQ_API_KEY").and(var(name))) {
            ai.roles.insert(role, RoleCfg { provider, model, effort: "auto".into() });
        }
    }
    if fresh("GEMINI_ONLY_FOR_HEARING").is_some() || added.contains_key("GEMINI_API_KEY") {
        let only = flag("GEMINI_ONLY_FOR_HEARING").unwrap_or(false);
        sqlx::query("UPDATE providers SET hearing_only = ? WHERE kind = 'gemini'").bind(only).execute(&core.db).await?;
    }
    let mut switch = |name: &str, to: &mut [&mut bool]| {
        if fresh(name).is_some() {
            to.iter_mut().for_each(|x| **x = flag(name).unwrap_or(false));
        }
    };
    switch("ENABLE_VISION", &mut [&mut ai.see_images, &mut ai.see_stickers]);
    switch("ENABLE_GIF_ANALYSIS", &mut [&mut ai.see_gifs]);
    switch("ENABLE_VIDEO_ANALYSIS", &mut [&mut ai.see_videos]);
    switch("ENABLE_AUDIO_TRANSCRIPTION", &mut [&mut ai.hear_voice]);
    db::put(&core.db, "ai", &ai).await?;
    db::put(&core.db, "env_seen", &seen).await
}
