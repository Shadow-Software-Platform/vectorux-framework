//! Phase P6 Verification Suite — Clean-Room RFC 8878 ZSTD, `.spz` v4 + Wigner D-Matrix SH,
//! 1,000,000-Splat Hierarchical LOD Splat Tree, and Analytic 3D Ray-Ellipsoid Picking
//! (`VUX-SPEC-14` §3).

#![forbid(unsafe_code)]

use std::time::Instant;

use vux_bsp::DecodeBudget;
use vux_math::det_f64::{TAU, abs_f64, sin_cos_f64, sqrt_f64};
use vux_math::{Camera3D, GaussianSplat3D, OklchColor, Vec3, VuxError};
use vux_splat::{
    CoordSystem, SplatCloud, SplatCodecError, SplatLodTree, SplatPickBvh, SpzCoordinateSystem,
    WignerShTransform, ZSTD_FRAME_MAGIC, ZSTD_SPZ_EXTENSION_MAGIC, compress_zstd, decode_lod_chunk,
    decompress_zstd, decompress_zstd_with_skippables, encode_lod_bundle, encode_skippable_frame,
    eval_sh_basis_l1, eval_sh_basis_l2, eval_sh_basis_l3, parse_lod_manifest_json, parse_spz,
    pick_splat_ray, pick_splats_in_frustum, quat_to_rot_matrix, rotate_sh_ac_f64, select_lod_cut,
    sh_ac_floats_per_splat, write_ply_binary, write_spz_v4, xxh64,
};

struct SplitMix64(u64);
impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn make_sh3_cloud(count: usize, seed: u64) -> SplatCloud {
    let mut rng = SplitMix64::new(seed);
    let ac_per = sh_ac_floats_per_splat(3);
    let mut splats = Vec::with_capacity(count);
    let mut sh = Vec::with_capacity(count * ac_per);

    for i in 0..count {
        let p = Vec3::new(
            (rng.next_f64() - 0.5) * 4.0,
            (rng.next_f64() - 0.5) * 3.0,
            (rng.next_f64() - 0.5) * 4.0,
        );
        let s = Vec3::new(
            0.04 + rng.next_f64() * 0.25,
            0.04 + rng.next_f64() * 0.25,
            0.04 + rng.next_f64() * 0.25,
        );
        let q = [
            0.5 + rng.next_f64(),
            rng.next_f64() - 0.5,
            rng.next_f64() - 0.5,
            rng.next_f64() - 0.5,
        ];
        let op = 0.2 + rng.next_f64() * 0.75;
        let col = OklchColor::new(
            0.35 + rng.next_f64() * 0.45,
            0.04 + rng.next_f64() * 0.08,
            rng.next_f64() * TAU,
            1.0,
        );
        let sp = GaussianSplat3D::new_normalized(p, s, q, op, col, sh.len() as u32, 3, i as u32)
            .expect("valid splat");
        splats.push(sp);
        for _ in 0..ac_per {
            sh.push((rng.next_f64() - 0.5) * 0.6);
        }
    }
    SplatCloud::new(splats, sh, 3, CoordSystem::Rub).expect("valid cloud")
}

/// Evaluates AC SH contribution `(r, g, b)` at unit direction `d` for degree 3.
fn eval_sh3_ac(ac: &[f64], d: Vec3) -> [f64; 3] {
    let b1 = eval_sh_basis_l1(d);
    let b2 = eval_sh_basis_l2(d);
    let b3 = eval_sh_basis_l3(d);
    let mut rgb = [0.0f64; 3];
    for (k, &w) in b1.iter().enumerate() {
        for ch in 0..3 {
            rgb[ch] += w * ac[k * 3 + ch];
        }
    }
    for (k, &w) in b2.iter().enumerate() {
        for ch in 0..3 {
            rgb[ch] += w * ac[(3 + k) * 3 + ch];
        }
    }
    for (k, &w) in b3.iter().enumerate() {
        for ch in 0..3 {
            rgb[ch] += w * ac[(8 + k) * 3 + ch];
        }
    }
    rgb
}

