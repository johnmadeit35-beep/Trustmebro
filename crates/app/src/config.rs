//! Where things live and what the environment says. Everything else is changed in the dashboard.
use anyhow::{Context, Result};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Config {
    /// Holds `.env`, `data` and `tools`.
    pub home: PathBuf,
    pub data: PathBuf,
    pub host: IpAddr,
    pub port: u16,
    /// Another address for the Telegram API: a self-hosted server, or a fake one in tests.
    pub telegram_api: Option<String>,
    /// Extra host names the dashboard may be opened under, for example behind a reverse proxy.
    pub allowed_hosts: Vec<String>,
    /// Visitors come through a reverse proxy that passes their address on as `X-Real-IP`.
    pub behind_proxy: bool,
    /// An address Wikimedia may write to, if the owner wants to give one.
    pub contact: String,
    /// Lets sources reach private addresses. Only integration tests set this; there is no setting for it.
    pub allow_private: bool,
    pub open_browser: bool,
}

pub fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Names of variables that hold credentials. Child processes never see them.
pub const SECRET_VARS: [&str; 9] = [
    "TELEGRAM_BOT_TOKEN",
    "QWEN_API_KEY",
    "GEMINI_API_KEY",
    "GROQ_API_KEY",
    "OPENROUTER_API_KEY",
    "MISTRAL_API_KEY",
    "PIXABAY_API_KEY",
    "GIPHY_API_KEY",
    "TMB_SETUP_CODE",
];

impl Config {
    pub fn load() -> Result<Config> {
        let home = home();
        dotenvy::from_path(home.join(".env")).ok();
        let host = var("TMB_HOST").unwrap_or_else(|| "127.0.0.1".into());
        Ok(Config {
            data: var("TMB_DATA").map(PathBuf::from).unwrap_or_else(|| home.join("data")),
            home,
            host: host.parse().with_context(|| format!("TMB_HOST must be an IP address, got \"{host}\""))?,
            port: match var("TMB_PORT") {
                Some(p) => p.parse().context("TMB_PORT must be a number between 1 and 65535")?,
                None => 3000,
            },
            telegram_api: var("TELEGRAM_API_URL"),
            allowed_hosts: var("TMB_ALLOWED_HOSTS")
                .map(|v| v.split(',').map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty()).collect())
                .unwrap_or_default(),
            behind_proxy: var("TMB_BEHIND_PROXY").is_some_and(|v| v == "1" || v == "true"),
            contact: var("TMB_CONTACT")
                .unwrap_or_default()
                .chars()
                .filter(|c| c.is_ascii_graphic() && !"();".contains(*c))
                .take(100)
                .collect(),
            allow_private: false,
            open_browser: false,
        })
    }

    pub fn url(&self) -> String {
        format!("http://localhost:{}", self.port)
    }
}

/// The folder with `.env` or `data` wins: first the current one, then the one the program sits in.
fn home() -> PathBuf {
    if let Some(h) = var("TMB_HOME") {
        return h.into();
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let known = |p: &PathBuf| p.join(".env").exists() || p.join("data").is_dir();
    [Some(cwd.clone()), exe.clone()]
        .into_iter()
        .flatten()
        .find(known)
        .unwrap_or_else(|| exe.filter(|e| !e.components().any(|c| c.as_os_str() == "target")).unwrap_or(cwd))
}
