//! One owner, one password. Sessions live in `app.db`; only a hash of the cookie is stored.
use crate::media::sha256;
use crate::now;
use anyhow::{Result, anyhow, bail};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::{RngCore, TryRngCore};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use tmb_brain::DAY;
use tmb_brain::db::{self, Db};
use tokio::sync::Semaphore;

/// Signed out after a day without use, and after two weeks in any case.
const IDLE: i64 = DAY;
pub const LONGEST: i64 = 14 * DAY;

/// Too many wrong passwords. Holds the seconds left to wait.
#[derive(Debug)]
pub struct Slower(i64);
impl std::fmt::Display for Slower {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "too many attempts, try again in {} seconds", self.0)
    }
}
impl std::error::Error for Slower {}

pub struct Auth {
    db: Db,
    tries: Mutex<HashMap<IpAddr, (u32, i64)>>,
    /// Hashing is slow on purpose. This keeps a flood of guesses from using the whole processor.
    gate: Semaphore,
    /// Rings when a session ends, so open live feeds check at once whether it was theirs.
    pub ended: tokio::sync::Notify,
    /// Printed on the console. Needed to choose the first password from another computer.
    pub code: String,
}

#[derive(Clone, Debug, sqlx::FromRow, serde::Serialize)]
pub struct Session {
    pub id: i64,
    #[serde(skip)]
    pub csrf: String,
    pub created_at: i64,
    pub seen_at: i64,
    pub expires_at: i64,
    pub agent: String,
    pub ip: String,
}

pub fn token() -> String {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.unwrap_err().fill_bytes(&mut b);
    crate::net::hex(&b)
}

/// Compares without revealing how much matched.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (a, b)| x | (a ^ b)) == 0
}

fn hasher() -> Argon2<'static> {
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(19_456, 2, 1, None).expect("valid parameters"))
}

impl Auth {
    pub fn new(db: Db) -> Auth {
        let code = crate::config::var("TMB_SETUP_CODE").unwrap_or_else(|| token()[..10].to_string());
        Auth { db, tries: Mutex::default(), gate: Semaphore::new(2), ended: Default::default(), code }
    }

    pub async fn needs_setup(&self) -> Result<bool> {
        Ok(db::get::<String>(&self.db, "password").await?.is_empty())
    }

    pub async fn set_password(&self, password: &str) -> Result<()> {
        if password.chars().count() < 10 {
            bail!("choose at least 10 characters");
        }
        if password.len() > 200 {
            bail!("that password is too long");
        }
        let lower = password.to_lowercase();
        let first = lower.chars().next();
        if ["password", "trustmebro", "1234567890", "qwertyuiop"]
            .iter()
            .any(|w| lower.trim_end_matches(|c: char| !c.is_alphabetic()) == *w || lower == *w)
            || lower.chars().all(|c| Some(c) == first)
        {
            bail!("that password is too easy to guess");
        }
        let _slot = self.gate.acquire().await?;
        let p = password.to_string();
        let h = tokio::task::spawn_blocking(move || {
            hasher().hash_password(p.as_bytes(), &SaltString::generate(&mut OsRng)).map(|h| h.to_string())
        })
        .await?
        .map_err(|_| anyhow!("the password could not be stored"))?;
        db::put(&self.db, "password", &h).await
    }

    /// First password. The insert only works once, so two people cannot both win.
    pub async fn setup(&self, password: &str, code: Option<&str>, local: bool, ip: IpAddr) -> Result<()> {
        self.wait(ip)?;
        if !self.needs_setup().await? {
            bail!("a password was already chosen");
        }
        if !local && !code.is_some_and(|c| same(c.trim(), &self.code)) {
            self.failed(ip);
            bail!("enter the setup code from the program's console window");
        }
        self.set_password(password).await
    }

    /// Seconds this address has to wait after wrong passwords.
    fn wait(&self, ip: IpAddr) -> Result<()> {
        let t = self.tries.lock().expect("lock");
        let at = now();
        let left = t.get(&ip).map_or(0, |x| x.1 - at);
        if left > 0 {
            return Err(Slower(left).into());
        }
        Ok(())
    }
    fn failed(&self, ip: IpAddr) {
        let mut t = self.tries.lock().expect("lock");
        let at = now();
        t.retain(|_, x| at - x.1 < 3600);
        let e = t.entry(ip).or_insert((0, at));
        e.0 += 1;
        // Free up to four times, then 15 s, 30 s, 60 s … up to 15 minutes.
        e.1 = if e.0 < 5 { at } else { at + (15 << (e.0 - 5).min(6)).min(900) };
    }