#[test]
fn p6_zstd_rfc8878_all_block_types_huffman_and_bomb_defenses() {
    // 1. Multi-block (> 128 KiB) round-trip exercising RLE + LZ77-FSE + Raw + XXH64 checksum
    let mut multi = Vec::with_capacity(300_000);
    // Block 0: pure RLE (128 KiB of 0x5A)
    multi.resize(131_072, 0x5A);
    // Block 1: repetitive structured binary -> LZ77 + Predefined FSE Compressed_Block
    for i in 0..4000u32 {
        multi.extend_from_slice(b"VUX_SPZ_V4_RECORD_HEADER_0123456");
        multi.extend_from_slice(&(i % 64).to_le_bytes());
    }
    // Block 2: pseudo-random incompressible -> Raw_Block fallback
    let mut rng = SplitMix64::new(0xDEAD_BEEF_1234_5678);
    for _ in 0..24_000 {
        multi.push((rng.next_u64() & 0xFF) as u8);
    }

    let zstd_bytes = compress_zstd(&multi, true).expect("compress multi-block zstd");
    assert_eq!(
        u32::from_le_bytes([zstd_bytes[0], zstd_bytes[1], zstd_bytes[2], zstd_bytes[3]]),
        ZSTD_FRAME_MAGIC
    );
    assert!(
        zstd_bytes.len() < multi.len() / 2,
        "expected strong multi-block compression ({} -> {})",
        multi.len(),
        zstd_bytes.len()
    );
    let dec = decompress_zstd(&zstd_bytes, multi.len() + 1024).expect("decompress multi-block");
    assert_eq!(dec, multi);

    // 2. Direct 4-bit Huffman Compressed_Literals_Block (1-stream) + 0 sequences RFC 8878 frame
    // Symbols: 0='A'(65), 1='B'(66), 2='C'(67) -> assign weights on symbols 0..=67 where only
    // 65(weight=2 -> 1 bit, code '1'), 66(weight=1 -> 2 bits, code '00'), 67(last weight=1 -> '01').
    // Wire direct-4-bit header: header = 127 + 67 = 194 (weights for symbols 0..=66).
    let mut huff_desc = vec![127u8 + 67u8];
    let mut weight_bytes = vec![0u8; 67usize.div_ceil(2)];
    // Symbol 65 is odd -> low nibble of byte 65/2 = 32
    weight_bytes[32] |= 2;
    // Symbol 66 is even -> high nibble of byte 66/2 = 33
    weight_bytes[33] |= 1 << 4;
    huff_desc.extend_from_slice(&weight_bytes);
    // Encode 4 symbols "ABCA":
    // Codes: 'A'=1 (1b), 'B'=00 (2b), 'C'=01 (2b), 'A'=1 (1b).
    // Backward reader reads MSB-down: first 'A'(1), then 'B'(00), then 'C'(01), then 'A'(1).
    // So bits from MSB to LSB below sentinel '1' (bit 6):
    // bit6=1 (sentinel), bit5=1('A'), bit4=0,bit3=0('B'), bit2=0,bit1=1('C'), bit0=1('A') -> 0b01_1_00_01_1 = 0x63!
    let huff_stream = [0x63u8];
    let comp_lit_size = huff_desc.len() + huff_stream.len();
    let regen_size = 4usize;
    let lit_hdr_u24: u32 = 2u32 // Compressed_Literals_Block, size_format=0 (1-stream)
        | ((regen_size as u32) << 4)
        | ((comp_lit_size as u32) << 14);
    let mut comp_block = Vec::new();
    comp_block.push((lit_hdr_u24 & 0xFF) as u8);
    comp_block.push(((lit_hdr_u24 >> 8) & 0xFF) as u8);
    comp_block.push(((lit_hdr_u24 >> 16) & 0xFF) as u8);
    comp_block.extend_from_slice(&huff_desc);
    comp_block.extend_from_slice(&huff_stream);
    comp_block.push(0); // num_sequences = 0

    let mut huff_frame = Vec::new();
    huff_frame.extend_from_slice(&ZSTD_FRAME_MAGIC.to_le_bytes());
    huff_frame.push(0x24); // single_segment=1, checksum=1, fcs=1B
    huff_frame.push(4); // fcs = 4 bytes
    let bh = 1u32 | (2u32 << 1) | ((comp_block.len() as u32) << 3);
    huff_frame.push((bh & 0xFF) as u8);
    huff_frame.push(((bh >> 8) & 0xFF) as u8);
    huff_frame.push(((bh >> 16) & 0xFF) as u8);
    huff_frame.extend_from_slice(&comp_block);
    let ck = (xxh64(b"ABCA", 0) & 0xFFFF_FFFF) as u32;
    huff_frame.extend_from_slice(&ck.to_le_bytes());

    let huff_dec = decompress_zstd(&huff_frame, 64).expect("decode Huffman literals frame");
    assert_eq!(huff_dec, b"ABCA");

    // 3. Streaming RLE ZSTD Bomb (WITHOUT Frame_Content_Size!) rejected cleanly before OOM
    let mut rle_bomb = Vec::new();
    rle_bomb.extend_from_slice(&ZSTD_FRAME_MAGIC.to_le_bytes());
    rle_bomb.push(0x00); // windowed, no FCS, no checksum
    rle_bomb.push(0x40); // window_log = 10 + 8 = 18 (256 KiB)
    for bidx in 0..8u32 {
        let last = if bidx == 7 { 1u32 } else { 0u32 };
        let bh = last | (1u32 << 1) | ((131_072u32) << 3);
        rle_bomb.push((bh & 0xFF) as u8);
        rle_bomb.push(((bh >> 8) & 0xFF) as u8);
        rle_bomb.push(((bh >> 16) & 0xFF) as u8);
        rle_bomb.push(0xEE);
    }
    let bomb_err = decompress_zstd(&rle_bomb, 65_536);
    assert!(
        matches!(bomb_err, Err(VuxError::ResourceLimitExceeded { .. })),
        "expected ResourceLimitExceeded on RLE bomb, got {bomb_err:?}"
    );

    // 4. Skippable 0x184D2A53 extension frame preservation
    let skip = encode_skippable_frame(3, b"SPZ_ADOBE_coordinate_system=RFU").expect("skip frame");
    let mut with_skip = skip;
    with_skip.extend_from_slice(&huff_frame);
    let (dec_s, skips) = decompress_zstd_with_skippables(&with_skip, 1024).expect("dec with skip");
    assert_eq!(dec_s, b"ABCA");
    assert_eq!(skips.len(), 1);
    assert_eq!(skips[0].magic, ZSTD_SPZ_EXTENSION_MAGIC);

    // 5. Multi-block Treeless_Literals_Block + RLE_Mode & Repeat_Mode sequence tables
    // Block 0: Compressed_Literals_Block ("ABCA") + 1 RLE sequence (LL=4, OF=1(rep0=1), ML=3) -> "ABCAAAA" (7 B)
    // Wait: offset_value = 1 with lit_len=4 -> rep[0] = 1 -> copies 'A' 3 times -> "ABCAAAA"!
    let mut b0 = Vec::new();
    b0.push((lit_hdr_u24 & 0xFF) as u8);
    b0.push(((lit_hdr_u24 >> 8) & 0xFF) as u8);
    b0.push(((lit_hdr_u24 >> 16) & 0xFF) as u8);
    b0.extend_from_slice(&huff_desc);
    b0.extend_from_slice(&huff_stream);
    b0.push(1); // num_seq = 1
    // scm: ll=RLE(1), of=RLE(1), ml=RLE(1) -> (1<<6)|(1<<4)|(1<<2) = 0x54
    b0.push(0x54);
    b0.push(4); // ll RLE symbol = 4 (lit_len = 4, 0 extra bits)
    b0.push(0); // of RLE symbol = 0 (offset_value = 1<<0 + 0 = 1 -> rep[0] = 1, 0 extra bits)
    b0.push(0); // ml RLE symbol = 0 (match_len = 3, 0 extra bits)
    b0.push(0x01); // empty backward bitstream with sentinel bit 0 = 1

    // Block 1: Treeless_Literals_Block (reuses Block 0's Huffman table!) + Repeat_Mode sequences!
    let treeless_hdr: u32 = 3u32 // Treeless_Literals_Block, size_format=0 (1-stream)
        | (4u32 << 4)            // regen_size = 4
        | (1u32 << 14);          // comp_size = 1 byte (just huff_stream)
    let mut b1 = Vec::new();
    b1.push((treeless_hdr & 0xFF) as u8);
    b1.push(((treeless_hdr >> 8) & 0xFF) as u8);
    b1.push(((treeless_hdr >> 16) & 0xFF) as u8);
    b1.extend_from_slice(&huff_stream);
    b1.push(1); // num_seq = 1
    // scm: all Repeat_Mode(3) -> (3<<6)|(3<<4)|(3<<2) = 0xFC
    b1.push(0xFC);
    b1.push(0x01); // empty backward bitstream with sentinel

    let mut two_block = Vec::new();
    two_block.extend_from_slice(&ZSTD_FRAME_MAGIC.to_le_bytes());
    two_block.push(0x24); // single_segment=1, checksum=1, fcs=1B
    two_block.push(14); // 7 + 7 = 14 bytes
    let bh0 = (2u32 << 1) | ((b0.len() as u32) << 3);
    two_block.extend_from_slice(&[(bh0 & 0xFF) as u8, ((bh0 >> 8) & 0xFF) as u8, ((bh0 >> 16) & 0xFF) as u8]);
    two_block.extend_from_slice(&b0);
    let bh1 = 1u32 | (2u32 << 1) | ((b1.len() as u32) << 3);
    two_block.extend_from_slice(&[(bh1 & 0xFF) as u8, ((bh1 >> 8) & 0xFF) as u8, ((bh1 >> 16) & 0xFF) as u8]);
    two_block.extend_from_slice(&b1);
    let ck2 = (xxh64(b"ABCAAAAABCAAAA", 0) & 0xFFFF_FFFF) as u32;
    two_block.extend_from_slice(&ck2.to_le_bytes());
    assert_eq!(
        decompress_zstd(&two_block, 128).expect("decode treeless + RLE + repeat seq"),
        b"ABCAAAAABCAAAA"
    );

    // 6. Crafted in-stream `.spz` v4 ZSTD decompression bomb (num_points=1, stream 0 expands to 256 KiB)
    let mut spz4_bomb = vec![0u8; 32];
    spz4_bomb[0..4].copy_from_slice(b"NGSP");
    spz4_bomb[4..8].copy_from_slice(&4u32.to_le_bytes());
    spz4_bomb[8..12].copy_from_slice(&1u32.to_le_bytes()); // claims only 1 splat!
    spz4_bomb[12] = 0; // sh_degree = 0
    spz4_bomb[13] = 12;
    spz4_bomb[14] = 0;
    spz4_bomb[15] = SpzCoordinateSystem::Rub as u8;
    spz4_bomb[16] = 5; // 5 streams
    spz4_bomb.extend_from_slice(&compress_zstd(&vec![0xAAu8; 262_144], false).unwrap());
    let spz4_bomb_err = parse_spz(
        &spz4_bomb,
        DecodeBudget {
            max_records: 100,
            max_alloc_bytes: 8_192,
        },
    );
    assert!(
        matches!(
            spz4_bomb_err,
            Err(SplatCodecError::Vux(VuxError::ResourceLimitExceeded { .. }))
        ),
        "expected ResourceLimitExceeded on in-stream SPZ v4 bomb, got {spz4_bomb_err:?}"
    );
}

