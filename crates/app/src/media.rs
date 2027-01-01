//! Turning untrusted files into something Telegram plays inline. FFmpeg and yt-dlp only ever receive argument lists,
//! never a shell line, and only files whose first bytes were recognized here.
use crate::config::SECRET_VARS;
use anyhow::{Context, Result, anyhow, bail};
use image::{DynamicImage, GenericImageView, ImageReader, imageops::FilterType};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tmb_brain::dedupe;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Semaphore;

/// Telegram accepts 50 MB from a bot. Stay a little under.
pub const MAX_VIDEO: u64 = 48 << 20;
pub const MAX_PHOTO: u64 = 9 << 20;
/// What may be fetched or uploaded before conversion.
pub const MAX_INPUT: u64 = 200 << 20;
pub const MAX_SECONDS: f64 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sniffed {
    Jpeg,
    Png,
    Gif,
    Webp,
    Mp4,
    Webm,
    Ogg,
    Avi,
    Gzip,
    Mp3,
    Wav,
    Flac,
}
impl Sniffed {
    pub fn is_image(self) -> bool {
        matches!(self, Sniffed::Jpeg | Sniffed::Png | Sniffed::Webp)
    }
    pub fn is_clip(self) -> bool {
        matches!(self, Sniffed::Gif | Sniffed::Mp4 | Sniffed::Webm | Sniffed::Avi)
    }
    /// MP4 and WebM can be sound as well, but they count as clips.
    pub fn is_sound(self) -> bool {
        matches!(self, Sniffed::Ogg | Sniffed::Mp3 | Sniffed::Wav | Sniffed::Flac)
    }
}

