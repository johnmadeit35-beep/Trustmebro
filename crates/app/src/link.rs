//! The only door to Telegram. Everything the bot sends passes through `Link::send`.
//! The demo has a link that goes nowhere, and the simulator has none at all.
use anyhow::{Result, anyhow, bail};
use futures::StreamExt;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use teloxide::adaptors::throttle::{Limits, Throttle};
use teloxide::net::Download;
use teloxide::prelude::*;
use teloxide::types::{ChatAction, FileId, InputFile, Me, Message, MessageId, ReactionType, ReplyParameters, ThreadId};
use teloxide::{ApiError, RequestError};
use tmb_brain::secrets::redact;

/// Why something could not be delivered, in terms the rest of the app can act on.
#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    /// The bot is no longer in this chat.
    Gone(String),
    /// The group does not allow this kind of message.
    Denied(String),
    /// The group became a supergroup with a new id.
    Moved(i64),
    BadFile(String),
    /// Telegram rejects the token.
    Token,
    Other(String),
}
impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fail::Gone(_) => f.write_str("the bot is not in this group any more"),
            Fail::Denied(_) => f.write_str("this group does not allow the bot to send that"),
            Fail::Moved(_) => f.write_str("the group has moved to a new id"),
            Fail::BadFile(e) => write!(f, "Telegram did not accept the file: {e}"),
            Fail::Token => f.write_str("Telegram rejects the bot token"),
            Fail::Other(e) => f.write_str(e),
        }
    }
}
impl std::error::Error for Fail {}

impl From<RequestError> for Fail {
    fn from(e: RequestError) -> Fail {
        use ApiError as A;
        let said = redact(&e.to_string()).into_owned();
        match e {
            RequestError::MigrateToChatId(id) => Fail::Moved(id.0),
            RequestError::Network(e) => {
                Fail::Other(if e.is_timeout() { "Telegram took too long to answer".into() } else { "Telegram could not be reached".into() })
            }
            RequestError::Api(A::InvalidToken) => Fail::Token,
            RequestError::Api(
                A::BotKicked
                | A::BotKickedFromSupergroup
                | A::BotKickedFromChannel
                | A::ChatNotFound
                | A::GroupDeactivated
                | A::BotBlocked
                | A::UserDeactivated
                | A::CantInitiateConversation,
            ) => Fail::Gone(said),
            RequestError::Api(
                A::WrongFileId
                | A::WrongFileIdOrUrl
                | A::FileIdInvalid
                | A::ImageProcessFailed
                | A::PhotoAsInputFileRequired
                | A::RequestEntityTooLarge
                | A::WrongHttpUrl
                | A::FailedToGetUrlContent,
            ) => Fail::BadFile(said),
            RequestError::Api(_) => {
                let l = said.to_lowercase();
                let any = |w: &[&str]| w.iter().any(|x| l.contains(x));
                if any(&["not a member", "bot was kicked", "chat not found", "group chat was deactivated"]) {
                    Fail::Gone(said)
                } else if any(&[
                    "forbidden",
                    "not enough rights",
                    "have no rights",
                    "restricted",
                    "not allowed",
                    "reactions_",
                    "reaction_invalid",
                ]) {
                    Fail::Denied(said)
                } else if any(&[
                    "wrong file",
                    "file_reference",
                    "wrong type",
                    "sticker_",
                    "video_",
                    "photo_",
                    "invalid_dimensions",
                    "wrong remote file",
                ]) {
                    Fail::BadFile(said)
                } else {
                    Fail::Other(said)
                }
            }
            _ => Fail::Other(said),
        }
    }
}

#[derive(Clone, Copy)]
pub struct File<'a> {
    /// Set once Telegram has the file. Sending by id costs no upload.
    pub id: Option<&'a str>,
    pub path: &'a Path,
}

