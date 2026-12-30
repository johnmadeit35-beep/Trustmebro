//! Message preprocessing: cleaning, tokenising, similarity and language checks.
use std::collections::{HashMap, HashSet};

/// Strips control, zero-width and direction-override characters that are used to hide instructions,
/// and caps the length. Everything stored or sent to a model has been through this.
pub fn clean(s: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max_chars * 4));
    let mut n = 0;
    for c in s.chars() {
        let hidden = matches!(c, '\u{200B}'..='\u{200C}' | '\u{200E}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{E0000}'..='\u{E007F}');
        if hidden || (c.is_control() && c != '\n') {
            continue;
        }
        if n == max_chars {
            break;
        }
        out.push(c);
        n += 1;
    }
    out.trim().to_string()
}

/// Lowercase, no apostrophes, single spaces. Patterns in `lexicon` are written against this form.
pub fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            '\'' | '’' | '‘' | '`' | '´' => {}
            c if c.is_whitespace() => {
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
            }
            c => out.push(c),
        }
    }
    out.truncate(out.trim_end().len());
    out
}

pub fn words(s: &str) -> Vec<String> {
    norm(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

const STOP: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "so", "to", "of", "in", "on", "at", "for", "with", "from", "by", "is", "are", "was",
    "were", "be", "been", "am", "im", "i", "me", "my", "you", "your", "youre", "u", "ur", "he", "she", "it", "its", "we", "they", "them",
    "this", "that", "thats", "these", "those", "do", "does", "did", "dont", "didnt", "not", "no", "yes", "yeah", "just", "like", "really",
    "very", "too", "have", "has", "had", "can", "cant", "will", "would", "should", "could", "what", "when", "where", "who", "why", "how",
    "get", "got", "bro", "lol", "lmao", "ok", "okay", "oh", "up", "out", "now", "then", "there", "here", "as", "about", "all", "one",
    "some", "any", "more", "than", "gonna", "wanna", "also", "again", "still", "even", "guys", "man", "dude", "going", "go", "his", "her",
    "him", "our", "us", "thing", "things", "ive", "ill",
];

/// Meaningful words with common endings trimmed, so "games" and "gaming" can meet "game".
pub fn keywords(s: &str) -> Vec<String> {
    words(s).into_iter().filter(|w| w.len() > 1 && !STOP.contains(&w.as_str())).map(|w| stem(&w)).collect()
}

pub fn stem(w: &str) -> String {
    for (end, keep) in [("ing", 3), ("ies", 2), ("ed", 3), ("es", 3), ("s", 3), ("e", 3)] {
        if let Some(b) = w.strip_suffix(end)
            && b.len() >= keep
            && !(end == "s" && b.ends_with('s'))
        {
            return b.to_string();
        }
    }
    w.to_string()
}

fn trigrams(s: &str) -> HashMap<[char; 3], u32> {
    let c: Vec<char> = std::iter::once(' ').chain(words(s).join(" ").chars()).chain(std::iter::once(' ')).collect();
    let mut m = HashMap::new();
    for w in c.windows(3) {
        *m.entry([w[0], w[1], w[2]]).or_insert(0) += 1;
    }
    m
}

/// 0..=1. The better of trigram overlap (catches small edits) and keyword overlap (catches reordering).
pub fn similarity(a: &str, b: &str) -> f64 {
    let (ta, tb) = (trigrams(a), trigrams(b));
    let (na, nb): (u32, u32) = (ta.values().sum(), tb.values().sum());
    if na == 0 || nb == 0 {
        return 0.0;
    }
    let shared: u32 = ta.iter().map(|(k, v)| (*v).min(*tb.get(k).unwrap_or(&0))).sum();
    let dice = 2.0 * shared as f64 / (na + nb) as f64;
    let (ka, kb): (HashSet<_>, HashSet<_>) = (keywords(a).into_iter().collect(), keywords(b).into_iter().collect());
    let jac = if ka.len() >= 3 && kb.len() >= 3 { ka.intersection(&kb).count() as f64 / ka.union(&kb).count() as f64 } else { 0.0 };
    dice.max(jac)
}

/// Share of `a`'s keywords that also appear in `b`.
pub fn overlap(a: &str, b: &str) -> f64 {
    let (ka, kb): (HashSet<_>, HashSet<_>) = (keywords(a).into_iter().collect(), keywords(b).into_iter().collect());
    if ka.is_empty() || kb.is_empty() { 0.0 } else { ka.intersection(&kb).count() as f64 / ka.len().min(kb.len()) as f64 }
}

pub fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF | 0xFE0F | 0x200D | 0x20E3)
}

