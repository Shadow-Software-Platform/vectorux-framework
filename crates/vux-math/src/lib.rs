//! `vux-math` — Layer 0 Universal Equation & Deterministic Arithmetic Kernel.
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`core` / optional `alloc` only).
//! - Under `--no-default-features` (`feature = "f64"` OFF), compiles cleanly on bare-metal
//!   ARMv6-M (`thumbv6m-none-eabi`) with ZERO floating-point types or instructions and ZERO
//!   heap allocations.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;

pub mod error;
pub mod fixed;
pub mod hash;
pub mod perceptual;
pub mod scene_prim_q16;
pub mod splat;

/// Module alias matching `VUX-SPEC-03` §2.1 (`vux_math::q16`).
pub use fixed as q16;

#[cfg(feature = "f64")]
pub mod color;
#[cfg(feature = "f64")]
pub mod curve;
#[cfg(feature = "f64")]
pub mod det_f64;
#[cfg(feature = "f64")]
pub mod dsp;
#[cfg(feature = "f64")]
pub mod kinematics;
#[cfg(feature = "f64")]
pub mod scene_prim;
#[cfg(feature = "f64")]
pub mod sdf;
#[cfg(feature = "f64")]
pub mod vec;

/// Module aliases matching `VUX-SPEC-03` §2.1 (`vux_math::curves`, `vux_math::fields`).
#[cfg(feature = "f64")]
pub use curve as curves;
#[cfg(feature = "f64")]
pub use kinematics as fields;

// Re-export frozen Layer 0 pure-integer APIs at crate root.
pub use error::{DisplayClass, ViewportQ16, VuxDiagnosticQ16, VuxError, VuxWarningCode};
pub use fixed::{
    AluCycleCounter, FLATTEN_MAX_DEPTH_Q16, Mat3Q30, Mat3x4Q30, Q16, Q16_DOMAIN_MAX_RAW,
    Q16_DOMAIN_MIN_RAW, Q16_FD_STEP_RAW, Q16_ONE, Q16_ZERO, Q30, Q30_ONE, Q30_ZERO, Q32,
    SpringStepperQ30, Transform3DQ30, Vec2Q16, Vec3Q16, bayer_dither_4x4, bsp_eval_q46,
    capsule_h_q30, check_domain_vec3_q16, cross64_q32, dot64_q32, dot64_q32_checked,
    flatten_cubic_q16, flatten_quad_q16, isqrt_u64, mat3_q30_vec, norm_q16, q16_abs, q16_add,
    q16_central_diff, q16_clamp, q16_div, q16_max, q16_min, q16_mul, q16_neg, q16_sdf_box,
    q16_sdf_capsule, q16_sdf_sphere, q16_sdf_torus, q16_sub, round_div_q16, round_rne_shift,
    round_rne_shift_i64, sat_i32, sdf_capsule_q16, sdf_rounded_box_q16, sdf_sphere_q16,
    sdf_torus_q16, smin_quad_q16,
};
pub use hash::{Crc32Hasher, Sha256Hasher, crc32, crc32_ieee, sha256};
pub use perceptual::{
    BETA_DEFAULT_SLIDER_Q16, BETA_MAX_Q16, BETA_MIN_Q16, BETA_RANGE_Q16, BETA_STILL_CAP_Q16,
    ConformanceTier, DiffuminationParamsQ16, DiffuminationSampleQ16, EffectiveDisplayQ16,
    K40_RMAX_SCALE, MotionProfile, PARALLAX_REDUCE_SCALE_Q16, ParallaxParamsQ16, ParallaxSampleQ16,
    PerceptualDiagCode, SATURATION_KAPPA_Q16, compute_parallax_q16, effective_beta_q16,
    exp_neg_q16, resolve_motion_profile, sample_diffumination_q16,
};
pub use scene_prim_q16::{
    CameraQ30, GlyphRunSpanQ16, MaterialStyleQ16, Plane3DQ30, PositionedGlyphQ16,
    PrimitiveGeomQ16, RenderInputQ16, RenderPrimitiveQ16,
};

