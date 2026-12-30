//! Long-term memory: storage with consent, retrieval, natural-language requests, contradictions and expiry.
//!
//! Consent values: `explicit` (the member said "remember that..."), `granted` (the member opted in to
//! being remembered), `approved` (the owner approved a group reference), `pending` (suggested, unused
//! until approved) and `temporary` (a short-lived derived hint, never a stored preference).
use crate::DAY;
use crate::db::Db;
use crate::lexicon::Situation;
use crate::settings::GroupSettings;
use crate::text::{self, norm};
use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Memory {
    pub id: i64,
    pub group_id: i64,
    pub member_id: Option<i64>,
    pub kind: String,
    pub key: String,
    pub value: String,
    pub consent: String,
    pub confidence: f64,
    pub created_at: i64,
    pub confirmed_at: i64,
    pub expires_at: Option<i64>,
}
const COLS: &str = "id, group_id, member_id, kind, key, value, consent, confidence, created_at, confirmed_at, expires_at";

#[derive(Clone, Debug, sqlx::FromRow, Serialize, Deserialize)]
pub struct Member {
    pub group_id: i64,
    pub user_id: i64,
    pub name: String,
    pub username: Option<String>,
    pub avatar: Option<String>,
    pub consent: String,
    pub roast: bool,
    pub stickers: bool,
    pub contact: String,
    pub last_seen: Option<i64>,
}

pub async fn member(db: &Db, group: i64, user: i64) -> Result<Option<Member>> {
    Ok(sqlx::query_as("SELECT * FROM members WHERE group_id = ? AND user_id = ?").bind(group).bind(user).fetch_optional(db).await?)
}

pub async fn touch_member(db: &Db, group: i64, user: i64, name: &str, username: Option<&str>, now: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO members(group_id, user_id, name, username, last_seen) VALUES (?,?,?,?,?)
         ON CONFLICT(group_id, user_id) DO UPDATE SET name = excluded.name, username = excluded.username, last_seen = excluded.last_seen",
    )
    .bind(group)
    .bind(user)
    .bind(name)
    .bind(username)
    .bind(now)
    .execute(db)
    .await?;
    Ok(())
}

pub struct New<'a> {
    pub group: i64,
    pub member: Option<i64>,
    pub kind: &'a str,
    pub key: &'a str,
    pub value: &'a str,
    pub consent: &'a str,
    pub confidence: f64,
    pub expires_at: Option<i64>,
}

/// Stores a memory, or refreshes the existing one that says the same thing. Refuses anything that
/// looks like a credential or a sensitive personal fact, whoever asks.
pub async fn store(db: &Db, m: New<'_>, now: i64) -> Result<Option<i64>> {
    let value = text::clean(m.value, 200);
    if value.is_empty() || !storable(&value) {
        return Ok(None);
    }
    let same: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, value FROM memories WHERE group_id = ? AND member_id IS ? AND kind = ? AND (key = ? OR key = '')")
            .bind(m.group)
            .bind(m.member)
            .bind(m.kind)
            .bind(m.key)
            .fetch_all(db)
            .await?;
    if let Some((id, _)) = same.iter().find(|(_, v)| (!m.key.is_empty() && m.kind == "claim") || text::similarity(v, &value) > 0.85) {
        sqlx::query("UPDATE memories SET value = ?, confirmed_at = ?, expires_at = ?, consent = ?, confidence = min(1.0, confidence + 0.1) WHERE id = ?")
            .bind(&value)
            .bind(now)
            .bind(m.expires_at)
            .bind(m.consent)
            .bind(id)
            .execute(db)
            .await?;
        return Ok(Some(*id));
    }
    let id = sqlx::query("INSERT INTO memories(group_id, member_id, kind, key, value, consent, confidence, created_at, confirmed_at, expires_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
        .bind(m.group)
        .bind(m.member)
        .bind(m.kind)
        .bind(m.key)
        .bind(&value)
        .bind(m.consent)
        .bind(m.confidence)
        .bind(now)
        .bind(now)
        .bind(m.expires_at)
        .execute(db)
        .await?
        .last_insert_rowid();
    Ok(Some(id))
}

static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(password|passcode|pin (code|number)|credit card|iban|cvv|social security|ssn|passport|address is|live at|phone number|\d{7,}|gay|lesbian|bisexual|trans(gender)?|muslim|christian|jewish|atheist|kurdish|arab|pregnant|hiv|adhd|autis\w+|bipolar|depress\w+|anxiety|therapy|diagnos\w+|medication|disab\w+|salary|debt|vote[ds]? for)\b",
    )
    .expect("valid pattern")
});

