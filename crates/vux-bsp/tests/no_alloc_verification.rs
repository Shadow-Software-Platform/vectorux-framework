//! Zero-alloc (`--no-default-features --features f64`) verification harness for `vux-bsp`.
//!
//! Proves `VuxbView`, `RenderBspSlice`, `validate_portals`, `clip_ray_to_portal_planes`,
//! and `RenderBspSliceQ30` operate cleanly without the `alloc` feature enabled.

use vux_bsp::{
    BspTraverseOrder, COL_CODEC_CENTROID_XOR, COL_CODEC_CONST, COL_CODEC_DICT, COL_CODEC_RAW,
    COL_CODEC_SORTABLE_BITPACK, FLAG_F64_PRECISION, FLAG_LOSSLESS, INVALID_NODE_IDX,
    INVALID_NODE_U16, LEAF_CODEC_ADAPTIVE_COL, LEAF_FLAG_ZERO_VARIANCE, NODE_TAG_LEAF, Plane3D,
    Plane3DQ30, PortalAperture, RenderBspNode, RenderBspNodeQ30, RenderBspSlice, RenderBspSliceQ30,
    VUXB_MAGIC_VERSION, VuxbView, clip_ray_to_portal_planes, validate_portals,
};
use vux_math::{Q16, Q16_ZERO, Q30_ONE, Q30_ZERO, Vec3, Vec3Q16, VuxError, crc32_ieee};

