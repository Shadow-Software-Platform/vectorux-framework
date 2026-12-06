//! End-to-End Deterministic Verification Suite for VectorUX OS 2.0 (`vux-desktop`).

use vux_desktop::{
    AppInstance, AppKind, BrowserState, DesktopState, InputMsg, KeyMods, MouseButton, PageElement,
    RawInputEvent, ThemeKind, VectorizedImage, WorkspaceId, eval_math_expr,
    extract_youtube_cards_from_html, keycode_to_char, normalize_typography, parse_ppm_p6_to_rgba8,
    render_desktop_braille, render_desktop_png, render_desktop_rgba8, resolve_url,
};

#[test]
fn desktop_solid_and_wireframe_are_deterministic_with_zero_z_buffer() {
    let mut s1 = DesktopState::new(1024, 768);
    let f1 = render_desktop_rgba8(&mut s1).expect("solid frame 1");
    let f2 = render_desktop_rgba8(&mut s1).expect("solid frame 2");
    assert_eq!(f1.sha256, f2.sha256, "solid render must be bit-exact");
    assert_eq!(f1.z_buffer_bytes, 0, "hardware Z-buffer must be 0 B");
    assert!(f1.primitives_drawn >= 40);
    assert!(f1.glyphs_drawn >= 200);

    s1.wireframe = true;
    let fw = render_desktop_rgba8(&mut s1).expect("wireframe frame");
    assert_eq!(fw.z_buffer_bytes, 0);
    assert_ne!(f1.sha256, fw.sha256, "wireframe must visibly change frame");
}

#[test]
fn desktop_png_export_all_4_themes_and_braille_tty_succeed() {
    let mut state = DesktopState::new(1024, 768);
    let mut hashes = Vec::new();
    for theme in ThemeKind::ALL {
        state.theme = theme;
        state.wireframe = theme == ThemeKind::PhosphorXRay;
        let (png, frame) = render_desktop_png(&mut state).expect("png export");
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(frame.z_buffer_bytes, 0);
        hashes.push(frame.sha256);
    }
    // Distinct themes produce distinct frames
    assert_ne!(hashes[0], hashes[2]);
    assert_ne!(hashes[0], hashes[3]);

    let braille = render_desktop_braille(&state, 80, 24).expect("braille tty");
    assert!(!braille.is_empty());
}

#[test]
fn interactive_start_menu_search_window_snap_and_all_8_apps_render() {
    let mut state = DesktopState::new(1280, 800);
    // Render once to populate hit_zones
    let _ = render_desktop_rgba8(&mut state).expect("initial render");
    assert!(!state.hit_zones.is_empty());

    // Open Start Menu by clicking Start button at (40, 777)
    state.handle_input(InputMsg::MouseMoveAbs {
        norm_x: 40.0 / 1279.0,
        norm_y: 777.0 / 799.0,
    });
    state.handle_input(InputMsg::MouseButton {
        button: MouseButton::Left,
        pressed: true,
    });
    state.handle_input(InputMsg::MouseButton {
        button: MouseButton::Left,
        pressed: false,
    });
    assert!(state.start_menu_open, "clicking Start button opens Start Menu");

    // Type "calc" + Enter in Start Menu -> launches Calculator!
    for code in [46u16, 30, 38, 46, RawInputEvent::KEY_ENTER] {
        state.handle_input(InputMsg::Key {
            code,
            pressed: true,
            repeat: false,
        });
        state.handle_input(InputMsg::Key {
            code,
            pressed: false,
            repeat: false,
        });
    }
    assert!(!state.start_menu_open);
    assert!(state.windows.iter().any(|w| w.kind == AppKind::Calc));

    // Spawn all remaining apps and verify every single one renders cleanly without panicking!
    for kind in AppKind::ALL {
        state.spawn_app(kind);
    }
    let frame = render_desktop_rgba8(&mut state).expect("all 8 apps render");
    assert_eq!(frame.z_buffer_bytes, 0);

    // Snap focused window left & switch workspace
    let fid = state.focused_window_id().expect("focused window");
    state.snap_window(fid, -1);
    let win = state.windows.iter().find(|w| w.id == fid).unwrap();
    assert!((win.w - 640.0).abs() < 1.0);

    state.handle_input(InputMsg::Key {
        code: RawInputEvent::KEY_LEFTCTRL,
        pressed: true,
        repeat: false,
    });
    state.handle_input(InputMsg::Key {
        code: RawInputEvent::KEY_LEFTALT,
        pressed: true,
        repeat: false,
    });
    state.handle_input(InputMsg::Key {
        code: 3, // '2'
        pressed: true,
        repeat: false,
    });
    assert_eq!(state.active_workspace, WorkspaceId(1));
}