/// Decides by content. Names and declared types are never trusted.
pub fn sniff(b: &[u8]) -> Option<Sniffed> {
    Some(match b {
        [0xFF, 0xD8, 0xFF, ..] => Sniffed::Jpeg,
        [0x89, b'P', b'N', b'G', ..] => Sniffed::Png,
        [b'G', b'I', b'F', b'8', ..] => Sniffed::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Sniffed::Webp,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', ..] => Sniffed::Avi,
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Sniffed::Mp4,
        [0x1A, 0x45, 0xDF, 0xA3, ..] => Sniffed::Webm,
        [b'O', b'g', b'g', b'S', ..] => Sniffed::Ogg,
        [0x1F, 0x8B, ..] => Sniffed::Gzip,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => Sniffed::Wav,
        [b'f', b'L', b'a', b'C', ..] => Sniffed::Flac,
        [b'I', b'D', b'3', ..] | [0xFF, 0xFB | 0xFA | 0xF3 | 0xF2 | 0xF1 | 0xF9, ..] => Sniffed::Mp3,
        _ => return None,
    })
}
pub async fn sniff_file(p: &Path) -> Result<Sniffed> {
    let mut head = [0u8; 16];
    let n = tokio::fs::File::open(p).await?.read(&mut head).await?;
    sniff(&head[..n]).ok_or_else(|| anyhow!("this file type is not supported"))
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Probe {
    pub width: i64,
    pub height: i64,
    pub duration: f64,
    pub video: String,
    pub audio: String,
    pub pixels: String,
    pub format: String,
    pub fps: f64,
}

/// A finished file in the library folder.
#[derive(Clone, Debug, Default)]
pub struct Ready {
    pub file: String,
    pub thumb: Option<String>,
    pub mime: &'static str,
    pub size: i64,
    pub width: i64,
    pub height: i64,
    pub duration: Option<f64>,
    pub sha256: String,
    pub phash: String,
}

#[derive(Clone)]
pub struct Media {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub ytdlp: Option<PathBuf>,
    pub tmp: PathBuf,
    /// Leaves temporary files where they are, to find out why one does not work.
    pub keep: bool,
    /// One heavy job at a time. This runs next to games on a home PC or on a tiny server.
    jobs: Arc<Semaphore>,
}

fn find(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    dirs.iter().cloned().chain(std::env::split_paths(&path)).map(|d| d.join(&file)).find(|p| p.is_file())
}

pub fn sha256(b: &[u8]) -> String {
    crate::net::hex(&Sha256::digest(b))
}

async fn sha_file(p: &Path) -> Result<String> {
    let mut f = tokio::fs::File::open(p).await?;
    let (mut h, mut buf) = (Sha256::new(), vec![0u8; 1 << 16]);
    loop {
        match f.read(&mut buf).await? {
            0 => return Ok(crate::net::hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

pub fn unique(ext: &str) -> String {
    format!("{:016x}{:08x}.{ext}", rand::random::<u64>(), rand::random::<u32>())
}

/// Decodes with limits, so a tiny file cannot unpack into gigabytes.
pub fn decode(b: &[u8]) -> Result<DynamicImage> {
    let mut r = ImageReader::new(Cursor::new(b)).with_guessed_format()?;
    let mut l = image::Limits::default();
    (l.max_image_width, l.max_image_height, l.max_alloc) = (Some(10_000), Some(10_000), Some(256 << 20));
    r.limits(l);
    r.decode().context("this picture is damaged or not supported")
}

pub fn jpeg(img: &DynamicImage, max_side: u32, quality: u8) -> Result<Vec<u8>> {
    let img = if img.width().max(img.height()) > max_side { img.resize(max_side, max_side, FilterType::Triangle) } else { img.clone() };
    // Transparent pixels would turn black.
    let rgba = img.to_rgba8();
    let mut flat = image::RgbImage::new(rgba.width(), rgba.height());
    for (o, p) in flat.pixels_mut().zip(rgba.pixels()) {
        let a = p[3] as u32;
        *o = image::Rgb([0, 1, 2].map(|i| ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8));
    }
    let mut out = vec![];
    flat.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality))?;
    Ok(out)
}

/// Leaves out frames that look like the one before, so a clip that stands still costs one look and not eight.
pub fn distinct(frames: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut last: Option<u64> = None;
    let new = |f: &Vec<u8>| {
        let Ok(img) = decode(f) else { return false };
        let h = dedupe::phash(&img);
        let other = last.is_none_or(|l| (l ^ h).count_ones() > 2);
        if other {
            last = Some(h);
        }
        other
    };
    frames.into_iter().filter(new).collect()
}

impl Media {
    pub fn new(home: &Path, data: &Path) -> Result<Media> {
        let mut dirs = vec![home.join("tools")];
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            dirs.push(d.join("tools"));
        }
        let tmp = data.join("tmp");
        std::fs::create_dir_all(&tmp)?;
        Ok(Media {
            ffmpeg: find("ffmpeg", &dirs),
            ffprobe: find("ffprobe", &dirs),
            ytdlp: find("yt-dlp", &dirs),
            tmp,
            keep: false,
            jobs: Arc::new(Semaphore::new(1)),
        })
    }

    pub fn temp(&self, ext: &str) -> Temp {
        Temp(self.tmp.join(unique(ext)), self.keep)
    }

    /// Runs a helper program at low priority with a time limit, without our credentials in its environment.
    async fn run(&self, exe: &Option<PathBuf>, name: &str, args: &[&std::ffi::OsStr], limit: Duration) -> Result<Vec<u8>> {
        let exe = exe.as_ref().ok_or_else(|| anyhow!("{name} was not found. Run setup.bat, or put it in the tools folder"))?;
        let mut c = Command::new(exe);
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).current_dir(&self.tmp);
        for v in SECRET_VARS {
            c.env_remove(v);
        }
        #[cfg(windows)]
        c.creation_flags(0x0800_0000 | 0x0000_4000); // no console window, below normal priority
        let mut child = c.spawn().with_context(|| format!("{name} could not be started"))?;
        let (mut out, mut err) = (child.stdout.take().context("no output")?, child.stderr.take().context("no output")?);
        let work = async {
            let (mut o, mut e) = (vec![], vec![]);
            // Reading both at once: a full pipe would block the program forever.
            let mut capped = (&mut out).take(16 << 20);
            let (a, b) = tokio::join!(capped.read_to_end(&mut o), async {
                let r = (&mut err).take(1 << 20).read_to_end(&mut e).await;
                tokio::io::copy(&mut err, &mut tokio::io::sink()).await.ok();
                r
            });
            a?;
            b?;
            let status = child.wait().await?;
            Ok::<_, anyhow::Error>((status, o, e))
        };
        let (status, o, e) = tokio::time::timeout(limit, work).await.map_err(|_| anyhow!("{name} took too long and was stopped"))??;
        if !status.success() {
            let e = String::from_utf8_lossy(&e);
            let last = e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("unknown error");
            tracing::debug!("{name}: {e}");
            bail!("{name}: {}", last.replace(&*self.tmp.to_string_lossy(), "").chars().take(200).collect::<String>());
        }
        Ok(o)
    }

    /// The last argument is the output.
    async fn ff(&self, args: &[&str], limit: u64) -> Result<Vec<u8>> {
        // A hosting server shows all cores of a large machine. One thread for each needs more memory than a small plan has.
        let n = std::thread::available_parallelism().map_or(1, |n| n.get().min(4)).to_string();
        let (to, args) = args.split_last().context("no output given")?;
        let mut a = vec!["-hide_banner", "-nostdin", "-loglevel", "error", "-y", "-filter_threads", &n, "-threads", &n];
        a.extend(args);
        a.extend(["-threads", &n, to]);
        let a: Vec<&std::ffi::OsStr> = a.iter().map(std::ffi::OsStr::new).collect();
        self.run(&self.ffmpeg, "FFmpeg", &a, Duration::from_secs(limit)).await
    }

    pub async fn probe(&self, p: &Path) -> Result<Probe> {
        let args: [&std::ffi::OsStr; 9] = [
            "-v".as_ref(),
            "error".as_ref(),
            // A crafted playlist inside a file must not make FFmpeg open other files or addresses.
            "-protocol_whitelist".as_ref(),
            "file".as_ref(),
            "-of".as_ref(),
            "json".as_ref(),
            "-show_format".as_ref(),
            "-show_streams".as_ref(),
            p.as_os_str(),
        ];
        let v: Value = serde_json::from_slice(&self.run(&self.ffprobe, "ffprobe", &args, Duration::from_secs(30)).await?)?;
        let streams = v["streams"].as_array().cloned().unwrap_or_default();
        let of = |t: &str| streams.iter().find(|s| s["codec_type"] == t).cloned().unwrap_or_default();
        let (vs, au) = (of("video"), of("audio"));
        let text = |x: &Value| x.as_str().unwrap_or("").to_string();
        let secs = |x: &Value| x.as_str().and_then(|s| s.parse::<f64>().ok());
        let (a, b) = vs["avg_frame_rate"].as_str().and_then(|s| s.split_once('/')).unwrap_or(("0", "1"));
        let fps = a.parse::<f64>().unwrap_or(0.0) / b.parse::<f64>().unwrap_or(1.0).max(1.0);
        Ok(Probe {
            width: vs["width"].as_i64().unwrap_or(0),
            height: vs["height"].as_i64().unwrap_or(0),
            duration: secs(&v["format"]["duration"]).or_else(|| secs(&vs["duration"])).unwrap_or(0.0),
            video: text(&vs["codec_name"]),
            audio: text(&au["codec_name"]),
            pixels: text(&vs["pix_fmt"]),
            format: text(&v["format"]["format_name"]),
            fps,
        })
    }

    /// Normalises any supported clip to MP4 with H264 and AAC, ready to stream, and under Telegram's size limit.
    /// `silent` drops the sound, which is how Telegram recognizes a GIF.
    pub async fn clip(&self, from: &Path, dir: &Path, silent: bool) -> Result<Ready> {
        if !sniff_file(from).await?.is_clip() {
            bail!("this is not a video or GIF");
        }
        let _job = self.jobs.acquire().await?;
        let p = self.probe(from).await.context("this video is damaged")?;
        if p.width == 0 || p.height == 0 {
            bail!("this file has no picture in it");
        }
        if p.duration > MAX_SECONDS {
            bail!("{:.0} seconds is too long, the limit is {MAX_SECONDS:.0}", p.duration);
        }
        std::fs::create_dir_all(dir)?;
        let name = unique("mp4");
        let out = dir.join(&name);
        let made = self.encode(from, &out, &p, silent).await;
        if made.is_err() {
            tokio::fs::remove_file(&out).await.ok();
        }
        made?;
        let done = self.finish(&out, &name, dir).await;
        if done.is_err() {
            tokio::fs::remove_file(&out).await.ok();
        }
        done
    }

    async fn encode(&self, from: &Path, out: &Path, p: &Probe, silent: bool) -> Result<()> {
        let (src, dst) = (from.to_string_lossy(), out.to_string_lossy());
        let size = tokio::fs::metadata(from).await?.len();
        let fine = p.video == "h264"
            && p.pixels == "yuv420p"
            && matches!(p.audio.as_str(), "" | "aac")
            && size <= MAX_VIDEO
            && p.width.max(p.height) <= 1920;
        let input = ["-protocol_whitelist", "file", "-i", &*src, "-map", "0:v:0", "-map", "0:a:0?", "-map_metadata", "-1", "-sn", "-dn"];
        if fine {
            let mut a = input.to_vec();
            a.extend(if silent { ["-an"].as_slice() } else { &[] });
            a.extend(["-c", "copy", "-movflags", "+faststart", "-f", "mp4", &*dst]);
            if self.ff(&a, 120).await.is_ok() {
                return Ok(());
            }
        }
        // Quality first. If that is too large, a bitrate computed from the length is certain to fit.
        for (side, budget) in [(1280, None), (854, Some(MAX_VIDEO)), (640, Some(MAX_VIDEO * 3 / 4))] {
            let scale = format!(
                "scale='if(gte(iw,ih),min({side},iw),-2)':'if(gte(iw,ih),-2,min({side},ih))',scale=trunc(iw/2)*2:trunc(ih/2)*2,fps='min(30,source_fps)',format=yuv420p"
            );
            let rate =
                budget.map(|b| format!("{}k", ((b * 8) as f64 / p.duration.max(1.0) / 1000.0 * 0.9 - 110.0).clamp(150.0, 6000.0) as u64));
            let mut a = input.to_vec();
            a.extend(["-vf", &scale, "-c:v", "libx264", "-preset", "veryfast", "-profile:v", "high"]);
            match &rate {
                None => a.extend(["-crf", "25", "-maxrate", "5M", "-bufsize", "10M"]),
                Some(r) => a.extend(["-b:v", r.as_str(), "-maxrate", r.as_str(), "-bufsize", r.as_str()]),
            }
            a.extend(if silent { ["-an"].as_slice() } else { &["-c:a", "aac", "-b:a", "96k", "-ac", "2"] });
            a.extend(["-t", "180", "-movflags", "+faststart", "-f", "mp4", &*dst]);
            self.ff(&a, 600).await?;
            if tokio::fs::metadata(out).await?.len() <= MAX_VIDEO {
                return Ok(());
            }
        }
        bail!("this video stays too large for Telegram even after compression")
    }

    /// Takes a short piece out of a longer film. `at` is the position from 0 to 1.
    pub async fn cut(&self, from: &Path, to: &Path, at: f64, secs: f64) -> Result<()> {
        if !sniff_file(from).await?.is_clip() {
            bail!("this is not a video");
        }
        let start = format!("{:.2}", self.probe(from).await?.duration * at.clamp(0.0, 1.0));
        let (src, dst, secs) = (from.to_string_lossy(), to.to_string_lossy(), format!("{secs:.2}"));
        let _job = self.jobs.acquire().await?;
        self.ff(
            &[
                "-protocol_whitelist",
                "file",
                "-ss",
                &start,
                "-i",
                &*src,
                "-t",
                &secs,
                "-c",
                "copy",
                "-avoid_negative_ts",
                "make_zero",
                "-f",
                "mp4",
                &*dst,
            ],
            60,
        )
        .await?;
        Ok(())
    }

    async fn finish(&self, out: &Path, name: &str, dir: &Path) -> Result<Ready> {
        let p = self.probe(out).await.context("the converted video is damaged")?;
        let frames = self.frames(out, p.duration, 5, 320).await?;
        let first = frames.first().ok_or_else(|| anyhow!("no picture could be read from this video"))?;
        let thumb = name.replace(".mp4", ".jpg");
        tokio::fs::write(dir.join(&thumb), first).await?;
        let hashes: Vec<u64> = frames.iter().filter_map(|f| decode(f).ok()).map(|i| dedupe::phash(&i)).collect();
        Ok(Ready {
            file: name.into(),
            thumb: Some(thumb),
            mime: "video/mp4",
            size: tokio::fs::metadata(out).await?.len() as i64,
            width: p.width,
            height: p.height,
            duration: Some(p.duration),
            sha256: sha_file(out).await?,
            phash: dedupe::encode(&hashes),
        })
    }

    /// Evenly spaced JPEG frames, skipping the very start and end which are often black.
    pub async fn frames(&self, p: &Path, duration: f64, n: u32, side: u32) -> Result<Vec<Vec<u8>>> {
        let (src, scale) = (p.to_string_lossy(), format!("scale='if(gte(iw,ih),min({side},iw),-2)':'if(gte(iw,ih),-2,min({side},ih))'"));
        let mut out = vec![];
        for i in 0..n {
            let at = format!("{:.3}", duration.max(0.0) * (i as f64 + 0.5) / n as f64);
            let a = [
                "-protocol_whitelist",
                "file",
                "-ss",
                &at,
                "-i",
                &*src,
                "-frames:v",
                "1",
                "-vf",
                &scale,
                "-c:v",
                "mjpeg",
                "-q:v",
                "4",
                "-f",
                "image2pipe",
                "-",
            ];
            let f = self.ff(&a, 30).await?;
            if !f.is_empty() {
                out.push(f);
            }
            if duration < 0.2 {
                break;
            }
        }
        Ok(out)
    }

    /// The sound of a file as speech services like it: WAV, one channel, 16 kHz. `None` when there is only silence.
    pub async fn sound(&self, p: &Path, seconds: u32) -> Result<Option<Vec<u8>>> {
        let (src, t) = (p.to_string_lossy(), seconds.to_string());
        let a =
            ["-protocol_whitelist", "file", "-t", &t, "-i", &*src, "-map", "0:a:0", "-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"];
        let pcm = self.ff(&a, 60).await?;
        // A tenth of a second that is louder than the hiss of a muted microphone.
        let loud = pcm.chunks(3200).any(|c| {
            let sum: f64 = c.as_chunks().0.iter().map(|b| (i16::from_le_bytes(*b) as f64).powi(2)).sum();
            (sum / (c.len() / 2).max(1) as f64).sqrt() > 100.0
        });
        if !loud {
            return Ok(None);
        }
        let n = pcm.len() as u32;
        let mut wav = Vec::with_capacity(pcm.len() + 44);
        wav.extend(b"RIFF");
        wav.extend((n + 36).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        // Header size, then: PCM, one channel, samples a second, bytes a second, bytes and bits a sample.
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].iter().flat_map(|x| x.to_le_bytes()));
        wav.extend([16_000u32, 32_000].iter().flat_map(|x| x.to_le_bytes()));
        wav.extend([2u16, 16].iter().flat_map(|x| x.to_le_bytes()));
        wav.extend(b"data");
        wav.extend(n.to_le_bytes());
        wav.extend(pcm);
        Ok(Some(wav))
    }

    /// Re-encodes a picture. That drops location data and anything hidden behind the image.
    pub async fn picture(&self, bytes: Vec<u8>, dir: &Path) -> Result<Ready> {
        let dir = dir.to_path_buf();
        tokio::task::spawn_blocking(move || {
            let img = decode(&bytes)?;
            let (w, h) = img.dimensions();
            // Telegram refuses photos that are extremely long or tiny.
            if w.max(h) > 20 * w.min(h).max(1) || w < 32 || h < 32 {
                bail!("this picture has a shape Telegram does not accept");
            }
            let full = jpeg(&img, 1920, 90)?;
            if full.len() as u64 > MAX_PHOTO {
                bail!("this picture is too large");
            }
            let (name, thumb) = (unique("jpg"), unique("jpg"));
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(&name), &full)?;
            std::fs::write(dir.join(&thumb), jpeg(&img, 320, 80)?)?;
            let k = 1920.0 / w.max(h).max(1920) as f64;
            Ok(Ready {
                file: name,
                thumb: Some(thumb),
                mime: "image/jpeg",
                size: full.len() as i64,
                width: (w as f64 * k) as i64,
                height: (h as f64 * k) as i64,
                duration: None,
                sha256: sha256(&full),
                phash: dedupe::encode(&[dedupe::phash(&img)]),
            })
        })
        .await?
    }

    /// Loads a video from a link the owner is allowed to use. Only for the listed platforms, without logins or cookies.
    pub async fn from_link(&self, link: &url::Url) -> Result<(Temp, Value)> {
        let host = link.host_str().unwrap_or("").to_lowercase();
        if !["tiktok.com", "instagram.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) || link.scheme() != "https" {
            bail!("only https links to TikTok and Instagram can be imported this way");
        }
        let _job = self.jobs.acquire().await?;
        let id = unique("dl");
        let to = self.tmp.join(format!("{id}.%(ext)s"));
        let ff = self.ffmpeg.clone().unwrap_or_default();
        let args: Vec<&std::ffi::OsStr> = vec![
            "--ignore-config".as_ref(),
            "--no-playlist".as_ref(),
            "--no-warnings".as_ref(),
            "--no-progress".as_ref(),
            "--no-cache-dir".as_ref(),
            "--no-part".as_ref(),
            "--socket-timeout".as_ref(),
            "20".as_ref(),
            "--retries".as_ref(),
            "2".as_ref(),
            "--max-filesize".as_ref(),
            "200M".as_ref(),
            "--match-filter".as_ref(),
            "!is_live & duration <=? 180".as_ref(),
            "--write-info-json".as_ref(),
            "--ffmpeg-location".as_ref(),
            ff.as_os_str(),
            "-o".as_ref(),
            to.as_os_str(),
            "--".as_ref(),
            link.as_str().as_ref(),
        ];
        let ran = self.run(&self.ytdlp, "yt-dlp", &args, Duration::from_secs(180)).await;
        let (mut file, mut info) = (None, Value::Null);
        let mut dir = tokio::fs::read_dir(&self.tmp).await?;
        while let Some(e) = dir.next_entry().await? {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.starts_with(&id) {
                continue;
            }
            if n.ends_with(".info.json") {
                info = tokio::fs::read(e.path()).await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                tokio::fs::remove_file(e.path()).await.ok();
            } else {
                file = Some(Temp(e.path(), self.keep));
            }
        }
        ran.map_err(|e| {
            let m = e.to_string().to_lowercase();
            if m.contains("login") || m.contains("log in") || m.contains("private") || m.contains("cookies") {
                anyhow!("this post needs a login or is private, so it cannot be imported")
            } else {
                e
            }
        })?;
        Ok((file.ok_or_else(|| anyhow!("nothing was downloaded. The post may be longer than 3 minutes, a photo post, or gone"))?, info))
    }

    /// Any supported static picture as a Telegram sticker: WebP, longest side exactly 512.
    pub async fn webp_sticker(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let (png, webp) = tokio::task::spawn_blocking(move || {
            let img = decode(&bytes)?;
            let img = img.resize(512, 512, FilterType::Lanczos3);
            let (mut png, mut webp) = (vec![], vec![]);
            img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
            image::DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut Cursor::new(&mut webp), image::ImageFormat::WebP)?;
            Ok::<_, anyhow::Error>((png, webp))
        })
        .await??;
        if webp.len() <= 512 << 10 {
            return Ok(webp);
        }
        let (a, b) = (self.temp("png"), self.temp("webp"));
        tokio::fs::write(&a.0, png).await?;
        self.ff(&["-i", &a.0.to_string_lossy(), "-c:v", "libwebp", "-quality", "80", &b.0.to_string_lossy()], 60).await?;
        let out = tokio::fs::read(&b.0).await?;
        if out.len() > 512 << 10 {
            bail!("this picture is too detailed for a sticker (512 KB limit)");
        }
        Ok(out)
    }

    /// A video sticker: VP9 WebM, longest side 512, at most 3 seconds, 30 fps and 256 KB, no sound.
    pub async fn webm_sticker(&self, from: &Path) -> Result<Vec<u8>> {
        let p = self.probe(from).await.context("this clip is damaged")?;
        let size = tokio::fs::metadata(from).await?.len();
        if p.video == "vp9"
            && p.audio.is_empty()
            && p.width.max(p.height) == 512
            && p.duration <= 3.05
            && p.fps <= 30.5
            && size <= 256 << 10
        {
            return Ok(tokio::fs::read(from).await?);
        }
        let _job = self.jobs.acquire().await?;
        let out = self.temp("webm");
        let vf = "scale='if(gte(iw,ih),512,-2)':'if(gte(iw,ih),-2,512)':flags=lanczos,fps='min(30,source_fps)',format=yuva420p";
        for rate in ["600k", "400k", "250k", "120k"] {
            let (src, dst) = (from.to_string_lossy(), out.0.to_string_lossy());
            let a = [
                "-protocol_whitelist",
                "file",
                "-i",
                &*src,
                "-t",
                "2.95",
                "-an",
                "-sn",
                "-map_metadata",
                "-1",
                "-vf",
                vf,
                "-c:v",
                "libvpx-vp9",
                "-b:v",
                rate,
                "-maxrate",
                rate,
                "-bufsize",
                rate,
                "-deadline",
                "good",
                "-cpu-used",
                "4",
                &*dst,
            ];
            self.ff(&a, 120).await?;
            let b = tokio::fs::read(&out.0).await?;
            if b.len() <= 256 << 10 {
                return Ok(b);
            }
        }
        bail!("this clip does not fit into a 256 KB sticker")
    }
}

