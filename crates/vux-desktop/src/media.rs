//! Zero-`unsafe`, Zero-Dependency Pure-Vector Media Engine (`media.rs`).
//!
//! Architectural guarantees (DIR-01, DIR-02):
//! - `#![forbid(unsafe_code)]`, zero third-party crates.
//! - Zero raw raster textures stored in UI IR: webpage `<img>` elements and YouTube thumbnails
//!   are fetched asynchronously and vectorized via `vux_html::vectorize_raster_rgba` into
//!   analytical `VuxImageAsset` polygons!
//! - Live HTML5 `<video>` and YouTube watch playback via zero-FreeType Debian tools
//!   (`yt-dlp` + `vpxdec` YUV4MPEG2 streaming + `opusdec`/`aplay` ALSA audio), converting every
//!   decoded frame into analytical vector patches rendered directly inside `VUX Browser`.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static TMP_MEDIA_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_tmp_media_id() -> u64 {
    TMP_MEDIA_SEQ.fetch_add(1, Ordering::Relaxed)
}
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use vux_html::{VuxImageAsset, vectorize_raster_rgba};
use vux_math::OklchColor;

use crate::theme::Rgba8;

/// Pure-vector analytical polygon converted from a fetched image via `vux-html` BFOS vectorizer.
#[derive(Debug, Clone)]
pub struct VecPatch {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: Rgba8,
}

/// Pure-vector representation of a webpage `<img>` or YouTube thumbnail (zero raw bitmap storage!).
#[derive(Debug, Clone)]
pub struct VectorizedImage {
    pub src_url: String,
    pub width: u32,
    pub height: u32,
    pub patches: Vec<VecPatch>,
}

impl VectorizedImage {
    /// Converts a `vux_html::VuxImageAsset` (BFOS quadtree polygons) into fast screen-ready `VecPatch`es.
    pub fn from_vux_asset(src_url: String, asset: &VuxImageAsset) -> Self {
        let mut patches = Vec::with_capacity(asset.polygons.len());
        for poly in &asset.polygons {
            if poly.vertices.len() < 3 {
                continue;
            }
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for v in &poly.vertices {
                min_x = min_x.min(v.x);
                min_y = min_y.min(v.y);
                max_x = max_x.max(v.x);
                max_y = max_y.max(v.y);
            }
            let ok: OklchColor = poly.base_color;
            // VuxImagePolygon vertices use right-handed +Y UP world space [0, asset.height].
            // Project cleanly back to top-down screen Y [0, asset.height] so images render upright.
            let screen_y = (asset.height - max_y).max(0.0);
            patches.push(VecPatch {
                x: min_x as f32,
                y: screen_y as f32,
                w: (max_x - min_x).max(1.0) as f32,
                h: (max_y - min_y).max(1.0) as f32,
                color: Rgba8::from_oklch(ok.l, ok.c, ok.h, ok.a),
            });
        }
        Self {
            src_url,
            width: asset.width.round().max(1.0) as u32,
            height: asset.height.round().max(1.0) as u32,
            patches,
        }
    }

    /// Vectorizes an RGBA8 pixel buffer cleanly through `vux_html::vectorize_raster_rgba`!
    pub fn from_rgba8(src_url: String, rgba: &[u8], w: u32, h: u32, max_polys: usize) -> Option<Self> {
        let asset = vectorize_raster_rgba(w, h, rgba, 25.0, max_polys).ok()?;
        Some(Self::from_vux_asset(src_url, &asset))
    }
}

