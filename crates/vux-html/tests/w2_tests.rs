//! Exhaustive verification suite for Workstream 2 (`crates/vux-html/src/w2_sections_text.rs`):
//! ALL 62 HTML Living Standard section/text/list/inline/BiDi/Ruby/edit elements
//! (`T-HTML-W2-001`..`T-HTML-W2-062`) + `contenteditable` (`T-API-04`), right-handed `+Y UP`
//! geometry, thin-slab `ExtrudedRoundedRect` non-collapse, exact `\min_k f_sphere` dotted
//! underlines, authentic UAX #9 BiDi overrides/isolates, dynamic `<ruby>`/`<rt>` clearance,
//! UAX #29 grapheme-safe UTF-8 editing negative controls, and bit-exact determinism.

use std::collections::BTreeSet;

use vux_font::{FontStyle, notdef_glyph_idx};
use vux_html::w2_sections_text::{
    ContentEditableBuffer, compile_w2, compute_glyph_run_aabb_2d, eval_dotted_underline_sdf,
    format_ol_marker, step_line_break_y_up,
};
use vux_html::*;
use vux_math::{
    DisplayClass, PrimitiveGeom, Vec3, Viewport, VuxError, VuxWarningCode, sdf_capsule_f64,
    sdf_extruded_rounded_rect_f64, wcag_contrast_ratio,
};

fn default_vp() -> Viewport {
    Viewport::new(1280, 900, 1.0, 8)
}

fn find_semantic<'a>(scene: &'a SceneIr, id: &str) -> &'a SemanticElementRecord {
    let nid = scene
        .dom
        .get_by_html_id(id)
        .unwrap_or_else(|| panic!("missing DOM node #{id}"))
        .id;
    scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == nid)
        .unwrap_or_else(|| panic!("missing SemanticElementRecord for #{id}"))
}

fn run_codepoints(scene: &SceneIr, span: &vux_font::GlyphRunSpan) -> String {
    let start = span.start as usize;
    let end = start + (span.len as usize);
    scene.positioned_glyphs[start..end]
        .iter()
        .filter_map(|g| char::from_u32(g.codepoint))
        .collect()
}

fn full_w2_62_element_html() -> &'static str {
    r#"<body>
      <header id="hdr">
        <hgroup id="hg">
          <h1 id="h1">VectorUX Framework</h1>
          <h2 id="h2">Analytical 3D Typography</h2>
        </hgroup>
        <nav id="nav">
          <a id="lnk" href="https://vectorux.dev">Home</a>
        </nav>
      </header>
      <search id="srch"><span>Search</span></search>
      <main id="mn">
        <article id="art">
          <section id="sec">
            <h3 id="h3">Section Three</h3>
            <h4 id="h4">Subsection Four</h4>
            <h5 id="h5">Minor Five</h5>
            <h6 id="h6">Micro Six</h6>
            <p id="p1">
              Inline phrasing:
              <em id="em">emphasis</em>,
              <strong id="str">strong</strong>,
              <small id="sml">fine print</small>,
              <s id="st">obsolete</s>,
              <cite id="ct">VectorUX Spec</cite>,
              <q id="qt">exact geometry</q>,
              <dfn id="df">SDF</dfn>,
              <abbr id="ab" title="Signed Distance Field">SDF</abbr>,
              <data id="dt_el" value="2026">Year</data>,
              <time id="tm" datetime="2026-11-27">Today</time>,
              <code id="cd">f(p)</code>,
              <var id="vr">x</var>,
              <samp id="smp">OK</samp>,
              <kbd id="kb">Ctrl</kbd>,
              H<sub id="sb">2</sub>O,
              x<sup id="sp">2</sup>,
              <i id="it">italic</i>,
              <b id="bd">bold</b>,
              <u id="un">underlined</u>,
              <mark id="mk">highlighted</mark>,
              <span id="sn">span</span>,
              <bdi id="bi">שלום</bdi>,
              <bdo id="bo" dir="rtl">Hello</bdo>,
              <ins id="in" datetime="2026-11-27">added</ins>,
              <del id="dl_e" datetime="2026-11-27">removed</del>.
            </p>
            <p id="p_br">LineA<br id="br1">LineB<wbr id="wbr1">Tail</p>
            <ruby id="rb">漢<rt id="rt1">かん</rt><rp id="rp1">(</rp><rp id="rp2">)</rp></ruby>
            <hr id="hr1">
            <pre id="pr">  fn main() {}
    let z = 1;</pre>
            <blockquote id="bq" cite="https://vectorux.dev">Zero bitmaps, zero OS widgets.</blockquote>
            <ol id="ol1" reversed start="-5">
              <li id="oli1">First</li>
              <li id="oli2">Second</li>
            </ol>
            <ul id="ul1">
              <li id="uli1">Bullet</li>
            </ul>
            <menu id="mnu">
              <li id="mli1">Action</li>
            </menu>
            <dl id="dl1">
              <dt id="dt1">VectorUX</dt>
              <dd id="dd1">Equation-driven 3D UI framework</dd>
            </dl>
            <figure id="fig">
              <div id="dv" contenteditable="true">Editable</div>
              <figcaption id="fc">Figure 1: Analytical slab</figcaption>
            </figure>
          </section>
        </article>
        <aside id="asd">
          <address id="adr">VectorUX Labs</address>
        </aside>
      </main>
      <footer id="ftr">Footer</footer>
    </body>"#
}

