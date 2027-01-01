//! One running bot: its database, its connection, its background jobs. There are two kinds, demo and production,
//! and they never share a database. Switching or restarting builds a new `World` and winds down the old one.
use crate::config::Config;
use crate::events::{Hub, Level};
use crate::library;
use crate::link::{Fail, Link, Tg};
use crate::media::Media;
use crate::net::Net;
use crate::sys::Meter;
use crate::worker::{self, Item};
use crate::{automation, demo, entertain, now, telegram};
use anyhow::{Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tmb_brain::Brain;
use tmb_brain::db::{self, Db};
use tmb_brain::groups;
use tmb_brain::providers::Providers;
use tokio::sync::{Notify, mpsc};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// What demo, production and simulator have in common. Lives as long as the program.
pub struct Core {
    pub cfg: Config,
    /// `app.db`: login, credentials, AI settings, appearance. Nothing about groups.
    pub db: Db,
    pub ai: Arc<Providers>,
    pub hub: Hub,
    pub net: Net,
    pub media: Media,
    pub meter: Meter,
    pub started: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Demo,
    Production,
}
impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Demo => "demo",
            Mode::Production => "production",
        }
    }
}

/// The bot token, sealed, plus what may be shown about it. Stored in `app.db`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramCfg {
    pub token: String,
    pub hint: String,
    pub owner_id: i64,
    /// Leave groups that somebody else added the bot to.
    pub owner_adds_only: bool,
}
impl TelegramCfg {
    pub async fn load(core: &Core) -> Result<TelegramCfg> {
        db::get(&core.db, "telegram").await
    }
    pub fn open(&self, core: &Core) -> Result<Option<String>> {
        self.unseal(&core.ai.vault)
    }
    pub fn unseal(&self, vault: &tmb_brain::secrets::Vault) -> Result<Option<String>> {
        if self.token.is_empty() {
            return Ok(None);
        }
        vault.open_sealed(&base64::engine::general_purpose::STANDARD.decode(&self.token)?).map(Some)
    }
    pub fn set(&mut self, core: &Core, token: &str) -> Result<()> {
        self.token = base64::engine::general_purpose::STANDARD.encode(core.ai.vault.seal(token)?);
        self.hint = tmb_brain::secrets::mask(token);
        Ok(())
    }
}

pub struct World {
    pub core: Arc<Core>,
    pub mode: Mode,
    pub db: Db,
    pub brain: Brain,
    pub link: Link,
    pub files: PathBuf,
    pub stop: CancellationToken,
    pub tasks: TaskTracker,
    pub online: AtomicBool,
    /// Why it is not online, for the status line.
    pub problem: Mutex<String>,
    /// Wakes the scheduler early after the owner changed something.
    pub kick: Notify,
    /// What was seen and heard in the last hours, so the same file is not looked at twice.
    pub senses: crate::senses::Recent,
    workers: Mutex<HashMap<i64, mpsc::Sender<Item>>>,
}

impl World {
    pub async fn open(core: Arc<Core>, mode: Mode) -> Result<Arc<World>> {
        let db = db::open(&core.cfg.data.join(format!("{}.db", mode.name()))).await?;
        let link = match mode {
            Mode::Demo => {
                let last: i64 = sqlx::query_scalar("SELECT coalesce(max(tg_id), 0) FROM messages").fetch_one(&db).await?;
                Link::Demo((last + 1).into())
            }
            Mode::Production => match TelegramCfg::load(&core).await?.open(&core).context("the stored bot token cannot be read")? {
                Some(t) => Link::Telegram(Box::new(Tg::new(&t, core.cfg.telegram_api.as_deref())?)),
                None => Link::Off,
            },
        };
        let files = core.cfg.data.join("files").join(mode.name());
        std::fs::create_dir_all(&files)?;
        let w = Arc::new(World {
            brain: Brain::new(db.clone(), core.ai.clone()),
            core,
            mode,
            db,
            link,
            files,
            stop: CancellationToken::new(),
            tasks: TaskTracker::new(),
            online: AtomicBool::new(false),
            problem: Mutex::default(),
            kick: Notify::new(),
            senses: Default::default(),
            workers: Mutex::default(),
        });
        library::first_run(&w).await.context("the database could not be prepared")?;
        crate::sources::upgrade(&w.db).await.context("the TikTok link list could not be prepared")?;
        // Free keys for content sources, taken from `.env` unless the dashboard already has one.
        for (name, kind) in [("PIXABAY_API_KEY", "pixabay"), ("GIPHY_API_KEY", "giphy")] {
            if let Some(k) = crate::config::var(name) {
                sqlx::query("UPDATE sources SET key_enc = ?, key_hint = ?, enabled = 1 WHERE kind = ? AND key_enc IS NULL")
                    .bind(w.core.ai.vault.seal(&k)?)
                    .bind(tmb_brain::secrets::mask(&k))
                    .bind(kind)
                    .execute(&w.db)
                    .await?;
            }
        }
        // Whatever was being sent when the program ended may or may not have arrived. Never send it twice.
        sqlx::query("UPDATE schedule SET status = 'missed', note = 'the program stopped while sending this' WHERE status = 'sending'")
            .execute(&w.db)
            .await?;
        Ok(w)
    }