/// Parses a binary PPM (`P6`) byte stream into `(width, height, rgba8)` cleanly without `unsafe`.
pub fn parse_ppm_p6_to_rgba8(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.len() < 11 || &data[0..2] != b"P6" {
        return None;
    }
    let mut i = 2usize;
    let mut header_nums = [0u32; 3];
    let mut count = 0usize;

    while count < 3 && i < data.len() {
        // Skip whitespace & '#' comments
        while i < data.len() {
            if data[i] == b'#' {
                while i < data.len() && data[i] != b'\n' {
                    i += 1;
                }
            } else if data[i].is_ascii_whitespace() {
                i += 1;
            } else {
                break;
            }
        }
        let start = i;
        while i < data.len() && data[i].is_ascii_digit() {
            i += 1;
        }
        if start == i {
            return None;
        }
        let val = std::str::from_utf8(&data[start..i]).ok()?.parse::<u32>().ok()?;
        header_nums[count] = val;
        count += 1;
    }
    // Skip single whitespace byte separating maxval from binary RGB data
    if i < data.len() && data[i].is_ascii_whitespace() {
        i += 1;
    }
    let (w, h, maxval) = (header_nums[0], header_nums[1], header_nums[2]);
    if w == 0 || h == 0 || w > 1024 || h > 1024 || maxval == 0 || maxval > 255 {
        return None;
    }
    let expected_rgb = (w as usize) * (h as usize) * 3;
    if data.len().saturating_sub(i) < expected_rgb {
        return None;
    }
    let rgb = &data[i..i + expected_rgb];
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in 0..(w as usize * h as usize) {
        let p = px * 3;
        rgba.push(rgb[p]);
        rgba.push(rgb[p + 1]);
        rgba.push(rgb[p + 2]);
        rgba.push(255);
    }
    Some((w, h, rgba))
}

/// Downsamples an RGBA8 image cleanly to fit within `(max_w, max_h)` using box/nearest sampling
/// before running BFOS vectorization so images vectorize in <5 ms!
pub fn downsample_rgba8(rgba: &[u8], w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32, Vec<u8>) {
    if w == 0 || h == 0 || max_w == 0 || max_h == 0 || rgba.is_empty() {
        return (0, 0, Vec::new());
    }
    if w <= max_w && h <= max_h {
        return (w, h, rgba.to_vec());
    }
    let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    let nw = ((w as f32 * scale).round() as u32).clamp(1, max_w);
    let nh = ((h as f32 * scale).round() as u32).clamp(1, max_h);
    let mut out = vec![0u8; (nw as usize) * (nh as usize) * 4];
    for ny in 0..nh {
        let sy = ((ny as u64 * h as u64) / nh as u64).min(h as u64 - 1) as usize;
        for nx in 0..nw {
            let sx = ((nx as u64 * w as u64) / nw as u64).min(w as u64 - 1) as usize;
            let si = (sy * w as usize + sx) * 4;
            let di = (ny as usize * nw as usize + nx as usize) * 4;
            if si + 3 < rgba.len() {
                out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
            }
        }
    }
    (nw, nh, out)
}

/// Spawns an asynchronous background worker that fetches `url` (JPEG/PNG/GIF/WebP), decodes via
/// zero-FreeType tools (`djpeg`/`pngtopnm`/`dwebp`), and BFOS-vectorizes it via `vux-html`!
pub fn spawn_image_vectorizer(url: String, max_polys: usize) -> Receiver<Option<VectorizedImage>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = fetch_and_vectorize_image(&url, max_polys);
        let _ = tx.send(res);
    });
    rx
}

/// Validates media URL strictly to `http://` or `https://` with zero option injection or control chars.
pub fn validate_media_url(url: &str) -> Result<&str, &'static str> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 {
        return Err("URL empty or exceeds 4096 bytes");
    }
    if trimmed.starts_with('-') {
        return Err("leading '-' rejected (flag injection)");
    }
    if trimmed
        .bytes()
        .any(|b| b < 0x20 || b == 0x7F || b.is_ascii_whitespace())
    {
        return Err("control or whitespace character rejected");
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or("only http:// and https:// media URLs are permitted")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('-') {
        return Err("invalid media URL host");
    }
    Ok(trimmed)
}

/// Checks strictly whether the URL authority belongs to YouTube (never substring matching!).
pub fn is_youtube_host(url: &str) -> bool {
    let Ok(valid) = validate_media_url(url) else {
        return false;
    };
    let rest = valid
        .strip_prefix("https://")
        .or_else(|| valid.strip_prefix("http://"))
        .unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be"
    )
}

/// Creates a private non-existing temp file path inside `std::env::temp_dir()` using `O_EXCL`
/// (`create_new(true)`), preventing `/tmp` symlink overwrite races (CWE-377).
fn create_exclusive_tmp_path(prefix: &str, ext: &str) -> Option<std::path::PathBuf> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = next_tmp_media_id();
        let path = base.join(format!("{prefix}_{pid}_{seq}.{ext}"));
        if std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .is_ok()
        {
            return Some(path);
        }
    }
    None
}

