#![forbid(unsafe_code)]
//! Deterministic Seeded `N`-D Benchmark Dataset Generators & External C-Codec Bridge.
//!
//! Generates all 7 empirical benchmark corpora matching `02_PRD.md` (H4, ADR-04, ADR-07):
//! - **A1** (`a1_low_dim_manifold`): Structured Low-Intrinsic-Dim Manifold (`M=20,000, N=32, d_eff=4`)
//! - **A2** (`a2_rotated_hadamard`): Rotated Hadamard Non-Axis-Aligned Manifold (`M=10,000, N=16, d_eff=4`)
//! - **A3** (`a3_axis_telemetry`): Axis-Aligned Clustered Sensor Telemetry (`M=20,000, N=16`)
//! - **A4** (`a4_frame_state_tensor`): Fighting-Game / Multi-Channel Frame-State Tensor (`M=16,000, N=24`)
//! - **B1** (`b1_uniform_noise`): Adversarial High-Entropy Uniform Random Noise (`M=10,000, N=16`)
//! - **B2** (`b2_gaussian_64d`): Adversarial 64D Isotropic Gaussian Noise (`M=4,000, N=64`)
//! - **B3** (`b3_zero_variance`): Constant Zero-Variance Tensor (`M=10,000, N=64`)
//!
//! All generators use deterministic `SplitMix64` / `XorShift64*` PRNGs and `vux_math::det_f64`
//! transcendentals (zero OS `libm` drift, 100% cross-ISA reproducible).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use vux_math::{PI, TAU, VuxError, cos_f64, ln_f64, sin_cos_f64, sin_f64, sqrt_f64};

use crate::codec_io::{JsonVal, sha256_hex};

/// Canonical deterministic seed pinned across `VUX-SPEC-01`..`04`.
pub const BENCH_SEED: u64 = 20_261_127;

/// Deterministic SplitMix64 + XorShift64* generator (zero platform/CRT dependencies).
#[derive(Debug, Clone, Copy)]
pub struct DetRng {
    state: u64,
    gauss_spare: Option<f64>,
}

