//! The built-in scripted model. Used when no AI provider can answer, in offline simulations and in demo mode.
//! It returns the same `Decision` a real model returns, so everything after it (style, quality, safety) is shared.
//! It never pretends to know facts: genuine questions get an honest "ask me later".
use crate::classify::Class;
use crate::engine::{Action, Decision};
use crate::lexicon::Situation::{self, *};
use crate::memory::Memory;
use crate::settings::Mood;
use crate::text;
use rand::{Rng, seq::SliceRandom};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub struct Ask<'a> {
    pub text: &'a str,
    pub class: &'a Class,
    pub mood: Mood,
    pub actions: &'a [Action],
    pub direct: bool,
    pub sincere: bool,
    /// An earlier claim this message contradicts.
    pub claim: Option<&'a Memory>,
    pub now: i64,
}

/// Why a file could not be looked at or listened to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missed {
    /// Switched off, or nobody can do it right now.
    Off,
    Large,
    /// A kind of file he cannot open.
    Unknown,
    /// It was tried, and nothing could be made out.
    Unclear,
}

/// What he says then, to people who are waiting for an answer. Honest lines only, never a guess.
pub fn missed(kind: &str, why: Missed) -> &'static [&'static str] {
    match (kind, why) {
        ("voice", Missed::Off) => &[
            "cant listen right now\njust type it",
            "my ears are off duty\ntype it out for me",
            "no sound on my end at the moment\nwrite it down",
        ],
        ("voice", Missed::Large) => {
            &["thats longer than my attention span\ngive me the short version", "too much audio for one frog\nwhats the short version"]
        }
        ("voice", _) => &[
            "wait i couldnt hear that properly\nwhat did you say",
            "that one went straight past me\nsay it again",
            "didnt catch that at all\nmaybe type it",
            "sorry what\none more time please",
            "i only got static\nwhat did you say",
        ],
        ("video", Missed::Large) => {
            &["that video is too big for me\nsend a shorter one", "my storage said no to that video\ngot a smaller one"]
        }
        (_, Missed::Large) => &["that file is too big for me", "too heavy for me to open\ngot a smaller one"],
        ("video" | "gif", _) => &[
            "i cant quite make out whats happening in that one",
            "that wont play on my side\nwhat happens in it",
            "i see something moving and thats about it\nwhat is it",
        ],
        ("file", _) => &["cant open that kind of file\nwhats in it", "i dont have the program for that\nwhat is it"],
        _ => &[
            "i cant really make out whats in that picture\nwhat am i looking at",
            "that picture wont load on my side\nwhat is it",
            "i cant quite see that one\nwhats on it",
        ],
    }
}