// Re-export frozen `f64` APIs at crate root when `feature = "f64"` is active.
#[cfg(feature = "f64")]
pub use color::{
    LinearRgb, LinearRgba, OKLCH_CYLINDER_C0, OklchColor, Srgb8, algebraic_bijection,
    algebraic_bijection_inv, contrast_ratio, linear_srgb_to_srgb8, linear_to_srgb_channel,
    oklch_cylinder_chroma_env, oklch_data_cylinder, oklch_lc_slice_sdf, oklch_srgb_max_chroma,
    oklch_to_linear_srgb_clamped, oklch_to_linear_srgb_unclamped, relative_luminance,
    srgb8_to_linear_srgb, srgb8_to_oklch, srgb_to_linear_channel, wcag_contrast_ratio,
    wcag_relative_luminance,
};
#[cfg(feature = "f64")]
pub use curve::{
    CatmullRom3, CubicBezier3, CubicBezier3D, FLATTEN_MAX_DEPTH_F64, Helix3, Helix3D, Line3,
    Line3D, MAX_NURBS_DEGREE, NurbsCurve3, QuadBezier3, QuadBezier3D, RationalArc3D,
    RationalConicArc3, Superellipse3, Superellipse3D, catmull_rom_centripetal,
    clip_cubic_positive_z, eval_nurbs_basis, eval_nurbs_clamped, flatten_cubic_f64,
    flatten_quad_f64, spow_f64, validate_clamped_knots, wang_segments_cubic, wang_segments_quad,
    wang_steps_cubic, wang_steps_quad,
};
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use curve::{clip_cubic_positive_z_vec, flatten_cubic_to_vec, flatten_quad_to_vec};
#[cfg(feature = "f64")]
pub use det_f64::{
    FRAC_PI_2, FRAC_PI_4, LN_2, PI, TAU, abs_f64, acos_f64, asin_f64, atan2_f64, atan_f64,
    cbrt_f64, ceil_f64, copysign_f64, cos_f64, exp_f64, expm1_f64, floor_f64, fmod_f64, hypot_f64,
    ln_f64, log2_f64, pow_f64, require_finite, round_ties_even_f64, scalbn_f64, sin_cos_f64,
    sin_f64, sincos_f64, sqrt_f64, tan_f64, trunc_f64,
};
#[cfg(feature = "f64")]
pub use dsp::{fft_radix2, fft_radix2_f64, parse_wav_pcm16, parse_wav_pcm16_mono};
#[cfg(feature = "f64")]
pub use error::{Viewport, ViewportSpec, VuxDiagnostic};
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use kinematics::trace_streamline_rk4;
#[cfg(feature = "f64")]
pub use kinematics::{
    LambOseenVortexField, PeriodicOscillator, PlummerGravityField, SpringParams, SpringState,
    VectorField3D, WendlandCursorField, fd_curl_f64, fd_divergence_f64, optimal_fd_step_f64,
    rk4_step_guarded, spring_eval, spring_eval_f64, spring_settle_time,
};
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use perceptual::format_r3;
#[cfg(feature = "f64")]
pub use perceptual::{
    ARCMIN_TO_RAD, AXIOM_E1_TOL, BACK_OUT_DEFAULT_OVERSHOOT, DIFFUMINATION_BETA_MAX,
    DIFFUMINATION_BETA_MIN, DIFFUMINATION_BETA_STILL_CAP, DIFFUMINATION_DEFAULT_DEPTH_EXTENT,
    DIFFUMINATION_DEFAULT_SLIDER_T, DIFFUMINATION_SATURATION_KAPPA, DiffuminationParams,
    DiffuminationSample, ED_DEFAULT_GAMMA, ED_DEFAULT_HEIGHT, ED_DEFAULT_RHO_DPI,
    ED_DEFAULT_VIEWING_DISTANCE_MM, ED_DEFAULT_WIDTH, EasingCurve, EffectiveDisplay, EnvelopeCurve,
    FAR_PLANE_BLUR_ARCMIN, MM_PER_INCH, PARALLAX_DEFAULT_GAIN, PARALLAX_DEFAULT_ZC,
    PARALLAX_EXCESSIVE_ED_LIMIT, PARALLAX_REDUCE_SCALE, PARALLAX_STILL_SCALE, ParallaxParams,
    ParallaxSample, R3_MAX_ABS, SpringEasing, beta_from_slider, compute_parallax, effective_beta,
    format_r3_buf, motion_parallax_scale, normalize_neg_zero, quantize_r3, sample_diffumination,
    sample_easing, sample_envelope, sample_spring_easing, sample_uniform_cardinal_spline_f64,
    sample_uniform_cardinal_spline_vec3, theta_arcmin_rad,
};
#[cfg(feature = "f64")]
pub use scene_prim::{
    Camera3D, ContourSeg2D, GlyphRunSpan, GradientStop, Linear3x3Rigidity, MaterialStyle,
    PaintStyle, PositionedGlyph, PrimitiveGeom, Q16RebaseTransform, RenderPrimitive,
    classify_linear_3x3_rigidity, q16_from_f64_checked, q16_to_f64, q30_from_f64_checked,
    quantize_primitive_to_q16, rebase_camera_to_q16_domain, rebase_primitive_to_q16_checked,
    rebase_primitive_to_q16_domain, vec3_to_q16_checked,
};
#[cfg(feature = "f64")]
pub use sdf::{
    QuadBezierSdf2D, ot_centroid_morph_sdf, regularized_normal, s_min_c1, s_min_c2,
    screen_gradient_aa, sdf_capsule, sdf_capsule_f64, sdf_extrude_2d, sdf_extruded_prism_f64,
    sdf_cubic_bezier_2d_f64, sdf_extruded_rounded_rect, sdf_extruded_rounded_rect_f64,
    sdf_intersect, sdf_normal, sdf_quad_bezier_2d_f64, sdf_rounded_box, sdf_rounded_box_f64,
    sdf_rounded_rect_2d, sdf_rounded_rect_2d_f64, sdf_rounded_rect_2d_per_corner_f64, sdf_sphere,
    sdf_sphere_f64, sdf_subtract, sdf_superquadric, sdf_superquadric_f64, sdf_torus, sdf_torus_f64,
    sdf_union, smin_cubic_f64, smin_quad_f64, winding_cubic_bezier_2d_f64, winding_line_2d_f64,
    winding_quad_bezier_2d_f64,
};
#[cfg(feature = "f64")]
pub use vec::{Aabb3, Aabb3D, Mat3, Mat4, Plane3D, Transform3D, Vec2, Vec3, Vec4};

