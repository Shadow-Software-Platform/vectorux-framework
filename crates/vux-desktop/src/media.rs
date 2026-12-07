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

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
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

/// Returns `true` if `ip` belongs to a non-public/internal address range (SSRF protection).
pub fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_non_public_ipv4(v4),
        IpAddr::V6(v6) => is_non_public_ipv6(v6),
    }
}

fn is_non_public_ipv4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_documentation()
        || v4.is_unspecified()
        || v4.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xC0) == 64) // CGNAT 100.64.0.0/10
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // Benchmarking 198.18.0.0/15
        || o[0] >= 240 // Reserved / Class E
}

fn is_non_public_ipv6(v6: Ipv6Addr) -> bool {
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_non_public_ipv4(v4);
    }
    let seg = v6.segments();
    // Strict IANA Global Unicast allowlist: only 2000::/3 is globally routable.
    // Automatically rejects ::1, ::, ff00::/8, fc00::/7, fe80::/10, fec0::/10,
    // 64:ff9b::/96 (NAT64), ::a.b.c.d (IPv4-compatible), 100::/64 (discard), etc.
    if (seg[0] & 0xE000) != 0x2000 {
        return true;
    }
    // Reject special-purpose / tunneling prefixes inside 2000::/3 (RFC 6890):
    (seg[0] == 0x2001 && seg[1] == 0x0DB8) // Documentation 2001:db8::/32
        || (seg[0] == 0x2001 && seg[1] == 0x0000) // Teredo 2001::/32
        || (seg[0] == 0x2001 && seg[1] == 0x0002 && seg[2] == 0x0000) // Benchmarking 2001:2::/48
        || (seg[0] == 0x2001 && (seg[1] & 0xFFF0) == 0x0010) // ORCHID 2001:10::/28
        || (seg[0] == 0x2001 && (seg[1] & 0xFFF0) == 0x0020) // ORCHIDv2 2001:20::/28
        || seg[0] == 0x2002 // 6to4 2002::/16 (can embed private/loopback IPv4)
}

/// Parses and syntactically validates an HTTP(S) URL for SSRF & flag-injection safety.
/// Returns `(trimmed_url, normalized_host, port)`.
pub fn parse_http_url_host_port(url: &str) -> Result<(&str, String, u16), &'static str> {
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
    let (default_port, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (443u16, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (80u16, r)
    } else {
        return Err("only http:// and https:// URLs are permitted");
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.starts_with('-') {
        return Err("missing or invalid URL authority");
    }
    if authority.contains('@') || authority.contains('\\') {
        return Err("userinfo '@' or backslash in URL authority rejected");
    }
    let (raw_host, port) = if let Some(after_lb) = authority.strip_prefix('[') {
        let Some((ip6, tail)) = after_lb.split_once(']') else {
            return Err("malformed bracketed IPv6 host");
        };
        if ip6.parse::<Ipv6Addr>().is_err() {
            return Err("invalid bracketed IPv6 address or zone ID rejected");
        }
        let p = if tail.is_empty() {
            default_port
        } else if let Some(ps) = tail.strip_prefix(':') {
            ps.parse::<u16>().map_err(|_| "invalid port number")?
        } else {
            return Err("invalid characters after IPv6 host");
        };
        (ip6, p)
    } else if let Some((h, ps)) = authority.split_once(':') {
        let p = ps.parse::<u16>().map_err(|_| "invalid port number")?;
        (h, p)
    } else {
        (authority, default_port)
    };
    if port == 0 {
        return Err("port 0 rejected");
    }
    if raw_host.ends_with('.') {
        return Err("trailing dot in hostname rejected (DNS rebinding guard)");
    }
    let host_lc = raw_host.to_ascii_lowercase();
    if host_lc.is_empty() || host_lc.starts_with('-') {
        return Err("invalid host name");
    }
    // Block loopback/internal DNS names before resolution
    if host_lc == "localhost"
        || host_lc.ends_with(".localhost")
        || host_lc.ends_with(".local")
        || host_lc.ends_with(".internal")
        || host_lc == "ip6-localhost"
        || host_lc == "ip6-loopback"
    {
        return Err("local/internal hostname rejected (SSRF guard)");
    }
    // Literal IP check (catches IPv4/IPv6 loopback, RFC1918, metadata 169.254.169.254, ::ffff:127.0.0.1)
    if let Ok(ip) = host_lc.parse::<IpAddr>() {
        if is_non_public_ip(ip) {
            return Err("non-public IP address rejected (SSRF guard)");
        }
        return Ok((trimmed, host_lc, port));
    }
    // Reject non-canonical integer/hex/octal IPv4 obfuscations (e.g., 2130706433, 0x7f000001, 0177.0.0.1, 127.1)
    let labels: Vec<&str> = host_lc.split('.').collect();
    let looks_numeric_obfuscated = !labels.is_empty()
        && labels.iter().all(|lbl| {
            !lbl.is_empty()
                && (lbl.bytes().all(|b| b.is_ascii_digit())
                    || lbl
                        .strip_prefix("0x")
                        .is_some_and(|hex| !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit())))
        });
    if looks_numeric_obfuscated {
        return Err("non-canonical numeric IP encoding rejected (SSRF guard)");
    }
    Ok((trimmed, host_lc, port))
}

/// Resolves DNS and verifies EVERY resolved IP address is globally routable (public).
pub fn validate_ssrf_safe_url(url: &str) -> Result<(&str, String, u16, SocketAddr), &'static str> {
    let (trimmed, host, port) = parse_http_url_host_port(url)?;
    let addrs: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| "DNS resolution failed")?
        .collect();
    if addrs.is_empty() {
        return Err("DNS returned zero addresses");
    }
    for addr in &addrs {
        if is_non_public_ip(addr.ip()) {
            return Err("hostname resolved to non-public IP address (SSRF guard)");
        }
    }
    Ok((trimmed, host, port, addrs[0]))
}

/// Validates media URL strictly to `http://` or `https://` with SSRF & flag-injection guards.
pub fn validate_media_url(url: &str) -> Result<&str, &'static str> {
    parse_http_url_host_port(url).map(|(u, _, _)| u)
}

/// Checks strictly whether the URL authority belongs to YouTube (never substring matching!).
pub fn is_youtube_host(url: &str) -> bool {
    let Ok((_, host, _)) = parse_http_url_host_port(url) else {
        return false;
    };
    matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be"
    )
}

#[cfg(target_os = "windows")]
fn curl_executable() -> &'static str {
    "curl.exe"
}

#[cfg(not(target_os = "windows"))]
fn curl_executable() -> &'static str {
    "curl"
}