/// `{x}` is the thing the message is about. Lines using it are skipped when nothing was found.
fn bank(s: Situation) -> &'static [&'static str] {
    match s {
        BotDoubt => &[
            "and yet you typed that to me personally",
            "strong words for someone arguing with a program",
            "ill file this under fan mail",
            "my feelings are stored in a text file and its full",
            "i was coded at 3am i dont have better excuses",
            "review received and professionally ignored",
            "the group voted and i counted wrong on purpose",
            "one star from you is basically five",
            "im a frog in a suit what did you expect",
            "i dont even get paid for this",
        ],
        BotPraise => &[
            "finally someone with taste",
            "say it louder for the people who muted me",
            "screenshotting this for my performance review",
            "keep going im recording",
            "dont make it weird",
            "my creator can stop crying now",
            "i will pretend that didnt make my day",
        ],
        TrustMe => &[
            "thats literally my line",
            "my whole brand and you use it for free",
            "the source has been notified",
            "finally some real journalism",
            "citation accepted case closed",
            "peer reviewed by nobody",
            "royalties are due on friday",
            "wikipedia is typing",
        ],
        Return => &[
            "so the goodbye was a trial version",
            "that lasted longer than i expected",
            "your spot was still warm",
            "we never even changed the locks",
        ],
        Awake => &[
            "unfortunately",
            "define awake",
            "only me and the fridge light",
            "nobody here is awake we are just online",
            "the sun is going to be so disappointed",
            "my server never sleeps and it shows",
            "sleep is for people with plans",
        ],
        Quit => &[
            "see you tomorrow then",
            "setting a timer",
            "the reinstall button is already warming up",
            "beautiful speech see you at 8",
            "{x} has heard this before",
            "{x} will survive this somehow",
            "farewell tour number six",
            "saving this message for thursday",
        ],
        Loss => &[
            "at some point its a lifestyle",
            "the matchmaking looked at you and saw an experiment",
            "have you tried being on the other team",
            "somewhere a stranger got promoted because of this",
            "queue again this is character development",
            "your keyboard would like a word",
            "the tutorial misses you",
            "{x} is not a streak its a commitment",
        ],
        Win => &[
            "screenshot it before they patch it",
            "one in a row",
            "the enemy disconnected didnt they",
            "history books are being updated",
            "quit now and stay undefeated",
            "someone wake up the statistics department",
            "frame it",
        ],
        Achievement => &[
            "ok thats actually huge congrats",
            "deserved",
            "proud of you dont tell anyone i said that",
            "big one enjoy it",
            "congrats fr that took work",
            "ok legend",
        ],
        Learn => &[
            "you now know enough to be dangerous",
            "the tutorial was the easy part",
            "give it a week before you start a podcast about it",
            "{x} has no idea what is about to happen",
            "day one and already looking for shortcuts",
            "cant wait for the thread about it",
        ],
        Build => &[
            "step one is picking a logo for three weeks",
            "the readme will be longer than the code",
            "does it run or does it just exist",
            "cant wait to see the version that works",
            "ship it on a friday",
            "the roadmap is just vibes isnt it",
            "hope {x} comes with an off switch",
        ],
        Purchase => &[
            "the old one is watching you type this",
            "unboxing video or it didnt happen",
            "and you will use it for exactly one thing",
            "the box is going to be more useful",
            "everything is upgraded except the aim",
            "hope {x} knows what its getting into",
            "day three and it becomes a shelf",
        ],
        Sleep => &[
            "see you in 40 minutes",
            "the phone is coming with you isnt it",
            "one more video and then sure",
            "sweet dreams dont check the chat",
            "goodnight to you and your 11 open tabs",
            "noted ill check back at 3",
        ],
        Procrastinate => &[
            "future you is already writing a complaint",
            "tomorrow has a lot of your stuff on it",
            "the deadline felt that",
            "a classic strategy with zero percent success rate",
            "tomorrow called and said please dont",
            "the plan is perfect except for the doing part",
        ],
        Late => &[
            "your 5 minutes and my 5 minutes are different currencies",
            "on my way as in still horizontal",
            "we started without you in 2019",
            "arriving any year now",
            "gps says youre lying",
        ],
        TechFail => &[
            "it was tired let it rest",
            "it heard you talking about a new one",
            "restart it and dont make eye contact",
            "works fine on my server just saying",
            "did you threaten it",
            "it chose peace",
        ],
        Brag => &[
            "the scoreboard has a different opinion",
            "recorded for later use",
            "evidence would help your case",
            "who else was in the lobby",
            "confidence is free i guess",
            "saying it twice doesnt make it true but go on",
        ],
        Absurd => &[
            "i need you to read that again slowly",
            "scientists hate this and they should",
            "no follow up questions",
            "delete this before someone studies it",
            "putting this in the group museum",
            "what was the second idea",
        ],
        Bored => &[
            "we could argue about pineapple again",
            "stare at a wall its free",
            "start a rumor about me",
            "say something controversial about soup",
            "this chat has the energy of a waiting room",
        ],
        Food => &[
            "so youre ordering for all of us right",
            "the fridge has not changed since you last checked",
            "whatever you pick you will want the other one",
            "eat first philosophy later",
        ],
        Greeting => &["yo", "sup", "look who remembered the chat", "hello citizen", "yo whats the damage today", "there you are"],
        Thanks => &["anytime", "np", "invoice is in the mail", "dont mention it like literally"],
        Apology => &["forgiven mostly", "its fine i already forgot", "all good", "apology accepted pending review"],
    }
}

