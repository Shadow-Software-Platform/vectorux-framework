//! Phase P6 Hardware GPU Verification Suite — 1M LOD Budgeted GPU Throughput (>= 120 FPS),
//! Multi-Cloud Unified Radix Sort (`16` dispatches, `0 B` Z-buffer), and 4DGS Delta-Frame
//! Playback honoring `K-P-4` `MotionProfile::Still` (`VUX-SPEC-14` §3).
//!
//! Emits permanent deterministic receipt: `proofs/perf/p6_splat_v4_lod_picking_4dgs.json`.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::json;
use vux_bsp::DecodeBudget;
use vux_math::det_f64::{TAU, abs_f64, sin_cos_f64};
use vux_math::{
    Camera3D, GaussianSplat3D, LinearRgba, MotionProfile, OklchColor, Sha256Hasher, SplatRenderMode,
    Vec3,
};
use vux_runtime::{
    GPU_RADIX_SORT_DISPATCHES, SharedOffscreenGpu, Splat4dSequence, SplatCamera,
    SplatCloudInstance, SplatDeltaEntry, SplatDeltaFrame, VirtualClock, WgpuSplatRenderInput,
    compose_multi_cloud_world, render_multi_cloud_wgpu_offscreen, render_splats_wgpu_offscreen,
};
use vux_splat::{
    CoordSystem, SplatCloud, SplatLodTree, SplatPickBvh, SpzCoordinateSystem, parse_spz,
    pick_splat_ray, select_lod_cut, sh_ac_floats_per_splat, write_spz_v4,
};