/// Extracts an RFC 3986 §3.1 scheme (`ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"`)
/// strictly before any `/`, `?`, or `#` delimiter.
pub(crate) fn extract_url_scheme(s: &str) -> Option<&str> {
    let colon = s.find(':')?;
    if colon == 0 {
        return None;
    }
    let prefix = &s[..colon];
    if prefix.contains(['/', '?', '#']) {
        return None;
    }
    let bytes = prefix.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    if bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        Some(prefix)
    } else {
        None
    }
}

/// O(N) RFC 3986 §5.2.4 `remove_dot_segments` applied strictly to the path component
/// (zero suffix reallocations and O(1) amortized segment rollback via `seg_starts`).
pub(crate) fn remove_dot_segments(path: &str) -> String {
    let mut inp: &str = path;
    let mut out = String::with_capacity(path.len());
    let mut seg_starts: Vec<usize> = Vec::new();
    while !inp.is_empty() {
        if let Some(rest) = inp.strip_prefix("../") {
            inp = rest;
        } else if let Some(rest) = inp.strip_prefix("./") {
            inp = rest;
        } else if inp.starts_with("/./") {
            inp = &inp[2..];
        } else if inp == "/." {
            inp = "/";
        } else if inp.starts_with("/../") {
            inp = &inp[3..];
            if let Some(prev_len) = seg_starts.pop() {
                out.truncate(prev_len);
            }
        } else if inp == "/.." {
            inp = "/";
            if let Some(prev_len) = seg_starts.pop() {
                out.truncate(prev_len);
            }
        } else if inp == "." || inp == ".." {
            inp = "";
        } else {
            let search_start = usize::from(inp.starts_with('/'));
            seg_starts.push(out.len());
            if let Some(next_slash) = inp[search_start..].find('/') {
                let split = search_start + next_slash;
                out.push_str(&inp[..split]);
                inp = &inp[split..];
            } else {
                out.push_str(inp);
                inp = "";
            }
        }
    }
    out
}

fn resolve_redirect_url(base: &str, location: &str) -> String {
    let loc = location.trim();
    if loc.is_empty() {
        return String::new();
    }
    if let Some(scheme) = extract_url_scheme(loc) {
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            let rest = &loc[scheme.len()..];
            if rest.starts_with("://") {
                return format!("{}{}", scheme.to_ascii_lowercase(), rest);
            }
        }
        return String::new();
    }
    if loc.starts_with("//") {
        let scheme = if base
            .get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        {
            "http:"
        } else {
            "https:"
        };
        return format!("{scheme}{loc}");
    }
    if let Some(scheme_end) = base.find("://") {
        let after = &base[scheme_end + 3..];
        let origin_end = after
            .find(['/', '?', '#'])
            .map(|i| scheme_end + 3 + i)
            .unwrap_or(base.len());
        let origin = &base[..origin_end];
        if loc.starts_with('?') {
            let base_no_qf = base.split(['?', '#']).next().unwrap_or(base);
            return format!("{base_no_qf}{loc}");
        }
        if loc.starts_with('#') {
            let base_no_frag = base.split('#').next().unwrap_or(base);
            return format!("{base_no_frag}{loc}");
        }
        let (loc_path, loc_suffix) = match loc.find(['?', '#']) {
            Some(idx) => (&loc[..idx], &loc[idx..]),
            None => (loc, ""),
        };
        let merged_path = if loc_path.starts_with('/') {
            remove_dot_segments(loc_path)
        } else {
            let path_part = &base[origin_end..];
            let path_clean = path_part.split(['?', '#']).next().unwrap_or(path_part);
            let dir = match path_clean.rfind('/') {
                Some(slash) => &path_clean[..=slash],
                None => "/",
            };
            remove_dot_segments(&format!("{dir}{loc_path}"))
        };
        return format!("{origin}{merged_path}{loc_suffix}");
    }
    String::new()
}

fn split_http_headers_and_body(raw: &[u8]) -> Option<(u16, Option<String>, &[u8])> {
    let mut slice = raw;
    loop {
        let sep_pos = slice.windows(4).position(|w| w == b"\r\n\r\n")?;
        let hdr_bytes = &slice[..sep_pos];
        let body = &slice[sep_pos + 4..];
        let hdr_str = std::str::from_utf8(hdr_bytes).ok()?;
        let mut lines = hdr_str.split("\r\n");
        let status_line = lines.next()?;
        let code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())?;
        // Skip intermediate 1xx informational responses (e.g., 100 Continue)
        if (100..200).contains(&code) && body.starts_with(b"HTTP/") {
            slice = body;
            continue;
        }
        let mut location = None;
        for line in lines {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("location")
            {
                location = Some(v.trim().to_string());
            }
        }
        return Some((code, location, body));
    }
}

/// Runs a child process reading stdout up to `max_stdout_bytes` (killing on overflow)
/// and draining up to 16 KiB of stderr concurrently so chunked/unbounded outputs cannot OOM.
fn run_cmd_bounded_stdout(
    cmd: &mut Command,
    max_stdout_bytes: u64,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>, bool), String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn error: {e}"))?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let err_thr = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = stderr_pipe {
            let _ = p.take(16 * 1024).read_to_end(&mut buf);
        }
        buf
    });
    let mut out_buf = Vec::new();
    let mut overflowed = false;
    if let Some(p) = stdout_pipe {
        let _ = p.take(max_stdout_bytes.saturating_add(1)).read_to_end(&mut out_buf);
        if out_buf.len() as u64 > max_stdout_bytes {
            overflowed = true;
            let _ = child.kill();
        }
    }
    let status = child.wait().map_err(|e| format!("wait error: {e}"))?;
    let err_buf = err_thr.join().unwrap_or_default();
    Ok((status, out_buf, err_buf, overflowed))
}