#[test]
fn p6_wigner_d_matrix_orthogonality_and_spz_v4_all_frames_sh3() {
    let mut rng = SplitMix64::new(0x5749_474E_4552_0001);
    // Test exact orthogonality & directional SH invariance across ALL 16 coordinate systems
    // PLUS a non-trivial arbitrary 3D rotation!
    let mut test_matrices: Vec<(&str, [[f64; 3]; 3])> = SpzCoordinateSystem::ALL
        .iter()
        .map(|&c| (c.as_str(), c.to_rub_matrix()))
        .collect();
    let (s, c) = sin_cos_f64(0.73);
    let axis = Vec3::new(1.0, 2.0, -1.5).normalized_or(Vec3::Y);
    let q_arb = [c, axis.x * s, axis.y * s, axis.z * s];
    test_matrices.push(("ARB_SO3", quat_to_rot_matrix(q_arb)));

    // Deterministic SH degree-3 test coefficients
    let mut base_ac = [0.0f64; 45];
    for v in &mut base_ac {
        *v = (rng.next_f64() - 0.5) * 1.4;
    }

    let mut max_ortho_err = 0.0f64;
    let mut max_dir_err = 0.0f64;

    for (name, rot) in &test_matrices {
        let w = WignerShTransform::from_ortho_matrix(rot).expect(name);

        // Verify D_l^T * D_l == I for L=1, 2, 3
        for r in 0..3 {
            for col in 0..3 {
                let mut dot = 0.0;
                for k in 0..3 {
                    dot += w.d1[k][r] * w.d1[k][col];
                }
                let exp = if r == col { 1.0 } else { 0.0 };
                max_ortho_err = max_ortho_err.max(abs_f64(dot - exp));
            }
        }
        for r in 0..5 {
            for col in 0..5 {
                let mut dot = 0.0;
                for k in 0..5 {
                    dot += w.d2[k][r] * w.d2[k][col];
                }
                let exp = if r == col { 1.0 } else { 0.0 };
                max_ortho_err = max_ortho_err.max(abs_f64(dot - exp));
            }
        }
        for r in 0..7 {
            for col in 0..7 {
                let mut dot = 0.0;
                for k in 0..7 {
                    dot += w.d3[k][r] * w.d3[k][col];
                }
                let exp = if r == col { 1.0 } else { 0.0 };
                max_ortho_err = max_ortho_err.max(abs_f64(dot - exp));
            }
        }

        // Verify (D_l * c)^T Y_l(R * d) == c^T Y_l(d) across 20 random unit directions
        let mut rot_ac = base_ac;
        rotate_sh_ac_f64(&mut rot_ac, 3, rot).expect("rotate sh");
        for _ in 0..20 {
            let d = Vec3::new(
                rng.next_f64() * 2.0 - 1.0,
                rng.next_f64() * 2.0 - 1.0,
                rng.next_f64() * 2.0 - 1.0,
            )
            .normalized_or(Vec3::Z);
            let rd = Vec3::new(
                rot[0][0] * d.x + rot[0][1] * d.y + rot[0][2] * d.z,
                rot[1][0] * d.x + rot[1][1] * d.y + rot[1][2] * d.z,
                rot[2][0] * d.x + rot[2][1] * d.y + rot[2][2] * d.z,
            );
            let orig_rgb = eval_sh3_ac(&base_ac, d);
            let rot_rgb = eval_sh3_ac(&rot_ac, rd);
            for ch in 0..3 {
                max_dir_err = max_dir_err.max(abs_f64(orig_rgb[ch] - rot_rgb[ch]));
            }
        }
    }

    assert!(
        max_ortho_err < 1.0e-11,
        "Wigner D-matrix orthogonality error {max_ortho_err:e} >= 1e-11"
    );
    assert!(
        max_dir_err < 1.0e-11,
        "Wigner D-matrix directional invariance error {max_dir_err:e} >= 1e-11"
    );

    // Full `.spz` v4 SH degree-3 round-trip across RUB, RDF, RFU (Z-up proper), and RBU (Z-up reflection)
    let cloud = make_sh3_cloud(256, 0x5350_5A34_0001);
    let ply_bytes = write_ply_binary(&cloud).expect("ply");

    for coord in [
        SpzCoordinateSystem::Rub,
        SpzCoordinateSystem::Rdf,
        SpzCoordinateSystem::Rfu,
        SpzCoordinateSystem::Rbu,
    ] {
        let spz4 = write_spz_v4(&cloud, coord).expect("write spz v4");
        assert!(spz4.starts_with(b"NGSP"));
        assert_eq!(u32::from_le_bytes([spz4[4], spz4[5], spz4[6], spz4[7]]), 4);
        assert!(
            spz4.len() < ply_bytes.len() / 2,
            "SPZ v4 ({}) should be well under half of PLY ({})",
            spz4.len(),
            ply_bytes.len()
        );

        let dec = parse_spz(&spz4, DecodeBudget::default()).expect("parse spz v4");
        assert_eq!(dec.splats.len(), cloud.splats.len());
        assert_eq!(dec.sh_degree, 3);
        assert_eq!(dec.coordinate_system, CoordSystem::Rub);

        for (i, (a, b)) in cloud.splats.iter().zip(dec.splats.iter()).enumerate() {
            assert!(
                (a.center - b.center).length() < 2.0e-3,
                "coord={coord:?} splat {i} center mismatch"
            );
            assert!(
                abs_f64(a.scale.x - b.scale.x) / a.scale.x < 0.08
                    && abs_f64(a.scale.y - b.scale.y) / a.scale.y < 0.08
                    && abs_f64(a.scale.z - b.scale.z) / a.scale.z < 0.08,
                "coord={coord:?} splat {i} scale mismatch"
            );
            assert!(
                abs_f64(a.opacity - b.opacity) < 0.01,
                "coord={coord:?} splat {i} opacity mismatch"
            );
            // Covariance matrix parity (invariant under reflection column flip + quat sign!)
            let ca = a.covariance_3d();
            let cb = b.covariance_3d();
            let mut diff_sq = 0.0;
            let mut norm_sq = 0.0;
            for r in 0..3 {
                for c in 0..3 {
                    let d = ca.m[r][c] - cb.m[r][c];
                    diff_sq += d * d;
                    norm_sq += ca.m[r][c] * ca.m[r][c];
                }
            }
            let rel_cov_err = sqrt_f64(diff_sq) / sqrt_f64(norm_sq).max(1e-12);
            assert!(
                rel_cov_err < 0.14,
                "coord={coord:?} splat {i} cov rel err {rel_cov_err}"
            );

            // SH AC evaluation along probe direction matches within 8-bit quantization tolerance
            let probe = Vec3::new(0.4, -0.7, 0.5916079783).normalized_or(Vec3::Y);
            let rgb_a = eval_sh3_ac(&cloud.sh_coeffs[i * 45..(i + 1) * 45], probe);
            let rgb_b = eval_sh3_ac(&dec.sh_coeffs[i * 45..(i + 1) * 45], probe);
            for ch in 0..3 {
                assert!(
                    abs_f64(rgb_a[ch] - rgb_b[ch]) < 0.15,
                    "coord={coord:?} splat {i} ch={ch} SH eval mismatch: {} vs {}",
                    rgb_a[ch],
                    rgb_b[ch]
                );
            }
        }

        // Strict DecodeBudget rejection on `.spz` v4
        let tight = DecodeBudget {
            max_records: 64,
            max_alloc_bytes: 1024 * 1024,
        };
        assert_eq!(
            parse_spz(&spz4, tight),
            Err(SplatCodecError::Vux(VuxError::ResourceLimitExceeded {
                limit: 64,
                requested: 256,
            }))
        );
    }
}

