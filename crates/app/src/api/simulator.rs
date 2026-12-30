//! The laboratory's endpoints. All of them work on `simulation.db`, except `apply`, which asks for confirmation.
use super::*;
use crate::now;
use crate::sim::{Contestant, LABELS, LENGTHS, RunReq, SCENARIOS, Say, patch as changes_to};
use axum::extract::{Multipart, Path, Query};
use axum::routing::{delete, patch};
use std::collections::HashSet;
use tmb_brain::offline::Post;
use tmb_brain::{DAY, GroupSettings, Mood, db, groups, memory, text};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/sim", get(index).post(create))
        .route("/api/sim/groups/{id}", get(view).patch(edit).delete(remove))
        .route("/api/sim/groups/{id}/members", post(add_member))
        .route("/api/sim/groups/{id}/members/{user}", patch(edit_member).delete(drop_member))
        .route("/api/sim/groups/{id}/messages", post(say))
        .route("/api/sim/groups/{id}/messages/{tg}", patch(edit_message))
        .route("/api/sim/groups/{id}/messages/{tg}/feedback", post(feedback))
        .route("/api/sim/groups/{id}/rewind", post(rewind))
        .route("/api/sim/groups/{id}/regenerate", post(again))
        .route("/api/sim/groups/{id}/post", post(starter))
        .route("/api/sim/groups/{id}/join", post(joined))
        .route("/api/sim/groups/{id}/clock", post(clock))
        .route("/api/sim/groups/{id}/memories", post(remember))
        .route("/api/sim/groups/{id}/memories/{mem}", delete(forget))
        .route("/api/sim/groups/{id}/proposals", get(proposals).post(accept))
        .route("/api/sim/groups/{id}/apply", post(apply))
        .route("/api/sim/groups/{id}/save", post(save))
        .route("/api/sim/groups/{id}/export", get(export))
        .route("/api/sim/upload", post(upload).layer(DefaultBodyLimit::max(25 << 20)))
        .route("/api/sim/files/{name}", get(picture))
        .route("/api/sim/load", post(load).layer(DefaultBodyLimit::max(12 << 20)))
        .route("/api/sim/scenarios/{id}", post(open).delete(drop_scenario))
        .route("/api/sim/run", post(run))
        .route("/api/sim/stop", post(stop_run))
        .route("/api/sim/battle", post(battle))
        .route("/api/sim/runs", get(runs))
        .route("/api/sim/runs/{id}", get(one_run).delete(drop_run))
        .route("/api/sim/runs/{id}/vote", post(vote))
}

async fn index(State(app): S) -> R {
    let db = &app.sim.db;
    let list: Vec<(i64, String, i64, i64)> = sqlx::query_as("SELECT g.id, g.title, g.joined_at, (SELECT count(*) FROM messages m WHERE m.group_id = g.id) FROM groups g WHERE g.kind <> 'battle' ORDER BY g.id").fetch_all(db).await?;
    let saved: Vec<(i64, String, i64, i64)> =
        sqlx::query_as("SELECT id, name, updated_at, json_array_length(data, '$.messages') FROM scenarios ORDER BY updated_at DESC")
            .fetch_all(db)
            .await?;
    let job = app.sim.job.lock().expect("lock").clone();
    Ok(Json(json!({
        "groups": list.iter().map(|g| json!({"id": g.0, "title": g.1, "messages": g.3})).collect::<Vec<_>>(),
        "saved": saved.iter().map(|s| json!({"id": s.0, "name": s.1, "at": s.2, "messages": s.3})).collect::<Vec<_>>(),
        "scenarios": SCENARIOS.iter().map(|s| json!({"key": s.key, "name": s.name, "about": s.about})).collect::<Vec<_>>(),
        "lengths": LENGTHS, "labels": LABELS.iter().map(|l| json!({"key": l.0, "label": l.1})).collect::<Vec<_>>(), "job": job,
    })))
}

