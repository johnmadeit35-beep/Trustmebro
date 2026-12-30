//! The whole program against a pretend Telegram and a pretend AI service: real HTTP on both sides, real files, no internet.
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::any};
use reqwest::Method;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU16, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tmb_app::app::App;
use tmb_app::config::Config;
use tmb_app::{api, backup, now};

const TOKEN: &str = "123456789:AAFakeFakeFakeFakeFakeFakeFakeFakeFak";
const KEY: &str = "sk-pretend-0123456789abcdef";
const POND: i64 = -1_001_234_567_890;
const OWNER: i64 = 77;

// ------------------------------------------------------------ the pretend services

async fn serve(r: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await });
    format!("http://{at}")
}

#[derive(Clone, Default)]
struct Telegram {
    /// Everything the bot asked for, in order.
    calls: Arc<Mutex<Vec<(String, Value)>>>,
    inbox: Arc<Mutex<Vec<Value>>>,
    /// Answers with this error instead: method, code, description.
    refuse: Arc<Mutex<Option<(&'static str, u16, &'static str)>>>,
    muted: Arc<Mutex<bool>>,
    next: Arc<AtomicI64>,
}

fn chat() -> Value {
    json!({"id": POND, "type": "supergroup", "title": "The Pond"})
}
fn bot() -> Value {
    json!({"id": 4242, "is_bot": true, "first_name": "TrustMeBro", "username": "trustmebro_bot"})
}

impl Telegram {
    async fn start() -> (Telegram, String) {
        let t = Telegram { next: Arc::new(AtomicI64::new(9000)), ..Default::default() };
        let url = serve(Router::new().route("/{*rest}", any(Telegram::answer)).with_state(t.clone())).await;
        (t, url)
    }