pub fn storable(value: &str) -> bool {
    !crate::secrets::has_secret(value) && !SENSITIVE.is_match(&norm(value)) && !crate::lexicon::INJECTION.is_match(&norm(value))
}

/// Memories the bot may use right now for this member and group, best match first.
/// `query_vec` enables semantic ranking; without it, full-text ranking is used.
pub async fn recall(
    db: &Db,
    group: i64,
    member: Option<i64>,
    query: &str,
    query_vec: Option<(&str, &[f32])>,
    limit: usize,
    now: i64,
) -> Result<Vec<(Memory, f32)>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        m: Memory,
        embedding: Option<Vec<u8>>,
        embed_model: Option<String>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, group_id, member_id, kind, key, value, consent, confidence, created_at, confirmed_at, expires_at, embedding, embed_model FROM memories
         WHERE group_id = ?1 AND consent <> 'pending' AND (expires_at IS NULL OR expires_at > ?3) AND (member_id IS NULL OR member_id = ?2) ORDER BY confirmed_at DESC LIMIT 400",
    )
    .bind(group)
    .bind(member)
    .bind(now)
    .fetch_all(db)
    .await?;
    let terms: Vec<String> = text::keywords(query).into_iter().map(|k| format!("\"{}\"*", k.replace('"', ""))).collect();
    let lexical: std::collections::HashMap<i64, f32> = if terms.is_empty() {
        Default::default()
    } else {
        let hits: Vec<(i64, f64)> =
            sqlx::query_as("SELECT m.id, bm25(memories_fts) FROM memories_fts JOIN memories m ON m.id = memories_fts.rowid WHERE memories_fts MATCH ? AND m.group_id = ? LIMIT 50").bind(terms.join(" OR ")).bind(group).fetch_all(db).await?;
        // bm25 is negative, more negative is better.
        hits.into_iter().map(|(id, r)| (id, (0.45 + (-r as f32) / 8.0).clamp(0.45, 1.0))).collect()
    };
    let mut out: Vec<(Memory, f32)> = rows
        .into_iter()
        .filter_map(|r| {
            let mut s = lexical.get(&r.m.id).copied().unwrap_or(0.0);
            if let (Some((model, q)), Some(e), Some(em)) = (query_vec, &r.embedding, &r.embed_model)
                && em == model
            {
                s = s.max(cosine(q, &unpack(e)));
            }
            (s >= 0.4).then_some((s * (0.6 + 0.4 * r.m.confidence as f32), r.m)).map(|(s, m)| (m, s))
        })
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.truncate(limit);
    Ok(out)
}

pub fn pack(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}
fn unpack(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
}
fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (dot, na, nb) = a.iter().zip(b).fold((0.0, 0.0, 0.0), |(d, x, y), (p, q)| (d + p * q, x + p * p, y + q * q));
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na.sqrt() * nb.sqrt()) }
}

// ---------------------------------------------------------------- natural-language requests

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Request {
    Remember {
        what: String,
    },
    Recall,
    ForgetAll,
    /// Drop what this member said in the last `days` days (0 = today, 1 = yesterday).
    ForgetSaid {
        from: i64,
        to: i64,
    },
    ForgetThing {
        what: String,
    },
    Outdated,
    NoRoast,
    RoastOk,
    NoStickers,
    StickersOk,
    LeaveAlone,
    LessContact,
    ContactOk,
    OptIn,
    OptOut,
}

macro_rules! re {
    ($e:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($e).expect("valid pattern"));
        &*R
    }};
}

