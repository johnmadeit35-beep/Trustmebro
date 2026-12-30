//! Sticker packs, uploads and sending. Animated files are checked before anything draws them.
use crate::events::Level;
use crate::link::{Fail, File, Item, Link, Tg, To};
use crate::media::{self, Sniffed, sniff};
use crate::originals::Assets;
use crate::world::{TelegramCfg, World};
use crate::{library, now};
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::Read;
use teloxide::prelude::*;
use tmb_brain::engine::Sent;
use tmb_brain::stickers::{COLLECTIONS, Sticker};
use tmb_brain::text;

/// `https://t.me/addstickers/Name`, `tg://addstickers?set=Name` or just the name.
pub fn pack_name(link: &str) -> Option<String> {
    let l = link.trim();
    let name = l.rsplit_once("addstickers/").or_else(|| l.rsplit_once("addstickers?set=")).map_or(l, |x| x.1);
    let name = name.split(['?', '&', '/', '#']).next().unwrap_or("");
    let ok = (1..=64).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then(|| name.to_string())
}

/// A sensible first guess from the emoji its author chose. The owner can change it.
pub fn guess(emoji: &str) -> (&'static str, &'static [&'static str]) {
    let has = |set: &str| emoji.chars().any(|c| set.contains(c) && c != '\u{FE0F}');
    match () {
        _ if has("😂🤣😹😆😁😄") => ("Laughing", &["Laughing"]),
        _ if has("💀☠⚰") => ("Skull", &["Skull", "Disappointed"]),
        _ if has("😭😢🥲😿🥺") => ("Crying", &["Crying"]),
        _ if has("🤨🧐👀😏") => ("Suspicious", &["Suspicious"]),
        _ if has("😡😠🤬👿😤") => ("Angry", &["Angry"]),
        _ if has("😞😔😩😫🙄😒👎🤦") => ("Disappointed", &["Disappointed"]),
        _ if has("😱😨😲🤯😳") => ("Shocked", &["Shocked", "Bro what"]),
        _ if has("🤔😕😵🫤❓") => ("Confused", &["Confused", "Bro what"]),
        _ if has("🎉🥳👏🏆🎊👍") => ("Congratulations", &["Congratulations"]),
        _ if has("👨🍳🔥🍲🥘") => ("Cooking", &["Cooking"]),
        _ if has("🎬🍿🚬🎥✋") => ("Absolute cinema", &["Absolute cinema"]),
        _ if has("😐😑😶🤖🗿") => ("NPC", &["NPC"]),
        _ if has("🎮🕹👾") => ("Gaming", &["Gaming"]),
        _ if has("🤪🧠🫨🤡") => ("Brainrot", &["Brainrot"]),
        _ => ("Custom", &[]),
    }
}

/// Unpacks a TGS file and refuses everything a sticker has no use for: scripts, outside files, text, odd sizes.
pub fn read_tgs(b: &[u8]) -> Result<Value> {
    if b.len() > 64 << 10 {
        bail!("animated stickers can be at most 64 KB");
    }
    let mut raw = vec![];
    flate2::read::GzDecoder::new(b).take((4 << 20) + 1).read_to_end(&mut raw).context("this animated sticker is damaged")?;
    if raw.len() > 4 << 20 {
        bail!("this animated sticker unpacks into far too much data");
    }
    let v: Value = serde_json::from_slice(&raw).context("this animated sticker is damaged")?;
    let n = |k: &str| v[k].as_f64().unwrap_or(-1.0);
    if n("w") != 512.0 || n("h") != 512.0 {
        bail!("animated stickers must be 512 by 512");
    }
    if !(1.0..=60.0).contains(&n("fr")) || !(0.0..=3.05).contains(&((n("op") - n("ip")) / n("fr"))) {
        bail!("animated stickers can run for at most 3 seconds at 60 frames a second");
    }
    fn walk(v: &Value) -> Result<()> {
        match v {
            Value::Object(o) => {
                if o.get("x").is_some_and(Value::is_string) {
                    bail!("this sticker contains a script and was refused");
                }
                if o.get("p").is_some_and(Value::is_string) || o.get("u").is_some_and(|u| u.as_str().is_some_and(|u| !u.is_empty())) {
                    bail!("this sticker points to an outside file and was refused");
                }
                o.values().try_for_each(walk)
            }
            Value::Array(a) => a.iter().try_for_each(walk),
            _ => Ok(()),
        }
    }
    walk(&v)?;
    let layers = v["layers"]
        .as_array()
        .into_iter()
        .chain(v["assets"].as_array().into_iter().flatten().filter_map(|a| a["layers"].as_array()))
        .flatten();
    if layers.into_iter().any(|l| !matches!(l["ty"].as_i64(), Some(0 | 1 | 3 | 4))) {
        bail!("this sticker uses a layer type Telegram does not draw");
    }
    Ok(v)
}

/// Checks and converts an uploaded file. Returns the format, the final bytes and, when known, the emoji.
async fn normalise(w: &World, bytes: Vec<u8>) -> Result<(&'static str, Vec<u8>)> {
    match sniff(&bytes) {
        Some(t) if t.is_image() => Ok(("webp", w.core.media.webp_sticker(bytes).await?)),
        Some(Sniffed::Gzip) => {
            read_tgs(&bytes)?;
            Ok(("tgs", bytes))
        }
        Some(t) if t.is_clip() => {
            let f = w.core.media.temp("in");
            tokio::fs::write(&f.0, bytes).await?;
            Ok(("webm", w.core.media.webm_sticker(&f.0).await?))
        }
        _ => bail!("use a WEBP, PNG or JPG picture, a TGS animation or a WEBM, MP4 or GIF clip"),
    }
}

struct Fresh<'a> {
    pack: Option<i64>,
    name: &'a str,
    uid: Option<&'a str>,
    file_id: Option<&'a str>,
    emoji: &'a str,
    collection: Option<&'a str>,
    emotions: Vec<String>,
    tags: Vec<String>,
}

