//! Hardened Zero-Dep HTTP/1.1 (RFC 9112), Streaming Chunked Decoder, Strict `Host`/`Origin`
//! CSWSH Guard & RFC 6455 WebSocket Framing (`VUX-SPEC-12` Phases `P4`–`P5`, Risk `R-02`).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Hard cap on HTTP request headers (`8 KiB` per `VUX-SPEC-12` Risk `R-02`).
pub const MAX_HTTP_HEADER_BYTES: usize = 8 * 1024;
/// Hard cap on HTTP request body (`8 MiB` for `.vuxbundle` uploads).
pub const MAX_HTTP_BODY_BYTES: usize = 8 * 1024 * 1024;
/// Hard cap on a single RFC 6455 WebSocket frame (`1 MiB` per `VUX-SPEC-12` Risk `R-02`).
pub const MAX_WS_FRAME_BYTES: usize = 1024 * 1024;

/// Structured HTTP/1.1 request parsed under strict RFC 9112 anti-smuggling rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub target: String,
    pub path: String,
    pub query: String,
    pub headers: BTreeMap<String, String>,
    pub host: String,
    pub origin: Option<String>,
    pub body: Vec<u8>,
}

/// HTTP read / parse error mapped to exact RFC 9112 status codes (`400` / `403` / `413`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpReadError {
    Closed,
    BadRequest(&'static str),
    PayloadTooLarge(&'static str),
}

/// Decoded RFC 6455 WebSocket frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsFrame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

#[inline]
fn is_http_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_'
                | b'`' | b'|' | b'~'
        )
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Strictly validates `Host` header against loopback (`127.0.0.1`, `localhost`, `[::1]`) or
/// configured `bind_host` to defeat DNS rebinding (`VUX-SPEC-12` P4 negative control!).
pub fn is_allowed_host(host_hdr: &str, bind_host: &str) -> bool {
    let h = host_hdr.trim();
    if h.is_empty() || h.contains('@') || h.contains('/') || h.contains('\\') || h.contains(' ') {
        return false;
    }
    let host_only = if let Some(rest) = h.strip_prefix('[') {
        let Some((v6, after)) = rest.split_once(']') else {
            return false;
        };
        if !after.is_empty() {
            let Some(port) = after.strip_prefix(':') else {
                return false;
            };
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
        }
        v6
    } else if let Some((name, port)) = h.rsplit_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        name
    } else {
        h
    };
    host_only.eq_ignore_ascii_case("127.0.0.1")
        || host_only.eq_ignore_ascii_case("localhost")
        || host_only == "::1"
        || (!bind_host.is_empty() && host_only.eq_ignore_ascii_case(bind_host))
}

/// Strictly validates `Origin` header for CORS and WebSocket CSWSH protection (`403` on mismatch).
pub fn is_allowed_origin(origin: &str, bind_host: &str) -> bool {
    let o = origin.trim();
    let rest = if let Some(r) = o.strip_prefix("http://") {
        r
    } else if let Some(r) = o.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    if rest.contains('/') || rest.contains('@') || rest.contains('?') || rest.contains('#') {
        return false;
    }
    is_allowed_host(rest, bind_host)
}

/// Strictly decodes an RFC 9112 `Transfer-Encoding: chunked` body buffer up to `max_bytes`.
pub fn decode_chunked_complete(raw: &[u8], max_bytes: usize) -> Result<Option<Vec<u8>>, HttpReadError> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    loop {
        let Some(rel_crlf) = find_subslice(&raw[pos..], b"\r\n") else {
            return Ok(None);
        };
        let line_bytes = &raw[pos..pos + rel_crlf];
        if line_bytes.len() > 256 || line_bytes.contains(&b'\n') || line_bytes.contains(&b'\r') {
            return Err(HttpReadError::BadRequest("malformed chunk size line"));
        }
        let line_str = core::str::from_utf8(line_bytes)
            .map_err(|_| HttpReadError::BadRequest("non-UTF8 chunk size line"))?;
        let hex_str = line_str.split(';').next().unwrap_or("").trim();
        if hex_str.is_empty() || !hex_str.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(HttpReadError::BadRequest("invalid chunk size hex"));
        }
        let chunk_len = usize::from_str_radix(hex_str, 16)
            .map_err(|_| HttpReadError::BadRequest("chunk size overflow"))?;
        pos += rel_crlf + 2;
        if chunk_len == 0 {
            if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
                return Ok(Some(out));
            }
            if find_subslice(&raw[pos..], b"\r\n\r\n").is_some() {
                return Ok(Some(out));
            }
            return Ok(None);
        }
        if out.len().saturating_add(chunk_len) > max_bytes {
            return Err(HttpReadError::PayloadTooLarge("chunked body exceeds cap"));
        }
        if pos.saturating_add(chunk_len).saturating_add(2) > raw.len() {
            return Ok(None);
        }
        out.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
        if &raw[pos..pos + 2] != b"\r\n" {
            return Err(HttpReadError::BadRequest("missing chunk CRLF terminator"));
        }
        pos += 2;
    }
}