#[test]
fn all_62_w2_elements_compile_with_equations_zero_rounded_box_and_valid_aria() {
    let scene = compile_html_to_scene(full_w2_62_element_html(), default_vp(), 0.0)
        .expect("all 62 W2 elements compile cleanly");

    // 1. Verify exact 62/62 W2 tag coverage in SemanticElementRecord AST
    let expected_w2: BTreeSet<HtmlTag> = HtmlTag::ALL
        .iter()
        .copied()
        .filter(|t| t.workstream() == 2)
        .collect();
    assert_eq!(expected_w2.len(), 62);

    let mut seen_w2: BTreeSet<HtmlTag> = BTreeSet::new();
    for rec in &scene.semantic_nodes {
        if let VuxElementKind::Html(tag) = rec.kind
            && tag.workstream() == 2
        {
            seen_w2.insert(tag);
        }
        // Every semantic record MUST carry all 4 non-empty symbolic mathematical equations
        assert!(
            !rec.boundary_equation.is_empty(),
            "empty boundary_equation on {:?}",
            rec.kind
        );
        assert!(
            !rec.sdf_equation.is_empty(),
            "empty sdf_equation on {:?}",
            rec.kind
        );
        assert!(
            !rec.depth_equation.is_empty(),
            "empty depth_equation on {:?}",
            rec.kind
        );
        assert!(
            !rec.kinematics_equation.is_empty(),
            "empty kinematics_equation on {:?}",
            rec.kind
        );
        assert!(rec.bounds_3d.min.is_finite() && rec.bounds_3d.max.is_finite());
    }
    let missing: Vec<HtmlTag> = expected_w2.difference(&seen_w2).copied().collect();
    assert!(
        missing.is_empty(),
        "Missing W2 tags from Semantic AST: {missing:?}"
    );
    assert_eq!(seen_w2.len(), 62);

    // 2. CRITICAL DEF-P4-02 INVARIANT: ZERO isotropic RoundedBox anywhere across all 62 W2 elements!
    let mut extruded_count = 0usize;
    for prim in &scene.primitives {
        assert!(
            !matches!(prim.geom, PrimitiveGeom::RoundedBox { .. }),
            "Forbidden isotropic RoundedBox emitted on prim id={} dom={}",
            prim.id,
            prim.dom_node_id
        );
        if let PrimitiveGeom::ExtrudedRoundedRect {
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
            ..
        } = prim.geom
        {
            extruded_count += 1;
            // Every emitted ExtrudedRoundedRect MUST satisfy exact SDF preconditions!
            let d_center = sdf_extruded_rounded_rect_f64(
                Vec3::ZERO,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            )
            .expect("valid ExtrudedRoundedRect SDF at origin");
            assert!(
                d_center < 0.0,
                "ExtrudedRoundedRect collapsed at center: d={d_center}"
            );
            let d_top = sdf_extruded_rounded_rect_f64(
                Vec3::new(0.0, half_extents_xy[1], 0.0),
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            )
            .expect("valid ExtrudedRoundedRect SDF at top edge");
            assert!(
                d_top.abs() <= 1.0e-12,
                "ExtrudedRoundedRect top boundary drift: {d_top}"
            );
        }
    }
    assert!(
        extruded_count >= 20,
        "Expected >= 20 ExtrudedRoundedRect slabs across 62 elements, got {extruded_count}"
    );

    // 3. Valid ARIA tree and non-empty vector glyph runs
    assert!(scene.aria_tree.validate().is_ok());
    assert!(!scene.glyph_runs.is_empty());
    assert!(!scene.positioned_glyphs.is_empty());
}

#[test]
fn thin_slabs_kbd_mark_code_pre_blockquote_nav_use_extruded_rounded_rect_without_collapse() {
    let html = r##"
      <article id="art">
        <nav id="nav"><a href="#x">NavLink</a></nav>
        <section id="sec">
          <search id="srch">Find</search>
          <blockquote id="bq">Quote text</blockquote>
          <pre id="pre">  fn f() {}</pre>
          <figure id="fig"><figcaption>Cap</figcaption></figure>
          <p>
            <kbd id="kbd">Esc</kbd>
            <code id="code">x + 1</code>
            <mark id="mark">Important</mark>
            <samp id="samp">stdout</samp>
          </p>
        </section>
      </article>
    "##;
    let scene = compile_html_to_scene(html, default_vp(), 0.05).unwrap();

    // Every single slab element MUST emit at least one ExtrudedRoundedRect and zero RoundedBox
    for id in [
        "art", "nav", "sec", "srch", "bq", "pre", "fig", "kbd", "code", "mark", "samp",
    ] {
        let rec = find_semantic(&scene, id);
        let start = rec.primitive_range.0 as usize;
        let end = start + (rec.primitive_range.1 as usize);
        let prims = &scene.primitives[start..end];
        let slabs: Vec<_> = prims
            .iter()
            .filter(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. }))
            .collect();
        assert!(
            !slabs.is_empty(),
            "#{id} failed to emit ExtrudedRoundedRect slab!"
        );
        for s in &slabs {
            if let PrimitiveGeom::ExtrudedRoundedRect {
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
                ..
            } = s.geom
            {
                // Verify strict non-collapse near the thin top edge (where isotropic f_rbox fails!)
                let d_inside_top = sdf_extruded_rounded_rect_f64(
                    Vec3::new(0.0, half_extents_xy[1] - 1.0e-3, 0.0),
                    half_extents_xy,
                    corner_radius,
                    half_depth_z,
                    bevel_radius,
                )
                .unwrap();
                assert!(
                    d_inside_top < 0.0,
                    "#{id} thin slab collapsed near top edge: d={d_inside_top}"
                );
            }
        }
    }

    // <kbd> MUST emit dual-slab beveled 3D keycap (base + top) + keycap tap spring
    let kbd_rec = find_semantic(&scene, "kbd");
    let kbd_prims = &scene.primitives
        [kbd_rec.primitive_range.0 as usize..(kbd_rec.primitive_range.0 + kbd_rec.primitive_range.1) as usize];
    let kbd_slabs = kbd_prims
        .iter()
        .filter(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. }))
        .count();
    assert_eq!(kbd_slabs, 2, "<kbd> must emit base + top ExtrudedRoundedRect slabs");
    let kbd_spring = scene
        .interactive_states
        .get(&kbd_rec.node_id.0)
        .expect("<kbd> spring state present");
    assert_eq!(kbd_spring.spring_params.omega0, 32.0);
    assert_eq!(kbd_spring.spring_params.zeta, 0.78);

    // <blockquote> MUST emit left vertical accent Capsule bar (zero_thickness_cull == false)
    let bq_rec = find_semantic(&scene, "bq");
    let bq_prims = &scene.primitives
        [bq_rec.primitive_range.0 as usize..(bq_rec.primitive_range.0 + bq_rec.primitive_range.1) as usize];
    let bq_bar = bq_prims
        .iter()
        .find(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .expect("<blockquote> missing left vertical accent bar capsule");
    assert!(!bq_bar.material.zero_thickness_cull);
    if let PrimitiveGeom::Capsule { a, b, .. } = bq_bar.geom {
        assert!((a.x - b.x).abs() < 1e-9, "<blockquote> accent bar must be vertical");
        assert!(b.y >= a.y);
    }

    // <mark> MUST pair highlighter slab underneath WCAG-AAA dark text (z_text > z_slab)
    let mk_rec = find_semantic(&scene, "mark");
    let mk_slab = &scene.primitives[mk_rec.primitive_range.0 as usize];
    let mk_run = &scene.glyph_runs[mk_rec.glyph_run_range.0 as usize];
    assert!(mk_run.transform.m[2][3] > mk_slab.aabb.min.z);
    if let vux_math::PaintStyle::Solid(bg) = mk_slab.material.fill {
        let cr = wcag_contrast_ratio(mk_run.color, bg).unwrap();
        assert!(cr >= 7.0, "<mark> contrast {cr:.2} must meet WCAG AAA (>= 7.0)");
    } else {
        panic!("<mark> expected Solid OKLCH fill");
    }
}

#[test]
fn hr_emits_3d_capsule_divider_with_zero_thickness_cull_false() {
    let html = r#"<main><p>Above</p><hr id="sep"><p>Below</p></main>"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();

    let hr_rec = find_semantic(&scene, "sep");
    assert_eq!(hr_rec.primitive_range.1, 1);
    let prim = &scene.primitives[hr_rec.primitive_range.0 as usize];
    assert!(
        !prim.material.zero_thickness_cull,
        "<hr> MUST set zero_thickness_cull = false so it survives coplanar eye s_v == 0!"
    );
    match prim.geom {
        PrimitiveGeom::Capsule { a, b, radius } => {
            assert!(b.x > a.x, "<hr> capsule must span horizontally");
            assert!((a.y - b.y).abs() < 1e-12);
            assert!(radius >= 1.0);
            let mid = (a + b) * 0.5;
            let d_center = sdf_capsule_f64(mid, a, b, radius).unwrap();
            assert!((d_center + radius).abs() < 1e-12);
        }
        other => panic!("<hr> expected Capsule divider, got {other:?}"),
    }
}

