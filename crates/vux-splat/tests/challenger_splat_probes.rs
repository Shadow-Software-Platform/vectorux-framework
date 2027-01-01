//! Gate 2 Adversarial & Boundary Probes for `vux-splat` Clean-Room Codecs.

#![forbid(unsafe_code)]

use vux_bsp::DecodeBudget;
use vux_math::{GaussianSplat3D, OklchColor, Vec3, VuxError, crc32_ieee};
use vux_splat::{
    CoordSystem, SplatCloud, SplatCodecError, compress_gzip, decompress_gzip,
    parse_glb_khr_gaussian_splatting, parse_ply, parse_spz, write_glb_khr_gaussian_splatting,
    write_ply_binary,
};

struct BitPush {
    bytes: Vec<u8>,
    buf: u64,
    cnt: u8,
}

impl BitPush {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            buf: 0,
            cnt: 0,
        }
    }
    fn push(&mut self, v: u32, n: u8) {
        self.buf |= (v as u64) << self.cnt;
        self.cnt += n;
        while self.cnt >= 8 {
            self.bytes.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.cnt -= 8;
        }
    }
    fn push_msb(&mut self, code: u16, n: u8) {
        let mut rev = 0u32;
        for i in 0..n {
            if ((code >> (n - 1 - i)) & 1) != 0 {
                rev |= 1u32 << i;
            }
        }
        self.push(rev, n);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.cnt > 0 {
            self.bytes.push((self.buf & 0xFF) as u8);
        }
        self.bytes
    }
}

/// Hand-crafts a valid RFC 1951 dynamic-Huffman (`BTYPE=10`) gzip bomb expanding to
/// `repeat_blocks * 258 + 1` `'A'` bytes using minimal 2-bit dynamic Huffman codes.
fn build_dynamic_huffman_bomb(repeat_blocks: usize) -> Vec<u8> {
    // Alphabet symbols used:
    // lit 65 ('A') -> len 2 ('00' = 0)
    // lit 256 (EOB) -> len 2 ('01' = 1)
    // lit 285 (len=258, extra=0) -> len 2 ('10' = 2)
    // spare lit 284 -> len 2 ('11' = 3) so Kraft sum = 4 * (1/4) = 1.0 exact!
    // dist 0 (dist=1, extra=0) -> len 1 ('0' = 0)
    let mut bw = BitPush::new();
    bw.push(1, 1); // BFINAL = 1
    bw.push(2, 2); // BTYPE = 10 (dynamic)
    bw.push(286 - 257, 5); // HLIT = 286
    bw.push(0, 5); // HDIST = 1
    bw.push(18 - 4, 4); // HCLEN = 18

    // CL_ORDER: [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]
    // Use code-length symbols: 1 (len=2), 2 (len=2), 17 (len=2), 18 (len=2)
    let cl_lens: [u32; 18] = [0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2];
    for &l in &cl_lens {
        bw.push(l, 3);
    }
    // Canonical codes: 1='00'(0), 2='01'(1), 17='10'(2), 18='11'(3)
    // 0..65: 65 zeros -> sym 18, extra=54 (54 + 11 = 65)
    bw.push_msb(3, 2);
    bw.push(54, 7);
    // 65 ('A'): len 2 -> sym 2
    bw.push_msb(1, 2);
    // 66..256: 190 zeros -> 138 + 52
    bw.push_msb(3, 2);
    bw.push(127, 7); // 138
    bw.push_msb(3, 2);
    bw.push(41, 7); // 52
    // 256 (EOB): len 2
    bw.push_msb(1, 2);
    // 257..284: 27 zeros -> sym 18, extra=16 (16 + 11 = 27)
    bw.push_msb(3, 2);
    bw.push(16, 7);
    // 284, 285: len 2, len 2
    bw.push_msb(1, 2);
    bw.push_msb(1, 2);
    // dist 0: len 1
    bw.push_msb(0, 2);

    // Payload: 'A' (00), then repeat_blocks * (len 285 ('11') + dist 0 ('0')), then EOB ('01')
    bw.push_msb(0, 2);
    for _ in 0..repeat_blocks {
        bw.push_msb(3, 2);
        bw.push_msb(0, 1);
    }
    bw.push_msb(1, 2);

    let out_len = 1 + repeat_blocks * 258;
    let payload = vec![b'A'; out_len];

    let mut gz = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
    gz.extend_from_slice(&bw.finish());
    gz.extend_from_slice(&crc32_ieee(&payload).to_le_bytes());
    gz.extend_from_slice(&(out_len as u32).to_le_bytes());
    gz
}

