//! Clean-Room 3DGS `.ply` Parser (ASCII + Binary Little/Big-Endian) and Binary LE Writer.
//!
//! Implements the standard 3D Gaussian Splatting `.ply` vertex schema (Kerbl et al., 2023):
//! - `x, y, z`, optional `nx, ny, nz`
//! - `f_dc_0..2` (SH degree-0 DC color, converted via `0.5 + SH_C0 * f_dc` to `OklchColor`)
//!   with `red/green/blue` fallback
//! - `f_rest_0..44` (channel-major AC SH coefficients for degrees 1..3)
//! - `opacity` (logit -> `sigmoid(o)`)
//! - `scale_0..2` (log-scale -> `exp(s)`)
//! - `rot_0..3` (quaternion `[w, x, y, z]`, normalized & validated)

use vux_bsp::DecodeBudget;
use vux_math::det_f64::{exp_f64, ln_f64};
use vux_math::{GaussianSplat3D, LinearRgb, Vec3, VuxError};

use crate::{
    CoordSystem, SH_C0, SplatCloud, linear_rgb_to_oklch, oklch_to_linear_rgb,
    sh_ac_floats_per_splat, sh_basis_count,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlyFormat {
    Ascii,
    BinaryLe,
    BinaryBe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlyType {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl PlyType {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "char" | "int8" => Some(Self::I8),
            "uchar" | "uint8" => Some(Self::U8),
            "short" | "int16" => Some(Self::I16),
            "ushort" | "uint16" => Some(Self::U16),
            "int" | "int32" => Some(Self::I32),
            "uint" | "uint32" => Some(Self::U32),
            "float" | "float32" => Some(Self::F32),
            "double" | "float64" => Some(Self::F64),
            _ => None,
        }
    }

    const fn byte_size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    fn read_binary_f64(self, bytes: &[u8], be: bool) -> f64 {
        match self {
            Self::I8 => (bytes[0] as i8) as f64,
            Self::U8 => bytes[0] as f64,
            Self::I16 => {
                let b = [bytes[0], bytes[1]];
                (if be { i16::from_be_bytes(b) } else { i16::from_le_bytes(b) }) as f64
            }
            Self::U16 => {
                let b = [bytes[0], bytes[1]];
                (if be { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) }) as f64
            }
            Self::I32 => {
                let b = [bytes[0], bytes[1], bytes[2], bytes[3]];
                (if be { i32::from_be_bytes(b) } else { i32::from_le_bytes(b) }) as f64
            }
            Self::U32 => {
                let b = [bytes[0], bytes[1], bytes[2], bytes[3]];
                (if be { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }) as f64
            }
            Self::F32 => {
                let b = [bytes[0], bytes[1], bytes[2], bytes[3]];
                (if be { f32::from_be_bytes(b) } else { f32::from_le_bytes(b) }) as f64
            }
            Self::F64 => {
                let b = [
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                ];
                if be { f64::from_be_bytes(b) } else { f64::from_le_bytes(b) }
            }
        }
    }
}

struct PlyProperty {
    name: String,
    ty: PlyType,
    offset: usize,
}

struct PlyElement {
    name: String,
    count: usize,
    stride: usize,
    props: Vec<PlyProperty>,
}

