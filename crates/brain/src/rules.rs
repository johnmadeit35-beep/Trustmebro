//! No-code automation: WHEN something happens, IF conditions hold, THEN act, ELSE act differently.
//! A rule is plain data. Evaluation is pure, and the rule tester shows the same trace the live bot follows.
use crate::DAY;
use crate::db::Db;
use crate::schedule;
use crate::settings::Mood;
use crate::text::{self, norm};
use anyhow::Result;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum When {
    /// The message contains this phrase.
    Text {
        contains: String,
    },
    /// The message contains one of these whole words.
    Keyword {
        any: Vec<String>,
    },
    Mention,
    ReplyToBot,
    Inactive {
        hours: f32,
    },
    /// Local time, `HH:MM`.
    Time {
        at: String,
    },
    /// `None` means any kind.
    Media {
        kind: Option<String>,
    },
    MoodChange {
        to: Option<Mood>,
    },
    Reaction {
        emoji: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum If {
    Topic { is: String },
    Mood { is: Mood },
    Contains { text: String },
    Calm,
    Busy { per_minute: f32 },
    PostsToday { below: i64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Act {
    Sticker {
        emotion: String,
    },
    Meme {
        category: Option<String>,
    },
    Joke,
    Reply,
    /// `hours` 0 keeps the mood until something changes it.
    Mood {
        mood: Mood,
        hours: u32,
    },
    Delay {
        seconds: u32,
    },
    /// Cancels the next planned post, of one kind or any.
    SkipPost {
        kind: Option<String>,
    },
    Silent,
}
impl Act {
    pub fn sends(&self) -> bool {
        matches!(self, Act::Sticker { .. } | Act::Meme { .. } | Act::Joke | Act::Reply)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub when: When,
    #[serde(default, rename = "if")]
    pub conditions: Vec<If>,
    #[serde(default)]
    pub then: Vec<Act>,
    #[serde(default, rename = "else")]
    pub otherwise: Vec<Act>,
    #[serde(default = "hundred")]
    pub probability: u8,
    #[serde(default)]
    pub cooldown_min: u32,
    /// Empty means every group.
    #[serde(default)]
    pub groups: Vec<i64>,
    #[serde(default)]
    pub window: Option<Window>,
    #[serde(default = "every_day")]
    pub days: [bool; 7],
}
fn hundred() -> u8 {
    100
}
fn every_day() -> [bool; 7] {
    [true; 7]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    pub position: i64,
    pub spec: Spec,
}

impl Spec {
    /// Rejects anything out of range before it is stored.
    pub fn validate(&self) -> Result<(), String> {
        let short = |s: &str, what: &str| {
            if s.trim().is_empty() || s.chars().count() > 80 { Err(format!("{what} must be 1 to 80 characters")) } else { Ok(()) }
        };
        match &self.when {
            When::Text { contains } => short(contains, "the text to look for")?,
            When::Keyword { any } if any.is_empty() || any.len() > 20 => return Err("add 1 to 20 keywords".into()),
            When::Keyword { any } => any.iter().try_for_each(|k| short(k, "each keyword"))?,
            When::Inactive { hours } if !(0.25..=336.0).contains(hours) => {
                return Err("inactivity must be between 15 minutes and 14 days".into());
            }
            When::Time { at } if schedule::minutes(at).is_none() => return Err("the time must look like 09:30".into()),
            _ => {}
        }
        if self.then.is_empty() && self.otherwise.is_empty() {
            return Err("add at least one action".into());
        }
        if self.conditions.len() > 10 || self.then.len() > 10 || self.otherwise.len() > 10 {
            return Err("at most 10 conditions and 10 actions".into());
        }
        for a in self.then.iter().chain(&self.otherwise) {
            match a {
                Act::Delay { seconds } if *seconds > 3600 => return Err("a delay can be at most one hour".into()),
                Act::Sticker { emotion } => short(emotion, "the sticker emotion")?,
                Act::Mood { hours, .. } if *hours > 24 * 30 => return Err("a mood can last at most 30 days".into()),
                _ => {}
            }
        }
        if let Some(w) = &self.window
            && (schedule::minutes(&w.from).is_none() || schedule::minutes(&w.to).is_none())
        {
            return Err("the time window must look like 09:30 to 22:00".into());
        }
        if self.probability > 100 || self.cooldown_min > 60 * 24 * 30 {
            return Err("probability is 0 to 100 and a cooldown is at most 30 days".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Message {
        text: String,
        #[serde(default)]
        to_bot: bool,
        #[serde(default)]
        reply_to_bot: bool,
        #[serde(default)]
        media: Option<String>,
    },
    Inactive {
        hours: f32,
    },
    /// The scheduler looked at the clock.
    Tick,
    MoodChange {
        mood: Mood,
    },
    Reaction {
        emoji: String,
    },
}

/// The state conditions are checked against.
#[derive(Clone, Debug)]
pub struct Facts {
    pub group: i64,
    pub now: i64,
    /// When the scheduler last looked, so a time trigger fires exactly once.
    pub prev: i64,
    pub tz: chrono_tz::Tz,
    pub mood: Mood,
    pub topic: String,
    pub serious: bool,
    pub per_minute: f32,
    pub posts_today: i64,
    pub last_activity: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub label: String,
    pub ok: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Branch {
    Then,
    Else,
    None,
}
#[derive(Clone, Debug, Serialize)]
pub struct Trace {
    pub rule: i64,
    pub name: String,
    pub checks: Vec<Check>,
    pub branch: Branch,
    pub actions: Vec<Act>,
}

/// "Trust me, bro!" contains "trust me bro".
fn phrase_in(text: &str, phrase: &str) -> bool {
    let flat = |s: &str| text::words(s).join(" ");
    norm(text).contains(&norm(phrase)) || !flat(phrase).is_empty() && flat(text).contains(&flat(phrase))
}

fn triggered(w: &When, ev: &Event, f: &Facts, last: Option<i64>) -> bool {
    match (w, ev) {
        (When::Text { contains }, Event::Message { text, .. }) => phrase_in(text, contains),
        (When::Keyword { any }, Event::Message { text, .. }) => {
            let w = format!(" {} ", text::words(text).join(" "));
            any.iter().any(|k| w.contains(&format!(" {} ", text::words(k).join(" "))))
        }
        (When::Mention, Event::Message { to_bot, reply_to_bot, .. }) => *to_bot && !*reply_to_bot,
        (When::ReplyToBot, Event::Message { reply_to_bot, .. }) => *reply_to_bot,
        (When::Media { kind }, Event::Message { media: Some(m), .. }) => kind.as_ref().is_none_or(|k| k == m),
        // Once per quiet spell: not again until somebody has spoken.
        (When::Inactive { hours }, Event::Inactive { hours: quiet }) => {
            quiet >= hours && last.is_none_or(|l| f.last_activity.is_some_and(|a| a > l))
        }
        (When::Time { at }, Event::Tick) => schedule::minutes(at).is_some_and(|m| {
            let (day, _) = schedule::local(f.tz, f.now);
            // Never looks back more than ten minutes, so a restart does not replay the day.
            let from = f.prev.max(f.now - 600);
            [day - 1, day].iter().map(|d| schedule::day_start(f.tz, *d) + m as i64 * 60).any(|t| t > from && t <= f.now)
        }),
        (When::MoodChange { to }, Event::MoodChange { mood }) => to.is_none_or(|t| t == *mood),
        (When::Reaction { emoji }, Event::Reaction { emoji: got }) => emoji.as_ref().is_none_or(|e| e == got),
        _ => false,
    }
}

fn holds(c: &If, ev: &Event, f: &Facts) -> bool {
    match c {
        If::Topic { is } => f.topic.eq_ignore_ascii_case(is),
        If::Mood { is } => f.mood == *is,
        If::Contains { text } => matches!(ev, Event::Message { text: t, .. } if phrase_in(t, text)),
        If::Calm => !f.serious,
        If::Busy { per_minute } => f.per_minute >= *per_minute,
        If::PostsToday { below } => f.posts_today < *below,
    }
}

/// Follows one rule and records every step. `roll` is 0..100.
pub fn trace(r: &Rule, ev: &Event, f: &Facts, last: Option<i64>, roll: f64) -> Trace {
    let s = &r.spec;
    let mut checks = vec![];
    let mut say = |label: String, ok: bool| {
        checks.push(Check { label, ok });
        ok
    };
    let (_, minute) = schedule::local(f.tz, f.now);
    let mut go = say("trigger matches".into(), triggered(&s.when, ev, f, last));
    go &= say("enabled for this group".into(), s.groups.is_empty() || s.groups.contains(&f.group));
    if s.days != [true; 7] {
        go &= say("active today".into(), s.days[schedule::weekday(f.tz, f.now)]);
    }
    if let Some(w) = &s.window {
        go &= say(
            format!("between {} and {}", w.from, w.to),
            schedule::within(minute, schedule::minutes(&w.from).unwrap_or(0), schedule::minutes(&w.to).unwrap_or(0)),
        );
    }
    if s.cooldown_min > 0 {
        go &= say("cooldown is over".into(), last.is_none_or(|l| f.now - l >= s.cooldown_min as i64 * 60));
    }
    if s.probability < 100 {
        go &= say(format!("{}% chance", s.probability), roll < s.probability as f64);
    }
    // Every condition is listed, even after one fails, so the owner sees all of them in the tester.
    let mut all = true;
    for c in &s.conditions {
        let label = match c {
            If::Topic { is } => format!("topic is {is}"),
            If::Mood { is } => format!("mood is {}", is.name()),
            If::Contains { text } => format!("contains \"{text}\""),
            If::Calm => "conversation is not serious".into(),
            If::Busy { per_minute } => format!("at least {per_minute} messages a minute"),
            If::PostsToday { below } => format!("fewer than {below} posts today"),
        };
        all &= say(label, holds(c, ev, f));
    }
    let (branch, actions) = match (go, all) {
        (true, true) if !s.then.is_empty() => (Branch::Then, s.then.clone()),
        (true, false) if !s.otherwise.is_empty() => (Branch::Else, s.otherwise.clone()),
        _ => (Branch::None, vec![]),
    };
    Trace { rule: r.id, name: r.name.clone(), checks, branch, actions }
}

/// Mood changes made by rules can start other rules. This many links is enough for anything sensible.
pub const MAX_DEPTH: u8 = 2;
/// Fires allowed per group in one minute, whatever the rules say.
pub const MAX_PER_MINUTE: i64 = 6;

/// Which rules fire, in priority order. A rule that says "remain silent" stops everything after it.
pub fn plan(rules: &[Rule], ev: &Event, f: &Facts, last: &HashMap<i64, i64>, depth: u8, rng: &mut impl Rng) -> Vec<Trace> {
    let mut out = vec![];
    if depth > MAX_DEPTH {
        return out;
    }
    for r in rules.iter().filter(|r| r.enabled) {
        let t = trace(r, ev, f, last.get(&r.id).copied(), rng.random_range(0.0..100.0));
        if t.branch == Branch::None {
            continue;
        }
        let stop = t.actions.contains(&Act::Silent);
        out.push(t);
        if stop || out.len() == 3 {
            break;
        }
    }
    out
}

/// Loads enabled and disabled rules in priority order.
pub async fn load(db: &Db) -> Result<Vec<Rule>> {
    let rows: Vec<(i64, String, bool, i64, String)> =
        sqlx::query_as("SELECT id, name, enabled, position, spec FROM rules ORDER BY position, id").fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, name, enabled, position, spec)| {
            Some(Rule { id, name, enabled, position, spec: serde_json::from_str(&spec).ok()? })
        })
        .collect())
}

/// Evaluates every rule for a live event and records the ones that fire.
pub async fn fire(db: &Db, ev: &Event, f: &Facts, depth: u8, rng: &mut (impl Rng + Send)) -> Result<Vec<Trace>> {
    let rules = load(db).await?;
    if rules.is_empty() {
        return Ok(vec![]);
    }
    let last: HashMap<i64, i64> =
        sqlx::query_as::<_, (i64, i64)>("SELECT rule_id, max(at) FROM rule_fires WHERE group_id = ? GROUP BY rule_id")
            .bind(f.group)
            .fetch_all(db)
            .await?
            .into_iter()
            .collect();
    let recent: i64 = sqlx::query_scalar("SELECT count(*) FROM rule_fires WHERE group_id = ? AND at > ?")
        .bind(f.group)
        .bind(f.now - 60)
        .fetch_one(db)
        .await?;
    let mut got = plan(&rules, ev, f, &last, depth, rng);
    got.truncate((MAX_PER_MINUTE - recent).max(0) as usize);
    for t in &got {
        sqlx::query("INSERT INTO rule_fires VALUES (?,?,?)").bind(t.rule).bind(f.group).bind(f.now).execute(db).await?;
    }
    sqlx::query("DELETE FROM rule_fires WHERE at < ?").bind(f.now - 31 * DAY).execute(db).await?;
    Ok(got)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Conflict {
    pub a: i64,
    pub b: i64,
    pub why: String,
}

/// Pairs of enabled rules that would work against each other, and mood rules that chase each other in a circle.
pub fn conflicts(rules: &[Rule]) -> Vec<Conflict> {
    let on: Vec<&Rule> = rules.iter().filter(|r| r.enabled).collect();
    let mut out = vec![];
    let words = |k: &[String]| k.iter().flat_map(|w| text::words(w)).collect::<std::collections::HashSet<_>>();
    let same_moment = |a: &When, b: &When| match (a, b) {
        (When::Text { contains: x }, When::Text { contains: y }) => norm(x).contains(&norm(y)) || norm(y).contains(&norm(x)),
        (When::Keyword { any: x }, When::Keyword { any: y }) => !words(x).is_disjoint(&words(y)),
        (When::Text { contains: x }, When::Keyword { any: y }) | (When::Keyword { any: y }, When::Text { contains: x }) => {
            !words(std::slice::from_ref(x)).is_disjoint(&words(y))
        }
        (When::Time { at: x }, When::Time { at: y }) => x == y,
        (When::Media { kind: x }, When::Media { kind: y }) => x.is_none() || y.is_none() || x == y,
        (When::MoodChange { to: x }, When::MoodChange { to: y }) => x.is_none() || y.is_none() || x == y,
        (When::Reaction { emoji: x }, When::Reaction { emoji: y }) => x.is_none() || y.is_none() || x == y,
        (When::Mention, When::Mention) | (When::ReplyToBot, When::ReplyToBot) | (When::Inactive { .. }, When::Inactive { .. }) => true,
        _ => false,
    };
    let overlap = |a: &Spec, b: &Spec| {
        let groups = a.groups.is_empty() || b.groups.is_empty() || a.groups.iter().any(|g| b.groups.contains(g));
        let hours = match (&a.window, &b.window) {
            (Some(x), Some(y)) => {
                let m = |s: &str| schedule::minutes(s).unwrap_or(0);
                (0..1440).step_by(5).any(|t| schedule::within(t, m(&x.from), m(&x.to)) && schedule::within(t, m(&y.from), m(&y.to)))
            }
            _ => true,
        };
        groups && hours && a.days.iter().zip(&b.days).any(|(x, y)| *x && *y)
    };
    let mood = |s: &Spec| s.then.iter().find_map(|a| if let Act::Mood { mood, .. } = a { Some(*mood) } else { None });
    for (i, a) in on.iter().enumerate() {
        for b in &on[i + 1..] {
            if !same_moment(&a.spec.when, &b.spec.when) || !overlap(&a.spec, &b.spec) {
                continue;
            }
            let (sa, sb) = (a.spec.then.iter().any(Act::sends), b.spec.then.iter().any(Act::sends));
            let (qa, qb) = (a.spec.then.contains(&Act::Silent), b.spec.then.contains(&Act::Silent));
            let why = if qa && sb {
                Some(format!("\"{}\" says stay silent, so \"{}\" never gets to speak at the same moment", a.name, b.name))
            } else if sa && qb {
                Some(format!("\"{}\" speaks before \"{}\" can keep it silent. Move the silent rule up", a.name, b.name))
            } else if matches!((mood(&a.spec), mood(&b.spec)), (Some(x), Some(y)) if x != y) {
                Some(format!("both change the mood at the same moment, and \"{}\" wins", b.name))
            } else if sa && sb && a.spec.probability == 100 && b.spec.probability == 100 {
                Some("both send something for the same trigger, so the group gets two messages".into())
            } else {
                None
            };
            out.extend(why.map(|why| Conflict { a: a.id, b: b.id, why }));
        }
    }
    // Mood rules as a graph: an edge means "this rule's new mood triggers that rule".
    let sets = |r: &Rule| {
        r.spec
            .then
            .iter()
            .chain(&r.spec.otherwise)
            .filter_map(|a| if let Act::Mood { mood, .. } = a { Some(*mood) } else { None })
            .collect::<Vec<_>>()
    };
    let next = |r: &Rule| -> Vec<&Rule> {
        let m = sets(r);
        on.iter()
            .filter(|n| matches!(&n.spec.when, When::MoodChange { to } if m.iter().any(|x| to.is_none_or(|t| t == *x))))
            .copied()
            .collect()
    };
    for r in on.iter().filter(|r| matches!(r.spec.when, When::MoodChange { .. })) {
        let (mut seen, mut todo) = (vec![], next(r));
        while let Some(n) = todo.pop() {
            if n.id == r.id {
                let b = seen.last().copied().unwrap_or(r.id);
                if !out.iter().any(|c| c.why.contains("circle") && (c.a == b || c.b == r.id)) {
                    out.push(Conflict {
                        a: r.id,
                        b,
                        why: "these mood rules trigger each other in a circle. The bot stops after a few steps".into(),
                    });
                }
                break;
            }
            if !seen.contains(&n.id) {
                seen.push(n.id);
                todo.extend(next(n));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{SeedableRng, rngs::StdRng};
    use serde_json::json;

    const NOW: i64 = 1_800_000_000; // Friday 11:00 in Istanbul

    fn rule(id: i64, spec: serde_json::Value) -> Rule {
        let spec: Spec = serde_json::from_value(spec).unwrap();
        spec.validate().unwrap();
        Rule { id, name: format!("r{id}"), enabled: true, position: id, spec }
    }
    fn facts() -> Facts {
        Facts {
            group: 1,
            now: NOW,
            prev: NOW - 30,
            tz: chrono_tz::Europe::Istanbul,
            mood: Mood::Chill,
            topic: "roblox".into(),
            serious: false,
            per_minute: 1.0,
            posts_today: 2,
            last_activity: Some(NOW - 7 * 3600),
        }
    }
    fn msg(t: &str) -> Event {
        Event::Message { text: t.into(), to_bot: false, reply_to_bot: false, media: None }
    }
    fn run(r: &[Rule], ev: &Event, f: &Facts, last: &[(i64, i64)]) -> Vec<Trace> {
        plan(r, ev, f, &last.iter().copied().collect(), 0, &mut StdRng::seed_from_u64(1))
    }

    #[test]
    fn examples_from_the_brief() {
        let r = [
            rule(1, json!({"when": {"type": "text", "contains": "trust me bro"}, "then": [{"type": "reply"}]})),
            rule(2, json!({"when": {"type": "keyword", "any": ["Roblox"]}, "then": [{"type": "sticker", "emotion": "Gaming"}]})),
            rule(3, json!({"when": {"type": "inactive", "hours": 6}, "then": [{"type": "meme", "category": null}]})),
            rule(4, json!({"when": {"type": "time", "at": "00:00"}, "then": [{"type": "mood", "mood": "sleepy", "hours": 8}]})),
        ];
        let f = facts();
        assert_eq!(run(&r, &msg("Just trust me, bro!"), &f, &[])[0].rule, 1);
        assert_eq!(run(&r, &msg("ROBLOX!!"), &f, &[])[0].actions, vec![Act::Sticker { emotion: "Gaming".into() }]);
        assert!(run(&r, &msg("robloxian"), &f, &[]).is_empty(), "whole words only");
        assert_eq!(run(&r, &Event::Inactive { hours: 7.0 }, &f, &[])[0].rule, 3);
        assert!(run(&r, &Event::Inactive { hours: 9.0 }, &f, &[(3, NOW - 3600)]).is_empty(), "once per quiet spell");
        let midnight = schedule::day_start(f.tz, schedule::local(f.tz, NOW).0);
        let at = |now: i64, prev: i64| run(&r, &Event::Tick, &Facts { now, prev, ..facts() }, &[]).len();
        assert_eq!(
            (at(midnight + 10, midnight - 20), at(midnight + 40, midnight + 10), at(midnight + 5 * 3600, midnight - 100)),
            (1, 0, 0),
            "exactly once, never replayed after downtime"
        );
    }

    #[test]
    fn conditions_choose_the_branch() {
        let r = [rule(
            1,
            json!({"when": {"type": "keyword", "any": ["win"]}, "if": [{"type": "topic", "is": "roblox"}, {"type": "calm"}], "then": [{"type": "joke"}], "else": [{"type": "silent"}]}),
        )];
        let f = facts();
        assert_eq!(run(&r, &msg("i win"), &f, &[])[0].branch, Branch::Then);
        assert_eq!(run(&r, &msg("i win"), &Facts { serious: true, ..facts() }, &[])[0].branch, Branch::Else);
        assert!(run(&r, &msg("hello"), &f, &[]).is_empty());
    }

    #[test]
    fn limits() {
        let f = facts();
        let cd = [rule(1, json!({"when": {"type": "mention"}, "then": [{"type": "reply"}], "cooldown_min": 10}))];
        let ev = Event::Message { text: "x".into(), to_bot: true, reply_to_bot: false, media: None };
        assert!(run(&cd, &ev, &f, &[(1, NOW - 60)]).is_empty());
        assert_eq!(run(&cd, &ev, &f, &[(1, NOW - 601)]).len(), 1);
        let window =
            [rule(1, json!({"when": {"type": "mention"}, "then": [{"type": "reply"}], "window": {"from": "22:00", "to": "06:00"}}))];
        assert!(run(&window, &ev, &f, &[]).is_empty());
        let other = [rule(1, json!({"when": {"type": "mention"}, "then": [{"type": "reply"}], "groups": [9]}))];
        assert!(run(&other, &ev, &f, &[]).is_empty());
        let p = [rule(1, json!({"when": {"type": "mention"}, "then": [{"type": "reply"}], "probability": 30}))];
        let mut rng = StdRng::seed_from_u64(5);
        let n = (0..2000).filter(|_| !plan(&p, &ev, &f, &HashMap::new(), 0, &mut rng).is_empty()).count();
        assert!((500..700).contains(&n), "{n}");
        assert!(plan(&cd, &ev, &f, &HashMap::new(), MAX_DEPTH + 1, &mut rng).is_empty(), "loop prevention");
    }

    #[test]
    fn silence_wins_by_priority() {
        let r = [
            rule(1, json!({"when": {"type": "keyword", "any": ["exam"]}, "then": [{"type": "silent"}]})),
            rule(2, json!({"when": {"type": "keyword", "any": ["exam"]}, "then": [{"type": "joke"}]})),
        ];
        assert_eq!(run(&r, &msg("exam tomorrow"), &facts(), &[]).len(), 1);
        let c = conflicts(&r);
        assert!(c.len() == 1 && c[0].why.contains("never gets to speak"), "{c:?}");
    }

    #[test]
    fn finds_conflicts_and_circles() {
        let r = [
            rule(1, json!({"when": {"type": "mood_change", "to": "sleepy"}, "then": [{"type": "mood", "mood": "chaotic", "hours": 1}]})),
            rule(2, json!({"when": {"type": "mood_change", "to": "chaotic"}, "then": [{"type": "mood", "mood": "sleepy", "hours": 1}]})),
            rule(3, json!({"when": {"type": "time", "at": "10:00"}, "then": [{"type": "joke"}], "groups": [1]})),
            rule(4, json!({"when": {"type": "time", "at": "10:00"}, "then": [{"type": "joke"}], "groups": [2]})),
        ];
        let c = conflicts(&r);
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].why.contains("circle"));
    }

    #[test]
    fn rejects_bad_rules() {
        for bad in [
            json!({"when": {"type": "text", "contains": ""}, "then": [{"type": "joke"}]}),
            json!({"when": {"type": "mention"}, "then": []}),
            json!({"when": {"type": "time", "at": "25:00"}, "then": [{"type": "joke"}]}),
            json!({"when": {"type": "mention"}, "then": [{"type": "delay", "seconds": 999999}]}),
        ] {
            assert!(serde_json::from_value::<Spec>(bad.clone()).unwrap().validate().is_err(), "{bad}");
        }
        assert!(
            serde_json::from_value::<Spec>(json!({"when": {"type": "mention"}, "then": [{"type": "run_command", "cmd": "calc"}]})).is_err(),
            "unknown actions cannot be stored"
        );
    }

    #[tokio::test]
    async fn live_firing_is_recorded_and_capped() {
        let db = crate::db::memory().await.unwrap();
        for i in 0..9 {
            sqlx::query("INSERT INTO rules(name, spec, position, created_at) VALUES ('r', ?, ?, 0)")
                .bind(json!({"when": {"type": "mention"}, "then": [{"type": "joke"}]}).to_string())
                .bind(i)
                .execute(&db)
                .await
                .unwrap();
        }
        let ev = Event::Message { text: "x".into(), to_bot: true, reply_to_bot: false, media: None };
        let mut n = 0;
        for _ in 0..5 {
            n += fire(&db, &ev, &facts(), 0, &mut StdRng::seed_from_u64(1)).await.unwrap().len();
        }
        assert_eq!(n as i64, MAX_PER_MINUTE);
    }
}