#[test]
fn p6_hierarchical_lod_tree_1m_budget_and_bundle_roundtrip() {
    // 1. Build 1,000,000 deterministic splats and enforce strict <= 100,000 budget across 5 zooms
    let mut rng = SplitMix64::new(0x4C4F_4431_4D00_0001);
    let n = 1_000_000usize;
    let mut splats = Vec::with_capacity(n);
    for i in 0..n {
        let p = Vec3::new(
            (rng.next_f64() - 0.5) * 20.0,
            (rng.next_f64() - 0.5) * 12.0,
            (rng.next_f64() - 0.5) * 20.0,
        );
        let s = Vec3::new(0.05, 0.05, 0.05);
        let sp = GaussianSplat3D {
            center: p,
            scale: s,
            rot_quat: [1.0, 0.0, 0.0, 0.0],
            opacity: 0.75,
            color: OklchColor::new(0.6, 0.08, ((i % 360) as f64) * (TAU / 360.0), 1.0),
            sh_offset: 0,
            sh_degree: 0,
            cluster_id: (i % 16) as u32,
        };
        splats.push(sp);
    }

    let t0 = Instant::now();
    let tree = SplatLodTree::build(&splats, 4096, 512).expect("build 1M LOD tree");
    let build_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(tree.total_source_splats, n);
    assert!(tree.nodes.len() > 250);
    println!(
        "[P6 LOD 1M] built {} nodes from {} splats in {:.2} ms",
        tree.nodes.len(),
        n,
        build_ms
    );

    let zoom_distances = [1.5, 4.0, 10.0, 25.0, 80.0];
    for &dist in &zoom_distances {
        let cam = Camera3D {
            eye: Vec3::new(0.0, 1.0, dist),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 200.0,
            zoom: 1.0,
            orthographic: false,
        };
        let cut100k = select_lod_cut(&tree, &cam, 1280.0, 720.0, 100_000).expect("cut 100k");
        assert!(
            cut100k.splats.len() <= 100_000 && !cut100k.splats.is_empty(),
            "dist={dist}: cut len {} outside (0, 100_000]",
            cut100k.splats.len()
        );
        // Deterministic repeat cut
        let cut100k_b = select_lod_cut(&tree, &cam, 1280.0, 720.0, 100_000).expect("cut repeat");
        assert_eq!(cut100k.selected_node_ids, cut100k_b.selected_node_ids);
        assert_eq!(cut100k.splats.len(), cut100k_b.splats.len());

        let cut250k = select_lod_cut(&tree, &cam, 1280.0, 720.0, 250_000).expect("cut 250k");
        assert!(cut250k.splats.len() <= 250_000);
        assert!(cut250k.splats.len() >= cut100k.splats.len());
    }

    // 2. Serialize `lod-meta.json` + `.vuxs` chunks and verify lossless chunk decode + tamper check
    let small_tree = SplatLodTree::build(&splats[..2048], 256, 64).expect("build 2k LOD tree");
    let bundle = encode_lod_bundle(&small_tree).expect("encode lod bundle");
    assert_eq!(bundle.manifest.schema_version, "vux-splat-lod-meta/v1");
    assert_eq!(bundle.manifest.node_count, small_tree.nodes.len());
    assert!(bundle.manifest_json.contains("\"vux-splat-lod-meta/v1\""));
    let parsed_manifest =
        parse_lod_manifest_json(&bundle.manifest_json).expect("parse lod-meta.json");
    assert_eq!(parsed_manifest.root_id, bundle.manifest.root_id);
    assert_eq!(parsed_manifest.node_count, bundle.manifest.node_count);
    assert_eq!(
        parsed_manifest.total_source_splats,
        bundle.manifest.total_source_splats
    );
    assert_eq!(parsed_manifest.nodes.len(), bundle.manifest.nodes.len());
    assert_eq!(
        parsed_manifest.nodes[0].chunk_sha256,
        bundle.manifest.nodes[0].chunk_sha256
    );
    assert_eq!(bundle.chunks.len(), small_tree.nodes.len());

    let root_meta = &bundle.manifest.nodes[small_tree.root_id as usize];
    let (_, root_bytes) = &bundle.chunks[small_tree.root_id as usize];
    let decoded_root = decode_lod_chunk(
        root_bytes,
        Some(&root_meta.chunk_sha256),
        DecodeBudget::default(),
    )
    .expect("decode root vuxs chunk");
    assert_eq!(decoded_root.len(), root_meta.splat_count);

    // Tampered chunk rejected via SHA-256 verification
    let mut tampered = root_bytes.clone();
    tampered[0] ^= 0xFF;
    assert_eq!(
        decode_lod_chunk(
            &tampered,
            Some(&root_meta.chunk_sha256),
            DecodeBudget::default()
        ),
        Err(VuxError::CorruptStream)
    );
}

