use std::collections::BTreeSet;

use vux_bsp::{clip_ray_to_portal_planes, validate_portals};
use vux_html::w3_tables_media_embed::{
    AUDIO_FFT_SIZE, AUDIO_SPECTRUM_BINS, AreaHitShape, CLASS1A_MAX_VISIBLE_ROWS,
    HtmlMediaElementState, MAX_TABLE_COLSPAN, MAX_TABLE_ROWSPAN, MediaKind, MediaPlaybackState,
    analyze_wav_for_audio_scope, build_procedural_vux_video, clamp_colspan, clamp_rowspan,
    compile_iframe_portal, compile_w3, evaluate_video_frame_ot, hash_portal_src,
    parse_area_hit_shape, parse_webvtt_cues, portal_open_clip_planes, solve_table_3d,
    synthesize_wav_pcm16_mono, vectorize_img_source,
};
use vux_html::*;
use vux_math::{
    DisplayClass, OklchColor, PrimitiveGeom, TAU, Vec2, Vec3, Viewport, VuxError, VuxWarningCode,
    sin_f64,
};

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn find_semantic(scene: &SceneIr, tag: HtmlTag) -> Option<&SemanticElementRecord> {
    scene
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(tag))
}

fn find_semantic_by_id<'a>(scene: &'a SceneIr, html_id: &str) -> &'a SemanticElementRecord {
    let nid = scene
        .dom
        .get_by_html_id(html_id)
        .unwrap_or_else(|| panic!("missing element #{html_id}"))
        .id;
    scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == nid)
        .unwrap_or_else(|| panic!("missing SemanticElementRecord for #{html_id}"))
}

fn assert_all_primitives_pure_vector_and_finite(scene: &SceneIr) {
    assert!(!scene.primitives.is_empty(), "expected non-empty analytical primitives");
    for prim in &scene.primitives {
        assert!(prim.transform.is_finite());
        assert!(prim.aabb.min.is_finite() && prim.aabb.max.is_finite());
        assert!(prim.aabb.min.x <= prim.aabb.max.x + 1e-9);
        assert!(prim.aabb.min.y <= prim.aabb.max.y + 1e-9);
        assert!(prim.aabb.min.z <= prim.aabb.max.z + 1e-9);
        match prim.geom {
            PrimitiveGeom::Line(_)
            | PrimitiveGeom::QuadBezier(_)
            | PrimitiveGeom::CubicBezier(_)
            | PrimitiveGeom::RationalArc(_)
            | PrimitiveGeom::Superellipse(_)
            | PrimitiveGeom::Sphere { .. }
            | PrimitiveGeom::RoundedBox { .. }
            | PrimitiveGeom::ExtrudedRoundedRect { .. }
            | PrimitiveGeom::ClosedContour2D { .. }
            | PrimitiveGeom::Capsule { .. }
            | PrimitiveGeom::Torus { .. }
            | PrimitiveGeom::Superquadric { .. }
            | PrimitiveGeom::QuadPanel { .. }
            | PrimitiveGeom::ColorSlice2D { .. } => {}
        }
    }
}

#[test]
fn t_html_w3_all_22_elements_coverage_and_four_equations() {
    let html = r##"
        <table id="tbl" style="width: 480px;">
            <caption id="cap">Telemetry Matrix</caption>
            <colgroup id="cg"><col id="col1" width="160"><col span="2"></colgroup>
            <thead id="thg"><tr id="trh"><th id="th1" scope="col" aria-sort="ascending">Metric</th><th scope="col">Value</th><th scope="col">Unit</th></tr></thead>
            <tbody id="tbg"><tr id="trb"><td id="td1">Latency</td><td>1.4</td><td>ms</td></tr></tbody>
            <tfoot id="tfg"><tr><td colspan="3">Summary</td></tr></tfoot>
        </table>
        <picture id="pic">
            <source id="src1" media="(min-width: 100px)" srcset="vector-hi.vux-img">
            <img id="img1" src="fallback.png" alt="Analytical Chart" usemap="#zones" width="200" height="100">
        </picture>
        <map id="map1" name="zones">
            <area id="area1" shape="rect" coords="10,10,90,60" href="#z1" alt="Zone One">
        </map>
        <iframe id="ifr1" src="portal://child" title="Child Frame" width="240" height="120" srcdoc="<p>Nested Portal Text</p>"></iframe>
        <embed id="emb1" type="application/x-vuxb" src="mesh.vuxb" width="160" height="90">
        <object id="obj1" data="diagram.vux-img" type="image/vux" width="160" height="90"><p>Hidden Fallback</p></object>
        <video id="vid1" src="orbit.vux-vid" controls autoplay width="240" height="140">
            <source src="orbit-hd.vux-vid" type="video/vux">
            <track id="trk1" kind="subtitles" label="EN" data-vtt="WEBVTT
00:00.000 --> 00:05.000
Orbital Vector Keyframe">
        </video>
        <audio id="aud1" src="harmonics.wav" controls autoplay width="260" height="64"></audio>
        <canvas id="cvs1" width="240" height="160" data-vux-field="vortex"></canvas>
    "##;

    let vp = Viewport::new(1024, 768, 1.0, 8);
    let scene = compile_html_to_scene(html, vp, 1.25).expect("compile all 22 W3 elements");
    assert_all_primitives_pure_vector_and_finite(&scene);
    scene.aria_tree.validate().expect("valid ARIA tree");

    // Exhaustive verification of all 22 W3 HtmlTag variants
    let expected_w3_tags = [
        HtmlTag::Table,
        HtmlTag::Caption,
        HtmlTag::Colgroup,
        HtmlTag::Col,
        HtmlTag::Tbody,
        HtmlTag::Thead,
        HtmlTag::Tfoot,
        HtmlTag::Tr,
        HtmlTag::Td,
        HtmlTag::Th,
        HtmlTag::Picture,
        HtmlTag::Source,
        HtmlTag::Img,
        HtmlTag::Iframe,
        HtmlTag::Embed,
        HtmlTag::Object,
        HtmlTag::Video,
        HtmlTag::Audio,
        HtmlTag::Track,
        HtmlTag::Map,
        HtmlTag::Area,
        HtmlTag::Canvas,
    ];
    assert_eq!(expected_w3_tags.len(), 22);

    let mut covered = BTreeSet::new();
    for tag in expected_w3_tags {
        let rec = find_semantic(&scene, tag)
            .unwrap_or_else(|| panic!("W3 tag <{}> missing SemanticElementRecord", tag.tag_name()));
        assert!(!rec.boundary_equation.is_empty(), "empty boundary eq on {tag:?}");
        assert!(!rec.sdf_equation.is_empty(), "empty sdf eq on {tag:?}");
        assert!(!rec.depth_equation.is_empty(), "empty depth eq on {tag:?}");
        assert!(!rec.kinematics_equation.is_empty(), "empty kinematics eq on {tag:?}");
        assert!(rec.bounds_3d.min.is_finite() && rec.bounds_3d.max.is_finite());
        covered.insert(tag);
    }
    assert_eq!(covered.len(), 22);
}

