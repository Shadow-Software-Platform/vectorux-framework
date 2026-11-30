use std::collections::BTreeSet;

use vux_font::{FontMode, FontStyle, TextDirection};
use vux_html::*;
use vux_math::{
    Aabb3D, ContourSeg2D, DisplayClass, GradientStop, OklchColor, PaintStyle, PrimitiveGeom,
    RenderPrimitive, SpringParams, SpringState, Transform3D, Vec2, Vec3, Viewport, VuxError,
    VuxWarningCode,
};

const WHATWG_JSON: &str = include_str!("../../../docs/specs/whatwg_html_elements.json");

fn extract_json_string_values(src: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\": \"");
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        let Some(end) = after.find('"') else {
            break;
        };
        out.push(String::from(&after[..end]));
        rest = &after[end + 1..];
    }
    out
}

#[test]
fn enum_counts_and_exact_bijection_with_whatwg_json() {
    assert_eq!(HtmlTag::ALL.len(), 116);
    assert_eq!(HTML_TAG_COUNT, 116);
    assert_eq!(InputType::ALL.len(), 22);
    assert_eq!(INPUT_TYPE_COUNT, 22);
    assert_eq!(SvgCoreTag::ALL.len(), 26);
    assert_eq!(SVG_CORE_TAG_COUNT, 26);
    assert_eq!(MathCoreTag::ALL.len(), 28);
    assert_eq!(MATH_CORE_TAG_COUNT, 28);

    // Verify 100% unique HtmlTag names & exact 12/62/22/15/5 workstream partition
    let mut html_set = BTreeSet::new();
    let mut ws_counts = [0usize; 6];
    for &tag in &HtmlTag::ALL {
        let name = tag.tag_name();
        assert!(html_set.insert(name), "duplicate HtmlTag name: {name}");
        assert_eq!(HtmlTag::from_str_lowercase(name), tag);
        assert_eq!(HtmlTag::try_from_str_lowercase(name), Some(tag));
        ws_counts[tag.workstream() as usize] += 1;
    }
    assert_eq!(ws_counts[1], 12);
    assert_eq!(ws_counts[2], 62);
    assert_eq!(ws_counts[3], 22);
    assert_eq!(ws_counts[4], 15);
    assert_eq!(ws_counts[5], 5);

    // Exact bijection against committed docs/specs/whatwg_html_elements.json
    let json_tags = extract_json_string_values(WHATWG_JSON, "tag");
    assert_eq!(json_tags.len(), 116);
    let mut seen_tags = BTreeSet::new();
    for raw in &json_tags {
        let parsed = HtmlTag::try_from_str_lowercase(raw)
            .unwrap_or_else(|| panic!("JSON tag '{raw}' missing from HtmlTag!"));
        assert_eq!(parsed.tag_name(), raw.as_str());
        assert!(seen_tags.insert(parsed));
    }
    assert_eq!(seen_tags.len(), 116);

    // Hyphenated autonomous custom elements
    assert_eq!(
        HtmlTag::from_str_lowercase("x-card"),
        HtmlTag::AutonomousCustomElement
    );
    assert_eq!(
        HtmlTag::from_str_lowercase("vux-slider-3d"),
        HtmlTag::AutonomousCustomElement
    );

    // Exact 22 InputType bijection against JSON
    let json_inputs = extract_json_string_values(WHATWG_JSON, "type");
    assert_eq!(json_inputs.len(), 22);
    let mut seen_inputs = BTreeSet::new();
    for raw in &json_inputs {
        let parsed = InputType::try_from_attr(raw)
            .unwrap_or_else(|| panic!("JSON input type '{raw}' missing from InputType!"));
        assert_eq!(parsed.attr_name(), raw.as_str());
        assert_eq!(InputType::from_attr(&raw.to_uppercase()), parsed);
        assert!(seen_inputs.insert(parsed));
    }
    assert_eq!(seen_inputs.len(), 22);
    assert_eq!(InputType::from_attr("nonexistent"), InputType::Text);

    // Exact 26 SvgCoreTag case-insensitive round-trip
    let mut svg_set = BTreeSet::new();
    for &st in &SvgCoreTag::ALL {
        let name = st.tag_name();
        assert!(svg_set.insert(name));
        assert_eq!(SvgCoreTag::from_str_case_insensitive(name), Some(st));
        assert_eq!(
            SvgCoreTag::from_str_case_insensitive(&name.to_lowercase()),
            Some(st)
        );
        assert_eq!(
            SvgCoreTag::from_str_case_insensitive(&name.to_uppercase()),
            Some(st)
        );
    }
    assert_eq!(
        SvgCoreTag::from_str_case_insensitive("linearGradient"),
        Some(SvgCoreTag::LinearGradient)
    );
    assert_eq!(
        SvgCoreTag::from_str_case_insensitive("clipPath"),
        Some(SvgCoreTag::ClipPath)
    );

    // Exact 28 MathCoreTag round-trip including Msubsup
    let mut math_set = BTreeSet::new();
    for &mt in &MathCoreTag::ALL {
        let name = mt.tag_name();
        assert!(math_set.insert(name));
        assert_eq!(MathCoreTag::from_str_lowercase(name), Some(mt));
    }
    assert_eq!(
        MathCoreTag::from_str_lowercase("msubsup"),
        Some(MathCoreTag::Msubsup)
    );

    // All 7 2025/2026 InteractiveApiFlags verified
    let doc = parse_html(
        r#"<button is="vux-btn" popovertarget="p" commandfor="d" contenteditable="true" draggable="true">X</button>
           <input type="checkbox" switch>
           <audio controls></audio>"#,
    )
    .unwrap();
    let mut combined = InteractiveApiFlag::NONE;
    for node in &doc.nodes {
        combined.insert(node.interactive_flags());
    }
    assert_eq!(combined, InteractiveApiFlag::ALL);
}