/// Function words that are common in one language and not used in English chat.
const FOREIGN: &[&str] = &[
    // Turkish
    "bir", "bu", "ve", "icin", "için", "cok", "çok", "degil", "değil", "ben", "sen", "ama", "ne", "var", "yok", "evet", "hayir", "hayır",
    "nasil", "nasıl", "neden", "simdi", "şimdi", "abi", "kanka", "oldu", "gibi", "daha", // Spanish
    "que", "el", "los", "las", "una", "por", "para", "como", "pero", "esto", "esta", "muy", "porque", "quiero", "tengo", "estoy", "hola",
    "gracias", // Portuguese
    "nao", "não", "voce", "você", "isso", "muito", "obrigado", "estou", // French
    "je", "tu", "est", "les", "des", "une", "pas", "avec", "mais", "pour", "dans", "cest", "suis", "bonjour", "merci", // German
    "ich", "du", "und", "nicht", "das", "ist", "ein", "eine", "der", "aber", "wie", "auch", "mit", "warum",
    "danke", // Italian, Polish, Indonesian
    "sono", "questo", "perche", "perché", "grazie", "jest", "nie", "tak", "dlaczego", "aku", "kamu", "tidak", "yang", "dan", "ini",
];
const ENGLISH: &[&str] = &[
    "the", "is", "are", "you", "i", "im", "my", "to", "and", "of", "it", "that", "this", "what", "how", "why", "who", "not", "dont", "for",
    "with", "just", "was", "have", "do", "in", "on", "me", "we", "your", "a", "can", "will", "get", "got", "bro", "no", "be", "so", "if",
    "all", "up",
];

/// Whether a message reads as English. Short or symbol-only text is given the benefit of the doubt.
pub fn is_english(s: &str) -> bool {
    let letters: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() < 3 {
        return true;
    }
    if letters.iter().filter(|c| !c.is_ascii()).count() as f32 / letters.len() as f32 > 0.25 {
        return false;
    }
    let w = words(s);
    let foreign = w.iter().filter(|x| FOREIGN.contains(&x.as_str())).count();
    let english = w.iter().filter(|x| ENGLISH.contains(&x.as_str())).count();
    !(foreign >= 2 && foreign > english)
}

/// Rough token count for budgets when a provider does not report usage. Always shown as an estimate.
pub fn est_tokens(s: &str) -> u32 {
    (s.chars().count() as u32).div_ceil(4)
}

pub fn has_url(s: &str) -> bool {
    s.contains("http://") || s.contains("https://") || s.contains("t.me/") || s.contains("www.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning_removes_hidden_text() {
        assert_eq!(clean("hi\u{200B}\u{202E}there\u{0007}", 50), "hithere");
        assert_eq!(clean("abcdef", 3), "abc");
        assert_eq!(norm("  Don’t   STOP  "), "dont stop");
    }

    #[test]
    fn similarity_catches_light_edits_only() {
        let a = "why do programmers prefer dark mode? because light attracts bugs";
        assert!(similarity(a, "Why do programmers prefer dark mode? Because the light attracts bugs!!") > 0.85);
        assert!(similarity(a, "light attracts bugs because programmers prefer dark mode") > 0.7);
        assert!(similarity(a, "my cat has been staring at the wall for an hour") < 0.3);
        assert_eq!(similarity("", "x"), 0.0);
    }

    #[test]
    fn language_check() {
        for s in ["im deleting roblox forever", "lmao", "💀💀", "gg", "no way el classico is today", "bro que", "naïve take but ok"] {
            assert!(is_english(s), "{s}");
        }
        for s in ["bu ne ya cok komik", "hola como estas que tal", "привет как дела", "ich bin nicht sicher", "これはペンです"]
        {
            assert!(!is_english(s), "{s}");
        }
    }
}