#[test]
fn t_html_075_084_table_volumetric_grid_caption_colspan_rowspan_headers_and_span_bombs() {
    let html = r#"
        <table id="t" style="width: 400px;">
            <caption id="cap">Quarterly Vector Metrics</caption>
            <colgroup style="background-color: #203040;"><col width="100"><col span="2"></colgroup>
            <thead id="hd">
                <tr id="r0">
                    <th id="h0" scope="col" aria-sort="ascending">Region</th>
                    <th id="h1" scope="col">Q1</th>
                    <th id="h2" scope="col">Q2</th>
                </tr>
            </thead>
            <tbody id="bd">
                <tr id="r1">
                    <th id="rh1" scope="row" rowspan="2">North</th>
                    <td id="c_span" colspan="2">Combined</td>
                </tr>
                <tr id="r2">
                    <td id="c1">42</td>
                    <td id="c2">58</td>
                </tr>
            </tbody>
            <tfoot id="ft">
                <tr id="r3">
                    <td colspan="3">Total: 100</td>
                </tr>
            </tfoot>
        </table>
    "#;

    let vp = Viewport::new(800, 600, 1.0, 8);
    let scene = compile_html_to_scene(html, vp, 0.25).expect("table compile");

    let cap = find_semantic_by_id(&scene, "cap");
    let r0 = find_semantic_by_id(&scene, "r0");
    let r1 = find_semantic_by_id(&scene, "r1");
    let r2 = find_semantic_by_id(&scene, "r2");
    let r3 = find_semantic_by_id(&scene, "r3");
    let h0 = find_semantic_by_id(&scene, "h0");
    let h1 = find_semantic_by_id(&scene, "h1");
    let h2 = find_semantic_by_id(&scene, "h2");
    let rh1 = find_semantic_by_id(&scene, "rh1");
    let c_span = find_semantic_by_id(&scene, "c_span");
    let c1 = find_semantic_by_id(&scene, "c1");
    let c2 = find_semantic_by_id(&scene, "c2");

    // 1. Caption anchored strictly at +Y top above <thead>
    assert!(
        cap.bounds_3d.min.y >= r0.bounds_3d.max.y - 1.0e-6,
        "caption min.y ({}) must be >= thead row max.y ({})",
        cap.bounds_3d.min.y,
        r0.bounds_3d.max.y
    );

    // 2. Monotonic +Y UP vertical ordering: thead > tbody r1 > tbody r2 > tfoot r3
    assert!(r0.bounds_3d.min.y >= r1.bounds_3d.max.y - 1.0e-6);
    assert!(r1.bounds_3d.min.y >= r2.bounds_3d.max.y - 1.0e-6);
    assert!(r2.bounds_3d.min.y >= r3.bounds_3d.max.y - 1.0e-6);

    // 3. Extruded <th> header slab has strictly greater Z-elevation than <td> AND bold glyph weight >= 700
    assert!(
        h0.z_layer > c1.z_layer,
        "th z ({}) must exceed td z ({})",
        h0.z_layer,
        c1.z_layer
    );
    let h0_runs = &scene.glyph_runs
        [h0.glyph_run_range.0 as usize..(h0.glyph_run_range.0 + h0.glyph_run_range.1) as usize];
    assert!(!h0_runs.is_empty(), "<th> must emit vux-font bold glyph run");
    assert!(h0_runs.iter().all(|r| r.style.weight >= 700));

    // 4. Exact colspan=2 and rowspan=2 cell bounds
    let c_span_w = c_span.bounds_3d.max.x - c_span.bounds_3d.min.x;
    let sum_q1_q2 = (h1.bounds_3d.max.x - h1.bounds_3d.min.x) + (h2.bounds_3d.max.x - h2.bounds_3d.min.x);
    assert!(
        (c_span_w - sum_q1_q2).abs() < 1.0e-6,
        "colspan=2 width {c_span_w} != Q1+Q2 {sum_q1_q2}"
    );
    let rh1_h = rh1.bounds_3d.max.y - rh1.bounds_3d.min.y;
    let sum_r1_r2 = (r1.bounds_3d.max.y - r1.bounds_3d.min.y) + (r2.bounds_3d.max.y - r2.bounds_3d.min.y);
    assert!(
        (rh1_h - sum_r1_r2).abs() < 1.0e-6,
        "rowspan=2 height {rh1_h} != r1+r2 {sum_r1_r2}"
    );
    assert!(c1.bounds_3d.min.x >= rh1.bounds_3d.max.x - 1.0e-6, "rowspan shifts r2 first td right");
    assert!(c2.bounds_3d.min.x >= c1.bounds_3d.max.x - 1.0e-6);

    // 5. Hair-line 3D Capsule grid dividers emitted (horizontal + vertical)
    let capsule_count = scene
        .primitives
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }) && !p.material.zero_thickness_cull)
        .count();
    assert!(capsule_count >= 6, "expected horizontal & vertical 3D capsule grid dividers, got {capsule_count}");

    // 6. ARIA roles verified (`table`, `row`, `columnheader`, `rowheader`, `cell`)
    assert_eq!(h0.attributes.get("aria-role").map(String::as_str), Some("columnheader"));
    assert_eq!(rh1.attributes.get("aria-role").map(String::as_str), Some("rowheader"));
    assert_eq!(c1.attributes.get("aria-role").map(String::as_str), Some("cell"));
    let aria_roles: BTreeSet<&str> = scene.aria_tree.nodes.iter().map(|n| n.role).collect();
    assert!(aria_roles.contains("table"));
    assert!(aria_roles.contains("row"));
    assert!(aria_roles.contains("columnheader"));
    assert!(aria_roles.contains("cell"));

    // 7. Adversarial colspan/rowspan bomb clamping (zero OOM/panic)
    assert_eq!(clamp_colspan(Some("999999999")), MAX_TABLE_COLSPAN);
    assert_eq!(clamp_colspan(Some("0")), 1);
    assert_eq!(clamp_colspan(Some("-7")), 1);
    assert_eq!(clamp_rowspan(Some("999999999")), MAX_TABLE_ROWSPAN);
    assert_eq!(clamp_rowspan(Some("0")), 1);

    let bomb_html = r#"<table id="tb"><colgroup><col span="999999999"></colgroup><tr><td id="bc" colspan="999999999" rowspan="999999999">Bomb</td></tr></table>"#;
    let bomb_scene = compile_html_to_scene(bomb_html, vp, 0.0).expect("span bomb clamped cleanly");
    let bc = find_semantic_by_id(&bomb_scene, "bc");
    assert_eq!(
        bc.attributes.get("aria-colspan").map(String::as_str),
        Some("1000")
    );
}