#[derive(Clone, Copy)]
pub enum Item<'a> {
    Text(&'a str),
    Sticker(File<'a>),
    Photo { file: File<'a>, caption: &'a str },
    Video { file: File<'a>, caption: &'a str, thumb: Option<&'a Path>, size: (i64, i64), seconds: f64 },
    Gif { file: File<'a>, caption: &'a str, size: (i64, i64), seconds: f64 },
}

/// Where a message goes.
#[derive(Clone, Copy, Debug, Default)]
pub struct To {
    pub chat: i64,
    pub reply_to: Option<i64>,
    /// Forum topic.
    pub topic: Option<i32>,
}
impl To {
    pub fn chat(chat: i64) -> To {
        To { chat, ..Default::default() }
    }
}

pub struct Tg {
    bot: Throttle<Bot>,
    poll: Bot,
    pub me: OnceLock<Me>,
}

pub enum Link {
    Telegram(Box<Tg>),
    /// Accepts everything, delivers nothing. Hands out message numbers.
    Demo(AtomicI64),
    /// Production without a bot token.
    Off,
}

macro_rules! aimed {
    ($r:expr, $to:expr) => {{
        let mut r = $r;
        if let Some(m) = $to.reply_to {
            r = r.reply_parameters(ReplyParameters::new(MessageId(m as i32)).allow_sending_without_reply());
        }
        if let Some(t) = $to.topic {
            r = r.message_thread_id(ThreadId(MessageId(t)));
        }
        r
    }};
}

impl Tg {
    pub fn new(token: &str, api: Option<&str>) -> Result<Tg> {
        let client = |secs| {
            reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(secs)).tcp_nodelay(true).build()
        };
        let make = |c| -> Result<Bot> {
            let b = Bot::with_client(token, c);
            Ok(match api {
                Some(u) => b.set_api_url(u.parse().map_err(|_| anyhow!("TELEGRAM_API_URL is not a valid address"))?),
                None => b,
            })
        };
        // Uploading a 48 MB video over a home connection takes a while.
        Ok(Tg { bot: Throttle::new_spawn(make(client(300)?)?, Limits::default()), poll: make(client(45)?)?, me: OnceLock::new() })
    }

    pub async fn hello(&self) -> Result<Me, Fail> {
        let me = self.poll.get_me().await?;
        self.me.set(me.clone()).ok();
        Ok(me)
    }
    pub fn poll(&self) -> &Bot {
        &self.poll
    }
}

impl Link {
    pub fn tg(&self) -> Option<&Tg> {
        if let Link::Telegram(t) = self { Some(t) } else { None }
    }

    /// Delivers one item. Returns the message number and, for files, the id for next time.
    pub async fn send(&self, to: To, item: Item<'_>) -> Result<(i64, Option<String>), Fail> {
        match self {
            Link::Off => Err(Fail::Other("no bot token is set".into())),
            Link::Demo(n) => Ok((n.fetch_add(1, Ordering::Relaxed), None)),
            Link::Telegram(t) => {
                let file = match item {
                    Item::Text(_) => None,
                    Item::Sticker(f) | Item::Photo { file: f, .. } | Item::Video { file: f, .. } | Item::Gif { file: f, .. } => Some(f),
                };
                if let Some(id) = file.and_then(|f| f.id) {
                    match t.once(to, item, Some(id)).await {
                        // The id may belong to an earlier bot. Upload the file again.
                        Err(Fail::BadFile(_)) if file.is_some_and(|f| f.path.is_file()) => {}
                        other => return other,
                    }
                }
                if file.is_some_and(|f| !f.path.is_file()) {
                    return Err(Fail::BadFile("the file is missing on this computer".into()));
                }
                t.once(to, item, None).await
            }
        }
    }

    pub async fn react(&self, chat: i64, message: i64, emoji: &str) -> Result<(), Fail> {
        match self {
            Link::Off => Err(Fail::Other("no bot token is set".into())),
            Link::Demo(_) => Ok(()),
            Link::Telegram(t) => {
                t.bot
                    .set_message_reaction(ChatId(chat), MessageId(message as i32))
                    .reaction([ReactionType::Emoji { emoji: emoji.into() }])
                    .await?;
                Ok(())
            }
        }
    }

    /// Shows "typing…" and its relatives. Purely cosmetic, so errors do not matter.
    pub async fn acting(&self, to: To, what: ChatAction) {
        if let Link::Telegram(t) = self {
            let r = t.bot.send_chat_action(ChatId(to.chat), what);
            match to.topic {
                Some(id) => r.message_thread_id(ThreadId(MessageId(id))).await.ok(),
                None => r.await.ok(),
            };
        }
    }

    /// Fetches a file members posted, with a size limit.
    pub async fn download(&self, file_id: &str, max: usize) -> Result<Vec<u8>> {
        let Link::Telegram(t) = self else { bail!("there is nothing to download here") };
        for wait in [500, 1500] {
            match t.fetch(file_id, max).await {
                // Trying again does not make a file smaller.
                Err(e) if !e.to_string().contains("too ") => tokio::time::sleep(Duration::from_millis(wait)).await,
                r => return r,
            }
        }
        t.fetch(file_id, max).await
    }
}

impl Tg {
    pub async fn fetch(&self, file_id: &str, max: usize) -> Result<Vec<u8>> {
        let f = self.poll.get_file(FileId(file_id.into())).await.map_err(Fail::from)?;
        if f.size as usize > max {
            bail!("the file is too large");
        }
        let mut s = self.poll.download_file_stream(&f.path);
        let mut out = vec![];
        while let Some(c) = s.next().await {
            let c = c.map_err(|e| anyhow!("{}", redact(&e.to_string())))?;
            if out.len() + c.len() > max {
                bail!("the file is too large");
            }
            out.extend_from_slice(&c);
        }
        Ok(out)
    }

    async fn once(&self, to: To, item: Item<'_>, id: Option<&str>) -> Result<(i64, Option<String>), Fail> {
        let chat = ChatId(to.chat);
        let input = |f: File<'_>| match id {
            Some(i) => InputFile::file_id(FileId(i.into())),
            None => InputFile::file(PathBuf::from(f.path)),
        };
        let dims = |(w, h): (i64, i64)| (w.max(0) as u32, h.max(0) as u32);
        let m: Message = match item {
            Item::Text(s) => aimed!(self.bot.send_message(chat, s), to).await?,
            Item::Sticker(f) => aimed!(self.bot.send_sticker(chat, input(f)), to).await?,
            Item::Photo { file, caption } => {
                let mut r = aimed!(self.bot.send_photo(chat, input(file)), to);
                if !caption.is_empty() {
                    r = r.caption(caption);
                }
                r.await?
            }
            Item::Video { file, caption, thumb, size, seconds } => {
                let (w, h) = dims(size);
                let mut r = aimed!(self.bot.send_video(chat, input(file)), to)
                    .supports_streaming(true)
                    .width(w)
                    .height(h)
                    .duration(seconds.round() as u32);
                if let (Some(t), None) = (thumb.filter(|t| t.is_file()), id) {
                    r = r.thumbnail(InputFile::file(PathBuf::from(t)));
                }
                if !caption.is_empty() {
                    r = r.caption(caption);
                }
                r.await?
            }
            Item::Gif { file, caption, size, seconds } => {
                let (w, h) = dims(size);
                let mut r = aimed!(self.bot.send_animation(chat, input(file)), to).width(w).height(h).duration(seconds.round() as u32);
                if !caption.is_empty() {
                    r = r.caption(caption);
                }
                r.await?
            }
        };
        let kept = m
            .sticker()
            .map(|s| &s.file)
            .or_else(|| m.animation().map(|a| &a.file))
            .or_else(|| m.video().map(|v| &v.file))
            .or_else(|| m.photo().and_then(|p| p.last()).map(|p| &p.file))
            .map(|f| f.id.0.clone());
        Ok((m.id.0 as i64, kept))
    }
}