async fn store(w: &World, format: &str, bytes: &[u8], f: Fresh<'_>) -> Result<i64> {
    let file = media::unique(format);
    tokio::fs::write(library::path(w, &file), bytes).await?;
    let (coll, emo) = guess(f.emoji);
    let emotions = if f.emotions.is_empty() { emo.iter().map(|s| s.to_string()).collect() } else { f.emotions };
    let coll = f.collection.filter(|c| COLLECTIONS.contains(c)).unwrap_or(coll);
    // The same picture twice is one sticker.
    let uid = f.uid.map(str::to_string).unwrap_or_else(|| media::sha256(bytes)[..32].to_string());
    let next: i64 = sqlx::query_scalar("SELECT coalesce(max(position), 0) + 1 FROM stickers").fetch_one(&w.db).await?;
    let r = sqlx::query("INSERT OR IGNORE INTO stickers(pack_id, name, uid, tg_file_id, format, file, emoji, collection, position, tags, emotions, added_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(f.pack)
        .bind(text::clean(f.name, 60))
        .bind(uid)
        .bind(f.file_id)
        .bind(format)
        .bind(&file)
        .bind(f.emoji)
        .bind(coll)
        .bind(next)
        .bind(json!(f.tags).to_string())
        .bind(json!(emotions).to_string())
        .bind(now())
        .execute(&w.db)
        .await?;
    if r.rows_affected() == 0 {
        std::fs::remove_file(library::path(w, &file)).ok();
        bail!("this sticker is already here");
    }
    Ok(r.last_insert_rowid())
}

pub async fn upload(w: &World, name: &str, bytes: Vec<u8>, emoji: &str, collection: Option<&str>) -> Result<i64> {
    let (format, bytes) = normalise(w, bytes).await?;
    let stem = name.rsplit_once('.').map_or(name, |x| x.0);
    let id = store(
        w,
        format,
        &bytes,
        Fresh {
            pack: None,
            name: if stem.is_empty() { "sticker" } else { stem },
            uid: None,
            file_id: None,
            emoji,
            collection,
            emotions: collection.filter(|c| *c != "Custom").map(|c| vec![c.to_string()]).unwrap_or_default(),
            tags: vec![],
        },
    )
    .await?;
    w.log(Level::Success, "STICKER", None, format!("Added the sticker {}", text::clean(stem, 40)), Value::Null).await;
    w.core.hub.changed("stickers");
    Ok(id)
}

/// Copies a public Telegram pack. Works from the demo too when a bot token is saved, because it only reads.
pub async fn import_pack(w: &World, link: &str) -> Result<Value> {
    let name = pack_name(link).ok_or_else(|| anyhow!("that is not a sticker pack link. It looks like https://t.me/addstickers/Name"))?;
    let own;
    let tg = match &w.link {
        Link::Telegram(t) => t,
        _ => {
            let token = TelegramCfg::load(&w.core).await?.open(&w.core)?.ok_or_else(|| {
                anyhow!("importing a pack needs a bot token. Add one on the Settings page, or upload sticker files instead")
            })?;
            own = Tg::new(&token, w.core.cfg.telegram_api.as_deref())?;
            &own
        }
    };
    let set = tg.poll().get_sticker_set(name.clone()).await.map_err(|e| match Fail::from(e) {
        Fail::Token => anyhow!("Telegram rejects the bot token"),
        Fail::Other(e) if e.to_lowercase().contains("invalid") => anyhow!("Telegram has no sticker pack called {name}"),
        f => anyhow!("{f}"),
    })?;
    let pack: i64 = sqlx::query_scalar(
        "INSERT INTO packs(name, title, added_at) VALUES (?,?,?) ON CONFLICT(name) DO UPDATE SET title = excluded.title RETURNING id",
    )
    .bind(&set.name)
    .bind(text::clean(&set.title, 80))
    .bind(now())
    .fetch_one(&w.db)
    .await?;
    let (mut added, mut known, mut failed) = (0, 0, 0);
    for (i, s) in set.stickers.iter().enumerate() {
        let have: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM stickers WHERE uid = ?)").bind(&s.file.unique_id.0).fetch_one(&w.db).await?;
        if have {
            known += 1;
            continue;
        }
        let format = if s.is_video() {
            "webm"
        } else if s.is_animated() {
            "tgs"
        } else {
            "webp"
        };
        let got: Result<i64> = async {
            let b = tg.fetch(&s.file.id.0, 1 << 20).await?;
            match (format, sniff(&b)) {
                ("webp", Some(Sniffed::Webp | Sniffed::Png)) | ("webm", Some(Sniffed::Webm)) => {}
                ("tgs", Some(Sniffed::Gzip)) => drop(read_tgs(&b)?),
                _ => bail!("unexpected file type"),
            }
            store(
                w,
                format,
                &b,
                Fresh {
                    pack: Some(pack),
                    name: &format!("{} {}", set.title, i + 1),
                    uid: Some(&s.file.unique_id.0),
                    file_id: Some(&s.file.id.0),
                    emoji: s.emoji.as_deref().unwrap_or(""),
                    collection: None,
                    emotions: vec![],
                    tags: vec![],
                },
            )
            .await
        }
        .await;
        match got {
            Ok(_) => added += 1,
            Err(e) => {
                tracing::debug!("sticker skipped: {e:#}");
                failed += 1;
            }
        }
        if i % 10 == 9 {
            w.core.hub.push("job", json!({"job": format!("pack:{name}"), "title": set.title, "done": i + 1, "total": set.stickers.len()}));
        }
    }
    w.log(
        Level::Success,
        "STICKER",
        None,
        format!("Imported {added} stickers from {}", set.title),
        json!({"known": known, "failed": failed}),
    )
    .await;
    w.core.hub.changed("stickers");
    Ok(json!({"pack": pack, "title": set.title, "added": added, "known": known, "failed": failed}))
}

