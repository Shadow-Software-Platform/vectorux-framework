//! Pure-Rust Non-Blocking HTTP/1.1 & SSE Streaming Client (`VUX-SPEC-10`, `ADR-25`).
//!
//! Zero external HTTP dependencies, `#![forbid(unsafe_code)]`, strict header/body caps,
//! chunked transfer decoding, and incremental Server-Sent Events (SSE) parser wired directly for
//! REST APIs and `vux-genui` AG-UI streaming surfaces!

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Hard security cap on HTTP response headers (`64 KiB`).
pub const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;
/// Hard security cap on HTTP response body (`16 MiB`).
pub const MAX_HTTP_BODY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl HttpMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub timeout_ms: u64,
}

impl HttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: HttpMethod::Get,
            url: url.into(),
            headers: BTreeMap::new(),
            body: Vec::new(),
            timeout_ms: 10_000,
        }
    }

    pub fn post_json(url: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        let mut headers = BTreeMap::new();
        headers.insert(String::from("Content-Type"), String::from("application/json"));
        Self {
            method: HttpMethod::Post,
            url: url.into(),
            headers,
            body: body.into(),
            timeout_ms: 10_000,
        }
    }

    pub fn header(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.headers.insert(k.into(), v.into());
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout_ms = (timeout.as_millis() as u64).max(100);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn body_text(&self) -> Result<&str, String> {
        core::str::from_utf8(&self.body).map_err(|e| format!("invalid UTF-8 body: {e}"))
    }

    pub fn json<T: for<'de> Deserialize<'de>>(&self) -> Result<T, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("json parse failed: {e}"))
    }
}

/// Pluggable HTTP transport port (concrete [`StdHttpClient`] + deterministic [`MockHttpClient`]).
pub trait HttpPort: Send + Sync {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, String>;
}

/// Parsed HTTP URL components (`http://host[:port]/path[?query]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHttpUrl {
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
}

pub fn parse_http_url(url: &str) -> Result<ParsedHttpUrl, String> {
    if url.contains('\r') || url.contains('\n') {
        return Err(String::from("CRLF injection rejected in URL"));
    }
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("only http:// supported by StdHttpClient (got '{url}')"))?;
    let (authority, path_and_query) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(format!("invalid HTTP authority in '{url}'"));
    }
    let (host, port) = if let Some(bracket_end) = authority.strip_prefix('[').and_then(|s| s.find(']')) {
        let h = &authority[1..1 + bracket_end];
        let after = &authority[2 + bracket_end..];
        let p = if let Some(ps) = after.strip_prefix(':') {
            ps.parse::<u16>().map_err(|_| format!("invalid port '{ps}'"))?
        } else {
            80
        };
        (h.to_string(), p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        let p = ps.parse::<u16>().map_err(|_| format!("invalid port '{ps}'"))?;
        (h.to_string(), p)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return Err(String::from("empty HTTP host"));
    }
    Ok(ParsedHttpUrl {
        host,
        port,
        path_and_query: path_and_query.to_string(),
    })
}

/// Zero-dependency pure-Rust HTTP/1.1 + chunked + SSE client over `std::net::TcpStream`.
#[derive(Debug, Default, Clone)]
pub struct StdHttpClient;