#[test]
fn right_handed_y_up_br_wbr_sub_sup_and_pre_multiline() {
    // 1. <br> proves y2 < y1 under right-handed +Y UP
    let (nx, ny) = step_line_break_y_up(10.0, 500.0, 24.0);
    assert_eq!((nx, ny), (10.0, 476.0));

    let html_br = r#"<p id="p">FirstLine<br id="b1">SecondLine<br id="b2">ThirdLine</p>"#;
    let scene_br = compile_html_to_scene(html_br, default_vp(), 0.0).unwrap();
    assert_eq!(scene_br.glyph_runs.len(), 3);
    let y1 = scene_br.glyph_runs[0].transform.m[1][3];
    let y2 = scene_br.glyph_runs[1].transform.m[1][3];
    let y3 = scene_br.glyph_runs[2].transform.m[1][3];
    let x1 = scene_br.glyph_runs[0].transform.m[0][3];
    let x2 = scene_br.glyph_runs[1].transform.m[0][3];
    assert!(y2 < y1, "<br> MUST step downward under +Y UP: y2={y2} >= y1={y1}");
    assert!(y3 < y2, "second <br> MUST step further downward: y3={y3} >= y2={y2}");
    assert!((x1 - x2).abs() < 1e-9, "<br> must reset x_pen to origin x0");
    let br_rec = find_semantic(&scene_br, "b1");
    assert_eq!(br_rec.primitive_range.1, 0, "<br> must emit 0 geometry primitives");

    // 2. <wbr> wraps downward ONLY when container is narrower than remaining token
    let html_wbr_narrow = r#"<p style="width: 48px;">Alpha<wbr id="wn">Beta</p>"#;
    let scene_wn = compile_html_to_scene(html_wbr_narrow, default_vp(), 0.0).unwrap();
    assert_eq!(scene_wn.glyph_runs.len(), 2);
    assert!(
        scene_wn.glyph_runs[1].transform.m[1][3] < scene_wn.glyph_runs[0].transform.m[1][3],
        "Narrow <wbr> must wrap downward under +Y UP"
    );
    assert_eq!(
        find_semantic(&scene_wn, "wn")
            .attributes
            .get("vux-wbr-wrapped")
            .map(String::as_str),
        Some("true")
    );

    let html_wbr_wide = r#"<p style="width: 500px;">Alpha<wbr id="ww">Beta</p>"#;
    let scene_ww = compile_html_to_scene(html_wbr_wide, default_vp(), 0.0).unwrap();
    assert_eq!(scene_ww.glyph_runs.len(), 2);
    assert!(
        (scene_ww.glyph_runs[1].transform.m[1][3] - scene_ww.glyph_runs[0].transform.m[1][3]).abs()
            < 1e-9,
        "Wide <wbr> must NOT wrap"
    );
    assert!(scene_ww.glyph_runs[1].transform.m[0][3] > scene_ww.glyph_runs[0].transform.m[0][3]);

    // 3. <sub> (-0.22*s, 0.72x) & <sup> (+0.38*s, 0.72x) under +Y UP
    let html_scripts =
        r#"<p style="font-size: 20px;">H<sub id="s_sub">2</sub>O and x<sup id="s_sup">2</sup></p>"#;
    let scene_sc = compile_html_to_scene(html_scripts, default_vp(), 0.0).unwrap();
    let sub_rec = find_semantic(&scene_sc, "s_sub");
    let sup_rec = find_semantic(&scene_sc, "s_sup");
    let sub_run = &scene_sc.glyph_runs[sub_rec.glyph_run_range.0 as usize];
    let sup_run = &scene_sc.glyph_runs[sup_rec.glyph_run_range.0 as usize];
    let base_run = scene_sc
        .glyph_runs
        .iter()
        .find(|r| run_codepoints(&scene_sc, r) == "H")
        .expect("base 'H' run");

    assert!((sub_run.style.size_em - 14.4).abs() < 1e-9);
    assert!((sup_run.style.size_em - 14.4).abs() < 1e-9);
    let y_base = base_run.transform.m[1][3];
    let y_sub = sub_run.transform.m[1][3];
    let y_sup = sup_run.transform.m[1][3];
    assert!(
        ((y_sub - y_base) - (-0.22 * 20.0)).abs() < 1e-9,
        "<sub> shift mismatch: got {}, expected {}",
        y_sub - y_base,
        -0.22 * 20.0
    );
    assert!(
        ((y_sup - y_base) - (0.38 * 20.0)).abs() < 1e-9,
        "<sup> shift mismatch: got {}, expected {}",
        y_sup - y_base,
        0.38 * 20.0
    );
    assert!(y_sub < y_base && y_base < y_sup);

    // 4. <pre> multi-line literal whitespace preservation & exact fixed 0.60*s monospace pitch
    let html_pre = "<pre id=\"pr\">  ab\n    cd</pre>";
    let scene_pre = compile_html_to_scene(html_pre, default_vp(), 0.0).unwrap();
    let pr_rec = find_semantic(&scene_pre, "pr");
    assert_eq!(pr_rec.glyph_run_range.1, 2);
    let r0 = &scene_pre.glyph_runs[pr_rec.glyph_run_range.0 as usize];
    let r1 = &scene_pre.glyph_runs[pr_rec.glyph_run_range.0 as usize + 1];
    assert!(r1.transform.m[1][3] < r0.transform.m[1][3], "<pre> newline must step down (+Y UP)");
    assert_eq!(run_codepoints(&scene_pre, r0), "  ab");
    assert_eq!(run_codepoints(&scene_pre, r1), "    cd");
    // Verify exact fixed monospace advance 0.60 * size_em between adjacent columns
    let pitch = 0.60 * r0.style.size_em;
    let g0 = &scene_pre.positioned_glyphs[r0.start as usize..(r0.start + r0.len) as usize];
    for (i, glyph) in g0.iter().enumerate() {
        assert!((glyph.pen_x - (i as f64) * pitch).abs() < 1e-9);
    }
}

