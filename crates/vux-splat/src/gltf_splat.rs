//! Clean-Room GLB 2.0 & Khronos `KHR_gaussian_splatting` Codec (Zero Third-Party Dependencies).
//!
//! Implements first-party GLB 2.0 binary container framing (`glTF` magic, `JSON` + `BIN\0` chunks),
//! a depth-bounded recursive-descent JSON parser, and ratified `KHR_gaussian_splatting` (2026)
//! attributes (`POSITION`, `KHR_gaussian_splatting:ROTATION`, `KHR_gaussian_splatting:SCALE`,
//! `KHR_gaussian_splatting:OPACITY`, `KHR_gaussian_splatting:SH_DEGREE_*_COEF_*`, `POINTS` mode `0`).

use vux_bsp::DecodeBudget;
use vux_math::{GaussianSplat3D, LinearRgb, Vec3, VuxError};

use crate::{
    CoordSystem, SH_C0, SplatCloud, linear_rgb_to_oklch, oklch_to_linear_rgb,
    sh_ac_floats_per_splat,
};

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"

const COMP_UNSIGNED_BYTE: u32 = 5121;
const COMP_UNSIGNED_SHORT: u32 = 5123;
const COMP_FLOAT: u32 = 5126;

/// Parses a GLB 2.0 container using `KHR_gaussian_splatting`, enforcing `DecodeBudget`.
pub fn parse_glb_khr_gaussian_splatting(
    bytes: &[u8],
    budget: DecodeBudget,
) -> Result<SplatCloud, VuxError> {
    if bytes.len() < 20 {
        return Err(VuxError::InvalidFormat);
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let total_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    if magic != GLB_MAGIC || version != GLB_VERSION || total_len != bytes.len() {
        return Err(VuxError::InvalidFormat);
    }

    let mut pos = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;

    while pos < bytes.len() {
        if pos + 8 > bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        let chunk_len =
            u32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
        let chunk_type =
            u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]);
        pos += 8;
        let end = pos.checked_add(chunk_len).ok_or(VuxError::CorruptStream)?;
        if end > bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        if chunk_type == CHUNK_JSON && json_slice.is_none() {
            json_slice = Some(&bytes[pos..end]);
        } else if chunk_type == CHUNK_BIN && bin_slice.is_none() {
            bin_slice = Some(&bytes[pos..end]);
        }
        pos = end;
    }

    let json_bytes = json_slice.ok_or(VuxError::InvalidFormat)?;
    let bin = bin_slice.ok_or(VuxError::InvalidFormat)?;
    let json_str = core::str::from_utf8(json_bytes).map_err(|_| VuxError::ParseFailure)?;
    let root = parse_json(json_str)?;

    // Validate asset.version == "2.0"
    let asset = root.get_obj("asset").ok_or(VuxError::InvalidFormat)?;
    let asset_ver = asset
        .get_obj("version")
        .and_then(|v| v.as_str())
        .ok_or(VuxError::InvalidFormat)?;
    if asset_ver != "2.0" {
        return Err(VuxError::InvalidFormat);
    }

    let ext_used = root
        .get_obj("extensionsUsed")
        .and_then(|v| v.as_arr())
        .is_some_and(|arr| {
            arr.iter()
                .any(|x| x.as_str() == Some("KHR_gaussian_splatting"))
        });

    let meshes = root
        .get_obj("meshes")
        .and_then(|v| v.as_arr())
        .ok_or(VuxError::InvalidFormat)?;
    let accessors = root
        .get_obj("accessors")
        .and_then(|v| v.as_arr())
        .ok_or(VuxError::InvalidFormat)?;
    let buffer_views = root
        .get_obj("bufferViews")
        .and_then(|v| v.as_arr())
        .ok_or(VuxError::InvalidFormat)?;

    // Locate the first mesh primitive with POINTS mode (0 or omitted).
    let prim = meshes
        .iter()
        .filter_map(|m| m.get_obj("primitives").and_then(|p| p.as_arr()))
        .flat_map(|prims| prims.iter())
        .next()
        .ok_or(VuxError::InvalidFormat)?;

    let mode = prim
        .get_obj("mode")
        .and_then(|v| v.as_usize())
        .unwrap_or(4); // glTF default mode is 4 (TRIANGLES) if omitted, or 0 for POINTS.
    if mode != 0 {
        // Accept omitted mode ONLY if KHR_gaussian_splatting extension is explicitly present.
        let has_prim_ext = prim
            .get_obj("extensions")
            .and_then(|e| e.get_obj("KHR_gaussian_splatting"))
            .is_some();
        if !(prim.get_obj("mode").is_none() && (ext_used || has_prim_ext)) {
            return Err(VuxError::InvalidFormat);
        }
    }

    let has_prim_ext = prim
        .get_obj("extensions")
        .and_then(|e| e.get_obj("KHR_gaussian_splatting"))
        .is_some();
    if !ext_used && !has_prim_ext {
        return Err(VuxError::InvalidFormat);
    }

    let attrs = prim.get_obj("attributes").ok_or(VuxError::InvalidFormat)?;
    let pos_acc_idx = attrs
        .get_obj("POSITION")
        .and_then(|v| v.as_usize())
        .ok_or(VuxError::InvalidFormat)?;
    let rot_acc_idx = attrs
        .get_obj("KHR_gaussian_splatting:ROTATION")
        .and_then(|v| v.as_usize())
        .ok_or(VuxError::InvalidFormat)?;
    let scale_acc_idx = attrs
        .get_obj("KHR_gaussian_splatting:SCALE")
        .and_then(|v| v.as_usize())
        .ok_or(VuxError::InvalidFormat)?;
    let op_acc_idx = attrs
        .get_obj("KHR_gaussian_splatting:OPACITY")
        .and_then(|v| v.as_usize())
        .ok_or(VuxError::InvalidFormat)?;

    let pos_acc = AccessorRef::parse(accessors, buffer_views, bin, pos_acc_idx, "VEC3", &[COMP_FLOAT])?;
    let n = pos_acc.count;

    if n > budget.max_records {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: n,
        });
    }

    let rot_acc = AccessorRef::parse(accessors, buffer_views, bin, rot_acc_idx, "VEC4", &[COMP_FLOAT])?;
    let scale_acc = AccessorRef::parse(accessors, buffer_views, bin, scale_acc_idx, "VEC3", &[COMP_FLOAT])?;
    let op_acc = AccessorRef::parse(accessors, buffer_views, bin, op_acc_idx, "SCALAR", &[COMP_FLOAT])?;
    if rot_acc.count != n || scale_acc.count != n || op_acc.count != n {
        return Err(VuxError::CorruptStream);
    }

    let sh0_acc = match attrs
        .get_obj("KHR_gaussian_splatting:SH_DEGREE_0_COEF_0")
        .and_then(|v| v.as_usize())
    {
        Some(idx) => {
            let a = AccessorRef::parse(accessors, buffer_views, bin, idx, "VEC3", &[COMP_FLOAT])?;
            if a.count != n {
                return Err(VuxError::CorruptStream);
            }
            Some(a)
        }
        None => None,
    };

    let color0_acc = if sh0_acc.is_none() {
        match attrs.get_obj("COLOR_0").and_then(|v| v.as_usize()) {
            Some(idx) => {
                let a = AccessorRef::parse_any_vec(
                    accessors,
                    buffer_views,
                    bin,
                    idx,
                    &["VEC3", "VEC4"],
                    &[COMP_FLOAT, COMP_UNSIGNED_BYTE, COMP_UNSIGNED_SHORT],
                )?;
                if a.count != n {
                    return Err(VuxError::CorruptStream);
                }
                Some(a)
            }
            None => None,
        }
    } else {
        None
    };

    // Detect higher-order SH accessors (degrees 1..3).
    let mut sh_ac_accessors: Vec<AccessorRef<'_>> = Vec::new();
    let mut sh_degree: u8 = 0;

    let read_sh_band = |deg: u8, cnt: usize| -> Result<Option<Vec<AccessorRef<'_>>>, VuxError> {
        let mut band = Vec::with_capacity(cnt);
        for m in 0..cnt {
            let key = format!("KHR_gaussian_splatting:SH_DEGREE_{deg}_COEF_{m}");
            if let Some(idx) = attrs.get_obj(&key).and_then(|v| v.as_usize()) {
                let a = AccessorRef::parse(accessors, buffer_views, bin, idx, "VEC3", &[COMP_FLOAT])?;
                if a.count != n {
                    return Err(VuxError::CorruptStream);
                }
                band.push(a);
            } else if m == 0 {
                return Ok(None);
            } else {
                return Err(VuxError::CorruptStream);
            }
        }
        Ok(Some(band))
    };

    if let Some(b1) = read_sh_band(1, 3)? {
        sh_degree = 1;
        sh_ac_accessors.extend(b1);
        if let Some(b2) = read_sh_band(2, 5)? {
            sh_degree = 2;
            sh_ac_accessors.extend(b2);
            if let Some(b3) = read_sh_band(3, 7)? {
                sh_degree = 3;
                sh_ac_accessors.extend(b3);
            }
        }
    }

    let ac_floats = sh_ac_floats_per_splat(sh_degree);
    let est_alloc = n
        .checked_mul(
            core::mem::size_of::<GaussianSplat3D>()
                + ac_floats * core::mem::size_of::<f64>(),
        )
        .ok_or(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: usize::MAX,
        })?;
    if est_alloc > budget.max_alloc_bytes {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: est_alloc,
        });
    }

    let mut splats = Vec::with_capacity(n);
    let mut sh_coeffs = Vec::with_capacity(n * ac_floats);

    for i in 0..n {
        let p = pos_acc.read_vec3_f64(i)?;
        let center = Vec3::new(p[0], p[1], p[2]).require_finite()?;

        let r_xyzw = rot_acc.read_vec4_f64(i)?;
        // glTF quaternion is [x, y, z, w] -> VectorUX [w, x, y, z]
        let rot_wxyz = [r_xyzw[3], r_xyzw[0], r_xyzw[1], r_xyzw[2]];

        let sc = scale_acc.read_vec3_f64(i)?;
        let scale = Vec3::new(sc[0], sc[1], sc[2]);

        let opacity = op_acc.read_scalar_f64(i)?;

        let rgb = if let Some(ref s0) = sh0_acc {
            let dc = s0.read_vec3_f64(i)?;
            if !dc[0].is_finite() || !dc[1].is_finite() || !dc[2].is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            LinearRgb::new(
                (0.5 + SH_C0 * dc[0]).clamp(0.0, 1.0),
                (0.5 + SH_C0 * dc[1]).clamp(0.0, 1.0),
                (0.5 + SH_C0 * dc[2]).clamp(0.0, 1.0),
            )
        } else if let Some(ref c0) = color0_acc {
            let cv = c0.read_vec3_normalized_f64(i)?;
            LinearRgb::new(cv[0].clamp(0.0, 1.0), cv[1].clamp(0.0, 1.0), cv[2].clamp(0.0, 1.0))
        } else {
            LinearRgb::new(0.5, 0.5, 0.5)
        };
        let color = linear_rgb_to_oklch(rgb, 1.0)?;

        let splat = GaussianSplat3D::new_normalized(
            center,
            scale,
            rot_wxyz,
            opacity,
            color,
            sh_coeffs.len() as u32,
            sh_degree,
            0,
        )?;
        splats.push(splat);

        for acc in &sh_ac_accessors {
            let c = acc.read_vec3_f64(i)?;
            if !c[0].is_finite() || !c[1].is_finite() || !c[2].is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            sh_coeffs.push(c[0]);
            sh_coeffs.push(c[1]);
            sh_coeffs.push(c[2]);
        }
    }

    SplatCloud::new(splats, sh_coeffs, sh_degree, CoordSystem::Rub)
}