impl StdHttpClient {
    fn open_request_stream(req: &HttpRequest, extra_accept: Option<&str>) -> Result<TcpStream, String> {
        let parsed = parse_http_url(&req.url)?;
        let timeout = Duration::from_millis(req.timeout_ms.max(100));
        let addr = (parsed.host.as_str(), parsed.port)
            .to_socket_addrs()
            .map_err(|e| format!("DNS resolve failed: {e}"))?
            .next()
            .ok_or_else(|| String::from("no resolved socket address"))?;
        let mut stream = TcpStream::connect_timeout(&addr, timeout)
            .map_err(|e| format!("TCP connect failed: {e}"))?;
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let mut head = format!(
            "{} {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\nUser-Agent: VectorUX/0.3.0\r\n",
            req.method.as_str(),
            parsed.path_and_query,
            parsed.host,
            parsed.port
        );
        if let Some(acc) = extra_accept {
            head.push_str(&format!("Accept: {acc}\r\n"));
        }
        if !req.body.is_empty() {
            head.push_str(&format!("Content-Length: {}\r\n", req.body.len()));
        }
        for (k, v) in &req.headers {
            if k.contains('\r') || k.contains('\n') || v.contains('\r') || v.contains('\n') {
                return Err(String::from("CRLF injection rejected in HTTP header"));
            }
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");

        stream
            .write_all(head.as_bytes())
            .map_err(|e| format!("HTTP header write failed: {e}"))?;
        if !req.body.is_empty() {
            stream
                .write_all(&req.body)
                .map_err(|e| format!("HTTP body write failed: {e}"))?;
        }
        stream
            .flush()
            .map_err(|e| format!("HTTP flush failed: {e}"))?;
        Ok(stream)
    }

    /// Streams Server-Sent Events (SSE) incrementally over HTTP/1.1, invoking `on_event` per frame!
    pub fn stream_sse<F>(&self, req: &HttpRequest, mut on_event: F) -> Result<u16, String>
    where
        F: FnMut(SseEvent) -> bool,
    {
        let stream = Self::open_request_stream(req, Some("text/event-stream"))?;
        let mut reader = BufReader::new(stream);
        let (status, headers) = read_http_head(&mut reader)?;
        let chunked = headers
            .get("transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
        let mut parser = SseParser::new();

        if chunked {
            stream_chunked_sse(&mut reader, MAX_HTTP_BODY_BYTES, &mut parser, &mut on_event)?;
            return Ok(status);
        }

        let mut buf = [0u8; 4096];
        let mut total = 0usize;
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    total += n;
                    if total > MAX_HTTP_BODY_BYTES {
                        return Err(String::from("SSE stream exceeded max body cap"));
                    }
                    for ev in parser.push_bytes(&buf[..n]) {
                        if !on_event(ev) {
                            return Ok(status);
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("SSE read error: {e}")),
            }
        }
        for ev in parser.finish() {
            if !on_event(ev) {
                break;
            }
        }
        Ok(status)
    }
}

impl HttpPort for StdHttpClient {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, String> {
        let stream = Self::open_request_stream(req, None)?;
        let mut reader = BufReader::new(stream);
        let (status, headers) = read_http_head(&mut reader)?;
        let chunked = headers
            .get("transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
        let body = if chunked {
            read_chunked_body(&mut reader, MAX_HTTP_BODY_BYTES)?
        } else if let Some(cl) = headers.get("content-length") {
            let len = cl
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("invalid Content-Length '{cl}'"))?;
            if len > MAX_HTTP_BODY_BYTES {
                return Err(format!("Content-Length {len} exceeds {MAX_HTTP_BODY_BYTES} cap"));
            }
            let mut out = vec![0u8; len];
            reader
                .read_exact(&mut out)
                .map_err(|e| format!("HTTP body read_exact failed: {e}"))?;
            out
        } else {
            let mut out = Vec::new();
            let mut take = reader.take((MAX_HTTP_BODY_BYTES + 1) as u64);
            take.read_to_end(&mut out)
                .map_err(|e| format!("HTTP read_to_end failed: {e}"))?;
            if out.len() > MAX_HTTP_BODY_BYTES {
                return Err(String::from("HTTP response exceeded max body cap"));
            }
            out
        };
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

fn read_http_head<R: BufRead>(reader: &mut R) -> Result<(u16, BTreeMap<String, String>), String> {
    let mut status_line = String::new();
    let n = reader
        .read_line(&mut status_line)
        .map_err(|e| format!("failed reading HTTP status line: {e}"))?;
    if n == 0 || status_line.len() > 4096 {
        return Err(String::from("empty or oversized HTTP status line"));
    }
    let mut parts = status_line.split_whitespace();
    let _ver = parts.next().ok_or_else(|| String::from("missing HTTP version"))?;
    let status = parts
        .next()
        .ok_or_else(|| String::from("missing HTTP status code"))?
        .parse::<u16>()
        .map_err(|_| format!("invalid HTTP status line: '{status_line}'"))?;

    let mut headers = BTreeMap::new();
    let mut total_bytes = n;
    loop {
        let mut line = String::new();
        let len = reader
            .read_line(&mut line)
            .map_err(|e| format!("header read failed: {e}"))?;
        total_bytes += len;
        if total_bytes > MAX_HTTP_HEADER_BYTES {
            return Err(String::from("HTTP headers exceeded 64 KiB cap"));
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if len == 0 || trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok((status, headers))
}

fn read_chunked_body<R: BufRead>(reader: &mut R, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        let n = reader
            .read_line(&mut size_line)
            .map_err(|e| format!("chunk size read failed: {e}"))?;
        if n == 0 {
            break;
        }
        let hex_str = size_line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(hex_str, 16)
            .map_err(|_| format!("invalid chunk size '{hex_str}'"))?;
        if chunk_len == 0 {
            // Drain trailing CRLF / optional trailers
            loop {
                let mut tail = String::new();
                let m = reader.read_line(&mut tail).unwrap_or(0);
                if m == 0 || tail.trim_end_matches(['\r', '\n']).is_empty() {
                    break;
                }
            }
            break;
        }
        if out.len().saturating_add(chunk_len) > max_bytes {
            return Err(String::from("chunked HTTP body exceeded cap"));
        }
        let start = out.len();
        out.resize(start + chunk_len, 0);
        reader
            .read_exact(&mut out[start..])
            .map_err(|e| format!("chunk body read failed: {e}"))?;
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|e| format!("chunk terminator read failed: {e}"))?;
    }
    Ok(out)
}

/// Streams RFC 9112 chunked transfer-encoding incrementally into [`SseParser`],
/// delivering each completed `\n\n` SSE event immediately without waiting for EOF.
fn stream_chunked_sse<R: BufRead, F: FnMut(SseEvent) -> bool>(
    reader: &mut R,
    max_bytes: usize,
    parser: &mut SseParser,
    on_event: &mut F,
) -> Result<(), String> {
    let mut total = 0usize;
    let mut buf = [0u8; 4096];
    loop {
        let mut size_line = String::new();
        let n = reader
            .read_line(&mut size_line)
            .map_err(|e| format!("SSE chunk size read failed: {e}"))?;
        if n == 0 {
            break;
        }
        if size_line.len() > 1024 {
            return Err(String::from("SSE chunk header line exceeded 1 KiB cap"));
        }
        let hex_str = size_line.split(';').next().unwrap_or("").trim();
        if hex_str.is_empty() {
            continue;
        }
        let mut remaining = usize::from_str_radix(hex_str, 16)
            .map_err(|_| format!("invalid SSE chunk size '{hex_str}'"))?;
        if remaining == 0 {
            loop {
                let mut tail = String::new();
                let m = reader.read_line(&mut tail).unwrap_or(0);
                if m == 0 || tail.trim_end_matches(['\r', '\n']).is_empty() {
                    break;
                }
            }
            break;
        }
        if total.saturating_add(remaining) > max_bytes {
            return Err(String::from("chunked SSE stream exceeded max body cap"));
        }
        while remaining > 0 {
            let want = remaining.min(buf.len());
            match reader.read(&mut buf[..want]) {
                Ok(0) => return Err(String::from("unexpected EOF inside SSE chunk body")),
                Ok(k) => {
                    remaining -= k;
                    total += k;
                    for ev in parser.push_bytes(&buf[..k]) {
                        if !on_event(ev) {
                            return Ok(());
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("SSE chunk body read error: {e}")),
            }
        }
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|e| format!("SSE chunk terminator read failed: {e}"))?;
        if crlf != *b"\r\n" {
            return Err(String::from("malformed SSE chunk CRLF terminator"));
        }
    }
    for ev in parser.finish() {
        if !on_event(ev) {
            break;
        }
    }
    Ok(())
}

/// Deterministic mock HTTP transport for zero-network headless app testing.
#[derive(Debug, Default, Clone)]
pub struct MockHttpClient {
    routes: BTreeMap<String, HttpResponse>,
    sse_routes: BTreeMap<String, Vec<SseEvent>>,
}

impl MockHttpClient {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stub_json(mut self, url: impl Into<String>, status: u16, json: impl Into<String>) -> Self {
        let mut headers = BTreeMap::new();
        headers.insert(String::from("content-type"), String::from("application/json"));
        self.routes.insert(
            url.into(),
            HttpResponse {
                status,
                headers,
                body: json.into().into_bytes(),
            },
        );
        self
    }

    pub fn stub_sse(mut self, url: impl Into<String>, events: Vec<SseEvent>) -> Self {
        self.sse_routes.insert(url.into(), events);
        self
    }

    pub fn stream_sse<F>(&self, req: &HttpRequest, mut on_event: F) -> Result<(), String>
    where
        F: FnMut(SseEvent) -> bool,
    {
        let events = self
            .sse_routes
            .get(&req.url)
            .ok_or_else(|| format!("MockHttpClient: no SSE stub for '{}'", req.url))?;
        for ev in events {
            if !on_event(ev.clone()) {
                break;
            }
        }
        Ok(())
    }
}

impl HttpPort for MockHttpClient {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, String> {
        self.routes
            .get(&req.url)
            .cloned()
            .ok_or_else(|| format!("MockHttpClient: no stub for '{}'", req.url))
    }
}

// =========================================================================
// SERVER-SENT EVENTS (SSE) INCREMENTAL STREAM PARSER
// =========================================================================

/// Single decoded Server-Sent Event frame (compatible with AG-UI SSE streams).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SseEvent {
    pub event: Option<String>,
    pub id: Option<String>,
    pub data: String,
}

/// Streaming byte-chunk-tolerant SSE parser obeying WHATWG EventSource framing.
#[derive(Debug, Default)]
pub struct SseParser {
    pending: Vec<u8>,
    cur_event: Option<String>,
    cur_id: Option<String>,
    cur_data: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_bytes(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.pending.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.pending.iter().position(|&b| b == b'\n') {
            let raw_line: Vec<u8> = self.pending.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&raw_line);
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if let Some(ev) = self.process_line(trimmed) {
                out.push(ev);
            }
        }
        out
    }

    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut out = Vec::new();
        if !self.pending.is_empty() {
            let tail = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            if let Some(ev) = self.process_line(tail.trim_end_matches(['\r', '\n'])) {
                out.push(ev);
            }
        }
        if let Some(ev) = self.flush_current() {
            out.push(ev);
        }
        out
    }