#[test]
fn iterative_parser_and_compiler_survive_depth_10000_without_stack_overflow() {
    let depth = 10_000usize;
    let mut html = String::with_capacity(depth * 11 + 16);
    for _ in 0..depth {
        html.push_str("<div>");
    }
    html.push_str("deep-leaf");
    for _ in 0..depth {
        html.push_str("</div>");
    }

    let mut diag = Vec::new();
    let doc = parse_html_with_diagnostics(&html, &mut diag).expect("depth-10000 parse");
    assert_eq!(doc.max_depth_observed, MAX_DOM_DEPTH);
    assert_eq!(doc.nodes.len(), depth + 2); // Document + 10_000 divs + 1 text
    assert!(diag.is_empty());

    // Full end-to-end iterative compilation (parse + style + 3D layout + dispatch + BSP + ARIA)
    let vp = Viewport::new(800, 600, 1.0, 8);
    let scene = compile_html_to_scene(&html, vp, 0.0).expect("depth-10000 compile");
    assert_eq!(scene.semantic_nodes.len(), depth);
    assert!(!scene.glyph_runs.is_empty());

    // Adversarial depth-10,050 bomb must clamp cleanly & emit DepthCapExceeded
    let mut bomb = String::with_capacity(10_050 * 11 + 16);
    for _ in 0..10_050 {
        bomb.push_str("<div>");
    }
    for _ in 0..10_050 {
        bomb.push_str("</div>");
    }
    let mut bomb_diag = Vec::new();
    let bomb_doc = parse_html_with_diagnostics(&bomb, &mut bomb_diag).expect("bomb parse");
    assert_eq!(bomb_doc.max_depth_observed, MAX_DOM_DEPTH);
    assert!(
        bomb_diag
            .iter()
            .any(|d| d.code == VuxWarningCode::DepthCapExceeded)
    );
}

#[test]
fn parser_handles_misnested_nul_entities_foreign_namespaces_and_vux_css_3d() {
    let html = concat!(
        "<!DOCTYPE html><!-- comment -->",
        "<style>.card { background-color: #112233; border-radius: 8px; }</style>",
        "<div id=\"root\" class=\"card\" style=\"width: 320px; height: 180px; depth: 12px; ",
        "padding: 10px 12px; margin: 4px; display: flex; flex-direction: column; gap: 6px; ",
        "grid-template-columns: 1fr 2fr 80px; color: #ffffff; border-width: 2px; ",
        "font-size: 20px; font-weight: 700; font-style: italic; z-index: 5; ",
        "translate-z: 4px; rotate-x: 15deg; rotate-y: 30deg; rotate-z: 45deg; ",
        "opacity: 0.9; visibility: visible; text-align: center; direction: rtl; ",
        "width: 1e309px; unknown-houdini-prop: 42;\">",
        "<b><i>Misnested &amp; &#x3C0;\0</b></i>",
        "<svg><defs><linearGradient id=\"g1\"><stop offset=\"0\"/></linearGradient></defs><path d=\"M0 0L10 10\"/></svg>",
        "<math><msubsup><mi>x</mi><mn>0</mn><mn>2</mn></msubsup></math>",
        "</div>"
    );

    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(html, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);

    let root_div = dom.get_by_html_id("root").expect("indexed #root");
    let st = &styles[root_div.id.as_usize()];
    assert_eq!(st.size[0], Some(320.0)); // 1e309px safely rejected, keeping 320px!
    assert_eq!(st.size[1], Some(180.0));
    assert_eq!(st.depth, Some(12.0));
    assert_eq!(st.vux_depth, 12.0);
    assert_eq!(st.padding, [10.0, 12.0, 10.0, 12.0]);
    assert_eq!(st.margin, [4.0; 4]);
    assert_eq!(st.display, CssDisplay::Flex);
    assert_eq!(st.flex_dir, FlexDirection::Column);
    assert_eq!(st.gap, [6.0, 6.0]);
    assert_eq!(st.grid_template_cols, vec![-1.0, -2.0, 80.0]);
    assert_eq!(st.border_radius, 8.0);
    assert_eq!(st.border_width, 2.0);
    assert_eq!(st.font_size, 20.0);
    assert_eq!(st.font_weight, 700);
    assert!(st.slant_rad > 0.1);
    assert_eq!(st.z_index, 5);
    assert_eq!(st.translate_z, 4.0);
    assert!(st.rotate_xyz_rad[0] > 0.25 && st.rotate_xyz_rad[1] > 0.5 && st.rotate_xyz_rad[2] > 0.75);
    assert!((st.opacity - 0.9).abs() < 1e-12);
    assert_eq!(st.visibility, CssVisibility::Visible);
    assert_eq!(st.text_align, TextAlign::Center);
    assert_eq!(st.direction, TextDirection::Rtl);
    assert!(st.transform.is_finite());

    // Unsupported CSS property emitted deterministic diagnostic
    assert!(
        diag.iter()
            .any(|d| d.code == VuxWarningCode::UnsupportedCssProperty)
    );

    // Foreign SVG & MathML nodes decoded into typed SvgElement / MathElement variants
    assert!(
        dom.nodes
            .iter()
            .any(|n| n.svg_tag() == Some(SvgCoreTag::LinearGradient))
    );
    assert!(dom.nodes.iter().any(|n| n.svg_tag() == Some(SvgCoreTag::Path)));
    assert!(
        dom.nodes
            .iter()
            .any(|n| n.math_tag() == Some(MathCoreTag::Msubsup))
    );

    // NUL byte sanitized and entities decoded
    let txt = dom.collect_text_content(root_div.id);
    assert!(txt.contains("Misnested & π\u{FFFD}"));
    assert!(!txt.contains('\0'));
}

