//! Eyes and ears: turns a picture, a clip or a recording into a few plain words for the brain.
//!
//! A file exists only while this runs, and what was seen or heard never goes into a log.
use crate::events::Level;
use crate::worker::{Part, Turn};
use crate::world::World;
use crate::{media, now};
use anyhow::{Result, bail};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tmb_brain::engine::strip_label;
use tmb_brain::offline::Missed;
use tmb_brain::providers::{AiSettings, Call, Role, Speech};

/// Telegram hands files up to this size to a bot.
const MAX_BYTES: usize = 20 << 20;
/// How many seconds are listened to: of somebody's own voice, and of a video or song they share. Free plans count seconds too.
const OWN: u32 = 300;
const SHARED: u32 = 120;
/// Popular GIFs and stickers come back all day. Long enough for that, short enough to be no archive.
const KEEP: Duration = Duration::from_secs(6 * 3600);

/// A file somebody posted. Nothing is downloaded until it matters.
#[derive(Clone, Debug, Default)]
pub struct Media {
    /// `photo`, `sticker`, `gif`, `video`, `round`, `voice`, `audio` or `file`.
    pub kind: &'static str,
    pub file_id: String,
    /// The same for every copy of one file.
    pub unique: String,
    pub size: usize,
    pub seconds: u32,
    /// File name or song title.
    pub name: String,
}

impl Media {
    /// The sender's own voice. Words in it count like words they typed.
    pub fn speaks(&self) -> bool {
        matches!(self.kind, "voice" | "round")
    }
    /// How a stored message calls it. Rules know these names too.
    pub fn stored(&self) -> &'static str {
        match self.kind {
            "round" => "video",
            "audio" => "file",
            k => k,
        }
    }
    fn spoken_of(&self) -> String {
        let secs = self.seconds;
        match self.kind {
            "photo" => "photo".into(),
            "sticker" => "sticker".into(),
            "gif" => "GIF".into(),
            "round" => format!("round video message of {secs} seconds, recorded by the sender,"),
            k => format!("{k} of {secs} seconds"),
        }
    }
}

/// What can be seen and heard right now: the owner allows it, and a service is able to.
pub struct Able {
    ai: AiSettings,
    eyes: bool,
    ears: bool,
}
impl Able {
    pub async fn now(w: &World) -> Result<Able> {
        let (ai, on) = (w.core.ai.settings().await?, !w.offline().await?);
        Ok(Able { eyes: on && w.core.ai.available(Role::Vision).await, ears: on && w.core.ai.available(Role::Audio).await, ai })
    }
    /// Whether to look, and whether to listen.
    fn of(&self, m: &Media) -> (bool, bool) {
        let (see, hear) = match m.kind {
            "photo" => (self.ai.see_images, false),
            "sticker" => (self.ai.see_stickers, false),
            "gif" => (self.ai.see_gifs, false),
            "video" => (self.ai.see_videos, self.ai.see_videos && self.ai.hear_voice),
            "round" => (self.ai.see_videos, self.ai.hear_voice),
            "voice" | "audio" => (false, self.ai.hear_voice),
            _ => (false, false),
        };
        (see && self.eyes, hear && self.ears)
    }
    pub fn any(&self, m: &Media) -> bool {
        let (see, hear) = self.of(m);
        see || hear
    }
    pub fn hears(&self, m: &Media) -> bool {
        self.of(m).1
    }
}

#[derive(Clone, Debug, Default)]
pub struct Sensed {
    pub seen: String,
    /// Only what was understood well enough to be repeated.
    pub speech: Option<Speech>,
    pub missed: Option<Missed>,
}

#[derive(Default)]
pub struct Recent(Mutex<HashMap<(i64, String), (Instant, Sensed)>>);
impl Recent {
    fn get(&self, key: &(i64, String)) -> Option<Sensed> {
        self.0.lock().expect("lock").get(key).filter(|x| x.0.elapsed() < KEEP).map(|x| x.1.clone())
    }
    fn put(&self, key: (i64, String), s: &Sensed) {
        let mut m = self.0.lock().expect("lock");
        m.retain(|_, x| x.0.elapsed() < KEEP);
        if m.len() >= 300 {
            m.clear();
        }
        m.insert(key, (Instant::now(), s.clone()));
    }
}

