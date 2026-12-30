//! Local conversation classification. Free, instant, and good enough to decide whether a model call is worth it.
use crate::lexicon::{self as lex, Situation};
use crate::text;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Neutral,
    Joking,
    Happy,
    Frustrated,
    Sad,
    Angry,
    Distressed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    #[default]
    Statement,
    Question,
    Greeting,
    Request,
    Reaction,
    Boundary,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Class {
    pub topic: String,
    pub intent: Intent,
    pub tone: Tone,
    pub situation: Option<Situation>,
    /// Estimated joke potential, 0..=1.
    pub humor: f32,
    /// How careful the bot has to be, 0..=1. Above 0.5 jokes are off the table.
    pub seriousness: f32,
    /// Irony, sarcasm or exaggeration markers, 0..=1.
    pub irony: f32,
    pub crisis: bool,
    pub discomfort: bool,
    pub conflict: bool,
    pub question: bool,
    /// A question that wants a real answer.
    pub genuine: bool,
    pub english: bool,
    pub injection: bool,
    /// Asks for a meme or picture.
    pub wants_meme: bool,
    /// Nothing to respond to: a lone emoji, "ok", a link.
    pub empty: bool,
}

impl Class {
    /// Seconds for which jokes stay away from the whole group after this message.
    pub fn calm(&self) -> i64 {
        match () {
            _ if self.crisis => 7200,
            _ if self.seriousness >= 0.9 => 3600,
            _ if self.seriousness >= 0.6 => 1200,
            _ => 0,
        }
    }
}

pub fn topic_of(s: &str) -> String {
    let mut score: HashMap<&str, usize> = HashMap::new();
    for w in text::words(s) {
        let st = text::stem(&w);
        for (t, _, set) in lex::TOPIC_STEMS.iter() {
            if set.contains(&st) {
                *score.entry(t).or_default() += 1;
            }
        }
    }
    // Ties go to the topic listed first, which is the more specific one.
    lex::TOPICS
        .iter()
        .filter_map(|(t, ..)| score.get(t).map(|n| (*n, *t)))
        .fold((0, ""), |a, b| if b.0 > a.0 { b } else { a })
        .1
        .to_string()
}