/// Parses a `.ply` Gaussian splat file (ASCII, binary LE, or binary BE) enforcing `DecodeBudget`.
pub fn parse_ply(bytes: &[u8], budget: DecodeBudget) -> Result<SplatCloud, VuxError> {
    let (format, elements, body_offset) = parse_ply_header(bytes)?;

    let vertex_idx = elements
        .iter()
        .position(|e| e.name == "vertex")
        .ok_or(VuxError::InvalidFormat)?;
    let vertex_elem = &elements[vertex_idx];
    let n = vertex_elem.count;

    if n > budget.max_records {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: n,
        });
    }

    // Map required and optional vertex property indices.
    let find_prop = |name: &str| -> Option<usize> {
        vertex_elem.props.iter().position(|p| p.name == name)
    };

    let ix = find_prop("x").ok_or(VuxError::InvalidFormat)?;
    let iy = find_prop("y").ok_or(VuxError::InvalidFormat)?;
    let iz = find_prop("z").ok_or(VuxError::InvalidFormat)?;
    let is0 = find_prop("scale_0").ok_or(VuxError::InvalidFormat)?;
    let is1 = find_prop("scale_1").ok_or(VuxError::InvalidFormat)?;
    let is2 = find_prop("scale_2").ok_or(VuxError::InvalidFormat)?;
    let ir0 = find_prop("rot_0").ok_or(VuxError::InvalidFormat)?;
    let ir1 = find_prop("rot_1").ok_or(VuxError::InvalidFormat)?;
    let ir2 = find_prop("rot_2").ok_or(VuxError::InvalidFormat)?;
    let ir3 = find_prop("rot_3").ok_or(VuxError::InvalidFormat)?;
    let iop = find_prop("opacity").ok_or(VuxError::InvalidFormat)?;

    let dc_props = match (
        find_prop("f_dc_0"),
        find_prop("f_dc_1"),
        find_prop("f_dc_2"),
    ) {
        (Some(a), Some(b), Some(c)) => Ok((a, b, c, false)),
        _ => match (find_prop("red"), find_prop("green"), find_prop("blue")) {
            (Some(a), Some(b), Some(c)) => Ok((a, b, c, true)),
            _ => Err(VuxError::InvalidFormat),
        },
    }?;

    // Collect contiguous `f_rest_0 .. f_rest_{k-1}` properties.
    let mut f_rest_indices = Vec::new();
    for k in 0..45usize {
        let pname = format!("f_rest_{k}");
        if let Some(idx) = find_prop(&pname) {
            f_rest_indices.push(idx);
        } else {
            break;
        }
    }
    let sh_degree: u8 = match f_rest_indices.len() {
        0 => 0,
        9 => 1,
        24 => 2,
        45 => 3,
        _ => return Err(VuxError::InvalidFormat),
    };
    let basis_k = sh_basis_count(sh_degree);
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

    match format {
        PlyFormat::BinaryLe | PlyFormat::BinaryBe => {
            let be = format == PlyFormat::BinaryBe;
            let mut offset = body_offset;
            for (ei, elem) in elements.iter().enumerate() {
                let elem_bytes = elem
                    .count
                    .checked_mul(elem.stride)
                    .ok_or(VuxError::CorruptStream)?;
                let end = offset
                    .checked_add(elem_bytes)
                    .ok_or(VuxError::CorruptStream)?;
                if end > bytes.len() {
                    return Err(VuxError::CorruptStream);
                }
                if ei == vertex_idx {
                    let props = &elem.props;
                    let mut row_vals = vec![0.0f64; props.len()];
                    for v in 0..elem.count {
                        let rec = &bytes[offset + v * elem.stride..offset + (v + 1) * elem.stride];
                        for (pi, p) in props.iter().enumerate() {
                            row_vals[pi] = p.ty.read_binary_f64(&rec[p.offset..], be);
                        }
                        push_ply_vertex(
                            &row_vals,
                            props,
                            (ix, iy, iz),
                            (is0, is1, is2),
                            (ir0, ir1, ir2, ir3),
                            iop,
                            dc_props,
                            &f_rest_indices,
                            sh_degree,
                            basis_k,
                            &mut splats,
                            &mut sh_coeffs,
                        )?;
                    }
                    break;
                }
                offset = end;
            }
        }
        PlyFormat::Ascii => {
            let text = core::str::from_utf8(&bytes[body_offset..]).map_err(|_| VuxError::ParseFailure)?;
            let mut lines = text.lines();
            for (ei, elem) in elements.iter().enumerate() {
                if ei != vertex_idx {
                    for _ in 0..elem.count {
                        if lines.next().is_none() {
                            return Err(VuxError::CorruptStream);
                        }
                    }
                    continue;
                }
                let props = &elem.props;
                let mut row_vals = vec![0.0f64; props.len()];
                for _ in 0..elem.count {
                    let line = loop {
                        let Some(l) = lines.next() else {
                            return Err(VuxError::CorruptStream);
                        };
                        let trimmed = l.trim();
                        if !trimmed.is_empty() {
                            break trimmed;
                        }
                    };
                    let mut tok_count = 0usize;
                    for tok in line.split_ascii_whitespace() {
                        if tok_count >= props.len() {
                            return Err(VuxError::ParseFailure);
                        }
                        let v: f64 = tok.parse().map_err(|_| VuxError::ParseFailure)?;
                        row_vals[tok_count] = v;
                        tok_count += 1;
                    }
                    if tok_count != props.len() {
                        return Err(VuxError::CorruptStream);
                    }
                    push_ply_vertex(
                        &row_vals,
                        props,
                        (ix, iy, iz),
                        (is0, is1, is2),
                        (ir0, ir1, ir2, ir3),
                        iop,
                        dc_props,
                        &f_rest_indices,
                        sh_degree,
                        basis_k,
                        &mut splats,
                        &mut sh_coeffs,
                    )?;
                }
                break;
            }
        }
    }

    SplatCloud::new(splats, sh_coeffs, sh_degree, CoordSystem::Rub)
}