fn make_test_prim(id: u32, x0: f64, y0: f64, x1: f64, y1: f64, alpha: f64) -> RenderPrimitive {
    let cx = 0.5 * (x0 + x1);
    let cy = 0.5 * (y0 + y1);
    let hx = 0.5 * (x1 - x0);
    let hy = 0.5 * (y1 - y0);
    RenderPrimitive {
        id,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::new(cx, cy, 0.0),
            half_extents_xy: [hx, hy],
            corner_radius: 0.0,
            half_depth_z: 0.0,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: Vec3::new(x0, y0, 0.0),
            max: Vec3::new(x1, y1, 0.0),
        },
        material: CompileCtx::solid_material(
            OklchColor::new(0.65, 0.12, 2.0, alpha),
            OklchColor::new(0.0, 0.0, 0.0, 0.0),
            0.0,
            0.0,
        ),
        portal_id: 0,
    }
}

#[test]
fn canvas_ring_10000_frame_zero_delta_ram_and_watermark_compaction() {
    let mut canvas = VuxEquationCanvas::new(400.0, 300.0).unwrap();
    assert_eq!(canvas.cap, CANVAS_RING_DEFAULT_CAP);
    assert_eq!(canvas.watermark_target(), 49_152);
    let initial_cap = canvas.capacity();
    assert_eq!(initial_cap, CANVAS_RING_DEFAULT_CAP);

    let mut diag = Vec::new();
    let sample = make_test_prim(0, 10.0, 10.0, 40.0, 40.0, 1.0);

    // 10,000 frames of draw + O(1) full clear_rect => Delta RAM == 0!
    for frame in 0..10_000u32 {
        canvas.clear_rect(0.0, 0.0, 400.0, 300.0).unwrap();
        assert_eq!(canvas.len(), 0);
        for k in 0..4u32 {
            let mut p = sample;
            p.id = frame * 4 + k;
            canvas.push_primitive(p, &mut diag);
        }
    }
    assert_eq!(canvas.capacity(), initial_cap, "Delta RAM must be 0!");
    assert_eq!(canvas.eviction_count, 0);

    // Non-finite / negative clear_rect rejection
    assert_eq!(
        canvas.clear_rect(f64::NAN, 0.0, 10.0, 10.0),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        canvas.clear_rect(0.0, 0.0, -5.0, 10.0),
        Err(VuxError::InvalidDimension)
    );

    // Stage 1 opaque occlusion culling: 100 small quads covered by 1 full opaque rect
    canvas.clear_rect(0.0, 0.0, 400.0, 300.0).unwrap();
    for i in 0..100u32 {
        canvas.push_primitive(make_test_prim(i, 10.0, 10.0, 50.0, 50.0, 1.0), &mut diag);
    }
    canvas.push_primitive(make_test_prim(999, 0.0, 0.0, 400.0, 300.0, 1.0), &mut diag);
    canvas.compact(&mut diag);
    assert_eq!(canvas.len(), 1);
    assert_eq!(canvas.eviction_count, 0);

    // Stage 2 watermark compaction <= 0.75 * C_MAX on 65,537 non-occluding semi-transparent strokes
    canvas.clear_rect(0.0, 0.0, 400.0, 300.0).unwrap();
    diag.clear();
    for i in 0..(CANVAS_RING_DEFAULT_CAP as u32 + 1) {
        let x = (i % 380) as f64;
        let y = ((i / 380) % 280) as f64;
        canvas.push_primitive(make_test_prim(i, x, y, x + 2.0, y + 2.0, 0.5), &mut diag);
    }
    assert_eq!(canvas.capacity(), initial_cap, "Capacity never exceeded C_MAX!");
    assert_eq!(canvas.len(), 49_152 + 1);
    assert_eq!(canvas.eviction_count, 16_384);
    assert!(
        diag.iter()
            .any(|d| d.code == VuxWarningCode::CanvasRingEviction)
    );

    // Analytical on-demand readback (zero persistent pixel buffer) & pixel mutation rejection
    let mut small = VuxEquationCanvas::with_capacity(8.0, 8.0, 16, 7).unwrap();
    small.push_primitive(make_test_prim(1, 0.0, 0.0, 8.0, 8.0, 1.0), &mut diag);
    let pixels = small.get_image_data_analytical(0, 0, 4, 4).unwrap();
    assert_eq!(pixels.len(), 4 * 4 * 4);
    assert!(pixels[3] == 255);
    small.reject_pixel_mutation(&mut diag);
    assert!(
        diag.iter()
            .any(|d| d.code == VuxWarningCode::PixelMutationRejected)
    );
}