fn fetch_and_vectorize_image(url: &str, max_polys: usize) -> Option<VectorizedImage> {
    let safe_url = validate_media_url(url).ok()?;
    #[cfg(target_os = "windows")]
    let curl_bin = "curl.exe";
    #[cfg(not(target_os = "windows"))]
    let curl_bin = "curl";

    let out = Command::new(curl_bin)
        .args([
            "-fsSL",
            "--proto",
            "=http,https",
            "--proto-redir",
            "=http,https",
            "--max-filesize",
            "8388608",
            "--max-time",
            "6",
            "-A",
            "Mozilla/5.0 (X11; Linux x86_64) VectorUX-Browser/2.2",
            "--",
            safe_url,
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 16 {
        return None;
    }
    let bytes = &out.stdout;

    // Decode to PPM using zero-FreeType Linux tools based on magic header
    let ppm: Vec<u8> = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        // JPEG -> djpeg -scale 1/4
        pipe_stdin_to_cmd("djpeg", &["-scale", "1/4"], bytes)
            .or_else(|| pipe_stdin_to_cmd("djpeg", &[], bytes))?
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        pipe_stdin_to_cmd("pngtopnm", &[], bytes)?
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        // dwebp with O_EXCL private temp file (eliminates CWE-377 symlink race)
        let tmp_path = create_exclusive_tmp_path("vux_img", "webp")?;
        let write_ok = std::fs::write(&tmp_path, bytes).is_ok();
        let dec = if write_ok {
            Command::new("dwebp")
                .arg("--")
                .arg(&tmp_path)
                .args(["-ppm", "-o", "-"])
                .output()
                .ok()
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp_path);
        dec.filter(|o| o.status.success()).map(|o| o.stdout)?
    } else if bytes.starts_with(b"GIF8") {
        pipe_stdin_to_cmd("giftopnm", &[], bytes)?
    } else if bytes.starts_with(b"P6") {
        bytes.to_vec()
    } else {
        return None;
    };

    let (w, h, rgba) = parse_ppm_p6_to_rgba8(&ppm)?;
    let (sw, sh, small) = downsample_rgba8(&rgba, w, h, 80, 56);
    VectorizedImage::from_rgba8(safe_url.to_string(), &small, sw, sh, max_polys)
}

fn pipe_stdin_to_cmd(bin: &str, args: &[&str], input: &[u8]) -> Option<Vec<u8>> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(input);
    }
    let out = child.wait_with_output().ok()?;
    if out.status.success() && !out.stdout.is_empty() {
        Some(out.stdout)
    } else {
        None
    }
}

// ============================================================================
// LIVE PURE-VECTOR STREAMING VIDEO PLAYER (YouTube VP9 WebM + HTML5 <video>)
// ============================================================================

/// One decoded & analytically vector-quantized video frame ready for 30 FPS pure-vector rendering.
#[derive(Debug, Clone)]
pub struct VectorVideoFrame {
    pub grid_w: u32,
    pub grid_h: u32,
    /// Row-major analytical vector color cells (`grid_w * grid_h`) drawn as crisp vector quads.
    pub cells: Vec<Rgba8>,
    pub frame_idx: u32,
    pub time_sec: f32,
    pub src_w: u32,
    pub src_h: u32,
    pub fps: f32,
}

enum VideoControl {
    Frame(VectorVideoFrame),
    Status(String),
    Ended,
}

/// Live asynchronous video player embedded directly inside `VUX Browser`.
pub struct LiveVideoPlayer {
    pub source_url: String,
    pub title: String,
    pub status: String,
    pub playing: bool,
    pub paused_flag: Arc<AtomicBool>,
    pub stop_flag: Arc<AtomicBool>,
    pub current_frame: Option<VectorVideoFrame>,
    rx: Option<Receiver<VideoControl>>,
}

impl std::fmt::Debug for LiveVideoPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveVideoPlayer")
            .field("source_url", &self.source_url)
            .field("playing", &self.playing)
            .field("status", &self.status)
            .finish()
    }
}

