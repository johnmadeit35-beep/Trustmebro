//! Gets FFmpeg and yt-dlp from the pages of their makers. `setup.bat` calls this on Windows.
use crate::media::Media;
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;

const FFMPEG: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";

pub async fn install(home: &Path, data: &Path) -> Result<()> {
    let have = Media::new(home, data)?;
    let (video, links) = (have.ffmpeg.is_some() && have.ffprobe.is_some(), have.ytdlp.is_some());
    if video && links {
        println!("FFmpeg and yt-dlp are here");
        return Ok(());
    }
    if !cfg!(windows) {
        bail!("install ffmpeg with the package manager of your system, and yt-dlp from https://github.com/yt-dlp/yt-dlp");
    }
    let to = home.join("tools");
    std::fs::create_dir_all(&to)?;
    let http = reqwest::Client::builder().https_only(true).user_agent("TrustMeBro").build()?;
    let text = async |url: &str| anyhow::Ok(http.get(url).send().await?.error_for_status()?.text().await?);
    if !links {
        println!("Downloading yt-dlp from github.com/yt-dlp");
        let sums = text(&format!("{YTDLP}/SHA2-256SUMS")).await?;
        let want = listed(&sums, "yt-dlp.exe").context("the list of checksums does not mention yt-dlp.exe")?;
        fetch(&http, &format!("{YTDLP}/yt-dlp.exe"), &to.join("yt-dlp.exe"), want).await?;
    }
    if !video {
        println!("Downloading FFmpeg from gyan.dev, about 100 MB");
        let zip = have.temp("zip");
        let sum = text(&format!("{FFMPEG}.sha256")).await?;
        fetch(&http, FFMPEG, &zip.0, sum.split_whitespace().next().unwrap_or("")).await?;
        let dir = have.temp("dir");
        std::fs::create_dir_all(&dir.0)?;
        // Windows has shipped this since version 10. It reads zip files too.
        let ok = std::process::Command::new("tar.exe").arg("-xf").arg(&zip.0).arg("-C").arg(&dir.0).status()?.success();
        let root = std::fs::read_dir(&dir.0)?.flatten().map(|e| e.path().join("bin")).find(|p| p.is_dir());
        let Some(bin) = root.filter(|_| ok) else { bail!("the FFmpeg download could not be unpacked") };
        for f in ["ffmpeg.exe", "ffprobe.exe"] {
            std::fs::copy(bin.join(f), to.join(f)).with_context(|| format!("{f} could not be copied"))?;
        }
        std::fs::remove_dir_all(&dir.0).ok();
    }
    println!("FFmpeg and yt-dlp are ready in {}", to.display());
    Ok(())
}

/// The checksum of one file from a list with a checksum and a name on every line.
fn listed<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    sums.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|l| l.1.trim().trim_start_matches('*') == file).map(|l| l.0)
}

/// Saves a file only when its content is what the maker published.
async fn fetch(http: &reqwest::Client, url: &str, to: &Path, want: &str) -> Result<()> {
    let part = to.with_extension("part");
    let mut r = http.get(url).send().await?.error_for_status()?;
    let (mut f, mut h) = (std::fs::File::create(&part)?, Sha256::new());
    while let Some(b) = r.chunk().await? {
        h.update(&b);
        f.write_all(&b)?;
    }
    drop(f);
    if !crate::net::hex(&h.finalize()).eq_ignore_ascii_case(want) {
        std::fs::remove_file(&part).ok();
        bail!("the download of {url} does not match its published checksum, so it was thrown away");
    }
    Ok(std::fs::rename(part, to)?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_right_checksum() {
        let sums = "aa11  yt-dlp\nbb22  yt-dlp.exe\ncc33 *yt-dlp_x86.exe\n";
        assert_eq!(super::listed(sums, "yt-dlp.exe"), Some("bb22"));
        assert_eq!(super::listed(sums, "yt-dlp_x86.exe"), Some("cc33"));
        assert_eq!(super::listed(sums, "ffmpeg.exe"), None);
    }
}