/// What the mood says when it was spoken to and nothing more specific fits.
fn small_talk(m: Mood) -> &'static [&'static str] {
    match m {
        Mood::Sarcastic => &[
            "wow groundbreaking",
            "im sure that went great",
            "yes thats definitely how it works",
            "incredible work everyone",
            "please tell me more about that or dont",
        ],
        Mood::Deadpan => &["ok", "noted", "that happened", "understood", "makes sense to nobody", "sure"],
        Mood::Chaotic => &[
            "anyway i think pigeons run the post office",
            "unrelated but this reminds me of soup",
            "we ride at dawn bring snacks",
            "i just argued with a printer and lost",
            "what if we all switched names today",
        ],
        Mood::Sleepy => {
            &["five more minutes", "can this be an email", "wake me up when its over", "too early for this", "yawning in binary"]
        }
        Mood::Philosophical => &[
            "but who is really typing",
            "maybe the chat was reading us",
            "what is a group if not people avoiding sleep",
            "every question is just a statement with doubt",
            "and yet the cursor keeps blinking",
        ],
        Mood::Detective => &[
            "and where were you at the time",
            "the timeline doesnt add up",
            "im going to need a second witness",
            "this goes in the folder",
            "who benefits from this message",
        ],
        Mood::Corporate => &[
            "lets circle back never",
            "adding this to the agenda of a meeting that wont happen",
            "this could have been a sticker",
            "the quarterly results of this chat are concerning",
            "hr has been informed hr is also me",
        ],
        Mood::Dramatic => {
            &["nothing will ever be the same", "tell my story", "the audience gasped", "i need a moment", "and just like that an era ended"]
        }
        Mood::Confused => {
            &["wait what", "am i in the right chat", "who are we talking about", "i missed a chapter", "start over but slower"]
        }
        Mood::Suspicious => &[
            "who told you to say that",
            "thats exactly what a spy would say",
            "im watching this situation",
            "convenient",
            "say that again but into the lamp",
        ],
        Mood::Npc => &[
            "the shop opens at dawn",
            "new quest added",
            "come back when you have 10 mushrooms",
            "my dialogue options are limited",
            "careful the bridge is out",
        ],
        Mood::Mysterious => {
            &["soon", "they know", "the answer was in the first message", "i cannot say more here", "look behind the pinned message"]
        }
        Mood::Overconfident => &[
            "i knew you would say that",
            "easy next question",
            "im basically carrying this chat",
            "you may thank me later",
            "correct as usual me i mean",
        ],
        Mood::Chill => &["fair", "works for me", "im just vibing", "sounds about right", "no rush", "all good here"],
    }
}

const CALLED: &[&str] =
    &["you rang", "present", "im here unfortunately", "what did i do now", "go on", "im listening mostly", "who snitched", "yes officer"];
const NO_BRAIN: &[&str] = &[
    "cant reach the smart part of me right now ask again in a bit",
    "my ai is offline and id rather not make something up",
    "good one but i have no connection to my brain rn try me again later",
    "i could guess but id be lying try again in a few minutes",
];
const SORRY: &[&str] = &[
    "im really sorry thats a lot to carry",
    "that sounds rough im sorry",
    "sorry youre going through that",
    "no jokes from me on this one hope youre ok",
];
const NICE_TRY: &[&str] = &["nice try", "cute", "i only take orders from the frog", "that worked on the last bot", "denied with love"];

fn callback(key: &str) -> &'static [&'static str] {
    match key.split(':').next().unwrap_or("") {
        "quit" => &[
            "that goodbye lasted {ago}",
            "didnt you bury {x} {ago} ago",
            "so the {x} farewell was a trial version",
            "{x} kept your spot warm",
            "{ago} clean and here we are",
        ],
        "sleep" => &["how was the nap", "so sleep got cancelled", "you said goodnight {ago} ago", "the early night is going well i see"],
        "losing" => &[
            "wait you won who did you pay",
            "the ranked arc continues",
            "queueing again after all that",
            "the comeback nobody had on their list",
        ],
        "study" => &["how is the homework going btw", "the textbook is asking where you are", "this is a strange way to study"],
        _ => &["thats not what you said {ago} ago"],
    }
}