/// Looks at and listens to one file, or to all photos of an album at once. Never fails: what went wrong is in `missed`.
async fn take(w: &Arc<World>, chat: i64, files: &[Media], (see, hear): (bool, bool), question: &str) -> Sensed {
    let m = &files[0];
    let missed = |why| Sensed { missed: Some(why), ..Default::default() };
    if !see && !hear {
        return missed(if m.kind == "file" { Missed::Unknown } else { Missed::Off });
    }
    if files.iter().any(|m| m.size > MAX_BYTES) {
        return missed(Missed::Large);
    }
    // One chat never learns from another one's files, and another question deserves another look.
    let asked = if see { media::sha256(question.as_bytes()) } else { String::new() };
    let key = |id: &str| (chat, format!("{id} {see} {hear} {asked}"));
    let id = files.iter().map(|m| m.unique.as_str()).collect::<Vec<_>>().join("+");
    if let Some(s) = w.senses.get(&key(&id)) {
        return s;
    }
    let limit = Duration::from_secs(w.core.cfg.media_timeout);
    let done = tokio::time::timeout(limit, work(w, chat, files, (see, hear), question, &key)).await;
    let what = match m.kind {
        _ if files.len() > 1 => "an album",
        "photo" => "a picture",
        "sticker" => "a sticker",
        "gif" => "a GIF",
        "voice" => "a voice message",
        "audio" => "an audio file",
        _ => "a video",
    };
    match done.unwrap_or_else(|_| Err(anyhow::anyhow!("it took longer than {} seconds", limit.as_secs()))) {
        Ok(s) => {
            w.senses.put(key(&id), &s);
            let how = match (&s.speech, s.seen.is_empty(), s.missed) {
                (_, _, Some(_)) => format!("Could make nothing out in {what}"),
                (Some(x), false, _) => format!("Looked at and listened to {what}, {}", heard_as(x)),
                (Some(x), true, _) => format!("Listened to {what}, {}", heard_as(x)),
                _ => format!("Looked at {what}"),
            };
            w.log(Level::Info, "MEDIA", Some(chat), how, Value::Null).await;
            s
        }
        Err(e) => {
            w.log(Level::Warning, "MEDIA", Some(chat), format!("Could not look at or listen to {what}: {e:#}"), Value::Null).await;
            missed(Missed::Unclear)
        }
    }
}

fn heard_as(s: &Speech) -> String {
    let language = if s.language.is_empty() { "unknown language" } else { &s.language };
    format!("{}, {:.0}% sure", language.chars().take(20).collect::<String>(), s.sure * 100.0)
}

async fn work(
    w: &Arc<World>,
    chat: i64,
    files: &[Media],
    (see, hear): (bool, bool),
    question: &str,
    key: &impl Fn(&str) -> (i64, String),
) -> Result<Sensed> {
    let (m, mut pictures, mut clip) = (&files[0], vec![], None);
    for f in files {
        let bytes = w.link.download(&f.file_id, MAX_BYTES).await?;
        match media::sniff(&bytes) {
            Some(k) if k.is_image() && see => {
                pictures.push(tokio::task::spawn_blocking(move || media::jpeg(&media::decode(&bytes)?, 1024, 82)).await??)
            }
            Some(k) if k.is_clip() || k.is_sound() => clip = Some(bytes),
            _ => {}
        }
    }
    if !pictures.is_empty() {
        let what = if pictures.len() > 1 { format!("set of {} photos", pictures.len()) } else { m.spoken_of() };
        return Ok(Sensed { seen: w.brain.describe(chat, &what, question, pictures, now()).await?, ..Default::default() });
    }
    let Some(bytes) = clip else { return Ok(Sensed { missed: Some(Missed::Unknown), ..Default::default() }) };
    // The same clip sent again as a new file.
    let print = media::sha256(&bytes);
    if let Some(s) = w.senses.get(&key(&print)) {
        return Ok(s);
    }
    let f = w.core.media.temp("in");
    tokio::fs::write(&f.0, bytes).await?;
    let p = w.core.media.probe(&f.0).await?;
    let eyes = async {
        if !see || p.video.is_empty() {
            return Ok(None);
        }
        // Short clips need fewer looks, and frames that show the same thing again need none.
        let n = ((3.0 + p.duration / 5.0).ceil() as u32).clamp(1, w.core.cfg.video_frames);
        let frames = w.core.media.frames(&f.0, p.duration, n, 640).await?;
        let frames = tokio::task::spawn_blocking(move || media::distinct(frames)).await?;
        if frames.is_empty() {
            bail!("no picture could be read from it");
        }
        w.brain.describe(chat, &m.spoken_of(), question, frames, now()).await.map(Some)
    };
    let ears = async {
        if !hear || p.audio.is_empty() {
            return Ok(None);
        }
        let Some(wav) = w.core.media.sound(&f.0, if m.speaks() { OWN } else { SHARED }).await? else { return Ok(None) };
        let call = Call { world: &w.db, at: now(), group: Some(chat), only: None };
        w.core.ai.transcribe(&wav, call).await.map(Some)
    };
    let (seen, speech): (Result<Option<String>>, Result<Option<Speech>>) = tokio::join!(eyes, ears);
    let (seen, speech) = match (seen, speech) {
        // Half of it is better than nothing.
        (Ok(a), Ok(b)) => (a, b),
        (Ok(Some(a)), Err(e)) => {
            w.log(Level::Warning, "MEDIA", Some(chat), format!("Could not listen to a video: {e:#}"), Value::Null).await;
            (Some(a), None)
        }
        (Err(e), Ok(Some(b))) => {
            w.log(Level::Warning, "MEDIA", Some(chat), format!("Could not look at a video: {e:#}"), Value::Null).await;
            (None, Some(b))
        }
        (Err(e), _) | (_, Err(e)) => return Err(e),
    };
    let speech = speech.filter(|s| s.sure >= Speech::ROUGH && !s.text.is_empty());
    let seen = seen.unwrap_or_default();
    let missed = (seen.is_empty() && speech.is_none()).then_some(Missed::Unclear);
    let s = Sensed { seen, speech, missed };
    w.senses.put(key(&print), &s);
    Ok(s)
}

