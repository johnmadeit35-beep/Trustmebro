//! The program: starts the bot and its dashboard, and a few commands for the console.
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tmb_app::app::App;
use tmb_app::config::{Config, SECRET_VARS, var};
use tmb_app::events::Level;
use tmb_app::world::TelegramCfg;
use tmb_app::{api, auth, backup, helpers, media, sys, ui};
use tmb_brain::db;
use tmb_brain::secrets::{Vault, redact};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::prelude::*;

const HELP: &str = "TrustMeBro, an autonomous Telegram entertainment bot

  TrustMeBro                    start the bot and open the dashboard in a browser
  TrustMeBro run                start without opening a browser
  TrustMeBro stop               stop the running program
  TrustMeBro check              look for problems in the setup
  TrustMeBro check --online     also ask Telegram and the AI providers
  TrustMeBro backup             copy the databases to data/backups
  TrustMeBro backups            list the copies
  TrustMeBro restore <name>     put a copy back in place
  TrustMeBro tools              download FFmpeg and yt-dlp (Windows)
  TrustMeBro migrate            bring the databases up to date
  TrustMeBro reset-password     choose a new dashboard password
  TrustMeBro version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(4 << 20)
        .build()
        .expect("the async runtime could not start");
    let r = rt.block_on(command(&args));
    // Do not wait for a download that ignores being cancelled.
    rt.shutdown_timeout(Duration::from_secs(5));
    if let Err(e) = r {
        eprintln!("\n{}", redact(&format!("Error: {e:#}")));
        if cfg!(windows) && args.is_empty() {
            // The window of a double click would be gone before anybody could read this.
            eprintln!("\nPress Enter to close this window");
            std::io::stdin().read_line(&mut String::new()).ok();
        }
        std::process::exit(1);
    }
}

