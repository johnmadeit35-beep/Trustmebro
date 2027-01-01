//! An isolated world with invented groups and people, so everything can be tried without a token or a key.
//! It has its own database file, its link delivers nowhere, and every name in it is made up.
use crate::library::{self, New};
use crate::media;
use crate::originals::Assets;
use crate::worker::Item;
use crate::world::World;
use crate::{now, originals};
use anyhow::Result;
use rand::{Rng, SeedableRng, rngs::StdRng, seq::IndexedRandom};
use serde_json::{Value, json};
use std::sync::Arc;
use tmb_brain::{DAY, GroupSettings, Incoming, schedule};

/// id, title, preset, topics, busy hours factor
const GROUPS: [(i64, &str, &str, [&str; 4], f64); 4] = [
    (-100200300401, "Ranked Despair Support Group (demo)", "Certified Troll", ["gaming", "food", "memes", "sleep"], 1.0),
    (-100200300402, "Semicolon Survivors (demo)", "Balanced", ["programming", "work", "gaming", "sleep"], 0.7),
    (-100200300403, "Cats With Opinions (demo)", "Philosophical", ["animals", "food", "memes", "music"], 0.45),
    (-100200300404, "Midnight Homework Club (demo)", "Gaming Friend", ["school", "sleep", "roblox", "food"], 0.6),
];
/// id, name, username, home groups (index)
const PEOPLE: [(i64, &str, &str, [usize; 2]); 12] = [
    (900001, "Waffle", "demo_waffle", [0, 3]),
    (900002, "Pixel", "demo_pixel", [0, 1]),
    (900003, "Nimbus", "demo_nimbus", [0, 2]),
    (900004, "Toast", "demo_toast", [0, 2]),
    (900005, "Gizmo", "demo_gizmo", [1, 0]),
    (900006, "Echo", "demo_echo", [1, 2]),
    (900007, "Static", "demo_static", [1, 3]),
    (900008, "Biscuit", "demo_biscuit", [2, 3]),
    (900009, "Comet", "demo_comet", [2, 0]),
    (900010, "Mango", "demo_mango", [3, 1]),
    (900011, "Turbo", "demo_turbo", [3, 0]),
    (900012, "Pickle", "demo_pickle", [3, 2]),
];

/// Little scripted conversations. A line starting with `@` is aimed at the bot.
const SCENES: &[(usize, &[&str])] = &[
    (0, &["i lost again", "how many today", "15", "@trustmebro say something nice to him"]),
    (0, &["this game is dead im uninstalling", "see you tomorrow", "no fr this time"]),
    (0, &["who wants to queue", "me in 5", "last time you said 5 it was 40"]),
    (0, &["bro i am literally cracked at this game", "you were 0 and 12", "warmup"]),
    (0, &["@trustmebro are you even real", "he ignores you too lol"]),
    (0, &["the update nerfed my main", "your main was the problem", "delete this"]),
    (0, &["pizza or burger for tonight", "pizza", "you always say pizza"]),
    (1, &["it works on my machine", "ship your machine then", "@trustmebro whats the difference between tcp and udp"]),
    (1, &["i fixed the bug", "which one", "the one i made yesterday"]),
    (1, &["who pushed to main", "not me", "the log says you", "the log is lying"]),
    (1, &["i will learn rust this weekend trust me bro", "you said that in march"]),
    (1, &["standup in 5", "im sitting", "same"]),
    (1, &["why is the build slow", "because it hates you"]),
    (2, &["my cat judged me for eating at 2am", "the cat is right", "i know"]),
    (2, &["he sat on the keyboard and sent an email", "was it a good email", "better than mine"]),
    (2, &["@trustmebro do cats know they are cats", "asking the real questions"]),
    (2, &["guess who knocked over the plant", "the cat", "no me"]),
    (2, &["new cat tree arrived he loves the box"]),
    (3, &["homework is due at midnight", "its 11 40", "plenty of time"]),
    (3, &["did anyone do question 4", "there was a question 4"]),
    (3, &["im going to sleep early today", "sure", "trust me bro"]),
    (3, &["roblox after the exam", "roblox during the exam", "teacher blocked it"]),
    (3, &["@trustmebro is it bad to study 10 minutes before the test"]),
    (3, &["i passed the exam", "no way", "with a 51"]),
];