pub async fn get(w: &World, id: i64) -> Result<Sticker> {
    sqlx::query_as("SELECT * FROM stickers WHERE id = ?")
        .bind(id)
        .fetch_optional(&w.db)
        .await?
        .ok_or_else(|| anyhow!("that sticker no longer exists"))
}

/// Delivers a sticker without recording it, and remembers its Telegram id for next time.
pub async fn deliver(w: &World, to: To, s: &Sticker) -> Result<i64, Fail> {
    let path = library::path(w, &s.file);
    let (tg, id) = tokio::select! {
        _ = w.stop.cancelled() => return Err(Fail::Other("the bot was stopped".into())),
        r = w.link.send(to, Item::Sticker(File { id: s.tg_file_id.as_deref(), path: &path })) => r?,
    };
    if id.is_some() && id != s.tg_file_id {
        sqlx::query("UPDATE stickers SET tg_file_id = ? WHERE id = ?").bind(id).bind(s.id).execute(&w.db).await.ok();
    }
    Ok(tg)
}

pub async fn send(w: &World, to: To, s: &Sticker, origin: &str) -> Result<i64, Fail> {
    let tg = deliver(w, to, s).await?;
    let sent = Sent {
        group: to.chat,
        tg_id: tg,
        at: now(),
        kind: "sticker",
        origin,
        sticker_id: Some(s.id),
        reply_to: to.reply_to,
        ..Default::default()
    };
    Ok(w.brain.record(sent).await.unwrap_or(0))
}