    fn process_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            return self.flush_current();
        }
        if line.starts_with(':') {
            return None; // SSE comment
        }
        let (field, val) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.cur_event = Some(val.to_string()),
            "id" => self.cur_id = Some(val.to_string()),
            "data" => self.cur_data.push(val.to_string()),
            _ => {}
        }
        None
    }

    fn flush_current(&mut self) -> Option<SseEvent> {
        if self.cur_data.is_empty() {
            self.cur_event = None;
            return None;
        }
        Some(SseEvent {
            event: self.cur_event.take(),
            id: self.cur_id.clone(),
            data: core::mem::take(&mut self.cur_data).join("\n"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn loopback_http_json_and_chunked_sse_streaming_work_end_to_end() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();

        let srv = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 1024];
                let n = sock.read(&mut req_buf).unwrap();
                let head = String::from_utf8_lossy(&req_buf[..n]);
                if head.starts_with("GET /api/status ") {
                    let body = r#"{"ok":true,"engine":"vectorux"}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    sock.write_all(resp.as_bytes()).unwrap();
                } else if head.starts_with("GET /api/sse ") {
                    let c1 = "event: agui\ndata: {\"type\":\"RUN_STARTED\"}\n\n";
                    let c2 = "data: {\"type\":\"STATE_DELTA\"}\n\n";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                        c1.len(),
                        c1,
                        c2.len(),
                        c2
                    );
                    sock.write_all(resp.as_bytes()).unwrap();
                }
            }
        });

        let client = StdHttpClient;
        let r1 = client
            .send(&HttpRequest::get(format!("http://127.0.0.1:{port}/api/status")))
            .unwrap();
        assert_eq!(r1.status, 200);
        assert!(r1.body_text().unwrap().contains("vectorux"));

        let mut events = Vec::new();
        let st = client
            .stream_sse(
                &HttpRequest::get(format!("http://127.0.0.1:{port}/api/sse")),
                |ev| {
                    events.push(ev);
                    true
                },
            )
            .unwrap();
        assert_eq!(st, 200);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event.as_deref(), Some("agui"));
        assert!(events[1].data.contains("STATE_DELTA"));

        srv.join().unwrap();
    }

    #[test]
    fn chunked_sse_yields_events_incrementally_before_eof() {
        use std::sync::mpsc;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let (tx_seen_first, rx_seen_first) = mpsc::channel::<()>();

        let srv = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = sock.read(&mut req_buf).unwrap();

            // Write headers + chunk 1 ONLY, flush, and BLOCK until client callback proves it
            // received event #1 BEFORE chunk 2 or the `0\r\n\r\n` terminator is sent!
            let c1 = "event: agui\ndata: {\"step\":1}\n\n";
            let head_and_c1 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n",
                c1.len(),
                c1
            );
            sock.write_all(head_and_c1.as_bytes()).unwrap();
            sock.flush().unwrap();

            rx_seen_first
                .recv_timeout(Duration::from_secs(3))
                .expect("client must yield chunk 1 SSE event BEFORE EOF");

            let c2 = "event: agui\ndata: {\"step\":2}\n\n";
            let tail = format!("{:x}\r\n{}\r\n0\r\n\r\n", c2.len(), c2);
            sock.write_all(tail.as_bytes()).unwrap();
            sock.flush().unwrap();
        });

        let client = StdHttpClient;
        let mut events = Vec::new();
        let status = client
            .stream_sse(
                &HttpRequest::get(format!("http://127.0.0.1:{port}/live"))
                    .timeout(Duration::from_secs(4)),
                |ev| {
                    if events.is_empty() {
                        let _ = tx_seen_first.send(());
                    }
                    events.push(ev);
                    true
                },
            )
            .unwrap();
        assert_eq!(status, 200);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data, "{\"step\":1}");
        assert_eq!(events[1].data, "{\"step\":2}");
        srv.join().unwrap();
    }

    #[test]
    fn chunked_sse_early_cancel_and_oversized_cap_are_enforced() {
        let mut parser = SseParser::new();
        let oversized = format!("{:x}\r\n", MAX_HTTP_BODY_BYTES + 1);
        let mut cursor = std::io::Cursor::new(oversized.into_bytes());
        let err = stream_chunked_sse(&mut cursor, MAX_HTTP_BODY_BYTES, &mut parser, &mut |_| true)
            .expect_err("oversized chunk must be rejected before allocation");
        assert!(err.contains("exceeded max body cap"));

        // Early stop after first event without reading trailing bytes
        let c1 = "data: {\"n\":1}\n\n";
        let c2 = "data: {\"n\":2}\n\n";
        let wire = format!(
            "{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            c1.len(),
            c1,
            c2.len(),
            c2
        );
        let mut cursor2 = std::io::Cursor::new(wire.into_bytes());
        let mut parser2 = SseParser::new();
        let mut seen = Vec::new();
        stream_chunked_sse(&mut cursor2, MAX_HTTP_BODY_BYTES, &mut parser2, &mut |ev| {
            seen.push(ev.data);
            false
        })
        .unwrap();
        assert_eq!(seen, vec![String::from("{\"n\":1}")]);
    }

    #[test]
    fn rejects_non_http_schemes_and_crlf_injection() {
        assert!(parse_http_url("file:///etc/passwd").is_err());
        assert!(parse_http_url("http://127.0.0.1/\r\nEvil: 1").is_err());
    }
}