    async fn answer(State(t): State<Telegram>, Path(rest): Path<String>, h: HeaderMap, req: Request) -> Response {
        let (who, method) = rest.split_once('/').unwrap_or((&rest, ""));
        let method = method.to_lowercase();
        if who != format!("bot{TOKEN}") {
            return (StatusCode::UNAUTHORIZED, Json(json!({"ok": false, "error_code": 401, "description": "Unauthorized"})))
                .into_response();
        }
        let raw = axum::body::to_bytes(req.into_body(), usize::MAX).await.unwrap();
        let v: Value = if h.get("content-type").is_some_and(|c| c.to_str().unwrap().contains("json")) {
            serde_json::from_slice(&raw).unwrap_or_default()
        } else {
            // A form with a file. Only the target matters here.
            let s = String::from_utf8_lossy(&raw);
            let id = s.split("name=\"chat_id\"").nth(1).and_then(|x| x.split("\r\n\r\n").nth(1)).and_then(|x| x.split("\r\n").next());
            json!({"chat_id": id.and_then(|x| x.parse::<i64>().ok())})
        };
        if method == "getupdates" {
            let from = v["offset"].as_i64().unwrap_or(0);
            let end = Instant::now() + Duration::from_millis(400);
            loop {
                let new: Vec<Value> =
                    t.inbox.lock().unwrap().iter().filter(|u| u["update_id"].as_i64().unwrap() >= from).cloned().collect();
                if !new.is_empty() || Instant::now() > end {
                    return Json(json!({"ok": true, "result": new})).into_response();
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        t.calls.lock().unwrap().push((method.clone(), v.clone()));
        if let Some((m, code, why)) = *t.refuse.lock().unwrap()
            && m == method
        {
            return (StatusCode::from_u16(code).unwrap(), Json(json!({"ok": false, "error_code": code, "description": why})))
                .into_response();
        }
        let may = !*t.muted.lock().unwrap();
        let mut message = json!({"message_id": t.next.fetch_add(1, Relaxed), "date": now(), "chat": chat(), "from": bot()});
        let result = match method.as_str() {
            "getme" => {
                let mut me = bot();
                for (k, x) in [
                    ("can_join_groups", true),
                    ("can_read_all_group_messages", true),
                    ("supports_inline_queries", false),
                    ("can_connect_to_business", false),
                    ("has_main_web_app", false),
                ] {
                    me[k] = json!(x);
                }
                me
            }
            "getchat" => {
                let mut c = chat();
                c["accent_color_id"] = json!(0);
                c["max_reaction_count"] = json!(11);
                c["accepted_gift_types"] = json!({"unlimited_gifts": false, "limited_gifts": false, "unique_gifts": false, "premium_subscription": false, "gifts_from_channels": false});
                c["permissions"] = json!({"can_send_messages": may, "can_send_photos": may, "can_send_videos": may, "can_send_other_messages": may, "can_send_audios": may, "can_send_documents": may, "can_send_video_notes": may, "can_send_voice_notes": may, "can_send_polls": may, "can_add_web_page_previews": may, "can_change_info": false, "can_invite_users": true, "can_pin_messages": false, "can_manage_topics": false});
                c
            }
            "getchatmember" => json!({"status": "member", "user": bot()}),
            "sendmessage" => {
                message["text"] = v["text"].clone();
                message
            }
            "sendsticker" => {
                message["sticker"] = json!({"file_id": "ST1", "file_unique_id": "st1", "type": "regular", "width": 512, "height": 512, "is_animated": false, "is_video": false, "file_size": 1000});
                message
            }
            "sendphoto" => {
                message["photo"] = json!([{"file_id": "PH1", "file_unique_id": "ph1", "width": 640, "height": 640, "file_size": 1000}]);
                message
            }
            _ => json!(true),
        };
        Json(json!({"ok": true, "result": result})).into_response()
    }

    fn update(&self, kind: &str, v: Value) {
        let mut i = self.inbox.lock().unwrap();
        let id = i.len() as i64 + 500;
        i.push(json!({"update_id": id, kind: v}));
    }
    fn membership(&self, by: i64, old: &str, new: &str) {
        self.update("my_chat_member", json!({"chat": chat(), "from": {"id": by, "is_bot": false, "first_name": "Somebody"}, "date": now(), "old_chat_member": {"status": old, "user": bot()}, "new_chat_member": {"status": new, "user": bot()}}));
    }
    /// A member writes. A leading @trustmebro_bot is marked the way Telegram does it.
    fn says(&self, who: (i64, &str), text: &str) -> i64 {
        let id = self.next.fetch_add(1, Relaxed);
        let marks = if text.starts_with("@trustmebro_bot") { json!([{"type": "mention", "offset": 0, "length": 15}]) } else { json!([]) };
        self.update("message", json!({"message_id": id, "date": now(), "chat": chat(), "from": {"id": who.0, "is_bot": false, "first_name": who.1}, "text": text, "entities": marks}));
        id
    }
    /// All texts sent so far, with the message they reply to.
    fn sent(&self) -> Vec<(String, i64)> {
        let c = self.calls.lock().unwrap();
        c.iter()
            .filter(|c| c.0 == "sendmessage")
            .map(|c| (c.1["text"].as_str().unwrap_or("").to_string(), c.1["reply_parameters"]["message_id"].as_i64().unwrap_or(0)))
            .collect()
    }
    fn count(&self, method: &str) -> usize {
        self.calls.lock().unwrap().iter().filter(|c| c.0 == method).count()
    }
}

#[derive(Clone)]
struct Ai {
    state: Arc<AtomicU16>,
    models: Arc<Mutex<Vec<String>>>,
}
impl Ai {
    async fn start() -> (Ai, String) {
        let a = Ai { state: Arc::new(AtomicU16::new(200)), models: Default::default() };
        let url = serve(Router::new().route("/{*rest}", any(Ai::answer)).with_state(a.clone())).await;
        (a, format!("{url}/v1"))
    }
    async fn answer(State(a): State<Ai>, Path(rest): Path<String>, h: HeaderMap, body: String) -> Response {
        if h.get("authorization").is_none_or(|v| v != &format!("Bearer {KEY}")) {
            return (StatusCode::UNAUTHORIZED, "wrong key").into_response();
        }
        if rest.ends_with("models") {
            return Json(json!({"data": [{"id": "frog-paid"}, {"id": "frog"}]})).into_response();
        }
        let q: Value = serde_json::from_str(&body).unwrap();
        a.models.lock().unwrap().push(q["model"].as_str().unwrap().into());
        let code = a.state.load(Relaxed);
        if code != 200 {
            return (StatusCode::from_u16(code).unwrap(), "no").into_response();
        }
        // Deliberately badly behaved: capital letters, commas, full stops and a leaked key.
        let say = json!({"action": "REPLY", "confidence": 0.95, "context_relevance": 0.95, "humor_score": 0.6, "sensitivity_risk": 0.02, "reply_target": null, "response": "RAM forgets, storage remembers. Like your ex.", "emotion": "suspicious", "delay_seconds": 0, "topic": "computers", "tone": "playful", "summary": "somebody asked about memory"});
        Json(json!({"id": "x", "model": q["model"], "choices": [{"message": {"role": "assistant", "content": say.to_string()}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 100, "completion_tokens": 20}})).into_response()
    }
}

// ------------------------------------------------------------ the dashboard side

struct Hq {
    app: Arc<App>,
    base: String,
    http: reqwest::Client,
    cookie: String,
    csrf: String,
    server: tokio::task::JoinHandle<()>,
}

fn home(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tmb-whole-{name}-{}-{}", std::process::id(), now()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

async fn open(home: &std::path::Path, telegram: &str) -> Hq {
    let app = App::boot(Config {
        home: home.into(),
        data: home.join("data"),
        host: [127, 0, 0, 1].into(),
        port: 0,
        telegram_api: Some(telegram.into()),
        allowed_hosts: vec!["hq.example.org".into()],
        behind_proxy: false,
        contact: String::new(),
        allow_private: true,
        open_browser: false,
    })
    .await
    .unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let r = api::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let server = tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    let mut hq = Hq { app, base, http: reqwest::Client::new(), cookie: String::new(), csrf: String::new(), server };
    hq.sign_in().await;
    hq
}

impl Hq {
    async fn sign_in(&mut self) {
        let first = self.get("/api/session").await["setup"] == true;
        let r = self
            .http
            .post(format!("{}{}", self.base, if first { "/api/setup" } else { "/api/login" }))
            .json(&json!({"password": "correct horse battery"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let c = r.headers()["set-cookie"].to_str().unwrap().to_string();
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Strict"), "{c}");
        self.cookie = c.split(';').next().unwrap().into();
        self.csrf = r.json::<Value>().await.unwrap()["csrf"].as_str().unwrap().into();
    }
    async fn ask(&self, m: Method, path: &str, body: Option<Value>, sure: bool) -> (u16, String) {
        let mut r = self.http.request(m, format!("{}{path}", self.base)).header("cookie", &self.cookie).header("x-csrf", &self.csrf);
        if sure {
            r = r.header("x-confirm", "yes");
        }
        if let Some(b) = body {
            r = r.json(&b);
        }
        let r = r.send().await.unwrap();
        (r.status().as_u16(), r.text().await.unwrap_or_default())
    }
    async fn get(&self, path: &str) -> Value {
        let (code, text) = self.ask(Method::GET, path, None, false).await;
        assert_eq!(code, 200, "GET {path}: {text}");
        serde_json::from_str(&text).unwrap()
    }
    async fn send(&self, m: Method, path: &str, body: Value) -> Value {
        let (code, text) = self.ask(m.clone(), path, Some(body), true).await;
        assert_eq!(code, 200, "{m} {path}: {text}");
        serde_json::from_str(&text).unwrap()
    }
    /// Token, provider and production mode, all through the dashboard.
    async fn go_live(&self, ai: &str) {
        self.send(Method::PUT, "/api/telegram", json!({"token": TOKEN, "owner_id": OWNER})).await;
        let p = self.send(Method::POST, "/api/providers", json!({"kind": "custom", "label": "Pond", "base_url": ai, "key": KEY})).await;
        self.send(Method::PATCH, &format!("/api/providers/{}", p["id"]), json!({"free_models": ["frog"]})).await;
        self.send(Method::POST, "/api/mode", json!({"mode": "production"})).await;
        until("online", || async { self.get("/api/overview").await["status"]["state"] == "online" }).await;
    }
    async fn group(&self) -> Value {
        self.get("/api/groups").await.as_array().unwrap().iter().find(|g| g["id"] == POND).cloned().unwrap_or_default()
    }
    /// Ends the program the way `stop` does.
    async fn close(self) {
        self.app.close().await;
        self.server.abort();
    }
}

async fn until<F: AsyncFn() -> bool>(what: &str, ok: F) {
    let end = Instant::now() + Duration::from_secs(25);
    while !ok().await {
        assert!(Instant::now() < end, "waited too long for: {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ------------------------------------------------------------ the tests

const WAFFLE: (i64, &str) = (501, "Waffle");
const PIXEL: (i64, &str) = (502, "Pixel");

#[tokio::test(flavor = "multi_thread")]
async fn joins_answers_respects_wishes_and_survives_a_restart() {
    let ((t, tg), (ai, url), dir) = (Telegram::start().await, Ai::start().await, home("life"));
    let hq = open(&dir, &tg).await;
    hq.go_live(&url).await;
    t.membership(PIXEL.0, "left", "member");
    until("the introduction", || async { !t.sent().is_empty() }).await;
    let hello = t.sent()[0].0.clone();
    assert!(hello.contains("im trustmebro") && hello.contains("external ai") && hello.contains("leave you alone"), "{hello}");
    let g = hq.group().await;
    assert_eq!((g["title"].as_str(), g["status"].as_str()), (Some("The Pond"), Some("active")));

    // A question gets the model's answer, in the bot's own way of writing.
    let q = t.says(WAFFLE, "@trustmebro_bot whats the difference between ram and storage");
    until("a reply", || async { t.sent().iter().any(|s| s.1 == q) }).await;
    let reply = t.sent().into_iter().find(|s| s.1 == q).unwrap().0;
    assert_eq!(reply, "ram forgets storage remembers\nlike your ex", "lower case, no commas, no full stops");
    assert!(t.count("sendchataction") > 0, "it shows that it is typing");
    // Privacy requests need no model at all.
    ai.state.store(500, Relaxed);
    let asked = ai.models.lock().unwrap().len();
    let q = t.says(WAFFLE, "@trustmebro_bot dont remember anything about me");
    until("a privacy answer", || async { t.sent().iter().any(|s| s.1 == q) }).await;
    assert_eq!(ai.models.lock().unwrap().len(), asked);
    let m = hq.get(&format!("/api/members?group={POND}")).await;
    let w = m["members"].as_array().or(m.as_array()).unwrap().iter().find(|m| m["user_id"] == WAFFLE.0).cloned().unwrap();
    assert_eq!((w["consent"].as_str(), w["memories"].as_i64()), (Some("denied"), Some(0)), "{w}");

    // Stop, start again: same group, no second hello, no old message answered twice.
    let before = t.sent().len();
    hq.close().await;
    ai.state.store(200, Relaxed);
    let hq = open(&dir, &tg).await;
    until("online again", || async { hq.get("/api/overview").await["status"]["state"] == "online" }).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(t.sent().len(), before, "{:?}", t.sent());
    assert_eq!(hq.group().await["status"], "active");
    let q = t.says(PIXEL, "@trustmebro_bot what is ram again");
    until("a reply after the restart", || async { t.sent().iter().any(|s| s.1 == q) }).await;

    // Never a model that is not on the free list.
    assert!(ai.models.lock().unwrap().iter().all(|m| m == "frog"), "{:?}", ai.models);
    // Thrown out: it stops caring about the group.
    t.membership(PIXEL.0, "member", "left");
    until("the group to be marked as left", || async { hq.group().await["status"] == "left" }).await;
    // Neither credential shows up anywhere: not in answers, not on disk in readable form.
    for path in ["/api/settings", "/api/providers", "/api/overview", "/api/events?limit=200", "/api/security"] {
        let (_, text) = hq.ask(Method::GET, path, None, false).await;
        assert!(!text.contains(TOKEN) && !text.contains(KEY), "{path} leaks a credential");
    }
    hq.close().await;
    for f in ["app.db", "production.db"] {
        let raw = std::fs::read(dir.join("data").join(f)).unwrap();
        assert!([TOKEN, KEY].iter().all(|s| !raw.windows(s.len()).any(|w| w == s.as_bytes())), "{f} holds a readable credential");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_rights_a_dead_model_and_a_wrong_token_are_survived() {
    let ((t, tg), (ai, url), dir) = (Telegram::start().await, Ai::start().await, home("rights"));
    let hq = open(&dir, &tg).await;
    // A token Telegram does not know is refused before it is saved.
    let (code, text) =
        hq.ask(Method::PUT, "/api/telegram", Some(json!({"token": "123456789:AAwrongwrongwrongwrongwrongwrongwro"})), true).await;
    assert!(code == 400 && text.contains("token"), "{code} {text}");
    hq.go_live(&url).await;
    *t.muted.lock().unwrap() = true;
    *t.refuse.lock().unwrap() = Some(("sendmessage", 400, "Bad Request: not enough rights to send text messages to the chat"));
    t.membership(OWNER, "left", "member");
    until("the failed introduction", || async { t.count("sendmessage") > 0 }).await;
    until("the missing right to be noticed", || async { hq.group().await["permissions"]["text"] == false }).await;
    let tries = t.count("sendmessage");
    t.says(WAFFLE, "@trustmebro_bot are you there");
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(t.count("sendmessage"), tries, "it knows that it may not write");

    // The right comes back, but the model is down: whoever talks to the bot still gets a line.
    *t.muted.lock().unwrap() = false;
    *t.refuse.lock().unwrap() = None;
    ai.state.store(429, Relaxed);
    hq.send(Method::POST, &format!("/api/groups/{POND}/refresh"), json!({})).await;
    until("the right to be back", || async { hq.group().await["permissions"]["text"] == true }).await;
    let q = t.says(WAFFLE, "@trustmebro_bot tell me something");
    until("a scripted line", || async { t.sent().iter().any(|s| s.1 == q) }).await;
    let p = &hq.get("/api/providers").await["providers"][0];
    assert!(p["health"]["state"] == "cooling" || p["state"] == "cooling" || p.to_string().contains("cooling"), "{p}");

    // Telegram says that the bot was removed while it was not looking.
    *t.refuse.lock().unwrap() = Some(("sendmessage", 403, "Forbidden: bot was kicked from the supergroup chat"));
    t.says(PIXEL, "@trustmebro_bot hello");
    until("the group to be marked as left", || async { hq.group().await["status"] == "left" }).await;
    hq.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn plans_are_kept_and_rules_run() {
    let ((t, tg), (_, url), dir) = (Telegram::start().await, Ai::start().await, home("plan"));
    let hq = open(&dir, &tg).await;
    hq.go_live(&url).await;
    t.membership(OWNER, "left", "member");
    until("the introduction", || async { !t.sent().is_empty() }).await;
    until("a random plan", || async {
        hq.get("/api/schedule").await["slots"].as_array().is_some_and(|s| s.iter().any(|s| s["status"] == "pending"))
    })
    .await;
    // It would watch quietly for ten minutes. The test cannot wait for that.
    let skip = |hq: &Hq| {
        let db = hq.app.world().db.clone();
        async move { sqlx::query("UPDATE groups SET observe_until = 0").execute(&db).await.unwrap() }
    };
    skip(&hq).await;
    hq.send(
        Method::POST,
        "/api/rules",
        json!({"name": "Pizza", "spec": {"when": {"type": "keyword", "any": ["pizza"]}, "then": [{"type": "reply"}]}}),
    )
    .await;
    hq.send(
        Method::POST,
        "/api/rules",
        json!({"name": "Quiet", "spec": {"when": {"type": "text", "contains": "homework"}, "then": [{"type": "silent"}]}}),
    )
    .await;
    let q = t.says(PIXEL, "pizza is a vegetable");
    until("the rule to answer", || async { t.sent().iter().any(|s| s.1 == q) || t.sent().len() > 1 }).await;
    let n = t.sent().len();
    t.says(WAFFLE, "@trustmebro_bot do my homework");
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(t.sent().len(), n, "a rule told it to stay silent");

    let soon = now() + 1;
    hq.send(Method::POST, "/api/schedule", json!({"groups": [POND], "at": soon, "body": "movie night at nine"})).await;
    until("the announcement", || async { t.sent().iter().any(|s| s.0 == "movie night at nine") }).await;
    let slots = hq.get("/api/schedule").await;
    let one = slots["slots"].as_array().unwrap().iter().find(|s| s["body"] == "movie night at nine").cloned().unwrap();
    assert_eq!(one["status"], "sent", "{one}");

    // The computer was off for hours, and once died in the middle of sending. Neither is sent late or twice.
    let db = hq.app.world().db.clone();
    for (body, at, state) in [("late", now() - 5 * 3600, "pending"), ("half sent", now() - 60, "sending")] {
        sqlx::query("INSERT INTO schedule(group_id, kind, due_at, auto, body, status) VALUES (?, 'announcement', ?, 0, ?, ?)")
            .bind(POND)
            .bind(at)
            .bind(body)
            .bind(state)
            .execute(&db)
            .await
            .unwrap();
    }
    drop(db);
    let n = t.sent().len();
    hq.close().await;
    let hq = open(&dir, &tg).await;
    until("both to be written off", || async {
        let s = hq.get("/api/schedule?group=0").await;
        s["slots"].as_array().unwrap().iter().filter(|s| s["status"] == "missed").count() >= 2
    })
    .await;
    assert_eq!(t.sent().len(), n);
    let rules = hq.get("/api/rules").await.to_string();
    assert!(rules.contains("Pizza") && rules.contains("Quiet"));
    hq.close().await;
}

/// Every address that can be read, with the demo as content.
async fn readable(hq: &Hq) -> Vec<String> {
    let id = |v: &Value| v["id"].to_string();
    let g = id(&hq.get("/api/groups").await[0]);
    let c = id(&hq.get("/api/content").await["items"][0]);
    let s = id(&hq.get("/api/stickers").await["stickers"][0]);
    let sim = id(&hq.get("/api/sim").await["groups"][0]);
    let mut v: Vec<String> = "/api/analytics /api/backups /api/content /api/defaults /api/events /api/events/export?format=csv /api/groups /api/members /api/memories /api/overview /api/presets /api/providers /api/rules /api/schedule /api/security /api/settings /api/sim /api/sim/runs /api/sources /api/stickers /api/stickers/associations /api/storage"
        .split(' ')
        .map(String::from)
        .collect();
    v.extend([
        format!("/api/groups/{g}/intelligence"),
        format!("/api/content/{c}"),
        format!("/api/content/{c}/file"),
        format!("/api/stickers/{s}/file"),
        format!("/api/stickers/{s}/history"),
        format!("/api/sim/groups/{sim}"),
        format!("/api/sim/groups/{sim}/export"),
        format!("/api/sim/groups/{sim}/proposals"),
    ]);
    v
}

#[tokio::test(flavor = "multi_thread")]
async fn the_dashboard_is_closed_to_everybody_else() {
    let ((_, tg), dir) = (Telegram::start().await, home("doors"));
    let hq = open(&dir, &tg).await;
    let raw = |m: Method, path: &str| hq.http.request(m, format!("{}{path}", hq.base));
    let code = async |r: reqwest::RequestBuilder| r.send().await.unwrap().status().as_u16();
    for path in readable(&hq).await {
        assert_eq!(hq.ask(Method::GET, &path, None, false).await.0, 200, "{path}");
        assert_eq!(code(raw(Method::GET, &path)).await, 401, "{path} without signing in");
        assert_eq!(code(raw(Method::GET, &path).header("cookie", "tmb=guess")).await, 401, "{path} with a made-up session");
    }
    let group = hq.get("/api/groups").await[0]["id"].clone();
    let url = format!("/api/groups/{group}");
    let mine = |m: Method, path: &str| raw(m, path).header("cookie", &hq.cookie).header("x-csrf", &hq.csrf);
    assert_eq!(code(raw(Method::PATCH, &url).header("cookie", &hq.cookie).json(&json!({}))).await, 403, "no form token");
    assert_eq!(code(mine(Method::DELETE, &url)).await, 428, "no confirmation");
    assert_eq!(
        code(mine(Method::DELETE, &url).header("x-confirm", "yes").header("origin", "https://evil.example")).await,
        403,
        "another website"
    );
    assert_eq!(code(mine(Method::DELETE, &url).header("x-confirm", "yes").header("sec-fetch-site", "cross-site")).await, 403);
    assert_eq!(
        code(mine(Method::GET, "/api/groups").header("host", "evil.example")).await,
        421,
        "a name that was pointed at this computer"
    );
    assert_eq!(code(mine(Method::GET, "/api/groups").header("host", "hq.example.org")).await, 200, "the owner's own name");
    assert_eq!(
        code(raw(Method::POST, "/api/setup").json(&json!({"password": "another password"}))).await,
        400,
        "the password is chosen once"
    );
    assert_eq!(code(raw(Method::POST, "/api/stop")).await, 403);
    assert_eq!(code(mine(Method::GET, "/api/nothing")).await, 404);
    assert_eq!(code(mine(Method::GET, "/api/sim/files/..%2F..%2Fsecret.key")).await / 100, 4);
    let r = raw(Method::GET, "/").send().await.unwrap();
    assert!(r.headers()["content-security-policy"].to_str().unwrap().contains("default-src 'self'"));
    // Guessing gets slower and slower.
    let mut codes = vec![];
    for _ in 0..6 {
        codes.push(code(raw(Method::POST, "/api/login").json(&json!({"password": "guess guess guess"}))).await);
    }
    assert_eq!((codes[0], codes[5]), (401, 429), "{codes:?}");
    hq.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_live_feed_needs_a_session_and_ends_with_it() {
    use futures::StreamExt;
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
    let ((_, tg), dir) = (Telegram::start().await, home("feed"));
    let hq = open(&dir, &tg).await;
    let ask = |cookie: &str, origin: &str| {
        let mut r = format!("{}/api/ws", hq.base.replace("http", "ws")).into_client_request().unwrap();
        r.headers_mut().insert("cookie", cookie.parse().unwrap());
        r.headers_mut().insert("origin", origin.parse().unwrap());
        connect_async(r)
    };
    assert!(ask("tmb=guess", &hq.base).await.is_err(), "no session");
    assert!(ask(&hq.cookie, "https://evil.example").await.is_err(), "another website");
    let (mut ws, _) = ask(&hq.cookie, &hq.base).await.unwrap();
    let mut kinds = vec![];
    while kinds.len() < 3 {
        if let Message::Text(t) = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.unwrap().unwrap().unwrap() {
            kinds.push(serde_json::from_str::<Value>(&t).unwrap()["type"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(kinds, ["status", "metrics", "sim"]);
    hq.send(Method::POST, "/api/logout", json!({})).await;
    let end = async {
        while let Some(Ok(m)) = ws.next().await {
            if m.is_close() {
                break;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(3), end).await.expect("the feed closes at once");
    hq.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_simulator_touches_nothing_real() {
    let ((t, tg), (_, url), dir) = (Telegram::start().await, Ai::start().await, home("lab"));
    let hq = open(&dir, &tg).await;
    hq.go_live(&url).await;
    t.membership(OWNER, "left", "member");
    until("the introduction", || async { !t.sent().is_empty() }).await;
    tokio::time::sleep(Duration::from_secs(3)).await; // the welcome sticker
    let db = hq.app.world().db.clone();
    let count = async || {
        let mut v = vec![];
        for q in ["messages", "memories", "members", "schedule", "stickers", "content", "sends", "decisions"] {
            v.push((
                q,
                sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {q}"))).fetch_one(&db).await.unwrap_or(-1),
            ));
        }
        v
    };
    let (before, calls) = (count().await, t.calls.lock().unwrap().len());
    assert!(before.iter().any(|x| x.1 > 0), "{before:?}");
    let sim = hq.get("/api/sim").await;
    let (id, user) = (sim["groups"][0]["id"].clone(), {
        let g = hq.get(&format!("/api/sim/groups/{}", sim["groups"][0]["id"])).await;
        g["members"][0]["user_id"].as_i64().or(g["members"][0]["id"].as_i64()).unwrap()
    });
    let at = format!("/api/sim/groups/{id}");
    for text in ["@trustmebro whats ram", "trust me bro this is the one", "remember that we always lose", "roast me"] {
        hq.send(Method::POST, &format!("{at}/messages"), json!({"user_id": user, "text": text, "after": 30})).await;
    }
    for kind in ["joke", "meme"] {
        hq.ask(Method::POST, &format!("{at}/post"), Some(json!({"kind": kind})), true).await;
    }
    let g = hq.get(&at).await;
    assert!(g["messages"].as_array().is_some_and(|m| m.len() > 4), "{g}");
    assert_eq!(count().await, before);
    assert_eq!(t.calls.lock().unwrap().len(), calls, "nothing reached Telegram");
    hq.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quick_changes_do_not_undo_each_other_and_backups_bring_everything_back() {
    let ((_, tg), dir) = (Telegram::start().await, home("keep"));
    let hq = open(&dir, &tg).await;
    let id = hq.get("/api/groups").await[0]["id"].clone();
    let url = format!("/api/groups/{id}");
    let set = |k: &'static str, v: Value| hq.ask(Method::PATCH, &url, Some(json!({k: v})), false);
    let r = tokio::join!(
        set("stickers", json!(false)),
        set("jokes", json!(false)),
        set("memes", json!(false)),
        set("videos", json!(false)),
        set("roasts", json!(false))
    );
    let codes = [&r.0, &r.1, &r.2, &r.3, &r.4].map(|x| x.0);
    let g = hq.get("/api/groups").await[0].clone();
    let off = ["stickers", "jokes", "memes", "videos", "roasts"].iter().filter(|k| g["settings"][**k] == false).count();
    assert_eq!(off, codes.iter().filter(|c| **c == 200).count(), "{codes:?} {}", g["settings"]);
    assert!(off >= 2, "{r:?}");

    let b = hq.send(Method::POST, "/api/backups", json!({})).await;
    hq.send(Method::POST, &format!("{url}/leave"), json!({})).await;
    hq.send(Method::DELETE, &url, json!({})).await;
    assert_eq!(hq.get("/api/groups").await.as_array().unwrap().iter().filter(|g| g["id"] == id).count(), 0);
    hq.close().await;
    let data = dir.join("data");
    let undo = backup::restore(&data, b["name"].as_str().unwrap()).await.unwrap();
    assert_ne!(undo.name, b["name"].as_str().unwrap(), "two copies in one second do not share a folder");
    let hq = open(&dir, &tg).await;
    let g = hq.get("/api/groups").await.as_array().unwrap().iter().find(|g| g["id"] == id).cloned().expect("the group is back");
    assert_eq!(g["settings"]["stickers"], false, "{}", g["settings"]);
    hq.close().await;
}