    /// Starts the background jobs, unless the owner pressed the emergency stop earlier.
    pub async fn start(self: &Arc<Self>) -> Result<()> {
        if db::get::<bool>(&self.db, "stopped").await? {
            self.log(Level::Warning, "SYSTEM", None, "The bot is stopped. Press start to bring it back", Value::Null).await;
            return Ok(());
        }
        match (&self.link, self.mode) {
            (Link::Telegram(_), _) => self.keep("telegram", telegram::listen),
            (Link::Off, _) => *self.problem.lock().expect("lock") = "no bot token yet".into(),
            (Link::Demo(_), _) => {
                self.online.store(true, Ordering::Relaxed);
                self.keep("demo", demo::chatter);
            }
        }
        if !matches!(self.link, Link::Off) {
            self.keep("scheduler", entertain::run);
        }
        self.keep("upkeep", entertain::upkeep);
        self.announce().await;
        Ok(())
    }

    /// Runs a job until the world stops, and restarts it with growing pauses when it fails or panics.
    pub fn keep<F, Fut>(self: &Arc<Self>, name: &'static str, job: F)
    where
        F: Fn(Arc<World>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        let w = self.clone();
        self.tasks.spawn(async move {
            let mut wait = 2;
            while !w.stop.is_cancelled() {
                let began = Instant::now();
                match tokio::spawn(job(w.clone())).await {
                    Ok(Ok(())) => break,
                    Ok(Err(e)) => {
                        w.log(
                            Level::Error,
                            "SYSTEM",
                            None,
                            format!("The {name} job stopped: {e:#}. Restarting it in {wait} s"),
                            Value::Null,
                        )
                        .await
                    }
                    Err(_) => {
                        w.log(Level::Error, "SYSTEM", None, format!("The {name} job crashed. Restarting it in {wait} s"), Value::Null).await
                    }
                }
                w.nap(wait).await;
                wait = if began.elapsed() > Duration::from_secs(120) { 2 } else { (wait * 2).min(60) };
            }
        });
    }

    /// Sleeps, but wakes at once when the world stops.
    pub async fn nap(&self, secs: u64) {
        tokio::select! {
            _ = self.stop.cancelled() => {}
            _ = tokio::time::sleep(Duration::from_secs(secs)) => {}
        }
    }

    /// Ends every job. Nothing is sent after this returns.
    pub async fn close(&self) {
        self.stop.cancel();
        self.online.store(false, Ordering::Relaxed);
        self.workers.lock().expect("lock").clear();
        self.tasks.close();
        if tokio::time::timeout(Duration::from_secs(10), self.tasks.wait()).await.is_err() {
            tracing::warn!("some jobs did not end in time");
        }
    }

    pub async fn log(&self, level: Level, kind: &'static str, group: Option<i64>, message: impl AsRef<str>, data: Value) {
        self.core.hub.write(&self.db, self.mode.name(), level, kind, group, message.as_ref(), data).await;
    }

    /// Hands a message to the group's own worker, starting one if needed. A flooded group drops messages, others are unaffected.
    pub fn dispatch(self: &Arc<Self>, item: Item) {
        let group = item.msg.group;
        let mut map = self.workers.lock().expect("lock");
        let mut item = Some(item);
        for _ in 0..2 {
            let tx = map.entry(group).or_insert_with(|| {
                let (tx, rx) = mpsc::channel(64);
                self.tasks.spawn(worker::run(self.clone(), group, rx));
                tx
            });
            match tx.try_send(item.take().expect("one item")) {
                Ok(()) => return,
                Err(mpsc::error::TrySendError::Full(_)) => {
                    tracing::warn!(group, "message dropped, this group is faster than the bot");
                    return;
                }
                // The worker went to sleep after a long silence.
                Err(mpsc::error::TrySendError::Closed(i)) => {
                    map.remove(&group);
                    item = Some(i);
                }
            }
        }
    }

    /// Whether anything unprompted may be sent to this group right now, and if not, why.
    pub async fn may_post(&self, g: &groups::Group, at: i64) -> Result<Result<(), &'static str>> {
        Ok(if g.status != "active" {
            Err("the bot is not in this group")
        } else if groups::is_paused(db::get(&self.db, "paused").await?, at) {
            Err("the bot is paused")
        } else if groups::is_paused(g.paused, at) {
            Err("this group is paused")
        } else if db::get::<bool>(&self.db, "silent").await? {
            Err("silent mode is on")
        } else if at < g.serious_until {
            Err("a serious conversation is going on")
        } else if at < g.observe_until {
            Err("still getting to know this group")
        } else {
            Ok(())
        })
    }