#[test]
fn vectorizer_real_psnr_rmse_on_geometric_and_gradient_images_plus_codec() {
    // 1. Synthetic 32x32 4-quadrant geometric image -> exact RMSE == 0.0, PSNR == 120 dB in 4 polygons!
    let w = 32u32;
    let h = 32u32;
    let mut geom_rgba = vec![0u8; (w * h * 4) as usize];
    for py in 0..h {
        for px in 0..w {
            let off = ((py * w + px) * 4) as usize;
            let (r, g, b) = match (px < 16, py < 16) {
                (true, true) => (220, 40, 40),
                (false, true) => (40, 200, 70),
                (true, false) => (45, 90, 230),
                (false, false) => (235, 200, 40),
            };
            geom_rgba[off] = r;
            geom_rgba[off + 1] = g;
            geom_rgba[off + 2] = b;
            geom_rgba[off + 3] = 255;
        }
    }
    let asset_geom = vectorize_raster_rgba(w, h, &geom_rgba, 0.1, 64).unwrap();
    assert!(asset_geom.polygons.len() <= 4);
    assert!(
        asset_geom.rmse <= 1.0e-6,
        "Expected exact geometric RMSE ~0, got {}",
        asset_geom.rmse
    );
    assert_eq!(asset_geom.psnr_db, LOSSLESS_PSNR_DB);
    assert_eq!(asset_geom.primitives.len(), asset_geom.polygons.len());

    // 2. Synthetic 64x32 smooth single-hue gradient -> high measured PSNR with few polygons!
    let gw = 64u32;
    let gh = 32u32;
    let mut grad_rgba = vec![0u8; (gw * gh * 4) as usize];
    for py in 0..gh {
        for px in 0..gw {
            let off = ((py * gw + px) * 4) as usize;
            let v = ((px * 200) / (gw - 1) + 25) as u8;
            grad_rgba[off] = v;
            grad_rgba[off + 1] = v;
            grad_rgba[off + 2] = v;
            grad_rgba[off + 3] = 255;
        }
    }
    let asset_grad = vectorize_raster_rgba(gw, gh, &grad_rgba, 10.0, 16).unwrap();
    assert!(asset_grad.polygons.len() <= 16);
    assert!(
        asset_grad.psnr_db >= 35.0,
        "Expected gradient PSNR >= 35 dB, got {} dB (RMSE={})",
        asset_grad.psnr_db,
        asset_grad.rmse
    );

    // 3. Synthetic 64x16 multi-hue horizontal gradient (red -> blue) -> splits along hue shift!
    let rw = 64u32;
    let rh = 16u32;
    let mut hue_rgba = vec![0u8; (rw * rh * 4) as usize];
    for py in 0..rh {
        for px in 0..rw {
            let t = (px as f64) / ((rw - 1) as f64);
            let off = ((py * rw + px) * 4) as usize;
            hue_rgba[off] = ((1.0 - t) * 240.0) as u8;
            hue_rgba[off + 1] = 40;
            hue_rgba[off + 2] = (t * 240.0) as u8;
            hue_rgba[off + 3] = 255;
        }
    }
    let asset_hue = vectorize_raster_rgba(rw, rh, &hue_rgba, 25.0, 32).unwrap();
    assert!(asset_hue.polygons.len() >= 2);
    assert!(
        asset_hue.psnr_db >= 28.0,
        "Expected multi-hue PSNR >= 28 dB, got {} dB (RMSE={})",
        asset_hue.psnr_db,
        asset_hue.rmse
    );

    // 4. BFOS Lagrangian DP rate-distortion monotonicity check
    let bfos_fine = vectorize_raster(&geom_rgba, w, h, 10.0).unwrap();
    let bfos_coarse = vectorize_raster(&geom_rgba, w, h, 1.0e9).unwrap();
    assert!(bfos_coarse.polygons.len() <= bfos_fine.polygons.len());
    assert_eq!(bfos_coarse.polygons.len(), 1);
    assert_eq!(bfos_fine.polygons.len(), 4);

    // 5. .vux-img & .vux-vid binary codec round-trip + CRC32 tamper detection
    let encoded = asset_geom.encode_vux_img().unwrap();
    let decoded = VuxImageAsset::decode_vux_img(&encoded).unwrap();
    assert_eq!(decoded.polygons, asset_geom.polygons);
    assert_eq!(decoded.rmse, asset_geom.rmse);
    let mut corrupted = encoded.clone();
    corrupted[10] ^= 0xFF;
    assert_eq!(
        VuxImageAsset::decode_vux_img(&corrupted),
        Err(VuxError::ChecksumMismatch)
    );

    let vid = VuxVideoAsset {
        duration_sec: 1.0,
        width: 32.0,
        height: 32.0,
        keyframes: vec![VuxVideoKeyframe {
            time_sec: 0.0,
            centroid: Vec3::new(16.0, 16.0, 0.0),
            frame: asset_geom,
        }],
    };
    let vid_bytes = vid.encode_vux_vid().unwrap();
    let vid_dec = VuxVideoAsset::decode_vux_vid(&vid_bytes).unwrap();
    assert_eq!(vid_dec.keyframes.len(), 1);
    assert_eq!(vid_dec.keyframes[0].frame.polygons.len(), 4);

    // Invalid inputs cleanly rejected
    assert_eq!(
        vectorize_raster_rgba(0, 10, &[], 1.0, 8),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        vectorize_raster_rgba(2, 2, &[0u8; 4], 1.0, 8),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        vectorize_raster_rgba(1, 1, &[0, 0, 0, 255], f64::NAN, 8),
        Err(VuxError::NonFiniteInput)
    );
}