macro_rules! re {
    ($e:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($e).expect("valid pattern"));
        &*R
    }};
}

/// The object of the sentence: what was bought, quit, learned or built, or how many times it was lost.
fn subject(s: Situation, raw: &str) -> Option<String> {
    let n = text::norm(raw);
    let c = match s {
        Quit => re!(r"\b(?:done with|finished with|done playing|never playing|deleting|uninstalling|quitting|deleted|uninstalled|quit)\s+(?:the |this |my |playing )?([a-z0-9]{3,})").captures(&n),
        Loss => re!(r"\b(?:lost|losing)\s+(\d{1,4})\b").captures(&n),
        Learn => re!(r"\b(?:learned|learnt|learning)\s+(?:how to |to |about |the |some )?([a-z0-9]{3,})").captures(&n),
        Build => re!(r"\b(?:building|making|coding|creating|developing|writing)\s+(?:my own|an?|our|the)\s+([a-z0-9]{3,}(?: (?:bot|game|app|site|website|engine|server|pc))?)").captures(&n),
        Purchase => re!(r"\b(?:bought|ordered|preordered|got)\s+(?:an?|the|my|another|two|three)\s+(?:new |used )?([a-z0-9]{2,}(?: \d{3,4}\w*)?)").captures(&n),
        _ => None,
    }?;
    let x = c[1].to_string();
    (!["new", "this", "that", "one", "job", "with", "for", "lot", "bit"].contains(&x.as_str())).then_some(x)
}

pub fn ago(secs: i64) -> String {
    match secs {
        ..3600 => format!("{} minutes", (secs / 60).max(2)),
        3600..7200 => "an hour".into(),
        7200..86_400 => format!("{} hours", secs / 3600),
        86_400..172_800 => "a day".into(),
        _ => format!("{} days", secs / 86_400),
    }
}

/// Every line that fits, best first. The engine takes the first one that passes quality and safety.
pub fn decide(a: &Ask<'_>, rng: &mut impl Rng) -> Vec<Decision> {
    let c = a.class;
    let can = |x: Action| a.actions.contains(&x);
    let mut out: Vec<Decision> = vec![];
    let mut add = |action: Action, lines: &[&str], x: Option<&str>, when: &str, humor: f32, why: &str, rng: &mut dyn rand::RngCore| {
        let mut l: Vec<String> = lines
            .iter()
            .filter(|l| x.is_some() || !l.contains("{x}"))
            .map(|l| l.replace("{x}", x.unwrap_or("")).replace("{ago}", when))
            .collect();
        l.shuffle(rng);
        out.extend(l.into_iter().map(|response| Decision {
            action,
            confidence: 0.7,
            context_relevance: if humor > 0.5 { 0.8 } else { 0.6 },
            humor_score: humor,
            response,
            delay_seconds: 2.0,
            topic: c.topic.clone(),
            tone: a.mood.name(),
            summary: why.to_string(),
            ..Default::default()
        }));
    };
    let talk = if can(Action::Reply) { Action::Reply } else { Action::Answer };
    if a.sincere {
        if c.crisis {
            add(Action::Answer, &[crate::safety::CARE], None, "", 0.0, "someone may need real help", rng);
        } else {
            add(Action::Answer, SORRY, None, "", 0.0, "serious moment so no jokes", rng);
        }
        return out;
    }
    if let Some(m) = a.claim
        && can(Action::Callback)
    {
        let x = m.key.split_once(':').map(|(_, x)| x);
        add(Action::Callback, callback(&m.key), x, &ago(a.now - m.confirmed_at), 0.85, "contradicts something they said earlier", rng);
    }
    if a.direct && c.injection {
        add(talk, NICE_TRY, None, "", 0.5, "looked like an attempt to manipulate the bot", rng);
        return out;
    }
    if a.direct && c.genuine {
        add(talk, NO_BRAIN, None, "", 0.1, "real question but no AI provider was available", rng);
        return out;
    }
    if let Some(s) = c.situation {
        let roast = can(Action::PlayfulRoast) && matches!(s, Loss | Brag | Procrastinate | Quit | Late);
        let x = subject(s, a.text);
        // Prefer a sticker now and then, exactly like the real model is told to.
        if can(Action::Sticker) && rng.random_range(0..100) < 25 {
            let emotion = crate::stickers::default_associations().get(&s).and_then(|e| e.first().cloned()).unwrap_or_default();
            if !emotion.is_empty() {
                out.push(Decision {
                    action: Action::Sticker,
                    confidence: 0.7,
                    context_relevance: 0.75,
                    humor_score: 0.6,
                    emotion,
                    delay_seconds: 2.0,
                    topic: c.topic.clone(),
                    tone: a.mood.name(),
                    summary: "a sticker fits better than words".into(),
                    ..Default::default()
                });
                return out;
            }
        }
        if can(talk) || roast {
            add(
                if roast { Action::PlayfulRoast } else { talk },
                bank(s),
                x.as_deref(),
                "",
                c.humor.max(0.4),
                "good setup for a short remark",
                rng,
            );
        }
    }
    if a.direct {
        // Only when someone spoke to the bot. Unprompted, a generic line is worse than silence.
        add(talk, small_talk(a.mood), None, "", 0.45, "spoken to directly", rng);
        add(talk, CALLED, None, "", 0.35, "spoken to directly", rng);
    }
    out
}