#[test]
fn ruby_rt_dynamic_clearance_zero_collision_and_rp_suppression() {
    // 1. Canonical Japanese Kanji + Kana + suppressed <rp>
    let html = r#"<ruby id="rb">漢<rt id="rt">かん</rt><rp id="rp1">(</rp><rp id="rp2">)</rp></ruby>"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();

    let rb_rec = find_semantic(&scene, "rb");
    let rt_rec = find_semantic(&scene, "rt");
    let rp1_rec = find_semantic(&scene, "rp1");
    let rp2_rec = find_semantic(&scene, "rp2");

    // <rp> MUST be suppressed when spatial Ruby layout is active!
    assert_eq!(rp1_rec.glyph_run_range.1, 0);
    assert_eq!(rp1_rec.primitive_range.1, 0);
    assert_eq!(rp2_rec.glyph_run_range.1, 0);
    assert_eq!(
        rp1_rec.attributes.get("vux-rp-suppressed").map(String::as_str),
        Some("true")
    );
    for g in &scene.positioned_glyphs {
        assert_ne!(g.codepoint, '(' as u32, "suppressed <rp> '(' leaked into glyphs!");
        assert_ne!(g.codepoint, ')' as u32, "suppressed <rp> ')' leaked into glyphs!");
    }

    // Locate base ("漢") and rt ("かん") glyph runs and verify exact stroke-derived AABBs
    let base_span = scene
        .glyph_runs
        .iter()
        .find(|r| run_codepoints(&scene, r) == "漢")
        .expect("base Kanji run present");
    let rt_span = &scene.glyph_runs[rt_rec.glyph_run_range.0 as usize];
    assert_eq!(run_codepoints(&scene, rt_span), "かん");
    assert!((rt_span.style.size_em - 0.50 * base_span.style.size_em).abs() < 1e-9);

    let base_aabb = compute_glyph_run_aabb_2d(&scene.positioned_glyphs, base_span).unwrap();
    let rt_aabb = compute_glyph_run_aabb_2d(&scene.positioned_glyphs, rt_span).unwrap();
    let min_clearance = 0.12 * base_span.style.size_em;
    assert!(
        rt_aabb.min.y >= base_aabb.max.y + min_clearance - 1e-9,
        "Ruby <rt> collided with base! rt.min_y={} < base.max_y={} + {}",
        rt_aabb.min.y,
        base_aabb.max.y,
        min_clearance
    );
    assert!(rt_aabb.min.y > base_aabb.max.y);
    assert!(rb_rec.bounds_3d.max.y >= rt_aabb.max.y - 1e-9);

    // 2. Negative/boundary control: tall stacked combining accents + descending Latin <rt> ("gjpqy")!
    let html_tall = r#"<ruby id="rb_tall">A&#x0301;&#x0308;<rt id="rt_desc">gjpqy</rt><rp>(</rp></ruby>"#;
    let scene_tall = compile_html_to_scene(html_tall, default_vp(), 0.0).unwrap();
    let rt_tall_rec = find_semantic(&scene_tall, "rt_desc");
    let base_tall = &scene_tall.glyph_runs[0];
    let rt_tall = &scene_tall.glyph_runs[rt_tall_rec.glyph_run_range.0 as usize];
    let base_tall_aabb = compute_glyph_run_aabb_2d(&scene_tall.positioned_glyphs, base_tall).unwrap();
    let rt_tall_aabb = compute_glyph_run_aabb_2d(&scene_tall.positioned_glyphs, rt_tall).unwrap();
    assert!(
        rt_tall_aabb.min.y >= base_tall_aabb.max.y + 0.12 * base_tall.style.size_em - 1e-9,
        "Descending <rt> collided with tall accented base: rt.min_y={} vs base.max_y={}",
        rt_tall_aabb.min.y,
        base_tall_aabb.max.y
    );

    // 3. Multi-pair Ruby (<ruby>日<rt>に</rt>本<rt>ほん</rt></ruby>)
    let html_multi = r#"<ruby>日<rp>(</rp><rt id="r1">に</rt><rp>)</rp>本<rp>(</rp><rt id="r2">ほん</rt><rp>)</rp></ruby>"#;
    let scene_multi = compile_html_to_scene(html_multi, default_vp(), 0.0).unwrap();
    assert_eq!(scene_multi.glyph_runs.len(), 4); // 日, に, 本, ほん (0 rp runs!)
    let r1 = &scene_multi.glyph_runs[find_semantic(&scene_multi, "r1").glyph_run_range.0 as usize];
    let r2 = &scene_multi.glyph_runs[find_semantic(&scene_multi, "r2").glyph_run_range.0 as usize];
    assert!(r2.transform.m[0][3] > r1.transform.m[0][3]);

    // 4. Degraded single-row Class 0 Braille TTY activates <rp> parentheses fallback!
    let scene_tty = compile_html_to_scene_for_class(
        html,
        Viewport::new(80, 1, 1.0, 1),
        0.0,
        DisplayClass::Class0BrailleTty,
    )
    .unwrap();
    let rp1_tty = find_semantic(&scene_tty, "rp1");
    assert_eq!(rp1_tty.glyph_run_range.1, 1);
    assert_eq!(
        rp1_tty.attributes.get("vux-rp-suppressed").map(String::as_str),
        Some("false")
    );
}

