//! Whole-Repo Adversarial Pass — Wave C (`vux-desktop`) Regressions & Systemic Property Tests.
//!
//! Defects locked:
//! - ADV2-43: `browser::extract_youtube_cards_from_html` & `extract_nested_text` UTF-8 byte-boundary panics
//! - ADV2-44: `browser` deep `<div>` stack overflow, `u8` list depth overflow on 260 `<ul>`, `parse_num` NaN/Inf, `resolve_url` query/fragment slash bug
//! - ADV2-45: `apps::eval_math_expr` stack overflow on deep parens + `EditorState::move_up/down/left` missing `ensure_valid_cursor()`
//! - ADV2-46: `compositor` `u32::MAX` OOM cap, `draw_rounded_rect` NaN clamp panic, `draw_cursor_overlay` OOB on undersized slice, `wm::handle_input` `MouseMoveAbs` NaN poisoning & tiny resize clamp
//! - ADV2-47: `media::downsample_rgba8` panic on `max_w < 4` or `w == 0` + `parse_ppm_p6_to_rgba8` huge dims
//! - ADV2-48: `ui` `VideoEmbed` unchecked cell indexing & `640x480` taskbar/start-menu bounds

use vux_desktop::apps::EditorState;
use vux_desktop::media::{downsample_rgba8, parse_ppm_p6_to_rgba8};
use vux_desktop::{
    AppInstance, BrowserState, DesktopState, InputMsg, LiveVideoPlayer, PageElement, Rgba8,
    VectorCanvas, VectorVideoFrame, eval_math_expr, extract_youtube_cards_from_html,
    render_desktop, resolve_url,
};

#[test]
fn adv2_43_youtube_extractor_utf8_boundaries_never_panic() {
    // Construct HTML where a multi-byte emoji straddles BOTH block_start+5500 AND pos+600 AND block_start+20!
    let pad_5500 = "😀".repeat(1400); // 5600 bytes of 4-byte emoji
    let pad_600 = "🚀".repeat(200); // 800 bytes of 4-byte emoji
    for offset in 0..4 {
        let lead = "a".repeat(offset);
        let html = format!(
            "{lead}\"videoRenderer\":{{\"videoId\":\"abcdefghijk\",\"title\":{{\"runs\":[{{\"text\":\"Hello Video\"}}],\"pad\":\"{pad_600}\"}}}}{pad_5500}"
        );
        let cards = extract_youtube_cards_from_html(&html);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].title, "Hello Video");
    }
    // Also test cursor += 20 landing inside multi-byte UTF-8 right after `"videoRenderer":{`
    let short_utf8 = "\"videoRenderer\":{€€€€€€€€€€";
    let _ = extract_youtube_cards_from_html(short_utf8);
}

#[test]
fn adv2_44_browser_deep_nesting_list_depth_nan_attrs_and_resolve_url() {
    // 1. Deep <div> nesting (4,000 levels) must NOT stack overflow!
    let deep_div = format!("{}hello{}", "<div>".repeat(4_000), "</div>".repeat(4_000));
    let mut br = BrowserState::default();
    br.load_html_direct("https://example.com/app", &deep_div);

    // 2. 280 nested <ul> must NOT overflow u8 list_depth!
    let deep_ul = format!("{}<li>item</li>{}", "<ul>".repeat(280), "</ul>".repeat(280));
    br.load_html_direct("https://example.com/list", &deep_ul);

    // 3. NaN/Inf progress/meter/svg attributes must never poison elements
    let nan_html = r#"<progress value="NaN" max="Inf"></progress><svg width="NaN" height="Inf"><rect x="NaN" y="0" width="10" height="10"/></svg>"#;
    br.load_html_direct("https://example.com/nan", nan_html);

    // 4. resolve_url must strip `?query` and `#fragment` BEFORE finding directory slash!
    assert_eq!(
        resolve_url("https://example.com/dir/page?next=/a/b/c", "sibling.html"),
        "https://example.com/dir/sibling.html",
        "resolve_url split inside ?query string!"
    );
    assert_eq!(
        resolve_url("https://example.com/dir/page#sec/sub", "sibling.html"),
        "https://example.com/dir/sibling.html",
        "resolve_url split inside #fragment!"
    );
}

#[test]
fn adv2_45_apps_eval_math_depth_limit_and_editor_cursor_guards() {
    // Deeply nested parentheses must return Err cleanly, NOT stack overflow!
    let deep_expr = format!("{}1{}", "(".repeat(2_000), ")".repeat(2_000));
    assert!(
        eval_math_expr(&deep_expr).is_err(),
        "deeply nested math expression must return Err cleanly"
    );

    // EditorState with empty lines or out-of-bounds cursor must NOT panic on move_up/down/left!
    let mut ed = EditorState::default();
    ed.lines.clear();
    ed.cursor_row = 99;
    ed.cursor_col = 99;
    ed.move_up();
    ed.move_down();
    ed.move_left();
    assert!(!ed.lines.is_empty());
    assert!(ed.cursor_row < ed.lines.len());
}