impl Clone for LiveVideoPlayer {
    fn clone(&self) -> Self {
        Self {
            source_url: self.source_url.clone(),
            title: self.title.clone(),
            status: self.status.clone(),
            playing: self.playing,
            paused_flag: Arc::clone(&self.paused_flag),
            stop_flag: Arc::clone(&self.stop_flag),
            current_frame: self.current_frame.clone(),
            rx: None,
        }
    }
}

impl Drop for LiveVideoPlayer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

impl LiveVideoPlayer {
    /// Launches background YouTube / HTML5 `.webm` stream resolution, decoding, and playback.
    pub fn start(source_url: String, title: String) -> Self {
        let paused_flag = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<VideoControl>();

        let url_bg = source_url.clone();
        let paused_bg = Arc::clone(&paused_flag);
        let stop_bg = Arc::clone(&stop_flag);

        thread::spawn(move || {
            run_video_worker(&url_bg, &paused_bg, &stop_bg, &tx);
        });

        Self {
            source_url,
            title,
            status: "Resolving video stream...".to_string(),
            playing: true,
            paused_flag,
            stop_flag,
            current_frame: None,
            rx: Some(rx),
        }
    }

    /// Creates a deterministic static-frame player (no background worker thread).
    pub fn from_static_frame_for_test(frame: VectorVideoFrame) -> Self {
        Self {
            source_url: "static://frame".to_string(),
            title: "Static Frame".to_string(),
            status: "Static".to_string(),
            playing: false,
            paused_flag: Arc::new(AtomicBool::new(true)),
            stop_flag: Arc::new(AtomicBool::new(true)),
            current_frame: Some(frame),
            rx: None,
        }
    }

    pub fn toggle_pause(&mut self) {
        self.playing = !self.playing;
        self.paused_flag.store(!self.playing, Ordering::Relaxed);
        self.status = if self.playing {
            "Playing".to_string()
        } else {
            "Paused".to_string()
        };
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.stop_flag.store(true, Ordering::Relaxed);
        self.rx = None;
        self.status = "Stopped".to_string();
    }

    /// Drains any newly decoded frames from the background worker; returns `true` if frame updated.
    pub fn poll(&mut self) -> bool {
        let Some(ref rx) = self.rx else {
            return false;
        };
        let mut updated = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                VideoControl::Frame(f) => {
                    self.status = format!(
                        "{}x{} @ {:.0}fps  |  {:.1}s  |  VectorUX Live VP9",
                        f.src_w, f.src_h, f.fps, f.time_sec
                    );
                    self.current_frame = Some(f);
                    updated = true;
                }
                VideoControl::Status(s) => {
                    self.status = s;
                    updated = true;
                }
                VideoControl::Ended => {
                    self.playing = false;
                    self.status = "Playback finished (click Replay)".to_string();
                    updated = true;
                }
            }
        }
        updated
    }
}