pub use splat::SplatRenderMode;
#[cfg(any(feature = "splat_q16", feature = "splat"))]
pub use splat::GaussianSplat2DQ16;
#[cfg(feature = "splat")]
pub use splat::{
    GaussianSplat2D, GaussianSplat3D, PlanarDisk2D, ProjectedSplat2D,
    wireframe_ellipsoid_polylines,
};

#[cfg(test)]
mod no_std_core_tests {
    use super::*;

    #[test]
    fn no_std_zero_float_q16_hash_and_primitives() {
        // Pure-integer checks that run cleanly under `--no-default-features` (zero f64, zero alloc).
        assert_eq!(round_rne_shift_i64(5, 1), 2);
        assert_eq!(round_rne_shift_i64(-7, 1), -4);
        assert_eq!(round_rne_shift_i64(i64::MIN, 0), i64::MIN);
        assert_eq!(round_rne_shift_i64(i64::MIN, 64), 0);

        let a = Q16::from_int(3);
        let b = Q16::from_int(4);
        assert_eq!(norm_q16(Vec3Q16::new(a, b, Q16_ZERO)), Q16::from_int(5));
        assert_eq!(q16_sdf_sphere(Vec3Q16::new(a, b, Q16_ZERO), Q16::from_int(2)), Q16::from_int(3));
        assert_eq!(capsule_h_q30(Q32(1), Q32(2)), Q30(1 << 29));
        assert_eq!(capsule_h_q30(Q32(1), Q32(0)), Q30_ZERO);

        // Plane3DQ30 evaluation & RenderInputQ16 construction
        let plane = Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(2));
        assert!(plane.eval_q46(Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(5))) > 0);
        assert_eq!(plane.eval_q46(Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(2))), 0);

        // SpringStepperQ30 zero-float cyclic guard
        let mut cyc = SpringStepperQ30::new_precomputed([[Q30_ONE, Q30_ZERO], [Q30_ZERO, Q30_ONE]], u32::MAX);
        assert_eq!(cyc.step(Q16_ONE, Q16_ZERO), (Q16_ONE, Q16_ZERO));

        // Pure-Rust no_std CRC32 & SHA-256
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let d = sha256(b"abc");
        assert_eq!(d[0], 0xba);
        assert_eq!(d[31], 0xad);

        // Error implements core::error::Error
        let err: &dyn core::error::Error = &VuxError::OutOfDomainQ16;
        assert!(err.source().is_none());
    }
}
