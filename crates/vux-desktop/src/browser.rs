//! Real Pure-Vector HTML5 / CSS / SVG / Table / Form / YouTube & Media Browser Engine (`browser.rs`).
//!
//! Powered by `vux-html` (`parse_html`, `compute_styles`, `decode_html_entities`, `parse_css_color`,
//! `vectorize_raster_rgba`) and zero-FreeType media pipelines (`media.rs`):
//! - Native YouTube Home, Search (`ytInitialData` parser), and Watch playback (`yt-dlp` + `vpxdec` + `opusdec`).
//! - Real HTML5 `<video>`, `<img>` (BFOS vectorized polygons), `<svg>`, `<progress>`, `<meter>`,
//!   `<form>`/`<input>`/`<button>`, `<table>` (with nested layout-table unwrapping for Hacker News / DDG).
//! - CSS cascade integration (`vux_html::compute_styles`) honoring `display: none` and `text-align`.
//! - Smart Unicode typography normalization -> zero `.notdef` boxes on real-world webpages.
//! - Non-blocking background fetching for pages, vectorized images, and live video frames.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use vux_html::{
    CssDisplay, DomDocument, DomNodeKind, HtmlTag, NodeId, SvgCoreTag, TextAlign, compute_styles,
    decode_html_entities, parse_css_color, parse_html,
};

use crate::media::{
    LiveVideoPlayer, VectorizedImage, extract_url_scheme, fetch_http_ssrf_safe, is_youtube_host,
    remove_dot_segments, spawn_image_vectorizer, validate_media_url,
};
use crate::theme::Rgba8;

/// Styled inline run inside a paragraph, heading, list item, or table cell.
#[derive(Debug, Clone)]
pub struct InlineSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub href: Option<String>,
    pub is_image_badge: bool,
}

/// Extracted analytical SVG primitive from `<svg>` children.
#[derive(Debug, Clone)]
pub enum SvgDrawOp {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        fill: Rgba8,
        stroke: Rgba8,
        stroke_w: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        fill: Rgba8,
        stroke: Rgba8,
        stroke_w: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke: Rgba8,
        stroke_w: f32,
    },
    Polyline {
        pts: Vec<(f32, f32)>,
        closed: bool,
        stroke: Rgba8,
        stroke_w: f32,
    },
}

/// One row of an HTML `<table>`.
#[derive(Debug, Clone)]
pub struct TableRow {
    pub is_header: bool,
    pub cells: Vec<Vec<InlineSpan>>,
}

/// Extracted YouTube video card from `ytInitialData`.
#[derive(Debug, Clone)]
pub struct YouTubeVideoCard {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub duration: String,
    pub views: String,
    pub thumb_url: String,
    pub watch_url: String,
}

/// High-level semantic pure-vector document block produced from `vux-html` or YouTube JSON.
#[derive(Debug, Clone)]
pub enum PageElement {
    Heading {
        level: u8,
        spans: Vec<InlineSpan>,
        centered: bool,
    },
    Paragraph {
        spans: Vec<InlineSpan>,
        centered: bool,
        quote: bool,
    },
    NavBar {
        links: Vec<(String, String)>,
    },
    ListItem {
        marker: String,
        spans: Vec<InlineSpan>,
        depth: u8,
    },
    CodeBlock {
        lines: Vec<String>,
    },
    Table {
        rows: Vec<TableRow>,
    },
    FormBox {
        form_idx: usize,
        action: String,
        input_name: String,
        placeholder: String,
        submit_label: String,
    },
    SvgCanvas {
        view_w: f32,
        view_h: f32,
        ops: Vec<SvgDrawOp>,
    },
    VectorImage {
        src_url: String,
        alt: String,
    },
    ProgressBar {
        value: f32,
        max: f32,
        label: String,
    },
    VideoEmbed {
        source_url: String,
        title: String,
    },
    YouTubeCard(YouTubeVideoCard),
    Divider,
}

struct FetchResult {
    final_url: String,
    html: String,
    elapsed_ms: u64,
    error: Option<String>,
}

/// Interactive state of one in-page HTML `<form>` text input.
#[derive(Debug, Clone)]
pub struct FormInputState {
    pub action: String,
    pub input_name: String,
    pub value: String,
    pub focused: bool,
}

/// Complete live state for a `VUX Browser` window.
pub struct BrowserState {
    pub url_input: String,
    pub current_url: String,
    pub url_focused: bool,
    pub title: String,
    pub page_centered: bool,
    pub paper_light: bool,
    pub elements: Vec<PageElement>,
    pub form_inputs: Vec<FormInputState>,
    pub scroll_px: f32,
    pub content_height_px: f32,
    pub history: Vec<String>,
    pub history_pos: usize,
    pub status: String,
    pub hover_url: Option<String>,
    pub loading: bool,
    pub dom_nodes_count: usize,
    pub images: HashMap<String, VectorizedImage>,
    pub video_player: Option<LiveVideoPlayer>,
    pending_rx: Option<Receiver<FetchResult>>,
    pending_images: Vec<(String, Receiver<Option<VectorizedImage>>)>,
}

impl Clone for BrowserState {
    fn clone(&self) -> Self {
        Self {
            url_input: self.url_input.clone(),
            current_url: self.current_url.clone(),
            url_focused: self.url_focused,
            title: self.title.clone(),
            page_centered: self.page_centered,
            paper_light: self.paper_light,
            elements: self.elements.clone(),
            form_inputs: self.form_inputs.clone(),
            scroll_px: self.scroll_px,
            content_height_px: self.content_height_px,
            history: self.history.clone(),
            history_pos: self.history_pos,
            status: self.status.clone(),
            hover_url: self.hover_url.clone(),
            loading: self.loading,
            dom_nodes_count: self.dom_nodes_count,
            images: self.images.clone(),
            video_player: self.video_player.clone(),
            pending_rx: None,
            pending_images: Vec::new(),
        }
    }
}

impl std::fmt::Debug for BrowserState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrowserState")
            .field("current_url", &self.current_url)
            .field("title", &self.title)
            .field("elements", &self.elements.len())
            .field("dom_nodes_count", &self.dom_nodes_count)
            .finish()
    }
}

impl Default for BrowserState {
    fn default() -> Self {
        let mut b = Self {
            url_input: "file:///usr/share/vectorux/welcome.html".to_string(),
            current_url: String::new(),
            url_focused: false,
            title: "VectorUX Browser".to_string(),
            page_centered: false,
            paper_light: true,
            elements: Vec::new(),
            form_inputs: Vec::new(),
            scroll_px: 0.0,
            content_height_px: 400.0,
            history: Vec::new(),
            history_pos: 0,
            status: "Ready".to_string(),
            hover_url: None,
            loading: false,
            dom_nodes_count: 0,
            images: HashMap::new(),
            video_player: None,
            pending_rx: None,
            pending_images: Vec::new(),
        };
        b.navigate("file:///usr/share/vectorux/welcome.html", true);
        b
    }
}

