//! What the owner gets to see: a stored event log and a live feed for open dashboards.
//! Everything is redacted here, so no caller can leak a credential by accident. Message texts of members never go in.
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tmb_brain::db::Db;
use tmb_brain::secrets::redact;
use tokio::sync::broadcast;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Debug,
    Info,
    Success,
    Warning,
    Error,
}
impl Level {
    pub fn name(self) -> &'static str {
        ["debug", "info", "success", "warning", "error"][self as usize]
    }
}

pub const KINDS: [&str; 13] =
    ["ONLINE", "AI", "SKIP", "STICKER", "MEDIA", "SCHEDULE", "MEMORY", "PROVIDER", "GROUP", "RULE", "SOURCE", "SECURITY", "SYSTEM"];

#[derive(Clone)]
pub struct Hub {
    /// Ready-made JSON, so many open tabs cost one serialisation.
    tx: broadcast::Sender<Arc<str>>,
    /// Holds events that belong to the application rather than to one world, like logins.
    app: Db,
}

impl Hub {
    pub fn new(app: Db) -> Hub {
        Hub { tx: broadcast::channel(512).0, app }
    }
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<str>> {
        self.tx.subscribe()
    }
    /// Sends live data that is not stored: `status`, `metrics`, `sim`, `job`, or `changed` with the name of a list to reload.
    pub fn push(&self, kind: &str, data: impl Serialize) {
        if self.tx.receiver_count() > 0 {
            self.tx.send(json!({"type": kind, "data": data}).to_string().into()).ok();
        }
    }
    pub fn changed(&self, what: &str) {
        self.push("changed", what);
    }

    pub async fn app(&self, level: Level, kind: &'static str, message: impl AsRef<str>) {
        self.write(&self.app, "app", level, kind, None, message.as_ref(), Value::Null).await;
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn write(&self, db: &Db, scope: &str, level: Level, kind: &'static str, group: Option<i64>, message: &str, data: Value) {
        let message = redact(message);
        let data = if data.is_null() { "{}".to_string() } else { redact(&data.to_string()).into_owned() };
        match level {
            Level::Error => tracing::error!(kind, group, "{message}"),
            Level::Warning => tracing::warn!(kind, group, "{message}"),
            Level::Debug => tracing::debug!(kind, group, "{message}"),
            _ => tracing::info!(kind, group, "{message}"),
        }
        let at = chrono::Utc::now().timestamp();
        let id = sqlx::query("INSERT INTO events(at, level, kind, group_id, message, data) VALUES (?,?,?,?,?,?)")
            .bind(at)
            .bind(level.name())
            .bind(kind)
            .bind(group)
            .bind(&*message)
            .bind(&data)
            .execute(db)
            .await;
        match id {
            Ok(r) => self.push(
                "event",
                json!({"key": format!("{scope}-{}", r.last_insert_rowid()), "at": at, "level": level, "kind": kind, "group": group,
                       "message": message, "data": serde_json::from_str::<Value>(&data).unwrap_or_default()}),
            ),
            Err(e) => tracing::error!("event could not be stored: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stored_and_pushed_events_never_contain_secrets() {
        let db = tmb_brain::db::memory().await.unwrap();
        let hub = Hub::new(db.clone());
        let mut rx = hub.subscribe();
        let token = "1234567890:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw1";
        hub.write(
            &db,
            "world",
            Level::Error,
            "ONLINE",
            Some(5),
            &format!("https://api.telegram.org/bot{token}/getMe failed"),
            json!({"t": token}),
        )
        .await;
        let live = rx.recv().await.unwrap();
        let (m, d): (String, String) = sqlx::query_as("SELECT message, data FROM events").fetch_one(&db).await.unwrap();
        for s in [&*live, m.as_str(), d.as_str()] {
            assert!(!s.contains("AAHdq"), "{s}");
        }
        assert!(live.contains("\"kind\":\"ONLINE\"") && live.contains("\"group\":5"));
    }
}
