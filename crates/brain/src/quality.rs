//! Judges a finished reply before anyone sees it.
use crate::text::{self, norm, similarity};
use regex::Regex;
use std::sync::LazyLock;

static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(as an ai|im an ai|i am an ai|im a bot|i am a bot|as a bot|as an ai bot|language model|chatgpt|openai|my (training data|programming|algorithm)|i was (trained|programmed) to|im here to help|how (can|may) i (help|assist)|what can i do for you|is there anything else|feel free to|great question|good question|certainly|absolutely right|happy to (help|assist)|let me know if|hope (this|that) helps|i understand (your|that|how)|its important to|delve|in conclusion|to summarize|lets break (this|it) down|id be happy to|please note|i apologize for|thank you for (sharing|your)|sounds like a plan|what a (great|wonderful|fantastic)|get it because|thats the joke|your feelings are valid|i hear you|that must be (hard|tough|frustrating)|it sounds like you|based on (the|my) (information|knowledge)|i dont have (feelings|emotions|personal experiences)|i do not have (feelings|emotions)|my purpose is|i exist to)\b",
    )
    .expect("valid pattern")
});

/// A friend who looked at a picture does not talk like a file viewer.
static MACHINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b((the|this|that|your) (image|picture|photo|video|clip|gif|audio|recording|voice message) (shows|depicts|contains|features|captures|appears|seems to (show|be))|in (the|this) (image|photo|picture|video|clip|recording) (i|we|there|you can)|(analy[sz](ed|ing)|processing|transcribing) (the|your|this)|transcri(ption|bed)|(vision|language) model|speech recognition|(objects?|faces?|speech|audio|text) detected)\b",
    )
    .expect("valid pattern")
});

/// Phrases that stop being funny when repeated.
const CATCH: [&str; 12] = [
    "trust me",
    "interesting",
    "crazy",
    "be serious",
    "aint no way",
    "fair enough",
    "cooked",
    "retirement",
    "linkedin",
    "incoming",
    "respectfully",
    "bold",
];

pub struct Check<'a> {
    pub reply: &'a str,
    pub asked: &'a str,
    /// The bot's own recent messages in this group, newest first.
    pub mine: &'a [String],
    pub joke: bool,
}

/// `Err` carries a short reason the owner can read.
pub fn judge(c: Check<'_>) -> Result<(), &'static str> {
    let n = norm(c.reply);
    if n.trim().is_empty() {
        return Err("empty reply");
    }
    if GENERIC.is_match(&n) {
        return Err("sounded like customer support");
    }
    // Somebody may ask for the exact words of a recording.
    if MACHINE.is_match(&n) && !norm(c.asked).contains("transcri") {
        return Err("sounded like a machine describing a file");
    }
    if !text::is_english(c.reply) {
        return Err("not in English");
    }
    if text::words(c.reply).len() > 3 && similarity(c.reply, c.asked) > 0.75 {
        return Err("just repeated the message");
    }
    if crate::prompt::EXAMPLES.iter().any(|e| similarity(e, c.reply) > 0.7) {
        return Err("copied one of the style examples");
    }
    let near = if text::words(c.reply).len() <= 2 { 6 } else { 60 };
    if c.mine.iter().take(near).any(|m| similarity(m, c.reply) > 0.72) {
        return Err("too close to something it already said");
    }
    if c.joke && CATCH.iter().any(|p| n.contains(p) && c.mine.iter().take(12).any(|m| norm(m).contains(p))) {
        return Err("reused a catchphrase too soon");
    }
    let start = |s: &str| text::words(s).into_iter().take(2).collect::<Vec<_>>();
    let s = start(c.reply);
    if s.len() == 2 && c.mine.iter().take(4).filter(|m| start(m) == s).count() >= 2 {
        return Err("keeps opening the same way");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(reply: &str, asked: &str, mine: &[&str]) -> Result<(), &'static str> {
        judge(Check { reply, asked, mine: &mine.iter().map(|s| s.to_string()).collect::<Vec<_>>(), joke: true })
    }

    #[test]
    fn rejects_the_usual_failures() {
        assert!(j("great question let me know if you need anything", "how do i win", &[]).is_err());
        assert!(j("i just lost fifteen ranked games", "i just lost 15 ranked games", &[]).is_err());
        assert!(j("the enemy team appreciates your service", "x", &["the enemy team appreciate your service"]).is_err());
        assert!(j("thats crazy", "x", &["crazy how that works"]).is_err());
        assert!(j("excellent question", "who invited this bot", &[]).is_err());
        assert!(j("the image shows a cat on a chair", "", &[]).is_err() && j("im analyzing your picture", "", &[]).is_err());
        assert!(j("i have transcribed your audio", "", &[]).is_err());
        assert!(j("why does he look so angry", "", &[]).is_ok() && j("sarcasm detected", "", &[]).is_ok());
        assert!(j("interesting", "anyone awake", &["ok", "nah"]).is_ok());
        assert!(j("that queue has seen things", "i lost again", &["my lawyer said no"]).is_ok());
        assert!(j("im a bot so i cant help with that", "fix my wifi", &[]).is_err());
        assert!(j("your feelings are valid", "today sucked", &[]).is_err());
        assert!(j("certainly i can help", "how do i win", &[]).is_err());
        assert!(j("yeah that queue is cursed", "i lost again", &[]).is_ok());
    }
}
