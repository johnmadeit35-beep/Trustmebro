//! A group's stored state and its effective settings.
use crate::db::{self, Db};
use crate::settings::{GroupSettings, Mood};
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct Group {
    pub id: i64,
    pub title: String,
    pub username: Option<String>,
    pub kind: String,
    pub photo: Option<String>,
    /// `active`, or `left` once the bot was removed.
    pub status: String,
    #[sqlx(json)]
    pub permissions: Value,
    #[sqlx(json)]
    pub settings: Value,
    pub mood: Option<String>,
    pub mood_until: Option<i64>,
    pub paused: i64,
    pub joins: i64,
    pub joined_at: i64,
    pub observe_until: i64,
    pub last_activity: Option<i64>,
    pub serious_until: i64,
    /// The group knows that he can see and hear.
    pub told: bool,
}
impl Group {
    /// A chat with one person. It is nobody else's business, so lists, plans and posts leave it out.
    pub fn private(&self) -> bool {
        self.kind == "private"
    }
}

/// 0 is running, 1 is paused, anything else is the time the pause ends.
pub fn is_paused(v: i64, now: i64) -> bool {
    v == 1 || v > now
}

impl Group {
    pub fn mood(&self, s: &GroupSettings, now: i64) -> Mood {
        self.mood
            .as_deref()
            .filter(|_| self.mood_until.is_none_or(|t| t > now))
            .and_then(Mood::parse)
            .unwrap_or_else(|| s.mood_at(self.id, now))
    }
}

pub async fn defaults(db: &Db) -> Result<GroupSettings> {
    Ok(db::get::<GroupSettings>(db, "defaults").await?.clamped())
}

pub async fn load(db: &Db, id: i64) -> Result<Option<(Group, GroupSettings)>> {
    let g: Option<Group> = sqlx::query_as("SELECT * FROM groups WHERE id = ?").bind(id).fetch_optional(db).await?;
    let Some(g) = g else { return Ok(None) };
    let s = GroupSettings::merged(&defaults(db).await?, &g.settings);
    Ok(Some((g, s)))
}

/// Every group he is in, without private chats.
pub async fn active(db: &Db) -> Result<Vec<(Group, GroupSettings)>> {
    Ok(everywhere(db).await?.into_iter().filter(|(g, _)| !g.private()).collect())
}

/// Groups and private chats.
pub async fn everywhere(db: &Db) -> Result<Vec<(Group, GroupSettings)>> {
    let d = defaults(db).await?;
    let all: Vec<Group> = sqlx::query_as("SELECT * FROM groups WHERE status = 'active' ORDER BY id").fetch_all(db).await?;
    Ok(all.into_iter().map(|g| (GroupSettings::merged(&d, &g.settings), g)).map(|(s, g)| (g, s)).collect())
}

/// Registers a group, or marks a known one active again. Returns how many times the bot has joined it.
pub async fn join(db: &Db, id: i64, title: &str, username: Option<&str>, kind: &str, now: i64, observe_min: i64) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO groups(id, title, username, kind, joins, joined_at, observe_until, told) VALUES (?1,?2,?3,?4,1,?5,?6,1)
         ON CONFLICT(id) DO UPDATE SET title = ?2, username = ?3, kind = ?4, status = 'active', joins = joins + 1, joined_at = ?5, observe_until = ?6, told = 1 RETURNING joins",
    )
    .bind(id)
    .bind(title)
    .bind(username)
    .bind(kind)
    .bind(now)
    .bind(now + observe_min * 60)
    .fetch_one(db)
    .await?)
}

pub async fn set_mood(db: &Db, id: i64, mood: Option<Mood>, until: Option<i64>) -> Result<()> {
    sqlx::query("UPDATE groups SET mood = ?, mood_until = ? WHERE id = ?")
        .bind(mood.map(Mood::name))
        .bind(until)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejoin_keeps_settings_and_mood_expires() {
        let db = db::memory().await.unwrap();
        assert_eq!(join(&db, 1, "a", None, "group", 100, 10).await.unwrap(), 1);
        sqlx::query("UPDATE groups SET settings = '{\"roasts\":false}', status = 'left'").execute(&db).await.unwrap();
        assert!(active(&db).await.unwrap().is_empty());
        assert_eq!(join(&db, 1, "b", None, "supergroup", 200, 10).await.unwrap(), 2);
        set_mood(&db, 1, Some(Mood::Npc), Some(500)).await.unwrap();
        let (g, s) = load(&db, 1).await.unwrap().unwrap();
        assert!(!s.roasts && g.title == "b" && g.observe_until == 800);
        assert_eq!((g.mood(&s, 400), g.mood(&s, 600)), (Mood::Npc, s.mood_at(1, 600)));
        assert!(is_paused(1, 50) && is_paused(60, 50) && !is_paused(40, 50) && !is_paused(0, 50));
    }
}
