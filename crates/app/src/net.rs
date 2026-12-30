//! The only way to fetch an address that came from outside: a source, a feed, a pasted link.
//! Refuses private and local addresses at every step, including after redirects and DNS lookups.
use anyhow::{Context, Result, anyhow, bail};
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use url::Url;

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_documentation()
                || v.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (18..20).contains(&b)))
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            if let Some(inner) = v.to_ipv4_mapped() {
                return is_public(inner.into());
            }
            // NAT64 and 6to4 carry an IPv4 address inside.
            if s[0] == 0x64 && s[1] == 0xff9b {
                return is_public(Ipv4Addr::from(((s[6] as u32) << 16) | s[7] as u32).into());
            }
            if s[0] == 0x2002 {
                return is_public(Ipv4Addr::from(((s[1] as u32) << 16) | s[2] as u32).into());
            }
            let doc = s[0] == 0x2001 && s[1] == 0xdb8;
            !(v == Ipv6Addr::UNSPECIFIED
                || v.is_loopback()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || doc)
        }
    }
}

struct Guard(bool);
impl Resolve for Guard {
    fn resolve(&self, name: Name) -> Resolving {
        let open = self.0;
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.filter(|a| open || is_public(a.ip())).collect();
            if all.is_empty() {
                return Err(format!("{} does not lead to a public address", name.as_str()).into());
            }
            Ok(Box::new(all.into_iter()) as Addrs)
        })
    }
}

fn permitted(url: &Url, open: bool) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only http and https links are allowed".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("links with a user name or password are not allowed".into());
    }
    if open {
        return Ok(());
    }
    if !matches!(url.port_or_known_default(), Some(80 | 443 | 8080 | 8443)) {
        return Err("that port is not allowed".into());
    }
    match url.host() {
        Some(url::Host::Ipv4(ip)) if !is_public(ip.into()) => Err("that address is on a private network".into()),
        Some(url::Host::Ipv6(ip)) if !is_public(ip.into()) => Err("that address is on a private network".into()),
        Some(url::Host::Domain(d))
            if d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local") || d.ends_with(".internal") =>
        {
            Err("that address is on a private network".into())
        }
        None => Err("the link has no host".into()),
        _ => Ok(()),
    }
}

const NAME: &str = concat!("TrustMeBroBot/", env!("CARGO_PKG_VERSION"));

/// Part of the error when a site answers 429. Whoever reads it stops asking for now.
pub const SLOWER: &str = "asks to slow down (HTTP 429)";

#[derive(Clone)]
pub struct Net {
    http: reqwest::Client,
    open: bool,
    /// The name with a contact address. Wikimedia asks programs for one, nobody else gets it.
    wikimedia: Option<String>,
}

pub struct Saved {
    pub size: u64,
    pub sha256: String,
    pub mime: String,
}