#[test]
fn p6_analytic_3d_ray_ellipsoid_picking_and_frustum_marquee() {
    let (s45, c45) = sin_cos_f64(core::f64::consts::FRAC_PI_4 * 0.5);
    let rot_y45 = [c45, 0.0, s45, 0.0];

    let splats = vec![
        // Splat 0: translucent near splat (opacity 0.05 < min_opacity 0.2 -> must be skipped!)
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.25, 0.25, 0.25),
            [1.0, 0.0, 0.0, 0.0],
            0.05,
            OklchColor::new(0.6, 0.08, 0.5, 1.0),
            0,
            0,
            10,
        )
        .unwrap(),
        // Splat 1: front rotated anisotropic ellipsoid at z = 0.0 (expected hit!)
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.4, 0.15, 0.2),
            rot_y45,
            0.92,
            OklchColor::new(0.7, 0.10, 1.2, 1.0),
            0,
            0,
            42,
        )
        .unwrap(),
        // Splat 2: occluded back ellipsoid directly behind Splat 1 at z = -2.0
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, -2.0),
            Vec3::new(0.5, 0.5, 0.5),
            [1.0, 0.0, 0.0, 0.0],
            0.98,
            OklchColor::new(0.5, 0.09, 2.8, 1.0),
            0,
            0,
            99,
        )
        .unwrap(),
        // Splat 3: off-axis splat at x = +2.5, z = 0.0
        GaussianSplat3D::new_normalized(
            Vec3::new(2.5, 0.0, 0.0),
            Vec3::new(0.2, 0.2, 0.2),
            [1.0, 0.0, 0.0, 0.0],
            0.88,
            OklchColor::new(0.65, 0.07, 4.1, 1.0),
            0,
            0,
            77,
        )
        .unwrap(),
    ];

    let bvh = SplatPickBvh::build(&splats, 3.0).expect("build pick bvh");

    // Direct center ray from z = +5.0 towards -Z hits Splat 1 at t = 5.0, world_pos = (0, 0, 0)
    let hit = pick_splat_ray(
        &bvh,
        &splats,
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::new(0.0, 0.0, -1.0),
        3.0,
        0.2,
    )
    .expect("must hit front splat 1");
    assert_eq!(hit.splat_index, 1);
    assert_eq!(hit.cluster_id, 42);
    assert!(
        (hit.world_pos - Vec3::ZERO).length() < 1.0e-4,
        "expected sub-millimeter hit accuracy, got {:?}",
        hit.world_pos
    );
    assert!(abs_f64(hit.t_hit - 5.0) < 1.0e-6);
    assert!(abs_f64(hit.peak_alpha - 0.92) < 1.0e-6);

    // Off-axis ray missing all ellipsoids returns None
    let miss = pick_splat_ray(
        &bvh,
        &splats,
        Vec3::new(-4.0, 3.0, 5.0),
        Vec3::new(0.0, 0.0, -1.0),
        3.0,
        0.2,
    );
    assert!(miss.is_none());

    // Ray pointing away (+Z) misses behind-origin splats
    let behind = pick_splat_ray(
        &bvh,
        &splats,
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::new(0.0, 0.0, 1.0),
        3.0,
        0.2,
    );
    assert!(behind.is_none());

    // Frustum marquee selection selects center splats (1 & 2) but excludes Splat 0 (low opacity) and Splat 3 (x = +2.5)
    let cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 50.0,
        zoom: 1.0,
        orthographic: false,
    };
    let selected =
        pick_splats_in_frustum(&splats, &cam, 1.0, [-0.25, -0.25, 0.25, 0.25], 0.2).expect("marquee");
    assert_eq!(selected, vec![1, 2]);
}