/// Parses a complete raw HTTP/1.1 request byte slice under strict RFC 9112 smuggling rules.
pub fn parse_http_request_bytes(buf: &[u8]) -> Result<HttpRequest, HttpReadError> {
    let Some(hdr_end_rel) = find_subslice(buf, b"\r\n\r\n") else {
        return Err(HttpReadError::BadRequest("incomplete HTTP headers"));
    };
    if hdr_end_rel > MAX_HTTP_HEADER_BYTES {
        return Err(HttpReadError::BadRequest("HTTP headers exceed 8 KiB cap"));
    }
    let hdr_str = core::str::from_utf8(&buf[..hdr_end_rel])
        .map_err(|_| HttpReadError::BadRequest("non-UTF8 HTTP headers"))?;
    let mut lines = hdr_str.split("\r\n");
    let req_line = lines.next().ok_or(HttpReadError::Closed)?;
    if req_line.contains('\n') || req_line.contains('\r') {
        return Err(HttpReadError::BadRequest("bare CR/LF in request line"));
    }
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP method"))?
        .to_string();
    let target = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP target"))?
        .to_string();
    let version = parts
        .next()
        .ok_or(HttpReadError::BadRequest("missing HTTP version"))?;
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpReadError::BadRequest("unsupported HTTP version"));
    }

    let mut headers = BTreeMap::new();
    let mut host: Option<String> = None;
    let mut origin: Option<String> = None;
    let mut content_len: Option<usize> = None;
    let mut is_chunked = false;

    for line in lines {
        if line.contains('\n') || line.contains('\r') {
            return Err(HttpReadError::BadRequest("bare CR/LF in HTTP header"));
        }
        let Some((k, v)) = line.split_once(':') else {
            return Err(HttpReadError::BadRequest("malformed HTTP header missing ':'"));
        };
        if k.is_empty() || !k.bytes().all(is_http_tchar) {
            return Err(HttpReadError::BadRequest("invalid HTTP header field name"));
        }
        let key_low = k.to_ascii_lowercase();
        let val = v.trim().to_string();
        match key_low.as_str() {
            "host" => {
                if host.is_some() {
                    return Err(HttpReadError::BadRequest("duplicate Host header rejected"));
                }
                host = Some(val.clone());
            }
            "origin" => {
                if origin.is_some() {
                    return Err(HttpReadError::BadRequest("duplicate Origin header rejected"));
                }
                origin = Some(val.clone());
            }
            "content-length" => {
                if content_len.is_some() {
                    return Err(HttpReadError::BadRequest(
                        "duplicate Content-Length header rejected",
                    ));
                }
                if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(HttpReadError::BadRequest("malformed Content-Length header"));
                }
                let parsed = val
                    .parse::<usize>()
                    .map_err(|_| HttpReadError::BadRequest("Content-Length overflow"))?;
                if parsed > MAX_HTTP_BODY_BYTES {
                    return Err(HttpReadError::PayloadTooLarge("Content-Length exceeds cap"));
                }
                content_len = Some(parsed);
            }
            "transfer-encoding" => {
                if is_chunked {
                    return Err(HttpReadError::BadRequest(
                        "duplicate Transfer-Encoding header rejected",
                    ));
                }
                if !val.eq_ignore_ascii_case("chunked") {
                    return Err(HttpReadError::BadRequest("unsupported Transfer-Encoding"));
                }
                is_chunked = true;
            }
            _ => {}
        }
        headers.insert(key_low, val);
    }

    if is_chunked && content_len.is_some() {
        return Err(HttpReadError::BadRequest("CL/TE request smuggling rejected"));
    }
    let Some(host_val) = host else {
        return Err(HttpReadError::BadRequest("missing required Host header"));
    };

    let body_raw = &buf[hdr_end_rel + 4..];
    let body = if is_chunked {
        decode_chunked_complete(body_raw, MAX_HTTP_BODY_BYTES)?
            .ok_or(HttpReadError::BadRequest("truncated chunked body"))?
    } else if let Some(cl) = content_len {
        if body_raw.len() < cl {
            return Err(HttpReadError::BadRequest("truncated HTTP body"));
        }
        body_raw[..cl].to_vec()
    } else {
        Vec::new()
    };

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };

    Ok(HttpRequest {
        method,
        target,
        path,
        query,
        headers,
        host: host_val,
        origin,
        body,
    })
}