#[test]
fn fenwick_tree_and_layout3d_y_up_accuracy() {
    // 10,000 variable-height virtualized table rows
    let n = 10_000usize;
    let mut heights = Vec::with_capacity(n);
    for i in 0..n {
        heights.push(18.0 + ((i * 7) % 29) as f64);
    }
    let mut ft = FenwickTree::from_heights(&heights).unwrap();
    assert_eq!(ft.len(), n);

    let mut running = 0.0;
    for (i, &h) in heights.iter().enumerate() {
        running += h;
        if i % 37 == 0 || i == n - 1 {
            assert!((ft.prefix_sum(i) - running).abs() < 1.0e-7);
            assert!((ft.row_value(i) - h).abs() < 1.0e-7);
        }
    }

    // Point update verification
    ft.set(500, 100.0);
    heights[500] = 100.0;
    let expected_total: f64 = heights.iter().sum();
    assert!((ft.total_sum() - expected_total).abs() < 1.0e-6);

    // Exact lower_bound_row boundary verification
    let small = FenwickTree::from_heights(&[10.0, 20.0, 30.0]).unwrap();
    assert_eq!(small.lower_bound_row(0.0), 0);
    assert_eq!(small.lower_bound_row(9.999), 0);
    assert_eq!(small.lower_bound_row(10.0), 1);
    assert_eq!(small.lower_bound_row(29.999), 1);
    assert_eq!(small.lower_bound_row(30.0), 2);
    assert_eq!(small.lower_bound_row(59.999), 2);
    assert_eq!(small.lower_bound_row(60.0), 3);
    assert_eq!(small.visible_row_range(5.0, 20.0), (0, 2));

    // Right-handed +Y UP layout: first block sits ABOVE second block (higher Y!)
    let html = r#"<div id="a" style="height: 40px;">Top</div><div id="b" style="height: 40px;">Bottom</div>"#;
    let vp = Viewport::new(800, 600, 1.0, 8);
    let scene = compile_html_to_scene(html, vp, 0.0).unwrap();
    let a_id = scene.dom.get_by_html_id("a").unwrap().id;
    let b_id = scene.dom.get_by_html_id("b").unwrap().id;
    let box_a = scene.layout_boxes[a_id.as_usize()];
    let box_b = scene.layout_boxes[b_id.as_usize()];
    assert!(
        box_a.y > box_b.y,
        "Expected +Y UP ordering (a.y={} > b.y={})",
        box_a.y,
        box_b.y
    );

    // Degenerate viewports survive cleanly without NaN or panic
    for (w, h) in [(0, 0), (1, 1), (2, 2), (10_000, 1), (1, 10_000)] {
        let s = compile_html_to_scene("<p>Hi</p>", Viewport::new(w, h, 1.0, 8), 0.0).unwrap();
        assert!(s.aria_tree.validate().is_ok());
    }
}

