//! Where entertainment comes from. Every source here is an official API, a feed or a folder the owner chose,
//! and each one says plainly what it can and cannot do.
use crate::events::Level;
use crate::library::{self, Added, New};
use crate::media::{Ready, sniff, sniff_file};
use crate::world::World;
use crate::{now, originals};
use anyhow::{Context, Result, anyhow, bail};
use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Instant;
use tmb_brain::db::Db;
use tmb_brain::{classify, groups, safety, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Discovery {
    /// Finds new things by itself.
    Automatic,
    /// Asked at the moment something is needed. Nothing is stored.
    Live,
    /// Only takes what the owner gives it.
    Manual,
}

#[derive(Clone, Debug, Serialize)]
pub struct Kind {
    pub kind: &'static str,
    pub label: &'static str,
    pub gives: &'static [&'static str],
    pub discovery: Discovery,
    /// Where to get a free key, for services that want one.
    pub key_url: Option<&'static str>,
    pub about: &'static str,
    pub rights: &'static str,
    /// Settings with their defaults, as JSON.
    pub config: &'static str,
    /// Whether the owner can add more of these.
    pub many: bool,
}

pub const KINDS: &[Kind] = &[
    Kind {
        kind: "originals",
        label: "TrustMeBro originals",
        gives: &["meme"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Meme cards made on this computer: original frog art with captions written by the bot. Works without internet.",
        rights: "Original artwork and text.",
        config: "{}",
        many: false,
    },
    Kind {
        kind: "dadjoke",
        label: "icanhazdadjoke",
        gives: &["joke"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "About 740 dad jokes from a free public API.",
        rights: "Free API for apps and bots, no key needed.",
        config: "{}",
        many: false,
    },
    Kind {
        kind: "jokeapi",
        label: "JokeAPI",
        gives: &["joke"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Programming jokes, puns and misc jokes in safe mode, with every offensive category blocked.",
        rights: "Open source API, no key needed.",
        config: r#"{"categories":["Programming","Misc","Pun"]}"#,
        many: false,
    },
    Kind {
        kind: "facts",
        label: "Useless Facts",
        gives: &["joke"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Completely unnecessary information, one fact at a time.",
        rights: "Free public API, no key needed.",
        config: "{}",
        many: false,
    },
    Kind {
        kind: "xkcd",
        label: "xkcd",
        gives: &["picture"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Random comics about code, science and life.",
        rights: "CC BY-NC 2.5. The credit is added to every post. Non-commercial use only.",
        config: "{}",
        many: false,
    },
    Kind {
        kind: "commons",
        label: "Wikimedia Commons",
        gives: &["video", "picture"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Freely licensed videos and pictures from the categories you choose.",
        rights: "Creative Commons or public domain. Author, licence and link are added to every post.",
        config: r#"{"media":"video","categories":["Videos of cats","Videos of dogs","Videos of goats","Videos of ducks"]}"#,
        many: true,
    },
    Kind {
        kind: "archive",
        label: "Prelinger Archives",
        gives: &["video"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Short cuts from public domain commercials and school films of the 1940s to 1970s. Out-of-context comedy.",
        rights: "Public domain films from the Internet Archive.",
        config: r#"{"query":"advertising OR etiquette OR \"social guidance\" OR driving OR kitchen"}"#,
        many: true,
    },
    Kind {
        kind: "pixabay",
        label: "Pixabay",
        gives: &["video", "picture"],
        discovery: Discovery::Automatic,
        key_url: Some("https://pixabay.com/api/docs/"),
        about: "Free stock videos and photos for a search you choose, for example funny cat.",
        rights: "Pixabay content licence. The source is credited.",
        config: r#"{"media":"video","query":"funny cat"}"#,
        many: true,
    },
    Kind {
        kind: "giphy",
        label: "GIPHY",
        gives: &["gif"],
        discovery: Discovery::Live,
        key_url: Some("https://developers.giphy.com/dashboard/"),
        about: "Lets the bot answer with a fitting GIF. Asked only when one is needed, 100 requests an hour on a free key.",
        rights: "GIPHY terms. Posts say Powered By GIPHY and nothing is stored.",
        config: r#"{"rating":"pg"}"#,
        many: false,
    },
    Kind {
        kind: "memegen",
        label: "Memegen",
        gives: &["meme"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Classic meme templates from the open source memegen.link, with captions written by the bot.",
        rights: "Many template pictures are film stills that belong to someone else. Off until you decide that is fine for you.",
        config: "{}",
        many: false,
    },
    Kind {
        kind: "rss",
        label: "RSS or Atom feed",
        gives: &["picture", "video", "joke"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Pictures and short clips from a feed you choose, for example a webcomic that publishes one.",
        rights: "Only add feeds whose content you may repost. New items wait for your approval.",
        config: r#"{"url":""}"#,
        many: true,
    },
    Kind {
        kind: "folder",
        label: "Folder on this computer",
        gives: &["video", "picture", "gif"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Watches a folder and imports every video, picture and GIF you drop into it.",
        rights: "Your own files.",
        config: r#"{"path":""}"#,
        many: true,
    },
    Kind {
        kind: "link",
        label: "TikTok and Instagram links",
        gives: &["video"],
        discovery: Discovery::Automatic,
        key_url: None,
        about: "Paste public TikTok or Instagram joke links you may share. The bot imports those real clips and the auto reel sender posts them. TikTok and Instagram offer no free official way to browse for new posts, so the list is yours.",
        rights: "Only import posts you made or have permission to share.",
        config: r#"{"links":"","allowed":false}"#,
        many: false,
    },
];

pub fn kind(k: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|x| x.kind == k)
}

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct Source {
    pub id: i64,
    pub kind: String,
    pub name: String,
    #[sqlx(json)]
    pub config: Value,
    #[serde(skip)]
    pub key_enc: Option<Vec<u8>>,
    pub key_hint: String,
    pub enabled: bool,
    pub auto_approve: bool,
    pub priority: i64,
    pub category: String,
    pub refresh_minutes: i64,
    pub last_run: Option<i64>,
    pub last_ok: Option<i64>,
    pub last_error: Option<String>,
    pub imported: i64,
}

pub async fn list(db: &Db) -> Result<Vec<Source>> {
    Ok(sqlx::query_as("SELECT * FROM sources ORDER BY enabled DESC, priority DESC, id").fetch_all(db).await?)
}
pub async fn get(db: &Db, id: i64) -> Result<Source> {
    sqlx::query_as("SELECT * FROM sources WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| anyhow!("that source no longer exists"))
}

pub async fn defaults(db: &Db) -> Result<()> {
    // kind, name, config override, enabled, approved without asking, priority, category, minutes
    let rows: [(&str, &str, Option<&str>, bool, bool, i64, &str, i64); 13] = [
        ("originals", "TrustMeBro originals", None, true, true, 6, "relatable", 720),
        ("jokeapi", "JokeAPI", None, true, true, 5, "random", 720),
        ("dadjoke", "icanhazdadjoke", None, true, true, 4, "random", 1440),
        ("facts", "Useless Facts", None, true, true, 4, "facts", 1440),
        ("commons", "Animal videos (Commons)", None, true, true, 5, "animals", 360),
        (
            "commons",
            "Odd signs and lolcats (Commons)",
            Some(r#"{"media":"picture","categories":["Humorous signs","Lolcats"]}"#),
            true,
            true,
            5,
            "absurd",
            720,
        ),
        ("xkcd", "xkcd", None, true, true, 4, "technology", 1440),
        ("archive", "Vintage films (Prelinger)", None, true, false, 5, "context", 1440),
        ("link", "TikTok and Instagram links", None, true, true, 8, "tiktok", 60),
        ("giphy", "GIPHY", None, false, true, 5, "random", 0),
        ("pixabay", "Pixabay", None, false, false, 5, "animals", 1440),
        ("memegen", "Memegen", None, false, false, 5, "classic", 720),
        ("folder", "My folder", None, false, true, 7, "random", 60),
    ];
    for (k, name, cfg, on, auto, prio, cat, mins) in rows {
        let cfg = cfg.unwrap_or(kind(k).context("unknown kind")?.config);
        sqlx::query(
            "INSERT INTO sources(kind, name, config, enabled, auto_approve, priority, category, refresh_minutes) VALUES (?,?,?,?,?,?,?,?)",
        )
        .bind(k)
        .bind(name)
        .bind(cfg)
        .bind(on)
        .bind(auto)
        .bind(prio)
        .bind(cat)
        .bind(mins)
        .execute(db)
        .await?;
    }
    Ok(())
}

/// Existing databases still have the old one-link source. Give it a list, a timer and permission fields.
pub async fn upgrade(db: &Db) -> Result<()> {
    sqlx::query(
        "UPDATE sources SET config = '{\"links\":\"\",\"allowed\":false}', refresh_minutes = CASE WHEN refresh_minutes = 0 THEN 60 ELSE refresh_minutes END, priority = max(priority, 8), auto_approve = 1 WHERE kind = 'link' AND (config IN ('', '{}') OR json_extract(config, '$.links') IS NULL)",
    )
    .execute(db)
    .await?;
    sqlx::query("UPDATE sources SET refresh_minutes = 60 WHERE kind = 'link' AND refresh_minutes = 0").execute(db).await?;
    Ok(())
}

fn allowed(v: &Value) -> bool {
    v == true || v.as_i64() == Some(1)
}

/// Public TikTok and Instagram post addresses, one per line.
pub fn parse_links(raw: &str) -> Vec<String> {
    let mut out = vec![];
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(u) = url::Url::parse(line) else { continue };
        let host = u.host_str().unwrap_or("").trim_start_matches("www.").trim_start_matches("m.");
        if u.scheme() == "https"
            && ["tiktok.com", "instagram.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
            && let Some(c) = library::canonical(u.as_str())
            && !out.contains(&c)
        {
            out.push(c);
        }
    }
    out
}

fn social_host(link: &str) -> Option<&'static str> {
    let u = url::Url::parse(link).ok()?;
    let host = u.host_str()?.trim_start_matches("www.").trim_start_matches("m.");
    ["tiktok.com", "instagram.com"].into_iter().find(|h| host == *h || host.ends_with(&format!(".{h}")))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grab {
    Url(String),
    Path(PathBuf),
    /// Made here from a caption.
    Card(String),
    /// A piece of a longer film: address, position 0..1, seconds.
    Cut(String, f64, f64),
}

/// One thing a source offers. Not downloaded yet.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    pub key: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub page: Option<String>,
    pub media: Option<Grab>,
    pub license: String,
    pub attribution: String,
    pub category: Option<String>,
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}
fn strip_html(h: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("valid pattern"));
    let t = TAG
        .replace_all(h, " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn enc(x: &str) -> String {
    url::form_urlencoded::byte_serialize(x.as_bytes()).collect()
}

/// Archive titles are written by strangers. These themes are never funny.
static GRIM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(dea(d|th)|die[sd]?|dying|kill\w*|surg\w*|injur\w*|wound\w*|blood\w*|war|nazi\w*|hitler|nud\w*|naked|sex\w*|porn\w*|birth|giving birth|slaughter\w*|autopsy|accident|cancer|euthan\w*|mating|copulat\w*|hunt\w*|funeral|corpse|rape\w*|protest\w*|execut\w*|weapon\w*|gun\w*|attack\w*|disease\w*|parasit\w*|abus\w*|suicid\w*|terror\w*|racis\w*|negro\w*|savage\w*|drug\w*|venereal|toilet|urinat\w*|defecat\w*|sick\w*|veterinar\w*|castrat\w*|vomit\w*)\b").expect("valid pattern")
});

/// Text from outside must be English, harmless and not about anything serious.
fn harmless(t: &str) -> bool {
    safety::check(t, t, true).is_ok() && classify::classify(t).seriousness < 0.6 && !GRIM.is_match(t)
}

impl Source {
    fn key(&self, w: &World) -> Result<String> {
        let k = self.key_enc.as_deref().ok_or_else(|| anyhow!("this source needs a free API key first"))?;
        w.core.ai.vault.open_sealed(k)
    }
    fn cfg(&self, k: &str) -> String {
        s(&self.config[k])
    }

    /// Asks the source what it has. Downloads no media.
    pub async fn find(&self, w: &World) -> Result<Vec<Found>> {
        let net = &w.core.net;
        let mut rng = {
            use rand::SeedableRng;
            rand::rngs::StdRng::from_os_rng()
        };
        Ok(match self.kind.as_str() {
            "originals" => {
                let set = groups::defaults(&w.db).await?;
                let mut mine: Vec<String> = sqlx::query_scalar(
                    "SELECT replace(title, ' / ', char(10)) FROM content WHERE source_id = ? ORDER BY id DESC LIMIT 200",
                )
                .bind(self.id)
                .fetch_all(&w.db)
                .await?;
                let mut out = vec![];
                for _ in 0..4 {
                    let o = tmb_brain::engine::Opts { offline: w.offline().await?, ..Default::default() };
                    let mood = tmb_brain::Mood::ALL[rng.random_range(0..tmb_brain::Mood::ALL.len())];
                    let Some(c) =
                        w.brain.compose(&set, mood, tmb_brain::offline::Post::Caption, &Default::default(), &mine, None, now(), &o).await?
                    else {
                        break;
                    };
                    mine.insert(0, c.text.clone());
                    out.push(Found {
                        key: crate::media::sha256(c.text.as_bytes())[..16].into(),
                        kind: "meme".into(),
                        // The words are in the picture. As a body they would be sent a second time below it.
                        title: c.text.replace('\n', " / "),
                        media: Some(Grab::Card(c.text)),
                        license: "original".into(),
                        ..Default::default()
                    });
                }
                out
            }
            "dadjoke" => {
                let v = net.json(&format!("https://icanhazdadjoke.com/search?limit=30&page={}", rng.random_range(1..=25))).await?;
                let list = v["results"].as_array().context("unexpected answer from icanhazdadjoke")?;
                list.iter().map(|j| Found { key: s(&j["id"]), kind: "joke".into(), body: s(&j["joke"]), ..Default::default() }).collect()
            }
            "jokeapi" => {
                let cats: Vec<String> = self.config["categories"]
                    .as_array()
                    .map(|a| {
                        a.iter().map(s).filter(|c| ["Programming", "Misc", "Pun", "Spooky", "Christmas"].contains(&c.as_str())).collect()
                    })
                    .unwrap_or_default();
                let cats = if cats.is_empty() { "Any".to_string() } else { cats.join(",") };
                let v = net.json(&format!("https://v2.jokeapi.dev/joke/{cats}?safe-mode&lang=en&blacklistFlags=nsfw,religious,political,racist,sexist,explicit&amount=10")).await?;
                let list = v["jokes"].as_array().context("unexpected answer from JokeAPI")?;
                list.iter()
                    .filter(|j| j["safe"] == true)
                    .map(|j| Found {
                        key: j["id"].to_string(),
                        kind: "joke".into(),
                        body: if j["type"] == "twopart" { format!("{}\n{}", s(&j["setup"]), s(&j["delivery"])) } else { s(&j["joke"]) },
                        category: (j["category"] == "Programming").then(|| "programming".into()),
                        ..Default::default()
                    })
                    .collect()
            }
            "facts" => {
                let mut out = vec![];
                for _ in 0..5 {
                    let v = net.json("https://uselessfacts.jsph.pl/api/v2/facts/random?language=en").await?;
                    out.push(Found {
                        key: s(&v["id"]),
                        kind: "joke".into(),
                        body: s(&v["text"]),
                        page: Some(s(&v["permalink"])),
                        ..Default::default()
                    });
                }
                out
            }
            "xkcd" => {
                let latest = net.json("https://xkcd.com/info.0.json").await?["num"].as_i64().context("unexpected answer from xkcd")?;
                let mut out = vec![];
                for _ in 0..3 {
                    let n = rng.random_range(1..=latest);
                    // 404 is a joke page, and some comics are interactive and have no single picture.
                    let Ok(v) = net.json(&format!("https://xkcd.com/{n}/info.0.json")).await else { continue };
                    if ["png", "jpg"].iter().any(|e| s(&v["img"]).ends_with(e)) {
                        out.push(Found {
                            key: n.to_string(),
                            kind: "picture".into(),
                            title: s(&v["title"]),
                            page: Some(format!("https://xkcd.com/{n}")),
                            media: Some(Grab::Url(s(&v["img"]))),
                            license: "CC BY-NC 2.5".into(),
                            attribution: format!("xkcd.com/{n} by Randall Munroe (CC BY-NC 2.5)"),
                            ..Default::default()
                        });
                    }
                }
                out
            }
            "commons" => self.commons(w, &mut rng).await?,
            "archive" => self.archive(w, &mut rng).await?,
            "pixabay" => {
                let video = self.cfg("media") != "picture";
                let base = if video { "https://pixabay.com/api/videos/" } else { "https://pixabay.com/api/" };
                let v = net
                    .json(&format!(
                        "{base}?key={}&q={}&safesearch=true&per_page=30&page={}&image_type=photo",
                        enc(&self.key(w)?),
                        enc(&text::clean(&self.cfg("query"), 90)),
                        rng.random_range(1..=4)
                    ))
                    .await?;
                let hits = v["hits"].as_array().context("unexpected answer from Pixabay")?;
                hits.iter()
                    .filter(|h| !video || (3..=60).contains(&h["duration"].as_i64().unwrap_or(0)))
                    .map(|h| Found {
                        key: format!("{}{}", if video { "v" } else { "p" }, h["id"]),
                        kind: if video { "video" } else { "picture" }.into(),
                        title: s(&h["tags"]),
                        page: Some(s(&h["pageURL"])),
                        media: Some(Grab::Url(if video { s(&h["videos"]["medium"]["url"]) } else { s(&h["largeImageURL"]) })),
                        license: "Pixabay licence".into(),
                        attribution: format!("by {} via pixabay", s(&h["user"])),
                        ..Default::default()
                    })
                    .collect()
            }
            "memegen" => {
                // Two-line templates that read well with any setup and twist.
                let t = ["buzz", "doge", "fry", "success", "rollsafe", "wonka", "grumpycat", "interesting", "spongebob", "philosoraptor"];
                let set = groups::defaults(&w.db).await?;
                let mut out = vec![];
                for _ in 0..3 {
                    let o = tmb_brain::engine::Opts { offline: w.offline().await?, ..Default::default() };
                    let Some(c) = w
                        .brain
                        .compose(
                            &set,
                            tmb_brain::Mood::Deadpan,
                            tmb_brain::offline::Post::Caption,
                            &Default::default(),
                            &[],
                            None,
                            now(),
                            &o,
                        )
                        .await?
                    else {
                        break;
                    };
                    let id = t.choose(&mut rng).expect("not empty");
                    let safe = |l: &str| {
                        l.replace('_', "__")
                            .replace('-', "--")
                            .replace(' ', "_")
                            .replace('?', "~q")
                            .replace('%', "~p")
                            .replace('#', "~h")
                            .replace('/', "~s")
                            .replace('"', "''")
                            .replace('&', "~a")
                    };
                    let (a, b) = c.text.split_once('\n').unwrap_or((&c.text, "_"));
                    out.push(Found {
                        key: format!("{id}:{}", &crate::media::sha256(c.text.as_bytes())[..12]),
                        kind: "meme".into(),
                        title: c.text.replace('\n', " / "),
                        body: String::new(),
                        media: Some(Grab::Url(format!(
                            "https://api.memegen.link/images/{id}/{}/{}.jpg?width=900",
                            enc(&safe(a)),
                            enc(&safe(&b.replace('\n', " ")))
                        ))),
                        license: "template picture belongs to its owner".into(),
                        ..Default::default()
                    });
                }
                out
            }
            "rss" => {
                let raw = net.bytes(&self.cfg("url"), 4 << 20).await?;
                let feed = feed_rs::parser::parse(&raw[..]).map_err(|_| anyhow!("that address is not an RSS or Atom feed"))?;
                static IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<img[^>]+src=["']([^"']+)"#).expect("valid pattern"));
                let site = feed.title.map(|t| t.content).unwrap_or_default();
                feed.entries
                    .into_iter()
                    .take(25)
                    .filter_map(|e| {
                        let html = e.content.and_then(|c| c.body).or(e.summary.map(|t| t.content)).unwrap_or_default();
                        let media = e
                            .media
                            .iter()
                            .flat_map(|m| &m.content)
                            .filter_map(|c| c.url.as_ref())
                            .map(|u| u.to_string())
                            .next()
                            .or_else(|| IMG.captures(&html).map(|c| c[1].replace("&amp;", "&")));
                        let title = e.title.map(|t| t.content).unwrap_or_default();
                        let body = strip_html(&html);
                        let (kind, body) = match &media {
                            Some(u) if [".mp4", ".webm", ".mov"].iter().any(|x| u.contains(x)) => ("video", String::new()),
                            Some(u) if u.contains(".gif") => ("gif", String::new()),
                            Some(_) => ("picture", String::new()),
                            None if (20..=300).contains(&body.len()) => {
                                ("joke", if body.contains(&title) { body } else { format!("{title}\n{body}") })
                            }
                            None => return None,
                        };
                        Some(Found {
                            key: e.id,
                            kind: kind.into(),
                            title: text::clean(&title, 150),
                            body,
                            page: e.links.first().map(|l| l.href.clone()),
                            media: media.map(Grab::Url),
                            attribution: format!("via {}", text::clean(&site, 60)),
                            ..Default::default()
                        })
                    })
                    .collect()
            }
            "folder" => {
                let dir = PathBuf::from(self.cfg("path"));
                if self.cfg("path").is_empty() || !dir.is_dir() {
                    bail!("choose an existing folder first");
                }
                let mut out = vec![];
                let mut rd = tokio::fs::read_dir(&dir).await?;
                while let Some(e) = rd.next_entry().await? {
                    let m = e.metadata().await?;
                    let Ok(t) = (if m.is_file() { sniff_file(&e.path()).await } else { continue }) else { continue };
                    let name = e.file_name().to_string_lossy().into_owned();
                    let kind = if t.is_image() {
                        "picture"
                    } else if t == crate::media::Sniffed::Gif {
                        "gif"
                    } else if t.is_clip() {
                        "video"
                    } else {
                        continue;
                    };
                    out.push(Found {
                        key: format!("{name}:{}", m.len()),
                        kind: kind.into(),
                        title: e.path().file_stem().unwrap_or_default().to_string_lossy().into_owned(),
                        media: Some(Grab::Path(e.path())),
                        ..Default::default()
                    });
                    if out.len() >= 500 {
                        break;
                    }
                }
                out
            }
            "giphy" => {
                net.json(&format!("https://api.giphy.com/v1/gifs/search?api_key={}&q=cat&limit=1&rating=pg", enc(&self.key(w)?))).await?;
                vec![]
            }
            "link" => {
                if !allowed(&self.config["allowed"]) {
                    bail!("confirm that you made these posts or have permission to share them");
                }
                let links = parse_links(&self.cfg("links"));
                if links.is_empty() {
                    return Ok(vec![]);
                }
                let known: Vec<String> = sqlx::query_scalar("SELECT url FROM content WHERE url IS NOT NULL").fetch_all(&w.db).await?;
                links
                    .into_iter()
                    .filter(|u| !known.iter().any(|k| k == u))
                    .map(|u| {
                        let cat = if social_host(&u) == Some("instagram.com") { "reels" } else { "tiktok" };
                        Found {
                            key: u.clone(),
                            kind: "video".into(),
                            title: u.clone(),
                            page: Some(u.clone()),
                            media: Some(Grab::Url(u)),
                            license: "shared with permission (you confirmed)".into(),
                            category: Some(cat.into()),
                            ..Default::default()
                        }
                    })
                    .collect()
            }
            _ => bail!("unknown source type"),
        })
    }

    async fn commons(&self, w: &World, rng: &mut (impl Rng + Send)) -> Result<Vec<Found>> {
        let video = self.cfg("media") != "picture";
        let cats: Vec<String> =
            self.config["categories"].as_array().map(|a| a.iter().map(s).filter(|c| !c.is_empty()).collect()).unwrap_or_default();
        let cat = cats.choose(rng).ok_or_else(|| anyhow!("add at least one Commons category"))?.replace('"', "");
        let q = format!("incategory:\"{cat}\" filetype:{}", if video { "video" } else { "bitmap" });
        let prop = if video {
            "videoinfo&viprop=url%7Csize%7Cmime%7Cextmetadata%7Cderivatives"
        } else {
            "imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&iiurlwidth=960"
        };
        let v = w.core.net.json(&format!("https://commons.wikimedia.org/w/api.php?action=query&format=json&formatversion=2&generator=search&gsrnamespace=6&gsrlimit=40&gsrsort=random&gsrsearch={}&prop={prop}", enc(&q))).await?;
        if let Some(e) = v["error"]["info"].as_str() {
            bail!("Wikimedia Commons: {e}");
        }
        let mut out = vec![];
        for p in v["query"]["pages"].as_array().into_iter().flatten() {
            let i = &p[if video { "videoinfo" } else { "imageinfo" }][0];
            let meta = |k: &str| strip_html(i["extmetadata"][k]["value"].as_str().unwrap_or(""));
            let license = meta("LicenseShortName");
            let free = license.starts_with("CC") || license.to_lowercase().contains("public domain") || license.starts_with("PD");
            let nd = license.contains("ND"); // no derivatives: converting it would not be allowed
            let title = s(&p["title"]).trim_start_matches("File:").rsplit_once('.').map(|x| x.0.replace('_', " ")).unwrap_or_default();
            let secs = i["duration"].as_f64().unwrap_or(0.0);
            if !free || nd || GRIM.is_match(&title) || GRIM.is_match(&meta("ImageDescription")) || video && !(3.0..=90.0).contains(&secs) {
                continue;
            }
            let media = if video {
                // The original can be hundreds of megabytes. Commons keeps smaller versions.
                let small = i["derivatives"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|d| s(&d["type"]).starts_with("video/webm") && d["width"].as_i64().unwrap_or(9999) <= 1280);
                small.max_by_key(|d| d["width"].as_i64()).map(|d| s(&d["src"])).unwrap_or_else(|| s(&i["url"]))
            } else {
                // Wikimedia serves previews gladly but holds back programs that load originals.
                match s(&i["thumburl"]) {
                    u if u.contains("/thumb/") => u,
                    _ => continue,
                }
            };
            let author = Some(text::clean(&meta("Artist"), 50)).filter(|a| !a.is_empty()).unwrap_or_else(|| "unknown author".into());
            let page = format!("https://commons.wikimedia.org/?curid={}", p["pageid"]);
            out.push(Found {
                key: p["pageid"].to_string(),
                kind: if video { "video" } else { "picture" }.into(),
                title: text::clean(&title, 150),
                attribution: format!("{author}, {license}, {}", page.trim_start_matches("https://")),
                page: Some(page),
                media: Some(Grab::Url(media)),
                license,
                ..Default::default()
            });
        }
        Ok(out)
    }

    async fn archive(&self, w: &World, rng: &mut (impl Rng + Send)) -> Result<Vec<Found>> {
        let q = format!(
            "collection:prelinger AND mediatype:movies AND licenseurl:*publicdomain* AND item_size:[1000000 TO 200000000] \
             AND NOT title:\"home movie*\" AND ({})",
            text::clean(&self.cfg("query"), 200)
        );
        let at = |rows: u32, page: i64| {
            format!(
                "https://archive.org/advancedsearch.php?q={}&fl%5B%5D=identifier&fl%5B%5D=title&rows={rows}&page={page}&output=json",
                enc(&q)
            )
        };
        let total =
            w.core.net.json(&at(0, 1)).await?["response"]["numFound"].as_i64().context("unexpected answer from the Internet Archive")?;
        if total == 0 {
            bail!("no film matches this search");
        }
        let v = w.core.net.json(&at(20, rng.random_range(1..=(total / 20).max(1)))).await?;
        let mut docs: Vec<(String, String)> = v["response"]["docs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| (s(&d["identifier"]), s(&d["title"])))
            .filter(|(_, t)| !GRIM.is_match(t))
            .collect();
        docs.shuffle(rng);
        let mut out = vec![];
        for (id, title) in docs.into_iter().take(4) {
            let m = w.core.net.json(&format!("https://archive.org/metadata/{}", enc(&id))).await?;
            let small = m["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| s(&f["name"]).ends_with(".mp4"))
                .filter_map(|f| Some((s(&f["size"]).parse::<u64>().ok()?, s(&f["name"]))))
                .filter(|f| f.0 <= 15 << 20)
                .min();
            let Some((_, file)) = small else { continue };
            let link = format!(
                "https://archive.org/download/{}/{}",
                enc(&id),
                file.split('/').map(|p| enc(p).replace('+', "%20")).collect::<Vec<_>>().join("/")
            );
            // One moment per visit, away from the titles. The other half of the film stays for another day.
            let half = rng.random_range(0..2);
            let pos = if half == 0 { rng.random_range(0.15..0.45) } else { rng.random_range(0.5..0.85) };
            out.push(Found {
                key: format!("{id}#{half}"),
                kind: "video".into(),
                title: text::clean(&title, 150),
                page: Some(format!("https://archive.org/details/{id}#{half}")),
                media: Some(Grab::Cut(link, pos, rng.random_range(12.0..24.0))),
                license: "Public domain".into(),
                attribution: format!("from {} (Prelinger Archives)", text::clean(&title, 80)),
                ..Default::default()
            });
        }
        Ok(out)
    }
}

/// Downloads, checks and converts one item, then adds it to the library.
pub async fn take(w: &World, src: Option<&Source>, f: &Found, force: bool) -> Result<Added> {
    let m = &w.core.media;
    let mut f = f.clone();
    if f.kind == "joke" && (!harmless(&f.body) || !text::is_english(&f.body)) || !f.title.is_empty() && safety::blocked(&f.title).is_some()
    {
        bail!("did not pass the content filter");
    }
    if !force
        && let Some((of, why)) = library::duplicate(
            &w.db,
            &New {
                kind: f.kind.clone(),
                title: f.title.clone(),
                body: f.body.clone(),
                source_id: src.map(|s| s.id),
                source_key: Some(f.key.clone()).filter(|k| !k.is_empty()),
                url: f.page.clone(),
                ..Default::default()
            },
        )
        .await?
    {
        return Ok(Added::Duplicate { of, why });
    }
    let media = f.media.clone();
    let ready = match &media {
        None => None,
        Some(Grab::Card(caption)) => Some(m.picture(originals::card(caption)?, &w.files).await?),
        Some(g) => {
            library::room_for(w, 60 << 20).await?;
            let t = match g {
                Grab::Url(u) if social_host(u).is_some() => {
                    let url = w.core.net.check(u)?;
                    let (file, info) = m.from_link(&url).await?;
                    let site = social_host(u).unwrap_or("tiktok.com");
                    f.title = text::clean(&s(&info["title"]), 150);
                    let who = Some(s(&info["uploader"])).filter(|u| !u.is_empty()).unwrap_or_else(|| s(&info["channel"]));
                    f.attribution = if who.is_empty() {
                        format!("via {site}")
                    } else {
                        format!("@{} on {}", who.trim_start_matches('@'), site.trim_end_matches(".com"))
                    };
                    f.key = format!("{site}:{}", s(&info["id"]));
                    f.license = "shared with permission (you confirmed)".into();
                    if f.category.as_deref().unwrap_or("").is_empty() {
                        f.category = Some(if site == "tiktok.com" { "tiktok" } else { "reels" }.into());
                    }
                    if !f.title.is_empty() && (safety::blocked(&f.title).is_some() || !harmless(&f.title)) {
                        bail!("did not pass the content filter");
                    }
                    file
                }
                Grab::Url(u) => {
                    let t = m.temp("in");
                    w.core.net.save(u, &t.0, if f.kind == "picture" { 25 << 20 } else { crate::media::MAX_INPUT }).await?;
                    t
                }
                Grab::Path(p) => {
                    if tokio::fs::metadata(p).await?.len() > crate::media::MAX_INPUT {
                        bail!("this file is larger than 200 MB");
                    }
                    let t = m.temp("in");
                    tokio::fs::copy(p, &t.0).await?;
                    t
                }
                Grab::Cut(u, pos, secs) => {
                    let whole = m.temp("mp4");
                    let t = m.temp("in");
                    w.core.net.save(u, &whole.0, 20 << 20).await?;
                    m.cut(&whole.0, &t.0, *pos, *secs).await?;
                    t
                }
                Grab::Card(_) => m.temp("in"),
            };
            Some(convert(w, &t.0, &f.kind).await?)
        }
    };
    if src.is_some_and(|s| s.kind == "link")
        && let Some(d) = ready.as_ref().and_then(|r| r.duration)
        && !(3.0..=75.0).contains(&d)
    {
        bail!("this clip is not a short reel");
    }
    let n = New {
        kind: f.kind.clone(),
        title: f.title.clone(),
        body: f.body.clone(),
        category: f.category.clone().or(src.map(|s| s.category.clone())).unwrap_or_default(),
        source_id: src.map(|s| s.id),
        source_key: Some(f.key.clone()).filter(|k| !k.is_empty()),
        url: f.page.clone(),
        license: f.license.clone(),
        attribution: f.attribution.clone(),
        approved: src.is_some_and(|s| s.auto_approve),
        ready,
        force,
    };
    library::add(w, n).await
}

/// Chooses the right conversion from the file's content.
pub async fn convert(w: &World, file: &std::path::Path, kind: &str) -> Result<Ready> {
    if sniff_file(file).await?.is_image() {
        w.core.media.picture(tokio::fs::read(file).await?, &w.files).await
    } else {
        w.core.media.clip(file, &w.files, kind == "gif").await
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary {
    pub found: usize,
    pub added: usize,
    pub known: usize,
    pub failed: usize,
}

/// Fetches new items. One source at a time, a few items each, and nothing while there is plenty in stock.
pub async fn refresh(w: &Arc<World>, id: i64, asked: bool) -> Result<Summary> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let src = get(&w.db, id).await?;
    sqlx::query("UPDATE sources SET last_run = ? WHERE id = ?").bind(now()).bind(id).execute(&w.db).await?;
    if src.kind == "giphy" {
        bail!("this source has nothing to fetch ahead of time");
    }
    let stock: i64 =
        sqlx::query_scalar("SELECT count(*) FROM content WHERE source_id = ? AND status IN ('approved', 'pending') AND sends = 0")
            .bind(id)
            .fetch_one(&w.db)
            .await?;
    let (enough, batch) = if matches!(src.kind.as_str(), "dadjoke" | "jokeapi" | "facts") { (60, 30) } else { (15, 5) };
    if stock >= enough && !asked && src.kind != "folder" {
        return Ok(Summary::default());
    }
    let mut sum = Summary::default();
    let mut found = match src.find(w).await {
        Ok(f) => f,
        Err(e) => {
            let e = tmb_brain::secrets::redact(&format!("{e:#}")).into_owned();
            sqlx::query("UPDATE sources SET last_error = ? WHERE id = ?").bind(&e).bind(id).execute(&w.db).await?;
            w.log(Level::Warning, "SOURCE", None, format!("{} could not be refreshed: {e}", src.name), Value::Null).await;
            w.core.hub.changed("sources");
            bail!(e);
        }
    };
    sum.found = found.len();
    if src.kind != "folder" {
        found.shuffle(&mut rand::rng());
    }
    let mut last_error = None;
    for f in found {
        if sum.added >= batch || sum.failed >= 6 || w.stop.is_cancelled() {
            break;
        }
        match take(w, Some(&src), &f, false).await {
            Ok(Added::Added { .. }) => sum.added += 1,
            Ok(Added::Duplicate { .. }) => sum.known += 1,
            Err(e) => {
                sum.failed += 1;
                let e = tmb_brain::secrets::redact(&format!("{e:#}")).into_owned();
                if e.contains(crate::net::SLOWER) {
                    // The rest waits for the next round. Asking again now would only make it worse.
                    last_error = Some(e);
                    break;
                }
                if f.media.is_some() {
                    sqlx::query("INSERT INTO imports(source_id, url, status, error, at, data) VALUES (?,?,'failed',?,?,?)")
                        .bind(id)
                        .bind(f.page.as_deref().unwrap_or(&f.title))
                        .bind(&e)
                        .bind(now())
                        .bind(serde_json::to_string(&f)?)
                        .execute(&w.db)
                        .await?;
                }
                last_error = Some(e);
            }
        }
        if f.media.is_some() {
            w.nap(1).await;
        }
    }
    let ok = last_error.is_none() || sum.added > 0;
    sqlx::query(
        "UPDATE sources SET last_ok = CASE WHEN ?1 THEN ?2 ELSE last_ok END, last_error = ?3, imported = imported + ?4 WHERE id = ?5",
    )
    .bind(ok)
    .bind(now())
    .bind(if ok { None } else { last_error })
    .bind(sum.added as i64)
    .bind(id)
    .execute(&w.db)
    .await?;
    w.log(
        if ok { Level::Info } else { Level::Warning },
        "SOURCE",
        None,
        format!("{}: {} new, {} already known, {} failed", src.name, sum.added, sum.known, sum.failed),
        Value::Null,
    )
    .await;
    w.core.hub.changed("sources");
    Ok(sum)
}

/// Checks that a source answers, and shows a few of the things it would import. Imports nothing.
pub async fn test(w: &World, id: i64) -> Result<Value> {
    let src = get(&w.db, id).await?;
    let t = Instant::now();
    let r = match src.kind.as_str() {
        "link" => {
            if w.core.media.ytdlp.is_none() {
                Err(anyhow!("yt-dlp was not found. Run setup.bat to install it"))
            } else {
                src.find(w).await
            }
        }
        _ => src.find(w).await,
    };
    let ms = t.elapsed().as_millis() as i64;
    Ok(match r {
        Ok(f) => {
            json!({"ok": true, "ms": ms, "found": f.len(), "samples": f.iter().take(4).map(|x| json!({"kind": x.kind, "title": if x.title.is_empty() { text::clean(&x.body, 140) } else { x.title.clone() }, "page": x.page, "credit": x.attribution})).collect::<Vec<_>>()})
        }
        Err(e) => json!({"ok": false, "ms": ms, "error": tmb_brain::secrets::redact(&format!("{e:#}"))}),
    })
}

/// Registers a link for import and returns the job number. `run_import` does the work.
pub async fn queue_link(w: &World, link: &str, category: &str) -> Result<i64> {
    let u = w.core.net.check(link)?;
    let f = Found {
        kind: "video".into(),
        page: Some(u.to_string()),
        media: Some(Grab::Url(u.to_string())),
        category: Some(category.into()),
        ..Default::default()
    };
    if let Some((of, why)) = library::duplicate(&w.db, &New { kind: "video".into(), url: f.page.clone(), ..Default::default() }).await? {
        bail!("already in the library as item {of} ({why})");
    }
    let src: Option<i64> = sqlx::query_scalar("SELECT id FROM sources WHERE kind = 'link' LIMIT 1").fetch_optional(&w.db).await?;
    Ok(sqlx::query("INSERT INTO imports(source_id, url, status, at, data) VALUES (?,?,'running',?,?)")
        .bind(src)
        .bind(u.as_str())
        .bind(now())
        .bind(serde_json::to_string(&f)?)
        .execute(&w.db)
        .await?
        .last_insert_rowid())
}

/// Runs or repeats an import and writes down how it went.
pub async fn run_import(w: &World, id: i64) -> Result<()> {
    let (source, raw): (Option<i64>, String) = sqlx::query_as("SELECT source_id, data FROM imports WHERE id = ?")
        .bind(id)
        .fetch_optional(&w.db)
        .await?
        .ok_or_else(|| anyhow!("that import no longer exists"))?;
    let mut f: Found = serde_json::from_str(&raw)?;
    sqlx::query("UPDATE imports SET status = 'running', error = NULL, at = ? WHERE id = ?").bind(now()).bind(id).execute(&w.db).await?;
    w.core.hub.changed("sources");
    let src = match source {
        Some(i) => get(&w.db, i).await.ok(),
        None => None,
    };
    let done: Result<Added> = async {
        let from_link = src.as_ref().is_none_or(|s| s.kind == "link");
        // A list refresh already goes through `take`, which honours auto-approve. A paste in the library still waits.
        let Some(Grab::Url(u)) = f.media.clone().filter(|_| from_link) else { return take(w, src.as_ref(), &f, false).await };
        library::room_for(w, 60 << 20).await?;
        let url = w.core.net.check(&u)?;
        let host = url.host_str().unwrap_or("").trim_start_matches("www.").to_string();
        let social = ["tiktok.com", "instagram.com"].iter().find(|h| host == **h || host.ends_with(&format!(".{h}")));
        let file = match social {
            Some(site) => {
                let (t, info) = w.core.media.from_link(&url).await?;
                f.title = text::clean(&s(&info["title"]), 150);
                let who = Some(s(&info["uploader"])).filter(|u| !u.is_empty()).unwrap_or_else(|| s(&info["channel"]));
                f.attribution = if who.is_empty() {
                    format!("via {site}")
                } else {
                    format!("@{} on {}", who.trim_start_matches('@'), site.trim_end_matches(".com"))
                };
                f.key = format!("{site}:{}", s(&info["id"]));
                f.license = "shared with permission (you confirmed)".into();
                if f.category.as_deref().unwrap_or("").is_empty() {
                    f.category = Some(if *site == "tiktok.com" { "tiktok" } else { "reels" }.into());
                }
                t
            }
            None => {
                let t = w.core.media.temp("in");
                w.core.net.save(&u, &t.0, crate::media::MAX_INPUT).await?;
                f.title = url.path_segments().and_then(|mut p| p.next_back()).unwrap_or("").to_string();
                f.attribution = format!("via {host}");
                t
            }
        };
        let mut head = vec![0u8; 16];
        let n = tokio::io::AsyncReadExt::read(&mut tokio::fs::File::open(&file.0).await?, &mut head).await?;
        f.kind = match sniff(&head[..n]) {
            Some(t) if t.is_image() => "picture",
            Some(crate::media::Sniffed::Gif) => "gif",
            Some(t) if t.is_clip() => "video",
            _ => bail!("that link does not lead to a picture or video"),
        }
        .into();
        let ready = convert(w, &file.0, &f.kind).await?;
        library::add(
            w,
            New {
                kind: f.kind.clone(),
                title: f.title.clone(),
                category: f.category.clone().unwrap_or_default(),
                source_id: source,
                source_key: Some(f.key.clone()).filter(|k| !k.is_empty()),
                url: Some(u),
                license: f.license.clone(),
                attribution: f.attribution.clone(),
                ready: Some(ready),
                ..Default::default()
            },
        )
        .await
    }
    .await;
    let (status, error, content) = match &done {
        Ok(Added::Added { id }) => ("done", None, Some(*id)),
        Ok(Added::Duplicate { of, why }) => ("duplicate", Some(why.to_string()), Some(*of)),
        Err(e) => ("failed", Some(tmb_brain::secrets::redact(&format!("{e:#}")).into_owned()), None),
    };
    sqlx::query("UPDATE imports SET status = ?, error = ?, content_id = ?, attempts = attempts + 1, at = ? WHERE id = ?")
        .bind(status)
        .bind(&error)
        .bind(content)
        .bind(now())
        .bind(id)
        .execute(&w.db)
        .await?;
    let (level, text) = match status {
        "done" => (Level::Success, "Import finished. It waits for your approval".to_string()),
        "duplicate" => (Level::Info, format!("Import skipped, it is already in the library ({})", error.unwrap_or_default())),
        _ => (Level::Warning, format!("Import failed: {}", error.unwrap_or_default())),
    };
    w.log(level, "MEDIA", None, text, json!({"import": id, "content": content})).await;
    w.core.hub.changed("sources");
    Ok(())
}

/// A GIF for this moment, straight from GIPHY into a temporary file. Their terms do not allow keeping it.
pub async fn live_gif(w: &World, query: &str) -> Result<Option<crate::media::Temp>> {
    let Some(src) = list(&w.db).await?.into_iter().find(|s| s.kind == "giphy" && s.enabled && s.key_enc.is_some()) else { return Ok(None) };
    let rating = Some(src.cfg("rating")).filter(|r| ["g", "pg", "pg-13"].contains(&r.as_str())).unwrap_or_else(|| "pg".into());
    let v = w
        .core
        .net
        .json(&format!(
            "https://api.giphy.com/v1/gifs/search?api_key={}&q={}&limit=8&rating={rating}&lang=en",
            enc(&src.key(w)?),
            enc(&text::clean(query, 50))
        ))
        .await;
    let ok = v.is_ok();
    sqlx::query("UPDATE sources SET last_run = ?1, last_ok = CASE WHEN ?2 THEN ?1 ELSE last_ok END, last_error = ?3 WHERE id = ?4")
        .bind(now())
        .bind(ok)
        .bind(v.as_ref().err().map(|e| e.to_string()))
        .bind(src.id)
        .execute(&w.db)
        .await?;
    let v = v?;
    let Some(hit) = v["data"].as_array().and_then(|a| a.choose(&mut rand::rng()).cloned()) else { return Ok(None) };
    let link = ["downsized_small", "fixed_height", "original"].iter().map(|k| s(&hit["images"][*k]["mp4"])).find(|u| !u.is_empty());
    let Some(link) = link else { return Ok(None) };
    let t = w.core.media.temp("mp4");
    w.core.net.save(&link, &t.0, 8 << 20).await?;
    Ok(sniff_file(&t.0).await.is_ok_and(|x| x.is_clip()).then_some(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grim_titles_and_serious_text_are_kept_out() {
        for t in ["Cat surgery 2014", "Dogs of war", "Goat slaughter", "Injured duck"] {
            assert!(GRIM.is_match(t), "{t}");
        }
        for t in ["Kitten plays with string", "Goat on a roof", "Awarded duck of the year"] {
            assert!(!GRIM.is_match(t), "{t}");
        }
        assert!(harmless("Why did the scarecrow win an award? He was outstanding in his field."));
        assert!(!harmless("my grandfather died yesterday"));
        assert_eq!(strip_html("<a href=\"x\">Jane &amp; Co</a>"), "Jane & Co");
    }

    #[test]
    fn the_catalogue_is_consistent() {
        for k in KINDS {
            assert!(serde_json::from_str::<Value>(k.config).unwrap().is_object(), "{}", k.kind);
            assert!(k.gives.iter().all(|g| library::KINDS.contains(g)), "{}", k.kind);
        }
    }

    #[test]
    fn only_public_tiktok_and_instagram_links_are_kept() {
        let got = parse_links(
            "https://www.tiktok.com/@cook/video/1\nhttps://vm.tiktok.com/abc\nhttp://tiktok.com/@x/video/2\nhttps://example.com/x\nhttps://www.instagram.com/reel/xyz/\nhttps://www.tiktok.com/@cook/video/1",
        );
        assert_eq!(got, ["https://tiktok.com/@cook/video/1", "https://vm.tiktok.com/abc", "https://instagram.com/reel/xyz"]);
    }
}
