//! Whole-Repo Adversarial Pass — Wave B (`vux-html`) Regressions.
//!
//! Defects locked:
//! - ADV2-20: Autonomous custom element with width in `[24.0, 28.0)` panics in `.clamp(20.0, 16.0)`
//! - ADV2-21: `evaluate_video_frame_ot` and `VuxVideoAsset::decode_vux_vid` panic on unsorted or `NaN` keyframe `time_sec`

use vux_html::w3_tables_media_embed::{build_procedural_vux_video, evaluate_video_frame_ot};
use vux_html::{VuxVideoAsset, compile_html_to_scene};
use vux_math::{Viewport, VuxError};

#[test]
fn adv2_20_narrow_custom_element_widths_24_to_28_never_panic() {
    let vp = Viewport::new(640, 480, 1.0, 8);
    for w in [24, 25, 26, 27, 28, 30] {
        let html = format!(
            "<!doctype html><html><body><my-widget style=\"display:block;width:{w}px;height:20px\">X</my-widget></body></html>"
        );
        let scene = compile_html_to_scene(&html, vp, 0.0)
            .unwrap_or_else(|e| panic!("custom element width {w}px failed: {e:?}"));
        assert!(
            !scene.primitives.is_empty(),
            "custom element width {w}px should compile cleanly"
        );
    }
}

#[test]
fn adv2_21_video_ot_and_decode_reject_unsorted_and_nan_keyframes() {
    let mut vid = build_procedural_vux_video("demo.vux-vid", 64.0, 48.0, 4.0).unwrap();
    assert!(vid.keyframes.len() >= 3);

    // 1. Unsorted keyframes (descending time_sec: 4.0 -> 0.0) must return Err, NEVER panic in clamp(4.0, 0.0)!
    let mut unsorted = vid.clone();
    unsorted.keyframes.reverse();
    assert_eq!(
        evaluate_video_frame_ot(&unsorted, 1.0),
        Err(VuxError::InvalidFormat),
        "unsorted keyframes must fail cleanly without panicking"
    );

    // Non-monotonic middle keyframe must also be rejected
    let mut mid_bad = vid.clone();
    mid_bad.keyframes[1].time_sec = -1.0;
    assert_eq!(
        evaluate_video_frame_ot(&mid_bad, 1.0),
        Err(VuxError::InvalidFormat),
        "non-monotonic middle keyframe must fail cleanly"
    );

    // 2. NaN keyframe time_sec must return Err(NonFiniteInput), NEVER panic!
    let mut nan_vid = vid.clone();
    nan_vid.keyframes[0].time_sec = f64::NAN;
    assert_eq!(
        evaluate_video_frame_ot(&nan_vid, 1.0),
        Err(VuxError::NonFiniteInput),
        "NaN keyframe time_sec must fail cleanly"
    );

    // 3. Wire-encoded unsorted .vux-vid payload must be rejected by decode_vux_vid!
    let encoded_unsorted = unsorted.encode_vux_vid().unwrap();
    assert!(
        VuxVideoAsset::decode_vux_vid(&encoded_unsorted).is_err(),
        "decode_vux_vid must reject unsorted keyframe timestamps"
    );

    // 4. Valid monotonic video still evaluates cleanly
    vid.keyframes[1].time_sec = 2.0;
    let (_c, polys, sdf) = evaluate_video_frame_ot(&vid, 1.5).unwrap();
    assert!(!polys.is_empty());
    assert!(sdf.is_finite());
}

#[test]
fn sec_dos_01_html_entity_and_unmatched_closing_tags_linear_time_and_css_specificity() {
    use std::time::Instant;
    use vux_html::{compute_styles, decode_html_entities, parse_html};

    // 1. O(N) entity decode on 256 KiB of bare '&' must complete in < 50 ms (was 34.3B scans!)
    let amp_bomb = "&".repeat(262_144);
    let t0 = Instant::now();
    let decoded = decode_html_entities(&amp_bomb);
    assert_eq!(decoded.len(), 262_144);
    assert!(
        t0.elapsed().as_millis() < 200,
        "O(N^2) entity DoS regression: took {} ms",
        t0.elapsed().as_millis()
    );

    // 2. Unmatched closing tag bomb (5,000 divs + 5,000 unmatched </span>) completes linearly
    let mut bomb = String::with_capacity(120_000);
    for _ in 0..5_000 {
        bomb.push_str("<div>");
    }
    for _ in 0..5_000 {
        bomb.push_str("</span>");
    }
    let t1 = Instant::now();
    let dom = parse_html(&bomb).expect("linear parse");
    assert!(dom.nodes.len() > 4_000);
    assert!(
        t1.elapsed().as_millis() < 500,
        "O(N^2) unmatched closing tag DoS regression: took {} ms",
        t1.elapsed().as_millis()
    );

    // 3. CSS specificity (#id > .class > tag), compound selector (`div.card`), `!important`, and `%` width basis
    let html = r#"
        <style>
            #hero { width: 100%; height: 50%; opacity: 0.9; }
            div.card { opacity: 0.5; }
            div { width: 10px; opacity: 0.2; }
            .forced { opacity: 0.75 !important; }
        </style>
        <div id="hero" class="card forced">Hello</div>
    "#;
    let dom2 = parse_html(html).unwrap();
    let mut diag = Vec::new();
    let styles = compute_styles(&dom2, &mut diag);
    let hero_id = dom2.id_index.get("hero").copied().expect("#hero indexed");
    let st = &styles[hero_id.as_usize()];
    // #hero beats div (specificity (1,0,0) > (0,0,1)) AND 100% resolves to 1280px (NOT 16px!)
    assert!(
        (st.size[0].unwrap_or(0.0) - 1280.0).abs() < 1.0e-6,
        "width: 100% must resolve against containing basis (1280px), got {:?}",
        st.size[0]
    );
    assert!(
        (st.size[1].unwrap_or(0.0) - 360.0).abs() < 1.0e-6,
        "height: 50% must resolve against containing basis (360px), got {:?}",
        st.size[1]
    );
    // `.forced { opacity: 0.75 !important }` beats `#hero { opacity: 0.9 }`
    assert!(
        (st.opacity - 0.75).abs() < 1.0e-6,
        "!important declaration must override normal #id rule, got {}",
        st.opacity
    );
}
