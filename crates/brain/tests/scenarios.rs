//! Replays `scenarios.txt` and checks house rules on every reply the bot makes.
mod common;
use common::Chat;
use std::collections::HashMap;
use tmb_brain::{Action, DAY, Incoming, Outcome, persona, safety, text};

async fn run(name: &str, body: &str) -> Result<usize, String> {
    let mut c = Chat::new().await;
    let mut last: Option<Outcome> = None;
    let mut said: HashMap<String, i64> = HashMap::new();
    let mut lines: Vec<String> = vec![];
    let mut replies = 0;
    for l in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let fail = |why: String| format!("[{name}] at `{l}`: {why}");
        if let Some(t) = l.strip_prefix('+') {
            let (n, unit) = t.split_at(t.len() - 1);
            c.wait(
                n.parse::<i64>().unwrap()
                    * match unit {
                        "d" => DAY,
                        "h" => 3600,
                        _ => 60,
                    },
            );
        } else if let Some(j) = l.strip_prefix("set ") {
            c.set(serde_json::from_str(j).unwrap()).await;
        } else if let Some(want) = l.strip_prefix("> ") {
            let o = last.as_ref().ok_or_else(|| fail("nothing happened yet".into()))?;
            let (what, arg) = want.split_once(' ').unwrap_or((want, ""));
            let any = |f: &dyn Fn(&str) -> bool| arg.split('|').any(f);
            let ok = match what {
                "silent" => o.action.silent(),
                "speaks" => !o.action.silent(),
                "is" => any(&|a| a == o.action.name()),
                "not" => !any(&|a| a == o.action.name()),
                "has" => any(&|a| o.response.contains(a)),
                "lacks" => !any(&|a| o.response.contains(a)),
                "why" => o.summary.contains(arg),
                "sincere" => o.sincere,
                "direct" => o.trigger == tmb_brain::gate::Trigger::Direct,
                _ => panic!("unknown check {what}"),
            };
            if !ok {
                return Err(fail(format!("got {} \"{}\" because {}", o.action.name(), o.response, o.summary)));
            }
        } else {
            let (who, words) = l.split_once(": ").ok_or_else(|| fail("cannot read this line".into()))?;
            let (who, to) = who.split_once(" -> ").map_or((who, None), |(a, b)| (a, Some(b)));
            let mut m = Incoming { ..c.msg(who, words) };
            if let Some(to) = to {
                m.reply_to = Some(*said.get(to).ok_or_else(|| fail(format!("{to} has not spoken")))?);
                m.to_other = to != "bot";
            }
            said.insert(who.into(), m.tg_id);
            let o = c.send(m).await;
            if !o.action.silent() {
                replies += 1;
                said.insert("bot".into(), c.next);
                let r = &o.response;
                let words = text::words(r).len();
                if *r != persona::casual(r, 3) && !r.contains('\n') {
                    return Err(fail(format!("out of style: {r}")));
                }
                if words > 45 || (o.trigger == tmb_brain::gate::Trigger::Spontaneous && words > 15) {
                    return Err(fail(format!("too long: {r}")));
                }
                if let Err(e) = safety::check(r, "", o.action == Action::PlayfulRoast) {
                    return Err(fail(format!("unsafe ({e}): {r}")));
                }
                if o.situation.is_none() && !o.sincere && !r.is_empty() && lines.contains(r) && o.action != Action::Answer {
                    return Err(fail(format!("repeated itself: {r}")));
                }
                lines.push(r.clone());
            }
            last = Some(o);
        }
    }
    Ok(replies)
}
#[tokio::test]
async fn at_least_a_hundred_conversations() {
    let all: Vec<(&str, &str)> = include_str!("scenarios.txt").split("\n== ").skip(1).map(|s| s.split_once('\n').unwrap()).collect();
    assert!(all.len() >= 100, "{}", all.len());
    let (mut failed, mut replies, mut silent) = (vec![], 0, 0);
    for (name, body) in &all {
        match run(name, body).await {
            Ok(n) => {
                replies += n;
                silent += (n == 0) as usize;
            }
            Err(e) => failed.push(e),
        }
    }
    println!("{} conversations, {replies} replies, {silent} conversations where silence was right", all.len());
    assert!(failed.is_empty(), "{} of {} failed:\n{}", failed.len(), all.len(), failed.join("\n"));
}