    /// Reacts to a delivery that did not work: remembers missing rights, new ids and lost groups.
    pub async fn failed(self: &Arc<Self>, group: i64, what: &str, f: &Fail) {
        match f {
            Fail::Gone(_) => {
                sqlx::query("UPDATE groups SET status = 'left' WHERE id = ?").bind(group).execute(&self.db).await.ok();
                self.log(Level::Warning, "GROUP", Some(group), "The bot was removed from this group", Value::Null).await;
                self.core.hub.changed("groups");
            }
            Fail::Moved(to) => telegram::moved(self, group, *to).await,
            Fail::Denied(why) => {
                self.log(
                    Level::Warning,
                    "GROUP",
                    Some(group),
                    format!("This group does not allow the bot to send {what}"),
                    json!({"telegram": why}),
                )
                .await;
                telegram::permissions(self, group).await.ok();
            }
            Fail::Token => {
                *self.problem.lock().expect("lock") = "Telegram rejects the bot token".into();
                self.log(Level::Error, "ONLINE", None, f.to_string(), Value::Null).await;
            }
            f => self.log(Level::Warning, "MEDIA", Some(group), format!("Could not send {what}: {f}"), Value::Null).await,
        }
    }

    pub async fn set_mood(self: &Arc<Self>, group: i64, mood: Option<tmb_brain::Mood>, until: Option<i64>, depth: u8) -> Result<()> {
        let Some((g, s)) = groups::load(&self.db, group).await? else { return Ok(()) };
        let before = g.mood(&s, now());
        groups::set_mood(&self.db, group, mood, until).await?;
        let Some((g, s)) = groups::load(&self.db, group).await? else { return Ok(()) };
        let after = g.mood(&s, now());
        if before != after {
            self.log(Level::Info, "AI", Some(group), format!("Mood changed to {}", after.name()), Value::Null).await;
            self.core.hub.changed("groups");
            automation::on_mood(self, group, after, depth).await?;
        }
        Ok(())
    }

    pub async fn status(&self) -> Result<Value> {
        let at = now();
        let (stopped, silent, paused): (bool, bool, i64) =
            (db::get(&self.db, "stopped").await?, db::get(&self.db, "silent").await?, db::get(&self.db, "paused").await?);
        let online = self.online.load(Ordering::Relaxed);
        let is_paused = groups::is_paused(paused, at);
        let state = match () {
            _ if stopped => "stopped",
            _ if matches!(self.link, Link::Off) => "no_token",
            _ if !online => "connecting",
            _ if is_paused => "paused",
            _ if silent => "silent",
            _ => "online",
        };
        let me = self.link.tg().and_then(|t| t.me.get());
        Ok(json!({
            "mode": self.mode, "state": state, "problem": *self.problem.lock().expect("lock"),
            "stopped": stopped, "silent": silent, "paused": is_paused, "paused_until": (paused > 1 && is_paused).then_some(paused),
            "mood": groups::defaults(&self.db).await?.mood_at(0, at),
            "bot": me.map(|m| json!({"name": m.user.first_name, "username": m.username(), "reads_all": m.can_read_all_group_messages})),
            "started": self.core.started,
        }))
    }
    pub async fn announce(&self) {
        if let Ok(s) = self.status().await {
            self.core.hub.push("status", s);
        }
    }
}