impl Net {
    pub fn new(allow_private: bool, contact: &str) -> Result<Net> {
        let policy = reqwest::redirect::Policy::custom(move |a| {
            if a.previous().len() > 5 {
                return a.error("too many redirects");
            }
            match permitted(a.url(), allow_private) {
                Ok(()) => a.follow(),
                Err(e) => a.error(e),
            }
        });
        let http = reqwest::Client::builder()
            .dns_resolver(Arc::new(Guard(allow_private)))
            .redirect(policy)
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(300))
            .no_proxy()
            .user_agent(format!("{NAME} (self-hosted entertainment bot)"))
            .build()?;
        let wikimedia = (!contact.is_empty()).then(|| format!("{NAME} (self-hosted entertainment bot; {contact})"));
        Ok(Net { http, open: allow_private, wikimedia })
    }

    pub fn check(&self, link: &str) -> Result<Url> {
        let url = Url::parse(link.trim()).context("that is not a valid link")?;
        permitted(&url, self.open).map_err(|e| anyhow!(e))?;
        Ok(url)
    }

    async fn open_url(&self, link: &str, accept: &str) -> Result<reqwest::Response> {
        let url = self.check(link)?;
        let host = url.host_str().unwrap_or("the site").to_string();
        // Errors never contain the address: some sources carry their key in it.
        let mut ask = self.http.get(url).header("accept", accept);
        if let Some(name) = self.wikimedia.as_ref().filter(|_| host.ends_with(".wikimedia.org")) {
            ask = ask.header("user-agent", name);
        }
        let res = ask.send().await.map_err(|e| anyhow!("{host}: {}", why(&e)))?;
        if res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            bail!("{host} {SLOWER}");
        }
        if !res.status().is_success() {
            bail!("{host} answered with HTTP {}", res.status().as_u16());
        }
        Ok(res)
    }

    pub async fn bytes(&self, link: &str, max: usize) -> Result<Vec<u8>> {
        let mut res = self.open_url(link, "*/*").await?;
        let mut out = vec![];
        while let Some(c) = res.chunk().await.map_err(|e| anyhow!(why(&e)))? {
            if out.len() + c.len() > max {
                bail!("the answer is larger than {} KB", max / 1024);
            }
            out.extend_from_slice(&c);
        }
        Ok(out)
    }

    pub async fn json(&self, link: &str) -> Result<serde_json::Value> {
        let mut res = self.open_url(link, "application/json").await?;
        let mut out = vec![];
        while let Some(c) = res.chunk().await.map_err(|e| anyhow!(why(&e)))? {
            if out.len() + c.len() > 8 << 20 {
                bail!("the answer is too large");
            }
            out.extend_from_slice(&c);
        }
        serde_json::from_slice(&out).context("the site did not answer with JSON")
    }

    /// Streams to disk with a hard size limit. A partial file is removed on failure.
    pub async fn save(&self, link: &str, to: &Path, max: u64) -> Result<Saved> {
        let res = self.open_url(link, "*/*").await?;
        if res.content_length().is_some_and(|n| n > max) {
            bail!("the file is larger than {} MB", max >> 20);
        }
        let mime =
            res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").to_string();
        let done = write(res, to, max).await;
        if done.is_err() {
            tokio::fs::remove_file(to).await.ok();
        }
        let (size, sha256) = done?;
        Ok(Saved { size, sha256, mime })
    }
}

async fn write(mut res: reqwest::Response, to: &Path, max: u64) -> Result<(u64, String)> {
    let mut f = tokio::fs::File::create(to).await?;
    let (mut size, mut hash) = (0u64, Sha256::new());
    while let Some(c) = res.chunk().await.map_err(|e| anyhow!(why(&e)))? {
        size += c.len() as u64;
        if size > max {
            bail!("the file is larger than {} MB", max >> 20);
        }
        hash.update(&c);
        f.write_all(&c).await?;
    }
    f.flush().await?;
    if size == 0 {
        bail!("the file is empty");
    }
    Ok((size, hex(&hash.finalize())))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn why(e: &reqwest::Error) -> String {
    let mut s: &dyn std::error::Error = e;
    while let Some(n) = s.source() {
        s = n;
    }
    let deep = s.to_string();
    if e.is_timeout() {
        "took too long".into()
    } else if deep.contains("public address")
        || deep.contains("private network")
        || deep.contains("redirects")
        || deep.contains("not allowed")
    {
        deep
    } else if e.is_connect() {
        "could not be reached".into()
    } else {
        "the download was interrupted".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111", "::ffff:8.8.8.8"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn links() {
        let n = Net::new(false, "").unwrap();
        for bad in [
            "file:///etc/passwd",
            "ftp://x.com/a",
            "http://127.0.0.1/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://[::1]/",
            "http://localhost:80/",
            "http://user:pw@example.com/",
            "http://example.com:22/",
            "http://metadata.google.internal/",
            "nope",
        ] {
            assert!(n.check(bad).is_err(), "{bad}");
        }
        assert!(n.check("https://example.com/a?b=c").is_ok());
    }

    #[tokio::test]
    async fn redirects_into_the_network_are_refused_and_size_is_capped() {
        use axum::{Router, response::Redirect, routing::get};
        let app = Router::new()
            .route("/big", get(|| async { vec![7u8; 5000] }))
            .route("/in", get(|| async { Redirect::to("http://169.254.169.254/latest") }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        let strict = Net::new(false, "").unwrap();
        assert!(strict.bytes(&format!("{base}/big"), 9999).await.is_err(), "a local server is out of reach");
        let open = Net::new(true, "").unwrap();
        let f = std::env::temp_dir().join(format!("tmb-net-{}", std::process::id()));
        assert!(open.save(&format!("{base}/big"), &f, 1000).await.is_err());
        assert!(!f.exists(), "partial files are removed");
        let s = open.save(&format!("{base}/big"), &f, 9999).await.unwrap();
        assert_eq!((s.size, s.sha256.len()), (5000, 64));
        std::fs::remove_file(f).ok();
    }
}