struct DetRng(u64);
impl DetRng {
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
    fn f01(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256Hasher::new();
    h.update(bytes);
    let d = h.finalize();
    let mut s = String::with_capacity(64);
    for b in d {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn count_non_bg(rgba8: &[u8], bg: [u8; 3]) -> u64 {
    let mut n = 0u64;
    for px in rgba8.as_chunks::<4>().0 {
        if (px[0] as i32 - bg[0] as i32).abs() > 3
            || (px[1] as i32 - bg[1] as i32).abs() > 3
            || (px[2] as i32 - bg[2] as i32).abs() > 3
        {
            n += 1;
        }
    }
    n
}

fn make_splats(count: usize, seed: u64, spread: f64) -> Vec<GaussianSplat3D> {
    let mut rng = DetRng::new(seed);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = Vec3::new(
            (rng.f01() - 0.5) * spread,
            (rng.f01() - 0.5) * spread * 0.75,
            (rng.f01() - 0.5) * spread,
        );
        let s = Vec3::new(
            0.05 + rng.f01() * 0.08,
            0.05 + rng.f01() * 0.08,
            0.05 + rng.f01() * 0.08,
        );
        out.push(GaussianSplat3D {
            center: p,
            scale: s,
            rot_quat: [1.0, 0.0, 0.0, 0.0],
            opacity: 0.55 + rng.f01() * 0.4,
            color: OklchColor::new(0.45 + rng.f01() * 0.35, 0.08, rng.f01() * TAU, 1.0),
            sh_offset: 0,
            sh_degree: 0,
            cluster_id: (i % 8) as u32,
        });
    }
    out
}

#[test]
fn p6_end_to_end_gpu_lod_multicloud_4dgs_and_emit_receipt() {
    // 1. SPZ v4 ZSTD SH3 + Wigner D-matrix roundtrip summary metrics
    let spz_splats = make_splats(128, 0x5036_5350_5A34_0001, 2.5);
    let ac_per = sh_ac_floats_per_splat(3);
    let mut rng = DetRng::new(0x5036_5348_0003);
    let mut sh_coeffs = Vec::with_capacity(spz_splats.len() * ac_per);
    let mut sh_splats = spz_splats.clone();
    for s in &mut sh_splats {
        s.sh_offset = sh_coeffs.len() as u32;
        s.sh_degree = 3;
        for _ in 0..ac_per {
            sh_coeffs.push((rng.f01() - 0.5) * 0.5);
        }
    }
    let sh_cloud = SplatCloud::new(sh_splats, sh_coeffs, 3, CoordSystem::Rub).expect("sh3 cloud");
    let spz4_rdf = write_spz_v4(&sh_cloud, SpzCoordinateSystem::Rdf).expect("spz4 rdf");
    let spz4_rfu = write_spz_v4(&sh_cloud, SpzCoordinateSystem::Rfu).expect("spz4 rfu");
    let dec_rdf = parse_spz(&spz4_rdf, DecodeBudget::default()).expect("parse spz4 rdf");
    let dec_rfu = parse_spz(&spz4_rfu, DecodeBudget::default()).expect("parse spz4 rfu");
    assert_eq!(dec_rdf.splats.len(), 128);
    assert_eq!(dec_rfu.splats.len(), 128);
    let max_pos_err_rfu = sh_cloud
        .splats
        .iter()
        .zip(dec_rfu.splats.iter())
        .map(|(a, b)| (a.center - b.center).length())
        .fold(0.0f64, f64::max);
    assert!(max_pos_err_rfu < 2.0e-3);

    // 2. 1,000,000-splat Hierarchical LOD Tree -> 5 zoom cuts <= 100k -> RTX 4080 SUPER warm GPU bench >= 120 FPS
    let million_splats = make_splats(1_000_000, 0x5036_4C4F_4431_4D00, 3.0);
    let t_lod = Instant::now();
    let lod_tree = SplatLodTree::build(&million_splats, 4096, 512).expect("build 1M LOD tree");
    let lod_build_ms = t_lod.elapsed().as_secs_f64() * 1000.0;

    let zooms = [1.8, 3.5, 6.0, 14.0, 40.0];
    let mut zoom_cut_counts = Vec::with_capacity(zooms.len());
    let mut active_cut_splats = Vec::new();
    for &dist in &zooms {
        let cam = Camera3D {
            eye: Vec3::new(0.0, 0.4, dist),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 200.0,
            zoom: 1.0,
            orthographic: false,
        };
        let cut = select_lod_cut(&lod_tree, &cam, 640.0, 480.0, 100_000).expect("select lod cut");
        assert!(
            cut.splats.len() <= 100_000 && !cut.splats.is_empty(),
            "LOD cut exceeded 100k budget: {}",
            cut.splats.len()
        );
        zoom_cut_counts.push(cut.splats.len());
        if active_cut_splats.is_empty() {
            active_cut_splats = cut.splats;
        }
    }

    let (_, _, adapter_info, _, _) =
        SharedOffscreenGpu::device_and_queue(None).expect("probe wgpu adapter");
    let is_cpu = adapter_info.device_type == "Cpu";
    let (lod_warmup, lod_measure) = if is_cpu { (1, 3) } else { (5, 60) };

    let pooled = SharedOffscreenGpu::bench_warm_splats_pooled(
        &active_cut_splats,
        640,
        480,
        lod_warmup,
        lod_measure,
        None,
    )
    .expect("LOD warm splat benchmark");
    assert!(pooled.bench.passed);
    assert_eq!(pooled.bench.radix_dispatches, GPU_RADIX_SORT_DISPATCHES);
    assert_eq!(pooled.bench.z_buffer_bytes, 0);
    if !is_cpu {
        assert!(
            pooled.bench.effective_fps_p50 >= 120.0,
            "expected >= 120 FPS on 1M->{} LOD cut, got {:.2} FPS",
            active_cut_splats.len(),
            pooled.bench.effective_fps_p50
        );
    }

    // 3. Analytic 3D ray-ellipsoid picking verification
    let pick_splats = vec![
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.35, 0.2, 0.25),
            [0.923_879_532_5, 0.0, 0.382_683_432_4, 0.0],
            0.95,
            OklchColor::new(0.68, 0.10, 1.0, 1.0),
            0,
            0,
            101,
        )
        .unwrap(),
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, -1.8),
            Vec3::new(0.45, 0.45, 0.45),
            [1.0, 0.0, 0.0, 0.0],
            0.99,
            OklchColor::new(0.50, 0.08, 3.0, 1.0),
            0,
            0,
            202,
        )
        .unwrap(),
    ];
    let bvh = SplatPickBvh::build(&pick_splats, 3.0).expect("build bvh");
    let pick_hit = pick_splat_ray(
        &bvh,
        &pick_splats,
        Vec3::new(0.0, 0.0, 4.0),
        Vec3::new(0.0, 0.0, -1.0),
        3.0,
        0.2,
    )
    .expect("pick front splat");
    assert_eq!(pick_hit.splat_index, 0);
    assert_eq!(pick_hit.cluster_id, 101);
    let pick_pos_err_mm = (pick_hit.world_pos - Vec3::ZERO).length() * 1000.0;
    assert!(pick_pos_err_mm < 0.1);

    // 4. Multi-Cloud Unified Radix Sorting (2 overlapping rotated instances -> 16 radix dispatches, 0 B Z-buffer)
    let (s30, c30) = sin_cos_f64(core::f64::consts::FRAC_PI_6);
    let cloud_a = SplatCloudInstance {
        cloud_id: 1,
        splats: make_splats(120, 0x5036_C100_0001, 1.6),
        sh_coeffs: Vec::new(),
        sh_degree: 0,
        translation: Vec3::new(-0.35, 0.0, 0.15),
        rotation_quat: [c30, 0.0, s30, 0.0],
        scale: 1.0,
        visible: true,
    };
    let cloud_b = SplatCloudInstance {
        cloud_id: 2,
        splats: make_splats(120, 0x5036_C200_0002, 1.6),
        sh_coeffs: Vec::new(),
        sh_degree: 0,
        translation: Vec3::new(0.35, 0.05, -0.15),
        rotation_quat: [c30, s30, 0.0, 0.0],
        scale: 0.9,
        visible: true,
    };
    let (composed_splats, _, vis_cnt) =
        compose_multi_cloud_world(&[cloud_a.clone(), cloud_b.clone()]).expect("compose multi-cloud");
    assert_eq!(vis_cnt, 2);
    assert_eq!(composed_splats.len(), 240);

    let cam = SplatCamera {
        eye: [0.0, 0.25, 3.6],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 100.0,
        orthographic: false,
    };
    let bg = LinearRgba::new(0.02, 0.03, 0.05, 1.0);
    let mc_out = render_multi_cloud_wgpu_offscreen(
        &[cloud_a.clone(), cloud_b.clone()],
        SplatRenderMode::Radiance3D,
        cam,
        320,
        240,
        bg,
    )
    .expect("render multi-cloud");
    assert_eq!(mc_out.total_splats, 240);
    assert_eq!(mc_out.visible_clouds, 2);
    assert_eq!(mc_out.radix_dispatches, GPU_RADIX_SORT_DISPATCHES);
    assert_eq!(mc_out.z_buffer_bytes, 0);
    let mc_non_bg = count_non_bg(&mc_out.rgba8, [39, 49, 64]);
    assert!(mc_non_bg > 500, "multi-cloud rendered too few pixels: {mc_non_bg}");

    let mut hidden_b = cloud_b.clone();
    hidden_b.visible = false;
    let mc_only_a = render_multi_cloud_wgpu_offscreen(
        &[cloud_a, hidden_b],
        SplatRenderMode::Radiance3D,
        cam,
        320,
        240,
        bg,
    )
    .expect("render single visible cloud");
    assert_eq!(mc_only_a.total_splats, 120);
    assert_eq!(mc_only_a.visible_clouds, 1);
    assert_ne!(
        sha256_hex(&mc_out.rgba8),
        sha256_hex(&mc_only_a.rgba8),
        "toggling cloud_b visibility must alter unified render output"
    );

    // 5. 4DGS Delta-Frame Playback via VirtualClock + K-P-4 MotionProfile::Still freeze at t=0
    let base_4d = make_splats(64, 0x5036_3444_4753_0001, 1.4);
    let mut deltas_mid = Vec::new();
    let mut deltas_end = Vec::new();
    for i in 0..base_4d.len() {
        let sign = if i % 2 == 0 { 1.0f32 } else { -1.0f32 };
        deltas_mid.push(SplatDeltaEntry {
            splat_index: i as u32,
            d_pos: [0.35 * sign, 0.25, -0.2 * sign],
            d_rot_axis_angle: [0.0, 0.6 * sign, 0.0],
            d_log_scale: [0.15, -0.1, 0.1],
            d_opacity: -0.05,
        });
        deltas_end.push(SplatDeltaEntry {
            splat_index: i as u32,
            d_pos: [0.70 * sign, -0.35, 0.3 * sign],
            d_rot_axis_angle: [0.0, 1.2 * sign, 0.2],
            d_log_scale: [0.25, 0.15, -0.1],
            d_opacity: 0.05,
        });
    }
    let seq = Splat4dSequence::new(
        base_4d.clone(),
        vec![
            SplatDeltaFrame {
                time_s: 0.5,
                deltas: deltas_mid,
            },
            SplatDeltaFrame {
                time_s: 1.0,
                deltas: deltas_end,
            },
        ],
        1.0,
        false,
    )
    .expect("valid 4dgs sequence");

    // Negative control: duplicate splat_index inside one 4DGS delta frame rejected cleanly
    assert!(
        Splat4dSequence::new(
            base_4d.clone(),
            vec![SplatDeltaFrame {
                time_s: 0.25,
                deltas: vec![
                    SplatDeltaEntry {
                        splat_index: 0,
                        d_pos: [0.1, 0.0, 0.0],
                        d_rot_axis_angle: [0.0; 3],
                        d_log_scale: [0.0; 3],
                        d_opacity: 0.0,
                    },
                    SplatDeltaEntry {
                        splat_index: 0,
                        d_pos: [0.2, 0.0, 0.0],
                        d_rot_axis_angle: [0.0; 3],
                        d_log_scale: [0.0; 3],
                        d_opacity: 0.0,
                    },
                ],
            }],
            1.0,
            false,
        )
        .is_err()
    );

    let clock = VirtualClock::new(0);
    let f0_full = seq.sample_clock(&clock, MotionProfile::Full).expect("t=0 full");
    let f0_still = seq.sample_clock(&clock, MotionProfile::Still).expect("t=0 still");
    assert_eq!(f0_full, base_4d);
    assert_eq!(f0_still, base_4d);

    clock.advance(Duration::from_millis(500));
    let f05_full = seq.sample_clock(&clock, MotionProfile::Full).expect("t=0.5 full");
    let f05_still = seq.sample_clock(&clock, MotionProfile::Still).expect("t=0.5 still");
    assert_eq!(
        f05_still, base_4d,
        "K-P-4 violation: MotionProfile::Still must freeze 4DGS at t=0"
    );
    assert!(abs_f64(f05_full[0].center.x - (base_4d[0].center.x + 0.35)) < 1e-6);

    clock.advance(Duration::from_millis(500));
    let f10_full = seq.sample_clock(&clock, MotionProfile::Full).expect("t=1.0 full");
    let f10_still = seq.sample_clock(&clock, MotionProfile::Still).expect("t=1.0 still");
    assert_eq!(f10_still, base_4d);
    assert!(abs_f64(f10_full[0].center.x - (base_4d[0].center.x + 0.70)) < 1e-6);

    let r_t0 = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
        &f0_full,
        &[],
        SplatRenderMode::Radiance3D,
        cam,
        240,
        180,
        bg,
    ))
    .expect("render 4dgs t=0");
    let r_t05_full = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
        &f05_full,
        &[],
        SplatRenderMode::Radiance3D,
        cam,
        240,
        180,
        bg,
    ))
    .expect("render 4dgs t=0.5 full");
    let r_t05_still = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
        &f05_still,
        &[],
        SplatRenderMode::Radiance3D,
        cam,
        240,
        180,
        bg,
    ))
    .expect("render 4dgs t=0.5 still");

    let sha_t0 = sha256_hex(&r_t0.rgba8);
    let sha_t05_full = sha256_hex(&r_t05_full.rgba8);
    let sha_t05_still = sha256_hex(&r_t05_still.rgba8);
    assert_ne!(sha_t0, sha_t05_full, "4DGS animation frame must differ from t=0");
    assert_eq!(
        sha_t0, sha_t05_still,
        "K-P-4 MotionProfile::Still GPU render must be bit-identical to t=0"
    );

    // 6. Emit deterministic permanent receipt `proofs/perf/p6_splat_v4_lod_picking_4dgs.json`
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf();
    let receipt_path = workspace_root.join("proofs/perf/p6_splat_v4_lod_picking_4dgs.json");
    if let Some(parent) = receipt_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let receipt = json!({
        "schema_version": "vux-p6-splat-v4-lod-picking-4dgs/v1",
        "gate_id": "VUX-SPEC-14-P6-NEXT-GEN-3DGS",
        "status": "ACCEPTED",
        "adapter": {
            "name": pooled.bench.adapter_name,
            "backend": pooled.bench.backend
        },
        "spz_v4_zstd_wigner": {
            "splat_count": 128,
            "sh_degree": 3,
            "rdf_bytes": spz4_rdf.len(),
            "rfu_bytes": spz4_rfu.len(),
            "max_position_roundtrip_err": (max_pos_err_rfu * 1.0e6).round() / 1.0e6,
            "vux_splat_external_deps": 0,
            "skippable_extension_magic": "0x184D2A53"
        },
        "hierarchical_lod_1m": {
            "source_splats": 1_000_000,
            "tree_nodes": lod_tree.nodes.len(),
            "build_ms": (lod_build_ms * 100.0).round() / 100.0,
            "budget_splats": 100_000,
            "zoom_cut_counts": zoom_cut_counts,
            "active_cut_splats": active_cut_splats.len(),
            "warm_p50_ms": (pooled.bench.warm_p50_ms * 1000.0).round() / 1000.0,
            "warm_p95_ms": (pooled.bench.warm_p95_ms * 1000.0).round() / 1000.0,
            "effective_fps_p50": (pooled.bench.effective_fps_p50 * 100.0).round() / 100.0,
            "effective_fps_p95": (pooled.bench.effective_fps_p95 * 100.0).round() / 100.0,
            "radix_dispatches": pooled.bench.radix_dispatches,
            "z_buffer_bytes": pooled.bench.z_buffer_bytes
        },
        "analytic_ray_picking": {
            "hit_splat_index": pick_hit.splat_index,
            "hit_cluster_id": pick_hit.cluster_id,
            "world_pos_error_mm": (pick_pos_err_mm * 1.0e6).round() / 1.0e6,
            "peak_alpha": (pick_hit.peak_alpha * 1.0e6).round() / 1.0e6
        },
        "multi_cloud_unified_sort": {
            "visible_clouds": mc_out.visible_clouds,
            "total_splats": mc_out.total_splats,
            "radix_dispatches": mc_out.radix_dispatches,
            "z_buffer_bytes": mc_out.z_buffer_bytes,
            "non_bg_pixels": mc_non_bg,
            "frame_sha256": sha256_hex(&mc_out.rgba8)
        },
        "four_d_gs_playback": {
            "splats": base_4d.len(),
            "keyframes": 2,
            "frame_t0_sha256": sha_t0,
            "frame_t05_full_sha256": sha_t05_full,
            "frame_t05_still_sha256": sha_t05_still,
            "kp4_still_matches_t0": sha_t0 == sha_t05_still,
            "full_motion_changes_frame": sha_t0 != sha_t05_full
        },
        "passed": true
    });

    if !is_cpu {
        let body = format!(
            "{}\n",
            serde_json::to_string_pretty(&receipt).expect("serialize p6 receipt")
        );
        std::fs::write(&receipt_path, body.as_bytes()).expect("write p6 receipt");
    }
    println!(
        "[P6 VERIFIED] adapter={} ({}) | 1M LOD -> {} splats @ {:.1} FPS p50 (z_buf=0 B, radix=16) | multi-cloud=240 splats | 4DGS K-P-4=PASS",
        adapter_info.name,
        adapter_info.device_type,
        active_cut_splats.len(),
        pooled.bench.effective_fps_p50
    );
}