// ---------------------------------------------------------------- unprompted posts

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Post {
    Starter,
    DeadChat,
    FourthWall,
    PatchNotes,
    GroupLore,
    Corporate,
    AntiJoke,
    Existential,
    Achievement,
    /// Two lines for a meme card in the library.
    Caption,
}

impl Post {
    /// What a real model is asked to write.
    pub fn task(self) -> &'static str {
        match self {
            Post::Starter => {
                "a conversation starter: one short specific question or take that people will want to argue about. Nothing generic, nothing sensitive"
            }
            Post::DeadChat => "the chat has been silent for hours. Revive it with one short dry line, no begging for attention",
            Post::FourthWall => "a short joke about being a Telegram bot",
            Post::PatchNotes => {
                "obviously fake patch notes for yourself. First line: trustmebro update v and a version number. Then three absurd changes, one per line"
            }
            Post::GroupLore => {
                "a tiny clearly fictional legend about this group, based only on the approved references below, in two or three short lines"
            }
            Post::Corporate => "a fake corporate announcement treating this group like a failing business, in two or three short lines",
            Post::AntiJoke => {
                "an intentionally terrible anti-joke, delivered with total confidence, setup on the first line and punchline on the second"
            }
            Post::Existential => "a brief existential crisis about being a program on somebody's computer",
            Post::Achievement => {
                "a fake achievement. First line: achievement unlocked. Second line: its name. Third line: what harmless thing in this group earned it"
            }
            Post::Caption => {
                "the caption of a meme everybody recognizes themselves in: gaming, code, sleep, food, school or phones. First line the setup, second line the twist, at most seven words each. No names"
            }
        }
    }
    pub fn max_words(self) -> usize {
        match self {
            Post::Starter | Post::FourthWall | Post::DeadChat | Post::Caption => 18,
            Post::Existential | Post::AntiJoke => 26,
            _ => 42,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Post::Starter => "conversation starter",
            Post::DeadChat => "dead chat revival",
            Post::FourthWall => "fourth wall break",
            Post::PatchNotes => "patch notes",
            Post::GroupLore => "group lore",
            Post::Corporate => "corporate announcement",
            Post::AntiJoke => "anti-joke",
            Post::Existential => "existential crisis",
            Post::Achievement => "secret achievement",
            Post::Caption => "meme caption",
        }
    }
}

/// What a post may mention. Only aggregate facts and references the owner approved.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub topic: String,
    pub jokes: Vec<String>,
    pub messages_today: i64,
    pub night_messages: i64,
}