#[test]
fn iso8601_leap_years_and_53_week_calendar_verification() {
    // Leap-year rules across century & 400-year boundaries
    assert!(is_leap_year(2000));
    assert!(is_leap_year(2020));
    assert!(!is_leap_year(2026));
    assert!(!is_leap_year(2100));
    assert!(!is_leap_year(1900));
    assert!(is_leap_year(2400));

    assert_eq!(days_in_month(2000, 2), 29);
    assert_eq!(days_in_month(2100, 2), 28);
    assert!(parse_iso_date("2000-02-29").is_some());
    assert!(parse_iso_date("2100-02-29").is_none());

    // Exact civil <-> ordinal day round-trip across 1,000 years
    for year in [1600, 1900, 1970, 2000, 2020, 2026, 2100, 2400] {
        for month in 1..=12u8 {
            for day in [1, 15, days_in_month(year, month)] {
                let d = civil_to_days(year, month, day).unwrap();
                assert_eq!(days_to_civil(d), IsoDate { year, month, day });
            }
        }
    }

    // Known reference dates & ISO weekdays
    assert_eq!(iso_weekday(1970, 1, 1), Some(4)); // Thursday
    assert_eq!(iso_weekday(2026, 1, 1), Some(4)); // Thursday
    assert_eq!(iso_weekday(2026, 11, 27), Some(5)); // Friday

    // Exact 53-week years
    assert_eq!(iso_weeks_in_year(2015), 53);
    assert_eq!(iso_weeks_in_year(2020), 53);
    assert_eq!(iso_weeks_in_year(2026), 53);
    assert_eq!(iso_weeks_in_year(2021), 52);
    assert_eq!(iso_weeks_in_year(2025), 52);
    assert_eq!(iso_weeks_in_year(2100), 52);

    assert_eq!(
        date_to_iso_week(2020, 12, 31),
        Some(IsoWeekDate {
            week_year: 2020,
            week: 53,
            weekday: 4
        })
    );
    assert_eq!(
        date_to_iso_week(2021, 1, 1),
        Some(IsoWeekDate {
            week_year: 2020,
            week: 53,
            weekday: 5
        })
    );
    assert_eq!(
        date_to_iso_week(2026, 12, 31),
        Some(IsoWeekDate {
            week_year: 2026,
            week: 53,
            weekday: 4
        })
    );
    assert_eq!(
        iso_week_to_monday(2026, 53),
        Some(IsoDate {
            year: 2026,
            month: 12,
            day: 28
        })
    );
    assert_eq!(parse_iso_week("2026-W53"), Some((2026, 53)));
    assert_eq!(parse_iso_week("2025-W53"), None);

    // Month grid verification for Nov 2026 (Nov 1 = Sunday col 6)
    let grid = month_calendar_grid(2026, 11).unwrap();
    assert_eq!(grid[0][6], Some(1));
    assert_eq!(grid[5][0], Some(30));
}