#[allow(clippy::too_many_arguments)]
fn push_ply_vertex(
    row: &[f64],
    props: &[PlyProperty],
    pos_idx: (usize, usize, usize),
    scale_idx: (usize, usize, usize),
    rot_idx: (usize, usize, usize, usize),
    op_idx: usize,
    dc_props: (usize, usize, usize, bool),
    f_rest_indices: &[usize],
    sh_degree: u8,
    basis_k: usize,
    splats: &mut Vec<GaussianSplat3D>,
    sh_coeffs: &mut Vec<f64>,
) -> Result<(), VuxError> {
    let center = Vec3::new(row[pos_idx.0], row[pos_idx.1], row[pos_idx.2]).require_finite()?;

    let s0 = safe_exp_scale(row[scale_idx.0])?;
    let s1 = safe_exp_scale(row[scale_idx.1])?;
    let s2 = safe_exp_scale(row[scale_idx.2])?;
    let scale = Vec3::new(s0, s1, s2);

    let rot = [
        row[rot_idx.0],
        row[rot_idx.1],
        row[rot_idx.2],
        row[rot_idx.3],
    ];
    let opacity = safe_sigmoid(row[op_idx])?;

    let (dc0, dc1, dc2, is_rgb) = dc_props;
    let rgb = if is_rgb {
        let scale_c = |idx: usize, v: f64| -> Result<f64, VuxError> {
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            match props[idx].ty {
                PlyType::U8 => Ok((v / 255.0).clamp(0.0, 1.0)),
                _ => Ok(v.clamp(0.0, 1.0)),
            }
        };
        LinearRgb::new(
            scale_c(dc0, row[dc0])?,
            scale_c(dc1, row[dc1])?,
            scale_c(dc2, row[dc2])?,
        )
    } else {
        let r0 = row[dc0];
        let g0 = row[dc1];
        let b0 = row[dc2];
        if !r0.is_finite() || !g0.is_finite() || !b0.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        LinearRgb::new(
            (0.5 + SH_C0 * r0).clamp(0.0, 1.0),
            (0.5 + SH_C0 * g0).clamp(0.0, 1.0),
            (0.5 + SH_C0 * b0).clamp(0.0, 1.0),
        )
    };
    let color = linear_rgb_to_oklch(rgb, 1.0)?;

    let splat = GaussianSplat3D::new_normalized(
        center,
        scale,
        rot,
        opacity,
        color,
        sh_coeffs.len() as u32,
        sh_degree,
        0,
    )?;
    splats.push(splat);

    // Transpose channel-major `.ply` `f_rest` -> interleaved `[r_k, g_k, b_k]`.
    for k in 0..basis_k {
        let vr = row[f_rest_indices[k]];
        let vg = row[f_rest_indices[basis_k + k]];
        let vb = row[f_rest_indices[2 * basis_k + k]];
        if !vr.is_finite() || !vg.is_finite() || !vb.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        sh_coeffs.push(vr);
        sh_coeffs.push(vg);
        sh_coeffs.push(vb);
    }

    Ok(())
}