impl BrowserState {
    /// Polls non-blocking HTTP page fetch, vectorized image downloads, and live video frames.
    pub fn poll_fetch(&mut self) -> bool {
        let mut changed = false;

        // 1. Page HTML fetch
        let finished = match &self.pending_rx {
            Some(rx) => rx.try_recv().ok(),
            None => None,
        };
        if let Some(res) = finished {
            self.pending_rx = None;
            self.loading = false;
            self.current_url = res.final_url.clone();
            self.url_input = res.final_url;
            // Bypass YouTube `yt-dlp` player path on failed/SSRF-blocked fetches so error HTML renders safely!
            self.parse_html_document_inner(&res.html, res.error.is_none());
            if let Some(err) = res.error {
                self.status = err;
            } else {
                self.status = format!(
                    "Loaded in {} ms  |  {} DOM nodes -> {} elements (vux-html, 0 OS fonts)",
                    res.elapsed_ms,
                    self.dom_nodes_count,
                    self.elements.len()
                );
            }
            changed = true;
        }

        // 2. Vectorized inline images & YouTube thumbnails
        let mut still_pending = Vec::new();
        for (url, rx) in self.pending_images.drain(..) {
            match rx.try_recv() {
                Ok(Some(vimg)) => {
                    self.images.insert(url, vimg);
                    changed = true;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {}
                Err(mpsc::TryRecvError::Empty) => {
                    still_pending.push((url, rx));
                }
            }
        }
        self.pending_images = still_pending;

        // 3. Live pure-vector VP9 video player frames
        if let Some(ref mut player) = self.video_player
            && player.poll()
        {
            changed = true;
        }

        changed
    }

    pub fn stop_video(&mut self) {
        if let Some(ref mut p) = self.video_player {
            p.stop();
        }
        self.video_player = None;
    }

    pub fn toggle_video_pause(&mut self) {
        if let Some(ref mut p) = self.video_player {
            p.toggle_pause();
        }
    }

    pub fn replay_video(&mut self) {
        if let Some(p) = &self.video_player {
            let url = p.source_url.clone();
            let title = p.title.clone();
            self.stop_video();
            self.video_player = Some(LiveVideoPlayer::start(url, title));
        }
    }

    /// Navigates to a URL, YouTube video/search, local file, relative link, or web search.
    pub fn navigate(&mut self, raw_input: &str, push_history: bool) {
        let trimmed = raw_input.trim();
        if trimmed.is_empty() {
            return;
        }
        let target = normalize_url_or_search(trimmed, &self.current_url);
        self.stop_video();
        self.pending_images.clear();
        self.url_input = target.clone();
        self.current_url = target.clone();
        self.scroll_px = 0.0;
        self.hover_url = None;
        self.clear_form_focus();

        if push_history {
            if self.history_pos + 1 < self.history.len() {
                self.history.truncate(self.history_pos + 1);
            }
            if self.history.last().map(|s| s.as_str()) != Some(target.as_str()) {
                self.history.push(target.clone());
            }
            self.history_pos = self.history.len().saturating_sub(1);
        }

        // Local file:// strictly limited to the canonical allowlisted welcome page (prevents LFI & `..` traversal)
        if let Some(path_str) = target.strip_prefix("file://") {
            self.loading = false;
            self.pending_rx = None;
            let allowed = is_allowlisted_welcome_path(path_str);
            let html = if allowed {
                fs::read_to_string(path_str).unwrap_or_else(|_| Self::builtin_welcome_html())
            } else {
                format!(
                    "<html><head><title>Blocked Local File</title></head><body>\
                     <h1>Local File Access Blocked</h1>\
                     <p>Security policy blocks arbitrary <code>file://</code> reads: <code>{}</code></p>\
                     </body></html>",
                    escape_html_text(path_str)
                )
            };
            self.parse_html_document(&html);
            return;
        }

        // Strict HTTP/HTTPS validation before any subprocess invocation (prevents flag injection & SSRF)
        if let Err(reason) = validate_http_url(&target) {
            self.loading = false;
            self.pending_rx = None;
            self.status = format!("Blocked URL: {reason}");
            let html = format!(
                "<html><head><title>Invalid URL</title></head><body>\
                 <h1>Blocked Unsafe URL</h1>\
                 <p>URL: <code>{}</code></p><p>Reason: {}</p></body></html>",
                escape_html_text(&target),
                escape_html_text(reason)
            );
            self.parse_html_document(&html);
            return;
        }

        // Direct .webm video link -> start player immediately!
        if target.ends_with(".webm") {
            self.loading = false;
            self.pending_rx = None;
            self.title = "HTML5 WebM Video".to_string();
            self.elements = vec![
                PageElement::Heading {
                    level: 1,
                    spans: vec![plain_span("HTML5 Pure-Vector Video Player", true)],
                    centered: false,
                },
                PageElement::VideoEmbed {
                    source_url: target.clone(),
                    title: target.clone(),
                },
            ];
            self.video_player = Some(LiveVideoPlayer::start(target, "HTML5 Video".to_string()));
            return;
        }

        // HTTP/HTTPS background fetch via SSRF-hardened per-hop redirect fetcher (no blind `-L`, IP-pinned)
        let (tx, rx) = mpsc::channel::<FetchResult>();
        self.pending_rx = Some(rx);
        self.loading = true;
        self.status = format!("Loading {target} ...");
        let fetch_url = target.clone();

        thread::spawn(move || {
            let t0 = std::time::Instant::now();
            let fetched = fetch_http_ssrf_safe(
                &fetch_url,
                16_777_216,
                12,
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/126.0.0.0 Safari/537.36",
                true,
            );
            let elapsed_ms = t0.elapsed().as_millis() as u64;
            let result = match fetched {
                Ok((final_url, body)) => FetchResult {
                    final_url,
                    html: String::from_utf8_lossy(&body).to_string(),
                    elapsed_ms,
                    error: None,
                },
                Err(detail) => {
                    let html = format!(
                        "<html><head><title>Connection Error</title></head><body>\
                         <h1>Unable to Load Page</h1>\
                         <p>URL: <code>{}</code></p>\
                         <p>Details: {}</p>\
                         <p><a href=\"file:///usr/share/vectorux/welcome.html\">Return to Welcome Page</a></p>\
                         </body></html>",
                        escape_html_text(&fetch_url),
                        escape_html_text(&detail)
                    );
                    FetchResult {
                        final_url: fetch_url,
                        html,
                        elapsed_ms,
                        error: Some(format!("Fetch failed ({elapsed_ms} ms)")),
                    }
                }
            };
            let _ = tx.send(result);
        });
    }

    /// Blocking HTML parse helper used by tests.
    pub fn load_html_direct(&mut self, base_url: &str, html: &str) {
        self.stop_video();
        self.current_url = base_url.to_string();
        self.url_input = base_url.to_string();
        self.scroll_px = 0.0;
        self.parse_html_document(html);
    }

    pub fn go_back(&mut self) {
        if self.history_pos > 0 {
            self.history_pos -= 1;
            if let Some(u) = self.history.get(self.history_pos).cloned() {
                self.navigate(&u, false);
            }
        }
    }

    pub fn go_forward(&mut self) {
        if self.history_pos + 1 < self.history.len() {
            self.history_pos += 1;
            if let Some(u) = self.history.get(self.history_pos).cloned() {
                self.navigate(&u, false);
            }
        }
    }

    pub fn clear_form_focus(&mut self) {
        for f in &mut self.form_inputs {
            f.focused = false;
        }
    }

    pub fn focus_form(&mut self, idx: usize) {
        self.url_focused = false;
        for (i, f) in self.form_inputs.iter_mut().enumerate() {
            f.focused = i == idx;
        }
    }

    pub fn focused_form_idx(&self) -> Option<usize> {
        self.form_inputs.iter().position(|f| f.focused)
    }

    pub fn submit_form(&mut self, idx: usize) {
        let Some(f) = self.form_inputs.get(idx).cloned() else {
            return;
        };
        let encoded_name = url_encode(&f.input_name);
        let encoded_val = url_encode(&f.value);
        let base_action = resolve_url(&self.current_url, &f.action);
        let sep = if base_action.contains('?') { '&' } else { '?' };
        let url = format!("{base_action}{sep}{encoded_name}={encoded_val}");
        self.navigate(&url, true);
    }

    /// Parses HTML5, YouTube `ytInitialData`, CSS styles, tables, forms, SVG, and media embeds.
    pub fn parse_html_document(&mut self, html: &str) {
        self.parse_html_document_inner(html, true);
    }

    fn parse_html_document_inner(&mut self, html: &str, allow_youtube_player: bool) {
        self.elements.clear();
        self.form_inputs.clear();
        self.pending_images.clear();
        self.title = "VectorUX Document".to_string();
        self.page_centered =
            html.contains("text-align:center") || html.contains("text-align: center");

        // 1. Native YouTube Handler (youtube.com / youtu.be) — parses ytInitialData & launches live VP9 player!
        if allow_youtube_player && is_youtube_url(&self.current_url) {
            self.parse_youtube_page(html);
            return;
        }

        // 2. General HTML5 + CSS + SVG + Media Document via `vux-html`
        let Ok(doc) = parse_html(html) else {
            self.status = "HTML parse failure".to_string();
            return;
        };
        self.dom_nodes_count = doc.nodes.len();
        let mut style_diag = Vec::new();
        let styles = compute_styles(&doc, &mut style_diag);

        if let Some(t) = find_title(&doc) {
            self.title = t;
        }

        let mut ctx = ExtractCtx {
            base_url: self.current_url.clone(),
            elements: Vec::with_capacity(64),
            form_inputs: Vec::new(),
            page_centered: self.page_centered,
            styles: &styles,
            image_queue: Vec::new(),
            video_to_start: None,
            in_layout_table: false,
        };
        extract_children(&doc, doc.root, &mut ctx, 0);

        let has_h1 = ctx
            .elements
            .iter()
            .any(|el| matches!(el, PageElement::Heading { level: 1, .. }));
        if !has_h1 && !self.title.is_empty() && self.title != "VectorUX Document" {
            ctx.elements.insert(
                0,
                PageElement::Heading {
                    level: 1,
                    spans: vec![plain_span(&self.title, true)],
                    centered: self.page_centered,
                },
            );
        }

        // Spawn async BFOS image vectorizers (up to 8 images per page)
        for img_url in ctx.image_queue.into_iter().take(8) {
            if !self.images.contains_key(&img_url)
                && (img_url.starts_with("http://") || img_url.starts_with("https://"))
            {
                let rx = spawn_image_vectorizer(img_url.clone(), 96);
                self.pending_images.push((img_url, rx));
            }
        }

        // Auto-start first HTML5 <video> stream if present
        if let Some((vurl, vtitle)) = ctx.video_to_start {
            self.video_player = Some(LiveVideoPlayer::start(vurl, vtitle));
        }

        self.elements = ctx.elements;
        self.form_inputs = ctx.form_inputs;
        self.status = format!(
            "{} DOM nodes -> {} pure-vector elements (vux-html, 0 OS fonts)",
            self.dom_nodes_count,
            self.elements.len()
        );
    }

    /// Native YouTube page engine (Home feed, Search results, and Live VP9 Watch player).
    fn parse_youtube_page(&mut self, html: &str) {
        self.dom_nodes_count = html.len() / 64;
        self.page_centered = false;

        // Always put interactive YouTube Search Bar at top!
        let form_idx = self.form_inputs.len();
        self.form_inputs.push(FormInputState {
            action: "https://www.youtube.com/results".to_string(),
            input_name: "search_query".to_string(),
            value: String::new(),
            focused: false,
        });

        let watch_id = extract_youtube_video_id(&self.current_url);
        let cards = extract_youtube_cards_from_html(html);

        if let Some(vid) = watch_id {
            let vid_title = extract_youtube_watch_title(html)
                .unwrap_or_else(|| format!("YouTube Video ({vid})"));
            self.title = format!("{vid_title} - YouTube");
            self.elements.push(PageElement::FormBox {
                form_idx,
                action: "https://www.youtube.com/results".to_string(),
                input_name: "search_query".to_string(),
                placeholder: "Search YouTube videos...".to_string(),
                submit_label: "Search YT".to_string(),
            });
            self.elements.push(PageElement::VideoEmbed {
                source_url: self.current_url.clone(),
                title: vid_title.clone(),
            });
            self.elements.push(PageElement::Heading {
                level: 1,
                spans: vec![plain_span(&vid_title, true)],
                centered: false,
            });
            self.elements.push(PageElement::Divider);
            if !cards.is_empty() {
                self.elements.push(PageElement::Heading {
                    level: 2,
                    spans: vec![plain_span("Up Next & Related Videos", true)],
                    centered: false,
                });
                for card in cards.into_iter().take(12) {
                    if card.video_id == vid {
                        continue;
                    }
                    self.queue_thumb(&card.thumb_url);
                    self.elements.push(PageElement::YouTubeCard(card));
                }
            }
            // Start live VP9 + Opus streaming playback immediately!
            self.video_player = Some(LiveVideoPlayer::start(
                self.current_url.clone(),
                vid_title,
            ));
            self.status = format!("YouTube Watch ({vid})  |  Live VP9 + Opus VectorUX Player");
        } else {
            self.title = "YouTube — VectorUX Pure-Vector Media".to_string();
            self.elements.push(PageElement::Heading {
                level: 1,
                spans: vec![plain_span("YouTube (VectorUX Pure-Vector Client)", true)],
                centered: false,
            });
            self.elements.push(PageElement::FormBox {
                form_idx,
                action: "https://www.youtube.com/results".to_string(),
                input_name: "search_query".to_string(),
                placeholder: "Search YouTube (e.g. rust programming, linux, lofi)...".to_string(),
                submit_label: "Search YT".to_string(),
            });
            self.elements.push(PageElement::NavBar {
                links: vec![
                    ("Rust Programming".to_string(), "https://www.youtube.com/results?search_query=rust+programming".to_string()),
                    ("Linux Kernel".to_string(), "https://www.youtube.com/results?search_query=linux+kernel+explained".to_string()),
                    ("Vector Graphics".to_string(), "https://www.youtube.com/results?search_query=vector+graphics+sdf".to_string()),
                    ("Music Live".to_string(), "https://www.youtube.com/results?search_query=synthwave+music".to_string()),
                ],
            });
            if cards.is_empty() {
                self.elements.push(PageElement::Paragraph {
                    spans: vec![plain_span(
                        "Type a search term above or click a topic pill (Rust Programming, Linux Kernel, Vector Graphics) to browse and play YouTube videos directly in VectorUX!",
                        false,
                    )],
                    centered: false,
                    quote: false,
                });
            } else {
                for card in cards.into_iter().take(16) {
                    self.queue_thumb(&card.thumb_url);
                    self.elements.push(PageElement::YouTubeCard(card));
                }
            }
            self.status = format!(
                "YouTube Feed  |  {} videos parsed from ytInitialData (click any video to stream)",
                self.elements
                    .iter()
                    .filter(|e| matches!(e, PageElement::YouTubeCard(_)))
                    .count()
            );
        }
    }

    fn queue_thumb(&mut self, url: &str) {
        if self.pending_images.len() < 10
            && !self.images.contains_key(url)
            && url.starts_with("http")
        {
            let rx = spawn_image_vectorizer(url.to_string(), 72);
            self.pending_images.push((url.to_string(), rx));
        }
    }

    fn builtin_welcome_html() -> String {
        r##"<!DOCTYPE html>
<html lang="en">
<head><title>VectorUX OS 2.2 — Pure-Vector Web &amp; YouTube</title></head>
<body>
  <h1>VectorUX OS 2.2 — Pure-Vector Web &amp; HTML5 Media</h1>
  <p>Powered by <code>vux-html</code>, BFOS vectorization, and zero-FreeType VP9/Opus streaming with <strong>zero Chromium</strong>, <strong>zero OS bitmap fonts</strong>, and <strong>zero hardware Z-buffer</strong>.</p>
  <form action="https://www.youtube.com/results" method="get">
    <input name="search_query" placeholder="Search YouTube videos directly..." />
    <button type="submit">Search YouTube</button>
  </form>
  <h2>Live Capabilities</h2>
  <ul>
    <li><strong>YouTube Native Support</strong>: Browse <a href="https://www.youtube.com/results?search_query=rust+programming">YouTube Search</a>, view BFOS-vectorized thumbnails, and stream live VP9 video + Opus audio!</li>
    <li><strong>HTML5 Pages &amp; Feeds</strong>: Visit <a href="https://www.debian.org">Debian.org</a>, <a href="https://news.ycombinator.com">Hacker News</a>, <a href="https://lite.duckduckgo.com/lite/">DuckDuckGo</a>, or <a href="https://example.com">example.com</a>.</li>
    <li><strong>Analytical SVG, Tables &amp; Progress</strong>: Full <code>&lt;svg&gt;</code>, <code>&lt;table&gt;</code>, <code>&lt;progress&gt;</code>, and <code>&lt;video&gt;</code> rendering.</li>
  </ul>
  <progress value="92" max="100"></progress>
  <svg viewBox="0 0 360 76" width="360" height="76">
    <rect x="4" y="4" width="352" height="68" rx="10" fill="#1e293b" stroke="#38bdf8" stroke-width="2" />
    <circle cx="44" cy="38" r="20" fill="#38bdf8" stroke="#e0f2fe" stroke-width="2" />
    <line x1="82" y1="26" x2="328" y2="26" stroke="#e2e8f0" stroke-width="3" />
    <line x1="82" y1="48" x2="256" y2="48" stroke="#94a3b8" stroke-width="2.5" />
    <circle cx="300" cy="48" r="8" fill="#4ade80" />
  </svg>
</body>
</html>"##
            .to_string()
    }
}

fn plain_span(text: &str, bold: bool) -> InlineSpan {
    InlineSpan {
        text: normalize_typography(text),
        bold,
        italic: false,
        code: false,
        href: None,
        is_image_badge: false,
    }
}

/// Normalizes typographic Unicode punctuation into `vux-font` glyphs so ZERO `.notdef` boxes appear!
pub fn normalize_typography(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\u{201C}' | '\u{201D}' | '\u{00AB}' | '\u{00BB}' => out.push('"'),
            '\u{2018}' | '\u{2019}' | '\u{2032}' => out.push('\''),
            '\u{2014}' => out.push_str("--"),
            '\u{2013}' | '\u{2212}' => out.push('-'),
            '\u{2026}' => out.push_str("..."),
            '\u{00A0}' | '\u{2009}' | '\u{200A}' | '\u{202F}' => out.push(' '),
            '\u{2022}' | '\u{00B7}' => out.push('*'),
            '\u{00A9}' => out.push_str("(c)"),
            '\u{2122}' => out.push_str("(TM)"),
            '\u{00AE}' => out.push_str("(R)"),
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            // Drop zero-width joiners and unsupported high-plane emojis cleanly
            '\u{200B}'..='\u{200F}' | '\u{FE00}'..='\u{FE0F}' | '\u{1F000}'..='\u{1FFFF}' => {}
            c if (c as u32) < 0x20 && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

// ============================================================================
// YOUTUBE `ytInitialData` ZERO-DEPENDENCY PARSER
// ============================================================================

pub fn is_youtube_url(url: &str) -> bool {
    is_youtube_host(url)
}

pub fn extract_youtube_video_id(url: &str) -> Option<String> {
    if let Some(idx) = url.find("v=") {
        let rest = &url[idx + 2..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if id.len() == 11 {
            return Some(id);
        }
    }
    if let Some(idx) = url.find("youtu.be/") {
        let rest = &url[idx + 9..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if id.len() == 11 {
            return Some(id);
        }
    }
    None
}

fn extract_youtube_watch_title(html: &str) -> Option<String> {
    if let Some(s) = html.find("<title>")
        && let Some(e) = html[s + 7..].find("</title>")
    {
        let raw = decode_html_entities(&html[s + 7..s + 7 + e]);
        let clean = normalize_typography(raw.trim().trim_end_matches(" - YouTube"));
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    None
}

/// Zero-dependency extraction of `videoRenderer` / `compactVideoRenderer` items from YouTube HTML!
pub fn extract_youtube_cards_from_html(html: &str) -> Vec<YouTubeVideoCard> {
    let mut cards = Vec::new();
    let mut seen_ids: Vec<String> = Vec::new();
    let mut cursor = 0usize;

    while cursor < html.len() && cards.len() < 20 {
        let slice = &html[cursor..];
        let next_vr = slice.find("\"videoRenderer\":{");
        let next_cvr = slice.find("\"compactVideoRenderer\":{");
        let rel = match (next_vr, next_cvr) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let block_start = cursor + rel;
        let window_end = floor_char_boundary(html, (block_start + 5500).min(html.len()));
        let chunk = &html[block_start..window_end];

        if let Some(vid) = extract_json_str(chunk, "\"videoId\":\"")
            && vid.len() == 11
            && vid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            && !seen_ids.contains(&vid)
        {
            let title = extract_nested_text(chunk, "\"title\":")
                .map(|s| normalize_typography(&unescape_json(&s)))
                .unwrap_or_default();
            if !title.is_empty() {
                let channel = extract_nested_text(chunk, "\"ownerText\":")
                    .or_else(|| extract_nested_text(chunk, "\"longBylineText\":"))
                    .or_else(|| extract_nested_text(chunk, "\"shortBylineText\":"))
                    .map(|s| normalize_typography(&unescape_json(&s)))
                    .unwrap_or_else(|| "YouTube".to_string());
                let duration = extract_nested_text(chunk, "\"lengthText\":")
                    .map(|s| normalize_typography(&unescape_json(&s)))
                    .unwrap_or_else(|| "LIVE".to_string());
                let views = extract_nested_text(chunk, "\"shortViewCountText\":")
                    .map(|s| normalize_typography(&unescape_json(&s)))
                    .unwrap_or_default();
                let thumb_url = format!("https://i.ytimg.com/vi/{vid}/mqdefault.jpg");
                let watch_url = format!("https://www.youtube.com/watch?v={vid}");
                seen_ids.push(vid.clone());
                cards.push(YouTubeVideoCard {
                    video_id: vid,
                    title,
                    channel,
                    duration,
                    views,
                    thumb_url,
                    watch_url,
                });
            }
        }
        cursor = ceil_char_boundary(html, (block_start + 20).min(html.len()));
    }

    cards
}

#[inline]
fn floor_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[inline]
fn ceil_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

fn extract_nested_text(chunk: &str, key: &str) -> Option<String> {
    let pos = chunk.find(key)?;
    let end = floor_char_boundary(chunk, chunk.len().min(pos + 600));
    let sub = &chunk[pos..end];
    extract_json_str(sub, "\"text\":\"").or_else(|| extract_json_str(sub, "\"simpleText\":\""))
}

fn extract_json_str(haystack: &str, prefix: &str) -> Option<String> {
    let start = haystack.find(prefix)? + prefix.len();
    let bytes = haystack.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' {
            return Some(haystack[start..i].to_string());
        }
        i += 1;
    }
    None
}

fn unescape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push(' '),
                Some('t') => out.push(' '),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
                    }
                }
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ============================================================================
// GENERAL HTML5 + CSS + NESTED-TABLE + SVG + MEDIA DOM EXTRACTOR
// ============================================================================

struct ExtractCtx<'a> {
    base_url: String,
    elements: Vec<PageElement>,
    form_inputs: Vec<FormInputState>,
    page_centered: bool,
    styles: &'a [vux_html::ComputedStyle3D],
    image_queue: Vec<String>,
    video_to_start: Option<(String, String)>,
    in_layout_table: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct InlineStyleCtx<'a> {
    bold: bool,
    italic: bool,
    code: bool,
    href: Option<&'a str>,
}

