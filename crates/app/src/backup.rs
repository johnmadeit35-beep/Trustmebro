//! Consistent copies of the databases while the bot keeps running, plus the key file that unlocks the credentials.
use crate::now;
use crate::world::Core;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use sqlx::Connection;
use std::path::{Path, PathBuf};
use tmb_brain::{DAY, db};

const DBS: [&str; 4] = ["app", "production", "demo", "simulation"];

#[derive(Debug, Serialize)]
pub struct Backup {
    pub name: String,
    pub at: i64,
    pub size: u64,
}

fn dir(data: &Path) -> PathBuf {
    data.join("backups")
}

/// Works on files, so it can also run while the program is off.
pub async fn create(data: &Path) -> Result<Backup> {
    std::fs::create_dir_all(dir(data))?;
    let mut t = chrono::Utc::now();
    // A restore right after a backup falls into the same second. The later one takes the next free name.
    let (name, to) = loop {
        let name = t.format("%Y%m%d-%H%M%S").to_string();
        let to = dir(data).join(&name);
        match std::fs::create_dir(&to) {
            Ok(()) => break (name, to),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => t += chrono::TimeDelta::seconds(1),
            Err(e) => return Err(e.into()),
        }
    };
    for d in DBS {
        let from = data.join(format!("{d}.db"));
        if !from.is_file() {
            continue;
        }
        let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(&from).busy_timeout(std::time::Duration::from_secs(20));
        let mut c = sqlx::SqliteConnection::connect_with(&opts).await?;
        sqlx::query("VACUUM INTO ?")
            .bind(to.join(format!("{d}.db")).to_string_lossy())
            .execute(&mut c)
            .await
            .with_context(|| format!("{d}.db could not be copied"))?;
        c.close().await?;
    }
    if data.join("secret.key").is_file() {
        std::fs::copy(data.join("secret.key"), to.join("secret.key"))?;
    }
    Ok(Backup { name, at: now(), size: crate::sys::folder_size(&to) })
}

pub fn list(data: &Path) -> Vec<Backup> {
    let mut v: Vec<Backup> = std::fs::read_dir(dir(data))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let at = chrono::NaiveDateTime::parse_from_str(&name, "%Y%m%d-%H%M%S").ok()?.and_utc().timestamp();
            Some(Backup { name, at, size: crate::sys::folder_size(&e.path()) })
        })
        .collect();
    v.sort_by_key(|b| -b.at);
    v
}

fn folder(data: &Path, name: &str) -> Result<PathBuf> {
    if chrono::NaiveDateTime::parse_from_str(name, "%Y%m%d-%H%M%S").is_err() || !dir(data).join(name).is_dir() {
        bail!("there is no backup called {name}");
    }
    Ok(dir(data).join(name))
}

pub fn remove(data: &Path, name: &str) -> Result<()> {
    Ok(std::fs::remove_dir_all(folder(data, name)?)?)
}

/// Puts a backup in place of the current databases. Only while the program is not running.
/// The current state is backed up first, so a wrong choice can be undone.
pub async fn restore(data: &Path, name: &str) -> Result<Backup> {
    let from = folder(data, name)?;
    for d in DBS.iter().filter(|d| from.join(format!("{d}.db")).is_file()) {
        let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(from.join(format!("{d}.db"))).read_only(true);
        let mut c = sqlx::SqliteConnection::connect_with(&opts).await?;
        let ok: String = sqlx::query_scalar("PRAGMA integrity_check").fetch_one(&mut c).await?;
        c.close().await?;
        if ok != "ok" {
            bail!("{d}.db in this backup is damaged, nothing was changed");
        }
    }
    let safety = create(data).await?;
    for d in DBS {
        let src = from.join(format!("{d}.db"));
        if !src.is_file() {
            continue;
        }
        for end in ["-wal", "-shm"] {
            std::fs::remove_file(data.join(format!("{d}.db{end}"))).ok();
        }
        std::fs::copy(&src, data.join(format!("{d}.db")))?;
    }
    if from.join("secret.key").is_file() {
        std::fs::copy(from.join("secret.key"), data.join("secret.key"))?;
    }
    Ok(safety)
}

/// One automatic backup a day. Keeps the newest seven of all.
pub async fn daily(core: &Core) -> Result<()> {
    let last: i64 = db::get(&core.db, "last_backup").await?;
    if now() - last < DAY {
        return Ok(());
    }
    db::put(&core.db, "last_backup", &now()).await?;
    create(&core.cfg.data).await?;
    for b in list(&core.cfg.data).iter().skip(7) {
        remove(&core.cfg.data, &b.name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_backup_can_be_restored_and_undone() {
        let data = std::env::temp_dir().join(format!("tmb-backup-{}", std::process::id()));
        std::fs::remove_dir_all(&data).ok();
        let d = db::open(&data.join("app.db")).await.unwrap();
        db::put(&d, "x", &1).await.unwrap();
        // Taken while the database is open, as it happens in real life.
        let b = create(&data).await.unwrap();
        db::put(&d, "x", &2).await.unwrap();
        d.close().await;
        let undo = restore(&data, &b.name).await.unwrap();
        let read = async || {
            let d = db::open(&data.join("app.db")).await.unwrap();
            let v = db::get::<i32>(&d, "x").await.unwrap();
            d.close().await;
            v
        };
        assert_eq!(read().await, 1);
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        restore(&data, &undo.name).await.unwrap();
        assert_eq!(read().await, 2);
        assert!(restore(&data, "../../windows").await.is_err());
        assert_eq!(list(&data).len(), 3);
        std::fs::remove_dir_all(data).ok();
    }
}