#[derive(Deserialize)]
struct Create {
    title: String,
    /// Copy the settings (never the memories) of this real group.
    from: Option<i64>,
}
async fn create(State(app): S, Json(c): Json<Create>) -> R {
    let w = app.world();
    let settings = match c.from {
        // Zero is the live default personality.
        Some(0) => serde_json::to_value(groups::defaults(&w.db).await?)?,
        Some(g) => serde_json::to_value(groups::load(&w.db, g).await?.ok_or_else(|| missing("This group"))?.1)?,
        None => json!({}),
    };
    let id = app.sim.create(&c.title, settings, None).await?;
    app.sim.sync(&w).await?;
    app.sim.view(id).await.map(Json).map_err(Into::into)
}
async fn view(State(app): S, Path(id): Path<i64>) -> R {
    app.sim.sync(&app.world()).await?;
    Ok(Json(app.sim.view(id).await?))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Edit {
    title: Option<String>,
    settings: Option<Value>,
    /// Empty text goes back to the automatic mood.
    mood: Option<String>,
    offline: Option<bool>,
    provider: Option<i64>,
    model: Option<String>,
    dice: Option<bool>,
}
async fn edit(State(app): S, Path(id): Path<i64>, Json(e): Json<Edit>) -> R {
    let s = &app.sim;
    if let Some(t) = e.title.map(|t| text::clean(&t, 80)).filter(|t| !t.is_empty()) {
        sqlx::query("UPDATE groups SET title = ? WHERE id = ?").bind(t).bind(id).execute(&s.db).await?;
    }
    if let Some(p) = e.settings {
        let (g, _) = groups::load(&s.db, id).await?.ok_or_else(|| missing("This group"))?;
        let v = super::bot::merge(&g.settings, &p)?;
        sqlx::query("UPDATE groups SET settings = ? WHERE id = ?").bind(v.to_string()).bind(id).execute(&s.db).await?;
    }
    if let Some(m) = e.mood {
        groups::set_mood(&s.db, id, Mood::parse(&m), None).await?;
    }
    let mut m = s.meta(id).await?;
    m.offline = e.offline.unwrap_or(m.offline);
    m.dice = e.dice.unwrap_or(m.dice);
    if let Some(p) = e.provider {
        m.provider = Some(p).filter(|p| *p > 0);
        if let Some(p) = m.provider {
            app.core.ai.get(p).await?;
        }
    }
    m.model = e.model.map(|x| text::clean(&x, 120)).unwrap_or(m.model);
    s.set_meta(id, &m).await?;
    Ok(Json(s.view(id).await?))
}
async fn remove(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    app.sim.delete(id).await?;
    ok()
}

#[derive(Deserialize)]
struct NewMember {
    name: String,
    #[serde(default)]
    username: String,
}
async fn add_member(State(app): S, Path(id): Path<i64>, Json(m): Json<NewMember>) -> R {
    app.sim.new_member(id, &m.name, &m.username).await?;
    Ok(Json(app.sim.view(id).await?))
}
async fn edit_member(State(app): S, Path((id, user)): Path<(i64, i64)>, Json(p): Json<Value>) -> R {
    app.sim.edit_member(id, user, &p).await?;
    Ok(Json(app.sim.view(id).await?))
}
async fn drop_member(State(app): S, _: Sure, Path((id, user)): Path<(i64, i64)>) -> R {
    sqlx::query("DELETE FROM members WHERE group_id = ? AND user_id = ?").bind(id).bind(user).execute(&app.sim.db).await?;
    sqlx::query("DELETE FROM memories WHERE group_id = ? AND member_id = ?").bind(id).bind(user).execute(&app.sim.db).await?;
    Ok(Json(app.sim.view(id).await?))
}

async fn say(State(app): S, Path(id): Path<i64>, Json(s): Json<Say>) -> R {
    let r = app.sim.say(&app.world(), id, s).await?;
    Ok(Json(json!({"result": r, "group": app.sim.view(id).await?})))
}
#[derive(Deserialize)]
struct Words {
    text: String,
}
async fn edit_message(State(app): S, Path((id, tg)): Path<(i64, i64)>, Json(t): Json<Words>) -> R {
    app.sim.edit(id, tg, &t.text).await?;
    Ok(Json(app.sim.view(id).await?))
}
#[derive(Deserialize)]
struct Label {
    label: String,
}
async fn feedback(State(app): S, Path((id, tg)): Path<(i64, i64)>, Json(l): Json<Label>) -> R {
    app.sim.feedback(id, tg, &l.label).await?;
    Ok(Json(json!(app.sim.proposals(id).await?)))
}
#[derive(Deserialize)]
struct Back {
    tg_id: i64,
    #[serde(default)]
    keep: bool,
}
async fn rewind(State(app): S, Path(id): Path<i64>, Json(b): Json<Back>) -> R {
    app.sim.rewind(id, b.tg_id, b.keep).await?;
    Ok(Json(app.sim.view(id).await?))
}
async fn again(State(app): S, Path(id): Path<i64>, Json(b): Json<Back>) -> R {
    let r = app.sim.again(&app.world(), id, b.tg_id).await?;
    Ok(Json(json!({"result": r, "group": app.sim.view(id).await?})))
}
#[derive(Deserialize)]
struct PostReq {
    kind: Post,
}
async fn starter(State(app): S, Path(id): Path<i64>, Json(p): Json<PostReq>) -> R {
    let r = app.sim.post(&app.world(), id, p.kind).await?;
    Ok(Json(json!({"result": r, "group": app.sim.view(id).await?})))
}
async fn joined(State(app): S, Path(id): Path<i64>) -> R {
    app.sim.join(id).await?;
    Ok(Json(app.sim.view(id).await?))
}
#[derive(Deserialize)]
struct Clock {
    /// Seconds to add, or an exact time.
    add: Option<i64>,
    at: Option<i64>,
}
async fn clock(State(app): S, Path(id): Path<i64>, Json(c): Json<Clock>) -> R {
    app.sim.set_clock(id, c.add, c.at).await?;
    Ok(Json(app.sim.view(id).await?))
}

#[derive(Deserialize)]
struct Remember {
    member: Option<i64>,
    kind: String,
    value: String,
}
async fn remember(State(app): S, Path(id): Path<i64>, Json(m): Json<Remember>) -> R {
    if !["joke", "fact", "event", "preference", "claim"].contains(&m.kind.as_str()) {
        return Err(anyhow!("unknown kind of memory").into());
    }
    let at = app.sim.meta(id).await?.now;
    let consent = if m.member.is_some() { "granted" } else { "approved" };
    memory::store(
        &app.sim.db,
        memory::New {
            group: id,
            member: m.member,
            kind: &m.kind,
            key: "",
            value: &m.value,
            consent,
            confidence: 0.9,
            expires_at: m.member.map(|_| at + 30 * DAY),
        },
        at,
    )
    .await?
    .ok_or_else(|| anyhow!("this cannot be remembered. It is empty, or it looks like a credential or something private"))?;
    Ok(Json(app.sim.view(id).await?))
}
async fn forget(State(app): S, Path((id, mem)): Path<(i64, i64)>) -> R {
    sqlx::query("DELETE FROM memories WHERE group_id = ? AND id = ?").bind(id).bind(mem).execute(&app.sim.db).await?;
    Ok(Json(app.sim.view(id).await?))
}

async fn proposals(State(app): S, Path(id): Path<i64>) -> R {
    Ok(Json(json!(app.sim.proposals(id).await?)))
}
#[derive(Deserialize)]
struct Accept {
    fields: HashSet<String>,
}
/// Puts the chosen proposals into the simulated group. The live bot is only changed by `apply`.
async fn accept(State(app): S, Path(id): Path<i64>, Json(a): Json<Accept>) -> R {
    let p = changes_to(&app.sim.proposals(id).await?, &a.fields);
    let (g, _) = groups::load(&app.sim.db, id).await?.ok_or_else(|| missing("This group"))?;
    let v = super::bot::merge(&g.settings, &p)?;
    sqlx::query("UPDATE groups SET settings = ? WHERE id = ?").bind(v.to_string()).bind(id).execute(&app.sim.db).await?;
    app.sim.settled(id).await?;
    Ok(Json(app.sim.view(id).await?))
}

#[derive(Deserialize)]
struct Apply {
    /// Live groups to change.
    groups: Vec<i64>,
    /// Also change the default every other group follows.
    #[serde(default)]
    defaults: bool,
}
/// The one door from the laboratory to the live bot. Carries the personality, nothing else.
async fn apply(State(app): S, _: Sure, Path(id): Path<i64>, Json(a): Json<Apply>) -> R {
    let (_, s): (_, GroupSettings) = groups::load(&app.sim.db, id).await?.ok_or_else(|| missing("This group"))?;
    let w = app.world();
    let p = json!({"preset": "Custom", "personality": s.personality});
    if a.defaults {
        let old = serde_json::to_value(groups::defaults(&w.db).await?)?;
        db::put(&w.db, "defaults", &super::bot::merge(&old, &p)?).await?;
    }
    for g in &a.groups {
        super::bot::save_settings(&w, *g, &p).await?;
    }
    if !a.defaults && a.groups.is_empty() {
        return Err(anyhow!("choose where the personality should go").into());
    }
    w.log(Level::Info, "AI", None, "A personality from the simulator was applied to the live bot", Value::Null).await;
    w.core.hub.changed("groups");
    ok()
}

#[derive(Deserialize)]
struct Save {
    name: String,
}
async fn save(State(app): S, Path(id): Path<i64>, Json(s): Json<Save>) -> R {
    let name = text::clean(&s.name, 80);
    if name.is_empty() {
        return Err(anyhow!("give this simulation a name").into());
    }
    let d = app.sim.dump(id).await?;
    let id = sqlx::query("INSERT INTO scenarios(name, data, created_at, updated_at) VALUES (?,?,?,?)")
        .bind(name)
        .bind(d.to_string())
        .bind(now())
        .bind(now())
        .execute(&app.sim.db)
        .await?
        .last_insert_rowid();
    Ok(Json(json!({"id": id})))
}
async fn open(State(app): S, Path(id): Path<i64>) -> R {
    let d: String = sqlx::query_scalar("SELECT data FROM scenarios WHERE id = ?")
        .bind(id)
        .fetch_optional(&app.sim.db)
        .await?
        .ok_or_else(|| missing("This simulation"))?;
    let g = app.sim.load(&serde_json::from_str(&d)?).await?;
    Ok(Json(app.sim.view(g).await?))
}
async fn load(State(app): S, Json(d): Json<Value>) -> R {
    let g = app.sim.load(&d).await?;
    Ok(Json(app.sim.view(g).await?))
}
async fn drop_scenario(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    sqlx::query("DELETE FROM scenarios WHERE id = ?").bind(id).execute(&app.sim.db).await?;
    ok()
}

#[derive(Deserialize)]
struct Format {
    format: Option<String>,
}
async fn export(State(app): S, Path(id): Path<i64>, Query(f): Query<Format>) -> R<Response> {
    let d = app.sim.dump(id).await?;
    let empty = vec![];
    let all = d["messages"].as_array().unwrap_or(&empty);
    let t = |v: &Value| v.as_str().map(String::from).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() });
    let time = |m: &Value| {
        chrono::DateTime::from_timestamp(m["at"].as_i64().unwrap_or(0), 0)
            .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default()
    };
    Ok(match f.format.as_deref() {
        Some("csv") => {
            let mut s = String::from("time,name,kind,text,action,confidence,relevance,humor,latency_ms,tokens,provider,model,why\r\n");
            for m in all {
                let o = &m["data"]["outcome"];
                let tokens = o["tokens_in"].as_i64().unwrap_or(0) + o["tokens_out"].as_i64().unwrap_or(0);
                let row = [
                    time(m),
                    t(&m["name"]),
                    t(&m["kind"]),
                    t(&m["text"]),
                    t(&o["action"]),
                    t(&o["confidence"]),
                    t(&o["relevance"]),
                    t(&o["humor"]),
                    t(&o["latency_ms"]),
                    tokens.to_string(),
                    t(&o["provider"]),
                    t(&o["model"]),
                    t(&o["summary"]),
                ];
                s += &(row.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",") + "\r\n");
            }
            download("simulation.csv", "text/csv; charset=utf-8", s)
        }
        Some("txt") => download(
            "simulation.txt",
            "text/plain; charset=utf-8",
            all.iter().map(|m| format!("[{}] {}: {}\n", time(m), t(&m["name"]), t(&m["text"]))).collect(),
        ),
        _ => download("simulation.json", "application/json", serde_json::to_string_pretty(&d)?),
    })
}

