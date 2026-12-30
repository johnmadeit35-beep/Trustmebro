//! Working and session memory: recent messages, who is talking to whom, and how fast the chat moves.
use crate::db::Db;
use crate::text;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize, sqlx::FromRow)]
pub struct Msg {
    pub id: i64,
    pub group_id: i64,
    pub tg_id: i64,
    pub user_id: i64,
    pub name: String,
    pub text: String,
    pub kind: String,
    pub reply_to: Option<i64>,
    pub thread: i64,
    pub topic: String,
    pub at: i64,
    pub bot: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Session {
    /// Most common topic in the active conversation.
    pub topic: String,
    /// Messages a minute over the last five minutes.
    pub momentum: f32,
    pub participants: usize,
    /// Separate conversations active in the last ten minutes.
    pub threads: usize,
    /// Messages since the bot last spoke, if that was within the window.
    pub since_bot: Option<usize>,
}

pub async fn recent(db: &Db, group_id: i64, limit: i64) -> Result<Vec<Msg>> {
    let mut v: Vec<Msg> = sqlx::query_as("SELECT * FROM messages WHERE group_id = ? ORDER BY id DESC LIMIT ?")
        .bind(group_id)
        .bind(limit)
        .fetch_all(db)
        .await?;
    v.reverse();
    Ok(v)
}

/// Which conversation a new message belongs to. Replies are certain; otherwise the closest recent
/// conversation by speaker, wording and time, or a new one.
pub fn thread_for(recent: &[Msg], user_id: i64, body: &str, topic: &str, reply_to: Option<i64>, at: i64) -> i64 {
    if let Some(parent) = reply_to.and_then(|r| recent.iter().rev().find(|m| m.tg_id == r)) {
        return parent.thread;
    }
    let lower = text::norm(body);
    let mut best = (0.0_f64, 0_i64);
    let live: Vec<&Msg> = recent.iter().rev().filter(|m| at - m.at < 600).take(25).collect();
    let others: HashSet<i64> = live.iter().map(|m| m.thread).collect();
    for (i, m) in live.iter().enumerate() {
        let age = (at - m.at).max(0) as f64;
        let mut s = 0.45 * (1.0 - age / 600.0) / (1.0 + i as f64 * 0.25);
        if m.user_id == user_id && age < 180.0 {
            s += 0.35;
        }
        s += 0.7 * text::overlap(body, &m.text);
        if !topic.is_empty() && m.topic == topic {
            s += 0.4;
        } else if !topic.is_empty() && !m.topic.is_empty() {
            s -= 0.25;
        }
        if m.name.len() > 2 && lower.contains(&text::norm(&m.name)) {
            s += 0.4;
        }
        if s > best.0 {
            best = (s, m.thread);
        }
    }
    // With a single active conversation, assume people are in it unless the topic clearly changed.
    let bar = if others.len() <= 1 { 0.18 } else { 0.35 };
    if best.0 >= bar { best.1 } else { recent.iter().map(|m| m.thread).max().unwrap_or(0) + 1 }
}

pub fn session(recent: &[Msg], thread: i64, now: i64) -> Session {
    let five = recent.iter().filter(|m| now - m.at <= 300 && !m.bot).count();
    let live: Vec<&Msg> = recent.iter().filter(|m| now - m.at <= 600).collect();
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for m in recent.iter().rev().filter(|m| m.thread == thread && !m.topic.is_empty()).take(12) {
        *counts.entry(&m.topic).or_default() += 1;
    }
    Session {
        topic: counts.into_iter().max_by_key(|(t, n)| (*n, std::cmp::Reverse(t.len()))).map(|(t, _)| t.to_string()).unwrap_or_default(),
        momentum: five as f32 / 5.0,
        participants: live.iter().filter(|m| !m.bot).map(|m| m.user_id).collect::<HashSet<_>>().len(),
        threads: live.iter().map(|m| m.thread).collect::<HashSet<_>>().len(),
        since_bot: recent.iter().rev().position(|m| m.bot),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(tg: i64, user: i64, name: &str, body: &str, thread: i64, at: i64) -> Msg {
        Msg {
            tg_id: tg,
            user_id: user,
            name: name.into(),
            text: body.into(),
            topic: crate::classify::topic_of(body),
            thread,
            at,
            ..Default::default()
        }
    }

    #[test]
    fn two_conversations_stay_apart() {
        let log = [
            m(1, 1, "alex", "anyone up for ranked valorant", 1, 0),
            m(2, 2, "sam", "what pizza should i order", 2, 10),
            m(3, 3, "kim", "im in for ranked", 1, 20),
            m(4, 4, "leo", "pepperoni pizza always", 2, 30),
        ];
        assert_eq!(thread_for(&log, 1, "ok starting the valorant queue", "gaming", None, 40), 1);
        assert_eq!(thread_for(&log, 2, "pepperoni it is, ordering food now", "food", None, 45), 2);
        assert_eq!(thread_for(&log, 9, "agree", "", Some(2), 50), 2);
        assert_eq!(thread_for(&log, 9, "my cat just knocked over the router", "animals", None, 5000), 3);
    }

    #[test]
    fn session_measures_momentum_and_topic() {
        let log: Vec<Msg> = (0..20).map(|i| m(i, i % 3, "a", "this game lobby is crazy", 1, 1000 + i * 5)).collect();
        let s = session(&log, 1, 1100);
        assert_eq!(s.topic, "gaming");
        assert!(s.momentum >= 4.0);
        assert_eq!(s.participants, 3);
    }
}