#[test]
fn bidi_bdo_explicit_override_and_bdi_isolate_negative_controls() {
    // 1. Authentic RTL override: <bdo dir="rtl">Hello</bdo> MUST visually reverse to "olleH"!
    let scene_rtl = compile_html_to_scene(r#"<bdo id="bdo_r" dir="rtl">Hello</bdo>"#, default_vp(), 0.0)
        .unwrap();
    let rec_r = find_semantic(&scene_rtl, "bdo_r");
    let span_r = &scene_rtl.glyph_runs[rec_r.glyph_run_range.0 as usize];
    assert_eq!(
        run_codepoints(&scene_rtl, span_r),
        "olleH",
        "<bdo dir=\"rtl\">Hello</bdo> MUST visually reverse to 'olleH'!"
    );
    // Verify pen_x advances monotonically left-to-right across the reversed visual glyphs
    let g_r = &scene_rtl.positioned_glyphs[span_r.start as usize..(span_r.start + span_r.len) as usize];
    for i in 1..g_r.len() {
        assert!(g_r[i].pen_x > g_r[i - 1].pen_x);
    }

    // 2. Authentic LTR override on Hebrew: <bdo dir="ltr">שלום</bdo> MUST keep logical LTR order!
    let scene_ltr = compile_html_to_scene(r#"<bdo id="bdo_l" dir="ltr">שלום</bdo>"#, default_vp(), 0.0)
        .unwrap();
    let rec_l = find_semantic(&scene_ltr, "bdo_l");
    let span_l = &scene_ltr.glyph_runs[rec_l.glyph_run_range.0 as usize];
    assert_eq!(
        run_codepoints(&scene_ltr, span_l),
        "שלום",
        "<bdo dir=\"ltr\">שלום</bdo> MUST override Hebrew into logical LTR order!"
    );

    // 3. Authentic <bdi> isolation inside an RTL parent container
    let scene_bdi = compile_html_to_scene(
        r#"<div dir="rtl"><bdi id="iso_en">Hello</bdi><bdi id="iso_he">שלום</bdi></div>"#,
        default_vp(),
        0.0,
    )
    .unwrap();
    let en_rec = find_semantic(&scene_bdi, "iso_en");
    let he_rec = find_semantic(&scene_bdi, "iso_he");
    let en_span = &scene_bdi.glyph_runs[en_rec.glyph_run_range.0 as usize];
    let he_span = &scene_bdi.glyph_runs[he_rec.glyph_run_range.0 as usize];
    assert_eq!(
        run_codepoints(&scene_bdi, en_span),
        "Hello",
        "<bdi> must isolate English LTR inside dir=\"rtl\" parent"
    );
    assert_eq!(
        run_codepoints(&scene_bdi, he_span),
        "םולש",
        "<bdi> must resolve Hebrew RTL inside isolate"
    );

    // 4. Negative control: 160 nested BiDi isolates inside <bdi> clamp at MAX_BIDI_DEPTH=125
    let mut torture = String::from("<bdi>");
    for _ in 0..160 {
        torture.push('\u{2067}');
    }
    torture.push('X');
    for _ in 0..160 {
        torture.push('\u{2069}');
    }
    torture.push_str("</bdi>");
    let scene_t = compile_html_to_scene(&torture, default_vp(), 0.0).unwrap();
    assert!(
        scene_t
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::BidiDepthClamped)
    );
}

#[test]
fn dfn_and_abbr_emit_discrete_dot_spheres_with_exact_min_k_sdf() {
    let html = r#"<p><dfn id="df">VectorUX</dfn> uses <abbr id="ab" title="Signed Distance Field">SDF</abbr></p>"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();

    for id in ["df", "ab"] {
        let rec = find_semantic(&scene, id);
        let prims = &scene.primitives
            [rec.primitive_range.0 as usize..(rec.primitive_range.0 + rec.primitive_range.1) as usize];
        let mut centers = Vec::new();
        let mut dot_r = 0.0;
        for p in prims {
            if let PrimitiveGeom::Sphere { center, radius } = p.geom {
                centers.push(center);
                dot_r = radius;
            }
        }
        assert!(
            centers.len() >= 2,
            "#{id} must emit >= 2 discrete dot spheres, got {}",
            centers.len()
        );
        assert!(dot_r > 0.0);

        // Verify discrete non-overlapping spacing & exact \min_k f_sphere (NEVER \sum_k!)
        for k in 0..centers.len() {
            let d_center = eval_dotted_underline_sdf(centers[k], &centers, dot_r).unwrap();
            assert!(
                (d_center - (-dot_r)).abs() < 1e-12 && d_center < 0.0,
                "#{id} min_k SDF at dot center {k} must equal -r ({}), got {d_center}",
                -dot_r
            );
            // Prove \sum_k WOULD FAIL (positive instead of negative!) when >= 2 dots exist
            let sum_k: f64 = centers
                .iter()
                .map(|&c| (centers[k] - c).length() - dot_r)
                .sum();
            assert!(
                sum_k > 0.0,
                "Negative control: sum_k at dot center must be positive ({sum_k}), proving min_k is essential"
            );
            if k + 1 < centers.len() {
                let mid = (centers[k] + centers[k + 1]) * 0.5;
                let d_mid = eval_dotted_underline_sdf(mid, &centers, dot_r).unwrap();
                assert!(
                    d_mid > 0.0,
                    "#{id} dots must be discrete with positive gap at midpoint: d_mid={d_mid}"
                );
            }
        }
        assert!(rec.sdf_equation.contains("min_"));
        assert!(!rec.sdf_equation.contains("sum_"));
    }

    // <abbr title="..."> registers critically damped tooltip reveal spring (omega0=24, zeta=1.0)
    let ab_rec = find_semantic(&scene, "ab");
    let ab_sp = scene
        .interactive_states
        .get(&ab_rec.node_id.0)
        .expect("<abbr title> tooltip spring present");
    assert_eq!(ab_sp.spring_params.omega0, 24.0);
    assert_eq!(ab_sp.spring_params.zeta, 1.0);

    // Negative controls on eval_dotted_underline_sdf
    assert_eq!(
        eval_dotted_underline_sdf(Vec3::ZERO, &[Vec3::ZERO], 0.0),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        eval_dotted_underline_sdf(Vec3::new(f64::NAN, 0.0, 0.0), &[Vec3::ZERO], 1.0),
        Err(VuxError::NonFiniteInput)
    );
}

#[test]
fn ol_reversed_negative_counters_ul_nested_bullets_and_dl_layout() {
    // 1. E4-S5 mandatory check: <ol reversed start="-5"> numbers items -5, -6, -7 accurately!
    let html_ol = r#"
      <ol id="ol_neg" reversed start="-5">
        <li id="n1">Alpha</li>
        <li id="n2">Beta</li>
        <li id="n3">Gamma</li>
      </ol>
      <ol id="ol_rev" reversed>
        <li id="r1">One</li>
        <li id="r2">Two</li>
        <li id="r3">Three</li>
      </ol>
      <ol id="ol_rom" type="I">
        <li id="i1">A</li>
        <li id="i2">B</li>
        <li id="i3">C</li>
        <li id="i4">D</li>
      </ol>
      <ol id="ol_val" start="10">
        <li id="v1">Ten</li>
        <li id="v2" value="42">FortyTwo</li>
        <li id="v3">FortyThree</li>
      </ol>
    "#;
    let scene = compile_html_to_scene(html_ol, default_vp(), 0.0).unwrap();

    for (id, expected) in [
        ("n1", "-5."),
        ("n2", "-6."),
        ("n3", "-7."),
        ("r1", "3."),
        ("r2", "2."),
        ("r3", "1."),
        ("i1", "I."),
        ("i2", "II."),
        ("i3", "III."),
        ("i4", "IV."),
        ("v1", "10."),
        ("v2", "42."),
        ("v3", "43."),
    ] {
        let rec = find_semantic(&scene, id);
        assert_eq!(
            rec.attributes.get("vux-list-marker").map(String::as_str),
            Some(expected),
            "Marker mismatch on #{id}"
        );
        let run = &scene.glyph_runs[rec.glyph_run_range.0 as usize];
        assert_eq!(run_codepoints(&scene, run), expected);
    }

    // Format helper boundary tests (alpha rollover, negative roman fallback, i64 saturation)
    assert_eq!(format_ol_marker(26, "a"), "z.");
    assert_eq!(format_ol_marker(27, "a"), "aa.");
    assert_eq!(format_ol_marker(-3, "I"), "-3.");
    assert_eq!(format_ol_marker(4000, "i"), "4000.");

    let html_overflow = format!(
        r#"<ol start="{}"><li>A</li><li>B</li></ol>
           <ol reversed start="{}"><li>C</li><li>D</li></ol>
           <ol start="notanumber"><li>E</li></ol>"#,
        i64::MAX,
        i64::MIN
    );
    assert!(compile_html_to_scene(&html_overflow, default_vp(), 0.0).is_ok());

    // 2. 3-level nested <ul> emits distinct 3D primitives: Sphere (disc), Torus (circle), ExtrudedRoundedRect (square)
    let html_ul = r#"
      <ul>
        <li id="l1">Level 1
          <ul>
            <li id="l2">Level 2
              <ul>
                <li id="l3">Level 3</li>
              </ul>
            </li>
          </ul>
        </li>
      </ul>
    "#;
    let scene_ul = compile_html_to_scene(html_ul, default_vp(), 0.0).unwrap();
    let l1_rec = find_semantic(&scene_ul, "l1");
    let l2_rec = find_semantic(&scene_ul, "l2");
    let l3_rec = find_semantic(&scene_ul, "l3");
    assert!(matches!(
        scene_ul.primitives[l1_rec.primitive_range.0 as usize].geom,
        PrimitiveGeom::Sphere { .. }
    ));
    assert!(matches!(
        scene_ul.primitives[l2_rec.primitive_range.0 as usize].geom,
        PrimitiveGeom::Torus { .. }
    ));
    assert!(matches!(
        scene_ul.primitives[l3_rec.primitive_range.0 as usize].geom,
        PrimitiveGeom::ExtrudedRoundedRect { .. }
    ));

    // 3. <dl>/<dt>/<dd> indentation & bold term weight
    let scene_dl = compile_html_to_scene(
        r#"<dl><dt id="t">Term</dt><dd id="d">Definition</dd></dl>"#,
        default_vp(),
        0.0,
    )
    .unwrap();
    let t_rec = find_semantic(&scene_dl, "t");
    let d_rec = find_semantic(&scene_dl, "d");
    assert!(d_rec.bounds_3d.min.x > t_rec.bounds_3d.min.x, "<dd> must be indented right of <dt>");
    assert!(scene_dl.glyph_runs[t_rec.glyph_run_range.0 as usize].style.weight >= 600);
}

#[test]
fn anchor_href_focusable_spring_and_no_href_negative_control() {
    let html = r#"<nav><a id="active" href="https://vux.dev">Visit</a><a id="inert">NoHref</a></nav>"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.02).unwrap();

    let active_rec = find_semantic(&scene, "active");
    let inert_rec = find_semantic(&scene, "inert");

    assert!(scene.focus_order.contains(&active_rec.node_id));
    assert!(scene.aria_tree.focus_order.contains(&active_rec.node_id));
    assert!(scene.interactive_states.contains_key(&active_rec.node_id.0));
    assert_eq!(
        active_rec.attributes.get("vux-aria-role").map(String::as_str),
        Some("link")
    );
    let act_prims = &scene.primitives[active_rec.primitive_range.0 as usize
        ..(active_rec.primitive_range.0 + active_rec.primitive_range.1) as usize];
    assert!(act_prims.iter().any(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. })));
    assert!(
        act_prims
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. }))
    );

    // Negative control: <a> without href MUST NOT be focusable or have focus halo / spring
    assert!(!scene.focus_order.contains(&inert_rec.node_id));
    assert!(!scene.interactive_states.contains_key(&inert_rec.node_id.0));
    assert_eq!(inert_rec.primitive_range.1, 0);
    assert_eq!(
        inert_rec.attributes.get("vux-aria-role").map(String::as_str),
        Some("generic")
    );
}

