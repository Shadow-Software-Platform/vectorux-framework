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