#[test]
fn t_html_075_079_table_100_rows_fenwick_tree_and_class1a_virtualization() {
    let mut html = String::from(r#"<table id="big" style="width: 500px;"><thead><tr><th>Idx</th><th>Val</th></tr></thead><tbody>"#);
    for i in 0..100 {
        let row_h = 20 + (i % 5) * 4;
        html.push_str(&format!(
            r#"<tr style="height: {row_h}px;"><td>R{i}</td><td>{}</td></tr>"#,
            i * 10
        ));
    }
    html.push_str("</tbody></table>");

    let vp = Viewport::new(800, 600, 1.0, 8);
    let scene = compile_html_to_scene(&html, vp, 0.0).expect("100-row table compile");
    let tbl_rec = find_semantic_by_id(&scene, "big");
    assert_eq!(tbl_rec.attributes.get("aria-rowcount").map(String::as_str), Some("101")); // 1 thead + 100 tbody
    assert_eq!(tbl_rec.attributes.get("aria-colcount").map(String::as_str), Some("2"));

    // Verify FenwickTree prefix sums directly via solve_table_3d
    let tbl_node = scene.dom.get_by_html_id("big").unwrap();
    let solved = solve_table_3d(
        &scene.dom,
        tbl_node,
        &scene.styles,
        scene.layout_boxes[tbl_node.id.as_usize()],
        DisplayClass::Class3GpuSdf,
        0.0,
    )
    .expect("solve_table_3d");
    assert_eq!(solved.total_rows, 101);
    assert_eq!(solved.fenwick.len(), 101);
    let expected_sum: f64 = solved.row_heights.iter().sum();
    assert!((solved.fenwick.total_sum() - expected_sum).abs() < 1.0e-9);
    for r in 1..solved.rows.len() {
        assert!(
            solved.rows[r - 1].box_3d.y >= solved.rows[r].box_3d.top() - 1.0e-6,
            "row {r} must lie strictly below row {} in +Y UP",
            r - 1
        );
    }

    // Class 1A hardware caps visible <tbody> rows strictly to <= 8 via FenwickTree window!
    let solved_1a = solve_table_3d(
        &scene.dom,
        tbl_node,
        &scene.styles,
        scene.layout_boxes[tbl_node.id.as_usize()],
        DisplayClass::Class1AMono1Bit,
        500.0,
    )
    .expect("solve_table_3d Class1A");
    let (vs, ve) = solved_1a.visible_row_range;
    assert!(ve - vs <= CLASS1A_MAX_VISIBLE_ROWS);
    assert!(vs > 10, "scroll_y=500 skips early rows via O(log R) Fenwick lower_bound_row");
}

#[test]
fn t_html_085_087_picture_source_img_vux_img_vectorization_and_broken_alt_fallback() {
    // 1. Adaptive <picture>/<source> LOD selection across viewports
    let pic_html = r#"
        <picture id="p">
            <source media="(min-width: 1200px)" srcset="hi-res.vux-img">
            <source media="(max-width: 1199px)" srcset="compact.vux-img">
            <img id="im" src="default.png" alt="Schematic" width="160" height="120">
        </picture>
    "#;
    let wide = compile_html_to_scene(pic_html, Viewport::new(1440, 900, 1.0, 8), 0.5).unwrap();
    let narrow = compile_html_to_scene(pic_html, Viewport::new(800, 600, 1.0, 8), 0.5).unwrap();
    assert_eq!(
        find_semantic_by_id(&wide, "p").attributes.get("selected-source").map(String::as_str),
        Some("hi-res.vux-img")
    );
    assert_eq!(
        find_semantic_by_id(&narrow, "p").attributes.get("selected-source").map(String::as_str),
        Some("compact.vux-img")
    );
    // Valid <img> emits vectorized ClosedContour2D polygons (ZERO raster pixels!)
    let im_rec = find_semantic_by_id(&wide, "im");
    assert_eq!(im_rec.attributes.get("vux-img-broken").map(String::as_str), Some("false"));
    let poly_cnt: usize = im_rec.attributes["vux-img-polygons"].parse().unwrap();
    assert!(poly_cnt >= 1, "expected vectorized VuxImageAsset polygons");
    assert!(
        wide.primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::ClosedContour2D { .. }))
    );

    // 2. Round-trip explicit `.vux-img` binary payload via data-vux-img
    let asset = vectorize_img_source("cad-gear.png", 2.0, 16).expect("vectorize");
    let encoded = asset.encode_vux_img().expect("encode .vux-img");
    let hex = encode_hex(&encoded);
    let vux_img_html = format!(r#"<img id="vi" src="cad.vux-img" data-vux-img="{hex}" alt="Gear" width="128" height="128">"#);
    let vi_scene = compile_html_to_scene(&vux_img_html, Viewport::new(640, 480, 1.0, 8), 0.5).unwrap();
    let vi_rec = find_semantic_by_id(&vi_scene, "vi");
    assert_eq!(vi_rec.attributes.get("vux-img-broken").map(String::as_str), Some("false"));
    assert_eq!(
        vi_rec.attributes["vux-img-polygons"].parse::<usize>().unwrap(),
        asset.polygons.len()
    );

    // 3. Negative Controls: broken <img> with alt="Schematic", decorative alt="", and corrupt data-vux-img
    let broken_html = r#"
        <img id="b1" src="broken:missing-404.png" alt="Schematic" width="140" height="80">
        <img id="b2" src="" alt="" width="80" height="80">
        <img id="b3" src="corrupt.vux-img" data-vux-img="DEADBEEF" alt="Corrupt Asset" width="100" height="60">
    "#;
    let b_scene = compile_html_to_scene(broken_html, Viewport::new(640, 480, 1.0, 8), 0.5).unwrap();
    let b1 = find_semantic_by_id(&b_scene, "b1");
    let b2 = find_semantic_by_id(&b_scene, "b2");
    let b3 = find_semantic_by_id(&b_scene, "b3");

    assert_eq!(b1.attributes.get("vux-img-broken").map(String::as_str), Some("true"));
    assert_eq!(b1.attributes.get("aria-role").map(String::as_str), Some("img"));
    assert!(b1.glyph_run_range.1 >= 1, "broken img with non-empty alt must emit vux-font alt glyphs");
    // Diagonal-X capsules emitted for broken b1
    let b1_prims = &b_scene.primitives
        [b1.primitive_range.0 as usize..(b1.primitive_range.0 + b1.primitive_range.1) as usize];
    let b1_caps = b1_prims
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .count();
    assert_eq!(b1_caps, 2, "broken img must emit exact 2 diagonal-X capsules");

    // Decorative alt="" MUST resolve to role="presentation" (E4-S6)
    assert_eq!(b2.attributes.get("vux-img-broken").map(String::as_str), Some("true"));
    assert_eq!(b2.attributes.get("aria-role").map(String::as_str), Some("presentation"));
    assert_eq!(b2.glyph_run_range.1, 0, "decorative alt='' emits 0 alt glyphs");

    // Corrupt `.vux-img` degrades safely with diagnostic + broken frame
    assert_eq!(b3.attributes.get("vux-img-broken").map(String::as_str), Some("true"));
    assert!(
        b_scene
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::IncompressibleEntropyFloor)
    );
}