/// Understands requests about memory and boundaries. No commands needed.
/// `to_other` is true when the message is aimed at another member, in which case it is not for us.
pub fn parse_request(raw: &str, to_bot: bool, to_other: bool, tz: chrono_tz::Tz, now: i64) -> Option<Request> {
    if to_other && !to_bot {
        return None;
    }
    let full = norm(raw);
    // The bot's username can be anything, so a mention in front is dropped by its shape.
    let full = if to_bot { re!(r"^@\w+[,: ]*").replace(&full, "").to_string() } else { full };
    let n = re!(r"^(hey |ok |yo |pls |please |bro |bot |hey bot |@?trustmebro\w*[,: ]*)+").replace(&full, "").to_string();
    let n = n.trim_end_matches(['.', '!', ' ']).to_string();
    // Longer messages are conversation, not a request, unless aimed at the bot.
    if text::words(&n).len() > 22 && !to_bot {
        return None;
    }
    if re!(r"\b(you can|its ok to|its fine to|feel free to|go ahead and|start) (roast|roasting) me\b|\broast me\b.*\b(again|its fine|i dont mind)\b").is_match(&n) {
        return Some(Request::RoastOk);
    }
    if re!(r"\b(dont|do not|stop|never|no more|quit) (roast|roasting|roasts|making fun of|clowning)\b( me)?").is_match(&n) {
        return Some(Request::NoRoast);
    }
    if re!(r"\byou can (send|use) (me )?stickers\b|\bstickers are (fine|ok) (again|now)\b").is_match(&n) {
        return Some(Request::StickersOk);
    }
    if re!(r"\b(stop|dont|do not|no more|quit) (sending |send |with )?(me )?(the |these |those |any )?stickers?\b").is_match(&n) {
        return Some(Request::NoStickers);
    }
    if re!(r"\byou can (talk|reply|respond) to me\b|\btalk to me again\b").is_match(&n) {
        return Some(Request::ContactOk);
    }
    if re!(r"\b(forget|delete|erase|remove|wipe) (everything|all|anything)( of it)?( (you know|you have|you remember|you saved|thats saved))? ?(about|on) me\b|\bforget me\b|\bdelete my (data|memories|info)\b").is_match(&n) {
        return Some(Request::ForgetAll);
    }
    if re!(r"\b(dont|do not|stop|never) (remember|remembering|store|storing|save|saving|track|tracking) (anything |stuff |things )?(about |on )?(me|my)\b").is_match(&n) {
        return Some(Request::OptOut);
    }
    if re!(r"\b(leave me alone|(dont|do not|stop) (talk|talking|reply|replying|respond|responding|message|messaging) (to )?me|ignore me)\b")
        .is_match(&n)
    {
        return Some(Request::LeaveAlone);
    }
    if re!(r"\b(talk|reply|respond) (to )?me less\b|\bstop replying so much\b|\byou (talk|reply) too much\b").is_match(&n) {
        return Some(Request::LessContact);
    }
    if re!(
        r"\bwhat (do|did|all do) you (remember|know|have saved|have) (about|on) me\b|\bwhat have you (saved|stored|remembered) about me\b"
    )
    .is_match(&n)
    {
        return Some(Request::Recall);
    }
    if let Some(c) = re!(r"\bforget (what|everything|the stuff|the things|all) (i|that i) (said|told you|wrote|sent)( (today|yesterday|last night|this week|earlier|before|just now|last week))?").captures(&n) {
        let (day, _) = crate::schedule::local(tz, now);
        let start = |d: i64| crate::schedule::day_start(tz, d);
        let (from, to) = match c.get(5).map(|m| m.as_str()) {
            Some("yesterday") => (start(day - 1), start(day)),
            Some("last night") => (start(day) - 6 * 3600, start(day) + 6 * 3600),
            Some("this week") => (now - 7 * DAY, now + 1),
            Some("last week") => (now - 14 * DAY, now - 6 * DAY),
            Some("today" | "earlier" | "just now" | "before") => (start(day), now + 1),
            _ => (0, now + 1),
        };
        return Some(Request::ForgetSaid { from, to });
    }
    if re!(r"\b(thats|that is|its|this is) (not|no longer) (true|right|correct|accurate)( anymore| any more)?\b|\bnot true anymore\b|\bi dont (like|play|do) that anymore\b").is_match(&n) && (to_bot || n.contains("anymore")) {
        return Some(Request::Outdated);
    }
    if re!(r"^(you can |u can )?(remember|learn about|get to know) me\b|\byou can (remember|save|learn) (stuff|things|anything|what i (say|like))( about me)?\b").is_match(&n) {
        return Some(Request::OptIn);
    }
    if let Some(c) =
        re!(r"^(?:can you |could you )?(?:remember|dont forget|keep in mind|note)(?: that| this)?:? ((?:i|im|my|ive|we|our)\b.{2,160})$")
            .captures(&n)
    {
        return Some(Request::Remember { what: c[1].trim().to_string() });
    }
    if to_bot && let Some(c) = re!(r"^forget (?:that |about )?((?:i|im|my|the)\b.{2,80})$").captures(&n) {
        return Some(Request::ForgetThing { what: c[1].trim().to_string() });
    }
    None
}