/// Reads one hardened HTTP/1.1 request from `stream` with 2s I/O timeout & 5s Slowloris deadline.
pub fn read_http_request_stream(stream: &mut TcpStream) -> Result<HttpRequest, HttpReadError> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut expected_cl: usize = 0;
    let mut is_chunked = false;
    let mut scan_from = 0usize;
    let deadline = Instant::now() + Duration::from_secs(5);

    loop {
        if buf.len() >= MAX_HTTP_HEADER_BYTES + MAX_HTTP_BODY_BYTES {
            return Err(HttpReadError::PayloadTooLarge("request exceeds total cap"));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(HttpReadError::BadRequest("HTTP request timed out"));
        }
        let rem = (deadline - now).min(Duration::from_secs(2));
        let _ = stream.set_read_timeout(Some(rem));

        let n = match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        buf.extend_from_slice(&tmp[..n]);

        if header_end.is_none() {
            let ws = scan_from.saturating_sub(3);
            if let Some(rel) = find_subslice(&buf[ws..], b"\r\n\r\n") {
                let pos = ws + rel;
                if pos > MAX_HTTP_HEADER_BYTES {
                    return Err(HttpReadError::BadRequest("HTTP headers exceed 8 KiB cap"));
                }
                header_end = Some(pos + 4);
                let hdr = core::str::from_utf8(&buf[..pos])
                    .map_err(|_| HttpReadError::BadRequest("non-UTF8 HTTP headers"))?;
                let mut saw_cl = false;
                for line in hdr.split("\r\n").skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            if saw_cl {
                                return Err(HttpReadError::BadRequest(
                                    "duplicate Content-Length header rejected",
                                ));
                            }
                            let cl = v
                                .trim()
                                .parse::<usize>()
                                .map_err(|_| HttpReadError::BadRequest("malformed Content-Length"))?;
                            if cl > MAX_HTTP_BODY_BYTES {
                                return Err(HttpReadError::PayloadTooLarge(
                                    "Content-Length exceeds cap",
                                ));
                            }
                            saw_cl = true;
                            expected_cl = cl;
                        } else if k.eq_ignore_ascii_case("transfer-encoding") {
                            is_chunked = true;
                        }
                    }
                }
                if is_chunked && saw_cl {
                    return Err(HttpReadError::BadRequest("CL/TE request smuggling rejected"));
                }
            } else {
                if buf.len() > MAX_HTTP_HEADER_BYTES {
                    return Err(HttpReadError::BadRequest("HTTP headers exceed 8 KiB cap"));
                }
                scan_from = buf.len();
            }
        }

        if let Some(hend) = header_end {
            if is_chunked {
                if decode_chunked_complete(&buf[hend..], MAX_HTTP_BODY_BYTES)?.is_some() {
                    break;
                }
            } else if buf.len() >= hend.saturating_add(expected_cl) {
                break;
            }
        }
    }

    if buf.is_empty() {
        return Err(HttpReadError::Closed);
    }
    parse_http_request_bytes(&buf)
}

