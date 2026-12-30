//! SQLite access shared by every part of the app.
use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::path::Path;

pub type Db = sqlx::SqlitePool;

/// Opens (creating if needed) and migrates a database file.
pub async fn open(path: &Path) -> Result<Db> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(std::time::Duration::from_secs(10))
        .optimize_on_close(true, None);
    let db = SqlitePoolOptions::new()
        .max_connections(6)
        .connect_with(opts)
        .await
        .with_context(|| format!("cannot open database {}", path.display()))?;
    migrate(&db).await?;
    Ok(db)
}

/// A throwaway database. One connection, because each in-memory connection is its own database.
pub async fn memory() -> Result<Db> {
    let opts = SqliteConnectOptions::new().in_memory(true).foreign_keys(true);
    let db = SqlitePoolOptions::new().max_connections(1).idle_timeout(None).max_lifetime(None).connect_with(opts).await?;
    migrate(&db).await?;
    Ok(db)
}

async fn migrate(db: &Db) -> Result<()> {
    sqlx::migrate!("./migrations").run(db).await.context("database migration failed")
}

/// Reads a settings document. A missing or unreadable one yields the default.
pub async fn get<T: DeserializeOwned + Default>(db: &Db, key: &str) -> Result<T> {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM kv WHERE key = ?").bind(key).fetch_optional(db).await?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

pub async fn put<T: Serialize>(db: &Db, key: &str, value: &T) -> Result<()> {
    sqlx::query("INSERT INTO kv(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(serde_json::to_string(value)?)
        .execute(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_run_twice_and_settings_persist_on_disk() {
        let dir = std::env::temp_dir().join(format!("tmb-db-{}", std::process::id()));
        let file = dir.join("t.db");
        let db = open(&file).await.unwrap();
        put(&db, "x", &vec![1, 2]).await.unwrap();
        db.close().await;
        let db = open(&file).await.unwrap();
        assert_eq!(get::<Vec<i32>>(&db, "x").await.unwrap(), vec![1, 2]);
        assert_eq!(get::<Vec<i32>>(&db, "missing").await.unwrap(), Vec::<i32>::new());
        db.close().await;
        std::fs::remove_dir_all(dir).ok();
    }
}