/// Serializes a `SplatCloud` into standard 3DGS binary little-endian `.ply` format.
pub fn write_ply_binary(cloud: &SplatCloud) -> Result<Vec<u8>, VuxError> {
    if cloud.sh_degree > 3 {
        return Err(VuxError::InvalidDimension);
    }
    let ac_per_splat = sh_ac_floats_per_splat(cloud.sh_degree);
    let basis_k = sh_basis_count(cloud.sh_degree);
    if cloud.sh_coeffs.len() != cloud.splats.len() * ac_per_splat {
        return Err(VuxError::InvalidDimension);
    }

    let mut hdr = String::with_capacity(1024);
    hdr.push_str("ply\nformat binary_little_endian 1.0\n");
    hdr.push_str(&format!("element vertex {}\n", cloud.splats.len()));
    for name in [
        "x", "y", "z", "nx", "ny", "nz", "f_dc_0", "f_dc_1", "f_dc_2",
    ] {
        hdr.push_str(&format!("property float {name}\n"));
    }
    for k in 0..(basis_k * 3) {
        hdr.push_str(&format!("property float f_rest_{k}\n"));
    }
    for name in [
        "opacity", "scale_0", "scale_1", "scale_2", "rot_0", "rot_1", "rot_2", "rot_3",
    ] {
        hdr.push_str(&format!("property float {name}\n"));
    }
    hdr.push_str("end_header\n");

    let floats_per_vertex = 17 + basis_k * 3;
    let mut out = Vec::with_capacity(hdr.len() + cloud.splats.len() * floats_per_vertex * 4);
    out.extend_from_slice(hdr.as_bytes());

    let write_f32 = |buf: &mut Vec<u8>, v: f64| -> Result<(), VuxError> {
        if !v.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        buf.extend_from_slice(&(v as f32).to_le_bytes());
        Ok(())
    };

    for (idx, s) in cloud.splats.iter().enumerate() {
        s.center.require_finite()?;
        s.scale.require_finite()?;
        if s.scale.x <= 0.0 || s.scale.y <= 0.0 || s.scale.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if !s.opacity.is_finite() || !(0.0..=1.0).contains(&s.opacity) {
            return Err(VuxError::InvalidDimension);
        }
        let rgb = oklch_to_linear_rgb(s.color)?;
        let f_dc_0 = (rgb.r - 0.5) / SH_C0;
        let f_dc_1 = (rgb.g - 0.5) / SH_C0;
        let f_dc_2 = (rgb.b - 0.5) / SH_C0;

        write_f32(&mut out, s.center.x)?;
        write_f32(&mut out, s.center.y)?;
        write_f32(&mut out, s.center.z)?;
        write_f32(&mut out, 0.0)?;
        write_f32(&mut out, 0.0)?;
        write_f32(&mut out, 0.0)?;
        write_f32(&mut out, f_dc_0)?;
        write_f32(&mut out, f_dc_1)?;
        write_f32(&mut out, f_dc_2)?;

        let base_sh = idx * ac_per_splat;
        // Write channel-major `f_rest` (R_0..R_{K-1}, G_0..G_{K-1}, B_0..B_{K-1}).
        for ch in 0..3 {
            for k in 0..basis_k {
                write_f32(&mut out, cloud.sh_coeffs[base_sh + k * 3 + ch])?;
            }
        }

        let op_clamped = s.opacity.clamp(1.0e-8, 1.0 - 1.0e-8);
        let logit = ln_f64(op_clamped / (1.0 - op_clamped));
        write_f32(&mut out, logit)?;
        write_f32(&mut out, ln_f64(s.scale.x))?;
        write_f32(&mut out, ln_f64(s.scale.y))?;
        write_f32(&mut out, ln_f64(s.scale.z))?;
        write_f32(&mut out, s.rot_quat[0])?;
        write_f32(&mut out, s.rot_quat[1])?;
        write_f32(&mut out, s.rot_quat[2])?;
        write_f32(&mut out, s.rot_quat[3])?;
    }

    Ok(out)
}