#[test]
fn zero_alloc_vuxb_view_parse_query_point_and_stream() {
    // Hand-craft a minimal valid 1-D, 3-record f64 LEAF_ZERO_VARIANCE VUXB stream in a stack array.
    let mut buf = [0u8; 124];
    let mut pos = 64usize;
    // Section 1: min, max, mean, scale = [2.5, 2.5, 2.5, 0.0]
    for val in [2.5f64, 2.5f64, 2.5f64, 0.0f64] {
        buf[pos..pos + 8].copy_from_slice(&val.to_le_bytes());
        pos += 8;
    }
    let tree_off = pos as u64; // 96
    // Section 2: 0x00 leaf (tag=0, flags=ZERO_VAR, leaf_id=0, count=3, centroid=2.5, res_len=0) -> 22 B
    buf[pos] = NODE_TAG_LEAF;
    pos += 1;
    buf[pos] = LEAF_FLAG_ZERO_VARIANCE;
    pos += 1;
    buf[pos..pos + 4].copy_from_slice(&0u32.to_le_bytes());
    pos += 4;
    buf[pos..pos + 4].copy_from_slice(&3u32.to_le_bytes());
    pos += 4;
    buf[pos..pos + 8].copy_from_slice(&2.5f64.to_le_bytes());
    pos += 8;
    buf[pos..pos + 4].copy_from_slice(&0u32.to_le_bytes());
    pos += 4;
    let footer_off = pos as u64; // 118
    let tree_len = footer_off - tree_off; // 22

    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    buf[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
    buf[6..8].copy_from_slice(&flags.to_le_bytes());
    buf[8..12].copy_from_slice(&1u32.to_le_bytes()); // dims
    buf[12..20].copy_from_slice(&3u64.to_le_bytes()); // record_count
    buf[20..24].copy_from_slice(&1u32.to_le_bytes()); // node_count
    buf[24..28].copy_from_slice(&1u32.to_le_bytes()); // leaf_count
    buf[28..30].copy_from_slice(&0u16.to_le_bytes()); // max_depth
    buf[30] = 16;
    buf[31] = 16;
    buf[32..36].copy_from_slice(&64u32.to_le_bytes());
    buf[36..44].copy_from_slice(&tree_off.to_le_bytes());
    buf[44..52].copy_from_slice(&tree_len.to_le_bytes());
    buf[52..60].copy_from_slice(&footer_off.to_le_bytes());
    let hcrc = crc32_ieee(&buf[0..60]);
    buf[60..64].copy_from_slice(&hcrc.to_le_bytes());
    let pcrc = crc32_ieee(&buf[0..footer_off as usize]);
    buf[pos..pos + 4].copy_from_slice(&pcrc.to_le_bytes());
    pos += 4;

    let view = VuxbView::parse(&buf[..pos]).expect("zero-alloc parse");
    let hit = view
        .query_point(&[2.5])
        .expect("query_point")
        .expect("leaf hit");
    assert_eq!(hit.leaf_point_count, 3);
    assert_eq!(hit.leaf_id, 0);

    let mut scratch = [0.0f64; 1];
    let mut seen = 0u32;
    let cnt = view
        .for_each_leaf_record(hit.leaf_byte_offset, &mut scratch, |_id, rec| {
            assert_eq!(rec[0].to_bits(), 2.5f64.to_bits());
            seen += 1;
        })
        .expect("for_each_leaf_record");
    assert_eq!(cnt, 3);
    assert_eq!(seen, 3);
}

#[test]
fn zero_alloc_render_bsp_slice_q30_and_portals() {
    let nodes = [
        RenderBspNode::new(Plane3D { normal: Vec3::Z, dist: 0.0 }, 1, 2, 0, 1, 0),
        RenderBspNode::new(
            Plane3D { normal: Vec3::Z, dist: -1.0 },
            INVALID_NODE_IDX,
            INVALID_NODE_IDX,
            1,
            1,
            1,
        ),
        RenderBspNode::new(
            Plane3D { normal: Vec3::Z, dist: 1.0 },
            INVALID_NODE_IDX,
            INVALID_NODE_IDX,
            2,
            1,
            2,
        ),
    ];
    let refs = [10u32, 20u32, 30u32];
    let slice = RenderBspSlice::new(&nodes, &refs, 0, 2);

    let mut out = [0u32; 4];
    let mut len = 0usize;
    slice.traverse_f64(
        Vec3::new(0.0, 0.0, 5.0),
        BspTraverseOrder::BackToFront,
        |id| {
            out[len] = id;
            len += 1;
        },
    );
    assert_eq!(&out[..len], &[20, 10, 30]);

    // Zero-alloc Q30 slice parity.
    let q_nodes = [RenderBspNodeQ30::new(
        Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16_ZERO),
        INVALID_NODE_U16,
        INVALID_NODE_U16,
        0,
        1,
        0,
    )];
    let q_refs = [7u16];
    let q_slice = RenderBspSliceQ30::new(&q_nodes, &q_refs, 0, 1);
    let mut q_seen = 0u16;
    q_slice.traverse_btf(Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(2)), |id| {
        q_seen = id;
    });
    assert_eq!(q_seen, 7);

    // Zero-alloc portal validation: 9-deep forged-depth chain rejected, 10-node cycle rejected as CyclicReference.
    let mut chain9 = [PortalAperture {
        portal_id: 0,
        parent_portal_id: 0,
        depth: 1,
        corners: [Vec3::ZERO; 4],
    }; 9];
    for (i, p) in chain9.iter_mut().enumerate() {
        p.portal_id = (i + 1) as u16;
        p.parent_portal_id = i as u16;
        p.depth = 1;
    }
    assert_eq!(
        validate_portals(&chain9),
        Err(VuxError::MaxNestingExceeded { limit: 8 })
    );

    let mut cyc10 = [PortalAperture {
        portal_id: 0,
        parent_portal_id: 0,
        depth: 1,
        corners: [Vec3::ZERO; 4],
    }; 10];
    for (i, p) in cyc10.iter_mut().enumerate() {
        p.portal_id = (i + 1) as u16;
        p.parent_portal_id = ((i + 1) % 10 + 1) as u16;
        p.depth = 1;
    }
    assert_eq!(validate_portals(&cyc10), Err(VuxError::CyclicReference));

    let slab = [
        Plane3D::new(Vec3::Z, 1.0).unwrap(),
        Plane3D::new(-Vec3::Z, 1.0).unwrap(),
    ];
    let iv = clip_ray_to_portal_planes(Vec3::new(0.0, 0.0, -3.0), Vec3::Z, &slab, 0.0, 10.0)
        .unwrap()
        .unwrap();
    assert!((iv.t_enter - 2.0).abs() < 1e-12 && (iv.t_exit - 4.0).abs() < 1e-12);
}