#[test]
fn gzip_truncation_crc_isize_trailing_and_dynamic_huffman_bomb_boundaries() {
    let gz = compress_gzip(b"VectorUX-Gzip-Boundary-Payload-1234567890").unwrap();

    // 1. Truncated streams at every offset < full len
    for cut in 0..gz.len() {
        assert!(
            decompress_gzip(&gz[..cut], 4096).is_err(),
            "truncated gzip at len={cut} must fail"
        );
    }

    // 2. Corrupt ISIZE (last 4 bytes) while keeping CRC32 intact
    let mut bad_isize = gz.clone();
    let n = bad_isize.len();
    bad_isize[n - 1] ^= 0x01;
    assert_eq!(decompress_gzip(&bad_isize, 4096), Err(VuxError::CorruptStream));

    // 3. Corrupt CRC32
    let mut bad_crc = gz.clone();
    bad_crc[n - 6] ^= 0x80;
    assert_eq!(
        decompress_gzip(&bad_crc, 4096),
        Err(VuxError::ChecksumMismatch)
    );

    // 4. Trailing garbage appended after valid trailer
    let mut trailing = gz.clone();
    trailing.push(0x00);
    assert_eq!(decompress_gzip(&trailing, 4096), Err(VuxError::CorruptStream));

    // 5. Dynamic-Huffman decompression bomb (64 * 258 + 1 = 16,513 bytes)
    let dyn_bomb = build_dynamic_huffman_bomb(64);
    assert!(dyn_bomb.len() < 120, "bomb compressed size must be tiny");
    let full = decompress_gzip(&dyn_bomb, 32_768).expect("exact dynamic bomb decode within cap");
    assert_eq!(full.len(), 1 + 64 * 258);
    assert!(full.iter().all(|&b| b == b'A'));

    // Enforce max_out_bytes = 512 BEFORE allocating 16,513 bytes!
    assert!(matches!(
        decompress_gzip(&dyn_bomb, 512),
        Err(VuxError::ResourceLimitExceeded {
            limit: 512,
            requested,
        }) if requested > 512
    ));
}