#[derive(Deserialize)]
struct Shipped {
    file: String,
    name: String,
    emoji: String,
    collection: String,
    emotions: Vec<String>,
    tags: Vec<String>,
}

/// The original frog stickers that come with the program, so the bot is not empty-handed on day one.
pub async fn starter_pack(w: &World) -> Result<()> {
    let Some(m) = Assets::get("stickers/pack.json") else { return Ok(()) };
    let all: Vec<Shipped> = serde_json::from_slice(&m.data).context("the built-in sticker list is damaged")?;
    let pack: i64 = sqlx::query_scalar("INSERT INTO packs(name, title, added_at) VALUES ('trustmebro_originals', 'TrustMeBro originals', ?) ON CONFLICT(name) DO UPDATE SET title = excluded.title RETURNING id").bind(now()).fetch_one(&w.db).await?;
    for s in all {
        let b = Assets::get(&format!("stickers/{}", s.file)).with_context(|| format!("the built-in sticker {} is missing", s.file))?;
        let format = s.file.rsplit('.').next().unwrap_or("webp").to_string();
        let f = Fresh {
            pack: Some(pack),
            name: &s.name,
            uid: None,
            file_id: None,
            emoji: &s.emoji,
            collection: Some(&s.collection),
            emotions: s.emotions,
            tags: s.tags,
        };
        store(w, &format, &b.data, f).await.ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tgs(v: &Value) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::best());
        e.write_all(v.to_string().as_bytes()).unwrap();
        e.finish().unwrap()
    }

    #[test]
    fn pack_links() {
        for l in ["https://t.me/addstickers/Animals", "t.me/addstickers/Animals?x=1", "tg://addstickers?set=Animals", " Animals "] {
            assert_eq!(pack_name(l).as_deref(), Some("Animals"), "{l}");
        }
        for l in ["", "https://t.me/addstickers/", "a b", "../../etc", "https://evil.com/x.webp"] {
            assert_eq!(pack_name(l), None, "{l}");
        }
    }

    #[test]
    fn animated_stickers_are_vetted() {
        let good = json!({"v": "5.5", "fr": 60, "ip": 0, "op": 180, "w": 512, "h": 512, "layers": [{"ty": 4, "ks": {"r": {"a": 0, "k": 0}}, "shapes": []}], "assets": []});
        assert!(read_tgs(&tgs(&good)).is_ok());
        let with = |path: &str, v: Value| {
            let mut g = good.clone();
            *g.pointer_mut(path).unwrap() = v;
            read_tgs(&tgs(&g)).is_err()
        };
        assert!(with("/w", json!(1024)));
        assert!(with("/op", json!(9000)));
        assert!(with("/layers/0/ks/r", json!({"a": 0, "k": 0, "x": "var $bm_rt; fetch('https://evil')"})), "expressions");
        assert!(with("/assets", json!([{"id": "i", "u": "https://evil/", "p": "a.png"}])), "outside files");
        assert!(with("/layers/0/ty", json!(5)), "text layers");
        assert!(read_tgs(b"\x1f\x8bnope").is_err());
        let bomb = tgs(&json!({"z": "0".repeat(9 << 20)}));
        assert!(bomb.len() < 64 << 10 && read_tgs(&bomb).unwrap_err().to_string().contains("far too much"));
    }
}