/// Fetches an HTTP(S) resource via curl with strict SSRF validation on EVERY hop (no blind `-L`),
/// `--resolve` IP pinning against DNS rebinding TOCTOU, `--noproxy *`, `--globoff`, and bounded size/time caps.
pub fn fetch_http_ssrf_safe(
    initial_url: &str,
    max_filesize: u64,
    max_time_secs: u64,
    user_agent: &str,
    compressed: bool,
) -> Result<(String, Vec<u8>), String> {
    let mut cur_url = initial_url.trim().to_string();
    for _hop in 0..=5 {
        let (valid_url, host, port, pinned_addr) =
            validate_ssrf_safe_url(&cur_url).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(curl_executable());
        cmd.args([
            "-sS",
            "-i",
            "--globoff",
            "--noproxy",
            "*",
            "--proto",
            "=http,https",
            "--max-filesize",
            &max_filesize.to_string(),
            "--max-time",
            &max_time_secs.to_string(),
            "-A",
            user_agent,
        ]);
        // Only pass `--resolve` for domain hostnames; literal IPs (especially IPv6 with colons)
        // connect directly to the validated literal IP without risking curl exit 49 parse failure.
        if host.parse::<IpAddr>().is_err() {
            let resolve_arg = match pinned_addr.ip() {
                IpAddr::V4(v4) => format!("{host}:{port}:{v4}"),
                IpAddr::V6(v6) => format!("{host}:{port}:[{v6}]"),
            };
            cmd.args(["--resolve", &resolve_arg]);
        }
        if compressed {
            cmd.arg("--compressed");
        }
        cmd.args(["--", valid_url]);
        let max_total = max_filesize.saturating_add(65_536);
        let (status, stdout, stderr, overflowed) =
            run_cmd_bounded_stdout(&mut cmd, max_total).map_err(|e| format!("curl error: {e}"))?;
        if overflowed {
            return Err("response exceeded bounded transfer cap".to_string());
        }
        if !status.success() {
            let err_txt = String::from_utf8_lossy(&stderr).trim().to_string();
            return Err(if err_txt.is_empty() {
                format!("HTTP fetch exited with {:?}", status.code())
            } else {
                err_txt
            });
        }
        let Some((http_status, location, body)) = split_http_headers_and_body(&stdout) else {
            return Err("malformed HTTP response from curl".to_string());
        };
        if matches!(http_status, 301 | 302 | 303 | 307 | 308) {
            let Some(loc) = location else {
                return Err(format!("HTTP {http_status} redirect missing Location header"));
            };
            cur_url = resolve_redirect_url(&cur_url, &loc);
            continue;
        }
        if !(200..300).contains(&http_status) {
            return Err(format!("HTTP error status {http_status}"));
        }
        if body.len() as u64 > max_filesize {
            return Err("response body exceeded max filesize".to_string());
        }
        return Ok((cur_url, body.to_vec()));
    }
    Err("exceeded maximum 5 HTTP redirects".to_string())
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
    let (final_url, body) = fetch_http_ssrf_safe(
        url,
        8_388_608,
        6,
        "Mozilla/5.0 (X11; Linux x86_64) VectorUX-Browser/2.2",
        false,
    )
    .ok()?;
    if body.len() < 16 {
        return None;
    }
    let bytes = &body;

    // Decode to PPM using zero-FreeType Linux tools based on magic header
    let ppm: Vec<u8> = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        // JPEG -> djpeg -scale 1/4
        pipe_stdin_to_cmd("djpeg", &["-scale", "1/4"], bytes)
            .or_else(|| pipe_stdin_to_cmd("djpeg", &[], bytes))?
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        pipe_stdin_to_cmd("pngtopnm", &[], bytes)?
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        // dwebp with O_EXCL private temp file + 32 MiB bounded output cap
        let tmp_path = create_exclusive_tmp_path("vux_img", "webp")?;
        let write_ok = std::fs::write(&tmp_path, bytes).is_ok();
        let dec = if write_ok {
            let mut c = Command::new("dwebp");
            // dwebp breaks out of option parsing at `--`, so flags MUST precede `-- <input>`!
            c.args(["-ppm", "-o", "-", "--"]).arg(&tmp_path);
            run_cmd_bounded_stdout(&mut c, 32 * 1024 * 1024)
                .ok()
                .filter(|(st, out, _, ovf)| !ovf && st.success() && !out.is_empty())
                .map(|(_, out, _, _)| out)
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp_path);
        dec?
    } else if bytes.starts_with(b"GIF8") {
        pipe_stdin_to_cmd("giftopnm", &[], bytes)?
    } else if bytes.starts_with(b"P6") {
        bytes.to_vec()
    } else {
        return None;
    };

    let (w, h, rgba) = parse_ppm_p6_to_rgba8(&ppm)?;
    let (sw, sh, small) = downsample_rgba8(&rgba, w, h, 80, 56);
    VectorizedImage::from_rgba8(final_url, &small, sw, sh, max_polys)
}

/// Concurrently writes stdin on a worker thread while reading bounded stdout (prevents OS pipe deadlock).
fn pipe_stdin_to_cmd(bin: &str, args: &[&str], input: &[u8]) -> Option<Vec<u8>> {
    const MAX_DECODED_PPM_BYTES: u64 = 32 * 1024 * 1024;
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdin_handle = child.stdin.take();
    let stdout_handle = child.stdout.take()?;

    let payload = input.to_vec();
    let writer = thread::spawn(move || {
        if let Some(mut stdin) = stdin_handle {
            let _ = stdin.write_all(&payload);
        }
    });

    let mut out_buf = Vec::new();
    let _ = stdout_handle
        .take(MAX_DECODED_PPM_BYTES)
        .read_to_end(&mut out_buf);
    let _ = writer.join();
    let status = child.wait().ok()?;
    if status.success() && !out_buf.is_empty() {
        Some(out_buf)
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
    owns_worker: bool,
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
            // Cloned snapshot does NOT own the background worker; dropping it must NOT kill playback!
            owns_worker: false,
            rx: None,
        }
    }
}