fn find_title(doc: &DomDocument) -> Option<String> {
    let mut stack = vec![doc.root];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let DomNodeKind::Element {
            tag: HtmlTag::Title,
            ..
        } = &node.kind
        {
            let mut raw = String::new();
            collect_plain_text(doc, id, &mut raw);
            let clean = normalize_typography(&normalize_ws(&decode_html_entities(&raw)));
            if !clean.is_empty() {
                return Some(clean);
            }
        }
        for &ch in node.children.iter().rev() {
            stack.push(ch);
        }
    }
    None
}

const MAX_EXTRACT_DEPTH: usize = 128;

fn extract_children(doc: &DomDocument, parent_id: NodeId, ctx: &mut ExtractCtx<'_>, list_depth: u8) {
    extract_children_depth(doc, parent_id, ctx, list_depth, 0);
}

fn extract_children_depth(
    doc: &DomDocument,
    parent_id: NodeId,
    ctx: &mut ExtractCtx<'_>,
    list_depth: u8,
    depth: usize,
) {
    if depth >= MAX_EXTRACT_DEPTH {
        return;
    }
    let Some(parent) = doc.get(parent_id) else {
        return;
    };
    let children = parent.children.clone();
    let mut pending_inline: Vec<InlineSpan> = Vec::new();

    for ch_id in children {
        let Some(node) = doc.get(ch_id) else {
            continue;
        };
        // Honor CSS `display: none` from `vux_html::compute_styles`!
        if let Some(st) = ctx.styles.get(ch_id.as_usize())
            && st.display == CssDisplay::None
            && !matches!(
                node.kind,
                DomNodeKind::Document
                    | DomNodeKind::Element {
                        tag: HtmlTag::Html | HtmlTag::Body | HtmlTag::Head,
                        ..
                    }
            )
        {
            continue;
        }

        match &node.kind {
            DomNodeKind::Document => {
                flush_inline(&mut pending_inline, ctx, false);
                extract_children_depth(doc, ch_id, ctx, list_depth, depth + 1);
            }
            DomNodeKind::Text(txt) => {
                let clean = normalize_typography(&normalize_ws(&decode_html_entities(txt)));
                if !clean.is_empty() {
                    pending_inline.push(InlineSpan {
                        text: clean,
                        bold: false,
                        italic: false,
                        code: false,
                        href: None,
                        is_image_badge: false,
                    });
                }
            }
            DomNodeKind::SvgElement {
                tag: SvgCoreTag::Svg,
                attrs,
                ..
            } => {
                flush_inline(&mut pending_inline, ctx, false);
                if let Some(el) = extract_svg(doc, ch_id, attrs) {
                    ctx.elements.push(el);
                }
            }
            DomNodeKind::SvgElement { .. } => {}
            DomNodeKind::MathElement { .. } => {
                let mut raw = String::new();
                collect_plain_text(doc, ch_id, &mut raw);
                let clean = normalize_typography(&normalize_ws(&decode_html_entities(&raw)));
                if !clean.is_empty() {
                    pending_inline.push(InlineSpan {
                        text: clean,
                        bold: false,
                        italic: true,
                        code: true,
                        href: None,
                        is_image_badge: false,
                    });
                }
            }
            DomNodeKind::Element { tag, attrs, .. } => {
                if matches!(
                    tag,
                    HtmlTag::Head
                        | HtmlTag::Title
                        | HtmlTag::Meta
                        | HtmlTag::Link
                        | HtmlTag::Style
                        | HtmlTag::Script
                        | HtmlTag::Noscript
                        | HtmlTag::Template
                        | HtmlTag::Base
                ) {
                    continue;
                }
                if attrs.contains_key("hidden") {
                    continue;
                }

                // Standalone <img> with real src -> BFOS vectorized image element!
                if *tag == HtmlTag::Img {
                    if let Some(src) = attrs.get("src") {
                        let resolved = resolve_url(&ctx.base_url, src);
                        let alt = attrs
                            .get("alt")
                            .map(|a| normalize_typography(&normalize_ws(&decode_html_entities(a))))
                            .unwrap_or_default();
                        if !resolved.ends_with(".ico") && !src.starts_with("data:") {
                            flush_inline(&mut pending_inline, ctx, false);
                            ctx.image_queue.push(resolved.clone());
                            ctx.elements.push(PageElement::VectorImage {
                                src_url: resolved,
                                alt,
                            });
                            continue;
                        }
                    }
                    continue;
                }

                if is_inline_tag(*tag) {
                    collect_inline_spans(
                        doc,
                        ch_id,
                        &ctx.base_url,
                        InlineStyleCtx::default(),
                        &mut pending_inline,
                    );
                    continue;
                }

                flush_inline(&mut pending_inline, ctx, false);

                let css_centered = ctx
                    .styles
                    .get(ch_id.as_usize())
                    .map(|s| s.text_align == TextAlign::Center)
                    .unwrap_or(false);

                match tag {
                    HtmlTag::H1
                    | HtmlTag::H2
                    | HtmlTag::H3
                    | HtmlTag::H4
                    | HtmlTag::H5
                    | HtmlTag::H6 => {
                        let level = match tag {
                            HtmlTag::H1 => 1,
                            HtmlTag::H2 => 2,
                            HtmlTag::H3 => 3,
                            HtmlTag::H4 => 4,
                            HtmlTag::H5 => 5,
                            _ => 6,
                        };
                        let mut spans = Vec::new();
                        collect_inline_spans(
                            doc,
                            ch_id,
                            &ctx.base_url,
                            InlineStyleCtx {
                                bold: true,
                                ..Default::default()
                            },
                            &mut spans,
                        );
                        if !spans.is_empty() {
                            ctx.elements.push(PageElement::Heading {
                                level,
                                spans,
                                centered: ctx.page_centered || css_centered || has_center_align(attrs),
                            });
                        }
                    }
                    HtmlTag::P => {
                        let mut spans = Vec::new();
                        collect_inline_spans(
                            doc,
                            ch_id,
                            &ctx.base_url,
                            InlineStyleCtx::default(),
                            &mut spans,
                        );
                        if !spans.is_empty() {
                            ctx.elements.push(PageElement::Paragraph {
                                spans,
                                centered: ctx.page_centered || css_centered || has_center_align(attrs),
                                quote: false,
                            });
                        }
                    }
                    HtmlTag::Blockquote => {
                        let mut spans = Vec::new();
                        collect_inline_spans(
                            doc,
                            ch_id,
                            &ctx.base_url,
                            InlineStyleCtx {
                                italic: true,
                                ..Default::default()
                            },
                            &mut spans,
                        );
                        if !spans.is_empty() {
                            ctx.elements.push(PageElement::Paragraph {
                                spans,
                                centered: false,
                                quote: true,
                            });
                        }
                    }
                    HtmlTag::Pre => {
                        let mut raw = String::new();
                        collect_plain_text(doc, ch_id, &mut raw);
                        let decoded = normalize_typography(&decode_html_entities(&raw));
                        let lines: Vec<String> =
                            decoded.lines().map(|l| l.trim_end().to_string()).collect();
                        if !lines.is_empty() {
                            ctx.elements.push(PageElement::CodeBlock { lines });
                        }
                    }
                    HtmlTag::Svg => {
                        if let Some(el) = extract_svg(doc, ch_id, attrs) {
                            ctx.elements.push(el);
                        }
                    }
                    HtmlTag::Video => {
                        let src = find_media_src(doc, ch_id, attrs)
                            .map(|s| resolve_url(&ctx.base_url, &s))
                            .unwrap_or_default();
                        let title = attrs
                            .get("title")
                            .cloned()
                            .unwrap_or_else(|| "HTML5 Video".to_string());
                        if !src.is_empty() {
                            if ctx.video_to_start.is_none() {
                                ctx.video_to_start = Some((src.clone(), title.clone()));
                            }
                            ctx.elements.push(PageElement::VideoEmbed {
                                source_url: src,
                                title,
                            });
                        }
                    }
                    HtmlTag::Progress | HtmlTag::Meter => {
                        let val = attrs
                            .get("value")
                            .and_then(|s| s.parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(0.5);
                        let max = attrs
                            .get("max")
                            .and_then(|s| s.parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                            .unwrap_or(1.0)
                            .max(1e-3);
                        ctx.elements.push(PageElement::ProgressBar {
                            value: val,
                            max,
                            label: format!("{:.0}%", (val / max * 100.0).clamp(0.0, 100.0)),
                        });
                    }
                    HtmlTag::Hr => ctx.elements.push(PageElement::Divider),
                    HtmlTag::Nav => {
                        let nav_links = collect_nav_links(doc, ch_id, &ctx.base_url);
                        if !nav_links.is_empty() && nav_links.len() <= 14 {
                            ctx.elements.push(PageElement::NavBar { links: nav_links });
                        } else {
                            extract_children_depth(doc, ch_id, ctx, list_depth, depth + 1);
                        }
                    }
                    HtmlTag::Ul | HtmlTag::Ol => {
                        let is_ol = *tag == HtmlTag::Ol;
                        if !is_ol
                            && list_depth == 0
                            && let Some(pills) = try_as_link_pill_bar(doc, ch_id, &ctx.base_url)
                        {
                            ctx.elements.push(PageElement::NavBar { links: pills });
                            continue;
                        }
                        let mut item_num = 1usize;
                        for &li_id in &node.children {
                            let Some(li_node) = doc.get(li_id) else {
                                continue;
                            };
                            if matches!(
                                li_node.kind,
                                DomNodeKind::Element {
                                    tag: HtmlTag::Li,
                                    ..
                                }
                            ) {
                                let mut spans = Vec::new();
                                collect_inline_spans(
                                    doc,
                                    li_id,
                                    &ctx.base_url,
                                    InlineStyleCtx::default(),
                                    &mut spans,
                                );
                                if !spans.is_empty() {
                                    let marker = if is_ol {
                                        format!("{item_num}.")
                                    } else {
                                        "•".to_string()
                                    };
                                    ctx.elements.push(PageElement::ListItem {
                                        marker,
                                        spans,
                                        depth: list_depth,
                                    });
                                    item_num += 1;
                                }
                            } else {
                                extract_children_depth(
                                    doc,
                                    li_id,
                                    ctx,
                                    list_depth.saturating_add(1),
                                    depth + 1,
                                );
                            }
                        }
                    }
                    HtmlTag::Table => {
                        // Detect layout tables containing nested <table> (Hacker News, DuckDuckGo Lite)!
                        if ctx.in_layout_table || table_has_nested_table(doc, ch_id) {
                            extract_layout_table_rows(doc, ch_id, ctx, list_depth, depth + 1);
                        } else {
                            let rows = extract_simple_table(doc, ch_id, &ctx.base_url);
                            if !rows.is_empty() {
                                ctx.elements.push(PageElement::Table { rows });
                            }
                        }
                    }
                    HtmlTag::Form => {
                        if let Some((action, input_name, placeholder, submit_label)) =
                            extract_search_form(doc, ch_id, attrs)
                        {
                            let form_idx = ctx.form_inputs.len();
                            ctx.form_inputs.push(FormInputState {
                                action: action.clone(),
                                input_name: input_name.clone(),
                                value: String::new(),
                                focused: false,
                            });
                            ctx.elements.push(PageElement::FormBox {
                                form_idx,
                                action,
                                input_name,
                                placeholder,
                                submit_label,
                            });
                        } else {
                            extract_children_depth(doc, ch_id, ctx, list_depth, depth + 1);
                        }
                    }
                    _ => {
                        extract_children_depth(doc, ch_id, ctx, list_depth, depth + 1);
                    }
                }
            }
        }
    }
    flush_inline(&mut pending_inline, ctx, false);
}

fn find_media_src(
    doc: &DomDocument,
    video_id: NodeId,
    attrs: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    if let Some(s) = attrs.get("src")
        && !s.trim().is_empty()
    {
        return Some(s.trim().to_string());
    }
    let node = doc.get(video_id)?;
    for &ch in &node.children {
        if let Some(cn) = doc.get(ch)
            && let DomNodeKind::Element {
                tag: HtmlTag::Source,
                attrs: sa,
                ..
            } = &cn.kind
            && let Some(s) = sa.get("src")
            && !s.trim().is_empty()
        {
            return Some(s.trim().to_string());
        }
    }
    None
}

fn table_has_nested_table(doc: &DomDocument, table_id: NodeId) -> bool {
    let mut stack: Vec<NodeId> = doc
        .get(table_id)
        .map(|n| n.children.clone())
        .unwrap_or_default();
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if matches!(
            node.kind,
            DomNodeKind::Element {
                tag: HtmlTag::Table,
                ..
            }
        ) {
            return true;
        }
        for &ch in &node.children {
            stack.push(ch);
        }
    }
    false
}

/// Unwraps nested layout tables (Hacker News, DuckDuckGo Lite) so each story/result row renders
/// cleanly on its own line instead of collapsing the entire page into a single cell!
fn extract_layout_table_rows(
    doc: &DomDocument,
    table_id: NodeId,
    ctx: &mut ExtractCtx<'_>,
    list_depth: u8,
    depth: usize,
) {
    if depth >= MAX_EXTRACT_DEPTH {
        return;
    }
    let Some(t_node) = doc.get(table_id) else {
        return;
    };
    let mut row_nodes = Vec::new();
    for &ch in &t_node.children {
        let Some(n) = doc.get(ch) else { continue };
        match &n.kind {
            DomNodeKind::Element {
                tag: HtmlTag::Tbody | HtmlTag::Thead | HtmlTag::Tfoot,
                ..
            } => {
                for &r in &n.children {
                    row_nodes.push(r);
                }
            }
            DomNodeKind::Element {
                tag: HtmlTag::Tr, ..
            } => row_nodes.push(ch),
            _ => {}
        }
    }

    let prev_layout_table = ctx.in_layout_table;
    ctx.in_layout_table = true;
    for tr_id in row_nodes {
        let Some(tr) = doc.get(tr_id) else { continue };
        if table_has_nested_table(doc, tr_id) {
            // Descend into cells containing nested tables / forms
            for &td_id in &tr.children {
                extract_children_depth(doc, td_id, ctx, list_depth, depth + 1);
            }
        } else {
            let mut spans = Vec::new();
            collect_inline_spans(doc, tr_id, &ctx.base_url, InlineStyleCtx::default(), &mut spans);
            if !spans.is_empty() {
                ctx.elements.push(PageElement::Paragraph {
                    spans,
                    centered: false,
                    quote: false,
                });
            }
        }
    }
    ctx.in_layout_table = prev_layout_table;
}

fn is_inline_tag(tag: HtmlTag) -> bool {
    matches!(
        tag,
        HtmlTag::A
            | HtmlTag::Span
            | HtmlTag::Strong
            | HtmlTag::B
            | HtmlTag::Em
            | HtmlTag::I
            | HtmlTag::Code
            | HtmlTag::Small
            | HtmlTag::Mark
            | HtmlTag::Abbr
            | HtmlTag::Time
            | HtmlTag::Sub
            | HtmlTag::Sup
            | HtmlTag::Kbd
            | HtmlTag::Samp
            | HtmlTag::Var
            | HtmlTag::U
            | HtmlTag::S
            | HtmlTag::Del
            | HtmlTag::Ins
            | HtmlTag::Q
            | HtmlTag::Cite
            | HtmlTag::Br
            | HtmlTag::Label
    )
}

fn has_center_align(attrs: &std::collections::BTreeMap<String, String>) -> bool {
    attrs
        .get("style")
        .map(|s| s.replace(' ', "").to_ascii_lowercase().contains("text-align:center"))
        .unwrap_or(false)
        || attrs
            .get("align")
            .map(|a| a.eq_ignore_ascii_case("center"))
            .unwrap_or(false)
}

fn flush_inline(pending: &mut Vec<InlineSpan>, ctx: &mut ExtractCtx<'_>, quote: bool) {
    if pending.is_empty() {
        return;
    }
    let spans = std::mem::take(pending);
    ctx.elements.push(PageElement::Paragraph {
        spans,
        centered: ctx.page_centered,
        quote,
    });
}

fn collect_inline_spans(
    doc: &DomDocument,
    node_id: NodeId,
    base_url: &str,
    style: InlineStyleCtx<'_>,
    out: &mut Vec<InlineSpan>,
) {
    collect_inline_spans_depth(doc, node_id, base_url, style, out, 0);
}

fn collect_inline_spans_depth(
    doc: &DomDocument,
    node_id: NodeId,
    base_url: &str,
    style: InlineStyleCtx<'_>,
    out: &mut Vec<InlineSpan>,
    depth: usize,
) {
    if depth >= MAX_EXTRACT_DEPTH {
        return;
    }
    let Some(node) = doc.get(node_id) else {
        return;
    };
    match &node.kind {
        DomNodeKind::Text(t) => {
            let clean = normalize_typography(&normalize_ws(&decode_html_entities(t)));
            if !clean.is_empty() {
                out.push(InlineSpan {
                    text: clean,
                    bold: style.bold,
                    italic: style.italic,
                    code: style.code,
                    href: style.href.map(|h| resolve_url(base_url, h)),
                    is_image_badge: false,
                });
            }
        }
        DomNodeKind::Element { tag, attrs, .. } => {
            if matches!(
                tag,
                HtmlTag::Script | HtmlTag::Style | HtmlTag::Noscript | HtmlTag::Template
            ) {
                return;
            }
            if *tag == HtmlTag::Img {
                let alt = attrs
                    .get("alt")
                    .map(|a| normalize_typography(&normalize_ws(&decode_html_entities(a))))
                    .unwrap_or_default();
                if !alt.is_empty() && alt.len() <= 48 {
                    out.push(InlineSpan {
                        text: format!("[{alt}]"),
                        bold: style.bold,
                        italic: false,
                        code: false,
                        href: style.href.map(|h| resolve_url(base_url, h)),
                        is_image_badge: true,
                    });
                }
                return;
            }
            let next_style = InlineStyleCtx {
                bold: style.bold || matches!(tag, HtmlTag::Strong | HtmlTag::B | HtmlTag::Th),
                italic: style.italic || matches!(tag, HtmlTag::Em | HtmlTag::I | HtmlTag::Cite),
                code: style.code || matches!(tag, HtmlTag::Code | HtmlTag::Kbd | HtmlTag::Samp),
                href: if *tag == HtmlTag::A {
                    attrs.get("href").map(|s| s.as_str()).or(style.href)
                } else {
                    style.href
                },
            };
            for &ch in &node.children {
                collect_inline_spans_depth(doc, ch, base_url, next_style, out, depth + 1);
            }
        }
        _ => {
            for &ch in &node.children {
                collect_inline_spans_depth(doc, ch, base_url, style, out, depth + 1);
            }
        }
    }
}

fn collect_plain_text(doc: &DomDocument, node_id: NodeId, out: &mut String) {
    collect_plain_text_depth(doc, node_id, out, 0);
}

fn collect_plain_text_depth(doc: &DomDocument, node_id: NodeId, out: &mut String, depth: usize) {
    if depth >= MAX_EXTRACT_DEPTH {
        return;
    }
    let Some(node) = doc.get(node_id) else {
        return;
    };
    match &node.kind {
        DomNodeKind::Text(t) => out.push_str(t),
        DomNodeKind::Element {
            tag: HtmlTag::Script | HtmlTag::Style,
            ..
        } => {}
        _ => {
            for &ch in &node.children {
                collect_plain_text_depth(doc, ch, out, depth + 1);
            }
        }
    }
}

fn collect_nav_links(doc: &DomDocument, root: NodeId, base_url: &str) -> Vec<(String, String)> {
    let mut links = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let DomNodeKind::Element {
            tag: HtmlTag::A,
            attrs,
            ..
        } = &node.kind
        {
            if let Some(href) = attrs.get("href") {
                let mut raw = String::new();
                collect_plain_text(doc, id, &mut raw);
                let lbl = normalize_typography(&normalize_ws(&decode_html_entities(&raw)));
                if !lbl.is_empty() && lbl.len() <= 28 {
                    links.push((lbl, resolve_url(base_url, href)));
                }
            }
            continue;
        }
        for &ch in node.children.iter().rev() {
            stack.push(ch);
        }
    }
    links
}