/// Turns "i like horror games" into the third person so it reads correctly in a prompt or a list.
pub fn third_person(s: &str) -> String {
    let n = norm(s);
    let mut out: Vec<String> = vec![];
    for (i, w) in n.split(' ').enumerate() {
        out.push(
            match w {
                "i" if i == 0 => continue,
                "i" => "they",
                "im" => "is",
                "ive" => "has",
                "my" => "their",
                "me" => "them",
                "mine" => "theirs",
                "am" => "is",
                "like" | "love" | "hate" | "play" | "prefer" | "want" | "need" | "live" | "enjoy" | "own" | "know" if i == 1 => {
                    out.push(format!("{w}s"));
                    continue;
                }
                "have" if i == 1 => "has",
                "dont" if i == 1 => "does not",
                w => w,
            }
            .to_string(),
        );
    }
    out.join(" ")
}

fn preference_kind(what: &str) -> (&'static str, &'static str) {
    let n = norm(what);
    let topic = crate::classify::topic_of(&n);
    if n.contains("short") && (n.contains("repl") || n.contains("answer")) {
        ("preference", "response_length")
    } else if n.contains("sticker") {
        ("preference", "stickers")
    } else if matches!(topic.as_str(), "gaming" | "roblox") {
        ("preference", "favorite_games")
    } else if n.contains("joke") || n.contains("humor") || n.contains("meme") {
        ("preference", "humor")
    } else {
        ("interest", "")
    }
}