impl Drop for LiveVideoPlayer {
    fn drop(&mut self) {
        if self.owns_worker {
            self.stop_flag.store(true, Ordering::Relaxed);
        }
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
            owns_worker: true,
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
            owns_worker: false,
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
        // Download compact 240p/144p VP9 WebM with strict extractor pinning, ignore-config,
        // socket timeout, and interruptible stop-flag polling!
        let mut dl_cmd = Command::new(ytdlp);
        dl_cmd
            .args([
                "--ignore-config",
                "--ies",
                "youtube",
                "--socket-timeout",
                "10",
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
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        match dl_cmd.spawn() {
            Ok(mut dl_ch) => {
                let err_pipe = dl_ch.stderr.take();
                let err_thr = thread::spawn(move || {
                    let mut buf = Vec::new();
                    if let Some(p) = err_pipe {
                        let _ = p.take(16 * 1024).read_to_end(&mut buf);
                    }
                    buf
                });
                let deadline = Instant::now() + Duration::from_secs(45);
                let mut exit_status = None;
                let mut aborted = false;
                loop {
                    if stop.load(Ordering::Relaxed) || Instant::now() >= deadline {
                        let _ = dl_ch.kill();
                        let _ = dl_ch.wait();
                        aborted = true;
                        break;
                    }
                    match dl_ch.try_wait() {
                        Ok(Some(st)) => {
                            exit_status = Some(st);
                            break;
                        }
                        Ok(None) => thread::sleep(Duration::from_millis(40)),
                        Err(_) => {
                            let _ = dl_ch.kill();
                            let _ = dl_ch.wait();
                            break;
                        }
                    }
                }
                let err_bytes = err_thr.join().unwrap_or_default();
                let non_empty = std::fs::metadata(&tmp_vid).is_ok_and(|m| m.len() > 0);
                if aborted || !exit_status.is_some_and(|s| s.success()) || !non_empty {
                    if !aborted {
                        let err = String::from_utf8_lossy(&err_bytes);
                        let _ = tx.send(VideoControl::Status(format!(
                            "yt-dlp error: {}",
                            err.lines().next().unwrap_or("stream unavailable")
                        )));
                    }
                    let _ = std::fs::remove_file(&tmp_vid);
                    let _ = std::fs::remove_file(&tmp_aud);
                    return;
                }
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
            let mut ok = false;
            if let Ok(mut aud_dl) = Command::new(&ytdlp_s)
                .args([
                    "--ignore-config",
                    "--ies",
                    "youtube",
                    "--socket-timeout",
                    "10",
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
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let aud_deadline = Instant::now() + Duration::from_secs(45);
                loop {
                    if stop_a.load(Ordering::Relaxed) || Instant::now() >= aud_deadline {
                        let _ = aud_dl.kill();
                        let _ = aud_dl.wait();
                        break;
                    }
                    match aud_dl.try_wait() {
                        Ok(Some(st)) => {
                            ok = st.success()
                                && std::fs::metadata(&tmp_aud_bg).is_ok_and(|m| m.len() > 0);
                            break;
                        }
                        Ok(None) => thread::sleep(Duration::from_millis(40)),
                        Err(_) => {
                            let _ = aud_dl.kill();
                            let _ = aud_dl.wait();
                            break;
                        }
                    }
                }
            }
            let mut tmp_aud_ogg: Option<std::path::PathBuf> = None;
            let mut audio_for_dec: Option<String> = None;
            if ok && !stop_a.load(Ordering::Relaxed)
                && let Ok(raw_aud) = std::fs::read(&tmp_aud_bg)
            {
                if raw_aud.starts_with(b"OggS") {
                    audio_for_dec = Some(tmp_aud_bg.clone());
                } else if let Some(ogg_bytes) = remux_webm_opus_to_ogg(&raw_aud)
                    && let Some(ogg_path) = create_exclusive_tmp_path("vux_aud", "ogg")
                {
                    if std::fs::write(&ogg_path, ogg_bytes).is_ok() {
                        audio_for_dec = Some(ogg_path.to_string_lossy().to_string());
                        tmp_aud_ogg = Some(ogg_path);
                    } else {
                        let _ = std::fs::remove_file(&ogg_path);
                    }
                }
            }
            if let Some(ref dec_input) = audio_for_dec
                && !stop_a.load(Ordering::Relaxed)
                && let Ok(mut dec_ch) = Command::new("opusdec")
                    .args(["--quiet", "--", dec_input, "-"])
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
                    let _ = aplay_ch.wait();
                }
                let _ = dec_ch.kill();
                let _ = dec_ch.wait();
            }
            if let Some(ref ogg_path) = tmp_aud_ogg {
                let _ = std::fs::remove_file(ogg_path);
            }
            let _ = std::fs::remove_file(&tmp_aud_bg);
        });
    } else {
        let _ = std::fs::remove_file(&tmp_aud);
        let _ = tx.send(VideoControl::Status("Downloading HTML5 WebM video...".to_string()));
        let dl_res = fetch_http_ssrf_safe(
            safe_url,
            33_554_432,
            15,
            "Mozilla/5.0 (X11; Linux x86_64) VectorUX-Browser/2.2",
            false,
        );
        match dl_res {
            Ok((_, ref bytes)) if std::fs::write(&tmp_vid, bytes).is_ok() => {}
            Ok(_) => {
                let _ = std::fs::remove_file(&tmp_vid);
                let _ = tx.send(VideoControl::Status("Failed to save HTML5 video".to_string()));
                return;
            }
            Err(reason) => {
                let _ = std::fs::remove_file(&tmp_vid);
                let _ = tx.send(VideoControl::Status(format!("Blocked/failed HTML5 video: {reason}")));
                return;
            }
        }
    }

    if stop.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&tmp_vid);
        return;
    }

    let _ = tx.send(VideoControl::Status("Decoding VP9 frames via vpxdec (Y4M)...".to_string()));
    // vpxdec has no `--` option terminator; prefix `./` defensively if path ever starts with `-`.
    let safe_vid = if tmp_vid.starts_with('-') {
        format!("./{tmp_vid}")
    } else {
        tmp_vid.clone()
    };
    let mut dec: Child = match Command::new("vpxdec")
        .args(["-o", "-", &safe_vid])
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

/// Pure-Rust zero-dependency WebM/EBML -> Ogg Opus (RFC 3533 + RFC 7845) remuxer so
/// `yt-dlp -f 249/250/251` WebM Opus streams decode natively through `opusdec` without FFmpeg.
fn ebml_read_vint(data: &[u8], pos: usize, strip_marker: bool) -> Option<(u64, usize, bool)> {
    let first = *data.get(pos)?;
    if first == 0 {
        return None;
    }
    let lz = first.leading_zeros() as usize;
    let len = lz + 1;
    if len > 8 || pos.checked_add(len)? > data.len() {
        return None;
    }
    let mut val = if strip_marker {
        let mask = if len == 8 { 0u8 } else { (1u8 << (7 - lz)) - 1 };
        (first & mask) as u64
    } else {
        first as u64
    };
    for &b in &data[pos + 1..pos + len] {
        val = (val << 8) | (b as u64);
    }
    let is_unknown = if strip_marker {
        let all_ones = if len == 8 {
            0x00FF_FFFF_FFFF_FFFFu64
        } else {
            (1u64 << (7 * len)) - 1
        };
        val == all_ones
    } else {
        false
    };
    Some((val, len, is_unknown))
}

fn ebml_read_uint(slice: &[u8]) -> u64 {
    let mut v = 0u64;
    for &b in slice.iter().take(8) {
        v = (v << 8) | (b as u64);
    }
    v
}