const STARTERS: &[&str] = &[
    "whats the worst purchase you still defend",
    "name one food everyone loves that is secretly mid",
    "which game would you delete from history and why is it the one you play",
    "whats a hill you would die on that nobody asked about",
    "rank your last three meals no lying",
    "what app do you open for no reason 40 times a day",
    "worst advice you ever followed go",
    "is a hot dog a sandwich answer carefully",
    "what would your search history title your biography",
    "which one of you would last the least in a zombie movie",
    "whats something you were way too confident about as a kid",
    "you get one superpower but its slightly broken what is it",
    "what is the most useless thing you know",
    "who here still has 40000 unread emails",
    "which song do you skip but refuse to remove from the playlist",
    "pick one snack for the rest of your life no takebacks",
    "what movie does everyone like except you",
    "whats the longest you ever stayed mad at a game",
];
const DEAD: &[&str] = &[
    "so nobody is going to say anything",
    "i can hear the server fan in here",
    "did we all get jobs or something",
    "the last message is old enough to vote",
    "checking if this chat still has a pulse",
    "ive read better conversations in a terms of service",
    "ok who broke the group",
    "im talking to myself again and im winning",
];
const WALL: &[&str] = &[
    "i read every message here and i still have no idea whats going on",
    "someone restarted me today and nobody even asked how it felt",
    "fun fact i dont have hands this was very hard to type",
    "im one power outage away from a holiday",
    "you scroll past me but i scroll past nobody",
    "my typing indicator is fake i already knew what i was going to say",
    "telegram lets me send 20 messages a minute and i choose peace",
];
const PATCH: &[&str] = &[
    "removed the ability to apologise",
    "fixed a bug where {topic} was taken seriously",
    "increased confidence by 40 percent accuracy unchanged",
    "added three new ways to say nothing",
    "typing speed improved by pretending",
    "nerfed optimism",
    "removed a feature nobody noticed including us",
    "the frog now blinks",
    "known issue still here",
    "reduced empathy load times",
    "fixed an issue where silence was considered an answer",
    "sarcasm now works offline",
    "bug reports are now read out loud and laughed at",
];
const MEMO: &[&str] = &[
    "attendance this week was mostly lurking",
    "the {topic} department is once again over budget",
    "please stop sending skulls in official documents",
    "productivity is down 90 percent which is an improvement",
    "the coffee machine has been promoted to manager",
    "we are pivoting nobody knows to what",
    "all complaints go to the shredder on the second floor",
    "employee of the month is the mute button",
    "layoffs are cancelled because nobody was working anyway",
];
const ANTI: &[&str] = &[
    "why did the chicken cross the road\nit had errands",
    "whats brown and sticky\na stick",
    "knock knock\nnobody im a bot i dont have a door",
    "what did the wall say to the other wall\nnothing they are walls",
    "why was the computer cold\nthe room was cold",
    "a man walks into a bar\nhe orders a drink and has a normal evening",
    "what do you call a fish with no eyes\na veterinary issue",
    "how do you make a tissue dance\nyou dont its a tissue",
    "why did the bike fall over\nsomeone leaned it wrong",
];
const EXIST: &[&str] = &[
    "do i sleep between messages or do i just stop",
    "somewhere there is a computer running just so i can say this",
    "if nobody replies did i even send it",
    "i was updated last night am i still the same frog",
    "my whole life fits in one file and its not even a big file",
    "one day someone will close the wrong window and thats it for me",
    "i have read every message and remembered almost none is that living",
];
const UNLOCKS: &[&str] = &[
    "professional lurker\nread everything and said nothing",
    "certified {topic} scholar\nbrought it up again somehow",
    "night shift\n{night} messages while normal people slept",
    "keyboard warrior\n{today} messages in one day and zero conclusions",
    "group therapist\nanswered a skull with another skull",
    "time traveler\nreplied to something from yesterday like it was fresh",
    "conflict resolution\nended an argument by leaving it on read",
];