const JOKES: &[&str] = &[
    "my keyboard has a favorite key\nit is escape",
    "i asked the loading bar how it was doing\nit said 99 percent",
    "why did the wifi break up with the router\ntoo many dropped conversations",
    "i put my alarm in another room\nnow the other room wakes up on time",
    "parallel lines have so much in common\nits a shame they never meet",
    "my plants are thriving\nthey are plastic",
];

pub async fn fill(w: &World) -> Result<()> {
    let db = &w.db;
    let at = now();
    let mut r = StdRng::seed_from_u64(20260707);
    let mut tx = db.begin().await?;
    for (i, (id, title, preset, topics, busy)) in GROUPS.iter().enumerate() {
        let p = tmb_brain::settings::PRESETS.iter().find(|p| p.0 == *preset).map(|p| p.2.clone()).unwrap_or_default();
        let settings = json!({"preset": preset, "personality": p, "quiet_from": if i == 3 { "03:00" } else { "01:00" }});
        let perms = json!({"text": true, "photos": i != 2, "videos": true, "stickers": true, "gifs": true, "admin": i == 1, "reads_all": true, "sees_reactions": i == 1, "checked": at});
        sqlx::query("INSERT INTO groups(id, title, kind, permissions, settings, joins, joined_at, last_activity, told) VALUES (?,?,'supergroup',?,?,1,?,?,1)")
            .bind(id).bind(title).bind(perms.to_string()).bind(settings.to_string()).bind(at - (20 + i as i64 * 9) * DAY).bind(at - r.random_range(60..3000)).execute(&mut *tx).await?;
        let here: Vec<_> = PEOPLE.iter().filter(|p| p.3.contains(&i)).collect();
        for (k, m) in here.iter().enumerate() {
            let (consent, contact) = match k {
                0 => ("granted", "normal"),
                1 => ("denied", "less"),
                _ => ("unknown", "normal"),
            };
            sqlx::query(
                "INSERT INTO members(group_id, user_id, name, username, consent, roast, contact, last_seen) VALUES (?,?,?,?,?,?,?,?)",
            )
            .bind(id)
            .bind(m.0)
            .bind(m.1)
            .bind(m.2)
            .bind(consent)
            .bind(k != 1)
            .bind(contact)
            .bind(at - r.random_range(100..90_000))
            .execute(&mut *tx)
            .await?;
        }
        // Two weeks of aggregate history, with evenings busier than mornings.
        for h in 0..14 * 24 {
            let t = at - h * 3600;
            let hour = (schedule::local(chrono_tz::Europe::Istanbul, t).1 / 60) as i64;
            let curve = match hour {
                2..8 => 0.05,
                8..12 => 0.35,
                12..17 => 0.6,
                17..20 => 0.9,
                _ => 1.3,
            };
            let n = (r.random_range(4.0..26.0) * curve * busy) as i64;
            if n > 0 {
                sqlx::query("INSERT OR IGNORE INTO activity VALUES (?,?,?)").bind(id).bind(t / 3600).bind(n).execute(&mut *tx).await?;
            }
        }
        for d in 0..14 {
            for (k, t) in topics.iter().enumerate() {
                sqlx::query("INSERT OR IGNORE INTO topics VALUES (?,?,?,?)")
                    .bind(id)
                    .bind(at / DAY - d)
                    .bind(t)
                    .bind(r.random_range(3..14) * (4 - k as i64))
                    .execute(&mut *tx)
                    .await?;
            }
            for _ in 0..(22.0 * busy) as i64 + 6 {
                let t = at - d * DAY - r.random_range(60..DAY);
                let (act, conf) = *[
                    ("REMAIN_SILENT", 0.0),
                    ("REMAIN_SILENT", 0.0),
                    ("REMAIN_SILENT", 0.0),
                    ("REPLY", 0.86),
                    ("PLAYFUL_ROAST", 0.82),
                    ("ANSWER", 0.91),
                    ("STICKER", 0.78),
                    ("REACTION", 0.74),
                    ("QUESTION", 0.7),
                    ("CALLBACK", 0.88),
                ]
                .choose(&mut r)
                .expect("not empty");
                let silent = act == "REMAIN_SILENT";
                let why = if silent {
                    *[
                        "not a good moment to interrupt",
                        "cooldown is active",
                        "the idea was not good enough to interrupt for",
                        "nothing worth saying",
                    ]
                    .choose(&mut r)
                    .expect("not empty")
                } else {
                    *["they spoke to the bot", "clear opening after a confident claim", "a genuine question", "fits the running joke"]
                        .choose(&mut r)
                        .expect("not empty")
                };
                let ms = r.random_range(420..2900);
                sqlx::query("INSERT INTO decisions(group_id, at, trigger, action, summary, confidence, relevance, humor, risk, topic, tone, provider, model, latency_ms, delivered) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
                    .bind(id).bind(t).bind(if r.random_bool(0.6) { "direct" } else { "spontaneous" }).bind(act).bind(why).bind(conf).bind(r.random_range(0.4..0.98)).bind(r.random_range(0.3..0.9)).bind(r.random_range(0.0..0.2))
                    .bind(topics.choose(&mut r)).bind("playful").bind("Demo").bind("scripted").bind(ms).bind(!silent).execute(&mut *tx).await?;
                if !silent {
                    let score: f64 = *[0.0, 0.0, 0.0, 1.0, 1.0, -1.0].choose(&mut r).expect("not empty");
                    sqlx::query("INSERT INTO sent(group_id, tg_id, at, kind, origin, text, topic, score) VALUES (?,?,?,?,?,?,?,?)")
                        .bind(id)
                        .bind(0)
                        .bind(t)
                        .bind(act.to_lowercase())
                        .bind(if r.random_bool(0.7) { "direct" } else { "spontaneous" })
                        .bind("")
                        .bind(topics.choose(&mut r))
                        .bind(score)
                        .execute(&mut *tx)
                        .await?;
                    if score != 0.0 {
                        sqlx::query("INSERT INTO feedback(at, group_id, signal, value, source) VALUES (?,?,?,?,'member')")
                            .bind(t)
                            .bind(id)
                            .bind(if score > 0.0 { "positive_reply" } else { "negative_reply" })
                            .bind(score)
                            .execute(&mut *tx)
                            .await?;
                    }
                }
                let ok = !r.random_bool(0.04);
                sqlx::query("INSERT INTO usage(at, provider, model, role, ok, latency_ms, tokens_in, tokens_out, estimated, group_id, error) VALUES (?,'Demo','scripted','primary',?,?,?,?,1,?,?)")
                    .bind(t).bind(ok).bind(ms).bind(r.random_range(700..1500)).bind(r.random_range(20..90)).bind(id).bind((!ok).then_some("simulated timeout")).execute(&mut *tx).await?;
            }
            for (kind, cat) in [
                ("video", "animals"),
                ("video", "unexpected"),
                ("picture", "relatable"),
                ("meme", "programming"),
                ("joke", "random"),
                ("sticker", ""),
            ] {
                if r.random_bool(0.75) {
                    let score = r.random_range(-1..=3) as f64;
                    sqlx::query("INSERT INTO sent(group_id, tg_id, at, kind, origin, category, score) VALUES (?,0,?,?,'schedule',?,?)")
                        .bind(id)
                        .bind(at - d * DAY - r.random_range(60..DAY))
                        .bind(kind)
                        .bind(cat)
                        .bind(score)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
        for (scope, key, up, down, plays) in [
            ("category", "relatable", 9.0, 2.0, 18),
            ("category", "animals", 12.0, 1.0, 15),
            ("category", "programming", if i == 1 { 14.0 } else { 2.0 }, 3.0, 12),
            ("category", "random", 4.0, 6.0, 14),
            ("category", "unexpected", 6.0, 2.0, 9),
            ("behavior", "playful_roast", 11.0, 3.0, 20),
            ("behavior", "spontaneous", 7.0, 4.0, 22),
            ("behavior", "reply", 15.0, 3.0, 40),
            ("behavior", "sticker", 8.0, 1.0, 13),
            ("topic", topics[0], 9.0, 2.0, 0),
            ("topic", topics[1], 5.0, 2.0, 0),
        ] {
            sqlx::query("INSERT INTO weights VALUES (?,?,?,?,?,?)")
                .bind(id)
                .bind(scope)
                .bind(key)
                .bind(up * r.random_range(0.6..1.2))
                .bind(down)
                .bind(plays)
                .execute(&mut *tx)
                .await?;
        }
    }
    let lore: [(usize, Option<i64>, &str, &str, &str, &str, f64, Option<i64>); 14] = [
        (0, None, "joke", "", "waffle is always in 5 minutes", "approved", 0.95, None),
        (0, None, "joke", "", "the desk fan has a higher rank than us", "approved", 0.9, None),
        (0, None, "joke", "", "warmup", "pending", 0.5, Some(14)),
        (0, Some(900001), "preference", "nickname", "likes to be called captain waffle", "granted", 1.0, Some(28)),
        (0, Some(900001), "claim", "quit", "said they are done with the game forever", "granted", 0.7, Some(20)),
        (0, Some(900003), "claim", "win", "said they would reach gold this week", "temporary", 0.6, Some(2)),
        (1, None, "joke", "", "the log is lying", "approved", 0.92, None),
        (1, None, "fact", "", "deploys are never done on fridays here", "approved", 1.0, None),
        (1, Some(900005), "preference", "response_length", "prefers short replies", "granted", 1.0, Some(25)),
        (2, None, "joke", "", "the cat has signing authority", "approved", 0.88, None),
        (2, None, "fact", "", "monday is cat picture day", "approved", 1.0, None),
        (3, None, "joke", "", "question 4 does not exist", "approved", 0.93, None),
        (3, Some(900010), "claim", "sleep", "said they would sleep early", "temporary", 0.7, Some(1)),
        (3, None, "event", "", "exam week started", "temporary", 0.8, Some(4)),
    ];
    for (g, member, kind, key, value, consent, conf, days) in lore {
        let t = at - r.random_range(3600..5 * DAY);
        sqlx::query("INSERT INTO memories(group_id, member_id, kind, key, value, consent, confidence, created_at, confirmed_at, expires_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(GROUPS[g].0).bind(member).bind(kind).bind(key).bind(value).bind(consent).bind(conf).bind(t).bind(t).bind(days.map(|d| at + d * DAY)).execute(&mut *tx).await?;
    }
    tx.commit().await?;

    for j in JOKES {
        library::add(
            w,
            New {
                kind: "joke".into(),
                body: j.to_string(),
                category: "random".into(),
                license: "original".into(),
                approved: true,
                ..Default::default()
            },
        )
        .await?;
    }
    let captions = [
        "one more game\nsaid the man at 4am",
        "the code works\nnobody touch anything",
        "me opening the fridge\nfor the sixth time with lower standards",
        "homework due at midnight\nits 11 58 and i feel alive",
        "my sleep schedule\nis more of a suggestion",
        "fixing one bug\nmeeting his eleven cousins",
    ];
    for (i, c) in captions.iter().enumerate() {
        let cat = ["gaming", "programming", "relatable", "school", "relatable", "programming"][i];
        let Ok(png) = originals::card(c) else { break };
        let ready = w.core.media.picture(png, &w.files).await?;
        // The last two wait in the approval queue, so that page has something to do.
        library::add(
            w,
            New {
                kind: "meme".into(),
                title: c.replace('\n', " / "),
                category: cat.into(),
                license: "original".into(),
                approved: i < 4,
                ready: Some(ready),
                ..Default::default()
            },
        )
        .await?;
    }
    for f in Assets::iter().filter(|f| f.starts_with("demo/") && f.ends_with(".mp4")) {
        let Some(a) = Assets::get(&f) else { continue };
        let name = media::unique("mp4");
        let t = w.core.media.temp("mp4");
        tokio::fs::write(&t.0, &a.data).await?;
        // Works without FFmpeg too, just without a preview picture.
        let ready = match w.core.media.clip(&t.0, &w.files, false).await {
            Ok(r) => r,
            Err(_) => {
                tokio::fs::write(w.files.join(&name), &a.data).await?;
                media::Ready {
                    file: name,
                    mime: "video/mp4",
                    size: a.data.len() as i64,
                    width: 720,
                    height: 720,
                    duration: Some(4.0),
                    sha256: media::sha256(&a.data),
                    ..Default::default()
                }
            }
        };
        let title = f.trim_start_matches("demo/").trim_end_matches(".mp4").replace('-', " ");
        library::add(
            w,
            New {
                kind: "video".into(),
                title,
                category: "absurd".into(),
                license: "original".into(),
                approved: true,
                ready: Some(ready),
                ..Default::default()
            },
        )
        .await?;
    }
    // Ties the invented history to the real demo stickers and media, so charts, calendar and rankings agree with each other.
    for sql in [
        "UPDATE sent SET sticker_id = (SELECT s.id FROM stickers s ORDER BY (s.id * 31 + sent.id * 17) % 23, s.id LIMIT 1) WHERE kind = 'sticker'",
        "UPDATE stickers SET uses = (SELECT count(*) FROM sent WHERE sticker_id = stickers.id), last_used = (SELECT max(at) FROM sent WHERE sticker_id = stickers.id)",
        "UPDATE sent SET content_id = (SELECT c.id FROM content c WHERE c.status = 'approved' AND c.kind = CASE sent.kind WHEN 'picture' THEN 'meme' ELSE sent.kind END ORDER BY (c.id * 13 + sent.id) % 7, c.id LIMIT 1) WHERE origin = 'schedule' AND kind <> 'sticker'",
        "INSERT INTO schedule(group_id, kind, due_at, status, content_id, done_at) SELECT group_id, CASE kind WHEN 'meme' THEN 'picture' ELSE kind END, at, 'sent', content_id, at FROM sent WHERE origin = 'schedule' AND kind <> 'sticker'",
    ] {
        sqlx::query(sql).execute(&w.db).await?;
    }
    Ok(())
}

/// Lets the invented people talk, so the live pages have something to show.
pub async fn chatter(w: Arc<World>) -> Result<()> {
    let mut r = StdRng::from_os_rng();
    let mut last: i64 = sqlx::query_scalar("SELECT coalesce(max(tg_id), 1) FROM messages").fetch_one(&w.db).await?;
    let mut scene = r.random_range(0..SCENES.len());
    loop {
        w.nap(r.random_range(6..25)).await;
        let (g, lines) = SCENES[scene];
        scene = (scene + r.random_range(1..SCENES.len())) % SCENES.len();
        let here: Vec<_> = PEOPLE.iter().filter(|p| p.3.contains(&g)).collect();
        let first = r.random_range(0..here.len());
        for (i, l) in lines.iter().enumerate() {
            if w.stop.is_cancelled() {
                return Ok(());
            }
            let who = here[(first + if i % 2 == 0 { 0 } else { 1 + (i % 3) / 2 }) % here.len()];
            // The demo link hands out the bot's numbers from the same counter.
            if let crate::link::Link::Demo(n) = &w.link {
                last = n.fetch_add(1, std::sync::atomic::Ordering::Relaxed).max(last + 1);
            }
            w.dispatch(Item {
                msg: Incoming {
                    group: GROUPS[g].0,
                    tg_id: last,
                    user_id: who.0,
                    name: who.1.into(),
                    username: Some(who.2.into()),
                    text: l.trim_start_matches('@').into(),
                    kind: "text".into(),
                    at: now(),
                    to_bot: l.starts_with('@'),
                    ..Default::default()
                },
                media: None,
                parent: None,
                topic: None,
                fresh: true,
            });
            w.nap(r.random_range(3..9)).await;
        }
    }
}

/// Used by the dashboard's preview card. Shows what a personality sounds like without any model.
pub fn preview_settings(p: Value) -> GroupSettings {
    GroupSettings::merged(&GroupSettings::default(), &json!({ "personality": p }))
}