fn try_as_link_pill_bar(
    doc: &DomDocument,
    ul_id: NodeId,
    base_url: &str,
) -> Option<Vec<(String, String)>> {
    let ul = doc.get(ul_id)?;
    let mut pills = Vec::new();
    for &ch_id in &ul.children {
        let ch = doc.get(ch_id)?;
        if matches!(ch.kind, DomNodeKind::Text(ref t) if t.trim().is_empty()) {
            continue;
        }
        if !matches!(
            ch.kind,
            DomNodeKind::Element {
                tag: HtmlTag::Li,
                ..
            }
        ) {
            return None;
        }
        let mut spans = Vec::new();
        collect_inline_spans(doc, ch_id, base_url, InlineStyleCtx::default(), &mut spans);
        if spans.len() != 1 {
            return None;
        }
        let sp = &spans[0];
        let href = sp.href.as_ref()?;
        if sp.text.len() > 24 {
            return None;
        }
        pills.push((sp.text.clone(), href.clone()));
    }
    if (2..=12).contains(&pills.len()) {
        Some(pills)
    } else {
        None
    }
}

fn extract_simple_table(doc: &DomDocument, table_id: NodeId, base_url: &str) -> Vec<TableRow> {
    let mut rows = Vec::new();
    let mut stack = vec![table_id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let DomNodeKind::Element {
            tag: HtmlTag::Tr, ..
        } = &node.kind
        {
            let mut cells = Vec::new();
            let mut is_header = false;
            for &cell_id in &node.children {
                let Some(cnode) = doc.get(cell_id) else {
                    continue;
                };
                if let DomNodeKind::Element { tag, .. } = &cnode.kind
                    && (*tag == HtmlTag::Th || *tag == HtmlTag::Td)
                {
                    if *tag == HtmlTag::Th {
                        is_header = true;
                    }
                    let mut spans = Vec::new();
                    collect_inline_spans(
                        doc,
                        cell_id,
                        base_url,
                        InlineStyleCtx {
                            bold: *tag == HtmlTag::Th,
                            ..Default::default()
                        },
                        &mut spans,
                    );
                    cells.push(spans);
                }
            }
            if !cells.is_empty() && cells.len() <= 8 {
                rows.push(TableRow { is_header, cells });
            }
            continue;
        }
        for &ch in node.children.iter().rev() {
            stack.push(ch);
        }
    }
    rows
}