/// Serializes a `SplatCloud` into a valid GLB 2.0 binary using `KHR_gaussian_splatting`.
pub fn write_glb_khr_gaussian_splatting(cloud: &SplatCloud) -> Result<Vec<u8>, VuxError> {
    if cloud.sh_degree > 3 {
        return Err(VuxError::InvalidDimension);
    }
    let n = cloud.splats.len();
    let ac_floats = sh_ac_floats_per_splat(cloud.sh_degree);
    if cloud.sh_coeffs.len() != n * ac_floats {
        return Err(VuxError::InvalidDimension);
    }

    let mut pos_min = [f32::INFINITY; 3];
    let mut pos_max = [f32::NEG_INFINITY; 3];
    if n == 0 {
        pos_min = [0.0; 3];
        pos_max = [0.0; 3];
    }

    let mut pos_buf = Vec::with_capacity(n * 12);
    let mut rot_buf = Vec::with_capacity(n * 16);
    let mut scale_buf = Vec::with_capacity(n * 12);
    let mut op_buf = Vec::with_capacity(n * 4);
    let mut sh0_buf = Vec::with_capacity(n * 12);

    let sh_ac_coefs = ac_floats / 3;
    let mut sh_ac_bufs: Vec<Vec<u8>> = (0..sh_ac_coefs).map(|_| Vec::with_capacity(n * 12)).collect();

    for (i, s) in cloud.splats.iter().enumerate() {
        s.center.require_finite()?;
        s.scale.require_finite()?;
        if s.scale.x <= 0.0 || s.scale.y <= 0.0 || s.scale.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if !s.opacity.is_finite() || !(0.0..=1.0).contains(&s.opacity) {
            return Err(VuxError::InvalidDimension);
        }
        for &q in &s.rot_quat {
            if !q.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
        }

        let px = s.center.x as f32;
        let py = s.center.y as f32;
        let pz = s.center.z as f32;
        for (j, &v) in [px, py, pz].iter().enumerate() {
            if v < pos_min[j] {
                pos_min[j] = v;
            }
            if v > pos_max[j] {
                pos_max[j] = v;
            }
            pos_buf.extend_from_slice(&v.to_le_bytes());
        }

        // VectorUX [w, x, y, z] -> glTF [x, y, z, w]
        for v in [
            s.rot_quat[1] as f32,
            s.rot_quat[2] as f32,
            s.rot_quat[3] as f32,
            s.rot_quat[0] as f32,
        ] {
            rot_buf.extend_from_slice(&v.to_le_bytes());
        }

        for v in [s.scale.x as f32, s.scale.y as f32, s.scale.z as f32] {
            scale_buf.extend_from_slice(&v.to_le_bytes());
        }

        op_buf.extend_from_slice(&(s.opacity as f32).to_le_bytes());

        let rgb = oklch_to_linear_rgb(s.color)?;
        for c in [
            ((rgb.r - 0.5) / SH_C0) as f32,
            ((rgb.g - 0.5) / SH_C0) as f32,
            ((rgb.b - 0.5) / SH_C0) as f32,
        ] {
            sh0_buf.extend_from_slice(&c.to_le_bytes());
        }

        let base_sh = i * ac_floats;
        for (k, sh_buf) in sh_ac_bufs.iter_mut().enumerate() {
            for ch in 0..3 {
                let c = cloud.sh_coeffs[base_sh + k * 3 + ch];
                if !c.is_finite() {
                    return Err(VuxError::NonFiniteInput);
                }
                sh_buf.extend_from_slice(&(c as f32).to_le_bytes());
            }
        }
    }

    let mut bin_buf = Vec::new();
    let mut views_json = Vec::new();
    let mut accessors_json = Vec::new();

    let mut push_attr = |data: &[u8], acc_type: &str, min_max: Option<([f32; 3], [f32; 3])>| -> usize {
        let idx = accessors_json.len();
        let byte_offset = bin_buf.len();
        let byte_len = data.len();
        bin_buf.extend_from_slice(data);
        while bin_buf.len() % 4 != 0 {
            bin_buf.push(0);
        }
        views_json.push(format!(
            r#"{{"buffer":0,"byteOffset":{byte_offset},"byteLength":{byte_len}}}"#
        ));
        let mm_str = if let Some((mn, mx)) = min_max {
            format!(
                r#","min":[{},{},{}],"max":[{},{},{}]"#,
                fmt_f32(mn[0]),
                fmt_f32(mn[1]),
                fmt_f32(mn[2]),
                fmt_f32(mx[0]),
                fmt_f32(mx[1]),
                fmt_f32(mx[2])
            )
        } else {
            String::new()
        };
        accessors_json.push(format!(
            r#"{{"bufferView":{idx},"componentType":{COMP_FLOAT},"count":{n},"type":"{acc_type}"{mm_str}}}"#
        ));
        idx
    };

    let i_pos = push_attr(&pos_buf, "VEC3", Some((pos_min, pos_max)));
    let i_rot = push_attr(&rot_buf, "VEC4", None);
    let i_scale = push_attr(&scale_buf, "VEC3", None);
    let i_op = push_attr(&op_buf, "SCALAR", None);
    let i_sh0 = push_attr(&sh0_buf, "VEC3", None);

    let mut attr_entries = vec![
        format!(r#""POSITION":{i_pos}"#),
        format!(r#""KHR_gaussian_splatting:ROTATION":{i_rot}"#),
        format!(r#""KHR_gaussian_splatting:SCALE":{i_scale}"#),
        format!(r#""KHR_gaussian_splatting:OPACITY":{i_op}"#),
        format!(r#""KHR_gaussian_splatting:SH_DEGREE_0_COEF_0":{i_sh0}"#),
    ];

    let mut ac_cursor = 0usize;
    if cloud.sh_degree >= 1 {
        for m in 0..3 {
            let idx = push_attr(&sh_ac_bufs[ac_cursor], "VEC3", None);
            attr_entries.push(format!(r#""KHR_gaussian_splatting:SH_DEGREE_1_COEF_{m}":{idx}"#));
            ac_cursor += 1;
        }
    }
    if cloud.sh_degree >= 2 {
        for m in 0..5 {
            let idx = push_attr(&sh_ac_bufs[ac_cursor], "VEC3", None);
            attr_entries.push(format!(r#""KHR_gaussian_splatting:SH_DEGREE_2_COEF_{m}":{idx}"#));
            ac_cursor += 1;
        }
    }
    if cloud.sh_degree >= 3 {
        for m in 0..7 {
            let idx = push_attr(&sh_ac_bufs[ac_cursor], "VEC3", None);
            attr_entries.push(format!(r#""KHR_gaussian_splatting:SH_DEGREE_3_COEF_{m}":{idx}"#));
            ac_cursor += 1;
        }
    }

    let bin_byte_len = bin_buf.len();
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"VectorUXFramework vux-splat"}},"extensionsUsed":["KHR_gaussian_splatting"],"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"mode":0,"attributes":{{{}}},"extensions":{{"KHR_gaussian_splatting":{{"kernel":"ellipse","colorSpace":"srgb_rec709_display","projection":"perspective","sortingMethod":"cameraDistance"}}}}}}]}}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{bin_byte_len}}}]}}"#,
        attr_entries.join(","),
        accessors_json.join(","),
        views_json.join(","),
    );

    let mut json_bytes = json.into_bytes();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin_buf.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&GLB_MAGIC.to_le_bytes());
    glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());

    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    glb.extend_from_slice(&json_bytes);

    glb.extend_from_slice(&(bin_buf.len() as u32).to_le_bytes());
    glb.extend_from_slice(&CHUNK_BIN.to_le_bytes());
    glb.extend_from_slice(&bin_buf);

    Ok(glb)
}

fn fmt_f32(v: f32) -> String {
    if v == 0.0 {
        "0.0".to_string()
    } else {
        format!("{v}")
    }
}

// ============================================================================
// glTF Accessor Reader
// ============================================================================

struct AccessorRef<'a> {
    slice: &'a [u8],
    stride: usize,
    count: usize,
    component_type: u32,
    components: usize,
    normalized: bool,
}

impl<'a> AccessorRef<'a> {
    fn parse(
        accessors: &[JsonValue],
        buffer_views: &[JsonValue],
        bin: &'a [u8],
        acc_idx: usize,
        expected_type: &str,
        allowed_components: &[u32],
    ) -> Result<Self, VuxError> {
        Self::parse_any_vec(
            accessors,
            buffer_views,
            bin,
            acc_idx,
            &[expected_type],
            allowed_components,
        )
    }

    fn parse_any_vec(
        accessors: &[JsonValue],
        buffer_views: &[JsonValue],
        bin: &'a [u8],
        acc_idx: usize,
        expected_types: &[&str],
        allowed_components: &[u32],
    ) -> Result<Self, VuxError> {
        let acc = accessors.get(acc_idx).ok_or(VuxError::CorruptStream)?;
        let bv_idx = acc
            .get_obj("bufferView")
            .and_then(|v| v.as_usize())
            .ok_or(VuxError::InvalidFormat)?;
        let acc_off = acc
            .get_obj("byteOffset")
            .and_then(|v| v.as_usize())
            .unwrap_or(0);
        let comp_type = acc
            .get_obj("componentType")
            .and_then(|v| v.as_usize())
            .ok_or(VuxError::InvalidFormat)? as u32;
        if !allowed_components.contains(&comp_type) {
            return Err(VuxError::InvalidFormat);
        }
        let count = acc
            .get_obj("count")
            .and_then(|v| v.as_usize())
            .ok_or(VuxError::InvalidFormat)?;
        let ty_str = acc
            .get_obj("type")
            .and_then(|v| v.as_str())
            .ok_or(VuxError::InvalidFormat)?;
        if !expected_types.contains(&ty_str) {
            return Err(VuxError::InvalidFormat);
        }
        let components = match ty_str {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return Err(VuxError::InvalidFormat),
        };
        let comp_bytes = match comp_type {
            COMP_UNSIGNED_BYTE => 1,
            COMP_UNSIGNED_SHORT => 2,
            COMP_FLOAT => 4,
            _ => return Err(VuxError::InvalidFormat),
        };
        let elem_bytes = components * comp_bytes;
        let normalized = acc
            .get_obj("normalized")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let bv = buffer_views.get(bv_idx).ok_or(VuxError::CorruptStream)?;
        let buf_idx = bv.get_obj("buffer").and_then(|v| v.as_usize()).unwrap_or(0);
        if buf_idx != 0 {
            return Err(VuxError::InvalidFormat);
        }
        let bv_off = bv
            .get_obj("byteOffset")
            .and_then(|v| v.as_usize())
            .unwrap_or(0);
        let bv_len = bv
            .get_obj("byteLength")
            .and_then(|v| v.as_usize())
            .ok_or(VuxError::InvalidFormat)?;
        let stride = bv
            .get_obj("byteStride")
            .and_then(|v| v.as_usize())
            .unwrap_or(elem_bytes);
        if stride < elem_bytes {
            return Err(VuxError::CorruptStream);
        }

        let bv_end = bv_off.checked_add(bv_len).ok_or(VuxError::CorruptStream)?;
        if bv_end > bin.len() {
            return Err(VuxError::CorruptStream);
        }
        let bv_slice = &bin[bv_off..bv_end];

        if count > 0 {
            let last_end = acc_off
                .checked_add((count - 1).checked_mul(stride).ok_or(VuxError::CorruptStream)?)
                .and_then(|v| v.checked_add(elem_bytes))
                .ok_or(VuxError::CorruptStream)?;
            if last_end > bv_slice.len() {
                return Err(VuxError::CorruptStream);
            }
        } else if acc_off > bv_slice.len() {
            return Err(VuxError::CorruptStream);
        }

        Ok(Self {
            slice: &bv_slice[acc_off..],
            stride,
            count,
            component_type: comp_type,
            components,
            normalized,
        })
    }

    #[inline]
    fn read_comp(&self, idx: usize, comp: usize) -> Result<f64, VuxError> {
        let comp_bytes = match self.component_type {
            COMP_UNSIGNED_BYTE => 1,
            COMP_UNSIGNED_SHORT => 2,
            COMP_FLOAT => 4,
            _ => return Err(VuxError::InvalidFormat),
        };
        let off = idx * self.stride + comp * comp_bytes;
        let v = match self.component_type {
            COMP_FLOAT => f32::from_le_bytes([
                self.slice[off],
                self.slice[off + 1],
                self.slice[off + 2],
                self.slice[off + 3],
            ]) as f64,
            COMP_UNSIGNED_BYTE => {
                let raw = self.slice[off] as f64;
                if self.normalized { raw / 255.0 } else { raw }
            }
            COMP_UNSIGNED_SHORT => {
                let raw = u16::from_le_bytes([self.slice[off], self.slice[off + 1]]) as f64;
                if self.normalized { raw / 65_535.0 } else { raw }
            }
            _ => return Err(VuxError::InvalidFormat),
        };
        if !v.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        Ok(v)
    }

    fn read_scalar_f64(&self, idx: usize) -> Result<f64, VuxError> {
        self.read_comp(idx, 0)
    }

    fn read_vec3_f64(&self, idx: usize) -> Result<[f64; 3], VuxError> {
        Ok([
            self.read_comp(idx, 0)?,
            self.read_comp(idx, 1)?,
            self.read_comp(idx, 2)?,
        ])
    }

    fn read_vec4_f64(&self, idx: usize) -> Result<[f64; 4], VuxError> {
        Ok([
            self.read_comp(idx, 0)?,
            self.read_comp(idx, 1)?,
            self.read_comp(idx, 2)?,
            self.read_comp(idx, 3)?,
        ])
    }

    fn read_vec3_normalized_f64(&self, idx: usize) -> Result<[f64; 3], VuxError> {
        let mut out = self.read_vec3_f64(idx)?;
        if !self.normalized && self.component_type == COMP_UNSIGNED_BYTE {
            for v in &mut out {
                *v /= 255.0;
            }
        } else if !self.normalized && self.component_type == COMP_UNSIGNED_SHORT {
            for v in &mut out {
                *v /= 65_535.0;
            }
        }
        let _ = self.components;
        Ok(out)
    }
}

// ============================================================================
// Clean-Room Depth-Bounded JSON Parser
// ============================================================================

#[derive(Debug, Clone)]
enum JsonValue {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonValue>),
    Obj(Vec<(String, JsonValue)>),
}

impl JsonValue {
    fn get_obj(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        match self {
            Self::Num(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
                if *n <= (usize::MAX as f64) {
                    Some(*n as usize)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn parse_json(src: &str) -> Result<JsonValue, VuxError> {
    let mut p = JsonParser {
        bytes: src.as_bytes(),
        pos: 0,
    };
    let val = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(VuxError::ParseFailure);
    }
    Ok(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, VuxError> {
        if depth > 64 {
            return Err(VuxError::MaxNestingExceeded { limit: 64 });
        }
        let b = self.peek().ok_or(VuxError::ParseFailure)?;
        match b {
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b'"' => Ok(JsonValue::Str(self.parse_string()?)),
            b't' => {
                self.expect_bytes(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_bytes(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            b'n' => {
                self.expect_bytes(b"null")?;
                Ok(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(VuxError::ParseFailure),
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) -> Result<(), VuxError> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(VuxError::ParseFailure)
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, VuxError> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Obj(entries));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err(VuxError::ParseFailure);
            }
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                return Err(VuxError::ParseFailure);
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            entries.push((key, val));
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(VuxError::ParseFailure),
            }
        }
        Ok(JsonValue::Obj(entries))
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, VuxError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Arr(items));
        }
        loop {
            let val = self.parse_value(depth)?;
            items.push(val);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(VuxError::ParseFailure),
            }
        }
        Ok(JsonValue::Arr(items))
    }

    fn parse_string(&mut self) -> Result<String, VuxError> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(VuxError::ParseFailure);
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                if self.pos >= self.bytes.len() {
                    return Err(VuxError::ParseFailure);
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0C'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err(VuxError::ParseFailure);
                        }
                        let hex = core::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| VuxError::ParseFailure)?;
                        let cp = u16::from_str_radix(hex, 16).map_err(|_| VuxError::ParseFailure)?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(cp as u32) {
                            out.push(ch);
                        } else {
                            return Err(VuxError::ParseFailure);
                        }
                    }
                    _ => return Err(VuxError::ParseFailure),
                }
            } else if b < 0x20 {
                return Err(VuxError::ParseFailure);
            } else {
                // Decode UTF-8 sequence starting at b
                let start = self.pos - 1;
                while self.pos < self.bytes.len() && (self.bytes[self.pos] & 0xC0) == 0x80 {
                    self.pos += 1;
                }
                let s = core::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| VuxError::ParseFailure)?;
                out.push_str(s);
            }
        }
        Err(VuxError::ParseFailure)
    }

    fn parse_number(&mut self) -> Result<JsonValue, VuxError> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        let num_str =
            core::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| VuxError::ParseFailure)?;
        let val: f64 = num_str.parse().map_err(|_| VuxError::ParseFailure)?;
        if !val.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        Ok(JsonValue::Num(val))
    }
}