#[test]
fn adv2_46_compositor_and_wm_nan_oom_and_slice_guards() {
    // 1. VectorCanvas::new(u32::MAX, u32::MAX) must clamp cleanly instead of panicking with OOM!
    let mut canvas = VectorCanvas::new(u32::MAX, u32::MAX);
    assert!(canvas.width <= 7680 && canvas.height <= 4320);

    // 2. draw_rounded_rect with NaN radius/coords must NOT panic in .clamp()!
    canvas.draw_rounded_rect(
        10.0,
        10.0,
        100.0,
        50.0,
        f32::NAN,
        Rgba8::new(255, 255, 255, 255),
        Rgba8::new(0, 0, 0, 255),
        1.0,
        None,
    );
    canvas.draw_rounded_rect(
        f32::NAN,
        f32::INFINITY,
        100.0,
        50.0,
        5.0,
        Rgba8::new(255, 255, 255, 255),
        Rgba8::new(0, 0, 0, 255),
        1.0,
        None,
    );

    // 3. draw_cursor_overlay on undersized buffer must NOT panic OOB!
    let mut tiny_buf = vec![0u8; 16];
    VectorCanvas::draw_cursor_overlay(
        &mut tiny_buf,
        640,
        480,
        100.0,
        100.0,
        Rgba8::new(255, 255, 255, 255),
        Rgba8::new(0, 0, 0, 255),
    );

    // 4. DesktopState::handle_input MouseMoveAbs(NaN, Inf) must NOT poison cursor_x/cursor_y!
    let mut desk = DesktopState::new(640, 480);
    desk.handle_input(InputMsg::MouseMoveAbs {
        norm_x: f32::NAN,
        norm_y: f32::INFINITY,
    });
    assert!(
        desk.cursor_x.is_finite() && desk.cursor_y.is_finite(),
        "MouseMoveAbs(NaN) poisoned cursor: ({}, {})",
        desk.cursor_x,
        desk.cursor_y
    );
}

#[test]
fn adv2_47_media_downsample_and_ppm_bounds() {
    // max_w < 4 previously panicked in `.clamp(4, max_w)`!
    let rgba = vec![255u8; 16 * 16 * 4];
    let (nw, nh, out) = downsample_rgba8(&rgba, 16, 16, 2, 2);
    assert!(nw <= 2 && nh <= 2 && out.len() == (nw * nh * 4) as usize);

    // w == 0 or h == 0 must NOT divide by zero / panic
    let (zw, zh, zout) = downsample_rgba8(&[], 0, 0, 80, 56);
    assert_eq!((zw, zh, zout.len()), (0, 0, 0));

    // Malformed huge PPM header must return None cleanly
    assert!(parse_ppm_p6_to_rgba8(b"P6 99999999 99999999 255\n\x00").is_none());
}

#[test]
fn adv2_48_ui_video_embed_mismatched_cells_and_640x480_bounds() {
    let mut desk = DesktopState::new(640, 480);
    // Open start menu at 640x480 and verify render_desktop stays within [0..640, 0..480] with no offscreen negative y!
    desk.start_menu_open = true;
    // Inject a Browser with a VideoEmbed whose `cells` vec is shorter than `grid_w * grid_h` -> must NOT panic OOB!
    let mut br = BrowserState::default();
    br.elements.push(PageElement::VideoEmbed {
        source_url: "test.webm".to_string(),
        title: "Short Cells Test".to_string(),
    });
    br.video_player = Some(LiveVideoPlayer::from_static_frame_for_test(VectorVideoFrame {
        grid_w: 16,
        grid_h: 16,
        cells: vec![Rgba8::new(255, 255, 255, 255); 4], // deliberately truncated!
        frame_idx: 0,
        time_sec: 0.0,
        src_w: 16,
        src_h: 16,
        fps: 24.0,
    }));
    if let Some(w) = desk.windows.first_mut() {
        w.app = AppInstance::Browser(br);
    }
    let mut canvas = VectorCanvas::new(640, 480);
    render_desktop(&mut desk, &mut canvas);
    // Every hit zone on 640x480 must have finite coords and stay on-screen (y >= 0, x + w <= 640.5)!
    for (rect, _) in &desk.hit_zones {
        assert!(
            rect.x >= -0.5 && rect.y >= -0.5 && rect.x + rect.w <= 640.5 && rect.y + rect.h <= 480.5,
            "640x480 hit zone clipped offscreen: {:?}",
            rect
        );
    }
}

#[test]
fn sec_rce_01_blocks_ytdlp_flag_injection_file_lfi_and_reflected_html_xss() {
    use vux_desktop::browser::{escape_html_text, resolve_url, validate_http_url};
    use vux_desktop::media::{is_youtube_host, validate_media_url};

    // 1. Flag injection RCE payload (`--exec=calc#youtube.com`) MUST be rejected everywhere
    let rce_payload = "--exec=calc#youtube.com";
    assert!(validate_http_url(rce_payload).is_err());
    assert!(validate_media_url(rce_payload).is_err());
    assert!(!is_youtube_host(rce_payload));
    assert_eq!(resolve_url("local-page", rce_payload), "");

    // 2. Substring YouTube spoofing MUST fail strict authority check
    assert!(!is_youtube_host("https://evil.example/?ref=youtube.com"));
    assert!(!is_youtube_host("https://youtube.com.evil.example/watch?v=1"));
    assert!(is_youtube_host("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
    assert!(is_youtube_host("https://youtu.be/dQw4w9WgXcQ"));

    // 3. Remote HTTP(S) page linking to file:///etc/passwd MUST be blocked (LFI/SSRF)
    assert_eq!(
        resolve_url("https://attacker.example/page.html", "file:///etc/passwd"),
        ""
    );
    assert!(validate_http_url("file:///etc/passwd").is_err());
    assert!(validate_media_url("file:///etc/passwd").is_err());
    assert!(validate_http_url("gopher://127.0.0.1:6379/_INFO").is_err());

    // 4. Reflected HTML injection escaping
    let escaped = escape_html_text("<script>alert(\"x\")</script>'&");
    assert!(!escaped.contains('<') && !escaped.contains('>'));
    assert!(escaped.contains("&lt;script&gt;") && escaped.contains("&quot;"));
}