async fn command(args: &[String]) -> Result<()> {
    let mut cfg = Config::load()?;
    match args.first().map(String::as_str) {
        None | Some("run" | "--open") => {
            // Without any word it was most likely opened with a double click.
            cfg.open_browser = args.is_empty() || args.iter().any(|a| a == "--open");
            run(cfg).await
        }
        Some("stop") => stop(&cfg).await,
        Some("check") => check(&cfg, args.iter().any(|a| a == "--online")).await,
        Some("backup") => {
            let b = backup::create(&cfg.data).await?;
            println!("Backup {} is ready ({:.1} MB)", b.name, b.size as f64 / 1048576.0);
            Ok(())
        }
        Some("backups") => {
            for b in backup::list(&cfg.data) {
                println!("{}  {:.1} MB", b.name, b.size as f64 / 1048576.0);
            }
            Ok(())
        }
        Some("restore") => {
            idle(&cfg.data)?;
            let name = args.get(1).context("which one? See: TrustMeBro backups")?;
            let undo = backup::restore(&cfg.data, name).await?;
            println!("Restored {name}. The state from before is saved as {}", undo.name);
            Ok(())
        }
        Some("tools") => helpers::install(&cfg.home, &cfg.data).await,
        Some("migrate") => {
            idle(&cfg.data)?;
            for d in ["app", "production", "demo", "simulation"] {
                let f = cfg.data.join(format!("{d}.db"));
                if f.is_file() {
                    db::open(&f).await.with_context(|| format!("{d}.db could not be brought up to date"))?.close().await;
                    println!("{d}.db is up to date");
                }
            }
            Ok(())
        }
        Some("reset-password") => {
            idle(&cfg.data)?;
            let db = db::open(&cfg.data.join("app.db")).await?;
            let a = auth::Auth::new(db.clone());
            print!("New dashboard password (at least 10 characters, visible while you type): ");
            std::io::stdout().flush()?;
            let mut p = String::new();
            std::io::stdin().read_line(&mut p)?;
            a.set_password(p.trim_end_matches(['\r', '\n'])).await?;
            a.end(None, 0).await?;
            db.close().await;
            println!("Done. Everybody was signed out");
            Ok(())
        }
        Some("version" | "--version" | "-V") => {
            println!("TrustMeBro {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("help" | "--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        Some(x) => bail!("unknown command {x}\n\n{HELP}"),
    }
}

/// Commands that replace files need the program to be off.
fn idle(data: &Path) -> Result<()> {
    std::fs::create_dir_all(data)?;
    let f = std::fs::File::create(data.join("lock"))?;
    if f.try_lock().is_err() {
        bail!("TrustMeBro is running. Stop it first with: TrustMeBro stop");
    }
    Ok(())
}

/// Last line of defence: whatever a library writes to the log, credentials are cut out of it.
#[derive(Clone)]
struct Clean<W>(W);
struct CleanLine<W: Write>(W);
impl<W: Write> Write for CleanLine<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        match std::str::from_utf8(b) {
            Ok(s) => self.0.write_all(redact(s).as_bytes())?,
            Err(_) => self.0.write_all(b"(unreadable line)\n")?,
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}
impl<'a, W: MakeWriter<'a>> MakeWriter<'a> for Clean<W> {
    type Writer = CleanLine<W::Writer>;
    fn make_writer(&'a self) -> Self::Writer {
        CleanLine(self.0.make_writer())
    }
}

fn logging(data: &Path) -> Result<tracing_appender::non_blocking::WorkerGuard> {
    let dir = data.join("logs");
    std::fs::create_dir_all(&dir)?;
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("trustmebro")
        .filename_suffix("log")
        .max_log_files(14)
        .build(dir)?;
    let (file, guard) = tracing_appender::non_blocking(file);
    let filter = || {
        tracing_subscriber::EnvFilter::try_from_env("TMB_LOG")
            .unwrap_or_else(|_| "info,sqlx=warn,hyper=warn,teloxide=warn,teloxide_core=warn".into())
    };
    let screen = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_writer(Clean(std::io::stdout as fn() -> std::io::Stdout))
        .with_filter(filter());
    let disk = tracing_subscriber::fmt::layer().json().with_writer(Clean(file)).with_filter(filter());
    tracing_subscriber::registry().with(screen).with(disk).try_init().ok();
    Ok(guard)
}

async fn run(cfg: Config) -> Result<()> {
    std::fs::create_dir_all(&cfg.data).with_context(|| format!("cannot create {}", cfg.data.display()))?;
    let _log = logging(&cfg.data)?;
    if idle(&cfg.data).is_err() {
        println!("TrustMeBro is already running. The dashboard is at {}", cfg.url());
        if cfg.open_browser {
            open(&cfg.url());
        }
        return Ok(());
    }
    let mut first = true;
    loop {
        let mut news = None;
        let wish = cfg.data.join("restore");
        if let Ok(name) = std::fs::read_to_string(&wish) {
            std::fs::remove_file(&wish).ok();
            match backup::restore(&cfg.data, name.trim()).await {
                Ok(undo) => {
                    news =
                        Some((Level::Success, format!("Backup {} is back. The state from before is saved as {}", name.trim(), undo.name)))
                }
                Err(e) => news = Some((Level::Error, format!("The backup could not be restored: {e:#}"))),
            }
        }
        // Claim the port first. Starting the bot and then failing here would be confusing.
        let at = SocketAddr::new(cfg.host, cfg.port);
        let listener = bind(at)
            .await
            .with_context(|| format!("port {} is already used by another program. Close it, or set another TMB_PORT in .env", cfg.port))?;
        let app = App::boot(cfg.clone()).await?;
        if let Some((level, text)) = news {
            app.core.hub.app(level, "SYSTEM", text).await;
        }
        let note = cfg.data.join("run.json");
        private(&note, &json!({"pid": std::process::id(), "url": format!("http://{}", SocketAddr::new(if cfg.host.is_unspecified() { [127, 0, 0, 1].into() } else { cfg.host }, cfg.port)), "key": app.run_key}).to_string())?;
        greet(&cfg, &app).await?;
        if first && cfg.open_browser {
            open(&cfg.url());
        }
        first = false;
        let quit = app.quit.clone();
        tokio::spawn({
            let quit = quit.clone();
            async move {
                asked_to_stop().await;
                quit.cancel();
            }
        });
        let service = api::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
        let server = tokio::spawn({
            let quit = quit.clone();
            async move { axum::serve(listener, service).with_graceful_shutdown(async move { quit.cancelled().await }).await }
        });
        quit.cancelled().await;
        println!("Stopping…");
        std::fs::remove_file(&note).ok();
        app.close().await;
        // Open downloads get a moment, then they are cut off.
        tokio::time::timeout(Duration::from_secs(3), server).await.ok();
        if !app.again.load(Ordering::Relaxed) {
            println!("Goodbye");
            return Ok(());
        }
    }
}

async fn bind(at: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    // After an internal restart the old socket may need a moment.
    for _ in 0..10 {
        match tokio::net::TcpListener::bind(at).await {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => tokio::time::sleep(Duration::from_millis(300)).await,
            r => return r,
        }
    }
    tokio::net::TcpListener::bind(at).await
}

/// Writes a file that other users of this computer cannot read.
fn private(p: &Path, text: &str) -> Result<()> {
    std::fs::remove_file(p).ok();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(p)?.write_all(text.as_bytes())?;
    Ok(())
}

async fn greet(cfg: &Config, app: &App) -> Result<()> {
    let w = app.world();
    println!("\n  TrustMeBro {}\n  Dashboard  {}\n  Mode       {}", env!("CARGO_PKG_VERSION"), cfg.url(), w.mode.name());
    if app.auth.needs_setup().await? {
        println!("  Setup      open the dashboard and choose a password. From another device you also need this code: {}", app.auth.code);
    }
    if !cfg.host.is_loopback() {
        println!("  Network    other devices can reach the dashboard. Put it behind HTTPS before you open it to the internet");
    }
    if !ui::ready() {
        println!("  Warning    the dashboard is missing from this build. Run setup.bat");
    }
    for (name, there) in [("FFmpeg", app.core.media.ffmpeg.is_some()), ("yt-dlp", app.core.media.ytdlp.is_some())] {
        if !there {
            println!("  Warning    {name} was not found. Run setup.bat to install it");
        }
    }
    println!("  Stop       press Ctrl+C, or run stop.bat\n");
    Ok(())
}

async fn asked_to_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut t) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = t.recv() => {}
            }
            return;
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        if let (Ok(mut close), Ok(mut down)) = (windows::ctrl_close(), windows::ctrl_shutdown()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = close.recv() => {}
                _ = down.recv() => {}
            }
            return;
        }
    }
    tokio::signal::ctrl_c().await.ok();
}