#[test]
fn zero_alloc_adaptive_col_leaf_all_5_modes() {
    // Hand-craft a valid 5-column, 2-record f64 LEAF_CODEC_ADAPTIVE_COL stream in a stack buffer
    // exercising ALL 5 per-column codecs with zero heap allocation:
    //   col 0: COL_CODEC_CONST (centroid = 4.5) -> 0 bits/row
    //   col 1: COL_CODEC_DICT (dict_len = 2: [-0.0, 3.0]) -> 1 bit/row (row 0 -> -0.0, row 1 -> 3.0)
    //   col 2: COL_CODEC_SORTABLE_BITPACK (bw = 1, tz = 52, min = 1.0) -> row 0 = 1.0, row 1 = 2.0
    //   col 3: COL_CODEC_CENTROID_XOR (bw = 1, tz = 63, anchor = 1.5) -> row 0 = 1.5, row 1 = -1.5
    //   col 4: COL_CODEC_RAW (64 bits/row) -> row 0 = -12.75, row 1 = 99.125
    // Row bit width = 0 + 1 + 1 + 1 + 64 = 67 bits/row => 2 rows = 134 bits => 17 packed bytes!
    let mut buf = [0u8; 512];
    let dims = 5u32;
    let m = 2u32;
    let mut pos = 64usize;

    // Section 1: min[5], max[5], mean[5], scale[5] (20 * 8 = 160 B)
    let sec1: [f64; 20] = [
        4.5, -0.0, 1.0, -1.5, -12.75, // min
        4.5, 3.0, 2.0, 1.5, 99.125, // max
        4.5, 1.5, 1.5, 0.0, 43.1875, // mean
        0.0, 1.5, 0.5, 1.5, 55.9375, // scale
    ];
    for val in sec1 {
        buf[pos..pos + 8].copy_from_slice(&val.to_le_bytes());
        pos += 8;
    }

    let tree_off = pos as u64;
    buf[pos] = NODE_TAG_LEAF;
    pos += 1;
    buf[pos] = LEAF_CODEC_ADAPTIVE_COL << 2;
    pos += 1;
    buf[pos..pos + 4].copy_from_slice(&0u32.to_le_bytes()); // leaf_id
    pos += 4;
    buf[pos..pos + 4].copy_from_slice(&m.to_le_bytes()); // point_count
    pos += 4;
    // Centroid [f64; 5]
    for c in [4.5f64, 1.5, 1.5, 0.0, 43.1875] {
        buf[pos..pos + 8].copy_from_slice(&c.to_le_bytes());
        pos += 8;
    }
    let res_len_pos = pos;
    pos += 4;
    let res_start = pos;

    // Descriptors:
    // col 0: Const
    buf[pos] = COL_CODEC_CONST;
    pos += 1;
    // col 1: Dict (len=2: -0.0, 3.0)
    buf[pos] = COL_CODEC_DICT;
    buf[pos + 1] = 2;
    pos += 2;
    buf[pos..pos + 8].copy_from_slice(&(-0.0f64).to_le_bytes());
    pos += 8;
    buf[pos..pos + 8].copy_from_slice(&3.0f64.to_le_bytes());
    pos += 8;
    // col 2: SortableBitPack (bw=1, tz=52, min=1.0)
    buf[pos] = COL_CODEC_SORTABLE_BITPACK;
    buf[pos + 1] = 1;
    buf[pos + 2] = 52;
    pos += 3;
    buf[pos..pos + 8].copy_from_slice(&1.0f64.to_le_bytes());
    pos += 8;
    // col 3: CentroidXor (bw=1, tz=63, anchor=1.5)
    buf[pos] = COL_CODEC_CENTROID_XOR;
    buf[pos + 1] = 1;
    buf[pos + 2] = 63;
    pos += 3;
    buf[pos..pos + 8].copy_from_slice(&1.5f64.to_le_bytes());
    pos += 8;
    // col 4: Raw
    buf[pos] = COL_CODEC_RAW;
    pos += 1;

    // Pack 2 rows LSB-first into 17 bytes:
    let packed_start = pos;
    let mut bit_pos = 0usize;
    let mut write_bits = |b: &mut [u8], val: u64, bw: u8| {
        for i in 0..bw {
            if ((val >> i) & 1) != 0 {
                let bp = bit_pos + (i as usize);
                b[packed_start + (bp >> 3)] |= 1u8 << (bp & 7);
            }
        }
        bit_pos += bw as usize;
    };
    // Row 0: col1=0 (-0.0), col2=0 (1.0), col3=0 (1.5), col4=-12.75
    write_bits(&mut buf, 0, 1);
    write_bits(&mut buf, 0, 1);
    write_bits(&mut buf, 0, 1);
    write_bits(&mut buf, (-12.75f64).to_bits(), 64);
    // Row 1: col1=1 (3.0), col2=1 (2.0), col3=1 (-1.5), col4=99.125
    write_bits(&mut buf, 1, 1);
    write_bits(&mut buf, 1, 1);
    write_bits(&mut buf, 1, 1);
    write_bits(&mut buf, 99.125f64.to_bits(), 64);

    let packed_bytes = bit_pos.div_ceil(8);
    assert_eq!(packed_bytes, 17);
    pos += packed_bytes;

    let res_len = (pos - res_start) as u32;
    buf[res_len_pos..res_len_pos + 4].copy_from_slice(&res_len.to_le_bytes());

    let footer_off = pos as u64;
    let tree_len = footer_off - tree_off;
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    buf[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
    buf[6..8].copy_from_slice(&flags.to_le_bytes());
    buf[8..12].copy_from_slice(&dims.to_le_bytes());
    buf[12..20].copy_from_slice(&(m as u64).to_le_bytes());
    buf[20..24].copy_from_slice(&1u32.to_le_bytes());
    buf[24..28].copy_from_slice(&1u32.to_le_bytes());
    buf[28..30].copy_from_slice(&0u16.to_le_bytes());
    buf[30] = 16;
    buf[31] = 16;
    buf[32..36].copy_from_slice(&64u32.to_le_bytes());
    buf[36..44].copy_from_slice(&tree_off.to_le_bytes());
    buf[44..52].copy_from_slice(&tree_len.to_le_bytes());
    buf[52..60].copy_from_slice(&footer_off.to_le_bytes());
    let hcrc = crc32_ieee(&buf[0..60]);
    buf[60..64].copy_from_slice(&hcrc.to_le_bytes());
    let pcrc = crc32_ieee(&buf[0..footer_off as usize]);
    buf[pos..pos + 4].copy_from_slice(&pcrc.to_le_bytes());
    pos += 4;

    let view = VuxbView::parse(&buf[..pos]).expect("zero-alloc parse adaptive leaf");
    let hit = view
        .query_point(&[4.5, 0.0, 1.5, 0.0, 0.0])
        .expect("query_point")
        .expect("hit");
    assert_eq!(hit.leaf_point_count, 2);

    let expected = [
        [4.5f64, -0.0, 1.0, 1.5, -12.75],
        [4.5f64, 3.0, 2.0, -1.5, 99.125],
    ];
    let mut scratch = [0.0f64; 5];
    let mut row_idx = 0usize;
    let cnt = view
        .for_each_leaf_record(hit.leaf_byte_offset, &mut scratch, |_id, rec| {
            for j in 0..5 {
                assert_eq!(
                    rec[j].to_bits(),
                    expected[row_idx][j].to_bits(),
                    "zero-alloc adaptive mismatch at row={row_idx} col={j}"
                );
            }
            row_idx += 1;
        })
        .expect("for_each_leaf_record");
    assert_eq!(cnt, 2);
    assert_eq!(row_idx, 2);
}
