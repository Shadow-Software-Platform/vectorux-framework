#![forbid(unsafe_code)]
//! Phase P8 (`VUX-SPEC-14` §5.1.1) — Tier-0 `#![no_std]` MCU RGB565 Scanline Streaming &
//! Fixed-Capacity `DirtyRectTracker` Verification.

use vux_math::{
    MaterialStyleQ16, PrimitiveGeomQ16, Q16, Q16_ZERO, RenderPrimitiveQ16, Transform3DQ30, Vec3Q16,
    VuxError,
};
use vux_render::{
    DirtyRectI32, DirtyRectTracker, DirtyRegionList, Rgb565ScanlineRenderer, ScanlineFlushSink,
    render_band_rgb565_q16, rgb8_to_rgb565,
};

struct MockSpiLcd {
    width: u16,
    height: u16,
    pixels: Vec<u16>,
    flush_calls: u32,
}

impl MockSpiLcd {
    fn new(width: u16, height: u16, clear_rgb565: u16) -> Self {
        Self {
            width,
            height,
            pixels: vec![clear_rgb565; (width as usize) * (height as usize)],
            flush_calls: 0,
        }
    }
}

impl ScanlineFlushSink for MockSpiLcd {
    fn flush_scanline(
        &mut self,
        y: u16,
        x_start: u16,
        rgb565_pixels: &[u16],
    ) -> Result<(), VuxError> {
        assert!(y < self.height);
        assert!((x_start as usize) + rgb565_pixels.len() <= (self.width as usize));
        let row_off = (y as usize) * (self.width as usize) + (x_start as usize);
        self.pixels[row_off..row_off + rgb565_pixels.len()].copy_from_slice(rgb565_pixels);
        self.flush_calls += 1;
        Ok(())
    }
}

fn make_box_prim(id: u16, cx: i32, cy: i32, hx: i32, hy: i32, luma: u16) -> RenderPrimitiveQ16 {
    RenderPrimitiveQ16 {
        id,
        dom_node_id: id,
        geom: PrimitiveGeomQ16::RoundedBox {
            center: Vec3Q16::new(Q16::from_int(cx), Q16::from_int(cy), Q16_ZERO),
            half_extents: Vec3Q16::new(Q16::from_int(hx), Q16::from_int(hy), Q16::from_int(1)),
            radius: Q16::from_int(4),
        },
        transform: Transform3DQ30::identity(),
        material: MaterialStyleQ16 {
            fill_luma_u16: luma,
            stroke_luma_u16: 65_535,
            stroke_width_q16: Q16::from_int(1),
            flags: MaterialStyleQ16::FLAG_OPAQUE,
        },
    }
}