    pub async fn check(&self, password: &str, ip: IpAddr) -> Result<bool> {
        self.wait(ip)?;
        let _slot = self.gate.acquire().await?;
        let stored: String = db::get(&self.db, "password").await?;
        let p = password.chars().take(200).collect::<String>();
        let ok = tokio::task::spawn_blocking(move || {
            PasswordHash::new(&stored).is_ok_and(|h| hasher().verify_password(p.as_bytes(), &h).is_ok())
        })
        .await?;
        if ok {
            self.tries.lock().expect("lock").remove(&ip);
        } else {
            self.failed(ip);
        }
        Ok(ok)
    }

    /// Returns the cookie value and the token that must accompany every change.
    pub async fn open(&self, agent: &str, ip: IpAddr) -> Result<(String, String)> {
        let (cookie, csrf, at) = (token(), token(), now());
        sqlx::query("DELETE FROM sessions WHERE expires_at < ? OR seen_at < ?").bind(at).bind(at - IDLE).execute(&self.db).await?;
        sqlx::query("INSERT INTO sessions(token_hash, csrf, created_at, seen_at, expires_at, agent, ip) VALUES (?,?,?,?,?,?,?)")
            .bind(sha256(cookie.as_bytes()).into_bytes())
            .bind(&csrf)
            .bind(at)
            .bind(at)
            .bind(at + LONGEST)
            .bind(tmb_brain::text::clean(agent, 160))
            .bind(ip.to_string())
            .execute(&self.db)
            .await?;
        Ok((cookie, csrf))
    }

    pub async fn session(&self, cookie: &str) -> Result<Option<Session>> {
        let at = now();
        let s: Option<Session> = sqlx::query_as("SELECT id, csrf, created_at, seen_at, expires_at, agent, ip FROM sessions WHERE token_hash = ? AND expires_at > ? AND seen_at > ?")
            .bind(sha256(cookie.as_bytes()).into_bytes())
            .bind(at)
            .bind(at - IDLE)
            .fetch_optional(&self.db)
            .await?;
        if let Some(s) = s.as_ref().filter(|s| at - s.seen_at > 60) {
            sqlx::query("UPDATE sessions SET seen_at = ? WHERE id = ?").bind(at).bind(s.id).execute(&self.db).await?;
        }
        Ok(s)
    }
    pub async fn alive(&self, id: i64) -> bool {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ? AND expires_at > ? AND seen_at > ?)")
            .bind(id)
            .bind(now())
            .bind(now() - IDLE)
            .fetch_one(&self.db)
            .await
            .unwrap_or(false)
    }
    pub async fn sessions(&self) -> Result<Vec<Session>> {
        Ok(sqlx::query_as("SELECT id, csrf, created_at, seen_at, expires_at, agent, ip FROM sessions WHERE expires_at > ? AND seen_at > ? ORDER BY seen_at DESC").bind(now()).bind(now() - IDLE).fetch_all(&self.db).await?)
    }
    /// Ends one session, or all but the given one.
    pub async fn end(&self, id: Option<i64>, keep: i64) -> Result<()> {
        match id {
            Some(id) => sqlx::query("DELETE FROM sessions WHERE id = ?").bind(id).execute(&self.db).await?,
            None => sqlx::query("DELETE FROM sessions WHERE id <> ?").bind(keep).execute(&self.db).await?,
        };
        self.ended.notify_waiters();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn password_setup_login_and_lockout() {
        let a = Auth::new(db::memory().await.unwrap());
        let ip: IpAddr = "10.1.1.1".parse().unwrap();
        assert!(a.needs_setup().await.unwrap());
        assert!(a.setup("short", None, true, ip).await.is_err());
        assert!(a.setup("aaaaaaaaaaaa", None, true, ip).await.is_err());
        assert!(a.setup("correct horse", None, false, ip).await.is_err(), "remote setup needs the console code");
        a.setup("correct horse", Some(&a.code.clone()), false, ip).await.unwrap();
        assert!(a.setup("another one 1", None, true, ip).await.is_err(), "only once");
        assert!(!db::get::<String>(&a.db, "password").await.unwrap().contains("horse"));
        assert!(a.check("correct horse", ip).await.unwrap());
        for _ in 0..5 {
            assert!(!a.check("wrong", ip).await.unwrap());
        }
        assert!(a.check("correct horse", ip).await.is_err(), "locked out for a moment");
        assert!(a.check("correct horse", "10.1.1.2".parse().unwrap()).await.unwrap(), "others are not");
        let (cookie, csrf) = a.open("test", ip).await.unwrap();
        assert_eq!(a.session(&cookie).await.unwrap().unwrap().csrf, csrf);
        assert!(a.session("nope").await.unwrap().is_none());
        sqlx::query("UPDATE sessions SET seen_at = seen_at - 90000").execute(&a.db).await.unwrap();
        assert!(a.session(&cookie).await.unwrap().is_none(), "idle sessions expire");
    }
}