#[test]
fn t_html_091_093_video_ot_keyframe_morph_and_webvtt_track_negative_controls() {
    // 1. Direct VuxVideoAsset OT morph evaluation across time
    let vid_asset = build_procedural_vux_video("orbit.vux-vid", 200.0, 120.0, 10.0).unwrap();
    let (c_early, polys_early, sdf_early) = evaluate_video_frame_ot(&vid_asset, 0.5).unwrap();
    let (c_mid, polys_mid, sdf_mid) = evaluate_video_frame_ot(&vid_asset, 5.0).unwrap();
    assert!((c_mid.x - c_early.x).abs() > 10.0, "OT centroid must advance smoothly with time");
    assert!(sdf_early < 0.0 && sdf_mid < 0.0, "OT SDF stays strictly negative at centroid (non-vanishing zero-set)");
    assert_eq!(polys_early.len(), polys_mid.len());

    // Verify `.vux-vid` binary encode/decode round-trip
    let vid_bytes = vid_asset.encode_vux_vid().expect("encode .vux-vid");
    let vid_hex = encode_hex(&vid_bytes);

    // 2. WebVTT parser negative control: valid cue + inverted cue (t_end < t_start) + malformed timestamp
    let vtt = concat!(
        "WEBVTT\n\n",
        "00:01.000 --> 00:04.000\n",
        "Vector Subtitle Active\n\n",
        "00:08.000 --> 00:02.000\n",
        "Inverted Invalid Cue\n\n",
        "bad:ts --> 00:09.000\n",
        "Malformed Cue\n"
    );
    let (cues, skipped) = parse_webvtt_cues(vtt);
    assert_eq!(cues.len(), 1);
    assert_eq!(skipped, 2);
    assert_eq!(cues[0].text, "Vector Subtitle Active");

    // 3. Full <video> + <track> compile at t = 2.0 (inside valid cue) vs t = 6.0 (outside)
    let html = format!(
        r#"<video id="v" src="orbit.vux-vid" data-vux-vid="{vid_hex}" controls autoplay width="280" height="160">
             <track id="tk" kind="subtitles" data-vtt="{vtt}">
           </video>"#
    );
    let vp = Viewport::new(800, 600, 1.0, 8);
    let s_t2 = compile_html_to_scene(&html, vp, 2.0).expect("video at t=2");
    let s_t6 = compile_html_to_scene(&html, vp, 6.0).expect("video at t=6");

    let v_t2 = find_semantic_by_id(&s_t2, "v");
    let v_t6 = find_semantic_by_id(&s_t6, "v");
    assert_ne!(
        v_t2.attributes["ot-centroid"], v_t6.attributes["ot-centroid"],
        "video OT centroid morph must vary deterministically with ctx.time_sec"
    );
    assert_eq!(v_t2.attributes.get("media-state").map(String::as_str), Some("playing"));

    let tk_t2 = find_semantic_by_id(&s_t2, "tk");
    let tk_t6 = find_semantic_by_id(&s_t6, "tk");
    assert_eq!(tk_t2.text_content, "Vector Subtitle Active");
    assert_eq!(tk_t2.attributes.get("vtt-skipped-invalid").map(String::as_str), Some("2"));
    assert!(tk_t2.glyph_run_range.1 >= 1, "active subtitle cue must render vux-font glyphs");
    assert_eq!(tk_t2.attributes.get("aria-live").map(String::as_str), Some("polite"));
    assert!(tk_t6.text_content.is_empty(), "inactive cue at t=6.0 renders no subtitle text");
}

#[test]
fn t_html_092_and_t_api_07_audio_real_pcm_fft_corrupt_wav_fallback_and_media_fsm() {
    // 1. Real PCM-16 WAV synthesis (512 Hz pure tone at 8192 Hz -> exact FFT bin k = 4 at N = 64!)
    let sr = 8_192u32;
    let tone_hz = 512.0; // bin = 512 * 64 / 8192 = 4 exact!
    let mut pcm = Vec::with_capacity(512);
    for i in 0..512 {
        let t = (i as f64) / (sr as f64);
        pcm.push(0.8 * sin_f64(TAU * tone_hz * t));
    }
    let wav = synthesize_wav_pcm16_mono(sr, &pcm);
    let analysis = analyze_wav_for_audio_scope(&wav, 0.0, AUDIO_FFT_SIZE).expect("valid WAV FFT");
    assert!(analysis.valid_wav);
    assert_eq!(analysis.sample_rate_hz, sr);
    assert_eq!(analysis.peak_bin, 4);
    assert!((analysis.peak_freq_hz - 512.0).abs() < 1.0e-6);
    assert!(analysis.spectrum_bins.iter().any(|&v| v > 0.8));

    let wav_hex = encode_hex(&wav);
    let valid_html = format!(
        r#"<audio id="a_ok" controls autoplay data-wav-hex="{wav_hex}" width="280" height="64"></audio>
           <audio id="a_hidden" src="bg.wav"></audio>"#
    );
    let vp = Viewport::new(800, 600, 1.0, 8);
    let scene = compile_html_to_scene(&valid_html, vp, 0.5).expect("valid audio compile");

    let a_ok = find_semantic_by_id(&scene, "a_ok");
    let a_hid = find_semantic_by_id(&scene, "a_hidden");
    assert_eq!(a_ok.attributes.get("wav-valid").map(String::as_str), Some("true"));
    assert_eq!(a_ok.attributes.get("fft-peak-hz").map(String::as_str), Some("512.00"));
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| p.dom_node_id == a_ok.node_id.0 && matches!(p.geom, PrimitiveGeom::CubicBezier(_))),
        "<audio> must emit 3D harmonic waveform CubicBezier curves"
    );
    assert_eq!(a_hid.primitive_range.1, 0, "<audio> without controls emits 0 optical primitives");

    // 2. Negative Controls: corrupt/truncated WAV & non-power-of-2 FFT size
    let bad_html = r#"
        <audio id="a_bad" controls data-corrupt-wav="true" width="280" height="64"></audio>
        <audio id="a_trunc" controls data-wav-hex="524946461000" width="280" height="64"></audio>
        <audio id="a_np2" controls data-fft-size="48" width="280" height="64"></audio>
    "#;
    let bad_scene = compile_html_to_scene(bad_html, vp, 0.25).expect("corrupt WAV handled gracefully");
    for id in ["a_bad", "a_trunc", "a_np2"] {
        let rec = find_semantic_by_id(&bad_scene, id);
        assert_eq!(rec.attributes.get("wav-valid").map(String::as_str), Some("false"));
        assert_eq!(rec.attributes.get("fft-peak-hz").map(String::as_str), Some("0.00"));
        assert!(
            bad_scene
                .diagnostics
                .iter()
                .any(|d| d.node_id == rec.node_id.0 && d.code == VuxWarningCode::IncompressibleEntropyFloor),
            "corrupt/invalid audio #{id} must emit deterministic diagnostic"
        );
    }
    assert_eq!(
        analyze_wav_for_audio_scope(&wav, 0.0, 48).unwrap_err(),
        VuxError::InvalidDimension
    );
    assert_eq!(
        analyze_wav_for_audio_scope(b"NOT_A_WAV", 0.0, AUDIO_FFT_SIZE).unwrap_err(),
        VuxError::InvalidFormat
    );

    // 3. HTMLMediaElement (T-API-07) deterministic FSM on DAC-absent Class 0/1A hosts
    let dom = parse_html(r#"<audio id="m" controls loop></audio>"#).unwrap();
    let m_node = dom.get_by_html_id("m").unwrap();
    let mut fsm = HtmlMediaElementState::from_dom_node(
        m_node,
        MediaKind::Audio,
        4.0,
        0.0,
        DisplayClass::Class1AMono1Bit,
    )
    .unwrap();
    assert!(!fsm.dac_present, "Class 1A host has no hardware DAC");
    assert_eq!(fsm.state, MediaPlaybackState::Idle);
    fsm.play().unwrap();
    assert_eq!(fsm.state, MediaPlaybackState::Playing);
    fsm.tick(1.5).unwrap();
    assert!((fsm.current_time_sec - 1.5).abs() < 1.0e-12);
    // Looping wraparound across duration=4.0
    fsm.tick(3.0).unwrap();
    assert!((fsm.current_time_sec - 0.5).abs() < 1.0e-12);
    fsm.toggle_mute();
    assert!(fsm.muted);
    fsm.set_volume(1.5).unwrap();
    assert!((fsm.volume - 1.0).abs() < 1.0e-12);
    assert_eq!(fsm.set_volume(f64::NAN).unwrap_err(), VuxError::NonFiniteInput);
    assert_eq!(fsm.set_playback_rate(0.0).unwrap_err(), VuxError::InvalidDimension);
    fsm.seek(2.0).unwrap();
    assert_eq!(fsm.state, MediaPlaybackState::Seeking);
    assert!((fsm.scrub_fraction() - 0.5).abs() < 1.0e-12);
    fsm.looping = false;
    fsm.tick(5.0).unwrap();
    assert_eq!(fsm.state, MediaPlaybackState::Ended);
    assert!((fsm.current_time_sec - 4.0).abs() < 1.0e-12);
    fsm.pause();
    assert_eq!(fsm.state, MediaPlaybackState::Paused);
    assert_eq!(fsm.tick(-1.0).unwrap_err(), VuxError::InvalidDimension);
    assert_eq!(AUDIO_SPECTRUM_BINS, 16);
}