impl DetRng {
    pub fn new(seed: u64) -> Self {
        let mut s = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        s = (s ^ (s >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s = (s ^ (s >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        s ^= s >> 31;
        if s == 0 {
            s = 0xDEAD_BEEF_CAFE_BABE;
        }
        Self {
            state: s,
            gauss_spare: None,
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform `f64` strictly in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f64_01(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        (bits as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    /// Uniform `f64` in `[lo, hi)`.
    #[inline]
    pub fn next_uniform(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64_01()
    }

    /// Standard normal `N(0, 1)` via Box-Muller using strictly `vux_math::det_f64`.
    pub fn next_normal(&mut self) -> f64 {
        if let Some(g) = self.gauss_spare.take() {
            return g;
        }
        let u1 = self.next_f64_01().max(1.0e-15);
        let u2 = self.next_f64_01();
        let r = sqrt_f64(-2.0 * ln_f64(u1));
        let (s, c) = sin_cos_f64(TAU * u2);
        self.gauss_spare = Some(r * s);
        r * c
    }
}

/// Dataset category classifying expected compressibility per Theorem 4.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatasetClass {
    ClassA,
    ClassBNoise,
    ClassBZeroVar,
}

impl DatasetClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClassA => "class_a_structured",
            Self::ClassBNoise => "class_b_adversarial_noise",
            Self::ClassBZeroVar => "class_b_zero_variance",
        }
    }
}

/// Complete deterministic `M x N` flat row-major benchmark dataset.
#[derive(Debug, Clone)]
pub struct BenchmarkDataset {
    pub id: &'static str,
    pub label: &'static str,
    pub class: DatasetClass,
    pub record_count: usize,
    pub dims: usize,
    pub intrinsic_dim: usize,
    /// Flat row-major `record_count * dims` values.
    pub data_f64: Vec<f64>,
}

impl BenchmarkDataset {
    /// Returns raw little-endian `f32` bytes (`M * N * 4`).
    pub fn raw_f32_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data_f64.len() * 4);
        for &v in &self.data_f64 {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
        out
    }

    /// Returns raw little-endian `f64` bytes (`M * N * 8`).
    pub fn raw_f64_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data_f64.len() * 8);
        for &v in &self.data_f64 {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }
}

/// Applies an exact normalized `N x N` Sylvester-Hadamard orthogonal transform (`N` power of 2).
fn hadamard_transform_in_place(v: &mut [f64]) {
    let n = v.len();
    debug_assert!(n.is_power_of_two());
    let mut h = 1usize;
    while h < n {
        let mut i = 0usize;
        while i < n {
            for j in i..(i + h) {
                let x = v[j];
                let y = v[j + h];
                v[j] = x + y;
                v[j + h] = x - y;
            }
            i += h * 2;
        }
        h *= 2;
    }
    let inv_sqrt = 1.0 / sqrt_f64(n as f64);
    for x in v.iter_mut() {
        *x *= inv_sqrt;
    }
}

/// Generates a deterministic dense orthonormal `ambient x latent` embedding matrix via
/// Hadamard mixing + twice-orthogonalized Modified Gram-Schmidt.
fn deterministic_orthonormal_basis(ambient: usize, latent: usize, seed: u64) -> Vec<Vec<f64>> {
    let mut rng = DetRng::new(seed);
    let mut cols: Vec<Vec<f64>> = Vec::with_capacity(latent);
    for c in 0..latent {
        let mut col = vec![0.0; ambient];
        for (r, slot) in col.iter_mut().enumerate() {
            *slot = rng.next_normal() + 0.35 * sin_f64(((r + 1) * (c + 1)) as f64);
        }
        if ambient.is_power_of_two() {
            hadamard_transform_in_place(&mut col);
        }
        // Twice Modified Gram-Schmidt for full 1e-15 orthogonality
        for _ in 0..2 {
            for prev in &cols {
                let dot: f64 = prev.iter().zip(col.iter()).map(|(a, b)| a * b).sum();
                for (slot, &p) in col.iter_mut().zip(prev.iter()) {
                    *slot -= dot * p;
                }
            }
        }
        let norm = sqrt_f64(col.iter().map(|x| x * x).sum());
        let inv = if norm > 1.0e-12 { 1.0 / norm } else { 1.0 };
        for slot in &mut col {
            *slot *= inv;
        }
        cols.push(col);
    }
    cols
}

/// **A1**: Structured Low-Intrinsic-Dim Manifold (`M=20,000, N=32, d_eff=4`) —
/// 8 curved clusters on a 4D latent manifold embedded densely in 32D via orthonormal rotation
/// with small isotropic noise (`sigma = 0.008`).
pub fn generate_a1(seed: u64) -> BenchmarkDataset {
    let m = 20_000usize;
    let n = 32usize;
    let mut rng = DetRng::new(seed ^ 0xA101_2026_0001);
    let basis = deterministic_orthonormal_basis(n, 4, seed ^ 0xA101_BA51);

    let cluster_centers: [[f64; 4]; 8] = [
        [-4.2, -2.5, -1.8, -0.4],
        [-3.8, 2.6, 1.5, 0.3],
        [-1.4, -3.1, 2.4, -0.5],
        [-1.1, 2.9, -2.3, 0.4],
        [1.3, -2.7, -2.1, 0.5],
        [1.6, 3.2, 2.0, -0.4],
        [4.0, -2.2, 1.9, 0.3],
        [4.3, 2.4, -1.7, -0.3],
    ];

    let mut data = vec![0.0; m * n];
    for i in 0..m {
        let cid = i % 8;
        let cc = cluster_centers[cid];
        // Smooth curved 4D local manifold arc per cluster (dominated by top-3 directions so T(15) >= 0.85)
        let theta = rng.next_uniform(-0.85, 0.85);
        let phi = rng.next_uniform(-0.55, 0.55);
        let z0 = cc[0] + 0.72 * theta + 0.06 * rng.next_normal();
        let z1 = cc[1] + 0.55 * sin_f64(1.4 * theta) + 0.48 * phi + 0.05 * rng.next_normal();
        let z2 = cc[2] + 0.46 * cos_f64(1.3 * theta) - 0.35 * phi + 0.05 * rng.next_normal();
        let z3 = cc[3] + 0.22 * sin_f64(theta - phi) + 0.03 * rng.next_normal();
        let z = [z0, z1, z2, z3];

        let row = &mut data[i * n..(i + 1) * n];
        for (j, slot) in row.iter_mut().enumerate() {
            let mut acc = 0.0;
            for d in 0..4 {
                acc += basis[d][j] * z[d];
            }
            // Small ambient sensor noise
            *slot = acc + 0.008 * rng.next_normal();
        }
    }

    BenchmarkDataset {
        id: "A1",
        label: "Structured Low-Intrinsic-Dim Manifold (8 curved clusters, 4D->32D rotated)",
        class: DatasetClass::ClassA,
        record_count: m,
        dims: n,
        intrinsic_dim: 4,
        data_f64: data,
    }
}

/// **A2**: Rotated Hadamard Non-Axis-Aligned Manifold (`M=10,000, N=16, d_eff=4`) —
/// smooth curved 4D latent manifold transformed by the exact dense `16x16` Sylvester-Hadamard matrix.
pub fn generate_a2(seed: u64) -> BenchmarkDataset {
    let m = 10_000usize;
    let n = 16usize;
    let mut rng = DetRng::new(seed ^ 0xA202_2026_0002);

    let mut data = vec![0.0; m * n];
    let mut tmp = vec![0.0; n];

    for i in 0..m {
        let branch = (i % 6) as f64;
        let t = rng.next_uniform(0.0, 1.0);
        let s = rng.next_uniform(-1.0, 1.0);
        let angle = 0.45 * PI * (branch + 0.65 * t);

        for slot in &mut tmp {
            *slot = 0.005 * rng.next_normal();
        }
        // 4D curved manifold coordinates prior to full 16x16 Sylvester-Hadamard orthogonal rotation
        tmp[0] += (2.4 + 1.15 * t) * cos_f64(angle) + 0.04 * rng.next_normal();
        tmp[1] += (2.4 + 1.15 * t) * sin_f64(angle) + 0.04 * rng.next_normal();
        tmp[2] += 1.85 * s + 0.35 * sin_f64(2.0 * angle) + 0.04 * rng.next_normal();
        tmp[3] += 0.42 * cos_f64(angle) * s + 0.03 * rng.next_normal();

        hadamard_transform_in_place(&mut tmp);
        data[i * n..(i + 1) * n].copy_from_slice(&tmp);
    }

    BenchmarkDataset {
        id: "A2",
        label: "Rotated Hadamard Non-Axis-Aligned Manifold (4D->16D Sylvester-Hadamard)",
        class: DatasetClass::ClassA,
        record_count: m,
        dims: n,
        intrinsic_dim: 4,
        data_f64: data,
    }
}

/// **A3**: Axis-Aligned Clustered Sensor Telemetry (`M=20,000, N=16`) —
/// industrial/scientific telemetry aligned strictly to coordinate axes with clustered modes & quantized rails.
pub fn generate_a3(seed: u64) -> BenchmarkDataset {
    let m = 20_000usize;
    let n = 16usize;
    let mut rng = DetRng::new(seed ^ 0xA303_2026_0003);

    // 8 operating regimes strictly aligned to coordinate axes (KD-BSP optimal regime)
    let mut data = vec![0.0; m * n];
    for i in 0..m {
        let regime = i % 8;
        let r0 = ((regime & 1) as f64) * 8.0 - 4.0;
        let r1 = (((regime >> 1) & 1) as f64) * 8.0 - 4.0;
        let r2 = (((regime >> 2) & 1) as f64) * 8.0 - 4.0;
        let row = &mut data[i * n..(i + 1) * n];

        // Primary axis-aligned sensor channels (temperature, pressure, flow)
        row[0] = r0 + 0.18 * rng.next_normal();
        row[1] = r1 + 0.16 * rng.next_normal();
        row[2] = r2 + 0.15 * rng.next_normal();
        // Secondary correlated axis-aligned channels
        row[3] = 0.5 * r0 + 0.12 * rng.next_normal();
        row[4] = -0.4 * r1 + 0.10 * rng.next_normal();
        row[5] = 0.35 * r2 + 0.10 * rng.next_normal();
        // Quantized 10-bit ADC telemetry rails & discrete operating flags (high real-world redundancy)
        for (j, slot) in row.iter_mut().enumerate().take(12).skip(6) {
            let base = ((regime as i32 * 3 + j as i32) % 7) as f64 * 1.25 - 3.75;
            let q = ((rng.next_normal() * 8.0).round() as i32).clamp(-16, 16) as f64 / 256.0;
            *slot = base + q;
        }
        for (j, slot) in row.iter_mut().enumerate().take(16).skip(12) {
            let state = ((regime + j) % 4) as f64;
            *slot = state;
        }
    }

    BenchmarkDataset {
        id: "A3",
        label: "Axis-Aligned Clustered Sensor Telemetry (16D multi-regime sensors)",
        class: DatasetClass::ClassA,
        record_count: m,
        dims: n,
        intrinsic_dim: 3,
        data_f64: data,
    }
}

/// **A4**: Multi-Channel Telemetry / Fighting-Game Frame-State Tensor (`M=16,000, N=24`) —
/// 24-channel match frame telemetry (P1/P2 kinematics, resources, frame-data counters, stances, camera).
pub fn generate_a4(seed: u64) -> BenchmarkDataset {
    let m = 16_000usize;
    let n = 24usize;
    let mut rng = DetRng::new(seed ^ 0xA404_2026_0004);

    // 8 canonical combat archetypes (neutral footsies, corner pressure, jump-in, knockdown, throw tech, combo, super freeze, blockstring)
    let mut data = vec![0.0; m * n];
    for i in 0..m {
        let archetype = i % 8;
        let phase = ((i / 8) % 64) as f64 / 64.0;
        let row = &mut data[i * n..(i + 1) * n];

        let stage_x = ((archetype as f64) - 3.5) * 1.8 + 0.65 * sin_f64(TAU * phase);
        let spacing = 1.2 + 0.9 * ((archetype & 3) as f64) + 0.12 * rng.next_normal();
        let p1_x = stage_x - 0.5 * spacing;
        let p2_x = stage_x + 0.5 * spacing;
        let p1_y = if archetype == 2 {
            (2.2 * sin_f64(PI * phase)).max(0.0)
        } else {
            0.0
        };
        let p2_y = if archetype == 5 {
            (1.6 * sin_f64(PI * phase)).max(0.0)
        } else {
            0.0
        };

        // Channels 0..8: P1/P2 world positions & velocities
        row[0] = p1_x;
        row[1] = p1_y;
        row[2] = 0.65 * cos_f64(TAU * phase) + 0.02 * rng.next_normal();
        row[3] = if p1_y > 0.0 {
            2.2 * cos_f64(PI * phase)
        } else {
            0.0
        };
        row[4] = p2_x;
        row[5] = p2_y;
        row[6] = -0.45 * cos_f64(TAU * phase) + 0.02 * rng.next_normal();
        row[7] = if p2_y > 0.0 {
            1.6 * cos_f64(PI * phase)
        } else {
            0.0
        };

        // Channels 8..14: Resources (health, super meter, drive gauge — quantized to exact game ticks)
        let hp_step = ((archetype * 11 + ((phase * 16.0) as usize)) % 100) as f64;
        row[8] = 10000.0 - hp_step * 75.0;
        row[9] = 10000.0 - ((hp_step + 17.0) % 100.0) * 68.0;
        row[10] = ((archetype * 375 + ((phase * 10.0) as usize) * 50) % 3000) as f64;
        row[11] = ((archetype * 425 + ((phase * 8.0) as usize) * 50) % 3000) as f64;
        row[12] = 6.0 - ((archetype % 4) as f64) * 1.0;
        row[13] = 6.0 - (((archetype + 2) % 4) as f64) * 1.0;

        // Channels 14..20: Frame counters & discrete combat states (hitstun, blockstun, anim frame, stance, facing)
        row[14] = if archetype == 5 { (18.0 - (phase * 18.0).floor()).max(0.0) } else { 0.0 };
        row[15] = if archetype == 7 { (12.0 - (phase * 12.0).floor()).max(0.0) } else { 0.0 };
        row[16] = (phase * 30.0).floor();
        row[17] = (archetype % 5) as f64;
        row[18] = if p1_x <= p2_x { 1.0 } else { -1.0 };
        row[19] = (archetype & 1) as f64;

        // Channels 20..24: Active hitbox radius & camera framing (tightly coupled to stage_x & spacing)
        row[20] = 0.5 * (p1_x + p2_x);
        row[21] = 0.5 * (p1_y + p2_y) + 1.25;
        row[22] = 1.0 + 0.12 * spacing;
        row[23] = if archetype == 6 { 1.0 } else { 0.0 } + 0.01 * rng.next_normal();
    }

    BenchmarkDataset {
        id: "A4",
        label: "Multi-Channel Fighting-Game Frame-State Tensor (24D kinematics + state)",
        class: DatasetClass::ClassA,
        record_count: m,
        dims: n,
        intrinsic_dim: 4,
        data_f64: data,
    }
}

/// **B1**: Adversarial High-Entropy Uniform Random Noise (`M=10,000, N=16`, i.i.d. `Unif([-1, 1]^16)`).
pub fn generate_b1(seed: u64) -> BenchmarkDataset {
    let m = 10_000usize;
    let n = 16usize;
    let mut rng = DetRng::new(seed ^ 0xB101_2026_0005);
    let mut data = vec![0.0; m * n];
    for slot in &mut data {
        *slot = rng.next_uniform(-1.0, 1.0);
    }
    BenchmarkDataset {
        id: "B1",
        label: "Adversarial High-Entropy Uniform Random Noise (16D i.i.d. Unif[-1,1])",
        class: DatasetClass::ClassBNoise,
        record_count: m,
        dims: n,
        intrinsic_dim: n,
        data_f64: data,
    }
}

/// **B2**: Adversarial 64D Isotropic Gaussian Noise (`M=4,000, N=64`, i.i.d. `N(0, I_64)`).
pub fn generate_b2(seed: u64) -> BenchmarkDataset {
    let m = 4_000usize;
    let n = 64usize;
    let mut rng = DetRng::new(seed ^ 0xB202_2026_0006);
    let mut data = vec![0.0; m * n];
    for slot in &mut data {
        *slot = rng.next_normal();
    }
    BenchmarkDataset {
        id: "B2",
        label: "Adversarial 64D Isotropic Gaussian Noise (64D i.i.d. N(0,I))",
        class: DatasetClass::ClassBNoise,
        record_count: m,
        dims: n,
        intrinsic_dim: n,
        data_f64: data,
    }
}

/// **B3**: Constant Zero-Variance Tensor (`M=10,000, N=64`).
pub fn generate_b3() -> BenchmarkDataset {
    let m = 10_000usize;
    let n = 64usize;
    let mut template = vec![0.0; n];
    for (j, slot) in template.iter_mut().enumerate() {
        *slot = (j as f64) * 0.25 - 7.5;
    }
    let mut data = vec![0.0; m * n];
    for i in 0..m {
        data[i * n..(i + 1) * n].copy_from_slice(&template);
    }
    BenchmarkDataset {
        id: "B3",
        label: "Constant Zero-Variance Tensor (64D exact constant)",
        class: DatasetClass::ClassBZeroVar,
        record_count: m,
        dims: n,
        intrinsic_dim: 0,
        data_f64: data,
    }
}

/// Generates all 7 deterministic benchmark datasets (`A1`, `A2`, `A3`, `A4`, `B1`, `B2`, `B3`).
pub fn generate_all_datasets(seed: u64) -> Vec<BenchmarkDataset> {
    vec![
        generate_a1(seed),
        generate_a2(seed),
        generate_a3(seed),
        generate_a4(seed),
        generate_b1(seed),
        generate_b2(seed),
        generate_b3(),
    ]
}

/// Dumps all 7 datasets as exact LE `.f32.bin`, `.f64.bin`, and `datasets_manifest.json`
/// so external Python C-backed `zlib`/`brotli`/`lz4` scripts audit the identical binaries.
pub fn dump_all_datasets(out_dir: &Path, seed: u64) -> Result<String, VuxError> {
    std::fs::create_dir_all(out_dir).map_err(|_| VuxError::ParseFailure)?;
    let datasets = generate_all_datasets(seed);
    let mut items = Vec::with_capacity(datasets.len());

    for ds in &datasets {
        let f32_bytes = ds.raw_f32_bytes();
        let f64_bytes = ds.raw_f64_bytes();
        let f32_name = format!("{}.f32.bin", ds.id.to_lowercase());
        let f64_name = format!("{}.f64.bin", ds.id.to_lowercase());
        std::fs::write(out_dir.join(&f32_name), &f32_bytes).map_err(|_| VuxError::ParseFailure)?;
        std::fs::write(out_dir.join(&f64_name), &f64_bytes).map_err(|_| VuxError::ParseFailure)?;

        let mut entry = JsonVal::obj();
        entry.insert("id".into(), JsonVal::str_val(ds.id));
        entry.insert("label".into(), JsonVal::str_val(ds.label));
        entry.insert("class".into(), JsonVal::str_val(ds.class.as_str()));
        entry.insert("record_count".into(), JsonVal::Uint(ds.record_count as u64));
        entry.insert("dims".into(), JsonVal::Uint(ds.dims as u64));
        entry.insert("intrinsic_dim".into(), JsonVal::Uint(ds.intrinsic_dim as u64));
        entry.insert("f32_file".into(), JsonVal::str_val(f32_name));
        entry.insert("f32_bytes".into(), JsonVal::Uint(f32_bytes.len() as u64));
        entry.insert("f32_sha256".into(), JsonVal::str_val(sha256_hex(&f32_bytes)));
        entry.insert("f64_file".into(), JsonVal::str_val(f64_name));
        entry.insert("f64_bytes".into(), JsonVal::Uint(f64_bytes.len() as u64));
        entry.insert("f64_sha256".into(), JsonVal::str_val(sha256_hex(&f64_bytes)));
        items.push(JsonVal::from_obj(entry));
    }

    let mut root = JsonVal::obj();
    root.insert("seed".into(), JsonVal::Uint(seed));
    root.insert("dataset_count".into(), JsonVal::Uint(datasets.len() as u64));
    root.insert("datasets".into(), JsonVal::Arr(items));
    let manifest_json = JsonVal::from_obj(root).to_pretty_json()?;
    let manifest_path = out_dir.join("datasets_manifest.json");
    std::fs::write(&manifest_path, &manifest_json).map_err(|_| VuxError::ParseFailure)?;
    Ok(manifest_json)
}

// ============================================================================
// Real Host C-Backed External Compression Baseline (Python zlib / brotli / lz4)
// ============================================================================

/// Real compressed byte sizes measured via host C-backed Python `zlib`, `brotli`, and `lz4.frame`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostCCodecSizes {
    pub zlib_bytes: usize,
    pub brotli_bytes: usize,
    pub lz4_bytes: usize,
}

/// Measures genuine C-backed `zlib` (DEFLATE level 6), `brotli` (quality 4), and `lz4.frame`
/// compressed byte sizes on `raw_bytes` via host Python (`DEF-P3-08`: zero strawman compressors).
pub fn measure_host_c_codecs(raw_bytes: &[u8]) -> Option<HostCCodecSizes> {
    const PY_SCRIPT: &str = r#"
import sys, zlib
data = sys.stdin.buffer.read()
z = len(zlib.compress(data, 6))
try:
    import brotli
    b = len(brotli.compress(data, quality=4))
except Exception:
    b = 0
try:
    import lz4.frame
    l = len(lz4.frame.compress(data))
except Exception:
    l = 0
print(f"{z} {b} {l}")
"#;
    let mut child = Command::new("python")
        .args(["-c", PY_SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(raw_bytes).ok()?;
    }
    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let mut parts = text.split_whitespace();
    let zlib_bytes: usize = parts.next()?.parse().ok()?;
    let brotli_bytes: usize = parts.next()?.parse().ok()?;
    let lz4_bytes: usize = parts.next()?.parse().ok()?;
    Some(HostCCodecSizes {
        zlib_bytes,
        brotli_bytes,
        lz4_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_7_datasets_are_finite_and_bit_reproducible() {
        let ds_a = generate_all_datasets(BENCH_SEED);
        let ds_b = generate_all_datasets(BENCH_SEED);
        assert_eq!(ds_a.len(), 7);
        let expected_shapes = [
            ("A1", 20_000, 32),
            ("A2", 10_000, 16),
            ("A3", 20_000, 16),
            ("A4", 16_000, 24),
            ("B1", 10_000, 16),
            ("B2", 4_000, 64),
            ("B3", 10_000, 64),
        ];
        for ((a, b), (id, m, n)) in ds_a.iter().zip(ds_b.iter()).zip(expected_shapes.iter()) {
            assert_eq!(a.id, *id);
            assert_eq!(a.record_count, *m);
            assert_eq!(a.dims, *n);
            assert_eq!(a.data_f64.len(), m * n);
            assert!(a.data_f64.iter().all(|v| v.is_finite()));
            assert_eq!(
                sha256_hex(&a.raw_f64_bytes()),
                sha256_hex(&b.raw_f64_bytes()),
                "Dataset {} not bit-reproducible",
                id
            );
        }
    }
}
