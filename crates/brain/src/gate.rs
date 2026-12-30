//! The social decision engine's free half: decides, without any AI call, whether the bot may even
//! consider speaking and what it would be allowed to do.
use crate::DAY;
use crate::classify::Class;
use crate::context::Session;
use crate::db::Db;
use crate::engine::Action;
use crate::memory::Member;
use crate::settings::{GroupSettings, Personality};
use anyhow::Result;
use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    /// Mentioned, named or replied to.
    Direct,
    /// Nobody asked. A chance roll came up.
    Spontaneous,
    /// An automation rule asked for a reply.
    Rule,
}

/// Counters and cooldowns, as the owner sees them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cooldowns {
    pub spontaneous_today: i64,
    pub spontaneous_max: i64,
    /// Seconds until each is allowed again. 0 means ready.
    pub spontaneous_in: i64,
    pub group_roast_in: i64,
    pub member_roast_in: i64,
    pub direct_recent: i64,
}

pub async fn cooldowns(db: &Db, group: i64, user: i64, s: &GroupSettings, now: i64) -> Result<Cooldowns> {
    let day = crate::schedule::day_start(s.tz(), crate::schedule::local(s.tz(), now).0);
    let (today, last): (i64, Option<i64>) =
        sqlx::query_as("SELECT coalesce(sum(at >= ?), 0), max(at) FROM sent WHERE group_id = ? AND origin = 'spontaneous' AND at > ?")
            .bind(day)
            .bind(group)
            .bind(now - 2 * DAY)
            .fetch_one(db)
            .await?;
    let (roast, mine): (Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT max(at), max(CASE WHEN target_user = ? THEN at END) FROM sent WHERE group_id = ? AND kind IN ('playful_roast','callback') AND at > ?").bind(user).bind(group).bind(now - 14 * DAY).fetch_one(db).await?;
    let direct: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sent WHERE group_id = ? AND target_user = ? AND origin = 'direct' AND at > ?")
            .bind(group)
            .bind(user)
            .bind(now - 600)
            .fetch_one(db)
            .await?;
    let left = |t: Option<i64>, wait: i64| t.map_or(0, |t| (t + wait - now).max(0));
    Ok(Cooldowns {
        spontaneous_today: today,
        spontaneous_max: s.max_spontaneous_per_day as i64,
        spontaneous_in: left(last, s.spontaneous_cooldown_min as i64 * 60),
        group_roast_in: left(roast, s.group_roast_cooldown_min as i64 * 60),
        member_roast_in: left(mine, s.roast_cooldown_hours as i64 * 3600),
        direct_recent: direct,
    })
}

pub struct In<'a> {
    pub s: &'a GroupSettings,
    pub c: &'a Class,
    pub session: &'a Session,
    pub member: Option<&'a Member>,
    pub cd: &'a Cooldowns,
    pub direct: bool,
    /// The member contradicted something they said earlier.
    pub contradiction: bool,
    pub paused: bool,
    pub observing: bool,
    /// The group had a serious moment recently.
    pub somber: bool,
    /// Simulator switch: skip the dice, keep every other rule.
    pub always_roll: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gate {
    Silent(String),
    Go { trigger: Trigger, actions: Vec<Action>, sincere: bool },
}

fn silent(s: impl Into<String>) -> Gate {
    Gate::Silent(s.into())
}

pub fn decide(i: In<'_>, rng: &mut impl Rng) -> Gate {
    let p = &i.s.personality;
    let m = i.member;
    let contact = m.map_or("normal", |m| m.contact.as_str());
    if i.paused {
        return silent("paused in this group");
    }
    let sincere = i.c.seriousness >= 0.6;
    let can_roast = |cd: &Cooldowns| {
        i.s.roasts
            && p.roast > 0
            && m.is_none_or(|m| m.roast)
            && contact == "normal"
            && crate::safety::roastable(i.c)
            && !i.somber
            && cd.group_roast_in == 0
            && cd.member_roast_in == 0
    };
    let can_sticker = i.s.stickers && p.sticker_frequency > 0 && m.is_none_or(|m| m.stickers) && !sincere && !i.somber;

    if i.direct {
        if i.c.empty && i.c.situation.is_none() && !i.c.question && i.cd.direct_recent > 0 {
            return silent("a short acknowledgement needs no answer");
        }
        if i.cd.direct_recent >= i.s.direct_limit as i64 {
            return silent("this member already got several replies in ten minutes");
        }
        // Someone who asked to be left alone but speaks to the bot still gets a plain answer.
        let mut a = vec![Action::RemainSilent, Action::Reply, Action::Answer];
        if sincere {
            return Gate::Go { trigger: Trigger::Direct, actions: a, sincere };
        }
        if contact != "none" {
            a.push(Action::Question);
            if i.contradiction {
                a.push(Action::Callback);
            }
            if can_roast(i.cd) {
                a.push(Action::PlayfulRoast);
            }
            if can_sticker {
                a.push(Action::Sticker);
            }
            if i.s.gifs {
                a.push(Action::Gif);
            }
            if i.s.reactions {
                a.push(Action::Reaction);
            }
            // Only on request. A random picture is no answer to a question.
            if i.s.pictures && i.c.wants_meme {
                a.push(Action::Meme);
            }
        }
        return Gate::Go { trigger: Trigger::Direct, actions: a, sincere };
    }

    // From here on nobody asked, so every doubt means silence.
    if !i.s.replies {
        return silent("unprompted replies are off");
    }
    if i.observing {
        return silent("still watching how this group talks");
    }
    if contact == "none" {
        return silent("this member asked to be left alone");
    }
    if sincere || i.c.crisis {
        return silent("serious conversation");
    }
    if i.somber {
        return silent("the group had a serious moment recently");
    }
    if i.c.injection {
        return silent("looked like an attempt to manipulate the bot");
    }
    if !i.c.english {
        return silent("not in English");
    }
    if i.c.empty {
        return silent("nothing to respond to");
    }
    if i.cd.spontaneous_today >= i.cd.spontaneous_max {
        return silent("daily limit for unprompted replies reached");
    }
    if i.cd.spontaneous_in > 0 {
        return silent(format!("cooldown for another {}m", i.cd.spontaneous_in / 60 + 1));
    }
    if i.session.momentum > 12.0 && i.c.humor < 0.8 {
        return silent("the chat is moving too fast to interrupt");
    }

    let scale = Personality::scale(p.reply_frequency) * if contact == "less" { 0.3 } else { 1.0 };
    // The percentages in settings are for an average message. Good setups get more, small talk gets less.
    let fit = if i.contradiction { 12.0 } else { (i.c.humor as f64 * 2.2).powi(2).clamp(0.15, 4.5) };
    let serious = 1.0 - p.seriousness as f64 / 250.0;
    let mut roll = |pct: f64| i.always_roll || rng.random_range(0.0..100.0) < pct;
    let reply = roll(i.s.reply_chance * scale * fit * serious * (0.5 + p.humor as f64 / 120.0));
    let roast = (can_roast(i.cd) && i.c.humor > 0.4 || i.contradiction && can_roast(i.cd))
        && roll(i.s.roast_chance * scale * fit * p.roast as f64 / 45.0);
    let sticker = can_sticker && i.c.situation.is_some() && roll(i.s.sticker_chance * Personality::scale(p.sticker_frequency) * fit);
    let answer = i.c.genuine && roll(i.s.reply_chance * scale * (0.5 + p.seriousness as f64 / 40.0));
    if !(reply || roast || sticker || answer) {
        return silent("no opening worth taking");
    }
    let mut a = vec![Action::Ignore, Action::RemainSilent];
    if reply || roast {
        a.push(Action::Reply);
        if i.contradiction {
            a.push(Action::Callback);
        }
        if i.s.reactions {
            a.push(Action::Reaction);
        }
        if i.s.gifs {
            a.push(Action::Gif);
        }
        if i.s.pictures {
            a.push(Action::Meme);
        }
        if p.curiosity >= 25 && rng.random_range(0..100) < p.curiosity {
            a.push(Action::Question);
        }
    }
    if roast {
        a.push(Action::PlayfulRoast);
    }
    if sticker {
        a.push(Action::Sticker);
    }
    if answer {
        a.push(Action::Answer);
    }
    Gate::Go { trigger: Trigger::Spontaneous, actions: a, sincere: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::classify;
    use rand::{SeedableRng, rngs::StdRng};

    struct Case {
        s: GroupSettings,
        text: &'static str,
        direct: bool,
        cd: Cooldowns,
        member: Option<Member>,
        somber: bool,
        always: bool,
        contradiction: bool,
    }
    fn base(text: &'static str) -> Case {
        Case {
            s: GroupSettings::default(),
            text,
            direct: false,
            cd: Cooldowns { spontaneous_max: 8, ..Default::default() },
            member: None,
            somber: false,
            always: true,
            contradiction: false,
        }
    }
    fn person(f: impl FnOnce(&mut Member)) -> Option<Member> {
        let mut m = Member {
            group_id: 1,
            user_id: 1,
            name: "a".into(),
            username: None,
            avatar: None,
            consent: "unknown".into(),
            roast: true,
            stickers: true,
            contact: "normal".into(),
            last_seen: None,
        };
        f(&mut m);
        Some(m)
    }
    fn run(c: &Case, seed: u64) -> Gate {
        let class = classify(c.text);
        let i = In {
            s: &c.s,
            c: &class,
            session: &Session::default(),
            member: c.member.as_ref(),
            cd: &c.cd,
            direct: c.direct,
            contradiction: c.contradiction,
            paused: false,
            observing: false,
            somber: c.somber,
            always_roll: c.always,
        };
        decide(i, &mut StdRng::seed_from_u64(seed))
    }
    fn acts(g: Gate) -> Vec<Action> {
        match g {
            Gate::Go { actions, .. } => actions,
            Gate::Silent(_) => vec![],
        }
    }

    #[test]
    fn natural_chance_is_low_and_prefers_good_setups() {
        let rate =
            |t| (0..20_000).filter(|s| matches!(run(&Case { always: false, ..base(t) }, *s), Gate::Go { .. })).count() as f64 / 200.0;
        let (dull, good) = (rate("the meeting is at 4 in room b"), rate("i just lost 15 ranked games"));
        assert!(dull < 3.0, "small talk {dull}%");
        assert!(good > dull * 3.0 && good < 45.0, "good setup {good}%");
    }

    #[test]
    fn frequency_zero_means_never() {
        let mut c = Case { always: false, ..base("i just lost 15 ranked games") };
        c.s.personality.reply_frequency = 0;
        c.s.personality.sticker_frequency = 0;
        assert!((0..5000).all(|s| matches!(run(&c, s), Gate::Silent(_))));
    }

    #[test]
    fn serious_messages() {
        let t = "my grandma passed away last night";
        assert!(matches!(run(&base(t), 1), Gate::Silent(r) if r.contains("serious")));
        let g = run(&Case { direct: true, ..base(t) }, 1);
        assert!(matches!(&g, Gate::Go { sincere: true, .. }));
        assert!(
            !acts(g).iter().any(|a| matches!(a, Action::PlayfulRoast | Action::Sticker | Action::Gif | Action::Reaction | Action::Meme))
        );
        assert!(matches!(run(&Case { somber: true, ..base("i just lost 15 ranked games") }, 1), Gate::Silent(_)));
    }

    #[test]
    fn cooldowns_caps_and_opt_outs() {
        let t = "i just lost 15 ranked games";
        assert!(acts(run(&base(t), 1)).contains(&Action::PlayfulRoast));
        let quiet = |cd| matches!(run(&Case { cd, ..base(t) }, 1), Gate::Silent(_));
        assert!(quiet(Cooldowns { spontaneous_max: 8, spontaneous_in: 60, ..Default::default() }));
        assert!(quiet(Cooldowns { spontaneous_max: 8, spontaneous_today: 8, ..Default::default() }));
        let c = Case { cd: Cooldowns { spontaneous_max: 8, member_roast_in: 5, ..Default::default() }, ..base(t) };
        assert!(!acts(run(&c, 1)).contains(&Action::PlayfulRoast));
        assert!(!acts(run(&Case { member: person(|m| m.roast = false), ..base(t) }, 1)).contains(&Action::PlayfulRoast));
        assert!(!acts(run(&Case { member: person(|m| m.stickers = false), ..base(t) }, 1)).contains(&Action::Sticker));
        assert!(matches!(run(&Case { member: person(|m| m.contact = "none".into()), ..base(t) }, 1), Gate::Silent(_)));
        assert!(
            !acts(run(
                &Case { member: person(|m| m.contact = "none".into()), direct: true, ..base("how do i install python on windows") },
                1
            ))
            .is_empty(),
            "still answers when spoken to"
        );
        assert!(
            matches!(run(&Case { direct: true, cd: Cooldowns { direct_recent: 20, ..Default::default() }, ..base(t) }, 1), Gate::Silent(_)),
            "anti-spam"
        );
    }

    #[test]
    fn a_meme_on_request() {
        let offered = |t| acts(run(&Case { direct: true, ..base(t) }, 1)).contains(&Action::Meme);
        for t in ["@bot send a meme", "bro drop another funny meme", "got any memes", "show us a cat picture", "meme pls"] {
            assert!(offered(t), "{t}");
        }
        for t in ["do you like memes", "how do i install python on windows", "send me the homework"] {
            assert!(!offered(t), "{t}");
        }
        let mut off = Case { direct: true, ..base("send a meme") };
        off.s.pictures = false;
        assert!(!acts(run(&off, 1)).contains(&Action::Meme), "pictures are off in this group");
    }

    #[test]
    fn callbacks_only_with_a_contradiction() {
        assert!(!acts(run(&base("anyone wanna play roblox"), 1)).contains(&Action::Callback));
        assert!(acts(run(&Case { contradiction: true, ..base("anyone wanna play roblox") }, 1)).contains(&Action::Callback));
    }
}
