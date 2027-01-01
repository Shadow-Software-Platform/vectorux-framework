#![forbid(unsafe_code)]

use vux_bsp::{DecodeBudget, VuxsView, encode_vuxs};
use vux_math::det_f64::{abs_f64, cos_f64, exp_f64, sin_cos_f64, sin_f64, TAU};
use vux_math::{GaussianSplat3D, OklchColor, Vec3, VuxError, crc32_ieee, sha256};
use vux_splat::{
    CoordSystem, SH_C0, SplatCloud, SplatCodecError, VUX_GS2D_MAGIC_VERSION, compress_gzip,
    compute_psnr_rgba8, decode_vux_gs2d_rgba8, decompress_gzip, deserialize_vux_gs2d,
    encode_vux_gs2d, parse_glb_khr_gaussian_splatting, parse_ply, parse_spz, serialize_vux_gs2d,
    sh_ac_floats_per_splat, write_glb_khr_gaussian_splatting, write_ply_binary, write_spz_v2,
};

struct DetRng {
    state: u64,
}

impl DetRng {
    fn new(seed: u64) -> Self {
        let mut s = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        s = (s ^ (s >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s = (s ^ (s >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        s ^= s >> 31;
        if s == 0 {
            s = 0xDEAD_BEEF_CAFE_BABE;
        }
        Self { state: s }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_f64_01(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        (bits as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    fn next_uniform(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64_01()
    }
}

fn make_procedural_cloud(count: usize, sh_degree: u8, seed: u64) -> SplatCloud {
    let mut rng = DetRng::new(seed);
    let ac_per_splat = sh_ac_floats_per_splat(sh_degree);
    let mut splats = Vec::with_capacity(count);
    let mut sh_coeffs = Vec::with_capacity(count * ac_per_splat);

    for i in 0..count {
        let center = Vec3::new(
            rng.next_uniform(-6.0, 6.0),
            rng.next_uniform(-6.0, 6.0),
            rng.next_uniform(-6.0, 6.0),
        );
        let scale = Vec3::new(
            rng.next_uniform(0.02, 0.45),
            rng.next_uniform(0.02, 0.45),
            rng.next_uniform(0.02, 0.45),
        );
        let q = [
            rng.next_uniform(-1.0, 1.0),
            rng.next_uniform(-1.0, 1.0),
            rng.next_uniform(-1.0, 1.0),
            rng.next_uniform(-1.0, 1.0),
        ];
        let opacity = rng.next_uniform(0.15, 0.95);
        let color = OklchColor::new(
            rng.next_uniform(0.35, 0.80),
            rng.next_uniform(0.01, 0.08),
            rng.next_uniform(0.0, TAU),
            1.0,
        );
        let splat = GaussianSplat3D::new_normalized(
            center,
            scale,
            q,
            opacity,
            color,
            sh_coeffs.len() as u32,
            sh_degree,
            (i % 16) as u32,
        )
        .expect("valid procedural splat");
        splats.push(splat);

        for _ in 0..ac_per_splat {
            sh_coeffs.push(rng.next_uniform(-0.35, 0.35));
        }
    }

    SplatCloud::new(splats, sh_coeffs, sh_degree, CoordSystem::Rub).expect("valid cloud")
}

fn quat_rotation_alignment(a: [f64; 4], b: [f64; 4]) -> f64 {
    abs_f64(a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3])
}

#[test]
fn gzip_roundtrip_stored_fixed_dynamic_and_bombs() {
    // 1. Empty payload
    let gz_empty = compress_gzip(b"").expect("compress empty");
    assert_eq!(decompress_gzip(&gz_empty, 1024).expect("decompress empty"), b"");

    // 2. Structured repetitive payload (LZ77 + fixed Huffman)
    let mut rep = Vec::with_capacity(16_384);
    for i in 0..512 {
        rep.extend_from_slice(format!("VectorUX-Splat-Block-{:04}-ABCDEFGH", i % 17).as_bytes());
    }
    let gz_rep = compress_gzip(&rep).expect("compress repetitive");
    assert!(gz_rep.len() < rep.len() / 5, "expected >=5x gzip compression");
    let dec_rep = decompress_gzip(&gz_rep, rep.len()).expect("decompress repetitive");
    assert_eq!(dec_rep, rep);

    // 3. Incompressible pseudo-random payload (stored block fallback)
    let mut rng = DetRng::new(0x1951_1952);
    let mut noise = vec![0u8; 4096];
    for b in &mut noise {
        *b = (rng.next_u64() & 0xFF) as u8;
    }
    let gz_noise = compress_gzip(&noise).expect("compress noise");
    assert!(gz_noise.len() <= noise.len() + 32);
    assert_eq!(decompress_gzip(&gz_noise, noise.len()).expect("decompress noise"), noise);

    // 4. Zip-bomb / max_out_bytes protection
    assert!(matches!(
        decompress_gzip(&gz_rep, 100),
        Err(VuxError::ResourceLimitExceeded {
            limit: 100,
            requested,
        }) if requested > 100
    ));

    // 5. Corrupt CRC32 and ISIZE checks
    let mut bad_crc = gz_rep.clone();
    let n = bad_crc.len();
    bad_crc[n - 6] ^= 0xFF;
    assert_eq!(decompress_gzip(&bad_crc, rep.len()), Err(VuxError::ChecksumMismatch));

    // 6. Dynamic Huffman (BTYPE=10) + FEXTRA + FNAME + FCOMMENT + FHCRC gzip stream
    let dyn_gz = build_dynamic_huffman_gzip_fixture();
    let dyn_out = decompress_gzip(&dyn_gz, 4096).expect("dynamic huffman + header flags");
    assert_eq!(dyn_out, b"ABABABAB");
}

fn build_dynamic_huffman_gzip_fixture() -> Vec<u8> {
    // Payload: "ABABABAB" encoded as 'A', 'B', match(len=6, dist=2), EOB.
    // Lit/len tree: 65('A')->2b('00'), 66('B')->2b('01'), 256(EOB)->2b('10'), 260(len=6)->2b('11')
    // Dist tree: 0(dist=1)->1b('0'), 1(dist=2)->1b('1')
    // Code lengths array (HLIT=261, HDIST=2 -> 263 entries):
    //   0..65 (65 zeros = sym 18, extra=54)
    //   65: 2, 66: 2
    //   67..256 (189 zeros = sym 18(138 -> extra 127) + sym 18(51 -> extra 40))
    //   256: 2, 257..260 (3 zeros -> sym 17, extra=0), 260: 2
    //   dist 0: 1, dist 1: 1
    // Code-length alphabet used: {0 (unused directly), 1, 2, 17, 18} -> 4 symbols of length 2:
    //   sym 1 -> '00', sym 2 -> '01', sym 17 -> '10', sym 18 -> '11' (all 2-bit codes!)
    struct Bits(Vec<u8>, u64, u8);
    impl Bits {
        fn push(&mut self, v: u32, n: u8) {
            self.1 |= (v as u64) << self.2;
            self.2 += n;
            while self.2 >= 8 {
                self.0.push((self.1 & 0xFF) as u8);
                self.1 >>= 8;
                self.2 -= 8;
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
            if self.2 > 0 {
                self.0.push((self.1 & 0xFF) as u8);
            }
            self.0
        }
    }

    let mut hdr = vec![
        0x1F, 0x8B, 8, 0x1E, // FLG = FHCRC(2) | FEXTRA(4) | FNAME(8) | FCOMMENT(16)
        0, 0, 0, 0, 0, 255,
    ];
    hdr.extend_from_slice(&2u16.to_le_bytes()); // XLEN = 2
    hdr.extend_from_slice(&[0x56, 0x58]); // FEXTRA
    hdr.extend_from_slice(b"dyn.bin\0"); // FNAME
    hdr.extend_from_slice(b"clean-room\0"); // FCOMMENT
    let hcrc = (crc32_ieee(&hdr) & 0xFFFF) as u16;
    hdr.extend_from_slice(&hcrc.to_le_bytes());

    let payload_expected = b"ABABABAB";
    let mut bw = Bits(Vec::new(), 0, 0);
    bw.push(1, 1); // BFINAL = 1
    bw.push(2, 2); // BTYPE = 10 (dynamic)
    bw.push(261 - 257, 5); // HLIT = 261
    bw.push(2 - 1, 5); // HDIST = 2
    bw.push(18 - 4, 4); // HCLEN = 18 (up to index 17 = sym 1)

    // CL_ORDER: [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]
    let cl_lens: [u32; 18] = [0, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2];
    for &l in &cl_lens {
        bw.push(l, 3);
    }
    // Canonical codes for cl_lens: sym 1='00'(0), sym 2='01'(1), sym 17='10'(2), sym 18='11'(3)
    bw.push_msb(3, 2);
    bw.push(54, 7); // 65 zeros
    bw.push_msb(1, 2); // lit 65 len=2
    bw.push_msb(1, 2); // lit 66 len=2
    bw.push_msb(3, 2);
    bw.push(127, 7); // 138 zeros
    bw.push_msb(3, 2);
    bw.push(40, 7); // 51 zeros -> total 189 zeros
    bw.push_msb(1, 2); // lit 256 len=2
    bw.push_msb(2, 2);
    bw.push(0, 3); // 3 zeros (257, 258, 259)
    bw.push_msb(1, 2); // lit 260 (len=6) len=2
    bw.push_msb(0, 2); // dist 0 len=1
    bw.push_msb(0, 2); // dist 1 len=1

    // Data: 'A'(00), 'B'(01), match len=6(11) dist=2(1), EOB(10)
    bw.push_msb(0, 2);
    bw.push_msb(1, 2);
    bw.push_msb(3, 2);
    bw.push_msb(1, 1);
    bw.push_msb(2, 2);

    hdr.extend_from_slice(&bw.finish());
    hdr.extend_from_slice(&crc32_ieee(payload_expected).to_le_bytes());
    hdr.extend_from_slice(&(payload_expected.len() as u32).to_le_bytes());
    hdr
}

#[test]
fn ply_binary_ascii_be_roundtrip_and_budget_checks() {
    let cloud = make_procedural_cloud(1024, 3, 20_261_127);
    let ply_bytes = write_ply_binary(&cloud).expect("write ply binary");
    let decoded = parse_ply(&ply_bytes, DecodeBudget::default()).expect("parse ply binary");

    assert_eq!(decoded.splats.len(), 1024);
    assert_eq!(decoded.sh_degree, 3);
    assert_eq!(decoded.sh_coeffs.len(), cloud.sh_coeffs.len());

    for (a, b) in cloud.splats.iter().zip(decoded.splats.iter()) {
        assert!((a.center - b.center).length() < 1.0e-5);
        assert!((a.scale - b.scale).length() < 1.0e-5);
        assert!(abs_f64(a.opacity - b.opacity) < 1.0e-5);
        assert!(quat_rotation_alignment(a.rot_quat, b.rot_quat) > 0.999_999);
        assert!(abs_f64(a.color.l - b.color.l) < 1.0e-5);
    }
    for (&ca, &cb) in cloud.sh_coeffs.iter().zip(decoded.sh_coeffs.iter()) {
        assert!(abs_f64(ca - cb) < 1.0e-5);
    }

    // ASCII .ply test
    let ascii_ply = format!(
        "ply\nformat ascii 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty float f_dc_0\nproperty float f_dc_1\nproperty float f_dc_2\nproperty float opacity\nproperty float scale_0\nproperty float scale_1\nproperty float scale_2\nproperty float rot_0\nproperty float rot_1\nproperty float rot_2\nproperty float rot_3\nend_header\n1.25 -0.5 2.0 {} {} {} 0.0 -1.0 -2.0 0.0 1.0 0.0 0.0 0.0\n",
        (0.8 - 0.5) / SH_C0,
        (0.3 - 0.5) / SH_C0,
        (0.2 - 0.5) / SH_C0,
    );
    let dec_ascii = parse_ply(ascii_ply.as_bytes(), DecodeBudget::default()).expect("ascii ply");
    assert_eq!(dec_ascii.splats.len(), 1);
    assert!(abs_f64(dec_ascii.splats[0].center.x - 1.25) < 1.0e-12);
    assert!(abs_f64(dec_ascii.splats[0].scale.x - exp_f64(-1.0)) < 1.0e-12);
    assert!(abs_f64(dec_ascii.splats[0].opacity - 0.5) < 1.0e-12);

    // Binary Big-Endian .ply test
    let mut be_ply = Vec::new();
    be_ply.extend_from_slice(
        b"ply\nformat binary_big_endian 1.0\nelement vertex 1\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nproperty float opacity\nproperty float scale_0\nproperty float scale_1\nproperty float scale_2\nproperty float rot_0\nproperty float rot_1\nproperty float rot_2\nproperty float rot_3\nend_header\n",
    );
    for v in [0.5f32, -1.0, 2.5] {
        be_ply.extend_from_slice(&v.to_be_bytes());
    }
    be_ply.extend_from_slice(&[200u8, 120, 60]);
    for v in [0.0f32, -0.5, -0.5, -0.5, 1.0, 0.0, 0.0, 0.0] {
        be_ply.extend_from_slice(&v.to_be_bytes());
    }
    let dec_be = parse_ply(&be_ply, DecodeBudget::default()).expect("binary BE ply");
    assert_eq!(dec_be.splats.len(), 1);
    assert!(abs_f64(dec_be.splats[0].center.z - 2.5) < 1.0e-6);

    // Budget enforcement
    let tight = DecodeBudget {
        max_records: 100,
        max_alloc_bytes: 1024 * 1024,
    };
    assert_eq!(
        parse_ply(&ply_bytes, tight),
        Err(VuxError::ResourceLimitExceeded {
            limit: 100,
            requested: 1024,
        })
    );
}

fn make_structured_cloud(count: usize, sh_degree: u8) -> SplatCloud {
    let ac_per_splat = sh_ac_floats_per_splat(sh_degree);
    let mut splats = Vec::with_capacity(count);
    let mut sh_coeffs = Vec::with_capacity(count * ac_per_splat);

    for i in 0..count {
        let t = (i as f64) / (count as f64);
        let u = t * TAU * 4.0;
        let v = ((i % 32) as f64 / 32.0) * TAU;
        let (su, cu) = sin_cos_f64(u);
        let (sv, cv) = sin_cos_f64(v);
        let r_maj = 2.5;
        let r_min = 0.75;
        let center = Vec3::new((r_maj + r_min * cv) * cu, r_min * sv, (r_maj + r_min * cv) * su);
        let scale = Vec3::new(0.08, 0.08, 0.04);
        let q = [cu, 0.0, su, 0.0];
        let opacity = 0.85;
        let color = OklchColor::new(0.62, 0.06, (u % TAU).abs(), 1.0);
        let splat = GaussianSplat3D::new_normalized(
            center,
            scale,
            q,
            opacity,
            color,
            sh_coeffs.len() as u32,
            sh_degree,
            (i / 64) as u32,
        )
        .expect("valid structured splat");
        splats.push(splat);

        for k in 0..ac_per_splat {
            let val = 0.12 * sin_f64(u + (k as f64) * 0.25);
            sh_coeffs.push(val);
        }
    }

    SplatCloud::new(splats, sh_coeffs, sh_degree, CoordSystem::Rub).expect("valid cloud")
}

#[test]
fn spz_v2_roundtrip_v1_v3_decode_v4_reject_and_compression() {
    let structured = make_structured_cloud(1024, 2);
    let ply_bytes = write_ply_binary(&structured).expect("ply bytes");
    let spz_bytes = write_spz_v2(&structured, 12).expect("spz v2 bytes");
    let vuxs_bytes = encode_vuxs(&structured.splats).expect("vuxs bytes");

    let spz_ratio = (ply_bytes.len() as f64) / (spz_bytes.len() as f64);
    let vuxs_ratio = (ply_bytes.len() as f64) / (vuxs_bytes.len() as f64);
    println!(
        "[COMPRESSION 1024 splats] ply={} B, spz={} B ({:.2}x), vuxs={} B ({:.2}x)",
        ply_bytes.len(),
        spz_bytes.len(),
        spz_ratio,
        vuxs_bytes.len(),
        vuxs_ratio
    );
    assert!(
        spz_ratio >= 5.0,
        "expected .spz >= 5x smaller than raw binary .ply (ply={}, spz={})",
        ply_bytes.len(),
        spz_bytes.len()
    );
    assert!(
        vuxs_ratio >= 5.0,
        "expected .vuxs >= 5x smaller than raw binary .ply (ply={}, vuxs={})",
        ply_bytes.len(),
        vuxs_bytes.len()
    );

    // Verify random high-entropy cloud round-trips accurately through .spz v2 too.
    let cloud = make_procedural_cloud(1024, 2, 0x51A7_0002);
    let spz_rand = write_spz_v2(&cloud, 12).expect("spz v2 random");
    let dec = parse_spz(&spz_rand, DecodeBudget::default()).expect("parse spz v2");
    assert_eq!(dec.splats.len(), 1024);
    assert_eq!(dec.sh_degree, 2);

    for (a, b) in cloud.splats.iter().zip(dec.splats.iter()) {
        assert!((a.center - b.center).length() < 2.0e-3);
        assert!(abs_f64(a.scale.x - b.scale.x) / a.scale.x < 0.05);
        assert!(abs_f64(a.opacity - b.opacity) < 0.01);
        assert!(quat_rotation_alignment(a.rot_quat, b.rot_quat) > 0.99);
    }

    // Verify .vuxs view parses and decodes cleanly too.
    let vuxs_view = VuxsView::parse(&vuxs_bytes).expect("parse vuxs");
    assert_eq!(vuxs_view.splat_count(), 1024);

    // Malformed/truncated ZSTD frame rejected cleanly without panicking, and future NGSP v5 rejected
    let zstd_stub = [0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x00, 0x00, 0x00];
    assert_eq!(
        parse_spz(&zstd_stub, DecodeBudget::default()),
        Err(SplatCodecError::Vux(VuxError::CorruptStream))
    );

    let mut ngsp_v5 = vec![0u8; 16];
    ngsp_v5[0..4].copy_from_slice(b"NGSP");
    ngsp_v5[4..8].copy_from_slice(&5u32.to_le_bytes());
    let gz_v5 = compress_gzip(&ngsp_v5).expect("gz v5");
    assert_eq!(
        parse_spz(&gz_v5, DecodeBudget::default()),
        Err(SplatCodecError::SpzUnsupportedVersion(5))
    );
    let vux_err: VuxError = SplatCodecError::SpzUnsupportedVersion(5).into();
    assert_eq!(vux_err, VuxError::UnsupportedFlags(5));

    // Procedural SPZ v1 (f16 positions) parse test (1 splat)
    let mut v1 = Vec::new();
    v1.extend_from_slice(b"NGSP");
    v1.extend_from_slice(&1u32.to_le_bytes());
    v1.extend_from_slice(&1u32.to_le_bytes());
    v1.push(0); // sh_degree
    v1.push(0); // fractional_bits unused in v1
    v1.push(0); // flags
    v1.push(0); // reserved
    // f16: 1.0 = 0x3C00, -2.0 = 0xC000, 0.5 = 0x3800
    for hbits in [0x3C00u16, 0xC000u16, 0x3800u16] {
        v1.extend_from_slice(&hbits.to_le_bytes());
    }
    v1.push(255); // alpha = 1.0
    v1.extend_from_slice(&[128, 128, 128]);
    v1.extend_from_slice(&[160, 160, 160]); // scale = 1.0
    v1.extend_from_slice(&[128, 128, 128]); // identity quat (w=1)
    let gz_v1 = compress_gzip(&v1).expect("compress v1");
    let dec_v1 = parse_spz(&gz_v1, DecodeBudget::default()).expect("parse v1");
    assert_eq!(dec_v1.splats.len(), 1);
    assert!((dec_v1.splats[0].center - Vec3::new(1.0, -2.0, 0.5)).length() < 1.0e-6);

    // Procedural SPZ v3 smallest-3 quaternion parse test (1 splat)
    let mut v3 = Vec::new();
    v3.extend_from_slice(b"NGSP");
    v3.extend_from_slice(&3u32.to_le_bytes());
    v3.extend_from_slice(&1u32.to_le_bytes());
    v3.push(0); // sh_degree
    v3.push(12); // fractional_bits
    v3.push(0); // flags
    v3.push(0); // reserved
    // position (1.0, -2.0, 0.5) * 4096 = (4096, -8192, 2048)
    for q in [4096i32, -8192, 2048] {
        let u = q as u32;
        v3.extend_from_slice(&[(u & 0xFF) as u8, ((u >> 8) & 0xFF) as u8, ((u >> 16) & 0xFF) as u8]);
    }
    v3.push(204); // alpha ~ 0.8
    v3.extend_from_slice(&[128, 128, 128]); // neutral gray DC
    v3.extend_from_slice(&[160, 160, 160]); // scale exp(160/16 - 10) = 1.0
    // v3 smallest-3 quaternion: largest index 3 (w), other 3 zero -> w = 1
    let packed_q: u32 = 3 << 30;
    v3.extend_from_slice(&packed_q.to_le_bytes());
    let gz_v3 = compress_gzip(&v3).expect("compress v3");
    let dec_v3 = parse_spz(&gz_v3, DecodeBudget::default()).expect("parse v3");
    assert_eq!(dec_v3.splats.len(), 1);
    assert!((dec_v3.splats[0].center - Vec3::new(1.0, -2.0, 0.5)).length() < 1.0e-6);
    assert!(quat_rotation_alignment(dec_v3.splats[0].rot_quat, [1.0, 0.0, 0.0, 0.0]) > 0.9999);
}

#[test]
fn glb_khr_gaussian_splatting_roundtrip_and_validation() {
    let cloud = make_procedural_cloud(1024, 3, 0x617F_2026);
    let glb = write_glb_khr_gaussian_splatting(&cloud).expect("write glb");
    let decoded =
        parse_glb_khr_gaussian_splatting(&glb, DecodeBudget::default()).expect("parse glb");

    assert_eq!(decoded.splats.len(), 1024);
    assert_eq!(decoded.sh_degree, 3);
    assert_eq!(decoded.sh_coeffs.len(), cloud.sh_coeffs.len());

    for (a, b) in cloud.splats.iter().zip(decoded.splats.iter()) {
        assert!((a.center - b.center).length() < 1.0e-5);
        assert!((a.scale - b.scale).length() < 1.0e-5);
        assert!(abs_f64(a.opacity - b.opacity) < 1.0e-5);
        assert!(quat_rotation_alignment(a.rot_quat, b.rot_quat) > 0.999_999);
    }
    for (&ca, &cb) in cloud.sh_coeffs.iter().zip(decoded.sh_coeffs.iter()) {
        assert!(abs_f64(ca - cb) < 1.0e-5);
    }

    // Budget enforcement
    let tight = DecodeBudget {
        max_records: 500,
        max_alloc_bytes: 1024 * 1024,
    };
    assert_eq!(
        parse_glb_khr_gaussian_splatting(&glb, tight),
        Err(VuxError::ResourceLimitExceeded {
            limit: 500,
            requested: 1024,
        })
    );

    // Corrupted GLB total length rejected
    let mut bad_glb = glb;
    bad_glb[8..12].copy_from_slice(&10u32.to_le_bytes());
    assert_eq!(
        parse_glb_khr_gaussian_splatting(&bad_glb, DecodeBudget::default()),
        Err(VuxError::InvalidFormat)
    );
}

fn generate_adr08_synthetic_high_freq_texture(w: usize, h: usize) -> Vec<u8> {
    // Exact generator from `crates/vux-cli/src/verify_adrs.rs` (`BENCH_SEED ^ 0xAD08_7E87`).
    const BENCH_SEED: u64 = 20_261_127;
    let mut trng = DetRng::new(BENCH_SEED ^ 0xAD08_7E87);
    let mut img_tex = vec![0u8; w * h * 4];
    for py in 0..h {
        for px in 0..w {
            let fx = px as f64;
            let fy = py as f64;
            let wave = 0.5
                + 0.3 * sin_f64(fx * 0.65) * cos_f64(fy * 0.55)
                + 0.2 * sin_f64((fx + fy) * 0.9);
            let r = ((wave * 170.0 + trng.next_uniform(0.0, 80.0)).clamp(0.0, 255.0)) as u8;
            let g = (((1.0 - wave) * 150.0 + trng.next_uniform(0.0, 85.0)).clamp(0.0, 255.0)) as u8;
            let b = ((wave * 120.0 + trng.next_uniform(20.0, 95.0)).clamp(0.0, 255.0)) as u8;
            let off = (py * w + px) * 4;
            img_tex[off] = r;
            img_tex[off + 1] = g;
            img_tex[off + 2] = b;
            img_tex[off + 3] = 255;
        }
    }
    img_tex
}

fn generate_smooth_gradient_and_photo_rgba(w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    for py in 0..h {
        let v = (py as f64) / ((h - 1).max(1) as f64);
        for px in 0..w {
            let u = (px as f64) / ((w - 1).max(1) as f64);
            let dx = u - 0.45;
            let dy = v - 0.45;
            let lobe = exp_f64(-14.0 * (dx * dx + dy * dy));
            let (s1, c1) = sin_cos_f64(u * 4.5 + v * 2.5);
            let r = (35.0 + 165.0 * u + 45.0 * lobe).clamp(0.0, 255.0) as u8;
            let g = (40.0 + 130.0 * v + 50.0 * (0.5 + 0.5 * s1)).clamp(0.0, 255.0) as u8;
            let b = (65.0 + 110.0 * (1.0 - u) + 45.0 * (0.5 + 0.5 * c1)).clamp(0.0, 255.0) as u8;
            let off = (py * w + px) * 4;
            out[off] = r;
            out[off + 1] = g;
            out[off + 2] = b;
            out[off + 3] = 255;
        }
    }
    out
}

fn generate_checker_rgba(w: usize, h: usize, cell: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    for py in 0..h {
        for px in 0..w {
            let even = ((px / cell) + (py / cell)).is_multiple_of(2);
            let (r, g, b) = if even {
                (235u8, 240u8, 248u8)
            } else {
                (32u8, 72u8, 128u8)
            };
            let off = (py * w + px) * 4;
            out[off] = r;
            out[off + 1] = g;
            out[off + 2] = b;
            out[off + 3] = 255;
        }
    }
    out
}

#[test]
fn image2d_fitter_exceeds_32db_on_adr08_texture_and_structured_images() {
    let w = 64u32;
    let h = 64u32;

    // 1. Exact adr08 `synthetic_high_freq_texture` (64x64 RGBA) vs 18.154 dB BFOS limit
    let tex = generate_adr08_synthetic_high_freq_texture(w as usize, h as usize);
    let asset_tex = encode_vux_gs2d(&tex, w, h, 2048, 220).expect("fit adr08 texture");
    assert!(asset_tex.splats.len() <= 2048);
    let psnr_tex = asset_tex.compute_psnr_db(&tex).expect("psnr tex");
    println!(
        "[2DGS] adr08 synthetic_high_freq_texture: splats={}, PSNR={:.3} dB (vs 18.154 dB BFOS)",
        asset_tex.splats.len(),
        psnr_tex
    );
    assert!(
        psnr_tex >= 32.0,
        "expected 2DGS PSNR >= 32.0 dB on adr08 synthetic_high_freq_texture (got {psnr_tex:.3} dB)"
    );

    // Deterministic repeatability & `.vux-gs2d` bit-exact serialization
    let asset_tex_2 = encode_vux_gs2d(&tex, w, h, 2048, 220).expect("fit deterministic");
    let bin1 = serialize_vux_gs2d(&asset_tex).expect("serialize vux-gs2d");
    let bin2 = serialize_vux_gs2d(&asset_tex_2).expect("serialize vux-gs2d 2");
    assert_eq!(&bin1[0..6], &VUX_GS2D_MAGIC_VERSION);
    assert_eq!(sha256(&bin1), sha256(&bin2));

    let dec_asset = deserialize_vux_gs2d(&bin1, DecodeBudget::default()).expect("deserialize");
    assert_eq!(dec_asset, asset_tex);
    let recon_1 = decode_vux_gs2d_rgba8(&asset_tex).expect("decode 1");
    let recon_2 = decode_vux_gs2d_rgba8(&dec_asset).expect("decode 2");
    assert_eq!(recon_1, recon_2);
    assert_eq!(
        compute_psnr_rgba8(&tex, &recon_2).expect("psnr"),
        psnr_tex
    );

    // Corrupt header CRC check
    let mut bad_bin = bin1.clone();
    bad_bin[10] ^= 1;
    assert_eq!(
        deserialize_vux_gs2d(&bad_bin, DecodeBudget::default()),
        Err(VuxError::ChecksumMismatch)
    );

    // 2. Smooth gradient / photo-like 64x64 image
    let photo = generate_smooth_gradient_and_photo_rgba(w as usize, h as usize);
    let asset_photo = encode_vux_gs2d(&photo, w, h, 512, 160).expect("fit photo");
    assert!(asset_photo.splats.len() <= 512);
    let psnr_photo = asset_photo.compute_psnr_db(&photo).expect("psnr photo");
    println!(
        "[2DGS] smooth_photo: splats={}, PSNR={:.3} dB",
        asset_photo.splats.len(),
        psnr_photo
    );
    assert!(
        psnr_photo >= 32.0,
        "expected 2DGS PSNR >= 32.0 dB on smooth photo (got {psnr_photo:.3} dB)"
    );

    // 3. Sharp checkerboard 64x64 image
    let checker = generate_checker_rgba(w as usize, h as usize, 8);
    let asset_chk = encode_vux_gs2d(&checker, w, h, 1024, 180).expect("fit checker");
    assert!(asset_chk.splats.len() <= 1024);
    let psnr_chk = asset_chk.compute_psnr_db(&checker).expect("psnr checker");
    println!(
        "[2DGS] checkerboard: splats={}, PSNR={:.3} dB",
        asset_chk.splats.len(),
        psnr_chk
    );
    assert!(
        psnr_chk >= 32.0,
        "expected 2DGS PSNR >= 32.0 dB on checkerboard (got {psnr_chk:.3} dB)"
    );
}