/// Carries out a request and returns what the bot should say back.
pub async fn apply_request(db: &Db, group: i64, user: i64, req: &Request, s: &GroupSettings, now: i64) -> Result<String> {
    let set = |col: &'static str| match col {
        "roast0" => "UPDATE members SET roast = 0 WHERE group_id = ? AND user_id = ?",
        "roast1" => "UPDATE members SET roast = 1 WHERE group_id = ? AND user_id = ?",
        "stickers0" => "UPDATE members SET stickers = 0 WHERE group_id = ? AND user_id = ?",
        "stickers1" => "UPDATE members SET stickers = 1 WHERE group_id = ? AND user_id = ?",
        "none" => "UPDATE members SET contact = 'none' WHERE group_id = ? AND user_id = ?",
        "less" => "UPDATE members SET contact = 'less' WHERE group_id = ? AND user_id = ?",
        "normal" => "UPDATE members SET contact = 'normal' WHERE group_id = ? AND user_id = ?",
        "granted" => "UPDATE members SET consent = 'granted' WHERE group_id = ? AND user_id = ?",
        _ => "UPDATE members SET consent = 'denied' WHERE group_id = ? AND user_id = ?",
    };
    let run = |sql: &'static str| sqlx::query(sql).bind(group).bind(user).execute(db);
    let pick = |a: [&str; 3]| a[(now as usize / 7 + user as usize) % 3].to_string();
    Ok(match req {
        Request::NoRoast => {
            run(set("roast0")).await?;
            pick(["fair enough no more roasts", "noted youre off the menu", "understood youre safe now"])
        }
        Request::RoastOk => {
            run(set("roast1")).await?;
            pick(["you asked for this", "bold decision", "noted this will be fun"])
        }
        Request::NoStickers => {
            run(set("stickers0")).await?;
            pick(["ok no more stickers", "fair enough stickers retired", "understood words only"])
        }
        Request::StickersOk => {
            run(set("stickers1")).await?;
            pick(["stickers are back", "noted", "the stickers missed you"])
        }
        Request::LeaveAlone => {
            run(set("none")).await?;
            pick(["fair enough", "understood ill stay out of it", "ok ill leave you alone"])
        }
        Request::LessContact => {
            run(set("less")).await?;
            pick(["fair enough ill talk less", "noted", "ok turning it down"])
        }
        Request::ContactOk => {
            run(set("normal")).await?;
            pick(["ok im back", "noted", "i was getting quiet"])
        }
        Request::OptIn => {
            run(set("granted")).await?;
            pick([
                "ok ill remember things you share say forget me to undo it",
                "noted ill keep track say forget me whenever",
                "deal say forget me if you change your mind",
            ])
        }
        Request::OptOut => {
            run(set("denied")).await?;
            sqlx::query("DELETE FROM memories WHERE group_id = ? AND member_id = ?").bind(group).bind(user).execute(db).await?;
            pick(["ok nothing gets saved about you", "understood memory is off for you", "fair enough no notes on you"])
        }
        Request::ForgetAll => {
            run("DELETE FROM memories WHERE group_id = ? AND member_id = ?").await?;
            run("DELETE FROM messages WHERE group_id = ? AND user_id = ?").await?;
            // Opt-outs survive on purpose: forgetting someone must not make the bot start roasting them again.
            run(set("denied")).await?;
            pick(["done who are you again", "gone all of it", "wiped nice to meet you"])
        }
        Request::ForgetSaid { from, to } => {
            for sql in [
                "DELETE FROM messages WHERE group_id = ? AND user_id = ? AND at >= ? AND at < ?",
                "DELETE FROM memories WHERE group_id = ? AND member_id = ? AND created_at >= ? AND created_at < ?",
            ] {
                sqlx::query(sql).bind(group).bind(user).bind(from).bind(to).execute(db).await?;
            }
            pick(["forgot it already", "gone", "what did you say again exactly"])
        }
        Request::ForgetThing { what } => {
            let mine: Vec<(i64, String)> = sqlx::query_as("SELECT id, value FROM memories WHERE group_id = ? AND member_id = ?")
                .bind(group)
                .bind(user)
                .fetch_all(db)
                .await?;
            let mut n = 0;
            for (id, v) in mine {
                if text::overlap(&third_person(what), &v) >= 0.5 {
                    n += 1;
                    sqlx::query("DELETE FROM memories WHERE id = ?").bind(id).execute(db).await?;
                }
            }
            if n > 0 { pick(["forgotten", "gone", "done"]) } else { "i didnt have that saved".into() }
        }
        Request::Outdated => {
            // The memory the bot just used, otherwise the member's most recently confirmed one.
            let used: Option<String> = sqlx::query_scalar("SELECT memory_ids FROM sent WHERE group_id = ? AND target_user = ? AND memory_ids <> '[]' AND at > ? ORDER BY id DESC LIMIT 1")
                .bind(group)
                .bind(user)
                .bind(now - DAY)
                .fetch_optional(db)
                .await?;
            let id = match used.and_then(|u| serde_json::from_str::<Vec<i64>>(&u).ok()).and_then(|v| v.first().copied()) {
                Some(id) => Some(id),
                None => {
                    sqlx::query_scalar("SELECT id FROM memories WHERE group_id = ? AND member_id = ? ORDER BY confirmed_at DESC LIMIT 1")
                        .bind(group)
                        .bind(user)
                        .fetch_optional(db)
                        .await?
                }
            };
            match id {
                Some(id) => {
                    sqlx::query("DELETE FROM memories WHERE id = ? AND member_id = ?").bind(id).bind(user).execute(db).await?;
                    pick(["my bad i removed it", "ok corrected", "my bad forgetting that now"])
                }
                None => "i dont have anything saved about that".into(),
            }
        }
        Request::Remember { what } => {
            let (kind, key) = preference_kind(what);
            let value = third_person(what);
            let expires_at = Some(now + s.personality.memory_days as i64 * DAY);
            match store(
                db,
                New { group, member: Some(user), kind, key, value: &value, consent: "explicit", confidence: 1.0, expires_at },
                now,
            )
            .await?
            {
                Some(_) => pick(["noted", "got it ill remember that", "saved say forget it whenever"]),
                None => "id rather not store something that personal".into(),
            }
        }
        Request::Recall => {
            let mine: Vec<String> = sqlx::query_scalar("SELECT value FROM memories WHERE group_id = ? AND member_id = ? AND consent IN ('explicit','granted') AND (expires_at IS NULL OR expires_at > ?) ORDER BY confirmed_at DESC LIMIT 6")
                .bind(group)
                .bind(user)
                .bind(now)
                .fetch_all(db)
                .await?;
            if mine.is_empty() {
                pick(["nothing saved about you", "absolutely nothing youre a mystery", "no notes on you say remember me if you want that"])
            } else {
                format!("i have this\n{}\nsay forget everything about me to wipe it", mine.join("\n"))
            }
        }
    })
}

// ---------------------------------------------------------------- claims and contradictions

/// A small derived fact ("said they were quitting roblox") that a later message can contradict.
pub fn claim_of(raw: &str, sit: Option<Situation>) -> Option<(String, String)> {
    let n = norm(raw);
    match sit? {
        Situation::Quit => {
            let c = re!(r"(?:done with|finished with|done playing|never playing|deleting|uninstalling|quitting|deleted|uninstalled|quit|never touching|never drinking|never eating) (?:the |this |my )?([a-z0-9]+(?: (?:again|forever|for good))?)").captures(&n)?;
            let thing = c[1].split(' ').next()?.to_string();
            (thing.len() > 2 && !["it", "this", "that", "everything", "life", "him", "her", "you", "them"].contains(&thing.as_str()))
                .then(|| (format!("quit:{thing}"), format!("said they were done with {thing}")))
        }
        Situation::Sleep if n.contains("early") || n.contains("going to") || n.contains("heading") => {
            Some(("sleep".into(), "said they were going to sleep".into()))
        }
        Situation::Loss if n.contains("rank") || n.contains("game") || n.contains("match") => {
            Some(("losing".into(), "keeps losing ranked games".into()))
        }
        Situation::Procrastinate if n.contains("study") || n.contains("homework") || n.contains("exam") => {
            Some(("study".into(), "said they would study".into()))
        }
        _ => None,
    }
}