#[test]
fn headings_h1_h6_decorations_quotes_and_small_nyquist_guard() {
    let html = r#"
      <main>
        <h1 id="h1">One</h1><h2 id="h2">Two</h2><h3 id="h3">Three</h3>
        <h4 id="h4">Four</h4><h5 id="h5">Five</h5><h6 id="h6">Six</h6>
        <p>
          <q id="q_en">Alpha</q>
          <q id="q_fr" lang="fr">Beta</q>
          <u id="u1">Under</u>
          <s id="s1">Strike</s>
          <ins id="i1" datetime="2026-11-27">Ins</ins>
          <del id="d1" datetime="2026-11-27">Del</del>
          <var id="v1">x</var>
          <data id="da1" value="138">138 specs</data>
          <time id="t1" datetime="2026-11-27">Nov 27</time>
        </p>
      </main>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();

    // H1..H6 monotonically decreasing sizes & extrusion depths, bold w >= 700, aria-level 1..6
    let mut prev_size = f64::INFINITY;
    let mut prev_extrude = f64::INFINITY;
    for (idx, id) in ["h1", "h2", "h3", "h4", "h5", "h6"].iter().enumerate() {
        let rec = find_semantic(&scene, id);
        let run = &scene.glyph_runs[rec.glyph_run_range.0 as usize];
        assert!(run.style.size_em < prev_size, "#{id} size not strictly decreasing");
        assert!(run.style.extrude_depth < prev_extrude, "#{id} extrude depth not strictly decreasing");
        assert!(run.style.weight >= 700);
        assert_eq!(
            rec.attributes.get("aria-level").map(String::as_str),
            Some(format!("{}", idx + 1).as_str())
        );
        prev_size = run.style.size_em;
        prev_extrude = run.style.extrude_depth;
    }

    // <q> emits analytical locale-aware quotes with ZERO .notdef glyphs!
    let nd = notdef_glyph_idx();
    let q_en = &scene.glyph_runs[find_semantic(&scene, "q_en").glyph_run_range.0 as usize];
    let q_fr = &scene.glyph_runs[find_semantic(&scene, "q_fr").glyph_run_range.0 as usize];
    assert_eq!(run_codepoints(&scene, q_en), "\"Alpha\"");
    assert_eq!(run_codepoints(&scene, q_fr), "«Beta»");
    for span in [q_en, q_fr] {
        for g in &scene.positioned_glyphs[span.start as usize..(span.start + span.len) as usize] {
            assert_ne!(g.glyph_idx, nd, "<q> emitted .notdef glyph for U+{:04X}", g.codepoint);
        }
    }

    // <u>/<ins> capsules sit below baseline; <s>/<del> capsules sit above baseline (mid-x-height)
    for (id, expect_above_base) in [("u1", false), ("i1", false), ("s1", true), ("d1", true)] {
        let rec = find_semantic(&scene, id);
        let run = &scene.glyph_runs[rec.glyph_run_range.0 as usize];
        let base_y = run.transform.m[1][3];
        let prims = &scene.primitives
            [rec.primitive_range.0 as usize..(rec.primitive_range.0 + rec.primitive_range.1) as usize];
        let cap = prims
            .iter()
            .find(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
            .unwrap_or_else(|| panic!("#{id} missing decoration capsule"));
        if let PrimitiveGeom::Capsule { a, .. } = cap.geom {
            if expect_above_base {
                assert!(a.y > base_y, "#{id} strikethrough must sit above baseline (+Y UP)");
            } else {
                assert!(a.y < base_y, "#{id} underline must sit below baseline (+Y UP)");
            }
        }
    }

    // <small> triggers NyquistBrailleFallback diagnostic when scaled below 3x5 px on Class 1A
    let tiny_scene = compile_html_to_scene_for_class(
        r#"<p style="font-size: 4px;"><small>tiny</small></p>"#,
        Viewport::new(128, 64, 1.0, 1),
        0.0,
        DisplayClass::Class1AMono1Bit,
    )
    .unwrap();
    assert!(
        tiny_scene
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::NyquistBrailleFallback)
    );
}

