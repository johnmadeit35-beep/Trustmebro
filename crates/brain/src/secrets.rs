//! Credentials at rest, and keeping them out of logs.
use anyhow::{Result, anyhow};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

/// Encrypts provider keys and bot tokens with a key that lives next to the database, not inside it,
/// so a leaked database backup alone reveals nothing.
#[derive(Clone)]
pub struct Vault(XChaCha20Poly1305);

impl Vault {
    pub fn open(file: &Path) -> Result<Vault> {
        let key = match std::fs::read(file) {
            Ok(k) if k.len() == 32 => k,
            Ok(_) => {
                return Err(anyhow!(
                    "{} is damaged; restore it from a backup or delete it and enter your credentials again",
                    file.display()
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let k = XChaCha20Poly1305::generate_key(&mut OsRng).to_vec();
                if let Some(d) = file.parent() {
                    std::fs::create_dir_all(d)?;
                }
                std::fs::write(file, &k)?;
                #[cfg(unix)]
                std::fs::set_permissions(file, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o600))?;
                k
            }
            Err(e) => return Err(e.into()),
        };
        Ok(Vault(XChaCha20Poly1305::new(Key::from_slice(&key))))
    }

    pub fn seal(&self, plain: &str) -> Result<Vec<u8>> {
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let body = self.0.encrypt(&nonce, plain.as_bytes()).map_err(|_| anyhow!("encryption failed"))?;
        Ok([nonce.as_slice(), &body].concat())
    }

    pub fn open_sealed(&self, sealed: &[u8]) -> Result<String> {
        let (nonce, body) = sealed.split_at_checked(24).ok_or_else(|| anyhow!("stored credential is damaged"))?;
        let plain =
            self.0.decrypt(XNonce::from_slice(nonce), body).map_err(|_| anyhow!("stored credential cannot be read with this key file"))?;
        Ok(String::from_utf8(plain)?)
    }
}

/// `sk-a…9f2c`: enough to recognize a key, not enough to use it.
pub fn mask(secret: &str) -> String {
    let c: Vec<char> = secret.chars().collect();
    if c.len() < 12 {
        return "•".repeat(c.len().min(8));
    }
    format!("{}…{}", c[..3].iter().collect::<String>(), c[c.len() - 4..].iter().collect::<String>())
}

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?x)
        (?:\b|bot)\d{6,12}:[A-Za-z0-9_-]{30,}    # Telegram bot token, also inside an API address
        | \b(?:sk|gsk|pk|rk|inf|xai|hf|ghp|github_pat|glpat|AIza)[-_A-Za-z0-9]{16,}  # common API key prefixes
        | (?i:bearer)\s+[A-Za-z0-9._~+/=-]{12,}
        | (?i:(?:api[_-]?key|token|password|secret)["']?\s*[:=]\s*["']?)[^\s"'&,;]{6,}
        "#,
    )
    .expect("valid pattern")
});

/// Removes anything that looks like a credential. Runs on every log line and event.
pub fn redact(s: &str) -> std::borrow::Cow<'_, str> {
    SECRET.replace_all(s, "[redacted]")
}

pub fn has_secret(s: &str) -> bool {
    SECRET.is_match(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_round_trip_and_tamper() {
        let f = std::env::temp_dir().join(format!("tmb-key-{}", std::process::id()));
        std::fs::remove_file(&f).ok();
        let v = Vault::open(&f).unwrap();
        let mut s = v.seal("sk-hello").unwrap();
        assert_eq!(Vault::open(&f).unwrap().open_sealed(&s).unwrap(), "sk-hello");
        *s.last_mut().unwrap() ^= 1;
        assert!(v.open_sealed(&s).is_err());
        assert!(v.open_sealed(b"short").is_err());
        std::fs::remove_file(&f).ok();
    }

    #[test]
    fn redaction() {
        let tok = format!("{}:{}", "123456789", "AAH".repeat(12));
        for s in [
            format!("url https://api.telegram.org/bot{tok}/getMe"),
            format!("key {tok}"),
            "Authorization: Bearer abcdefghijklmnop".into(),
            "gsk_abcdefghijklmnopqrstuv".into(),
            "api_key=supersecret1".into(),
        ] {
            let r = redact(&s);
            assert!(r.contains("[redacted]"), "{s} -> {r}");
            assert!(!r.contains("AAHAAH") && !r.contains("supersecret1") && !r.contains("abcdefghijklmnop"));
        }
        assert_eq!(redact("Next post in 7 hours"), "Next post in 7 hours");
        assert_eq!(mask("sk-1234567890abcd"), "sk-…abcd");
        assert_eq!(mask("abc"), "•••");
    }
}