/// Finds a stored claim that this new message playfully contradicts.
pub async fn contradiction(db: &Db, group: i64, user: i64, raw: &str, now: i64) -> Result<Option<Memory>> {
    let n = norm(raw);
    let sql = "SELECT id, group_id, member_id, kind, key, value, consent, confidence, created_at, confirmed_at, expires_at FROM memories WHERE group_id = ? AND member_id = ? AND kind = 'claim' AND (expires_at IS NULL OR expires_at > ?) ORDER BY confirmed_at DESC LIMIT 20";
    let claims: Vec<Memory> = sqlx::query_as(sql).bind(group).bind(user).bind(now).fetch_all(db).await?;
    debug_assert!(sql.contains(COLS));
    Ok(claims.into_iter().find(|c| {
        let age = now - c.confirmed_at;
        match c.key.split_once(':') {
            Some(("quit", thing)) => {
                age > 1800
                    && n.contains(thing)
                    && re!(r"\b(anyone|play|playing|wanna|want|lets|join|installing|downloading|reinstall\w*|bought|love|back|again|on)\b")
                        .is_match(&n)
                    && !re!(r"\b(quit\w*|delet\w+|uninstall\w*|done with|never|hate)\b").is_match(&n)
            }
            _ if c.key == "sleep" => (2400..10 * 3600).contains(&age),
            // Losing again is consistent, not a contradiction.
            _ if c.key == "losing" => {
                age > 6 * 3600
                    && re!(r"\b(ranked|won|win|queue)\b").is_match(&n)
                    && !re!(r"\b(lost|losing|lose)\b").is_match(&n)
                    && crate::lexicon::situation(&n).is_none_or(|s| s.0 != Situation::Loss)
            }
            _ if c.key == "study" => {
                (900..12 * 3600).contains(&age) && re!(r"\b(play|game|gaming|ranked|netflix|bored|watching)\b").is_match(&n)
            }
            _ => false,
        }
    }))
}

/// Counts short phrases and suggests one as an inside joke once several people keep using it.
pub async fn note_phrase(db: &Db, group: i64, user: i64, raw: &str, now: i64) -> Result<Option<String>> {
    let w = text::words(raw);
    let phrase = w.join(" ");
    if !(2..=6).contains(&w.len())
        || text::keywords(raw).len() < 2
        || crate::lexicon::situation(&phrase).is_some()
        || !storable(&phrase)
        || crate::safety::blocked(&phrase).is_some()
    {
        return Ok(None);
    }
    let prev: Option<(i64, String)> = sqlx::query_as("SELECT n, users FROM phrases WHERE group_id = ? AND phrase = ?")
        .bind(group)
        .bind(&phrase)
        .fetch_optional(db)
        .await?;
    let (n, mut users): (i64, Vec<i64>) = prev.map(|(n, u)| (n + 1, serde_json::from_str(&u).unwrap_or_default())).unwrap_or((1, vec![]));
    if !users.contains(&user) && users.len() < 8 {
        users.push(user);
    }
    sqlx::query("INSERT INTO phrases VALUES (?,?,?,?,?) ON CONFLICT(group_id, phrase) DO UPDATE SET n = excluded.n, users = excluded.users, last_at = excluded.last_at")
        .bind(group)
        .bind(&phrase)
        .bind(n)
        .bind(serde_json::to_string(&users)?)
        .bind(now)
        .execute(db)
        .await?;
    if n < 4 || users.len() < 2 {
        return Ok(None);
    }
    let known: i64 = sqlx::query_scalar("SELECT count(*) FROM memories WHERE group_id = ? AND kind = 'joke' AND value = ?")
        .bind(group)
        .bind(&phrase)
        .fetch_one(db)
        .await?;
    if known > 0 {
        return Ok(None);
    }
    store(
        db,
        New {
            group,
            member: None,
            kind: "joke",
            key: "",
            value: &phrase,
            consent: "pending",
            confidence: 0.6,
            expires_at: Some(now + 30 * DAY),
        },
        now,
    )
    .await?;
    Ok(Some(phrase))
}

#[derive(Default, Debug, Serialize)]
pub struct Swept {
    pub memories: u64,
    pub messages: u64,
}