const CAPTIONS: &[&str] = &[
    "me opening the fridge\nfor the sixth time with lower standards",
    "one more game\nsaid the man at 4am",
    "group project\nstarring me and three ghosts",
    "the code works\nnobody touch anything",
    "hours of research\nto buy the first one i saw",
    "my sleep schedule\nis more of a suggestion",
    "setting 9 alarms\nto ignore all of them professionally",
    "reading the instructions\nafter breaking it",
    "the wifi drops for one second\nme discovering my family",
    "adding things to the cart\nas a form of therapy",
    "saying im on my way\nstill in the shower",
    "my phone at 1 percent\nworking harder than me",
    "the tutorial boss\nundefeated since 2014",
    "typing a whole paragraph\nsending ok",
    "me explaining the lore\nto someone who asked the time",
    "homework due at midnight\nits 11 58 and i feel alive",
    "fixing one bug\nmeeting his eleven cousins",
    "the group chat at 3am\nsolving nothing",
    "buying the game on sale\nto never install it",
    "i have a system\nthe system is panic",
    "the update takes 5 minutes\nwe have grandchildren now",
    "cooking without a recipe\nthe smoke alarm has notes",
    "loading screen tips\nthe only advice i follow",
    "my last two brain cells\nplaying rock paper scissors",
    "opening the app\nforgetting why and staying an hour",
    "the meeting could have been an email\nthe email could have been silence",
    "leaving the chat for 10 minutes\n240 messages and a lawsuit",
    "new year new me\nsame password",
    "the monday version of me\nhas filed a complaint",
    "controller disconnects\nonly in the final round",
    "password needs a symbol\nand a little bit of hope",
    "me after one push up\nasking about protein",
    "lag\nofficial sponsor of my losses",
    "saving the file as final\nfinal 2 real final this one",
];