#[test]
fn p8_rgb565_scanline_640b_sram_and_dirty_rect_bit_exact_partial_flush() {
    const W: u16 = 320;
    const H: u16 = 240;
    let bg = rgb8_to_rgb565(12, 16, 24);
    let renderer = Rgb565ScanlineRenderer::new(bg);

    let frame1 = [
        make_box_prim(1, 60, 50, 28, 18, 48_000),
        make_box_prim(2, 180, 120, 30, 20, 60_000),
        RenderPrimitiveQ16 {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeomQ16::Sphere {
                center: Vec3Q16::new(Q16::from_int(260), Q16::from_int(180), Q16_ZERO),
                radius: Q16::from_int(16),
            },
            transform: Transform3DQ30::identity(),
            material: MaterialStyleQ16 {
                fill_luma_u16: 54_000,
                stroke_luma_u16: 65_535,
                stroke_width_q16: Q16::from_int(1),
                flags: MaterialStyleQ16::FLAG_OPAQUE,
            },
        },
    ];

    // Move ONLY primitive #1 by (+20, +8) px in Frame 2 (leaves #2 and #3 untouched).
    let mut frame2 = frame1;
    frame2[0] = make_box_prim(1, 80, 58, 28, 18, 48_000);

    // Caller-owned single-scanline SRAM buffer: 320 * 2 B = 640 B (240x smaller than 153,600 B).
    let mut line_buf = [0u16; W as usize];
    assert_eq!(core::mem::size_of_val(&line_buf), 640);

    let mut tracker = DirtyRectTracker::<16>::new();
    let mut lcd_incremental = MockSpiLcd::new(W, H, bg);

    // Frame 1: cold frame flushes full viewport.
    let dirty1 = tracker.diff_primitives(&frame1, W, H);
    assert_eq!(dirty1.len(), 1);
    assert_eq!(dirty1.total_pixels(), (W as u64) * (H as u64));
    let st1 = renderer
        .render_dirty_regions(&frame1, W, H, &dirty1, &mut line_buf, &mut lcd_incremental)
        .expect("frame 1 scanline render");
    assert_eq!(st1.peak_line_buffer_bytes, 640);
    assert_eq!(st1.z_buffer_bytes, 0);
    assert_eq!(st1.pixels_flushed, 76_800);

    // Frame 2: only the moved primitive's old+new union is dirty (< 15% of viewport!).
    let dirty2 = tracker.diff_primitives(&frame2, W, H);
    assert!(!dirty2.is_empty());
    assert!(dirty2.len() <= 16);
    assert!(dirty2.is_pairwise_disjoint());
    let st2 = renderer
        .render_dirty_regions(&frame2, W, H, &dirty2, &mut line_buf, &mut lcd_incremental)
        .expect("frame 2 dirty scanline render");
    assert_eq!(st2.peak_line_buffer_bytes, 640);
    assert_eq!(st2.z_buffer_bytes, 0);
    let flushed_pct = (st2.pixels_flushed as f64) * 100.0 / ((W as f64) * (H as f64));
    assert!(
        flushed_pct < 15.0,
        "expected dirty flush < 15% of viewport, got {flushed_pct:.2}% ({} px)",
        st2.pixels_flushed
    );

    // Bit-exact verification: incremental dirty-rect framebuffer MUST equal full-frame render!
    let mut lcd_oracle = MockSpiLcd::new(W, H, bg);
    let _ = renderer
        .render_full(&frame2, W, H, &mut line_buf, &mut lcd_oracle)
        .expect("oracle full render");
    assert_eq!(
        lcd_incremental.pixels, lcd_oracle.pixels,
        "incremental dirty-rect SPI flush diverged from full-frame scanline oracle!"
    );

    // Frame 3: unchanged frame emits 0 dirty rects and 0 flushed pixels!
    let dirty3 = tracker.diff_primitives(&frame2, W, H);
    assert!(dirty3.is_empty());
    let st3 = renderer
        .render_dirty_regions(&frame2, W, H, &dirty3, &mut line_buf, &mut lcd_incremental)
        .expect("frame 3 unchanged");
    assert_eq!(st3.pixels_flushed, 0);
}

#[test]
fn p8_dirty_rect_coalescing_enforces_max_rects_and_disjointness() {
    let mut list = DirtyRegionList::<16>::new();
    let mut inputs = Vec::new();
    for row in 0..5 {
        for col in 0..5 {
            let r = DirtyRectI32::new(col * 30, row * 30, col * 30 + 10, row * 30 + 10);
            inputs.push(r);
            list.push_coalesced(r);
        }
    }
    assert!(list.len() <= 16);
    assert!(list.is_pairwise_disjoint());
    // Every input rectangle must be fully contained in at least one output dirty tile.
    for inp in inputs {
        let covered = list
            .as_slice()
            .iter()
            .any(|o| o.x0 <= inp.x0 && o.y0 <= inp.y0 && o.x1 >= inp.x1 && o.y1 >= inp.y1);
        assert!(covered, "input rect {inp:?} not covered by coalesced tiles");
    }
}

#[test]
fn p8_scanline_rejects_undersized_line_buffer_without_panic() {
    let prim = [make_box_prim(1, 20, 20, 10, 10, 50_000)];
    let mut tiny_buf = [0u16; 8];
    let mut lcd = MockSpiLcd::new(320, 240, 0);
    let err = render_band_rgb565_q16(
        &prim,
        320,
        240,
        DirtyRectI32::new(0, 0, 32, 16),
        0,
        &mut tiny_buf,
        &mut lcd,
    )
    .expect_err("undersized line_buf must fail cleanly");
    assert_eq!(
        err,
        VuxError::BufferTooSmall {
            required: 64,
            provided: 16
        }
    );
}