/// Removes everything past its retention period.
pub async fn sweep(db: &Db, group: i64, s: &GroupSettings, now: i64) -> Result<Swept> {
    let memories = sqlx::query("DELETE FROM memories WHERE group_id = ? AND expires_at IS NOT NULL AND expires_at <= ?")
        .bind(group)
        .bind(now)
        .execute(db)
        .await?
        .rows_affected();
    let mut messages = sqlx::query("DELETE FROM messages WHERE group_id = ? AND at < ?")
        .bind(group)
        .bind(now - s.raw_retention_hours as i64 * 3600)
        .execute(db)
        .await?
        .rows_affected();
    messages += sqlx::query(
        "DELETE FROM messages WHERE group_id = ?1 AND id NOT IN (SELECT id FROM messages WHERE group_id = ?1 ORDER BY id DESC LIMIT ?2)",
    )
    .bind(group)
    .bind(s.personality.context_window.max(40) as i64)
    .execute(db)
    .await?
    .rows_affected();
    sqlx::query("DELETE FROM phrases WHERE group_id = ? AND last_at < ?").bind(group).bind(now - 7 * DAY).execute(db).await?;
    Ok(Swept { memories, messages })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Europe::Istanbul;

    const NOW: i64 = 1_800_000_000;

    async fn setup() -> Db {
        let db = crate::db::memory().await.unwrap();
        for g in [1, 2] {
            sqlx::query("INSERT INTO groups(id, title, joined_at) VALUES (?, 'g', 0)").bind(g).execute(&db).await.unwrap();
            touch_member(&db, g, 10, "alex", None, NOW).await.unwrap();
        }
        db
    }

    fn req(s: &str) -> Option<Request> {
        parse_request(s, false, false, Istanbul, NOW)
    }

    #[test]
    fn understands_the_requests_from_the_brief() {
        assert_eq!(req("remember that i like horror games"), Some(Request::Remember { what: "i like horror games".into() }));
        assert_eq!(req("don't roast me"), Some(Request::NoRoast));
        assert!(matches!(req("forget what i said yesterday"), Some(Request::ForgetSaid { from, to }) if to - from == DAY && to <= NOW));
        assert_eq!(req("stop sending me stickers"), Some(Request::NoStickers));
        assert_eq!(req("what do you remember about me"), Some(Request::Recall));
        assert_eq!(req("thats not true anymore"), Some(Request::Outdated));
        assert_eq!(req("forget everything about me"), Some(Request::ForgetAll));
        assert_eq!(req("leave me alone"), Some(Request::LeaveAlone));
        assert_eq!(req("you can roast me again"), Some(Request::RoastOk));
        assert_eq!(req("remember me"), Some(Request::OptIn));
        assert_eq!(req("dont remember anything about me"), Some(Request::OptOut));
        for s in [
            "i remember that game",
            "do you remember when we lost",
            "that roast chicken was good",
            "no stickers left in the store",
            "i forgot my keys",
        ] {
            assert_eq!(req(s), None, "{s}");
        }
        assert_eq!(parse_request("dont roast me", false, true, Istanbul, NOW), None, "aimed at another member");
        let named = |s: &str, to_bot| parse_request(s, to_bot, !to_bot, Istanbul, NOW);
        assert_eq!(
            named("@Some_Bot0 remember that i like horror games", true),
            Some(Request::Remember { what: "i like horror games".into() }),
            "any username"
        );
        assert_eq!(named("@Some_Bot0, hey remember me", true), Some(Request::OptIn));
        assert_eq!(named("@alex remember me", false), None, "said to someone else");
    }

    #[test]
    fn third_person_reads_naturally() {
        assert_eq!(third_person("i like horror games"), "likes horror games");
        assert_eq!(third_person("my favorite game is elden ring"), "their favorite game is elden ring");
        assert_eq!(third_person("im learning guitar"), "is learning guitar");
    }

    #[tokio::test]
    async fn remember_recall_and_forget() {
        let db = setup().await;
        let s = GroupSettings::default();
        apply_request(&db, 1, 10, &Request::Remember { what: "i like horror games".into() }, &s, NOW).await.unwrap();
        let hits = recall(&db, 1, Some(10), "any good horror game tonight", None, 5, NOW).await.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits[0].0.kind.as_str(), hits[0].0.key.as_str(), hits[0].0.consent.as_str()),
            ("preference", "favorite_games", "explicit")
        );
        assert!(recall(&db, 2, Some(10), "horror", None, 5, NOW).await.unwrap().is_empty(), "other groups must not see it");
        assert!(recall(&db, 1, Some(11), "horror", None, 5, NOW).await.unwrap().is_empty(), "other members must not see it");
        assert!(recall(&db, 1, Some(10), "horror", None, 5, NOW + 31 * DAY).await.unwrap().is_empty(), "expired");
        apply_request(&db, 1, 10, &Request::NoRoast, &s, NOW).await.unwrap();
        apply_request(&db, 1, 10, &Request::ForgetAll, &s, NOW).await.unwrap();
        assert!(recall(&db, 1, Some(10), "horror", None, 5, NOW).await.unwrap().is_empty());
        let m = member(&db, 1, 10).await.unwrap().unwrap();
        assert!(!m.roast, "opt-outs survive a wipe");
        assert_eq!(m.consent, "denied");
    }

    #[tokio::test]
    async fn refuses_secrets_and_sensitive_facts() {
        let db = setup().await;
        let s = GroupSettings::default();
        for w in ["my password is hunter22", "i have depression", "my phone number is 5551234567", "im muslim"] {
            let r = apply_request(&db, 1, 10, &Request::Remember { what: w.into() }, &s, NOW).await.unwrap();
            assert!(r.contains("rather not"), "{w}: {r}");
        }
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM memories").fetch_one(&db).await.unwrap();
        assert_eq!(n, 0);
    }

    #[tokio::test]
    async fn contradictions_from_the_brief() {
        let db = setup().await;
        let say = |t: &'static str| claim_of(t, crate::lexicon::situation(&norm(t)).map(|s| s.0));
        for t in ["im deleting roblox forever", "im going to sleep early"] {
            let (key, value) = say(t).unwrap();
            store(
                &db,
                New {
                    group: 1,
                    member: Some(10),
                    kind: "claim",
                    key: &key,
                    value: &value,
                    consent: "temporary",
                    confidence: 0.7,
                    expires_at: Some(NOW + 4 * DAY),
                },
                NOW,
            )
            .await
            .unwrap();
        }
        let c = contradiction(&db, 1, 10, "anyone wanna play roblox", NOW + 3 * DAY).await.unwrap().unwrap();
        assert_eq!(c.key, "quit:roblox");
        assert_eq!(contradiction(&db, 1, 10, "anyone awake", NOW + 4 * 3600).await.unwrap().unwrap().key, "sleep");
        assert!(contradiction(&db, 1, 11, "anyone wanna play roblox", NOW + 3 * DAY).await.unwrap().is_none(), "someone else's claim");
        assert!(contradiction(&db, 1, 10, "roblox is bad im done with roblox", NOW + 3 * DAY).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn inside_jokes_wait_for_approval() {
        let db = setup().await;
        let mut got = None;
        for i in 0..5 {
            got = note_phrase(&db, 1, 10 + i % 2, "purple toaster incident", NOW + i).await.unwrap().or(got);
        }
        assert_eq!(got.as_deref(), Some("purple toaster incident"));
        assert!(recall(&db, 1, None, "purple toaster", None, 5, NOW).await.unwrap().is_empty(), "pending memories are not used");
    }

    #[tokio::test]
    async fn semantic_ranking_uses_vectors_of_the_same_model() {
        let db = setup().await;
        let id = store(
            &db,
            New {
                group: 1,
                member: None,
                kind: "topic",
                key: "",
                value: "loves spooky titles",
                consent: "approved",
                confidence: 1.0,
                expires_at: None,
            },
            NOW,
        )
        .await
        .unwrap()
        .unwrap();
        sqlx::query("UPDATE memories SET embedding = ?, embed_model = 'm' WHERE id = ?")
            .bind(pack(&[1.0, 0.0]))
            .bind(id)
            .execute(&db)
            .await
            .unwrap();
        assert_eq!(recall(&db, 1, None, "horror", Some(("m", &[0.9, 0.1])), 5, NOW).await.unwrap().len(), 1);
        assert!(recall(&db, 1, None, "horror", Some(("other", &[0.9, 0.1])), 5, NOW).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn sweep_applies_retention() {
        let db = setup().await;
        for i in 0..100_i64 {
            sqlx::query("INSERT INTO messages(group_id, tg_id, user_id, name, text, at) VALUES (1, ?, 10, 'a', 'x', ?)")
                .bind(i)
                .bind(NOW - 200 * 3600 + i * 7200)
                .execute(&db)
                .await
                .unwrap();
        }
        let r = sweep(&db, 1, &GroupSettings::default(), NOW).await.unwrap();
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM messages").fetch_one(&db).await.unwrap();
        assert_eq!(left as u64 + r.messages, 100);
        assert!(left <= 40, "{left} left");
    }
}