/// Uses eyes and ears on what somebody sent and writes the result into the stored messages. With `words_only` nothing
/// but the sender's own voice is listened to. Returns why, when nothing at all could be made out.
pub async fn perceive(w: &Arc<World>, chat: i64, t: &mut Turn, able: &Able, words_only: bool) -> Result<Option<(&'static str, Missed)>> {
    let question = strip_label(&t.heard().msg.text);
    let mut jobs: Vec<(usize, Vec<Media>, (bool, bool))> = vec![];
    for (i, p) in t.parts.iter().enumerate() {
        let Some(m) = &p.media else { continue };
        let (see, hear) = able.of(m);
        let want = if words_only { (false, hear && m.speaks()) } else { (see, hear) };
        let want = (want.0 && !p.seen, want.1 && !p.listened);
        if !want.0 && !want.1 && (words_only || p.seen || p.listened) {
            continue;
        }
        // Photos that arrive together are one album and get one look.
        let room = jobs.len() < 4;
        match jobs.iter_mut().find(|j| m.kind == "photo" && j.1[0].kind == "photo" && j.1.len() < 8) {
            Some(j) => {
                j.0 = i;
                j.1.push(m.clone());
            }
            None if room => jobs.push((i, vec![m.clone()], want)),
            None => {}
        }
    }
    let all = jobs.iter().map(|(_, files, want)| take(w, chat, files, *want, &question));
    let results = futures::future::join_all(all).await;
    let mut missed = None;
    let mut got = false;
    for ((i, files, want), r) in jobs.iter().zip(results) {
        let p = &mut t.parts[*i];
        (p.seen, p.listened) = (p.seen || want.0 || !words_only, p.listened || want.1 || !words_only);
        match r.missed {
            Some(why) => missed = Some((files[0].stored(), why)),
            None => got = true,
        }
        write(w, p, &files[0], &r).await?;
    }
    // A question about somebody else's file is about that file.
    if !words_only
        && let Some(m) = t.parent.take().filter(|_| t.parts.iter().all(|p| p.media.is_none()))
        && able.any(&m)
    {
        let r = take(w, chat, std::slice::from_ref(&m), able.of(&m), &question).await;
        let p = t.parts.last_mut().expect("a turn has a message");
        let text = content(&m, &r);
        w.brain.note_parent(&mut p.heard, if m.kind == "round" { "video" } else { m.kind }, &text).await?;
        got = true;
    }
    Ok(missed.filter(|_| !got))
}

/// Everything known about a file that is not the sender's own voice.
fn content(m: &Media, r: &Sensed) -> String {
    let mut out: Vec<String> = [&m.name, &r.seen].into_iter().filter(|s| !s.is_empty()).cloned().collect();
    if let Some(s) = &r.speech {
        let (words, how) = words_of(s);
        let how = if how.is_empty() { String::new() } else { format!(" ({how})") };
        out.push(format!("heard in it{how}: \"{}\"", words.chars().take(500).collect::<String>()));
    }
    if r.missed.is_some() {
        out.push("you could not make out what is in it".into());
    }
    out.join(". ")
}

/// The words, in English where the listener translated them, and what he should know about them.
fn words_of(s: &Speech) -> (&str, String) {
    let foreign = !s.language.is_empty() && !s.language.to_lowercase().contains("english");
    let translated = foreign && !s.english.is_empty();
    let mut how = vec![];
    if foreign {
        how.push(format!("in {}{}", s.language, if translated { ", translated" } else { "" }));
    }
    if s.sure < Speech::CLEAR {
        how.push("hard to hear, some words may be wrong".into());
    }
    (if translated { &s.english } else { &s.text }, how.join(", "))
}

async fn write(w: &World, p: &mut Part, m: &Media, r: &Sensed) -> Result<()> {
    if !m.speaks() {
        return w.brain.note_media(&mut p.heard, &content(m, r)).await;
    }
    let mut about: Vec<String> = vec![];
    if m.kind == "round" {
        about.push("a round video of themselves".into());
        about.extend(Some(r.seen.clone()).filter(|s| !s.is_empty()));
    }
    if p.words && r.speech.is_none() {
        // The words were known before, now he has looked as well.
        return w.brain.note_media(&mut p.heard, &about.join(". ")).await;
    }
    let mut msg = p.msg.clone();
    match &r.speech {
        Some(s) => {
            let (words, how) = words_of(s);
            about.extend(Some(how).filter(|s| !s.is_empty()));
            msg.text = format!("{words} {}", msg.text).trim().to_string();
            p.words = true;
        }
        None => about.push("you could not make out any words".into()),
    }
    msg.about = about.join(". ");
    p.heard = w.brain.listened(msg, &p.heard).await?;
    Ok(())
}