fn run_video_worker(
    url: &str,
    paused: &Arc<AtomicBool>,
    stop: &Arc<AtomicBool>,
    tx: &mpsc::Sender<VideoControl>,
) {
    let safe_url = match validate_media_url(url) {
        Ok(u) => u,
        Err(reason) => {
            let _ = tx.send(VideoControl::Status(format!("Blocked unsafe media URL: {reason}")));
            return;
        }
    };
    let Some(tmp_vid_path) = create_exclusive_tmp_path("vux_vid", "webm") else {
        let _ = tx.send(VideoControl::Status("Failed to allocate secure temp video file".to_string()));
        return;
    };
    let Some(tmp_aud_path) = create_exclusive_tmp_path("vux_aud", "opus") else {
        let _ = std::fs::remove_file(&tmp_vid_path);
        let _ = tx.send(VideoControl::Status("Failed to allocate secure temp audio file".to_string()));
        return;
    };
    let tmp_vid = tmp_vid_path.to_string_lossy().to_string();
    let tmp_aud = tmp_aud_path.to_string_lossy().to_string();

    let is_youtube = is_youtube_host(safe_url);
    if is_youtube {
        let _ = tx.send(VideoControl::Status("Fetching YouTube VP9 stream via yt-dlp...".to_string()));
        let ytdlp = if std::path::Path::new("/usr/local/bin/yt-dlp").exists() {
            "/usr/local/bin/yt-dlp"
        } else {
            "yt-dlp"
        };
        // Download compact 240p/144p VP9 WebM with strict `--` separator & filesize cap
        let dl = Command::new(ytdlp)
            .args([
                "--no-warnings",
                "--no-playlist",
                "--force-overwrites",
                "--max-filesize",
                "32M",
                "-f",
                "242/278/243",
                "-o",
                &tmp_vid,
                "--",
                safe_url,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output();
        match dl {
            Ok(o) if o.status.success() && std::path::Path::new(&tmp_vid).exists() => {}
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                let _ = tx.send(VideoControl::Status(format!(
                    "yt-dlp error: {}",
                    err.lines().next().unwrap_or("stream unavailable")
                )));
                let _ = std::fs::remove_file(&tmp_vid);
                let _ = std::fs::remove_file(&tmp_aud);
                return;
            }
            Err(e) => {
                let _ = tx.send(VideoControl::Status(format!("yt-dlp unavailable: {e}")));
                let _ = std::fs::remove_file(&tmp_vid);
                let _ = std::fs::remove_file(&tmp_aud);
                return;
            }
        }

        // Start background Opus audio stream directly piped (ZERO shell interpolation!)
        let url_a = safe_url.to_string();
        let stop_a = Arc::clone(stop);
        let ytdlp_s = ytdlp.to_string();
        let tmp_aud_bg = tmp_aud.clone();
        thread::spawn(move || {
            let ok = Command::new(&ytdlp_s)
                .args([
                    "--no-warnings",
                    "--no-playlist",
                    "--force-overwrites",
                    "--max-filesize",
                    "16M",
                    "-f",
                    "249/250/251",
                    "-o",
                    &tmp_aud_bg,
                    "--",
                    &url_a,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok && !stop_a.load(Ordering::Relaxed)
                && let Ok(mut dec_ch) = Command::new("opusdec")
                    .args(["--quiet", "--", &tmp_aud_bg, "-"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                && let Some(dec_stdout) = dec_ch.stdout.take()
            {
                if let Ok(mut aplay_ch) = Command::new("aplay")
                    .arg("-q")
                    .stdin(Stdio::from(dec_stdout))
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    while !stop_a.load(Ordering::Relaxed) {
                        if let Ok(Some(_)) = aplay_ch.try_wait() {
                            break;
                        }
                        thread::sleep(Duration::from_millis(120));
                    }
                    let _ = aplay_ch.kill();
                }
                let _ = dec_ch.kill();
            }
            let _ = std::fs::remove_file(&tmp_aud_bg);
        });
    } else {
        let _ = std::fs::remove_file(&tmp_aud);
        let _ = tx.send(VideoControl::Status("Downloading HTML5 WebM video...".to_string()));
        let ok = Command::new("curl")
            .args([
                "-fsSL",
                "--proto",
                "=http,https",
                "--proto-redir",
                "=http,https",
                "--max-filesize",
                "33554432",
                "--max-time",
                "15",
                "-o",
                &tmp_vid,
                "--",
                safe_url,
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            let _ = std::fs::remove_file(&tmp_vid);
            let _ = tx.send(VideoControl::Status("Failed to download HTML5 video".to_string()));
            return;
        }
    }

    if stop.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&tmp_vid);
        return;
    }

    let _ = tx.send(VideoControl::Status("Decoding VP9 frames via vpxdec (Y4M)...".to_string()));
    let mut dec: Child = match Command::new("vpxdec")
        .args(["-o", "-", "--", &tmp_vid])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.send(VideoControl::Status(format!("vpxdec error: {e}")));
            let _ = std::fs::remove_file(&tmp_vid);
            return;
        }
    };

    if let Some(stdout) = dec.stdout.take() {
        let mut reader = BufReader::new(stdout);
        let mut hdr = String::new();
        if reader.read_line(&mut hdr).is_ok() && hdr.starts_with("YUV4MPEG2") {
            let (src_w, src_h, fps) = parse_y4m_header(&hdr);
            let y_len = (src_w as usize) * (src_h as usize);
            let uv_w = (src_w as usize).div_ceil(2);
            let uv_h = (src_h as usize).div_ceil(2);
            let uv_len = uv_w * uv_h;
            let mut y_buf = vec![0u8; y_len];
            let mut u_buf = vec![128u8; uv_len];
            let mut v_buf = vec![128u8; uv_len];

            // Target crisp 128x72 analytical vector patch grid for smooth 24-30 FPS rendering
            let grid_w = 128u32.min(src_w);
            let grid_h = ((grid_w as f32 * src_h as f32 / src_w.max(1) as f32).round() as u32)
                .clamp(36, 96);
            let frame_dur = Duration::from_secs_f32(1.0 / fps.clamp(5.0, 30.0));
            let mut frame_idx = 0u32;
            let mut next_pts = Instant::now();

            loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                while paused.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(50));
                    next_pts = Instant::now();
                }
                let mut marker = String::new();
                if reader.read_line(&mut marker).unwrap_or(0) == 0 || !marker.starts_with("FRAME") {
                    break;
                }
                if reader.read_exact(&mut y_buf).is_err()
                    || reader.read_exact(&mut u_buf).is_err()
                    || reader.read_exact(&mut v_buf).is_err()
                {
                    break;
                }

                // Convert I420 YUV -> analytical vector color grid (BT.601 integer math)
                let mut cells = Vec::with_capacity((grid_w * grid_h) as usize);
                for gy in 0..grid_h {
                    let sy = ((gy as usize * src_h as usize) / grid_h as usize).min(src_h as usize - 1);
                    let uy = sy / 2;
                    for gx in 0..grid_w {
                        let sx = ((gx as usize * src_w as usize) / grid_w as usize).min(src_w as usize - 1);
                        let ux = sx / 2;
                        let yv = y_buf[sy * src_w as usize + sx] as i32;
                        let uv = u_buf[uy * uv_w + ux] as i32 - 128;
                        let vv = v_buf[uy * uv_w + ux] as i32 - 128;
                        let c = (yv - 16).max(0);
                        let r = ((298 * c + 409 * vv + 128) >> 8).clamp(0, 255) as u8;
                        let g = ((298 * c - 100 * uv - 208 * vv + 128) >> 8).clamp(0, 255) as u8;
                        let b = ((298 * c + 516 * uv + 128) >> 8).clamp(0, 255) as u8;
                        cells.push(Rgba8::new(r, g, b, 255));
                    }
                }

                let frame = VectorVideoFrame {
                    grid_w,
                    grid_h,
                    cells,
                    frame_idx,
                    time_sec: frame_idx as f32 / fps.max(1.0),
                    src_w,
                    src_h,
                    fps,
                };
                if tx.send(VideoControl::Frame(frame)).is_err() {
                    break;
                }
                frame_idx += 1;

                next_pts += frame_dur;
                let now = Instant::now();
                if next_pts > now {
                    thread::sleep(next_pts - now);
                } else {
                    next_pts = now;
                }
            }
        }
    }

    let _ = dec.kill();
    let _ = dec.wait();
    let _ = std::fs::remove_file(&tmp_vid);
    let _ = tx.send(VideoControl::Ended);
}

fn parse_y4m_header(hdr: &str) -> (u32, u32, f32) {
    let mut w = 256u32;
    let mut h = 144u32;
    let mut fps = 24.0f32;
    for tok in hdr.split_whitespace().skip(1) {
        if let Some(rest) = tok.strip_prefix('W') {
            if let Ok(v) = rest.parse::<u32>() {
                w = v.clamp(16, 1920);
            }
        } else if let Some(rest) = tok.strip_prefix('H') {
            if let Ok(v) = rest.parse::<u32>() {
                h = v.clamp(16, 1080);
            }
        } else if let Some(rest) = tok.strip_prefix('F')
            && let Some((num_s, den_s)) = rest.split_once(':')
            && let (Ok(num), Ok(den)) = (num_s.parse::<f32>(), den_s.parse::<f32>())
            && den > 0.0
            && num > 0.0
        {
            fps = (num / den).clamp(5.0, 60.0);
        }
    }
    (w, h, fps)
}