#[test]
fn interactive_terminal_calc_browser_and_evdev_scancodes() {
    // 1. Scientific calculator parser using vux-math det_f64
    let v = eval_math_expr("sqrt(16) + 2^3 * (5 - 2)").expect("calc eval");
    assert!((v - 28.0).abs() < 1e-9);
    let trig = eval_math_expr("sin(pi/2) + cos(0)").expect("trig eval");
    assert!((trig - 2.0).abs() < 1e-9);

    // 2. Evdev 24-byte packet + QWERTY keycode decoding
    let mut pkt = [0u8; 24];
    pkt[16..18].copy_from_slice(&RawInputEvent::EV_KEY.to_le_bytes());
    pkt[18..20].copy_from_slice(&RawInputEvent::KEY_F2.to_le_bytes());
    pkt[20..24].copy_from_slice(&1i32.to_le_bytes());
    let ev = RawInputEvent::from_bytes_le(&pkt);
    assert_eq!(ev.ev_type, RawInputEvent::EV_KEY);
    assert_eq!(ev.code, RawInputEvent::KEY_F2);
    assert_eq!(keycode_to_char(30, KeyMods::default()), Some('a'));
    assert_eq!(
        keycode_to_char(
            30,
            KeyMods {
                shift: true,
                ..KeyMods::default()
            }
        ),
        Some('A')
    );

    // 3. Browser parses real HTML5 through vux-html: no CSS/JS leak, inline links, tables, forms, SVG, relative URLs!
    let mut br = BrowserState::default();
    let sample_html = r##"<!doctype html><html lang="en"><head>
        <title>Example Domain</title>
        <style>body{background:#fff;text-align:center;color:#000}</style>
        <script>console.log("MUST_NOT_LEAK_INTO_PAGE");</script>
    </head><body>
        <nav><a href="/intro/about">About</a><a href="./News/news">News</a></nav>
        <p>Read more at <a href="/docs/guide.html">Debian Guide &amp; Docs</a>.</p>
        <form action="/search" method="get"><input name="q" placeholder="Search"><button>Go</button></form>
        <table><tr><th>Col1</th><th>Col2</th></tr><tr><td>A</td><td>B</td></tr></table>
        <svg viewBox="0 0 100 40"><rect x="2" y="2" width="96" height="36" fill="#0ea5e9"/><circle cx="20" cy="20" r="10" fill="#fff"/></svg>
    </body></html>"##;
    br.load_html_direct("https://www.debian.org/index.html", sample_html);
    assert_eq!(br.title, "Example Domain");
    assert!(br.page_centered);
    assert!(
        br.elements.iter().any(|e| matches!(e, PageElement::Heading { level: 1, .. })),
        "title must promote to H1 when body lacks H1"
    );
    assert!(
        br.elements.iter().any(|e| matches!(e, PageElement::NavBar { links } if links.len() == 2 && links[0].1 == "https://www.debian.org/intro/about" && links[1].1 == "https://www.debian.org/News/news")),
        "navbar must preserve and resolve relative links"
    );
    assert!(
        br.elements.iter().any(|e| matches!(e, PageElement::Table { rows } if rows.len() == 2)),
        "HTML table must extract rows cleanly"
    );
    assert!(
        br.elements.iter().any(|e| matches!(e, PageElement::FormBox { input_name, .. } if input_name == "q")),
        "HTML search form must extract interactive input"
    );
    assert!(
        br.elements.iter().any(|e| matches!(e, PageElement::SvgCanvas { ops, .. } if ops.len() == 2)),
        "inline SVG must extract real analytical vector ops"
    );
    // Verify ZERO script/style text leaked into rendered elements
    let serialized = format!("{:?}", br.elements);
    assert!(!serialized.contains("MUST_NOT_LEAK_INTO_PAGE"), "script must never leak");
    assert!(!serialized.contains("background:#fff"), "style must never leak");
    assert!(serialized.contains("Debian Guide & Docs"), "HTML entities must decode");

    // Relative URL resolution
    assert_eq!(
        resolve_url("https://www.debian.org/intro/index.html", "/security/"),
        "https://www.debian.org/security/"
    );
    assert_eq!(
        resolve_url("https://www.debian.org/intro/index.html", "//en.wikipedia.org/wiki/Debian"),
        "https://en.wikipedia.org/wiki/Debian"
    );

    // Full desktop renders the upgraded browser cleanly
    let mut state = DesktopState::new(1280, 800);
    let bid = state.spawn_app(AppKind::Browser);
    if let Some(win) = state.windows.iter_mut().find(|w| w.id == bid) {
        win.app = AppInstance::Browser(br);
    }
    let frame = render_desktop_rgba8(&mut state).expect("render upgraded browser");
    assert_eq!(frame.z_buffer_bytes, 0);
}

#[test]
fn youtube_ytinitialdata_nested_tables_unicode_and_bfos_image_vectorization() {
    // 1. YouTube ytInitialData card extraction
    let yt_html = r#"<script>var ytInitialData = {"contents":{"videoRenderer":{"videoId":"5C_HPTJg5ek","title":{"runs":[{"text":"Rust in 100 Seconds"}]},"ownerText":{"runs":[{"text":"Fireship"}]},"lengthText":{"simpleText":"2:29"},"shortViewCountText":{"simpleText":"2.7M views"}}}};</script>"#;
    let cards = extract_youtube_cards_from_html(yt_html);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].video_id, "5C_HPTJg5ek");
    assert_eq!(cards[0].title, "Rust in 100 Seconds");
    assert_eq!(cards[0].channel, "Fireship");
    assert_eq!(cards[0].duration, "2:29");

    // 2. Smart Unicode typography -> crisp vux-font ASCII (0 .notdef boxes)
    assert_eq!(
        normalize_typography("the \u{201C}Website\u{201D}\u{2019}s \u{2014} guide\u{2026}"),
        "the \"Website\"'s -- guide..."
    );

    // 3. Nested layout table unwrapping (Hacker News style)
    let hn_html = r#"<html><head><title>Hacker News</title></head><body>
        <table><tr><td><table>
            <tr><td>1. <a href="https://example.org/a">Story One</a></td></tr>
            <tr><td>2. <a href="https://example.org/b">Story Two</a></td></tr>
        </table></td></tr></table>
    </body></html>"#;
    let mut br = BrowserState::default();
    br.load_html_direct("https://news.ycombinator.com", hn_html);
    let para_count = br
        .elements
        .iter()
        .filter(|e| matches!(e, PageElement::Paragraph { .. }))
        .count();
    assert!(para_count >= 2, "nested layout table rows must unwrap cleanly (got {para_count})");

    // 4. PPM P6 parsing + BFOS image vectorization via vux-html
    let mut ppm = b"P6\n4 4\n255\n".to_vec();
    for y in 0..4u8 {
        for x in 0..4u8 {
            ppm.extend_from_slice(&[x * 60, y * 60, 200]);
        }
    }
    let (w, h, rgba) = parse_ppm_p6_to_rgba8(&ppm).expect("ppm decode");
    assert_eq!((w, h), (4, 4));
    let vimg = VectorizedImage::from_rgba8("test://img".to_string(), &rgba, w, h, 16)
        .expect("BFOS vectorization");
    assert!(!vimg.patches.is_empty());
}
