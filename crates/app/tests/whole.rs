//! The whole program against a pretend Telegram and a pretend AI service: real HTTP on both sides, real files, no internet.
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::any};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::HashMap;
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
    /// What can be downloaded, by file id.
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

fn chat() -> Value {
    json!({"id": POND, "type": "supergroup", "title": "The Pond"})
}
fn alone(who: (i64, &str)) -> Value {
    json!({"id": who.0, "type": "private", "first_name": who.1})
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
        if let Some(id) = rest.strip_prefix(&format!("file/bot{TOKEN}/files/")) {
            return t.files.lock().unwrap().get(id).cloned().map_or(StatusCode::NOT_FOUND.into_response(), IntoResponse::into_response);
        }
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
        let place = v["chat_id"].as_i64().filter(|id| *id > 0).map_or_else(chat, |id| alone((id, "Somebody")));
        let mut message = json!({"message_id": t.next.fetch_add(1, Relaxed), "date": now(), "chat": place, "from": bot()});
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
            "getfile" => {
                let id = v["file_id"].as_str().unwrap();
                let Some(n) = t.files.lock().unwrap().get(id).map(Vec::len) else {
                    let no = json!({"ok": false, "error_code": 400, "description": "Bad Request: wrong file_id or the file is temporarily unavailable"});
                    return (StatusCode::BAD_REQUEST, Json(no)).into_response();
                };
                json!({"file_id": id, "file_unique_id": format!("u{id}"), "file_size": n, "file_path": format!("files/{id}")})
            }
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
    /// Puts a file where the bot can download it and returns how Telegram describes it.
    fn file(&self, id: &str, bytes: Vec<u8>, more: Value) -> Value {
        let mut f = json!({"file_id": id, "file_unique_id": format!("u{id}"), "file_size": bytes.len(), "width": 320, "height": 240, "length": 240, "duration": 3, "mime_type": "video/mp4"});
        f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.files.lock().unwrap().insert(id.into(), bytes);
        f
    }
    /// Somebody posts something that is more than text. A caption that starts with the bot's name mentions it.
    fn posts(&self, place: Value, who: (i64, &str), more: Value) -> i64 {
        let id = self.next.fetch_add(1, Relaxed);
        let mut m = json!({"message_id": id, "date": now(), "chat": place, "from": {"id": who.0, "is_bot": false, "first_name": who.1}});
        if more["caption"].as_str().is_some_and(|c| c.starts_with("@trustmebro_bot")) {
            m["caption_entities"] = json!([{"type": "mention", "offset": 0, "length": 15}]);
        }
        m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.update("message", m);
        id
    }
    /// What it answered to this message, once it did.
    async fn answer_to(&self, id: i64) -> String {
        until(&format!("an answer to {id}"), || async { self.sent().iter().any(|s| s.1 == id) }).await;
        self.sent().into_iter().find(|s| s.1 == id).unwrap().0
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
    /// What it sees in every picture, and the language and words it hears in every recording.
    sees: Arc<Mutex<String>>,
    hears: Arc<Mutex<(&'static str, String)>>,
    /// How many pictures each look had, how many recordings came in, and every question put to the brain.
    looks: Arc<Mutex<Vec<usize>>>,
    listened: Arc<AtomicI64>,
    asked: Arc<Mutex<Vec<String>>>,
    /// An error for eyes or ears only.
    eyes: Arc<AtomicU16>,
    ears: Arc<AtomicU16>,
}
/// It never says the same thing twice, because the bot would refuse to.
const LINES: [&str; 12] = [
    "RAM forgets, storage remembers. Like your ex.",
    "He looks like he pays rent late.",
    "That box signed a lease.",
    "Somebody call the lighthouse.",
    "My fan spins faster now.",
    "Ok the sand wins again.",
    "You two need a manager.",
    "Bring me a souvenir spoon.",
    "Whoever filmed this owes me a snack.",
    "This belongs on a fridge.",
    "Tell the penguin I said hi.",
    "The couch knows too much.",
];
impl Ai {
    async fn start() -> (Ai, String) {
        let fine = || Arc::new(AtomicU16::new(200));
        let a = Ai {
            state: fine(),
            eyes: fine(),
            ears: fine(),
            models: Default::default(),
            sees: Default::default(),
            hears: Default::default(),
            looks: Default::default(),
            listened: Default::default(),
            asked: Default::default(),
        };
        let url = serve(Router::new().route("/{*rest}", any(Ai::answer)).with_state(a.clone())).await;
        (a, format!("{url}/v1"))
    }
    /// The last question put to the brain.
    fn last(&self) -> String {
        self.asked.lock().unwrap().last().cloned().unwrap_or_default()
    }
    async fn answer(State(a): State<Ai>, Path(rest): Path<String>, h: HeaderMap, body: axum::body::Bytes) -> Response {
        if h.get("authorization").is_none_or(|v| v != &format!("Bearer {KEY}")) {
            return (StatusCode::UNAUTHORIZED, "wrong key").into_response();
        }
        if rest.ends_with("models") {
            return Json(json!({"data": [{"id": "frog-paid"}, {"id": "frog"}]})).into_response();
        }
        let refused = |code: &AtomicU16| match code.load(Relaxed) {
            200 => None,
            c => Some((StatusCode::from_u16(c).unwrap(), [("retry-after", "600")], "no").into_response()),
        };
        if rest.ends_with("audio/transcriptions") {
            a.listened.fetch_add(1, Relaxed);
            let (language, words) = a.hears.lock().unwrap().clone();
            let heard = json!({"language": language, "text": words, "segments": [{"start": 0.0, "end": 3.0, "avg_logprob": -0.1, "no_speech_prob": 0.01, "compression_ratio": 1.2}]});
            return refused(&a.ears).unwrap_or_else(|| Json(heard).into_response());
        }
        let q: Value = serde_json::from_slice(&body).unwrap();
        a.models.lock().unwrap().push(q["model"].as_str().unwrap().into());
        let code = a.state.load(Relaxed);
        if code != 200 {
            return (StatusCode::from_u16(code).unwrap(), "no").into_response();
        }
        let content = &q["messages"][1]["content"];
        if let Some(parts) = content.as_array() {
            a.looks.lock().unwrap().push(parts.iter().filter(|p| p["type"] == "image_url").count());
            let seen = json!({"choices": [{"message": {"role": "assistant", "content": a.sees.lock().unwrap().clone()}, "finish_reason": "stop"}]});
            return refused(&a.eyes).unwrap_or_else(|| Json(seen).into_response());
        }
        let n = {
            let mut asked = a.asked.lock().unwrap();
            asked.push(content.as_str().unwrap_or_default().into());
            asked.len() - 1
        };
        // Deliberately badly behaved: capital letters, commas, full stops and a leaked key.
        let say = json!({"action": "REPLY", "confidence": 0.95, "context_relevance": 0.95, "humor_score": 0.6, "sensitivity_risk": 0.02, "reply_target": null, "response": LINES[n % LINES.len()], "emotion": "suspicious", "delay_seconds": 0, "topic": "computers", "tone": "playful", "summary": "somebody asked about memory"});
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
        // Where the tools folder is. FFmpeg may also be installed on the computer.
        home: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        data: home.join("data"),
        video_frames: 8,
        media_timeout: 120,
        delete_temp: true,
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

// ------------------------------------------------------------ eyes and ears

/// A live group in which the bot can see and hear, plus FFmpeg to make real files with.
struct Senses {
    t: Telegram,
    ai: Ai,
    hq: Hq,
    dir: PathBuf,
    ffmpeg: PathBuf,
}
const MOVING: &str = "-f lavfi -i testsrc2=size=320x240:rate=10:duration=3";
const H264: &str = "-c:v libx264 -pix_fmt yuv420p";

impl Senses {
    async fn start(name: &str) -> Option<Senses> {
        let ((t, tg), (ai, url), dir) = (Telegram::start().await, Ai::start().await, home(name));
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some(ffmpeg) = tmb_app::media::Media::new(&root, &dir).unwrap().ffmpeg else {
            eprintln!("skipped: FFmpeg is not installed");
            return None;
        };
        let hq = open(&dir, &tg).await;
        hq.go_live(&url).await;
        let id = hq.get("/api/providers").await["providers"][0]["id"].clone();
        hq.send(Method::PATCH, &format!("/api/providers/{id}"), json!({"rpm": 1000})).await;
        hq.send(Method::PUT, "/api/ai", json!({"roles": {"audio": {"provider": id, "model": "frog"}}})).await;
        t.membership(OWNER, "left", "member");
        until("the introduction", || async { t.sent().iter().any(|s| s.0.contains("hear voice messages")) }).await;
        Some(Senses { t, ai, hq, dir, ffmpeg })
    }
    fn made(&self, args: &str, ext: &str) -> Vec<u8> {
        let f = self.dir.join(format!("made.{ext}"));
        let ok = std::process::Command::new(&self.ffmpeg).args(["-v", "error", "-y"]).args(args.split(' ')).arg(&f).status().unwrap();
        assert!(ok.success(), "{args}");
        std::fs::read(&f).unwrap()
    }
    /// A different picture for every `n`.
    fn picture(&self, n: u32, ext: &str) -> Vec<u8> {
        self.made(&format!("-f lavfi -i testsrc2=size=640x480:rate=1:duration=30 -ss {n} -frames:v 1"), ext)
    }
    /// A recording with a different tone for every `n`.
    fn voice(&self, n: u32) -> Value {
        let sound = self.made(&format!("-f lavfi -i sine=frequency={}:duration=3 -c:a libopus", 200 + 50 * n), "ogg");
        json!({"voice": self.t.file(&format!("voice{n}"), sound, json!({"mime_type": "audio/ogg"}))})
    }
    fn sees(&self, s: &str) {
        *self.ai.sees.lock().unwrap() = s.into();
    }
    fn hears(&self, language: &'static str, words: &str) {
        *self.ai.hears.lock().unwrap() = (language, words.into());
    }
    fn looks(&self) -> Vec<usize> {
        self.ai.looks.lock().unwrap().clone()
    }
    async fn stored(&self, id: i64) -> String {
        let q = sqlx::query_scalar("SELECT text FROM messages WHERE tg_id = ?").bind(id);
        q.fetch_optional(&self.hq.app.world().db).await.unwrap().unwrap_or_default()
    }
    /// Posts it in the group and returns what the brain was asked about it.
    async fn ask(&self, who: (i64, &str), what: Value) -> String {
        let id = self.t.posts(chat(), who, what);
        self.t.answer_to(id).await;
        self.ai.last()
    }
    /// Nothing that was seen, heard or downloaded is left in files or logs.
    async fn clean(self, secrets: &[&str]) {
        until("the files to be gone", || async { std::fs::read_dir(self.dir.join("data/tmp")).unwrap().count() == 0 }).await;
        let (_, log) = self.hq.ask(Method::GET, "/api/events?limit=500", None, false).await;
        assert!(log.contains("MEDIA"), "{log}");
        for s in secrets {
            assert!(!log.contains(s), "the log repeats {s:?}");
        }
        self.hq.close().await;
        std::fs::remove_dir_all(self.dir).ok();
    }
}
/// The bot's own message somebody answers to, or somebody else's.
fn replying(id: i64, to: Value, more: Value) -> Value {
    let mut m = json!({"message_id": id, "date": now(), "chat": chat(), "from": to});
    m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!({"reply_to_message": m})
}
fn with(mut a: Value, b: Value) -> Value {
    a.as_object_mut().unwrap().extend(b.as_object().unwrap().clone());
    a
}

#[tokio::test(flavor = "multi_thread")]
async fn he_sees_pictures_gifs_and_stickers() {
    let Some(s) = Senses::start("eyes").await else { return };
    let to_him = || replying(9000, bot(), json!({"text": "yo who added me"}));

    s.sees("An angry grey cat sits in a box.");
    let cat = json!({"photo": [s.t.file("cat", s.picture(1, "jpg"), json!({}))]});
    let id = s.t.posts(chat(), WAFFLE, with(cat.clone(), json!({"caption": "@trustmebro_bot rate him"})));
    assert_eq!(s.t.answer_to(id).await, "ram forgets storage remembers\nlike your ex");
    assert!(s.ai.last().contains("Waffle: [photo: An angry grey cat sits in a box.] @trustmebro_bot rate him"), "{}", s.ai.last());
    assert_eq!(s.looks(), [1]);

    // An album is one message and gets one look.
    s.sees("Two people build a sand castle.");
    let of = |n: u32| json!({"photo": [s.t.file(&format!("beach{n}"), s.picture(n, "jpg"), json!({}))], "media_group_id": "a1"});
    s.t.posts(chat(), PIXEL, with(of(5), json!({"caption": "@trustmebro_bot our holiday"})));
    let q = s.ask(PIXEL, of(9)).await;
    assert!(q.contains("Two people build a sand castle.") && q.contains("our holiday"), "{q}");
    assert_eq!(s.looks(), [1, 2]);

    // Telegram turns GIFs into silent videos. Several frames show what happens in them.
    s.sees("A frog falls off a chair and gets up proudly.");
    let gif = s.t.file("frog", s.made(&format!("{MOVING} -an {H264}"), "mp4"), json!({"mime_type": "video/mp4"}));
    let gif = with(to_him(), json!({"animation": gif.clone(), "document": gif}));
    let q = s.ask(WAFFLE, gif.clone()).await;
    assert!(q.contains("[gif: A frog falls off a chair and gets up proudly.]"), "{q}");
    let looks = s.looks();
    assert!((2..=8).contains(looks.last().unwrap()), "{looks:?}");
    assert!(s.ask(PIXEL, gif).await.contains("A frog falls off a chair"));
    assert_eq!(s.looks(), looks, "the same GIF again costs nothing");

    s.sees("A cartoon penguin waves goodbye.");
    let about = |video: bool| json!({"type": "regular", "is_animated": false, "is_video": video, "emoji": "👋"});
    let still = s.t.file("still", s.picture(12, "webp"), about(false));
    let q = s.ask(WAFFLE, with(to_him(), json!({"sticker": still}))).await;
    assert!(q.contains("Waffle: [sticker: A cartoon penguin waves goodbye.]") && q.contains("👋"), "{q}");
    let moving = s.t.file("moving", s.made(&format!("{MOVING} -c:v libvpx-vp9 -deadline realtime"), "webm"), about(true));
    assert!(s.ask(PIXEL, with(to_him(), json!({"sticker": moving}))).await.contains("Pixel: [sticker: A cartoon penguin waves goodbye.]"));

    // Sent as a file to keep the quality.
    s.sees("A terminal window with the text build failed.");
    let file = s.t.file("shot", s.picture(15, "png"), json!({"mime_type": "image/png", "file_name": "screenshot.png"}));
    let q = s.ask(WAFFLE, json!({"document": file, "caption": "@trustmebro_bot what does it say"})).await;
    assert!(q.contains("[photo: screenshot.png. A terminal window with the text build failed.]"), "{q}");

    // "What is that?" below somebody else's picture.
    s.sees("The box says FRAGILE.");
    let below = replying(id, json!({"id": WAFFLE.0, "is_bot": false, "first_name": "Waffle"}), cat);
    let mention = json!([{"type": "mention", "offset": 0, "length": 15}]);
    let q = s.ask(PIXEL, with(below, json!({"text": "@trustmebro_bot what is on the box", "entities": mention}))).await;
    assert!(q.contains("[about the photo they reply to: The box says FRAGILE.] @trustmebro_bot what is on the box"), "{q}");
    assert!(q.contains("Pixel replying to Waffle"), "{q}");
    s.clean(&["angry grey cat", "FRAGILE", "build failed"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn he_hears_voices_and_watches_videos() {
    let Some(s) = Senses::start("ears").await else { return };

    // Nobody tagged him, but they say his name.
    s.hears("english", " trustmebro what are you doing tonight");
    let q = s.ask(WAFFLE, s.voice(1)).await;
    assert!(q.contains(">>> ") && q.contains("Waffle: [voice] trustmebro what are you doing tonight"), "{q}");

    // For somebody else: he stays out of it, and knows what it was about when he is asked later.
    s.hears("english", "see you at the lake at six");
    let id = s.t.posts(chat(), PIXEL, s.voice(2));
    until("the words", || async { s.stored(id).await == "[voice] see you at the lake at six" }).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(s.t.sent().iter().all(|x| x.1 != id));
    let id = s.t.says(WAFFLE, "@trustmebro_bot where do they meet");
    s.t.answer_to(id).await;
    assert!(s.ai.last().contains("Pixel: [voice] see you at the lake at six"), "{}", s.ai.last());

    s.hears("turkish", "trustmebro nasılsın");
    assert!(s.ask(WAFFLE, s.voice(3)).await.contains("[voice: in Turkish] trustmebro nasılsın"));

    // A video is watched and listened to.
    s.sees("Waves hit a lighthouse.");
    s.hears("english", "we should go swimming");
    let sound = "-f lavfi -i sine=frequency=500:duration=3 -shortest -c:a aac";
    let film = s.t.file("film", s.made(&format!("{MOVING} {sound} {H264}"), "mp4"), json!({"mime_type": "video/mp4"}));
    let q = s.ask(PIXEL, json!({"video": film, "caption": "@trustmebro_bot look"})).await;
    assert!(q.contains("[video: Waves hit a lighthouse.. heard in it: \"we should go swimming\"] @trustmebro_bot look"), "{q}");
    assert!((2..=8).contains(s.looks().last().unwrap()), "{:?}", s.looks());

    // In a round video they talk to the group themselves.
    s.sees("Somebody points at a red hat.");
    s.hears("english", "trustmebro do you like my hat");
    let round = s.t.file("round", s.made(&format!("{MOVING} {sound} {H264} -vf negate"), "mp4"), json!({}));
    let q = s.ask(WAFFLE, json!({"video_note": round})).await;
    assert!(q.contains("[video: a round video of themselves. Somebody points at a red hat.] trustmebro do you like my hat"), "{q}");

    s.hears("english", "deep in the swamp tonight");
    let song = s.made("-f lavfi -i sine=frequency=800:duration=3 -c:a libmp3lame", "mp3");
    let song = s.t.file("song", song, json!({"title": "Swamp Song", "performer": "Frog", "mime_type": "audio/mpeg"}));
    let q = s.ask(PIXEL, json!({"audio": song, "caption": "@trustmebro_bot thoughts"})).await;
    assert!(q.contains("[file: Frog - Swamp Song. heard in it: \"deep in the swamp tonight\"] @trustmebro_bot thoughts"), "{q}");
    s.clean(&["lake at six", "lighthouse", "red hat", "swamp tonight"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn broken_files_and_dead_services_get_an_honest_answer() {
    use tmb_brain::offline::{Missed, missed};
    let Some(s) = Senses::start("trouble").await else { return };
    let to_him = |more: Value| with(replying(9000, bot(), json!({"text": "yo who added me"})), more);
    let says = async |who, what: Value, kind: &str, why: Missed| {
        let id = s.t.posts(chat(), who, to_him(what));
        let line = s.t.answer_to(id).await;
        assert!(missed(kind, why).contains(&line.as_str()), "{kind}: {line:?}");
    };
    let photo = |id: &str, b: Vec<u8>| json!({"photo": [s.t.file(id, b, json!({}))]});

    s.ai.eyes.store(500, Relaxed);
    says(WAFFLE, photo("p1", s.picture(1, "jpg")), "photo", Missed::Unclear).await;
    s.ai.eyes.store(200, Relaxed);
    says(PIXEL, photo("p2", b"<html>not a picture</html>".to_vec()), "photo", Missed::Unknown).await;
    let pdf = s.t.file("pdf", b"%PDF-1.7".to_vec(), json!({"mime_type": "application/pdf", "file_name": "bill.pdf"}));
    says(WAFFLE, json!({"document": pdf}), "file", Missed::Unknown).await;

    // Too large to fetch, so nobody tries.
    let before = s.t.count("getfile");
    let huge = s.t.file("huge", vec![], json!({"file_size": 50 << 20, "mime_type": "video/mp4"}));
    says(PIXEL, json!({"video": huge}), "video", Missed::Large).await;
    assert_eq!(s.t.count("getfile"), before);

    // Silence never reaches the service, because it would make words up.
    let quiet = s.made("-f lavfi -i anullsrc=r=48000:cl=mono -t 3 -c:a libopus", "ogg");
    let quiet = json!({"voice": s.t.file("quiet", quiet, json!({}))});
    says(WAFFLE, quiet, "voice", Missed::Unclear).await;
    assert_eq!(s.ai.listened.load(Relaxed), 0);

    // Telegram no longer has the file.
    let gone = s.voice(7);
    s.t.files.lock().unwrap().remove("voice7");
    says(PIXEL, gone, "voice", Missed::Unclear).await;

    // With a question next to it he still answers, and is told that he saw nothing.
    s.ai.eyes.store(500, Relaxed);
    let q = s.ask(WAFFLE, to_him(with(photo("p3", s.picture(3, "jpg")), json!({"caption": "is this your cousin"})))).await;
    assert!(
        q.contains(">>> ") && q.contains("is this your cousin") && q.contains("Waffle: [photo: you could not make out what is in it]"),
        "{q}"
    );
    s.ai.eyes.store(200, Relaxed);

    s.ai.ears.store(429, Relaxed);
    says(PIXEL, s.voice(8), "voice", Missed::Unclear).await;
    s.clean(&["cousin"]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn private_chats_work_and_stay_private() {
    let Some(s) = Senses::start("alone").await else { return };
    let text = |t: &str| json!({"text": t});
    let to = |who: i64| {
        let c = s.t.calls.lock().unwrap();
        let mine = c.iter().filter(|c| c.0 == "sendmessage" && c.1["chat_id"] == who);
        mine.map(|c| c.1["text"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };

    // Strangers get one hint and use up nobody's limits.
    let stranger = (903, "Somebody");
    for t in ["hi", "hello?"] {
        s.t.posts(alone(stranger), stranger, text(t));
    }
    until("a hint", || async { !to(903).is_empty() }).await;

    // Somebody from the group gets a notice first, then a real conversation.
    s.t.says(PIXEL, "good morning everyone");
    s.hears("english", "i am going out with my friends, the password is pineapple");
    until("pixel to be known", || async { hq_members(&s.hq).await.iter().any(|m| m["user_id"] == PIXEL.0) }).await;
    let id = s.t.posts(alone(PIXEL), PIXEL, s.voice(1));
    s.t.answer_to(id).await;
    assert!(to(PIXEL.0)[0].contains("just us") && to(PIXEL.0)[0].contains("external ai"), "{:?}", to(PIXEL.0));
    let q = s.ai.last();
    assert!(q.contains("Pixel: [voice] i am going out with my friends, the password is pineapple"), "{q}");
    assert!(q.contains("This is a private chat, just the two of you."), "{q}");
    s.sees("A plate of noodles.");
    let food = json!({"photo": [s.t.file("food", s.picture(2, "jpg"), json!({}))]});
    let id = s.t.posts(alone(PIXEL), PIXEL, food.clone());
    s.t.answer_to(id).await;
    assert!(s.ai.last().contains("[photo: A plate of noodles.]") && s.ai.last().contains("pineapple"), "he remembers this chat");

    // The group and the dashboard learn nothing of it.
    let id = s.t.says(WAFFLE, "@trustmebro_bot what did pixel tell you");
    s.t.answer_to(id).await;
    let q = s.ai.last();
    assert!(!q.contains("pineapple") && !q.contains("noodles") && q.contains("This is a group chat."), "{q}");
    let looks = s.looks().len();
    s.ask(WAFFLE, with(food, json!({"caption": "@trustmebro_bot dinner"}))).await;
    assert_eq!(s.looks().len(), looks + 1, "one chat never learns from another one's files");
    for path in ["/api/groups", "/api/overview", "/api/members", "/api/memories", "/api/events?limit=500", "/api/analytics"] {
        let body = s.hq.get(path).await.to_string();
        assert!(!body.contains("pineapple") && !body.contains("noodles"), "{path} shows private words");
        assert!(!body.contains(&format!("\"id\":{}", PIXEL.0)), "{path} lists a private chat");
    }

    let boss = (OWNER, "Boss");
    s.t.posts(alone(boss), boss, text("status"));
    until("the status", || async { to(OWNER).iter().any(|t| t.contains("status online") && t.contains("groups 1")) }).await;

    // Blocked: he takes the hint.
    let who = |s: &str| json!({"status": s, "user": bot()});
    let from = json!({"id": PIXEL.0, "is_bot": false, "first_name": "Pixel"});
    s.t.update("my_chat_member", json!({"chat": alone(PIXEL), "from": from, "date": now(), "old_chat_member": who("member"), "new_chat_member": with(who("kicked"), json!({"until_date": 0}))}));
    until("the chat to be closed", || async {
        let q = sqlx::query_scalar("SELECT status FROM groups WHERE id = ?").bind(PIXEL.0);
        q.fetch_one::<_>(&s.hq.app.world().db).await.is_ok_and(|x: String| x == "left")
    })
    .await;
    assert_eq!(to(903).len(), 1, "one hint a day");
    s.clean(&["pineapple", "noodles"]).await;
}
async fn hq_members(hq: &Hq) -> Vec<Value> {
    let m = hq.get(&format!("/api/members?group={POND}")).await;
    m["members"].as_array().or(m.as_array()).cloned().unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_listened_to_without_knowing_or_wanting_it() {
    let Some(s) = Senses::start("notice").await else { return };
    let db = s.hq.app.world().db.clone();
    // As if the group had met him before he had ears.
    sqlx::query("UPDATE groups SET told = 0").execute(&db).await.unwrap();
    s.hears("english", "just talking about the weather");
    s.t.posts(chat(), WAFFLE, s.voice(1));
    until("the notice", || async { s.t.sent().iter().any(|x| x.0.contains("eyes and ears") && x.0.contains("external ai")) }).await;
    assert_eq!(s.ai.listened.load(Relaxed), 0, "first the notice, then the ears");
    let id = s.t.posts(chat(), WAFFLE, s.voice(2));
    until("the words", || async { s.stored(id).await.contains("weather") }).await;
    assert_eq!(s.t.sent().iter().filter(|x| x.0.contains("eyes and ears")).count(), 1);

    // Whoever wants to be left alone is, as long as they do not speak to him.
    let id = s.t.says(PIXEL, "@trustmebro_bot leave me alone");
    s.t.answer_to(id).await;
    let id = s.t.posts(chat(), PIXEL, s.voice(3));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!((s.ai.listened.load(Relaxed), s.stored(id).await.as_str()), (1, "[voice]"));

    // Switched off in the dashboard means off, and he says so when asked.
    s.hq.send(Method::PUT, "/api/ai", json!({"hear_voice": false})).await;
    s.t.posts(chat(), WAFFLE, s.voice(4));
    let id = s.t.posts(chat(), WAFFLE, with(replying(9000, bot(), json!({"text": "yo"})), s.voice(5)));
    let line = s.t.answer_to(id).await;
    assert!(tmb_brain::offline::missed("voice", tmb_brain::offline::Missed::Off).contains(&line.as_str()), "{line}");
    assert_eq!(s.ai.listened.load(Relaxed), 1);
    s.clean(&["weather"]).await;
}

/// The real AI services with real files. Only Telegram is pretended. It uses up a little of today's free limits, so it
/// runs only when asked to: `TMB_LIVE` is a folder with files and a `live.json`, described in docs/testing.md.
/// The AI keys come from the environment. Prints what he saw, heard and answered, for a person to judge.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to the real AI services"]
async fn live() {
    let from = PathBuf::from(std::env::var("TMB_LIVE").expect("TMB_LIVE names the folder"));
    let list: Vec<Value> = serde_json::from_slice(&std::fs::read(from.join("live.json")).unwrap()).unwrap();
    let ((t, tg), dir) = (Telegram::start().await, home("live"));
    let hq = open(&dir, &tg).await;
    hq.send(Method::PUT, "/api/telegram", json!({"token": TOKEN, "owner_id": OWNER})).await;
    hq.send(Method::POST, "/api/mode", json!({"mode": "production"})).await;
    t.membership(OWNER, "left", "member");
    until("the introduction", || async { !t.sent().is_empty() }).await;
    let db = hq.app.world().db.clone();

    // Everybody has a private chat of their own and all of them write at once. The group takes its messages one by one.
    let mut lanes: Vec<(String, i64, Vec<&Value>)> = vec![];
    for x in &list {
        let (who, group) = (x["who"].as_str().unwrap(), x["group"] == true);
        let lane = if group { "the group" } else { who };
        match lanes.iter_mut().find(|l| l.0 == lane) {
            Some(l) => l.2.push(x),
            None => lanes.push((lane.into(), 600 + lanes.len() as i64, vec![x])),
        }
    }
    for l in &lanes {
        t.says((l.1, &l.0), "good morning");
    }
    until("everybody to be known", || async { hq_members(&hq).await.len() == lanes.len() }).await;
    let run = lanes.iter().map(async |(lane, id, items)| {
        for x in items {
            let (kind, file) = (x["kind"].as_str().unwrap_or("text"), x["file"].as_str().unwrap_or_default());
            let who =
                (*id + if lane == "the group" { 100 + x["who"].as_str().unwrap().len() as i64 } else { 0 }, x["who"].as_str().unwrap());
            let more = match kind {
                "text" => json!({"text": x["text"]}),
                _ => {
                    let mime = if kind == "voice" { "audio/ogg" } else { "video/mp4" };
                    let about = json!({"mime_type": mime, "type": "regular", "is_animated": false, "is_video": false});
                    let f = t.file(
                        file,
                        std::fs::read(from.join(file)).unwrap(),
                        with(about, x["about"].as_object().map_or(json!({}), |a| json!(a))),
                    );
                    with(
                        json!({kind: if kind == "photo" { json!([f]) } else { f }}),
                        x["text"].as_str().map_or(json!({}), |c| json!({"caption": c})),
                    )
                }
            };
            let began = Instant::now();
            let m = t.posts(if lane == "the group" { chat() } else { alone(who) }, who, more);
            let reply = || {
                let c = t.calls.lock().unwrap();
                c.iter().filter(|c| c.1["reply_parameters"]["message_id"] == m || c.1["message_id"] == m).find_map(|c| match c.0.as_str() {
                    "sendmessage" => Some(c.1["text"].as_str().unwrap().to_string()),
                    "setmessagereaction" => Some(format!("reaction {}", c.1["reaction"][0]["emoji"])),
                    "sendsticker" => Some("a sticker".into()),
                    _ => None,
                })
            };
            while reply().is_none() && began.elapsed() < Duration::from_secs(60) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let known: String =
                sqlx::query_scalar("SELECT text FROM messages WHERE tg_id = ?").bind(m).fetch_one(&db).await.unwrap_or_default();
            let (secs, said) = (began.elapsed().as_secs(), reply().unwrap_or_else(|| "(silent)".into()));
            println!("\n{lane}, {} sends {kind} {file}\n  knows: {known}\n  says after {secs}s: {}", who.1, said.replace('\n', " / "));
        }
    });
    futures::future::join_all(run).await;
    let used: Vec<(String, String, String, bool, i64, i64, Option<String>)> =
        sqlx::query_as("SELECT provider, model, role, ok, count(*), CAST(avg(latency_ms) AS INTEGER), error FROM usage GROUP BY 1, 2, 3, 4, 7 ORDER BY 3, 5 DESC")
            .fetch_all(&db)
            .await
            .unwrap();
    println!("\nsettings: {}\nrequests:", hq.get("/api/providers").await["ai"]);
    for (p, m, role, ok, n, ms, e) in used {
        println!("  {role:<8} {n:>2}x {p} {m} {} ms {}{}", ms, if ok { "ok" } else { "FAILED " }, e.unwrap_or_default());
    }
    let notes: Vec<(String,)> =
        sqlx::query_as("SELECT message FROM events WHERE level IN ('warning', 'error')").fetch_all(&db).await.unwrap();
    println!("\nwarnings: {notes:?}");
    hq.close().await;
    std::fs::remove_dir_all(dir).ok();
}