fn extract_search_form(
    doc: &DomDocument,
    form_id: NodeId,
    attrs: &std::collections::BTreeMap<String, String>,
) -> Option<(String, String, String, String)> {
    let action = attrs
        .get("action")
        .cloned()
        .unwrap_or_else(|| "https://lite.duckduckgo.com/lite/".to_string());
    let mut input_name: Option<String> = None;
    let mut placeholder = String::from("Search...");
    let mut submit_label = String::from("Search");

    let mut stack = vec![form_id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let DomNodeKind::Element { tag, attrs: ia, .. } = &node.kind {
            if *tag == HtmlTag::Input {
                let itype = ia
                    .get("type")
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_else(|| "text".to_string());
                if itype == "submit" {
                    if let Some(v) = ia.get("value")
                        && !v.trim().is_empty()
                    {
                        submit_label = normalize_typography(v.trim());
                    }
                } else if (itype == "text" || itype == "search") && input_name.is_none() {
                    input_name = Some(
                        ia.get("name")
                            .cloned()
                            .unwrap_or_else(|| "q".to_string()),
                    );
                    if let Some(ph) = ia.get("placeholder")
                        && !ph.trim().is_empty()
                    {
                        placeholder = normalize_typography(ph.trim());
                    }
                }
            } else if *tag == HtmlTag::Button {
                let mut raw = String::new();
                collect_plain_text(doc, id, &mut raw);
                let lbl = normalize_typography(&normalize_ws(&decode_html_entities(&raw)));
                if !lbl.is_empty() {
                    submit_label = lbl;
                }
            }
        }
        for &ch in node.children.iter().rev() {
            stack.push(ch);
        }
    }
    input_name.map(|name| (action, name, placeholder, submit_label))
}