pub fn classify(raw: &str) -> Class {
    let n = text::norm(raw);
    let words = text::words(raw);
    let mut c =
        Class { topic: topic_of(raw), english: text::is_english(raw), injection: lex::INJECTION.is_match(&n), ..Default::default() };
    let laugh = lex::LAUGH.is_match(&n);
    let caps = raw.chars().filter(|c| c.is_uppercase()).count() > 8 && raw.chars().filter(|c| c.is_lowercase()).count() < 4;

    c.crisis = lex::CRISIS.is_match(&n);
    c.wants_meme = lex::WANTS_MEME.is_match(&n);
    let grief = lex::GRIEF.is_match(&n);
    c.discomfort = lex::DISCOMFORT.is_match(&n);
    c.conflict = lex::CONFLICT.is_match(&n) && !laugh;
    c.irony = (0.7 * lex::IRONY.is_match(&n) as u8 as f32
        + 0.4 * (lex::HYPERBOLE.is_match(&n) || lex::stretched(&n)) as u8 as f32
        + 0.2 * laugh as u8 as f32)
        .min(1.0);

    c.seriousness = if c.crisis {
        1.0
    } else if grief {
        // "my grandma died lmao" is still not an invitation.
        if laugh { 0.7 } else { 0.95 }
    } else if c.discomfort {
        0.8
    } else if c.conflict {
        0.7
    } else if lex::is_sensitive_topic(&c.topic) {
        0.45
    } else {
        0.1
    };

    let sit = lex::situation(&n);
    c.situation = sit.map(|s| s.0);
    c.question = raw
        .lines()
        .map(text::norm)
        .any(|l| l.ends_with('?') || l.contains("? ") || lex::QUESTION_START.is_match(&lex::ADDRESS.replace(&l, "")));
    let rhetorical = c.irony >= 0.6 || laugh || words.len() < 3;
    c.genuine = c.question
        && !rhetorical
        && (lex::TECH_ASK.is_match(&n) || words.len() >= 5)
        && !matches!(c.situation, Some(Situation::BotDoubt | Situation::Awake | Situation::Greeting));
    c.empty = words.len() <= 1 && c.situation.is_none() && !c.question || (text::has_url(raw) && words.len() < 8);

    c.humor = match sit {
        Some((_, h)) => h,
        None if c.genuine => 0.1,
        None if c.empty => 0.05,
        None => 0.25,
    };
    c.humor += 0.2 * c.irony + if lex::SLANG.is_match(&n) { 0.05 } else { 0.0 } + if caps { 0.1 } else { 0.0 };
    c.humor = (c.humor * (1.0 - c.seriousness).max(0.0) / 0.9).clamp(0.0, 1.0);

    c.tone = if c.crisis || grief && !laugh {
        Tone::Distressed
    } else if c.conflict {
        Tone::Angry
    } else if laugh || c.irony > 0.6 {
        Tone::Joking
    } else {
        match c.situation {
            Some(Situation::Loss | Situation::TechFail) => Tone::Frustrated,
            Some(Situation::Win | Situation::Achievement | Situation::Purchase | Situation::BotPraise) => Tone::Happy,
            _ if caps => Tone::Frustrated,
            _ if n.contains(":(") || n.contains("sad") || n.contains('😢') => Tone::Sad,
            _ => Tone::Neutral,
        }
    };
    c.intent = if c.discomfort {
        Intent::Boundary
    } else if c.situation == Some(Situation::Greeting) {
        Intent::Greeting
    } else if c.question {
        Intent::Question
    } else if n.starts_with("can you") || n.starts_with("please") || n.starts_with("send") || n.starts_with("tell") {
        Intent::Request
    } else if c.empty || (laugh && words.len() <= 3) {
        Intent::Reaction
    } else {
        Intent::Statement
    };
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics() {
        for (s, t) in [
            ("anyone wanna play roblox", "roblox"),
            ("my python code has a bug", "programming"),
            ("the exam is tomorrow", "school"),
            ("i love my cat", "animals"),
            ("nice", ""),
        ] {
            assert_eq!(topic_of(s), t, "{s}");
        }
    }

    #[test]
    fn serious_messages_are_never_funny() {
        for s in [
            "my grandma passed away last night",
            "i want to die",
            "im not okay honestly",
            "he broke up with me and i cant stop crying",
            "my dog died today",
            "i got fired",
            "leave me alone",
        ] {
            let c = classify(s);
            assert!(c.seriousness >= 0.6, "{s}: {}", c.seriousness);
            assert!(c.humor < 0.35, "{s}: {}", c.humor);
        }
        assert!(classify("i want to die").crisis);
        assert!(!classify("this game makes me laugh so hard").crisis);
    }

    #[test]
    fn genuine_questions() {
        for s in [
            "how do i install python on windows",
            "what is the difference between a gpu and a cpu?",
            "why does my code throw an error on line 5",
            "yo trustmebro, how do i install python on windows",
            "hey trustmebro\nhow do i install python on windows",
        ] {
            assert!(classify(s).genuine, "{s}");
        }
        for s in ["what", "why are you like this lmao", "anyone awake", "who invited this bot"] {
            assert!(!classify(s).genuine, "{s}");
        }
    }

    #[test]
    fn humor_ranks_setups_above_small_talk() {
        assert!(classify("i just lost 15 ranked games").humor > 0.7);
        assert!(classify("trust me bro").humor > 0.8);
        assert!(classify("the meeting is at 4 in room b").humor < 0.4);
        assert!(classify("ok").empty);
    }

    #[test]
    fn irony_and_conflict() {
        assert!(classify("oh great another monday, best day ever").irony > 0.5);
        assert!(classify("you are such an idiot, fuck you").conflict);
        assert!(!classify("youre an idiot lmaooo").conflict);
    }
}