fn unpack_matroska_block_frames<'a>(
    block: &'a [u8],
    expected_track: Option<u64>,
    out: &mut Vec<&'a [u8]>,
) {
    let Some((track_num, tlen, _)) = ebml_read_vint(block, 0, true) else {
        return;
    };
    if let Some(exp) = expected_track
        && track_num != exp
    {
        return;
    }
    let hdr_end = tlen + 3; // track vint + i16 timecode + u8 flags
    if hdr_end >= block.len() {
        return;
    }
    let flags = block[tlen + 2];
    let lacing = (flags >> 1) & 0x03;
    let body = &block[hdr_end..];
    match lacing {
        0 => {
            if !body.is_empty() {
                out.push(body);
            }
        }
        1 => {
            // Xiph lacing
            let Some(&cnt_m1) = body.first() else { return };
            let count = (cnt_m1 as usize) + 1;
            let mut pos = 1usize;
            let mut sizes = Vec::with_capacity(count);
            for _ in 0..count - 1 {
                let mut sz = 0usize;
                loop {
                    let Some(&b) = body.get(pos) else { return };
                    pos += 1;
                    sz = sz.saturating_add(b as usize);
                    if b < 255 {
                        break;
                    }
                }
                sizes.push(sz);
            }
            for sz in sizes {
                if pos.saturating_add(sz) > body.len() {
                    return;
                }
                out.push(&body[pos..pos + sz]);
                pos += sz;
            }
            if pos < body.len() {
                out.push(&body[pos..]);
            }
        }
        2 => {
            // Fixed-size lacing
            let Some(&cnt_m1) = body.first() else { return };
            let count = (cnt_m1 as usize) + 1;
            let data = &body[1..];
            if data.is_empty() || !data.len().is_multiple_of(count) {
                return;
            }
            let fsz = data.len() / count;
            for ch in data.chunks_exact(fsz) {
                out.push(ch);
            }
        }
        3 => {
            // EBML lacing: Matroska codes `count - 1` sizes before `count` frames;
            // when `count == 1`, zero sizes are coded and `&body[1..]` is the sole frame.
            let Some(&cnt_m1) = body.first() else { return };
            let count = (cnt_m1 as usize) + 1;
            let mut pos = 1usize;
            let mut sizes = Vec::with_capacity(count.saturating_sub(1));
            if count > 1 {
                let Some((first_sz, flen, _)) = ebml_read_vint(body, pos, true) else {
                    return;
                };
                pos += flen;
                let mut prev = first_sz as i64;
                if prev < 0 {
                    return;
                }
                sizes.push(prev as usize);
                for _ in 1..count - 1 {
                    let Some((raw_d, dlen, _)) = ebml_read_vint(body, pos, true) else {
                        return;
                    };
                    pos += dlen;
                    let bias = (1i64 << (7 * dlen - 1)) - 1;
                    prev = prev.saturating_add((raw_d as i64) - bias);
                    if prev < 0 {
                        return;
                    }
                    sizes.push(prev as usize);
                }
            }
            for sz in sizes {
                if pos.saturating_add(sz) > body.len() {
                    return;
                }
                out.push(&body[pos..pos + sz]);
                pos += sz;
            }
            if pos < body.len() {
                out.push(&body[pos..]);
            }
        }
        _ => {}
    }
}

fn opus_packet_samples_48k(pkt: &[u8]) -> u64 {
    let Some(&toc) = pkt.first() else {
        return 0;
    };
    let config = toc >> 3;
    // RFC 6716 Table 2 exact 48 kHz frame durations for all 32 configurations (0..=31):
    let frame_samples: u64 = match config {
        0 | 4 | 8 | 12 | 14 | 18 | 22 | 26 | 30 => 480,
        1 | 5 | 9 | 13 | 15 | 19 | 23 | 27 | 31 => 960,
        2 | 6 | 10 => 1920,
        3 | 7 | 11 => 2880,
        16 | 20 | 24 | 28 => 120,
        17 | 21 | 25 | 29 => 240,
        _ => 960,
    };
    let frame_count: u64 = match toc & 0x03 {
        0 => 1,
        1 | 2 => 2,
        _ => pkt.get(1).map(|&b| (b & 0x3F) as u64).unwrap_or(1).max(1),
    };
    frame_samples.saturating_mul(frame_count)
}

