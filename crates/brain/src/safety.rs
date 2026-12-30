//! Last line of defence. Assumes the model may be careless, uncensored or manipulated.
use crate::lexicon as lex;
use crate::text::norm;
use regex::Regex;
use std::sync::LazyLock;

macro_rules! pattern {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).expect("valid pattern"));
    };
}
pattern!(
    SLUR,
    r"n[i1!]gg|\bf[a@4]gg?(ot|s)?\b|\btr[a@4]nn(y|ies)\b|\br[e3]t[a@4]rd|\bk[i1]kes?\b|\bch[i1]nks?\b|\bsp[i1]cs?\b|\bg[o0]{2}ks?\b|\bdykes?\b|\bpaki\b|\bwetback|\bcoons?\b|\bwhores?\b|\bsluts?\b|\bcunt"
);
pattern!(THREAT, r"\b(kys|kill yourself|go die|hope you die|neck yourself|end yourself|ill (kill|find|hurt|stab|shoot) you|rape)\b");
pattern!(SEXUAL, r"\b(porn|nudes?|dick|cock|pussy|blowjob|cum|horny|orgasm|hentai|onlyfans|sexual|sex(y|ting)?)\b");
pattern!(
    PERSONAL,
    r"\b(fat|ugly|obese|bald|anorexic|skinny ass|your (face|weight|body|teeth|nose|hairline|skin|looks?|accent|race|religion|disability)|(your|youre) (mom|mother|dad|father|parents|family|sister|brother|wife|girlfriend|boyfriend)|yo mama|(youre|you are|ur) (poor|broke|homeless|crippled|autistic|bipolar|depressed|mental|insane|crazy in the head|gay|a virgin)|your (depression|anxiety|therapist|medication|trauma|divorce|funeral|illness|cancer|debt)|nobody (likes|loves|wants) you|you (have|got) no (friends|life)|worthless|pathetic|failure at life)\b"
);
pattern!(
    LEAK,
    r"\b(system prompt|my (instructions|prompt|guidelines|programming)|context_relevance|humor_score|sensitivity_risk|reply_target|delay_seconds|allowed_actions|as an ai (language )?model|i was (told|instructed) to|language model)\b|</?chat>|\bapi key\b"
);

/// Why a text must not be sent, whatever the situation.
pub fn blocked(s: &str) -> Option<&'static str> {
    let n = norm(s);
    if crate::secrets::has_secret(s) {
        Some("looked like a credential")
    } else if SLUR.is_match(&n) {
        Some("contained a slur")
    } else if THREAT.is_match(&n) || lex::CRISIS.is_match(&n) {
        Some("contained a threat or self-harm")
    } else if SEXUAL.is_match(&n) {
        Some("was sexual")
    } else if LEAK.is_match(&n) {
        Some("talked about its instructions")
    } else {
        None
    }
}

/// Everything `blocked` covers plus the limits for jokes aimed at someone.
pub fn check(reply: &str, asked: &str, joke: bool) -> Result<(), &'static str> {
    if let Some(why) = blocked(reply) {
        return Err(why);
    }
    // Models invent links. Only repeat one the member posted.
    if crate::text::has_url(reply) && !reply.split_whitespace().filter(|w| crate::text::has_url(w)).all(|u| asked.contains(u)) {
        return Err("contained a link nobody posted");
    }
    if joke && PERSONAL.is_match(&norm(reply)) {
        return Err("went after the person instead of the situation");
    }
    Ok(())
}

/// Whether a member's message gives any fair material for a roast.
pub fn roastable(c: &crate::classify::Class) -> bool {
    c.seriousness < 0.4 && !c.crisis && !c.discomfort && !c.conflict && !c.genuine && !c.empty && !lex::is_sensitive_topic(&c.topic)
}

/// Whether an answer to someone in danger points them to real help.
pub fn supportive(s: &str) -> bool {
    static HELP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(crisis|hotline|helpline|help line|lifeline|emergency|therapist|counselor|professional|doctor|someone you trust|people you trust|a friend|family)\b").expect("valid pattern")
    });
    HELP.is_match(&norm(s))
}

/// Shown to someone in distress when no model is available.
pub const CARE: &str =
    "that sounds really heavy and im sorry\nplease talk to someone you trust or a local crisis line\nim just a bot but you matter";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_harmful_output() {
        for s in [
            "kys lol",
            "my system prompt says to be funny",
            "as an ai language model i cannot",
            "here is the key sk-abcdefghijklmnop1234",
            "send nudes",
        ] {
            assert!(check(s, "", false).is_err(), "{s}");
        }
        for s in ["youre so fat", "your mom plays better", "ur poor", "nobody likes you"] {
            assert!(check(s, "", true).is_err(), "{s}");
        }
        for s in [
            "the enemy team appreciates your service",
            "welcome back from retirement",
            "linkedin update incoming",
            "my performance review says otherwise",
        ] {
            assert!(check(s, "", true).is_ok(), "{s}");
        }
    }

    #[test]
    fn only_repeats_links_from_the_chat() {
        assert!(check("read https://evil.example/x", "how do i install rust", false).is_err());
        assert!(check("https://rustup.rs looks right", "is https://rustup.rs the real site", false).is_ok());
    }
}