#[test]
fn aria_tree_enforces_zero_cleartext_password_guard_and_compile_ctx_builders() {
    let secret = "S3cr3t!Passphrase#2026";
    let html = format!(
        r#"<main>
             <label for="pw">Master Key</label>
             <input id="pw" type="password" value="{secret}">
             <input id="sw" type="checkbox" switch checked aria-label="Vector Mode">
             <button id="go">Launch</button>
           </main>"#
    );

    let vp = Viewport::new(1024, 768, 1.0, 8);
    let scene = compile_html_to_scene(&html, vp, 0.05).unwrap();
    assert!(scene.aria_tree.validate().is_ok());

    let rebuilt = build_aria_tree(&scene);
    assert!(rebuilt.validate().is_ok());
    let json = rebuilt.to_json();

    // CRITICAL SECURITY GUARD: Zero cleartext password bytes anywhere in ARIA, JSON, or Semantic AST!
    assert!(!json.contains(secret), "Cleartext password leaked into ARIA JSON!");
    for node in &rebuilt.nodes {
        assert!(!node.name.contains(secret));
        assert!(!node.value.contains(secret));
    }
    for sem in &scene.semantic_nodes {
        assert!(!sem.text_content.contains(secret));
        for val in sem.attributes.values() {
            assert!(!val.contains(secret), "Cleartext password leaked into SemanticElementRecord!");
        }
    }

    let pw_node = rebuilt
        .nodes
        .iter()
        .find(|n| n.is_password_masked)
        .expect("password ARIA node present");
    assert_eq!(pw_node.name, "Master Key");
    assert_eq!(pw_node.value.chars().count(), secret.chars().count());
    assert!(pw_node.value.chars().all(|c| c == PASSWORD_MASK_CHAR));

    let sw_node = rebuilt
        .nodes
        .iter()
        .find(|n| n.role == "switch")
        .expect("switch ARIA node present");
    assert_eq!(sw_node.states.checked, Some(true));

    // Verify CompileCtx rich primitive, font & spring helper builders
    let mut ctx = CompileCtx::new(
        &scene.dom,
        &scene.styles,
        &scene.layout_boxes,
        vp,
        0.1,
        DisplayClass::Class3GpuSdf,
    );
    let mat = CompileCtx::solid_material(
        OklchColor::new(0.7, 0.14, 2.4, 1.0),
        OklchColor::new(0.95, 0.02, 2.4, 1.0),
        1.5,
        1.0,
    );
    ctx.emit_extruded_rounded_rect(
        NodeId(1),
        Vec3::new(100.0, 100.0, 2.0),
        [40.0, 20.0],
        8.0,
        2.0,
        1.0,
        Transform3D::IDENTITY,
        mat,
    )
    .unwrap();
    ctx.emit_quad_bezier(
        NodeId(1),
        Vec3::ZERO,
        Vec3::new(10.0, 20.0, 0.0),
        Vec3::new(20.0, 0.0, 0.0),
        mat,
    )
    .unwrap();
    ctx.emit_cubic_bezier(
        NodeId(1),
        Vec3::ZERO,
        Vec3::new(5.0, 15.0, 0.0),
        Vec3::new(15.0, 15.0, 0.0),
        Vec3::new(20.0, 0.0, 0.0),
        mat,
    )
    .unwrap();
    ctx.emit_sphere(NodeId(1), Vec3::new(50.0, 50.0, 5.0), 12.0, mat)
        .unwrap();
    ctx.emit_capsule(
        NodeId(1),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(20.0, 0.0, 0.0),
        4.0,
        mat,
    )
    .unwrap();
    ctx.emit_torus(NodeId(1), Vec3::new(60.0, 60.0, 4.0), Vec3::Z, 24.0, 4.0, mat)
        .unwrap();
    ctx.emit_superquadric(
        NodeId(1),
        Vec3::new(80.0, 80.0, 4.0),
        Vec3::new(10.0, 8.0, 6.0),
        0.5,
        0.5,
        0,
        mat,
    )
    .unwrap();
    ctx.emit_closed_contour_2d(
        NodeId(1),
        &[
            ContourSeg2D::Line {
                p0: Vec2::new(0.0, 0.0),
                p1: Vec2::new(10.0, 0.0),
            },
            ContourSeg2D::Line {
                p0: Vec2::new(10.0, 0.0),
                p1: Vec2::new(5.0, 10.0),
            },
            ContourSeg2D::Line {
                p0: Vec2::new(5.0, 10.0),
                p1: Vec2::new(0.0, 0.0),
            },
        ],
        1.0,
        0.5,
        false,
        Transform3D::IDENTITY,
        mat,
    )
    .unwrap();
    let grad_paint = ctx
        .make_linear_gradient(
            Vec2::new(0.0, 0.0),
            Vec2::new(100.0, 0.0),
            &[
                GradientStop {
                    offset: 0.0,
                    color: OklchColor::new(0.4, 0.1, 1.0, 1.0),
                },
                GradientStop {
                    offset: 1.0,
                    color: OklchColor::new(0.8, 0.1, 3.0, 1.0),
                },
            ],
        )
        .unwrap();
    assert!(matches!(grad_paint, PaintStyle::LinearGradient { stops_len: 2, .. }));

    let span = ctx
        .emit_text_run(
            NodeId(1),
            "VectorUX 3D",
            Vec3::new(10.0, 20.0, 3.0),
            FontStyle {
                size_em: 16.0,
                weight: 600,
                slant_rad: 0.0,
                extrude_depth: 0.5,
                tracking: 0.0,
                mode: FontMode::Mode2MultiMasterClosed,
                direction: TextDirection::Ltr,
            },
            OklchColor::new(0.95, 0.01, 0.0, 1.0),
        )
        .unwrap()
        .expect("non-empty glyph run");
    assert_eq!(span.len, 11);

    let spring = ctx
        .emit_spring_state(
            NodeId(1),
            VuxElementKind::Html(HtmlTag::Button),
            InteractiveApiFlag::NONE,
            SpringParams {
                omega0: 18.0,
                zeta: 0.85,
                eps_pos: 1e-4,
                eps_vel: 1e-4,
            },
            SpringState::new(Vec3::new(0.0, 0.0, -4.0), Vec3::ZERO),
            4.0,
        )
        .unwrap();
    assert!(spring.settle_time_sec > 0.0 && spring.settle_time_sec.is_finite());
    assert!(spring.spring_current.pos.z.abs() < 4.0);
    assert_eq!(ctx.primitives.len(), 8);
    assert_eq!(ctx.interactive_states.len(), 1);
}