// ============================================================================
// RFC 6455 WebSocket Handshake (`Sec-WebSocket-Accept`) & Frame Codec (Zero External Crates)
// ============================================================================

/// Minimal RFC 3174 SHA-1 used STRICTLY for RFC 6455 §1.3 `Sec-WebSocket-Accept` handshake
/// (never used for security signatures or passwords!).
fn sha1_rfc6455(input: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, slot) in w[..16].iter_mut().enumerate() {
            *slot = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn base64_encode(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TBL[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TBL[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TBL[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Computes RFC 6455 `Sec-WebSocket-Accept` response header for a client `Sec-WebSocket-Key`.
pub fn compute_ws_accept(ws_key: &str) -> String {
    let mut combined = String::with_capacity(ws_key.len() + 36);
    combined.push_str(ws_key.trim());
    combined.push_str("258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let digest = sha1_rfc6455(combined.as_bytes());
    base64_encode(&digest)
}

/// Reads one bounded RFC 6455 WebSocket frame (`<= MAX_WS_FRAME_BYTES = 1 MiB`).
pub fn read_ws_frame<R: Read>(reader: &mut R, require_masked: bool) -> Result<WsFrame, String> {
    let mut hdr = [0u8; 2];
    reader.read_exact(&mut hdr).map_err(|e| format!("ws hdr read: {e}"))?;
    let fin = (hdr[0] & 0x80) != 0;
    let opcode = hdr[0] & 0x0F;
    let masked = (hdr[1] & 0x80) != 0;
    if require_masked && !masked {
        return Err(String::from("RFC 6455 violation: client frame must be masked"));
    }
    let len_code = (hdr[1] & 0x7F) as u64;
    let payload_len = match len_code {
        0..=125 => len_code as usize,
        126 => {
            let mut ext = [0u8; 2];
            reader.read_exact(&mut ext).map_err(|e| format!("ws len16: {e}"))?;
            u16::from_be_bytes(ext) as usize
        }
        _ => {
            let mut ext = [0u8; 8];
            reader.read_exact(&mut ext).map_err(|e| format!("ws len64: {e}"))?;
            let n = u64::from_be_bytes(ext);
            if n > MAX_WS_FRAME_BYTES as u64 {
                return Err(format!("ws frame {} exceeds MAX_WS_FRAME_BYTES", n));
            }
            n as usize
        }
    };
    if payload_len > MAX_WS_FRAME_BYTES {
        return Err(format!("ws frame {} exceeds MAX_WS_FRAME_BYTES", payload_len));
    }
    let mask_key = if masked {
        let mut mk = [0u8; 4];
        reader.read_exact(&mut mk).map_err(|e| format!("ws mask: {e}"))?;
        Some(mk)
    } else {
        None
    };
    let mut payload = vec![0u8; payload_len];
    reader.read_exact(&mut payload).map_err(|e| format!("ws payload: {e}"))?;
    if let Some(mk) = mask_key {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mk[i & 3];
        }
    }
    Ok(WsFrame {
        fin,
        opcode,
        payload,
    })
}

/// Writes one RFC 6455 WebSocket frame (server-to-client unmasked or client-to-server masked).
pub fn write_ws_frame<W: Write>(
    writer: &mut W,
    opcode: u8,
    payload: &[u8],
    mask_key: Option<[u8; 4]>,
) -> Result<(), String> {
    if payload.len() > MAX_WS_FRAME_BYTES {
        return Err(String::from("ws outbound frame exceeds MAX_WS_FRAME_BYTES"));
    }
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | (opcode & 0x0F));
    let mask_bit = if mask_key.is_some() { 0x80u8 } else { 0u8 };
    if payload.len() < 126 {
        out.push(mask_bit | (payload.len() as u8));
    } else if payload.len() <= u16::MAX as usize {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        out.push(mask_bit | 127);
        out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    if let Some(mk) = mask_key {
        out.extend_from_slice(&mk);
        for (i, &b) in payload.iter().enumerate() {
            out.push(b ^ mk[i & 3]);
        }
    } else {
        out.extend_from_slice(payload);
    }
    writer.write_all(&out).map_err(|e| format!("ws write: {e}"))?;
    writer.flush().map_err(|e| format!("ws flush: {e}"))
}
