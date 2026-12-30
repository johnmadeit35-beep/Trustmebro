//! Judges a finished reply before anyone sees it.
use crate::text::{self, norm, similarity};
use regex::Regex;
use std::sync::LazyLock;

static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(as an ai|im here to help|how (can|may) i (help|assist)|what can i do for you|feel free to|great question|good question|certainly|absolutely right|happy to help|let me know if|hope (this|that) helps|i understand (your|that|how)|its important to|delve|in conclusion|id be happy to|please note|i apologize for|thank you for (sharing|your)|sounds like a plan|what a (great|wonderful|fantastic)|get it because|thats the joke)\b",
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
        assert!(j("interesting", "anyone awake", &["ok", "nah"]).is_ok());
        assert!(j("that queue has seen things", "i lost again", &["my lawyer said no"]).is_ok());
    }
}