#[test]
fn contenteditable_focus_ring_blinking_caret_aria_textbox_and_utf8_grapheme_torture() {
    // Exact E4-S5 Scenario 2 UTF-8 multi-byte Arabic + Hebrew + Latin + combining + emoji payload
    let payload = "e\u{0301}שָׁلوֹם\u{1F600}";
    let html = format!(
        r#"<div id="ed" contenteditable="true" data-selection="0..2">{payload}</div>
           <div id="noed" contenteditable="false">Locked</div>"#
    );

    let scene_t0 = compile_html_to_scene(&html, default_vp(), 0.0).unwrap();
    let scene_t1 = compile_html_to_scene(&html, default_vp(), 0.6).unwrap();

    let ed_rec0 = find_semantic(&scene_t0, "ed");
    let ed_rec1 = find_semantic(&scene_t1, "ed");
    assert_eq!(
        ed_rec0.attributes.get("vux-aria-role").map(String::as_str),
        Some("textbox")
    );
    assert_eq!(
        ed_rec0.attributes.get("aria-multiline").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        ed_rec0.attributes.get("vux-grapheme-count").map(String::as_str),
        Some("6")
    );
    assert_eq!(
        ed_rec0.attributes.get("vux-utf8-bytes").map(String::as_str),
        Some("21")
    );
    assert_eq!(
        ed_rec0
            .attributes
            .get("vux-grapheme-boundaries")
            .map(String::as_str),
        Some("0,3,9,11,15,17,21")
    );
    assert_eq!(
        ed_rec0.attributes.get("vux-caret-visible").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        ed_rec1.attributes.get("vux-caret-visible").map(String::as_str),
        Some("false")
    );

    // Focusable + critically damped caret-glide spring + focus ring + blinking 3D caret capsule + selection slab
    assert!(scene_t0.focus_order.contains(&ed_rec0.node_id));
    let ce_sp = scene_t0
        .interactive_states
        .get(&ed_rec0.node_id.0)
        .expect("contenteditable spring registered");
    assert!(ce_sp.flags.contains(InteractiveApiFlag::CONTENTEDITABLE));
    assert_eq!(ce_sp.spring_params.omega0, 28.0);
    assert_eq!(ce_sp.spring_params.zeta, 1.0);

    let ed_prims0 = &scene_t0.primitives
        [ed_rec0.primitive_range.0 as usize..(ed_rec0.primitive_range.0 + ed_rec0.primitive_range.1) as usize];
    let ed_prims1 = &scene_t1.primitives
        [ed_rec1.primitive_range.0 as usize..(ed_rec1.primitive_range.0 + ed_rec1.primitive_range.1) as usize];
    assert!(
        ed_prims0
            .iter()
            .filter(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. }))
            .count()
            >= 2,
        "contenteditable with selection must emit focus ring + selection slab"
    );
    let caret0 = ed_prims0
        .iter()
        .find(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .expect("blinking 3D caret capsule at t=0.0");
    let caret1 = ed_prims1
        .iter()
        .find(|p| matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .expect("blinking 3D caret capsule at t=0.6");
    assert!(!caret0.material.zero_thickness_cull);
    if let (vux_math::PaintStyle::Solid(c0), vux_math::PaintStyle::Solid(c1)) =
        (caret0.material.fill, caret1.material.fill)
    {
        assert_eq!(c0.a, 1.0);
        assert_eq!(c1.a, 0.0);
    } else {
        panic!("expected solid caret paint");
    }

    // Direct CompileCtx check: verifies VuxAriaNode { role: "textbox" } emitted into ctx.aria_nodes!
    let mut ctx = CompileCtx::new(
        &scene_t0.dom,
        &scene_t0.styles,
        &scene_t0.layout_boxes,
        default_vp(),
        0.0,
        DisplayClass::Class3GpuSdf,
    );
    let ed_node = scene_t0.dom.get_by_html_id("ed").unwrap();
    compile_w2(ed_node, &mut ctx).unwrap();
    assert!(
        ctx.aria_nodes
            .iter()
            .any(|a| a.dom_node_id == ed_node.id && a.role == "textbox" && a.states.focusable)
    );

    // Negative control: contenteditable="false" MUST NOT emit caret capsule or textbox role!
    let noed_rec = find_semantic(&scene_t0, "noed");
    assert_eq!(noed_rec.primitive_range.1, 0);
    assert_ne!(
        noed_rec.attributes.get("vux-aria-role").map(String::as_str),
        Some("textbox")
    );
    assert!(!scene_t0.interactive_states.contains_key(&noed_rec.node_id.0));

    // E4-S5 Scenario 2 exhaustive grapheme-boundary backspace & forward-delete torture!
    let base_buf = ContentEditableBuffer::new(payload);
    assert_eq!(base_buf.grapheme_count(), 6);
    assert_eq!(base_buf.grapheme_boundaries(), vec![0, 3, 9, 11, 15, 17, 21]);

    // Backspace from every single grapheme boundary 0..=6
    let mut diag = Vec::new();
    let fs = FontStyle {
        size_em: 16.0,
        ..FontStyle::default()
    };
    for boundary in 0..=6usize {
        let mut b = ContentEditableBuffer::new(payload);
        b.move_caret_to_grapheme(boundary);
        let removed = b.backspace();
        if boundary == 0 {
            assert!(!removed, "backspace at offset 0 must return false without underflow");
            assert_eq!(b.as_str(), payload);
            assert_eq!(b.caret_grapheme(), 0);
            assert_eq!(b.caret_byte(), 0);
        } else {
            assert!(removed);
            assert_eq!(b.grapheme_count(), 5);
            assert_eq!(b.caret_grapheme(), boundary - 1);
            assert!(b.as_str().is_char_boundary(b.caret_byte()));
            let p3 = b.caret_position_3d(Vec3::ZERO, &fs, &mut diag).unwrap();
            assert!(p3.is_finite());
        }
    }

    // Forward-delete from every single grapheme boundary 0..=6
    for boundary in 0..=6usize {
        let mut b = ContentEditableBuffer::new(payload);
        b.move_caret_to_grapheme(boundary);
        let removed = b.delete_forward();
        if boundary == 6 {
            assert!(!removed, "delete_forward at end must return false without overflow");
            assert_eq!(b.as_str(), payload);
        } else {
            assert!(removed);
            assert_eq!(b.grapheme_count(), 5);
            assert_eq!(b.caret_grapheme(), boundary);
            assert!(b.as_str().is_char_boundary(b.caret_byte()));
        }
    }

    // Empty buffer boundary checks + CRLF GB3 + IME composition lifecycle
    let mut empty = ContentEditableBuffer::new("");
    assert!(!empty.backspace());
    assert!(!empty.delete_forward());
    empty.move_left();
    empty.move_right();
    assert_eq!(empty.caret_byte(), 0);
    empty.insert_str("a\r\nb");
    assert_eq!(empty.grapheme_count(), 3); // "a", "\r\n", "b"
    empty.move_caret_to_grapheme(2);
    assert!(empty.backspace());
    assert_eq!(empty.as_str(), "ab");

    empty.composition_start();
    empty.composition_update("にほん");
    assert_eq!(empty.ime_preedit(), Some("にほん"));
    empty.composition_update("にほんご");
    let committed = empty.composition_end();
    assert_eq!(committed, "にほんご");
    assert_eq!(empty.ime_preedit(), None);
    assert_eq!(empty.as_str(), "aにほんごb");
}

#[test]
fn determinism_degenerate_viewports_and_hidden_elements() {
    let html = full_w2_62_element_html();
    let vp = default_vp();

    // 1. Bit-exact determinism across repeated compilations
    let s1 = compile_html_to_scene(html, vp, 0.125).unwrap();
    let s2 = compile_html_to_scene(html, vp, 0.125).unwrap();
    assert_eq!(s1.primitives, s2.primitives);
    assert_eq!(s1.positioned_glyphs, s2.positioned_glyphs);
    assert_eq!(s1.glyph_runs, s2.glyph_runs);
    assert_eq!(s1.semantic_nodes, s2.semantic_nodes);
    assert_eq!(s1.interactive_states, s2.interactive_states);
    assert_eq!(s1.focus_order, s2.focus_order);
    assert_eq!(s1.aria_tree.to_json(), s2.aria_tree.to_json());

    // 2. Degenerate & extreme-aspect viewports survive with zero panics / NaNs
    for (w, h) in [
        (0, 0),
        (1, 1),
        (2, 2),
        (10_000, 1),
        (1, 10_000),
        (10_000, 2),
        (2, 10_000),
    ] {
        let s = compile_html_to_scene(html, Viewport::new(w, h, 1.0, 8), 0.0).unwrap();
        assert!(s.aria_tree.validate().is_ok());
        if w == 0 || h == 0 {
            assert!(s.primitives.is_empty());
            assert!(s.glyph_runs.is_empty());
        }
    }

    // 3. Hidden / display:none W2 elements emit 0 primitives and 0 glyph runs
    let s_hid = compile_html_to_scene(
        r#"<article id="h" hidden>Secret<kbd>K</kbd><hr></article><div id="dn" style="display: none;">Gone</div>"#,
        vp,
        0.0,
    )
    .unwrap();
    assert_eq!(find_semantic(&s_hid, "h").primitive_range.1, 0);
    assert_eq!(find_semantic(&s_hid, "h").glyph_run_range.1, 0);
    assert_eq!(find_semantic(&s_hid, "dn").primitive_range.1, 0);
}

#[test]
fn adversarial_nested_rich_inline_degenerate_ruby_and_zalgo_contenteditable() {
    let vp = default_vp();

    // 1. Nested rich phrasing: <a href><strong>, <kbd><kbd>+<kbd>, <pre><code> multiline, <p> with <br> + <bdo> + <dfn>
    let html = r#"
      <main>
        <a id="rich_a" href="https://vux.dev">Go <strong id="rich_b">Now</strong></a>
        <kbd id="kbd_outer"><kbd id="kbd_c">Ctrl</kbd>+<kbd id="kbd_k">K</kbd></kbd>
        <pre id="pre_outer"><code id="code_in_pre">  line0
    line1</code></pre>
        <p id="p_mix"><bdo id="mix_bdo" dir="rtl">Hello</bdo><br><dfn id="mix_dfn">Term</dfn></p>
        <ruby id="rb_empty"></ruby>
        <ruby id="rb_only_rt"><rt id="only_rt">かな</rt></ruby>
        <ruby id="rb_span_wrap"><span id="rb_base_span">漢</span><rt id="rb_span_rt">かん</rt><rp>(</rp></ruby>
        <rt id="standalone_rt">単独</rt>
        <rp id="standalone_rp">(</rp>
        <div id="rich_ce" contenteditable="true"><span>Hi</span> <b>All</b></div>
      </main>
    "#;
    let scene = compile_html_to_scene(html, vp, 0.0).unwrap();

    // Nested <a><strong> keeps <a> focusable AND compiles bold child!
    let rich_a = find_semantic(&scene, "rich_a");
    let rich_b = find_semantic(&scene, "rich_b");
    assert!(scene.focus_order.contains(&rich_a.node_id));
    assert!(scene.glyph_runs[rich_b.glyph_run_range.0 as usize].style.weight >= 700);

    // Nested <kbd> compiles both outer and inner keycaps with zero RoundedBox!
    assert!(find_semantic(&scene, "kbd_outer").primitive_range.1 >= 2);
    assert!(find_semantic(&scene, "kbd_c").primitive_range.1 >= 2);
    assert!(find_semantic(&scene, "kbd_k").primitive_range.1 >= 2);

    // <pre><code> preserves literal multi-line whitespace under +Y UP
    let code_in_pre = find_semantic(&scene, "code_in_pre");
    assert_eq!(code_in_pre.glyph_run_range.1, 2);
    let c0 = &scene.glyph_runs[code_in_pre.glyph_run_range.0 as usize];
    let c1 = &scene.glyph_runs[code_in_pre.glyph_run_range.0 as usize + 1];
    assert!(c1.transform.m[1][3] < c0.transform.m[1][3]);
    assert_eq!(run_codepoints(&scene, c0), "  line0");
    assert_eq!(run_codepoints(&scene, c1), "    line1");

    // Inline flow with <br> preserves <bdo dir="rtl"> reversal AND <dfn> discrete sphere dots!
    let mix_bdo = find_semantic(&scene, "mix_bdo");
    let mix_bdo_run = &scene.glyph_runs[mix_bdo.glyph_run_range.0 as usize];
    assert_eq!(run_codepoints(&scene, mix_bdo_run), "olleH");
    let mix_dfn = find_semantic(&scene, "mix_dfn");
    let mix_dfn_run = &scene.glyph_runs[mix_dfn.glyph_run_range.0 as usize];
    assert!(mix_dfn_run.transform.m[1][3] < mix_bdo_run.transform.m[1][3]);
    assert!(mix_dfn.primitive_range.1 >= 2);

    // Degenerate ruby variants compile cleanly without panics; wrapped span emits semantic record
    assert_eq!(find_semantic(&scene, "rb_empty").glyph_run_range.1, 0);
    assert_eq!(find_semantic(&scene, "only_rt").glyph_run_range.1, 1);
    assert_eq!(find_semantic(&scene, "rb_base_span").text_content, "漢");
    assert_eq!(find_semantic(&scene, "standalone_rt").glyph_run_range.1, 1);
    assert_eq!(find_semantic(&scene, "standalone_rp").glyph_run_range.1, 0);

    // Rich nested contenteditable reports full descendant grapheme count ("Hi All" -> 6 graphemes)
    let rich_ce = find_semantic(&scene, "rich_ce");
    assert_eq!(
        rich_ce.attributes.get("vux-grapheme-count").map(String::as_str),
        Some("6")
    );

    // 2. Zalgo 100-combining-mark contenteditable torture: 1 grapheme cluster, ZalgoCombiningClamped!
    let mut zalgo = String::from("<div id=\"z\" contenteditable=\"true\">A");
    for _ in 0..100 {
        zalgo.push('\u{0301}');
    }
    zalgo.push_str("</div>");
    let z_scene = compile_html_to_scene(&zalgo, vp, 0.0).unwrap();
    let z_rec = find_semantic(&z_scene, "z");
    assert_eq!(
        z_rec.attributes.get("vux-grapheme-count").map(String::as_str),
        Some("1")
    );
    assert!(
        z_scene
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::ZalgoCombiningClamped)
    );
}

