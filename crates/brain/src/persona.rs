//! Enforces how TrustMeBro writes: lowercase, no commas or periods, barely any emoji, short.
use crate::text::is_emoji;
use regex::Regex;
use std::sync::LazyLock;

/// Tokens whose punctuation carries meaning: links, emails, mentions, numbers, versions, file names, code-ish words.
static TECHNICAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        ^(https?://|www\.|t\.me/)\S+$ | ^\S+@\S+\.\S+$ | ^@\w+$ | ^\#\w+$
        | ^[$€£₺~<>=+-]*\d[\d.,:/x%+-]*\w*%?$
        | ^v?\d+(\.\d+)+\S*$
        | ^[\w-]+(\.[\w-]+)+(\(\))?$
        | [_/\\=<>{}\[\]|&$] | :: | \(\)$ | ^--?\w",
    )
    .expect("valid pattern")
});

/// Rewrites text into the house style. Code in backticks and links are left exactly as they are.
pub fn casual(s: &str, max_emojis: usize) -> String {
    let mut out = String::new();
    let mut emojis = 0;
    for (i, part) in s.replace("```", "\u{1}").split('\u{1}').enumerate() {
        if i % 2 == 1 {
            // A fenced block. Drop the language tag, keep everything else.
            let body = part.split_once('\n').map_or(part, |(lang, b)| if lang.trim().contains(' ') { part } else { b });
            out.push_str(&format!("\n{}\n", body.trim_end()));
            continue;
        }
        for (j, seg) in part.split('`').enumerate() {
            if j % 2 == 1 {
                out.push_str(seg);
                continue;
            }
            for (k, line) in seg.split('\n').enumerate() {
                if k > 0 {
                    out.push('\n');
                }
                let line = line.trim_start_matches(['#', '*', '-', '>', '•', ' ']).to_string() + if line.ends_with(' ') { " " } else { "" };
                let lead = seg.split('\n').nth(k).is_some_and(|l| l.starts_with(' '));
                if lead && !out.is_empty() && !out.ends_with([' ', '\n']) {
                    out.push(' ');
                }
                out.push_str(&casual_line(&line, max_emojis, &mut emojis));
            }
        }
    }
    let lines: Vec<String> = out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    lines.join("\n")
}

fn casual_line(line: &str, max_emojis: usize, emojis: &mut usize) -> String {
    let mut out = String::new();
    let toks: Vec<&str> = line.split_whitespace().collect();
    for (i, tok) in toks.iter().enumerate() {
        let core = tok.trim_matches(|c: char| ".,;:!?\"“”‘’'()*…".contains(c));
        let sentence_end = tok.trim_end_matches(['"', '”', ')', '*']).ends_with(['.', '!', '?', '…']) && i + 1 < toks.len();
        if TECHNICAL.is_match(core) {
            let verbatim =
                core.contains("://") || core.starts_with(['@', '#']) || core.contains(['\\', '/', '_', '=']) || core.contains("()");
            out.push_str(&if verbatim { core.to_string() } else { core.to_lowercase() });
        } else {
            for c in tok.chars() {
                match c {
                    '—' | '–' => out.push(' '),
                    '?' if sentence_end => out.push('?'),
                    '.' | ',' | ';' | ':' | '!' | '?' | '"' | '“' | '”' | '‘' | '’' | '\'' | '(' | ')' | '*' | '…' | '[' | ']' => {
                    }
                    c if is_emoji(c) => {
                        let joiner = matches!(c, '\u{FE0F}' | '\u{200D}' | '\u{20E3}');
                        if !joiner {
                            *emojis += 1;
                        }
                        if *emojis <= max_emojis {
                            out.push(c);
                        }
                    }
                    c => out.extend(c.to_lowercase()),
                }
            }
        }
        // People text a new line where an essay would use a period.
        out.push(if sentence_end { '\n' } else { ' ' });
    }
    if line.ends_with(' ') { out } else { out.trim_end().to_string() }
}

/// Keeps whole lines within the word limit. `None` when even the first line rambles.
pub fn fit(s: &str, max_words: usize) -> Option<String> {
    let mut used = 0;
    let mut kept: Vec<&str> = vec![];
    for l in s.lines() {
        let n = l.split_whitespace().count();
        if kept.is_empty() && n > max_words + max_words / 3 + 2 {
            return None;
        }
        if !kept.is_empty() && used + n > max_words {
            break;
        }
        used += n;
        kept.push(l);
    }
    (!kept.is_empty()).then(|| kept.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn house_style() {
        for (a, b) in [
            ("Welcome back from retirement.", "welcome back from retirement"),
            ("Well, that's one way to do it!", "well thats one way to do it"),
            ("Somebody check the servers. This has never happened before.", "somebody check the servers\nthis has never happened before"),
            ("source? trust me bro", "source?\ntrust me bro"),
            ("Have you considered agriculture instead?", "have you considered agriculture instead"),
            ("**Bold** claim — honestly", "bold claim honestly"),
            ("“Quoted”… sure", "quoted\nsure"),
        ] {
            assert_eq!(casual(a, 1), b);
        }
    }

    #[test]
    fn technical_text_survives() {
        for (a, b) in [
            ("Use Python 3.12, not 3.9.", "use python 3.12 not 3.9"),
            ("It costs $1,299.99!", "it costs $1,299.99"),
            ("See https://Example.com/A.B?c=D, ok.", "see https://Example.com/A.B?c=D ok"),
            ("Run `npm install -g X.Y` first.", "run npm install -g X.Y first"),
            ("Edit Cargo.toml, then node.js", "edit cargo.toml then node.js"),
            ("ask @SomeUser.", "ask @SomeUser"),
            ("at 10:30 or 9.5%", "at 10:30 or 9.5%"),
        ] {
            assert_eq!(casual(a, 1), b);
        }
        assert_eq!(casual("Try this:\n```rust\nlet x = Foo::new(1, 2);\n```\nDone.", 0), "try this\nlet x = Foo::new(1, 2);\ndone");
    }

    #[test]
    fn emoji_limit() {
        assert_eq!(casual("im crying 😭😭😭 💀", 1), "im crying 😭");
        assert_eq!(casual("im crying 😭", 0), "im crying");
    }

    #[test]
    fn length() {
        assert_eq!(fit("a b c\nd e f", 4).as_deref(), Some("a b c"));
        assert_eq!(fit("one two three four five six seven eight nine ten", 4), None);
    }

    #[test]
    fn never_leaves_commas_or_periods_in_prose() {
        for s in ["Hello, world. How are you, friend?", "No... way, dude.", "e.g., that one, right.", "Wait, what?! Really."] {
            let c = casual(s, 1);
            assert!(!c.contains(',') && !c.contains(". ") && !c.ends_with('.') && c == c.to_lowercase(), "{s} -> {c}");
        }
    }
}