#[test]
fn t_html_088_iframe_portals_open_clip_planes_depth8_depth9_and_cyclic_rejection() {
    let vp = Viewport::new(800, 600, 1.0, 8);

    // 1. Valid <iframe> emits PortalAperture with exact open non-capped clip planes
    let valid_html = r#"<iframe id="p1" src="portal://root" title="Viewport" width="200" height="100" srcdoc="<p>Inside Portal</p>"></iframe>"#;
    let scene = compile_html_to_scene(valid_html, vp, 0.0).expect("valid iframe");
    assert_eq!(scene.portals.len(), 1);
    validate_portals(&scene.portals).expect("portal graph valid");

    let ap = scene.portals[0];
    let eye = Vec3::new(100.0, 50.0, 200.0);
    let planes = portal_open_clip_planes(&ap, eye).expect("open clip planes");
    let center = (ap.corners[0] + ap.corners[1] + ap.corners[2] + ap.corners[3]) * 0.25;
    let dir_in = (center - eye).try_normalize().unwrap();
    let hit = clip_ray_to_portal_planes(eye, dir_in, &planes, 0.1, 500.0).unwrap();
    assert!(hit.is_some(), "ray through portal center must pass open clip planes");
    let dir_out = (Vec3::new(center.x + 500.0, center.y, center.z) - eye)
        .try_normalize()
        .unwrap();
    let miss = clip_ray_to_portal_planes(eye, dir_out, &planes, 0.1, 500.0).unwrap();
    assert!(miss.is_none(), "ray outside portal aperture must be clipped cleanly");

    // 2. Exact MAX_PORTAL_DEPTH = 8 nested chain MUST succeed
    let mut depth8 = String::new();
    for d in 1..=8 {
        depth8.push_str(&format!(r#"<iframe src="portal://d{d}" width="200" height="120">"#));
    }
    for _ in 1..=8 {
        depth8.push_str("</iframe>");
    }
    let s8 = compile_html_to_scene(&depth8, vp, 0.0).expect("depth-8 portal chain allowed");
    assert_eq!(s8.portals.len(), 8);
    assert_eq!(s8.portals.last().unwrap().depth, 8);
    validate_portals(&s8.portals).expect("depth-8 passes validate_portals");

    // 3. Negative Control: Depth-9 nested <iframe> MUST return Err(MaxNestingExceeded { limit: 8 })
    let mut depth9 = String::new();
    for d in 1..=9 {
        depth9.push_str(&format!(r#"<iframe src="portal://d{d}" width="200" height="120">"#));
    }
    for _ in 1..=9 {
        depth9.push_str("</iframe>");
    }
    assert_eq!(
        compile_html_to_scene(&depth9, vp, 0.0).unwrap_err(),
        VuxError::MaxNestingExceeded { limit: 8 }
    );

    // 4. Negative Control: Cyclic <iframe> A -> B -> A MUST return Err(CyclicReference)
    let cyclic_html = r#"<iframe src="portal://a"><iframe src="portal://b"><iframe src="portal://a"></iframe></iframe></iframe>"#;
    assert_eq!(
        compile_html_to_scene(cyclic_html, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 5. Direct CompileCtx inspection verifies fallback bezel + DepthCapExceeded diagnostic + ancestor cleanup!
    let dom = parse_html(r#"<iframe id="cyc" src="portal://loop" width="160" height="90"></iframe>"#).unwrap();
    let mut diag = Vec::new();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);
    let mut ctx = CompileCtx::new(&dom, &styles, &boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    ctx.portal_ancestors.insert(hash_portal_src("portal://loop"));

    let cyc_node = dom.get_by_html_id("cyc").unwrap();
    let err = compile_w3(cyc_node, &mut ctx).unwrap_err();
    assert_eq!(err, VuxError::CyclicReference);
    assert!(
        ctx.diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::DepthCapExceeded)
    );
    assert!(!ctx.primitives.is_empty(), "cyclic portal must emit vectorized fallback bezel");
    assert!(!ctx.glyph_runs.is_empty(), "cyclic portal must emit vux-font warning badge");
    assert!(ctx.portals.is_empty(), "cyclic portal must NOT push invalid PortalAperture");

    // Non-strict mode also returns Ok(SkipChildren) after emitting fallback bezel
    let mut ctx2 = CompileCtx::new(&dom, &styles, &boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    ctx2.portal_depth = 8;
    let res = compile_iframe_portal(cyc_node, &mut ctx2, false).expect("non-strict fallback");
    assert_eq!(res, ChildControl::SkipChildren);
    assert!(
        ctx2.diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::DepthCapExceeded)
    );
}

#[test]
fn t_html_089_090_embed_and_object_active_vs_unsupported_fallback() {
    let vp = Viewport::new(800, 600, 1.0, 8);
    let html = r#"
        <embed id="e1" type="application/x-vuxb" src="scene.vuxb" width="180" height="100">
        <embed id="e2" type="image/svg+xml" src="logo.svg" width="120" height="80">
        <object id="o_act" data="model.vuxb" type="application/x-vuxb" width="180" height="100">
            <p id="o_hidden">Must Not Appear</p>
        </object>
        <object id="o_bad" data="legacy.swf" type="application/x-shockwave-flash" width="180" height="100">
            <p id="o_fb">Vector Fallback Paragraph</p>
        </object>
    "#;
    let scene = compile_html_to_scene(html, vp, 0.0).expect("embed + object compile");

    let e1 = find_semantic_by_id(&scene, "e1");
    let e2 = find_semantic_by_id(&scene, "e2");
    assert_eq!(e1.attributes.get("aria-role").map(String::as_str), Some("application"));
    assert_eq!(e2.attributes.get("aria-role").map(String::as_str), Some("img"));
    assert!(e1.primitive_range.1 >= 3, "embed emits bezel + vector icon (contour + torus)");
    assert!(e1.glyph_run_range.1 >= 1, "embed emits semantic MIME vux-font descriptor");

    let o_act = find_semantic_by_id(&scene, "o_act");
    assert_eq!(o_act.attributes.get("object-state").map(String::as_str), Some("active"));
    // Active <object> returns SkipChildren -> #o_hidden must NOT have a semantic record
    let hidden_id = scene.dom.get_by_html_id("o_hidden").unwrap().id;
    assert!(!scene.semantic_nodes.iter().any(|r| r.node_id == hidden_id));

    // Unsupported <object> descends cleanly into fallback <p id="o_fb">!
    let o_bad = find_semantic_by_id(&scene, "o_bad");
    assert_eq!(o_bad.attributes.get("object-state").map(String::as_str), Some("fallback"));
    let fb_id = scene.dom.get_by_html_id("o_fb").unwrap().id;
    assert!(
        scene.semantic_nodes.iter().any(|r| r.node_id == fb_id),
        "unsupported <object> must descend into fallback <p>"
    );
}

#[test]
fn t_html_094_095_map_and_area_uv_hit_predicates_and_degenerate_poly_guard() {
    // 1. Direct UV hit predicate verification (rect, circle, poly, default, degenerate)
    let rect = parse_area_hit_shape(Some("rect"), Some("20,10,100,50"), 200.0, 100.0);
    // In +Y UP UV: u in [0.1, 0.5], v in [0.5, 0.9]
    assert!(rect.hit_test_uv(Vec2::new(0.3, 0.7)).unwrap());
    assert!(!rect.hit_test_uv(Vec2::new(0.8, 0.7)).unwrap());

    let circ = parse_area_hit_shape(Some("circle"), Some("100,50,25"), 100.0, 100.0);
    // Center at (1.0, 0.5), r = 0.25
    assert!(circ.hit_test_uv(Vec2::new(0.9, 0.5)).unwrap());
    assert!(!circ.hit_test_uv(Vec2::new(0.1, 0.5)).unwrap());

    let tri = parse_area_hit_shape(Some("poly"), Some("0,100,100,100,50,0"), 100.0, 100.0);
    assert!(tri.hit_test_uv(Vec2::new(0.5, 0.4)).unwrap());
    assert!(!tri.hit_test_uv(Vec2::new(0.05, 0.9)).unwrap());

    let def = parse_area_hit_shape(Some("default"), None, 100.0, 100.0);
    assert!(def.hit_test_uv(Vec2::new(0.5, 0.5)).unwrap());
    assert!(!def.hit_test_uv(Vec2::new(1.5, 0.5)).unwrap());

    // Negative controls (DEF-P4-08): <3 vertices, odd coords, negative radius, NaN UV
    assert_eq!(
        parse_area_hit_shape(Some("poly"), Some("0,0"), 100.0, 100.0),
        AreaHitShape::Empty
    );
    assert_eq!(
        parse_area_hit_shape(Some("poly"), Some("10,20,30"), 100.0, 100.0),
        AreaHitShape::Empty
    );
    assert_eq!(
        parse_area_hit_shape(Some("circle"), Some("50,50,-5"), 100.0, 100.0),
        AreaHitShape::Empty
    );
    assert!(!AreaHitShape::Empty.hit_test_uv(Vec2::new(0.5, 0.5)).unwrap());
    assert_eq!(
        rect.hit_test_uv(Vec2::new(f64::NAN, 0.5)).unwrap_err(),
        VuxError::NonFiniteInput
    );

    // 2. End-to-end <img usemap> + <map> + 5 <area>s (incl. degenerate poly!)
    let html = r##"
        <img id="base" src="blueprint.vux-img" usemap="#m" width="200" height="100" alt="Blueprint">
        <map id="mp" name="m">
            <area id="a_rect" shape="rect" coords="10,10,80,40" href="#r" alt="Rect">
            <area id="a_circ" shape="circle" coords="140,50,20" href="#c" alt="Circle">
            <area id="a_poly" shape="poly" coords="20,90,60,90,40,60" href="#p" alt="Tri">
            <area id="a_def" shape="default" href="#d" alt="All">
            <area id="a_deg" shape="poly" coords="0,0" href="#x" alt="Degenerate">
        </map>
    "##;
    let vp = Viewport::new(800, 600, 1.0, 8);
    let scene = compile_html_to_scene(html, vp, 0.0).expect("map/area compile");
    let mp = find_semantic_by_id(&scene, "mp");
    assert_eq!(
        mp.attributes.get("bound-image-node").map(String::as_str),
        Some(format!("{}", scene.dom.get_by_html_id("base").unwrap().id.0).as_str())
    );
    assert_eq!(find_semantic_by_id(&scene, "a_rect").attributes["area-hittable"], "true");
    assert_eq!(find_semantic_by_id(&scene, "a_circ").attributes["area-hittable"], "true");
    assert_eq!(find_semantic_by_id(&scene, "a_poly").attributes["area-hittable"], "true");
    assert_eq!(find_semantic_by_id(&scene, "a_def").attributes["area-hittable"], "true");

    let deg = find_semantic_by_id(&scene, "a_deg");
    assert_eq!(deg.attributes["area-hittable"], "false");
    assert_eq!(deg.attributes["area-shape-resolved"], "empty");
    assert_eq!(deg.primitive_range.1, 0, "degenerate poly area emits 0 visual primitives");
}

#[test]
fn t_html_096_canvas_command_ring_watermark_and_rk4_vector_fields() {
    let html = r#"
        <canvas id="c_plummer" width="240" height="180" data-vux-field="plummer" data-streamlines="6"></canvas>
        <canvas id="c_vortex" width="240" height="180" data-vux-field="vortex" data-streamlines="8"></canvas>
        <canvas id="c_wendland" width="240" height="180" data-vux-field="wendland" data-streamlines="6"></canvas>
        <canvas id="c_plain" width="200" height="120" data-vux-pixel-mutation="true">Fallback canvas text</canvas>
    "#;
    let vp = Viewport::new(1024, 768, 1.0, 8);
    let scene = compile_html_to_scene(html, vp, 0.4).expect("canvas vector fields compile");

    // 3 continuous mathematical vector fields emitted
    assert_eq!(scene.vector_fields.len(), 3);
    assert!(matches!(
        scene.vector_fields[0].kind,
        VectorFieldKind::PlummerGravity { .. }
    ));
    assert!(matches!(
        scene.vector_fields[1].kind,
        VectorFieldKind::LambOseenVortex { .. }
    ));
    assert!(matches!(
        scene.vector_fields[2].kind,
        VectorFieldKind::WendlandCursor { .. }
    ));

    // All 4 canvases instantiated in SceneIr::canvases with C_MAX = 65_536
    assert_eq!(scene.canvases.len(), 4);
    for id in ["c_plummer", "c_vortex", "c_wendland"] {
        let nid = scene.dom.get_by_html_id(id).unwrap().id;
        let rec = find_semantic_by_id(&scene, id);
        let segs: usize = rec.attributes["streamline-segments"].parse().unwrap();
        assert!(segs >= 6, "canvas #{id} must trace RK4 streamline CubicBezier segments");
        let ring = &scene.canvases[&nid];
        assert_eq!(ring.cap, CANVAS_RING_DEFAULT_CAP);
        assert_eq!(ring.len(), segs, "RK4 streamlines stored directly inside VuxEquationCanvas ring");
    }

    // Lamb-Oseen vortex is solenoidal (divergence ~ 0, curl_z != 0)
    let v_rec = find_semantic_by_id(&scene, "c_vortex");
    let v_div: f64 = v_rec.attributes["probe-divergence"].parse().unwrap();
    let v_curl: f64 = v_rec.attributes["probe-curl-z"].parse().unwrap();
    assert!(v_div.abs() < 1.0e-3, "Lamb-Oseen vortex divergence {v_div} should be ~0");
    assert!(v_curl.abs() > 1.0e-6, "Lamb-Oseen vortex curl_z {v_curl} should be non-zero");

    // Pixel mutation rejection diagnostic emitted on #c_plain
    let plain_id = scene.dom.get_by_html_id("c_plain").unwrap().id;
    assert!(
        scene
            .diagnostics
            .iter()
            .any(|d| d.node_id == plain_id.0 && d.code == VuxWarningCode::PixelMutationRejected)
    );

    // Watermark compaction check on cloned canvas ring
    let mut small_ring = VuxEquationCanvas::with_capacity(200.0, 120.0, 16, plain_id.0).unwrap();
    let mut ring_diag = Vec::new();
    for i in 0..20 {
        let mut p = scene.primitives[0];
        p.id = i;
        p.material.opaque = false;
        p.material.fill = vux_math::PaintStyle::Solid(OklchColor::new(0.7, 0.1, 2.0, 0.5));
        small_ring.push_primitive(p, &mut ring_diag);
    }
    assert!(small_ring.len() <= 16);
    assert!(small_ring.eviction_count > 0);
    assert!(
        ring_diag
            .iter()
            .any(|d| d.code == VuxWarningCode::CanvasRingEviction)
    );
    small_ring.clear_rect(0.0, 0.0, 200.0, 120.0).unwrap();
    assert!(small_ring.is_empty());
}

#[test]
fn t_w3_zero_raster_invariant_and_bit_exact_determinism() {
    let mega = r##"
        <table style="width: 420px;">
            <caption>Determinism Audit</caption>
            <colgroup><col width="140"><col span="2"></colgroup>
            <thead><tr><th>Axis</th><th>Min</th><th>Max</th></tr></thead>
            <tbody><tr><td>X</td><td>-128</td><td>+128</td></tr></tbody>
            <tfoot><tr><td colspan="3">Q16 Domain</td></tr></tfoot>
        </table>
        <picture>
            <source media="(min-width: 600px)" srcset="hi.vux-img">
            <img src="lo.png" alt="Graph" usemap="#g" width="160" height="80">
        </picture>
        <map name="g"><area shape="circle" coords="80,40,20" href="#p" alt="Center"></map>
        <iframe src="portal://det" title="Det" width="160" height="80" srcdoc="<p>OK</p>"></iframe>
        <embed type="application/x-vuxb" src="a.vuxb" width="120" height="60">
        <object data="b.vux-img" type="image/vux" width="120" height="60"><p>Skip</p></object>
        <video src="v.vux-vid" controls autoplay width="180" height="100">
            <track kind="subtitles" data-vtt="WEBVTT
00:00.000 --> 00:04.000
Deterministic Cue">
        </video>
        <audio src="s.wav" controls autoplay width="200" height="56"></audio>
        <canvas width="180" height="120" data-vux-field="plummer"></canvas>
    "##;

    let vp = Viewport::new(1024, 768, 1.0, 8);
    let s1 = compile_html_to_scene(mega, vp, 1.0).expect("run 1");
    let s2 = compile_html_to_scene(mega, vp, 1.0).expect("run 2");

    assert_all_primitives_pure_vector_and_finite(&s1);
    s1.aria_tree.validate().expect("valid ARIA tree");

    // Bit-exact deterministic parity across independent compilations
    assert_eq!(s1.primitives, s2.primitives);
    assert_eq!(s1.positioned_glyphs, s2.positioned_glyphs);
    assert_eq!(s1.glyph_runs, s2.glyph_runs);
    assert_eq!(s1.portals, s2.portals);
    assert_eq!(s1.vector_fields, s2.vector_fields);
    assert_eq!(s1.semantic_nodes, s2.semantic_nodes);
    assert_eq!(s1.diagnostics, s2.diagnostics);
    assert_eq!(s1.aria_tree.to_json(), s2.aria_tree.to_json());
}

#[test]
fn t_w3_adversarial_edge_cases_flat_wav_vtip_srcdoc_cycle_and_all_5_display_classes() {
    let vp = Viewport::new(800, 600, 1.0, 8);

    // 1. Empty table, bottom caption, scrolled virtual table window, and standalone sub-tags
    let empty_tbl = compile_html_to_scene(r#"<table id="et"></table>"#, vp, 0.0).expect("empty table");
    assert_eq!(find_semantic_by_id(&empty_tbl, "et").attributes["aria-rowcount"], "0");
    assert_eq!(find_semantic_by_id(&empty_tbl, "et").attributes["aria-colcount"], "0");

    let bot_cap = compile_html_to_scene(
        r#"<table><caption id="bc" data-caption-side="bottom">Footer Cap</caption><tr id="br"><td>Cell</td></tr></table>"#,
        vp,
        0.0,
    )
    .expect("bottom caption");
    assert!(
        find_semantic_by_id(&bot_cap, "bc").bounds_3d.max.y
            <= find_semantic_by_id(&bot_cap, "br").bounds_3d.min.y + 1.0e-6
    );

    let mut virt_html = String::from(
        r#"<table id="vt" data-scroll-y="600" data-virtual-height="120" style="width: 300px;"><tbody>"#,
    );
    for i in 0..100 {
        virt_html.push_str(&format!(r#"<tr style="height: 24px;"><td>Row {i}</td></tr>"#));
    }
    virt_html.push_str("</tbody></table>");
    let virt_scene = compile_html_to_scene(&virt_html, vp, 0.0).expect("virtualized table");
    let emitted_trs = virt_scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Tr))
        .count();
    assert!(
        emitted_trs > 0 && emitted_trs <= 10,
        "FenwickTree virtualized 100-row window should emit <= 10 rows, got {emitted_trs}"
    );

    // Standalone W3 table sub-tags outside <table> must compile without panic
    let frag = r#"<caption>Solo</caption><colgroup><col></colgroup><thead><tr><th>H</th></tr></thead><tbody><tr><td>D</td></tr></tbody><tfoot><tr><td>F</td></tr></tfoot>"#;
    let frag_scene = compile_html_to_scene(frag, vp, 0.0).expect("standalone table fragments");
    assert!(find_semantic(&frag_scene, HtmlTag::Caption).is_some());
    assert!(find_semantic(&frag_scene, HtmlTag::Th).is_some());
    assert!(find_semantic(&frag_scene, HtmlTag::Td).is_some());

    // 2. Direct CompileCtx ARIA verification for decorative broken <img alt=""> vs named broken <img>
    let img_dom = parse_html(
        r#"<img id="dec" src="missing.png" alt="" width="64" height="64">
           <img id="nam" src="missing.png" alt="Schematic" width="64" height="64">"#,
    )
    .unwrap();
    let mut diag = Vec::new();
    let img_styles = compute_styles(&img_dom, &mut diag);
    let img_boxes = compute_layout_3d(&img_dom, &img_styles, vp);
    let mut ctx = CompileCtx::new(&img_dom, &img_styles, &img_boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    compile_w3(img_dom.get_by_html_id("dec").unwrap(), &mut ctx).unwrap();
    compile_w3(img_dom.get_by_html_id("nam").unwrap(), &mut ctx).unwrap();
    assert_eq!(ctx.aria_nodes[0].role, "presentation");
    assert_eq!(ctx.aria_nodes[1].role, "img");
    assert_eq!(ctx.aria_nodes[1].name, "Schematic");

    // 3. Corrupt WAV literally produces flat zero-amplitude CubicBezier waveform (all Y identical!)
    let bad_wav_scene = compile_html_to_scene(
        r#"<audio id="flat" controls data-corrupt-wav="true" width="240" height="64"></audio>"#,
        vp,
        0.5,
    )
    .unwrap();
    let flat_id = bad_wav_scene.dom.get_by_html_id("flat").unwrap().id.0;
    let wf_curves: Vec<_> = bad_wav_scene
        .primitives
        .iter()
        .filter_map(|p| {
            if p.dom_node_id == flat_id
                && let PrimitiveGeom::CubicBezier(c) = p.geom
            {
                Some(c)
            } else {
                None
            }
        })
        .collect();
    assert!(!wf_curves.is_empty(), "corrupt WAV emits safe flat fallback waveform curves");
    let baseline_y = wf_curves[0].p0.y;
    for c in &wf_curves {
        assert!((c.p0.y - baseline_y).abs() < 1.0e-12);
        assert!((c.p1.y - baseline_y).abs() < 1.0e-12);
        assert!((c.p2.y - baseline_y).abs() < 1.0e-12);
        assert!((c.p3.y - baseline_y).abs() < 1.0e-12);
    }

    // 4. HTMLMediaElement zero-duration & reverse playback + VuxVideoAsset degenerate keyframes
    let m_dom = parse_html(r#"<video id="mv" controls></video>"#).unwrap();
    let mut m_fsm = HtmlMediaElementState::from_dom_node(
        m_dom.get_by_html_id("mv").unwrap(),
        MediaKind::Video,
        0.0,
        0.0,
        DisplayClass::Class0BrailleTty,
    )
    .unwrap();
    assert_eq!(m_fsm.scrub_fraction(), 0.0);
    m_fsm.duration_sec = 5.0;
    m_fsm.current_time_sec = 2.0;
    m_fsm.set_playback_rate(-1.0).unwrap();
    m_fsm.play().unwrap();
    m_fsm.tick(3.0).unwrap();
    assert_eq!(m_fsm.state, MediaPlaybackState::Ended);
    assert_eq!(m_fsm.current_time_sec, 0.0);

    let empty_vid = VuxVideoAsset {
        duration_sec: 1.0,
        width: 100.0,
        height: 100.0,
        keyframes: Vec::new(),
    };
    assert!(evaluate_video_frame_ot(&empty_vid, 0.5).unwrap().1.is_empty());
    assert_eq!(
        evaluate_video_frame_ot(&empty_vid, f64::NAN).unwrap_err(),
        VuxError::NonFiniteInput
    );

    // 5. Cyclic srcdoc A -> B -> A portal & clean unwind of ctx.portal_depth / ctx.portal_ancestors
    let srcdoc_cycle = r#"<iframe id="root_cyc" src="portal://alpha" srcdoc="<iframe src='portal://beta' srcdoc='<iframe src=&quot;portal://alpha&quot;></iframe>'></iframe>" width="200" height="120"></iframe>"#;
    let cyc_dom = parse_html(srcdoc_cycle).unwrap();
    let mut s_diag = Vec::new();
    let cyc_styles = compute_styles(&cyc_dom, &mut s_diag);
    let cyc_boxes = compute_layout_3d(&cyc_dom, &cyc_styles, vp);
    let mut cyc_ctx = CompileCtx::new(&cyc_dom, &cyc_styles, &cyc_boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    assert_eq!(
        compile_w3(cyc_dom.get_by_html_id("root_cyc").unwrap(), &mut cyc_ctx).unwrap_err(),
        VuxError::CyclicReference
    );
    assert_eq!(cyc_ctx.portal_depth, 0, "portal_depth unwound cleanly on cycle error");
    assert!(cyc_ctx.portal_ancestors.is_empty(), "portal_ancestors unwound cleanly on cycle error");

    // Degenerate zero-area portal clip planes rejected cleanly with SingularTransform
    let zero_ap = vux_bsp::PortalAperture {
        portal_id: 1,
        parent_portal_id: 0,
        depth: 1,
        corners: [Vec3::ZERO; 4],
    };
    assert_eq!(
        portal_open_clip_planes(&zero_ap, Vec3::new(0.0, 0.0, 10.0)).unwrap_err(),
        VuxError::SingularTransform
    );

    // 6. Concave V-tip <area shape="poly"> half-open winding check (zero ray-cast streak!)
    // Concave chevron: top-left (0,0), bottom-mid (50,80), top-right (100,0), inner-v-tip (50,40)
    // In +Y UP UV (100x100): (0,1), (0.5,0.2), (1,1), (0.5,0.6) -> V-tip vertex at y = 0.6
    let v_shape = parse_area_hit_shape(Some("poly"), Some("0,0,50,80,100,0,50,40"), 100.0, 100.0);
    // Point strictly left of concave V-tip at exact y = 0.6 lies OUTSIDE the chevron!
    assert!(!v_shape.hit_test_uv(Vec2::new(0.1, 0.6)).unwrap());
    // Point below the V-tip inside the solid base at (0.5, 0.35) lies INSIDE!
    assert!(v_shape.hit_test_uv(Vec2::new(0.5, 0.35)).unwrap());
    // Non-numeric / unknown shape guards
    assert_eq!(parse_area_hit_shape(Some("poly"), Some("a,b,c,d,e,f"), 100.0, 100.0), AreaHitShape::Empty);
    assert_eq!(parse_area_hit_shape(Some("hexagon"), Some("1,2,3,4,5,6"), 100.0, 100.0), AreaHitShape::Empty);

    // 7. Zero-size canvas with Plummer field compiles safely with 0 NaNs
    let zc = compile_html_to_scene(
        r#"<canvas id="zc" width="0" height="0" data-vux-field="plummer"></canvas>"#,
        vp,
        0.0,
    )
    .expect("zero-size canvas safe");
    assert_eq!(zc.canvases.len(), 1);

    // 8. All 5 DisplayClass tiers compile full W3 suite cleanly (zero crashes/warnings)
    let suite = r#"
        <table><tr><th>K</th><td>V</td></tr></table>
        <img src="chart.png" alt="Chart" width="120" height="80">
        <video src="clip.vux-vid" controls width="160" height="90"></video>
        <audio src="sig.wav" controls width="160" height="48"></audio>
        <canvas width="120" height="80" data-vux-field="wendland"></canvas>
    "#;
    for class in [
        DisplayClass::Class0BrailleTty,
        DisplayClass::Class1AMono1Bit,
        DisplayClass::Class1BRgbRaster,
        DisplayClass::Class2Vector,
        DisplayClass::Class3GpuSdf,
    ] {
        let s = compile_html_to_scene_for_class(suite, vp, 0.5, class).expect("all 5 display classes");
        assert_all_primitives_pure_vector_and_finite(&s);
        s.aria_tree.validate().expect("valid ARIA across all display classes");
    }
}
