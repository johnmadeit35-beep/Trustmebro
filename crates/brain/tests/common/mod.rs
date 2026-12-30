//! A fictional group that runs through the real engine. No network, no Telegram.
#![allow(dead_code)]
use std::sync::Arc;
use tmb_brain::engine::{Heard, Opts};
use tmb_brain::providers::Providers;
use tmb_brain::secrets::Vault;
use tmb_brain::{Brain, Incoming, Outcome, db, groups};

/// Friday 15 January 2027, 20:00 in Istanbul.
pub const START: i64 = 1_800_000_000 + 9 * 3600;

pub struct Chat {
    pub brain: Brain,
    pub now: i64,
    pub next: i64,
    pub opts: Opts,
}

pub async fn providers() -> Arc<Providers> {
    let f = std::env::temp_dir().join(format!("tmb-it-{}-{}", std::process::id(), rand::random::<u64>()));
    let p = Providers::new(db::memory().await.unwrap(), Vault::open(&f).unwrap()).unwrap();
    std::fs::remove_file(f).ok();
    p
}

impl Chat {
    /// Uses the scripted model and skips the dice, so only the judgement is being tested.
    pub async fn new() -> Chat {
        Chat::with(providers().await).await
    }
    pub async fn with(ai: Arc<Providers>) -> Chat {
        let world = db::memory().await.unwrap();
        for g in [1, 2] {
            groups::join(&world, g, "the group", None, "supergroup", START - 90_000, 10).await.unwrap();
        }
        Chat {
            brain: Brain::new(world, ai),
            now: START,
            next: 100,
            opts: Opts { offline: true, always_roll: true, seed: Some(7), ..Default::default() },
        }
    }
    pub fn wait(&mut self, secs: i64) -> &mut Self {
        self.now += secs;
        self
    }
    pub async fn set(&self, patch: serde_json::Value) {
        sqlx::query("UPDATE groups SET settings = ? WHERE id = 1").bind(patch.to_string()).execute(&self.brain.db).await.unwrap();
    }
    pub async fn heard(&mut self, who: &str, text: &str) -> Heard {
        let m = self.msg(who, text);
        self.brain.hear(m).await.unwrap().expect("a new message")
    }
    pub fn msg(&mut self, who: &str, text: &str) -> Incoming {
        self.now += 20;
        self.next += 1;
        let user_id = who.bytes().fold(7i64, |h, b| h * 31 + b as i64) % 100_000 + 1;
        Incoming {
            group: 1,
            tg_id: self.next,
            user_id,
            name: who.into(),
            text: text.into(),
            kind: "text".into(),
            at: self.now,
            ..Default::default()
        }
    }
    /// Someone speaks; the bot thinks; if it answers, that is recorded as sent.
    pub async fn say(&mut self, who: &str, text: &str) -> Outcome {
        let m = self.msg(who, text);
        self.send(m).await
    }
    pub async fn send(&mut self, m: Incoming) -> Outcome {
        let h = self.brain.hear(m).await.unwrap().expect("a new message");
        self.think(&h).await
    }
    pub async fn think(&mut self, h: &Heard) -> Outcome {
        let mut o = self.brain.think(h, self.now, &self.opts).await.unwrap();
        // The local answer to "forget me" and similar never reaches a model.
        if let Some(a) = &h.answer {
            (o.response, o.action) = (a.clone(), tmb_brain::Action::Answer);
        }
        if !o.action.silent() {
            self.next += 1;
            self.now += 3;
            self.brain.commit(&o, self.next, self.now).await.unwrap();
        }
        o
    }
}