fn extract_svg(
    doc: &DomDocument,
    svg_id: NodeId,
    attrs: &std::collections::BTreeMap<String, String>,
) -> Option<PageElement> {
    let mut view_w = attrs
        .get("width")
        .and_then(|s| parse_num(s))
        .unwrap_or(240.0);
    let mut view_h = attrs
        .get("height")
        .and_then(|s| parse_num(s))
        .unwrap_or(80.0);
    if let Some(vb) = attrs.get("viewbox").or_else(|| attrs.get("viewBox")) {
        let nums: Vec<f32> = vb
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
            view_w = nums[2];
            view_h = nums[3];
        }
    }

    let mut ops = Vec::new();
    let mut stack = vec![svg_id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get(id) else { continue };
        if let DomNodeKind::SvgElement { tag, attrs: sa, .. } = &node.kind {
            let fill = svg_color(sa.get("fill"), Rgba8::new(56, 189, 248, 255));
            let stroke = svg_color(sa.get("stroke"), Rgba8::TRANSPARENT);
            let sw = sa
                .get("stroke-width")
                .and_then(|s| parse_num(s))
                .unwrap_or(if stroke.a > 0 { 1.8 } else { 0.0 });
            match tag {
                SvgCoreTag::Rect => {
                    let x = sa.get("x").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let y = sa.get("y").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let w = sa.get("width").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let h = sa.get("height").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let rx = sa.get("rx").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    if w > 0.0 && h > 0.0 {
                        ops.push(SvgDrawOp::Rect {
                            x,
                            y,
                            w,
                            h,
                            rx,
                            fill,
                            stroke,
                            stroke_w: sw,
                        });
                    }
                }
                SvgCoreTag::Circle => {
                    let cx = sa.get("cx").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let cy = sa.get("cy").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let r = sa.get("r").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    if r > 0.0 {
                        ops.push(SvgDrawOp::Circle {
                            cx,
                            cy,
                            r,
                            fill,
                            stroke,
                            stroke_w: sw,
                        });
                    }
                }
                SvgCoreTag::Line => {
                    let x1 = sa.get("x1").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let y1 = sa.get("y1").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let x2 = sa.get("x2").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    let y2 = sa.get("y2").and_then(|s| parse_num(s)).unwrap_or(0.0);
                    ops.push(SvgDrawOp::Line {
                        x1,
                        y1,
                        x2,
                        y2,
                        stroke: if stroke.a > 0 { stroke } else { fill },
                        stroke_w: sw.max(1.5),
                    });
                }
                SvgCoreTag::Polygon | SvgCoreTag::Polyline => {
                    if let Some(pts_s) = sa.get("points") {
                        let nums: Vec<f32> = pts_s
                            .split(|c: char| c.is_ascii_whitespace() || c == ',')
                            .filter_map(|s| s.parse::<f32>().ok())
                            .collect();
                        let mut pts = Vec::new();
                        let mut i = 0;
                        while i + 1 < nums.len() {
                            pts.push((nums[i], nums[i + 1]));
                            i += 2;
                        }
                        if pts.len() >= 2 {
                            ops.push(SvgDrawOp::Polyline {
                                pts,
                                closed: *tag == SvgCoreTag::Polygon,
                                stroke: if stroke.a > 0 { stroke } else { fill },
                                stroke_w: sw.max(1.5),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        for &ch in node.children.iter().rev() {
            stack.push(ch);
        }
    }

    if ops.is_empty() {
        None
    } else {
        Some(PageElement::SvgCanvas {
            view_w: view_w.max(16.0),
            view_h: view_h.max(16.0),
            ops,
        })
    }
}

fn svg_color(val: Option<&String>, default: Rgba8) -> Rgba8 {
    let Some(s) = val else {
        return default;
    };
    let t = s.trim();
    if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("transparent") {
        return Rgba8::TRANSPARENT;
    }
    if let Some(ok) = parse_css_color(t) {
        return Rgba8::from_oklch(ok.l, ok.c, ok.h, ok.a);
    }
    default
}

fn parse_num(s: &str) -> Option<f32> {
    let clean = s
        .trim()
        .trim_end_matches("px")
        .trim_end_matches("pt")
        .trim_end_matches('%');
    clean.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Escapes untrusted text before interpolating into HTML error pages (prevents reflected XSS/HTMLi).
pub fn escape_html_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Strictly checks whether a `file://` path refers to the system welcome document (no `..`,
/// no arbitrary files, and rejects symlink swaps at `/usr/share/vectorux/welcome.html`).
pub fn is_allowlisted_welcome_path(path_str: &str) -> bool {
    if path_str.contains("..") || path_str.contains('\0') {
        return false;
    }
    let normalized = path_str.replace('\\', "/");
    if normalized != "/usr/share/vectorux/welcome.html" {
        return false;
    }
    let p = Path::new("/usr/share/vectorux/welcome.html");
    match fs::symlink_metadata(p) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                return false;
            }
            fs::canonicalize(p)
                .map(|c| c == p)
                .unwrap_or(false)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

/// Validates that a URL is strictly `http://` or `https://` with SSRF & flag-injection guards.
pub fn validate_http_url(url: &str) -> Result<&str, &'static str> {
    validate_media_url(url)
}

/// Resolves relative links against `base_url` cleanly (RFC 3986 subset, blocks remote -> `file://` LFI).
pub fn resolve_url(base_url: &str, href: &str) -> String {
    let h = href.trim();
    if h.is_empty() {
        return base_url.to_string();
    }
    let base_is_remote = base_url
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || base_url
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    if let Some(scheme) = extract_url_scheme(h) {
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            let rest = &h[scheme.len()..];
            if rest.starts_with("://") {
                return format!("{}{}", scheme.to_ascii_lowercase(), rest);
            }
            return String::new();
        }
        if scheme.eq_ignore_ascii_case("file") {
            if base_is_remote {
                // Block remote pages from triggering local file:// reads (LFI/SSRF).
                return String::new();
            }
            let rest = &h[scheme.len()..];
            if rest.starts_with("://") {
                return format!("file{rest}");
            }
        }
        // Reject unsupported schemes (`mailto:`, `ftp:`, `javascript:`, `data:`, etc.)
        return String::new();
    }
    if h.starts_with("//") {
        return format!("https:{h}");
    }
    if h.starts_with('-') {
        // Reject option-like strings when resolving against schemeless local bases.
        return String::new();
    }
    if let Some(scheme_end) = base_url.find("://") {
        let after = &base_url[scheme_end + 3..];
        let origin_end = after
            .find(['/', '?', '#'])
            .map(|i| scheme_end + 3 + i)
            .unwrap_or(base_url.len());
        let origin = &base_url[..origin_end];
        if h.starts_with('?') {
            let base_no_qf = base_url.split(['?', '#']).next().unwrap_or(base_url);
            return format!("{base_no_qf}{h}");
        }
        if h.starts_with('#') {
            let base_no_frag = base_url.split('#').next().unwrap_or(base_url);
            return format!("{base_no_frag}{h}");
        }
        let (h_path, h_suffix) = match h.find(['?', '#']) {
            Some(idx) => (&h[..idx], &h[idx..]),
            None => (h, ""),
        };
        let merged_path = if h_path.starts_with('/') {
            remove_dot_segments(h_path)
        } else {
            let path_part = &base_url[origin_end..];
            let path_clean = path_part.split(['?', '#']).next().unwrap_or(path_part);
            let dir = match path_clean.rfind('/') {
                Some(slash) => &path_clean[..=slash],
                None => "/",
            };
            remove_dot_segments(&format!("{dir}{h_path}"))
        };
        return format!("{origin}{merged_path}{h_suffix}");
    }
    String::new()
}

/// Normalizes user URL-bar entry: supports `file://`, `http(s)://`, bare domains, or web search.
pub fn normalize_url_or_search(raw: &str, base_url: &str) -> String {
    let t = raw.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("file://") {
        return t.to_string();
    }
    if t.starts_with('/') || t.starts_with("./") {
        return resolve_url(base_url, t);
    }
    if t.contains(' ') || !t.contains('.') {
        return format!("https://lite.duckduckgo.com/lite/?q={}", url_encode(t));
    }
    format!("https://{t}")
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            other => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{other:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod browser_security_tests {
    use super::*;

    #[test]
    fn adv_round1_browser_lfi_youtube_injection_and_form_encoding() {
        // 1. Only exact canonical /usr/share/vectorux/welcome.html is allowlisted
        assert!(is_allowlisted_welcome_path("/usr/share/vectorux/welcome.html"));
        assert!(!is_allowlisted_welcome_path("/tmp/welcome.html"));
        assert!(!is_allowlisted_welcome_path("/usr/share/vectorux/../etc/welcome.html"));
        assert!(!is_allowlisted_welcome_path("C:\\evil\\welcome.html"));

        // 2. YouTube URL check must NOT match query-string spoofing
        assert!(is_youtube_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(!is_youtube_url("https://evil.example/?x=://www.youtube.com"));

        // 3. Malicious videoId containing path/query chars rejected from ytInitialData
        let bad_html = r#"{"videoRenderer":{"videoId":"../../x?a=1","title":{"simpleText":"Evil"}}}"#;
        assert!(
            extract_youtube_cards_from_html(bad_html).is_empty(),
            "Non-alphanumeric videoId MUST be rejected"
        );
        let good_html = r#"{"videoRenderer":{"videoId":"dQw4w9WgXcQ","title":{"simpleText":"Good"}}}"#;
        assert_eq!(extract_youtube_cards_from_html(good_html).len(), 1);

        // 4. Form name encoding prevents query parameter smuggling
        assert_eq!(url_encode("q&admin=1"), "q%26admin%3D1");

        // 5. Round 2: resolve_url handles base URL with ?query/#frag without trailing '/'
        assert_eq!(
            resolve_url("https://example.com?foo=1", "/bar"),
            "https://example.com/bar"
        );
        assert_eq!(
            resolve_url("https://example.com#sec", "next.html"),
            "https://example.com/next.html"
        );
        // 6. Round 3: query-only and fragment-only links preserve final path segment per RFC 3986
        assert_eq!(
            resolve_url("https://example.com/app/search?q=old", "?q=new"),
            "https://example.com/app/search?q=new"
        );
        assert_eq!(
            resolve_url("https://example.com/app/doc?a=1#old", "#section2"),
            "https://example.com/app/doc?a=1#section2"
        );
        // 7. Round 4: RFC 3986 dot-segment normalization preserves query strings & rejects unsupported schemes
        assert_eq!(
            resolve_url("https://example.com/app/", "view?file=/./a.txt"),
            "https://example.com/app/view?file=/./a.txt"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b/page", "././next"),
            "https://example.com/a/b/next"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b/c", ".."),
            "https://example.com/a/"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b/c", "../d"),
            "https://example.com/a/d"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b", "HTTPS://other.example/c"),
            "https://other.example/c"
        );
        assert_eq!(
            resolve_url("https://example.com/docs/index.html", "mailto:ops@example.com"),
            ""
        );
    }
}