/// A file that disappears when it goes out of scope, unless it is to be kept.
pub struct Temp(pub PathBuf, bool);
impl Drop for Temp {
    fn drop(&mut self) {
        if !self.1 {
            std::fs::remove_file(&self.0).ok();
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn media(name: &str) -> (Media, PathBuf) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let data = std::env::temp_dir().join(format!("tmb-media-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        // The verbatim prefix Windows adds to canonical paths confuses some programs.
        let root = PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
        (Media::new(&root, &data).unwrap(), data)
    }

    #[test]
    fn types_come_from_content() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n"), Some(Sniffed::Png));
        assert_eq!(sniff(b"\0\0\0\x18ftypmp42"), Some(Sniffed::Mp4));
        for bad in [b"#EXTM3U\n".as_slice(), b"<svg onload=x>", b"MZ\x90\0", b"<?php", b""] {
            assert_eq!(sniff(bad), None);
        }
        for (head, kind) in
            [(b"RIFF\0\0\0\0WAVE".as_slice(), Sniffed::Wav), (b"ID3\x04", Sniffed::Mp3), (b"fLaC", Sniffed::Flac), (b"OggS", Sniffed::Ogg)]
        {
            assert!(sniff(head) == Some(kind) && sniff(head).unwrap().is_sound() && !sniff(head).unwrap().is_image());
        }
    }

    #[test]
    fn a_clip_that_stands_still_needs_one_look() {
        let frame = |f: &dyn Fn(u32, u32) -> u8| {
            jpeg(&DynamicImage::ImageLuma8(image::GrayImage::from_fn(160, 120, |x, y| image::Luma([f(x, y)]))), 160, 80).unwrap()
        };
        let (a, b) = (frame(&|x, _| (x * 3 / 2) as u8), frame(&|x, y| if (x / 40 + y / 30) % 2 == 0 { 250 } else { 5 }));
        assert_eq!(distinct(vec![a.clone(), a.clone(), a.clone()]).len(), 1);
        assert_eq!(distinct(vec![a.clone(), a.clone(), b.clone(), b.clone(), a]).len(), 3);
        assert!(distinct(vec![b"broken".to_vec()]).is_empty());
    }

    #[tokio::test]
    async fn pictures_are_normalised_and_bombs_refused() {
        let (m, dir) = media("pic");
        let mut img = image::RgbaImage::new(2400, 1200);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba([(x / 10) as u8, (y / 5) as u8, 90, if x > 1200 { 0 } else { 255 }]);
        }
        let mut png = vec![];
        DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let r = m.picture(png.clone(), &dir).await.unwrap();
        assert_eq!((r.width, r.height, r.mime), (1920, 960, "image/jpeg"));
        let back = decode(&std::fs::read(dir.join(&r.file)).unwrap()).unwrap().to_rgb8();
        assert!(back.get_pixel(1900, 10)[0] > 240, "transparency becomes white");
        assert!(m.picture(b"not a picture".to_vec(), &dir).await.is_err());
        // A header that promises 60000 x 60000 pixels must fail without allocating them.
        let mut bomb = png[..33].to_vec();
        bomb[16..24].copy_from_slice(&[0, 0, 0xEA, 0x60, 0, 0, 0xEA, 0x60]);
        assert!(m.picture(bomb, &dir).await.is_err());
        let s = m.webp_sticker(png).await.unwrap();
        let s = decode(&s).unwrap();
        assert_eq!(s.dimensions(), (512, 256));
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn videos_become_streamable_mp4() {
        let (m, dir) = media("vid");
        if m.ffmpeg.is_none() {
            eprintln!("skipped: FFmpeg is not installed");
            return;
        }
        let src = dir.join("in.webm");
        // An odd size, another codec and Opus sound: everything that has to change.
        let s = src.to_string_lossy().into_owned();
        m.ff(
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=641x361:rate=50:duration=2",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=2",
                "-c:v",
                "libvpx",
                "-b:v",
                "500k",
                "-c:a",
                "libopus",
                &s,
            ],
            60,
        )
        .await
        .unwrap();
        let r = m.clip(&src, &dir, false).await.unwrap();
        let out = dir.join(&r.file);
        let p = m.probe(&out).await.unwrap();
        assert_eq!((p.video.as_str(), p.audio.as_str(), p.pixels.as_str()), ("h264", "aac", "yuv420p"));
        assert!(p.width % 2 == 0 && p.height % 2 == 0 && p.fps <= 30.5 && (p.duration - 2.0).abs() < 0.3, "{p:?}");
        let b = std::fs::read(&out).unwrap();
        let at = |n: &[u8]| b.windows(4).position(|w| w == n).unwrap();
        assert!(at(b"moov") < at(b"mdat"), "the index comes first, so playback starts at once");
        assert!(dir.join(r.thumb.unwrap()).exists());
        // The same clip converted again is recognized, although the file differs.
        let again = m.clip(&out, &dir, true).await.unwrap();
        assert!(dedupe::distance(&dedupe::decode(&r.phash), &dedupe::decode(&again.phash)).unwrap() <= 6);
        assert_eq!(m.probe(&dir.join(&again.file)).await.unwrap().audio, "");
        // Damaged input fails cleanly and leaves nothing behind.
        let broken = dir.join("broken.mp4");
        std::fs::write(&broken, &b[..200]).unwrap();
        let before = std::fs::read_dir(&dir).unwrap().count();
        assert!(m.clip(&broken, &dir, false).await.is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
        let st = m.webm_sticker(&src).await.unwrap();
        assert!(st.len() <= 256 << 10 && sniff(&st) == Some(Sniffed::Webm));
        std::fs::remove_dir_all(dir).ok();
    }
}