#[test]
fn adversarial_password_tamper_extreme_aspect_vectorizer_grid_flex_and_determinism() {
    // 1. Defense-in-depth ARIA password tamper detection & JSON re-masking
    let mut bad_tree = VuxAriaTree::default();
    bad_tree.root_indices.push(0);
    bad_tree.nodes.push(VuxAriaNode {
        dom_node_id: NodeId(1),
        role: "textbox",
        name: String::from("Pin"),
        value: String::from("987654"),
        states: AriaStates::default(),
        bounds_3d: Aabb3D {
            min: Vec3::ZERO,
            max: Vec3::new(100.0, 30.0, 2.0),
        },
        tab_index: Some(0),
        live_region: None,
        is_password_masked: true,
        wcag_contrast: Some(7.5),
        children: Vec::new(),
    });
    assert_eq!(bad_tree.validate(), Err(VuxError::InvalidFormat));
    let safe_json = bad_tree.to_json();
    assert!(!safe_json.contains("987654"));

    // 2. Extreme aspect ratios (1x1, 64x1, 1x64) + semi-transparent alpha in vectorizer
    let px1 = vectorize_raster_rgba(1, 1, &[120, 180, 240, 128], 0.1, 4).unwrap();
    assert_eq!(px1.polygons.len(), 1);
    assert!(px1.rmse <= 1.0e-6);

    let mut strip_h = vec![0u8; 64 * 4];
    for x in 0..64 {
        let off = x * 4;
        strip_h[off] = if x < 32 { 250 } else { 20 };
        strip_h[off + 1] = 80;
        strip_h[off + 2] = if x < 32 { 20 } else { 250 };
        strip_h[off + 3] = 255;
    }
    let asset_h = vectorize_raster_rgba(64, 1, &strip_h, 0.1, 8).unwrap();
    assert_eq!(asset_h.polygons.len(), 2);
    assert!(asset_h.rmse <= 1.0e-6);

    let asset_v = vectorize_raster_rgba(1, 64, &strip_h, 0.1, 8).unwrap();
    assert_eq!(asset_v.polygons.len(), 2);
    assert!(asset_v.rmse <= 1.0e-6);

    // 3. Grid track sizing (1fr 2fr 100px in 400px container -> 100, 200, 100) + Flex row order
    let layout_html = r#"
        <div id="grid" style="display: grid; width: 400px; grid-template-columns: 1fr 2fr 100px;">
            <div id="g1">A</div><div id="g2">B</div><div id="g3">C</div>
        </div>
        <div id="flex" style="display: flex; width: 300px; flex-direction: row-reverse;">
            <div id="f1" style="width: 100px;">First</div>
            <div id="f2" style="width: 100px;">Second</div>
        </div>
    "#;
    let vp = Viewport::new(800, 600, 1.0, 8);
    let s1 = compile_html_to_scene(layout_html, vp, 0.25).unwrap();
    let s2 = compile_html_to_scene(layout_html, vp, 0.25).unwrap();

    let g1 = s1.layout_boxes[s1.dom.get_by_html_id("g1").unwrap().id.as_usize()];
    let g2 = s1.layout_boxes[s1.dom.get_by_html_id("g2").unwrap().id.as_usize()];
    let g3 = s1.layout_boxes[s1.dom.get_by_html_id("g3").unwrap().id.as_usize()];
    assert!((g1.width - 100.0).abs() < 1e-6);
    assert!((g2.width - 200.0).abs() < 1e-6);
    assert!((g3.width - 100.0).abs() < 1e-6);

    let f1 = s1.layout_boxes[s1.dom.get_by_html_id("f1").unwrap().id.as_usize()];
    let f2 = s1.layout_boxes[s1.dom.get_by_html_id("f2").unwrap().id.as_usize()];
    assert!(f1.x > f2.x, "row-reverse places first child to the right of second");

    // 4. Bit-exact determinism across repeated compilations
    assert_eq!(s1.aria_tree.to_json(), s2.aria_tree.to_json());
    assert_eq!(s1.primitives, s2.primitives);
    assert_eq!(s1.positioned_glyphs, s2.positioned_glyphs);
    assert_eq!(s1.glyph_runs, s2.glyph_runs);

    // 5. Non-finite API boundary rejections
    assert_eq!(
        compile_html_to_scene("<p>Hi</p>", vp, f64::NAN).unwrap_err(),
        VuxError::NonFiniteInput
    );
    assert_eq!(
        compile_html_to_scene("<p>Hi</p>", Viewport::new(800, 600, f64::INFINITY, 8), 0.0)
            .unwrap_err(),
        VuxError::NonFiniteInput
    );
}