fn open(url: &str) {
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if r.is_err() {
        println!("Open {url} in your browser");
    }
}

async fn stop(cfg: &Config) -> Result<()> {
    let note = cfg.data.join("run.json");
    let Ok(raw) = std::fs::read_to_string(&note) else {
        println!("TrustMeBro is not running");
        return Ok(());
    };
    let v: Value = serde_json::from_str(&raw)?;
    let sent = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()?
        .post(format!("{}/api/stop", v["url"].as_str().unwrap_or("")))
        .header("x-run-key", v["key"].as_str().unwrap_or(""))
        .send()
        .await;
    if sent.is_err() {
        // Nobody answers. The file is a leftover from a crash.
        std::fs::remove_file(&note).ok();
        println!("TrustMeBro is not running");
        return Ok(());
    }
    for _ in 0..60 {
        if idle(&cfg.data).is_ok() {
            println!("TrustMeBro has stopped");
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    bail!("it did not stop within 30 seconds")
}

async fn check(cfg: &Config, online: bool) -> Result<()> {
    let mut bad = 0;
    let mut say = |ok: Option<bool>, what: &str, detail: String| {
        bad += (ok == Some(false)) as i32;
        println!(
            "{} {what:<22} {}",
            match ok {
                Some(true) => " ok ",
                Some(false) => "FAIL",
                None => "note",
            },
            redact(&detail)
        );
    };
    say(Some(true), "Folder", cfg.home.display().to_string());
    say(Some(ui::ready()), "Dashboard", if ui::ready() { "built in".into() } else { "missing from this build, run setup.bat".into() });
    let m = media::Media::new(&cfg.home, &cfg.data)?;
    for (n, p, why) in [
        ("FFmpeg", &m.ffmpeg, "needed for videos and GIFs"),
        ("FFprobe", &m.ffprobe, "needed for videos and GIFs"),
        ("yt-dlp", &m.ytdlp, "needed for TikTok and Instagram links"),
    ] {
        say(
            p.is_some().then_some(true),
            n,
            p.as_ref().map_or(format!("not found, {why}. setup.bat installs it"), |p| p.display().to_string()),
        );
    }
    let (free, total) = sys::disk(&cfg.data);
    say(Some(free > sys::reserve(total)), "Free space", format!("{} MB", free >> 20));
    for v in SECRET_VARS {
        if let Some(x) = var(v) {
            say(Some(true), v, format!("set in .env ({})", tmb_brain::secrets::mask(&x)));
        }
    }
    let running = idle(&cfg.data).is_err();
    say(None, "Program", if running { "running".into() } else { "not running".into() });
    if !running {
        let free = tokio::net::TcpListener::bind(SocketAddr::new(cfg.host, cfg.port)).await.is_ok();
        say(
            Some(free),
            "Port",
            if free { format!("{} is free", cfg.port) } else { format!("{} is used by another program, set TMB_PORT in .env", cfg.port) },
        );
    }
    for d in ["app", "production", "demo", "simulation"] {
        let f = cfg.data.join(format!("{d}.db"));
        if !f.is_file() {
            continue;
        }
        let r = async {
            let db = db::open(&f).await?;
            let r: String = sqlx::query_scalar("PRAGMA quick_check").fetch_one(&db).await?;
            db.close().await;
            anyhow::Ok(r)
        }
        .await;
        say(Some(matches!(&r, Ok(s) if s == "ok")), &format!("{d}.db"), r.unwrap_or_else(|e| format!("{e:#}")));
    }
    let (mut token, mut asked) = (var("TELEGRAM_BOT_TOKEN"), 0);
    if cfg.data.join("app.db").is_file() {
        let db = db::open(&cfg.data.join("app.db")).await?;
        let t: TelegramCfg = db::get(&db, "telegram").await?;
        let vault = Vault::open(&cfg.data.join("secret.key"))?;
        token = t.unseal(&vault)?.or(token);
        let ai = tmb_brain::providers::Providers::new(db.clone(), vault)?;
        for p in ai.list().await? {
            asked += 1;
            if online {
                let r = ai.discover(p.id).await;
                say(Some(r.is_ok()), &p.label, r.map_or_else(|e| format!("{e:#}"), |m| format!("{} models", m.len())));
            }
        }
        db.close().await;
    }
    match token {
        Some(t) if online => {
            let r = tmb_app::link::Tg::new(&t, cfg.telegram_api.as_deref())?.hello().await;
            say(Some(r.is_ok()), "Telegram", r.map_or_else(|e| e.to_string(), |m| format!("@{} answers", m.username())));
        }
        Some(_) => say(Some(true), "Telegram", "a bot token is set".into()),
        None => say(
            None,
            "Telegram",
            "no bot token yet, demo mode works without one. Get it from @BotFather and enter it under Settings".into(),
        ),
    }
    if asked == 0 && !["QWEN", "GEMINI", "GROQ", "OPENROUTER", "MISTRAL"].iter().any(|v| var(&format!("{v}_API_KEY")).is_some()) {
        say(None, "AI", "no provider yet, so the bot answers from its scripted lines. Add a free one under AI Providers".into());
    }
    if bad > 0 {
        bail!("{bad} problem(s) found");
    }
    println!("\nEverything looks fine");
    Ok(())
}