#[test]
fn ply_rejects_nan_inf_zero_scale_singular_quat_and_bad_opacity() {
    let make_ascii = |x: &str, op: &str, s0: &str, r0: &str| -> String {
        format!(
            "ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float f_dc_0\nproperty float f_dc_1\nproperty float f_dc_2\nproperty float opacity\nproperty float scale_0\nproperty float scale_1\nproperty float scale_2\nproperty float rot_0\nproperty float rot_1\nproperty float rot_2\nproperty float rot_3\nend_header\n{x} 0.0 0.0 0.0 0.0 0.0 {op} {s0} -1.0 -1.0 {r0} 0.0 0.0 0.0\n"
        )
    };
    let budget = DecodeBudget::default();

    // NaN / Inf coordinates, opacity, scale, quaternion rejected
    assert_eq!(
        parse_ply(make_ascii("NaN", "0.0", "-1.0", "1.0").as_bytes(), budget),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        parse_ply(make_ascii("0.0", "inf", "-1.0", "1.0").as_bytes(), budget),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        parse_ply(make_ascii("0.0", "0.0", "NaN", "1.0").as_bytes(), budget),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        parse_ply(make_ascii("0.0", "0.0", "-1000.0", "1.0").as_bytes(), budget),
        Err(VuxError::InvalidDimension) // exp(-1000) underflows to 0.0 -> rejected zero-scale
    );
    assert_eq!(
        parse_ply(make_ascii("0.0", "0.0", "400.0", "1.0").as_bytes(), budget),
        Err(VuxError::DomainOverflow)
    );
    assert_eq!(
        parse_ply(make_ascii("0.0", "0.0", "-1.0", "0.0").as_bytes(), budget),
        Err(VuxError::SingularTransform)
    );

    // Negative logit opacity (-2.0) is valid in .ply and maps to sigmoid(-2.0) in (0, 0.5)
    let neg_logit = parse_ply(make_ascii("0.0", "-2.0", "-1.0", "1.0").as_bytes(), budget).unwrap();
    assert!(neg_logit.splats[0].opacity > 0.0 && neg_logit.splats[0].opacity < 0.5);

    // Binary .ply with NaN / truncated vertex buffer rejected
    let valid_cloud = SplatCloud::new(
        vec![
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(0.1, 0.1, 0.1),
                [1.0, 0.0, 0.0, 0.0],
                0.5,
                OklchColor::new(0.5, 0.02, 0.0, 1.0),
                0,
                0,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        0,
        CoordSystem::Rub,
    )
    .unwrap();
    let bin = write_ply_binary(&valid_cloud).unwrap();
    assert_eq!(
        parse_ply(&bin[..bin.len() - 4], budget),
        Err(VuxError::CorruptStream)
    );

    // write_ply_binary rejects negative opacity or zero scale if constructed directly
    let mut bad_cloud = valid_cloud.clone();
    bad_cloud.splats[0].opacity = -0.1;
    assert_eq!(write_ply_binary(&bad_cloud), Err(VuxError::InvalidDimension));
    bad_cloud.splats[0].opacity = 0.5;
    bad_cloud.splats[0].scale.x = 0.0;
    assert_eq!(write_ply_binary(&bad_cloud), Err(VuxError::InvalidDimension));
}

#[test]
fn spz_v4_zstd_and_header_corruption_rejections() {
    let budget = DecodeBudget::default();
    // Malformed ZSTD frame with non-zero dictionary ID is rejected cleanly without panicking
    assert_eq!(
        parse_spz(&[0x28, 0xB5, 0x2F, 0xFD, 1, 2, 3, 4], budget),
        Err(SplatCodecError::Vux(VuxError::UnsupportedFlags(1)))
    );
    // Truncated 16-byte NGSP v4 header (v4 requires 32-byte header + ZSTD streams) -> CorruptStream
    let mut ngsp4 = vec![0u8; 16];
    ngsp4[0..4].copy_from_slice(b"NGSP");
    ngsp4[4..8].copy_from_slice(&4u32.to_le_bytes());
    assert_eq!(
        parse_spz(&ngsp4, budget),
        Err(SplatCodecError::Vux(VuxError::CorruptStream))
    );
    // Unknown future NGSP v5 -> SpzUnsupportedVersion(5)
    let mut ngsp5 = ngsp4.clone();
    ngsp5[4..8].copy_from_slice(&5u32.to_le_bytes());
    assert_eq!(
        parse_spz(&ngsp5, budget),
        Err(SplatCodecError::SpzUnsupportedVersion(5))
    );
    // Version 0 invalid
    let mut ngsp0 = ngsp4.clone();
    ngsp0[4..8].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(parse_spz(&ngsp0, budget), Err(SplatCodecError::Vux(VuxError::InvalidFormat)));
    // Corrupt reserved byte
    let mut ngsp_res = ngsp4.clone();
    ngsp_res[4..8].copy_from_slice(&2u32.to_le_bytes());
    ngsp_res[15] = 1;
    assert_eq!(
        parse_spz(&ngsp_res, budget),
        Err(SplatCodecError::Vux(VuxError::CorruptStream))
    );
}

#[test]
fn glb_khr_gaussian_splatting_malformed_chunks_negative_opacity_and_json_depth_overflow() {
    let budget = DecodeBudget::default();

    // 1. JSON depth > 64 bomb inside a valid GLB 2.0 container
    let depth = 80usize;
    let mut deep_json = String::with_capacity(depth * 8 + 32);
    for _ in 0..depth {
        deep_json.push_str("{\"a\":");
    }
    deep_json.push('0');
    for _ in 0..depth {
        deep_json.push('}');
    }
    while !deep_json.len().is_multiple_of(4) {
        deep_json.push(' ');
    }
    let json_bytes = deep_json.into_bytes();
    let total_len = 12 + 8 + json_bytes.len() + 8;
    let mut deep_glb = Vec::with_capacity(total_len);
    deep_glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes()); // glTF
    deep_glb.extend_from_slice(&2u32.to_le_bytes());
    deep_glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    deep_glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    deep_glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // JSON
    deep_glb.extend_from_slice(&json_bytes);
    deep_glb.extend_from_slice(&0u32.to_le_bytes());
    deep_glb.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // BIN\0

    assert_eq!(
        parse_glb_khr_gaussian_splatting(&deep_glb, budget),
        Err(VuxError::MaxNestingExceeded { limit: 64 })
    );

    // 2. Malformed chunk length overflowing GLB buffer
    let mut bad_chunk = deep_glb.clone();
    bad_chunk[12..16].copy_from_slice(&0x1000_0000u32.to_le_bytes());
    assert_eq!(
        parse_glb_khr_gaussian_splatting(&bad_chunk, budget),
        Err(VuxError::CorruptStream)
    );

    // 3. Valid GLB mutated to have negative opacity (-0.25) and zero scale in BIN chunk
    let cloud = SplatCloud::new(
        vec![
            GaussianSplat3D::new_checked(
                Vec3::ZERO,
                Vec3::new(0.2, 0.2, 0.2),
                [1.0, 0.0, 0.0, 0.0],
                0.75,
                OklchColor::new(0.6, 0.05, 1.0, 1.0),
                0,
                0,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        0,
        CoordSystem::Rub,
    )
    .unwrap();
    let valid_glb = write_glb_khr_gaussian_splatting(&cloud).unwrap();
    // Locate BIN chunk (starts after 12-byte GLB header + JSON chunk)
    let json_len = u32::from_le_bytes([valid_glb[12], valid_glb[13], valid_glb[14], valid_glb[15]]) as usize;
    let bin_data_off = 12 + 8 + json_len + 8;
    // Layout in BIN: pos(12) + rot(16) + scale(12) + opacity(4)
    let mut neg_op_glb = valid_glb.clone();
    neg_op_glb[bin_data_off + 40..bin_data_off + 44].copy_from_slice(&(-0.25f32).to_le_bytes());
    assert_eq!(
        parse_glb_khr_gaussian_splatting(&neg_op_glb, budget),
        Err(VuxError::InvalidDimension)
    );

    let mut zero_scale_glb = valid_glb;
    zero_scale_glb[bin_data_off + 28..bin_data_off + 32].copy_from_slice(&0.0f32.to_le_bytes());
    assert_eq!(
        parse_glb_khr_gaussian_splatting(&zero_scale_glb, budget),
        Err(VuxError::InvalidDimension)
    );
}
