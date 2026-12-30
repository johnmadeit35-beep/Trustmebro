//! Choosing a sticker that fits the moment, from the ones the owner enabled.
use crate::db::Db;
use crate::lexicon::Situation;
use anyhow::Result;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const COLLECTIONS: [&str; 16] = [
    "Laughing",
    "Skull",
    "Crying",
    "Suspicious",
    "Angry",
    "Disappointed",
    "Shocked",
    "Confused",
    "Congratulations",
    "Cooking",
    "Bro what",
    "Absolute cinema",
    "NPC",
    "Gaming",
    "Brainrot",
    "Custom",
];

#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Sticker {
    pub id: i64,
    pub pack_id: Option<i64>,
    pub name: String,
    pub tg_file_id: Option<String>,
    pub format: String,
    pub file: String,
    pub emoji: String,
    pub collection: String,
    pub position: i64,
    #[sqlx(json)]
    pub tags: Vec<String>,
    #[sqlx(json)]
    pub emotions: Vec<String>,
    #[sqlx(json)]
    pub groups: Vec<i64>,
    pub weight: f64,
    pub cooldown_min: i64,
    pub enabled: bool,
    pub favorite: bool,
    pub uses: i64,
    pub last_used: Option<i64>,
    pub added_at: i64,
}

/// Which emotions suit a situation. The owner can edit this table in Sticker Studio.
pub type Associations = BTreeMap<Situation, Vec<String>>;

impl PartialOrd for Situation {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Situation {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (*self as u8).cmp(&(*o as u8))
    }
}

pub fn default_associations() -> Associations {
    use Situation::*;
    [
        (Loss, &["Disappointed", "Skull"][..]),
        (Absurd, &["Suspicious", "Bro what"]),
        (Brag, &["Suspicious", "Skull"]),
        (Achievement, &["Absolute cinema", "Congratulations"]),
        (Win, &["Absolute cinema", "Congratulations"]),
        (TrustMe, &["Suspicious"]),
        (Return, &["Suspicious", "Laughing"]),
        (Quit, &["Suspicious", "Crying"]),
        (BotDoubt, &["Crying", "Suspicious"]),
        (BotPraise, &["Congratulations", "Absolute cinema"]),
        (Purchase, &["Shocked", "Absolute cinema"]),
        (TechFail, &["Skull", "Disappointed"]),
        (Procrastinate, &["Skull", "Disappointed"]),
        (Late, &["Suspicious", "Disappointed"]),
        (Awake, &["Suspicious", "NPC"]),
        (Bored, &["NPC", "Bro what"]),
        (Food, &["Cooking", "Shocked"]),
        (Build, &["Cooking", "Suspicious"]),
        (Learn, &["Absolute cinema", "Suspicious"]),
    ]
    .into_iter()
    .map(|(s, e)| (s, e.iter().map(|x| x.to_string()).collect()))
    .collect()
}

pub async fn associations(db: &Db) -> Result<Associations> {
    let a: Associations = crate::db::get(db, "sticker_associations").await?;
    Ok(if a.is_empty() { default_associations() } else { a })
}

/// Picks among enabled stickers that carry one of the wanted emotions, are allowed in the group and are off cooldown.
/// Earlier emotions, favorites, manual weight and the group's feedback all raise the odds.
pub async fn choose(db: &Db, group: i64, emotions: &[String], topic: &str, now: i64, rng: &mut impl Rng) -> Result<Option<Sticker>> {
    let all: Vec<Sticker> = sqlx::query_as("SELECT * FROM stickers WHERE enabled = 1").fetch_all(db).await?;
    // Cooldown is per group, so a busy group does not silence the sticker everywhere.
    let used: std::collections::HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
        "SELECT sticker_id, max(at) FROM sent WHERE group_id = ? AND sticker_id IS NOT NULL GROUP BY sticker_id",
    )
    .bind(group)
    .fetch_all(db)
    .await?
    .into_iter()
    .collect();
    let learned = crate::humor::weights(db, group, "sticker").await?;
    let scored: Vec<(f64, Sticker)> = all
        .into_iter()
        .filter(|s| s.groups.is_empty() || s.groups.contains(&group))
        .filter(|s| used.get(&s.id).is_none_or(|t| now - t >= s.cooldown_min * 60))
        .filter_map(|s| {
            let rank = emotions
                .iter()
                .position(|e| s.collection.eq_ignore_ascii_case(e) || s.emotions.iter().any(|x| x.eq_ignore_ascii_case(e)))?;
            let liked = learned.iter().find(|w| w.key == s.id.to_string()).map_or(0.5, |w| w.score());
            let topical = !topic.is_empty() && s.tags.iter().any(|t| t.eq_ignore_ascii_case(topic));
            let w = s.weight.max(0.0) * if s.favorite { 1.6 } else { 1.0 } * if topical { 1.8 } else { 1.0 } * liked * 2.0
                / (1.0 + rank as f64);
            (w > 0.0).then_some((w, s))
        })
        .collect();
    let total: f64 = scored.iter().map(|x| x.0).sum();
    if scored.is_empty() {
        return Ok(None);
    }
    let mut r = rng.random_range(0.0..total);
    Ok(scored
        .into_iter()
        .find(|(w, _)| {
            r -= w;
            r <= 0.0
        })
        .map(|x| x.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};

    async fn add(db: &Db, id: i64, coll: &str, enabled: bool, groups: &str) {
        sqlx::query("INSERT INTO stickers(id, name, format, file, collection, emotions, groups, enabled, added_at) VALUES (?, 's', 'webp', 'f', ?, '[]', ?, ?, 0)").bind(id).bind(coll).bind(groups).bind(enabled).execute(db).await.unwrap();
    }

    #[tokio::test]
    async fn only_enabled_allowed_and_rested_stickers() {
        let db = crate::db::memory().await.unwrap();
        sqlx::query("INSERT INTO groups(id, title, joined_at) VALUES (1, 'g', 0)").execute(&db).await.unwrap();
        add(&db, 1, "Disappointed", true, "[]").await;
        add(&db, 2, "Disappointed", false, "[]").await;
        add(&db, 3, "Disappointed", true, "[99]").await;
        add(&db, 4, "Laughing", true, "[]").await;
        let mut rng = StdRng::seed_from_u64(1);
        let want = default_associations()[&Situation::Loss].clone();
        for _ in 0..30 {
            assert_eq!(choose(&db, 1, &want, "", 1000, &mut rng).await.unwrap().unwrap().id, 1);
        }
        sqlx::query("INSERT INTO sent(group_id, at, kind, origin, sticker_id) VALUES (1, 1000, 'sticker', 'direct', 1)")
            .execute(&db)
            .await
            .unwrap();
        assert!(choose(&db, 1, &want, "", 1000 + 60, &mut rng).await.unwrap().is_none(), "cooldown");
        assert!(choose(&db, 1, &want, "", 1000 + 121 * 60, &mut rng).await.unwrap().is_some());
        assert!(choose(&db, 1, &["Angry".into()], "", 1000, &mut rng).await.unwrap().is_none());
    }
}
