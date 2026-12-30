//! Learning what a group enjoys from aggregate feedback. Adjusts selection weights, not the model.
use crate::db::Db;
use crate::text::norm;
use anyhow::Result;
use rand::Rng;
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

pub const CATEGORIES: [(&str, &str); 21] = [
    ("tiktok", "TikTok comedy"),
    ("reels", "Instagram Reels"),
    ("gaming", "Gaming memes"),
    ("roblox", "Roblox memes"),
    ("brainrot", "Brainrot"),
    ("absurd", "Absurd humor"),
    ("surreal", "Surreal humor"),
    ("relatable", "Relatable memes"),
    ("programming", "Programming memes"),
    ("school", "School memes"),
    ("animals", "Animal comedy"),
    ("unexpected", "Unexpected endings"),
    ("classic", "Classic internet memes"),
    ("nostalgic", "Nostalgic memes"),
    ("dark", "Harmless dark humor"),
    ("cursed", "Cursed images"),
    ("context", "Out-of-context comedy"),
    ("edits", "Funny edits"),
    ("technology", "Technology memes"),
    ("random", "Random jokes"),
    ("facts", "Completely unnecessary information"),
];

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct Weight {
    pub key: String,
    pub up: f64,
    pub down: f64,
    pub plays: i64,
}
impl Weight {
    /// Success estimate that starts neutral, so no feedback is not bad feedback.
    pub fn score(&self) -> f64 {
        (self.up + 2.0) / (self.up + self.down + 4.0)
    }
    /// How much evidence is behind the score, 0..=1.
    pub fn confidence(&self) -> f64 {
        let n = self.up + self.down;
        n / (n + 6.0)
    }
}

/// What a group liked, plus what the owner taught the bot everywhere (stored as group 0).
pub async fn weights(db: &Db, group: i64, scope: &str) -> Result<Vec<Weight>> {
    Ok(sqlx::query_as("SELECT key, sum(up) AS up, sum(down) AS down, sum(plays) AS plays FROM weights WHERE group_id IN (?, 0) AND scope = ? GROUP BY key").bind(group).bind(scope).fetch_all(db).await?)
}

pub async fn played(db: &Db, group: i64, scope: &str, key: &str) -> Result<()> {
    sqlx::query("INSERT INTO weights(group_id, scope, key, plays) VALUES (?,?,?,1) ON CONFLICT DO UPDATE SET plays = plays + 1")
        .bind(group)
        .bind(scope)
        .bind(key)
        .execute(db)
        .await?;
    Ok(())
}

/// Records one signal in -1..=1 for a category, sticker, topic or behavior. Older evidence fades slowly.
pub async fn learn(db: &Db, group: i64, scope: &str, key: &str, value: f64) -> Result<()> {
    let v = value.clamp(-1.0, 1.0);
    sqlx::query("INSERT INTO weights(group_id, scope, key, up, down) VALUES (?1,?2,?3,?4,?5) ON CONFLICT DO UPDATE SET up = up * 0.98 + ?4, down = down * 0.98 + ?5")
        .bind(group)
        .bind(scope)
        .bind(key)
        .bind(v.max(0.0))
        .bind((-v).max(0.0))
        .execute(db)
        .await?;
    Ok(())
}

static UP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[😂🤣💀😭🔥]|\b(l+m+a+o+|l+o+l+|lmfao+|haha+|good (one|bot)|funny|hilarious|w bot|goated|real|so true|im (dead|crying|dying)|bot cooked|ate that|based|fire|peak|love (it|this))\b").expect("valid pattern")
});
static DOWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[👎🤮🙄]|\b(not funny|unfunny|isnt funny|wasnt funny|mid|cringe|l bot|bad bot|who asked|nobody asked|shut up|stop|lame|boring|old|seen (it|this)|repost|again\?*$|wrong|makes no sense|what are you (talking|saying))\b").expect("valid pattern")
});

/// Reads a reply to the bot as feedback. `None` when it says nothing about quality.
pub fn signal(raw: &str) -> Option<(f64, &'static str)> {
    let n = norm(raw);
    match (UP.is_match(&n), DOWN.is_match(&n)) {
        (_, true) => Some((-1.0, "negative_reply")),
        (true, false) => Some((1.0, "positive_reply")),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Established,
    Exploring,
    Unexpected,
}

/// 70% what the group likes, 20% what it has seen least, 10% anything at all.
pub fn pick_category(available: &[String], w: &[Weight], rng: &mut impl Rng) -> Option<(String, Why)> {
    if available.is_empty() {
        return None;
    }
    let get = |k: &String| w.iter().find(|x| &x.key == k);
    let weighted = |f: &dyn Fn(&String) -> f64, rng: &mut dyn rand::RngCore| {
        let total: f64 = available.iter().map(f).sum();
        let mut r = rng.random_range(0.0..total.max(1e-9));
        available
            .iter()
            .find(|k| {
                r -= f(k);
                r <= 0.0
            })
            .unwrap_or(&available[0])
            .clone()
    };
    Some(match rng.random_range(0..100) {
        // Squaring sharpens the difference between liked and merely tolerated.
        0..70 => (weighted(&|k| get(k).map_or(0.25, |x| x.score().powi(2)), rng), Why::Established),
        70..90 => (weighted(&|k| 1.0 / (1.0 + get(k).map_or(0.0, |x| x.plays as f64)), rng), Why::Exploring),
        _ => (available[rng.random_range(0..available.len())].clone(), Why::Unexpected),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};

    #[test]
    fn silence_is_neutral() {
        let w = |up, down| Weight { key: "a".into(), up, down, plays: 50 };
        assert_eq!(w(0.0, 0.0).score(), 0.5);
        assert!(w(5.0, 0.0).score() > 0.7 && w(0.0, 5.0).score() < 0.3);
    }

    #[test]
    fn reads_replies() {
        for (s, v) in [("LMAOOO", 1.0), ("😭😭", 1.0), ("good bot", 1.0), ("not funny", -1.0), ("nobody asked", -1.0)] {
            assert_eq!(signal(s).map(|x| x.0), Some(v), "{s}");
        }
        assert_eq!(signal("what time is the match"), None);
    }

    #[test]
    fn liked_categories_win_but_others_still_appear() {
        let cats: Vec<String> = ["liked", "disliked", "new"].map(String::from).to_vec();
        let w = [
            Weight { key: "liked".into(), up: 20.0, down: 0.0, plays: 30 },
            Weight { key: "disliked".into(), up: 0.0, down: 20.0, plays: 30 },
        ];
        let mut rng = StdRng::seed_from_u64(3);
        let mut n = std::collections::HashMap::new();
        for _ in 0..3000 {
            *n.entry(pick_category(&cats, &w, &mut rng).unwrap().0).or_insert(0) += 1;
        }
        assert!(n["liked"] > n["new"] && n["new"] > n["disliked"] && n["disliked"] > 60, "{n:?}");
    }

    #[tokio::test]
    async fn learning_is_per_group() {
        let db = crate::db::memory().await.unwrap();
        for _ in 0..4 {
            learn(&db, 1, "category", "gaming", 1.0).await.unwrap();
        }
        assert!(weights(&db, 1, "category").await.unwrap()[0].score() > 0.7);
        assert!(weights(&db, 2, "category").await.unwrap().is_empty());
    }
}