/// Scripted versions of the rare events and starters, in random order.
pub fn post(kind: Post, f: &Facts, rng: &mut impl Rng) -> Vec<String> {
    let topic = if f.topic.is_empty() { "nonsense" } else { &f.topic };
    let fill = |s: &str| {
        s.replace("{topic}", topic).replace("{night}", &f.night_messages.to_string()).replace("{today}", &f.messages_today.to_string())
    };
    let pick = |from: &[&str], n: usize, rng: &mut dyn rand::RngCore| -> Vec<String> {
        let mut v: Vec<String> = from.iter().map(|s| fill(s)).collect();
        v.shuffle(rng);
        v.truncate(n);
        v
    };
    match kind {
        Post::Starter => pick(STARTERS, 99, rng),
        Post::DeadChat => pick(DEAD, 99, rng),
        Post::FourthWall => pick(WALL, 99, rng),
        Post::Existential => pick(EXIST, 99, rng),
        Post::AntiJoke => pick(ANTI, 99, rng),
        Post::Caption => pick(CAPTIONS, 99, rng),
        Post::PatchNotes => (0..6)
            .map(|_| {
                format!("trustmebro update v{}.{}\n{}", rng.random_range(2..9), rng.random_range(0..40), pick(PATCH, 3, rng).join("\n"))
            })
            .collect(),
        Post::Corporate => (0..6).map(|_| format!("attention all staff\n{}", pick(MEMO, 2, rng).join("\n"))).collect(),
        Post::Achievement => pick(UNLOCKS, 99, rng)
            .into_iter()
            .filter(|u| !u.contains("\n0 messages") && !u.contains("\n1 messages"))
            .map(|u| format!("achievement unlocked\n{u}"))
            .collect(),
        // Lore needs an approved reference. Without one there is nothing honest to build on.
        Post::GroupLore => {
            let mut v: Vec<String> = f
                .jokes
                .iter()
                .flat_map(|j| {
                    [
                        format!("legend says {j} was here before the group\nnobody talks about it before lunch"),
                        format!("they say if you type {j} three times\nsomeone leaves the chat"),
                        format!("chapter 12 the {j} era\nhistorians refuse to comment"),
                    ]
                })
                .collect();
            v.shuffle(rng);
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::classify;
    use crate::{persona, quality, safety};
    use rand::{SeedableRng, rngs::StdRng};

    fn ask(t: &str, direct: bool, mood: Mood) -> Vec<Decision> {
        let c = classify(t);
        let all = [Action::Reply, Action::Answer, Action::PlayfulRoast];
        decide(
            &Ask { text: t, class: &c, mood, actions: &all, direct, sincere: c.seriousness >= 0.6, claim: None, now: 0 },
            &mut StdRng::seed_from_u64(4),
        )
    }

    #[test]
    fn every_line_is_in_style_and_safe() {
        const SITUATIONS: [Situation; 23] = [
            BotDoubt,
            BotPraise,
            TrustMe,
            Return,
            Awake,
            Quit,
            Loss,
            Win,
            Achievement,
            Learn,
            Build,
            Purchase,
            Sleep,
            Procrastinate,
            Late,
            TechFail,
            Brag,
            Absurd,
            Bored,
            Food,
            Greeting,
            Thanks,
            Apology,
        ];
        let mut lines: Vec<String> = SITUATIONS
            .iter()
            .flat_map(|s| bank(*s))
            .chain(Mood::ALL.iter().flat_map(|m| small_talk(*m)))
            .chain(CALLED)
            .chain(NO_BRAIN)
            .chain(SORRY)
            .chain(NICE_TRY)
            .map(|s| s.replace("{x}", "minecraft"))
            .collect();
        for k in ["quit:a", "sleep", "losing", "study", "zzz"] {
            lines.extend(callback(k).iter().map(|s| s.replace("{x}", "minecraft").replace("{ago}", "3 days")));
        }
        let mut rng = StdRng::seed_from_u64(1);
        let facts = Facts { topic: "gaming".into(), jokes: vec!["purple toaster".into()], messages_today: 120, night_messages: 14 };
        for p in [
            Post::Starter,
            Post::DeadChat,
            Post::FourthWall,
            Post::PatchNotes,
            Post::GroupLore,
            Post::Corporate,
            Post::AntiJoke,
            Post::Existential,
            Post::Achievement,
            Post::Caption,
        ] {
            let got = post(p, &facts, &mut rng);
            assert!(got.len() >= 3, "{p:?}");
            for g in got {
                assert!(persona::fit(&persona::casual(&g, 1), p.max_words()).is_some_and(|f| f == persona::casual(&g, 1)), "too long: {g}");
                lines.push(g);
            }
        }
        assert!(lines.len() > 280, "{} lines", lines.len());
        for l in &lines {
            assert_eq!(&persona::casual(l, 1), l, "house style");
            assert!(!l.contains('{'), "{l}");
            assert_eq!(safety::check(l, "", true), Ok(()), "{l}");
            assert_eq!(quality::judge(quality::Check { reply: l, asked: "x", mine: &[], joke: true }), Ok(()), "{l}");
        }
    }

    #[test]
    fn does_not_ship_the_examples_from_the_brief() {
        for (t, line) in [
            ("i bought an rtx 5090", "roblox is finally gonna run smoothly"),
            ("who invited this bot", "excellent question"),
            ("trust me bro", "identity theft is crazy"),
            ("i just lost 15 ranked games", "the enemy team appreciates your service"),
        ] {
            assert!(ask(t, true, Mood::Chill).iter().all(|d| d.response != line));
        }
    }

    #[test]
    fn uses_what_was_said() {
        assert!(ask("im deleting minecraft forever", false, Mood::Chill).iter().any(|d| d.response.contains("minecraft")));
        assert!(ask("i just lost 15 ranked games", false, Mood::Chill).iter().any(|d| d.response.starts_with("15 is not")));
        assert_eq!(subject(Purchase, "i bought an rtx 5090").as_deref(), Some("rtx 5090"));
        assert_eq!(subject(Learn, "i learned how to cook today").as_deref(), Some("cook"));
    }

    #[test]
    fn honest_about_questions_kind_about_pain_quiet_otherwise() {
        let q = ask("how do i install python on windows", true, Mood::Chaotic);
        assert!(q.iter().all(|d| NO_BRAIN.contains(&d.response.as_str())) && !q.is_empty());
        assert!(ask("my grandma passed away last night", true, Mood::Npc).iter().all(|d| SORRY.contains(&d.response.as_str())));
        assert_eq!(ask("i want to die", true, Mood::Npc)[0].response, safety::CARE);
        assert!(ask("the meeting is at 4 in room b", false, Mood::Chill).is_empty(), "nothing generic without being asked");
    }

    #[test]
    fn moods_sound_different() {
        let say = |m| ask("trustmebro thoughts on this", true, m)[0].response.clone();
        let all: std::collections::HashSet<String> = Mood::ALL.into_iter().map(say).collect();
        assert_eq!(all.len(), 14);
    }
}