fn parse_ply_header(bytes: &[u8]) -> Result<(PlyFormat, Vec<PlyElement>, usize), VuxError> {
    let mut pos = 0usize;
    let mut lines = Vec::new();
    let mut found_end = false;

    while pos < bytes.len() {
        let start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' {
            pos += 1;
        }
        if pos >= bytes.len() {
            return Err(VuxError::InvalidFormat);
        }
        let line_bytes = &bytes[start..pos];
        pos += 1; // consume '\n'
        let line = core::str::from_utf8(line_bytes)
            .map_err(|_| VuxError::ParseFailure)?
            .trim_end_matches('\r')
            .trim();
        if line == "end_header" {
            found_end = true;
            break;
        }
        lines.push(line);
    }

    if !found_end || lines.first().copied() != Some("ply") {
        return Err(VuxError::InvalidFormat);
    }

    let mut format: Option<PlyFormat> = None;
    let mut elements: Vec<PlyElement> = Vec::new();

    for &line in lines.iter().skip(1) {
        if line.is_empty() || line.starts_with("comment") || line.starts_with("obj_info") {
            continue;
        }
        let parts: Vec<&str> = line.split_ascii_whitespace().collect();
        match parts.as_slice() {
            ["format", fmt, "1.0"] => {
                format = match *fmt {
                    "ascii" => Some(PlyFormat::Ascii),
                    "binary_little_endian" => Some(PlyFormat::BinaryLe),
                    "binary_big_endian" => Some(PlyFormat::BinaryBe),
                    _ => return Err(VuxError::InvalidFormat),
                };
            }
            ["element", name, count_str] => {
                let count: usize = count_str.parse().map_err(|_| VuxError::ParseFailure)?;
                elements.push(PlyElement {
                    name: (*name).to_string(),
                    count,
                    stride: 0,
                    props: Vec::new(),
                });
            }
            ["property", "list", ..] => return Err(VuxError::InvalidFormat),
            ["property", ty_str, prop_name] => {
                let elem = elements.last_mut().ok_or(VuxError::InvalidFormat)?;
                let ty = PlyType::from_str(ty_str).ok_or(VuxError::InvalidFormat)?;
                let offset = elem.stride;
                elem.stride = elem
                    .stride
                    .checked_add(ty.byte_size())
                    .ok_or(VuxError::CorruptStream)?;
                elem.props.push(PlyProperty {
                    name: (*prop_name).to_string(),
                    ty,
                    offset,
                });
            }
            _ => return Err(VuxError::ParseFailure),
        }
    }

    let fmt = format.ok_or(VuxError::InvalidFormat)?;
    Ok((fmt, elements, pos))
}

#[inline]
fn safe_exp_scale(log_s: f64) -> Result<f64, VuxError> {
    if !log_s.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    if log_s > 300.0 {
        return Err(VuxError::DomainOverflow);
    }
    let s = exp_f64(log_s);
    if !s.is_finite() || s <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    Ok(s)
}

#[inline]
fn safe_sigmoid(logit: f64) -> Result<f64, VuxError> {
    if !logit.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    if logit >= 40.0 {
        Ok(1.0)
    } else if logit <= -40.0 {
        Ok(0.0)
    } else {
        Ok((1.0 / (1.0 + exp_f64(-logit))).clamp(0.0, 1.0))
    }
}