async fn upload(State(app): S, mut form: Multipart) -> R {
    let f = form.next_field().await.map_err(|e| anyhow!("{}", e.body_text()))?.ok_or_else(|| anyhow!("choose a picture first"))?;
    let side = if f.name() == Some("avatar") { 256 } else { 1280 };
    let b = f.bytes().await.map_err(|e| anyhow!("{}", e.body_text()))?.to_vec();
    Ok(Json(json!({"file": app.sim.picture(b, side).await?})))
}
async fn picture(State(app): S, Path(name): Path<String>, req: Request) -> R<Response> {
    let name = std::path::Path::new(&name).file_name().ok_or_else(|| missing("This picture"))?.to_owned();
    file(app.sim.files.join(name), req).await
}

async fn run(State(app): S, Json(q): Json<RunReq>) -> R {
    Ok(Json(json!({"group": app.sim.run(app.world(), q).await?})))
}
async fn stop_run(State(app): S) -> R {
    app.sim.stop();
    ok()
}
#[derive(Deserialize)]
struct Battle {
    models: Vec<Contestant>,
}
async fn battle(State(app): S, Json(b): Json<Battle>) -> R {
    app.sim.battle(app.world(), b.models).await?;
    ok()
}
async fn runs(State(app): S) -> R {
    let rows: Vec<(i64, i64, String, String)> =
        sqlx::query_as("SELECT id, at, kind, data FROM sim_runs ORDER BY id DESC LIMIT 60").fetch_all(&app.sim.db).await?;
    Ok(Json(json!(
        rows.iter()
            .filter_map(|r| {
                let d: Value = serde_json::from_str(&r.3).ok()?;
                let checks = d["checks"].as_array().map(|c| (c.iter().filter(|x| x["ok"] == true).count(), c.len()));
                Some(json!({"id": r.0, "at": r.1, "kind": r.2, "name": d["name"].as_str().unwrap_or("Model battle"), "models": d["models"], "messages": d["messages"], "passed": checks.map(|c| c.0), "checks": checks.map(|c| c.1)}))
            })
            .collect::<Vec<_>>()
    )))
}
async fn one_run(State(app): S, Path(id): Path<i64>) -> R {
    let d: String = sqlx::query_scalar("SELECT data FROM sim_runs WHERE id = ?")
        .bind(id)
        .fetch_optional(&app.sim.db)
        .await?
        .ok_or_else(|| missing("This result"))?;
    let mut v: Value = serde_json::from_str(&d)?;
    v["id"] = json!(id);
    Ok(Json(v))
}
async fn drop_run(State(app): S, _: Sure, Path(id): Path<i64>) -> R {
    sqlx::query("DELETE FROM sim_runs WHERE id = ?").bind(id).execute(&app.sim.db).await?;
    ok()
}
#[derive(Deserialize)]
struct Vote {
    case: usize,
    metric: String,
    winner: Option<usize>,
}
async fn vote(State(app): S, Path(id): Path<i64>, Json(v): Json<Vote>) -> R {
    let mut d = app.sim.vote(id, v.case, &v.metric, v.winner).await?;
    d["id"] = json!(id);
    Ok(Json(d))
}