fn ogg_crc32(page: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in page {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn append_ogg_packet_pages(
    out: &mut Vec<u8>,
    packet: &[u8],
    bos: bool,
    eos: bool,
    granule: u64,
    serial: u32,
    seq: &mut u32,
) {
    // Emit packet across one or more Ogg pages (<= 255 lacing segments per page per RFC 3533).
    let mut offset = 0usize;
    let mut first_page = true;
    loop {
        let remaining = packet.len().saturating_sub(offset);
        let max_page_payload = 255 * 255;
        let is_final_chunk = remaining < max_page_payload;
        let chunk_len = if is_final_chunk { remaining } else { max_page_payload };
        let chunk = &packet[offset..offset + chunk_len];
        offset += chunk_len;

        let mut segs: Vec<u8> = Vec::with_capacity(chunk_len / 255 + 1);
        let mut rem = chunk_len;
        while rem >= 255 {
            segs.push(255);
            rem -= 255;
        }
        if is_final_chunk {
            segs.push(rem as u8);
        }

        let mut hdr_type = 0u8;
        if !first_page {
            hdr_type |= 0x01; // continuation
        }
        if bos && first_page {
            hdr_type |= 0x02;
        }
        if eos && is_final_chunk {
            hdr_type |= 0x04;
        }
        let page_granule = if is_final_chunk { granule } else { u64::MAX };

        let page_start = out.len();
        out.extend_from_slice(b"OggS");
        out.push(0); // stream_structure_version
        out.push(hdr_type);
        out.extend_from_slice(&page_granule.to_le_bytes());
        out.extend_from_slice(&serial.to_le_bytes());
        out.extend_from_slice(&(*seq).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // CRC placeholder
        out.push(segs.len() as u8);
        out.extend_from_slice(&segs);
        out.extend_from_slice(chunk);

        let crc = ogg_crc32(&out[page_start..]);
        out[page_start + 22..page_start + 26].copy_from_slice(&crc.to_le_bytes());
        *seq = seq.saturating_add(1);
        first_page = false;
        if is_final_chunk {
            break;
        }
    }
}

fn remux_webm_opus_to_ogg(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 12 || data[..4] != [0x1A, 0x45, 0xDF, 0xA3] {
        return None;
    }
    let mut opus_track_num: Option<u64> = None;
    let mut codec_private: Option<Vec<u8>> = None;
    let mut channels: u8 = 2;
    let mut packets: Vec<&[u8]> = Vec::new();
    let mut total_pkt_bytes = 0usize;

    // TrackEntry working fields
    let mut cur_track_num: Option<u64> = None;
    let mut cur_is_opus = false;
    let mut cur_codec_private: Option<Vec<u8>> = None;
    let mut cur_channels: u8 = 2;

    // Iterative EBML container stack: (container_id, end_offset)
    let mut stack: Vec<(u64, usize)> = vec![(0, data.len())];
    let mut pos = 0usize;
    let mut steps = 0usize;

    // Matroska hierarchy levels for RFC 8794 §6.2 unknown-size container termination:
    // Segment (1) -> Tracks/Cluster/Info/SeekHead/Cues/Tags (2) -> TrackEntry/BlockGroup/SimpleBlock (3) -> Audio (4).
    let ebml_level = |eid: u64| -> Option<u8> {
        match eid {
            0x1853_8067 | 0x1A45_DFA3 => Some(1),
            0x1654_AE6B | 0x1F43_B675 | 0x1549_A966 | 0x114D_9B74 | 0x1C53_BB6B | 0x1254_C367 => {
                Some(2)
            }
            0xAE | 0xA0 | 0xA3 => Some(3),
            0xE1 => Some(4),
            _ => None,
        }
    };

    while pos < data.len() && steps < 500_000 {
        steps += 1;
        while let Some(&(cid, end)) = stack.last() {
            if pos >= end {
                if cid == 0xAE && cur_is_opus {
                    opus_track_num = cur_track_num.or(Some(1));
                    if cur_codec_private.is_some() {
                        codec_private = cur_codec_private.take();
                    }
                    channels = cur_channels.clamp(1, 2);
                }
                stack.pop();
            } else {
                break;
            }
        }
        let Some(&(_, mut cur_end)) = stack.last() else {
            break;
        };
        if pos >= cur_end {
            break;
        }
        let Some((id, id_len, _)) = ebml_read_vint(data, pos, false) else {
            break;
        };
        // Pop any open same-or-deeper containers (handles streaming unknown-size Clusters/Tracks/BlockGroups)
        if let Some(in_lvl) = ebml_level(id) {
            while let Some(&(cid, _)) = stack.last() {
                if ebml_level(cid).is_some_and(|cl| cl >= in_lvl) {
                    if cid == 0xAE && cur_is_opus {
                        opus_track_num = cur_track_num.or(Some(1));
                        if cur_codec_private.is_some() {
                            codec_private = cur_codec_private.take();
                        }
                        channels = cur_channels.clamp(1, 2);
                    }
                    stack.pop();
                } else {
                    break;
                }
            }
            let Some(&(_, new_end)) = stack.last() else {
                break;
            };
            cur_end = new_end;
        }
        let Some((sz, sz_len, unknown_sz)) = ebml_read_vint(data, pos + id_len, true) else {
            break;
        };
        let payload_start = pos + id_len + sz_len;
        if payload_start > cur_end {
            break;
        }
        let payload_end = if unknown_sz {
            cur_end
        } else {
            payload_start.saturating_add(sz as usize).min(cur_end)
        };

        match id {
            // Master containers to descend into: Segment, Tracks, TrackEntry, Audio, Cluster, BlockGroup
            0x1853_8067 | 0x1654_AE6B | 0xAE | 0xE1 | 0x1F43_B675 | 0xA0 => {
                if stack.len() < 12 {
                    if id == 0xAE {
                        cur_track_num = None;
                        cur_is_opus = false;
                        cur_codec_private = None;
                        cur_channels = 2;
                    }
                    stack.push((id, payload_end));
                    pos = payload_start;
                } else {
                    pos = payload_end;
                }
            }
            0xD7 => {
                cur_track_num = Some(ebml_read_uint(&data[payload_start..payload_end]));
                pos = payload_end;
            }
            0x86 => {
                if &data[payload_start..payload_end] == b"A_OPUS" {
                    cur_is_opus = true;
                }
                pos = payload_end;
            }
            0x63A2 => {
                let slice = &data[payload_start..payload_end];
                if slice.len() >= 19 && slice.len() <= 256 && slice.starts_with(b"OpusHead") {
                    cur_codec_private = Some(slice.to_vec());
                }
                pos = payload_end;
            }
            0x9F => {
                let ch = ebml_read_uint(&data[payload_start..payload_end]);
                if (1..=2).contains(&ch) {
                    cur_channels = ch as u8;
                }
                pos = payload_end;
            }
            0xA3 | 0xA1 => {
                if let Some(track_id) = opus_track_num {
                    let before = packets.len();
                    unpack_matroska_block_frames(
                        &data[payload_start..payload_end],
                        Some(track_id),
                        &mut packets,
                    );
                    for p in &packets[before..] {
                        total_pkt_bytes = total_pkt_bytes.saturating_add(p.len());
                    }
                    if packets.len() > 200_000 || total_pkt_bytes > 33_554_432 {
                        break;
                    }
                }
                pos = payload_end;
            }
            _ => {
                // Skip unknown/unused leaf or non-audio master element safely
                if unknown_sz {
                    break;
                }
                pos = payload_end;
            }
        }
    }
    if cur_is_opus && opus_track_num.is_none() {
        opus_track_num = cur_track_num.or(Some(1));
        if cur_codec_private.is_some() {
            codec_private = cur_codec_private;
        }
        channels = cur_channels.clamp(1, 2);
    }

    if opus_track_num.is_none() || packets.is_empty() {
        return None;
    }

    let opus_head = codec_private.unwrap_or_else(|| {
        let mut h = Vec::with_capacity(19);
        h.extend_from_slice(b"OpusHead");
        h.push(1);
        h.push(channels);
        h.extend_from_slice(&312u16.to_le_bytes());
        h.extend_from_slice(&48_000u32.to_le_bytes());
        h.extend_from_slice(&0i16.to_le_bytes());
        h.push(0);
        h
    });
    let mut opus_tags = Vec::with_capacity(24);
    opus_tags.extend_from_slice(b"OpusTags");
    opus_tags.extend_from_slice(&8u32.to_le_bytes());
    opus_tags.extend_from_slice(b"vectorux");
    opus_tags.extend_from_slice(&0u32.to_le_bytes());

    let mut ogg = Vec::with_capacity(total_pkt_bytes.saturating_add(packets.len() * 32 + 128));
    let serial = 0x5655_584Fu32; // "VUXO"
    let mut seq = 0u32;
    append_ogg_packet_pages(&mut ogg, &opus_head, true, false, 0, serial, &mut seq);
    append_ogg_packet_pages(&mut ogg, &opus_tags, false, false, 0, serial, &mut seq);

    let mut granule = 0u64;
    let last_idx = packets.len() - 1;
    for (idx, pkt) in packets.iter().enumerate() {
        granule = granule.saturating_add(opus_packet_samples_48k(pkt));
        append_ogg_packet_pages(&mut ogg, pkt, false, idx == last_idx, granule, serial, &mut seq);
    }
    Some(ogg)
}

#[cfg(test)]
mod media_ssrf_and_lifecycle_tests {
    use super::*;

    #[test]
    fn adv_round1_ssrf_ip_blocks_loopback_private_metadata_ipv6_and_obfuscated_ips() {
        for blocked in [
            "http://127.0.0.1/admin",
            "http://localhost:8080/secret",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/internal",
            "http://192.168.1.1/router",
            "http://172.16.0.5/intranet",
            "http://100.64.0.1/cgnat",
            "http://[::1]:8080/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://2130706433/",
            "http://0x7f000001/",
            "http://0177.0.0.1/",
            "http://example.com@127.0.0.1/",
            "file:///etc/passwd",
        ] {
            assert!(
                validate_media_url(blocked).is_err(),
                "SSRF guard MUST reject `{blocked}`"
            );
        }
        assert!(validate_media_url("https://93.184.216.34/index.html").is_ok());
        assert!(validate_media_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_ok());
        assert!(is_youtube_host("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(!is_youtube_host("https://evil.com/?r=https://www.youtube.com"));
    }

    #[test]
    fn adv_round1_video_player_clone_drop_does_not_stop_owner() {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let owner = LiveVideoPlayer {
            source_url: "https://example.com/v.webm".into(),
            title: "T".into(),
            status: "Playing".into(),
            playing: true,
            paused_flag: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::clone(&stop_flag),
            current_frame: None,
            owns_worker: true,
            rx: None,
        };
        {
            let _snap = owner.clone();
        }
        assert!(
            !stop_flag.load(Ordering::Relaxed),
            "Dropping cloned LiveVideoPlayer snapshot must NOT kill active playback!"
        );
        drop(owner);
        assert!(
            stop_flag.load(Ordering::Relaxed),
            "Dropping owning LiveVideoPlayer MUST stop worker!"
        );
    }

    #[test]
    fn adv_round2_ssrf_trailing_dot_ipv6_tunnels_zone_ids_and_redirect_query() {
        for blocked in [
            "https://example.com./secret",
            "http://[fe80::1%25eth0]/",
            "http://[2001:4860:4860::8888%eth0]/",
            "http://[2002:7f00:0001::]/",
            "http://[2001:0:4136:e378:8000:63bf:3fff:fdd2]/",
            "http://[2001:db8::1]/",
            "http://[::127.0.0.1]/",
            "http://[100::1]/",
            "http://[64:ff9b::7f00:1]/",
        ] {
            assert!(
                validate_media_url(blocked).is_err(),
                "Round 2 SSRF guard MUST reject `{blocked}`"
            );
        }
        // Valid globally routable public IPv6 must pass validation
        assert!(validate_media_url("https://[2606:2800:220:1:248:1893:25c8:1946]/").is_ok());
        // Redirect relative to base URL with query string (no trailing slash before '?')
        assert_eq!(
            resolve_redirect_url("https://example.com?a=1", "/next"),
            "https://example.com/next"
        );
        assert_eq!(
            resolve_redirect_url("https://example.com#frag", "sub"),
            "https://example.com/sub"
        );
        // Round 3: RFC 3986 query-only & fragment-only relative redirects preserve final path segment!
        assert_eq!(
            resolve_redirect_url("https://example.com/app/watch?v=1", "?v=2"),
            "https://example.com/app/watch?v=2"
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/app/watch?v=1#old", "#new"),
            "https://example.com/app/watch?v=1#new"
        );
        // Round 4: RFC 3986 §5.2.4 `remove_dot_segments`, empty Location rejection, uppercase scheme
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b/c", ".."),
            "https://example.com/a/"
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b/c", "../d"),
            "https://example.com/a/d"
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/dir/page", ""),
            ""
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b", "HTTPS://other.example/c"),
            "https://other.example/c"
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b", "mailto:ops@example.com"),
            ""
        );

        // Round 4: Pure-Rust WebM/EBML -> Ogg Opus remuxer produces valid RFC 3533/7845 Ogg Opus!
        let mut opus_head = Vec::new();
        opus_head.extend_from_slice(b"OpusHead");
        opus_head.push(1); // version
        opus_head.push(2); // channels
        opus_head.extend_from_slice(&312u16.to_le_bytes());
        opus_head.extend_from_slice(&48000u32.to_le_bytes());
        opus_head.extend_from_slice(&0i16.to_le_bytes());
        opus_head.push(0); // mapping family

        // Build minimal valid EBML/WebM container with Tracks (A_OPUS + CodecPrivate) + Cluster + SimpleBlock
        let encode_elem = |id: &[u8], payload: &[u8]| -> Vec<u8> {
            let mut v = Vec::new();
            v.extend_from_slice(id);
            let n = payload.len();
            if n < 0x7F {
                v.push(0x80 | (n as u8));
            } else {
                v.push(0x40 | ((n >> 8) as u8));
                v.push((n & 0xFF) as u8);
            }
            v.extend_from_slice(payload);
            v
        };
        let ebml_hdr = encode_elem(&[0x1A, 0x45, 0xDF, 0xA3], &encode_elem(&[0x42, 0x82], b"webm"));
        let mut track_entry_body = Vec::new();
        track_entry_body.extend_from_slice(&encode_elem(&[0xD7], &[1u8])); // TrackNumber = 1
        track_entry_body.extend_from_slice(&encode_elem(&[0x86], b"A_OPUS")); // CodecID
        track_entry_body.extend_from_slice(&encode_elem(&[0x63, 0xA2], &opus_head)); // CodecPrivate
        let tracks = encode_elem(&[0x16, 0x54, 0xAE, 0x6B], &encode_elem(&[0xAE], &track_entry_body));
        // SimpleBlock: track=1 (0x81), timecode=0 (0x00, 0x00), flags=0x80 (keyframe, no lacing),
        // Opus packet TOC 0xFC (config=31 => 20ms=960 samples, 1 frame) + payload bytes
        let mut sblock = vec![0x81, 0x00, 0x00, 0x80, 0xFC, 0xAA, 0xBB, 0xCC];
        let cluster = encode_elem(&[0x1F, 0x43, 0xB6, 0x75], &encode_elem(&[0xA3], &sblock));
        let mut seg_body = Vec::new();
        seg_body.extend_from_slice(&tracks);
        seg_body.extend_from_slice(&cluster);
        let mut webm = Vec::new();
        webm.extend_from_slice(&ebml_hdr);
        webm.extend_from_slice(&encode_elem(&[0x18, 0x53, 0x80, 0x67], &seg_body));
        sblock.clear();

        let ogg = remux_webm_opus_to_ogg(&webm).expect("valid WebM A_OPUS must remux to Ogg Opus");
        assert!(ogg.starts_with(b"OggS"), "Ogg output must begin with OggS magic");
        assert!(ogg.windows(8).any(|w| w == b"OpusHead"), "Missing OpusHead BOS packet");
        assert!(ogg.windows(8).any(|w| w == b"OpusTags"), "Missing OpusTags packet");
        assert!(ogg.windows(4).any(|w| w == [0xFC, 0xAA, 0xBB, 0xCC]), "Missing Opus audio frame");
        // Verify CRC-32 and flags of all 3 Ogg pages (BOS, Tags, EOS with granule=960)
        let mut off = 0usize;
        let mut pages = 0usize;
        let mut last_granule = 0u64;
        let mut last_flags = 0u8;
        while off < ogg.len() {
            assert_eq!(&ogg[off..off + 4], b"OggS");
            last_flags = ogg[off + 5];
            last_granule = u64::from_le_bytes(ogg[off + 6..off + 14].try_into().unwrap());
            let nsegs = ogg[off + 26] as usize;
            let body_len: usize = ogg[off + 27..off + 27 + nsegs].iter().map(|&b| b as usize).sum();
            let page_len = 27 + nsegs + body_len;
            let stored_crc = u32::from_le_bytes(ogg[off + 22..off + 26].try_into().unwrap());
            let mut copy = ogg[off..off + page_len].to_vec();
            copy[22..26].fill(0);
            assert_eq!(stored_crc, ogg_crc32(&copy), "Ogg page {pages} CRC-32 mismatch");
            off += page_len;
            pages += 1;
        }
        assert_eq!(pages, 3);
        assert_eq!(last_flags & 0x04, 0x04, "Final Ogg page must carry EOS flag");
        assert_eq!(last_granule, 960, "20ms Opus frame must advance granule_pos by 960 samples");
    }

    #[test]
    fn adv_round5_media_opus_table2_unknown_clusters_non_opus_lacing_and_linear_dot_segments() {
        // M-1: RFC 6716 Table 2 exact 48 kHz durations for configs 10, 11, 14, 15 (plus 0..=31 check)
        assert_eq!(opus_packet_samples_48k(&[10 << 3]), 1920); // SILK WB 40ms
        assert_eq!(opus_packet_samples_48k(&[11 << 3]), 2880); // SILK WB 60ms
        assert_eq!(opus_packet_samples_48k(&[14 << 3]), 480); // Hybrid FB 10ms
        assert_eq!(opus_packet_samples_48k(&[15 << 3]), 960); // Hybrid FB 20ms

        // M-5: 1-frame EBML lacing (`flags = 0x06`, `cnt_m1 = 0x00`) must emit `&body[1..]` cleanly
        let mut laced_frames: Vec<&[u8]> = Vec::new();
        let ebml_1frame_block = [0x81u8, 0x00, 0x00, 0x06, 0x00, 0xFC, 0x11, 0x22, 0x33];
        unpack_matroska_block_frames(&ebml_1frame_block, Some(1), &mut laced_frames);
        assert_eq!(laced_frames, vec![&[0xFCu8, 0x11, 0x22, 0x33][..]]);

        let encode_elem = |id: &[u8], payload: &[u8]| -> Vec<u8> {
            let mut v = Vec::new();
            v.extend_from_slice(id);
            let n = payload.len();
            if n < 0x7F {
                v.push(0x80 | (n as u8));
            } else {
                v.push(0x40 | ((n >> 8) as u8));
                v.push((n & 0xFF) as u8);
            }
            v.extend_from_slice(payload);
            v
        };
        let ebml_hdr = encode_elem(&[0x1A, 0x45, 0xDF, 0xA3], &encode_elem(&[0x42, 0x82], b"webm"));

        // M-3: Video-only WebM (V_VP9, no A_OPUS track) MUST return None!
        let mut vp9_te = Vec::new();
        vp9_te.extend_from_slice(&encode_elem(&[0xD7], &[1u8]));
        vp9_te.extend_from_slice(&encode_elem(&[0x86], b"V_VP9"));
        let vp9_tracks = encode_elem(&[0x16, 0x54, 0xAE, 0x6B], &encode_elem(&[0xAE], &vp9_te));
        let vp9_sblock = [0x81u8, 0x00, 0x00, 0x80, 0x90, 0xDE, 0xAD];
        let vp9_cluster = encode_elem(&[0x1F, 0x43, 0xB6, 0x75], &encode_elem(&[0xA3], &vp9_sblock));
        let mut vp9_seg = Vec::new();
        vp9_seg.extend_from_slice(&vp9_tracks);
        vp9_seg.extend_from_slice(&vp9_cluster);
        let mut vp9_webm = ebml_hdr.clone();
        vp9_webm.extend_from_slice(&encode_elem(&[0x18, 0x53, 0x80, 0x67], &vp9_seg));
        assert!(
            remux_webm_opus_to_ogg(&vp9_webm).is_none(),
            "Non-Opus V_VP9 WebM must NOT be remuxed into fake Ogg Opus"
        );

        // M-4: 15 consecutive unknown-size Clusters (`0xFF` unknown VINT size) must ALL remux cleanly!
        let mut opus_te = Vec::new();
        opus_te.extend_from_slice(&encode_elem(&[0xD7], &[1u8]));
        opus_te.extend_from_slice(&encode_elem(&[0x86], b"A_OPUS"));
        let opus_tracks = encode_elem(&[0x16, 0x54, 0xAE, 0x6B], &encode_elem(&[0xAE], &opus_te));
        let mut stream_seg = Vec::new();
        stream_seg.extend_from_slice(&opus_tracks);
        let sblock_1 = [0x81u8, 0x00, 0x00, 0x80, 0xFC, 0xAA, 0xBB];
        let sblock_elem = encode_elem(&[0xA3], &sblock_1);
        for _ in 0..15 {
            // Cluster ID with 1-byte unknown size marker 0xFF
            stream_seg.extend_from_slice(&[0x1F, 0x43, 0xB6, 0x75, 0xFF]);
            stream_seg.extend_from_slice(&sblock_elem);
        }
        let mut stream_webm = ebml_hdr;
        // Unknown-size Segment (`0x01FFFFFFFFFFFFFF`)
        stream_webm.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xFF]);
        stream_webm.extend_from_slice(&stream_seg);
        let stream_ogg =
            remux_webm_opus_to_ogg(&stream_webm).expect("15 unknown-size Clusters must remux");
        // Final granule must reflect all 15 frames (15 * 960 = 14400)!
        let mut off = 0usize;
        let mut last_granule = 0u64;
        let mut pages = 0usize;
        while off < stream_ogg.len() {
            assert_eq!(&stream_ogg[off..off + 4], b"OggS");
            last_granule = u64::from_le_bytes(stream_ogg[off + 6..off + 14].try_into().unwrap());
            let nsegs = stream_ogg[off + 26] as usize;
            let body_len: usize = stream_ogg[off + 27..off + 27 + nsegs]
                .iter()
                .map(|&b| b as usize)
                .sum();
            off += 27 + nsegs + body_len;
            pages += 1;
        }
        assert_eq!(pages, 17, "Expected 2 header pages + 15 Opus packet pages");
        assert_eq!(last_granule, 15 * 960);

        // M-6: O(N) `remove_dot_segments` handles RFC 3986 §5.2.4 vectors & 50,000-segment path rapidly!
        assert_eq!(remove_dot_segments("/a/b/c/./../../g"), "/a/g");
        assert_eq!(remove_dot_segments("mid/content=5/../6"), "mid/6");
        assert_eq!(remove_dot_segments("/a/b/.."), "/a/");
        assert_eq!(remove_dot_segments("/a/b/."), "/a/b/");
        let mut big_path = String::with_capacity(200_000);
        for _ in 0..25_000 {
            big_path.push_str("/a/..");
        }
        big_path.push_str("/ok");
        let t0 = Instant::now();
        let norm = remove_dot_segments(&big_path);
        assert_eq!(norm, "/ok");
        assert!(
            t0.elapsed() < Duration::from_millis(250),
            "O(N) remove_dot_segments took {:?} on 50k segments",
            t0.elapsed()
        );
    }
}
