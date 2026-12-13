//! `.vuxs` (`"VUXS\x01\x00"`) Spatial Gaussian Splat Container (`#![no_std]` + `alloc`).
//!
//! Embeds a compressed 3D `VUXB` oblique spatial tree over 16-bit quantized splat centers,
//! internal-node multi-scale Gaussian LOD summaries, and leaf-ordered 16-byte splat records
//! (`<= 18 B/splat` amortized at 16-bit spatial quantization), preserving `O(h)` zero-full-decode
//! `query_frustum`, `query_knn`, and `decode_lod`.

use alloc::vec;
use alloc::vec::Vec;

use vux_math::det_f64::{
    TAU, abs_f64, atan2_f64, exp_f64, fmod_f64, ln_f64, require_finite, round_ties_even_f64,
    sqrt_f64, tan_f64, PI,
};
use vux_math::{Camera3D, GaussianSplat3D, OklchColor, Vec3, Viewport, VuxError, crc32_ieee};

use crate::vuxb::{DecodeBudget, VuxbView, encode_vuxb_spatial_for_vuxs};

/// Canonical 6-byte magic + v1.0 version prefix (`"VUXS\x01\x00"`).
pub const VUXS_MAGIC_VERSION: [u8; 6] = [b'V', b'U', b'X', b'S', 0x01, 0x00];

/// Fixed `.vuxs` v1.0 header length in bytes.
pub const VUXS_HEADER_BYTES: usize = 76;

/// Packed quantized splat record size in bytes (16 bytes = 128 bits).
pub const VUXS_SPLAT_BYTES: usize = 16;

/// Decoded `.vuxs` header metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VuxsHeader {
    pub flags: u16,
    pub splat_count: u32,
    pub lod_count: u32,
    pub vuxb_byte_len: u32,
    pub sh_degree: u8,
    pub pos_min: [f32; 3],
    pub pos_max: [f32; 3],
    pub log_scale_min: [f32; 3],
    pub log_scale_max: [f32; 3],
}

/// Validated zero-copy-friendly view over a `.vuxs` v1.0 spatial splat container.
#[derive(Debug, Clone)]
pub struct VuxsView<'a> {
    bytes: &'a [u8],
    header: VuxsHeader,
    vuxb_slice: &'a [u8],
    lod_slice: &'a [u8],
    splats_slice: &'a [u8],
    leaf_offsets: Vec<u32>,
}

/// Encodes a slice of `GaussianSplat3D` into `.vuxs` v1.0 (`<= 18 B/splat` at 16-bit quantization).
pub fn encode_vuxs(splats: &[GaussianSplat3D]) -> Result<Vec<u8>, VuxError> {
    let n = splats.len();
    if n > u32::MAX as usize {
        return Err(VuxError::ResourceLimitExceeded {
            limit: u32::MAX as usize,
            requested: n,
        });
    }

    if n == 0 {
        let mut out = vec![0u8; VUXS_HEADER_BYTES];
        out[0..6].copy_from_slice(&VUXS_MAGIC_VERSION);
        out[6..8].copy_from_slice(&1u16.to_le_bytes());
        let hcrc = crc32_ieee(&out[0..72]);
        out[72..76].copy_from_slice(&hcrc.to_le_bytes());
        let pcrc = crc32_ieee(&out);
        out.extend_from_slice(&pcrc.to_le_bytes());
        return Ok(out);
    }

    let mut pos_min = [f64::INFINITY; 3];
    let mut pos_max = [f64::NEG_INFINITY; 3];
    let mut ls_min = [f64::INFINITY; 3];
    let mut ls_max = [f64::NEG_INFINITY; 3];
    let mut max_sh_deg = 0u8;

    for s in splats {
        s.center.require_finite()?;
        s.scale.require_finite()?;
        if s.scale.x <= 0.0 || s.scale.y <= 0.0 || s.scale.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if !s.opacity.is_finite() || !(0.0..=1.0).contains(&s.opacity) {
            return Err(VuxError::InvalidDimension);
        }
        s.color.require_finite()?;
        if s.sh_degree > max_sh_deg {
            max_sh_deg = s.sh_degree;
        }
        let p = [s.center.x, s.center.y, s.center.z];
        let ls = [ln_f64(s.scale.x), ln_f64(s.scale.y), ln_f64(s.scale.z)];
        for j in 0..3 {
            if p[j] < pos_min[j] {
                pos_min[j] = p[j];
            }
            if p[j] > pos_max[j] {
                pos_max[j] = p[j];
            }
            if ls[j] < ls_min[j] {
                ls_min[j] = ls[j];
            }
            if ls[j] > ls_max[j] {
                ls_max[j] = ls[j];
            }
        }
    }

    // Snap bounds to exact f32 header representation so encode & decode share identical bounds.
    let mut pos_min_f32 = [0.0f32; 3];
    let mut pos_max_f32 = [0.0f32; 3];
    let mut ls_min_f32 = [0.0f32; 3];
    let mut ls_max_f32 = [0.0f32; 3];
    for j in 0..3 {
        let mn = pos_min[j] as f32;
        let mx = pos_max[j] as f32;
        pos_min_f32[j] = if (mn as f64) > pos_min[j] {
            f32_step_down(mn)
        } else {
            mn
        };
        pos_max_f32[j] = if (mx as f64) < pos_max[j] {
            f32_step_up(mx)
        } else {
            mx
        };
        if pos_max_f32[j] < pos_min_f32[j] {
            pos_max_f32[j] = pos_min_f32[j];
        }

        let lmn = ls_min[j] as f32;
        let lmx = ls_max[j] as f32;
        ls_min_f32[j] = if (lmn as f64) > ls_min[j] {
            f32_step_down(lmn)
        } else {
            lmn
        };
        ls_max_f32[j] = if (lmx as f64) < ls_max[j] {
            f32_step_up(lmx)
        } else {
            lmx
        };
        if ls_max_f32[j] < ls_min_f32[j] {
            ls_max_f32[j] = ls_min_f32[j];
        }
    }

    let pmin = [pos_min_f32[0] as f64, pos_min_f32[1] as f64, pos_min_f32[2] as f64];
    let pmax = [pos_max_f32[0] as f64, pos_max_f32[1] as f64, pos_max_f32[2] as f64];
    let lmin = [ls_min_f32[0] as f64, ls_min_f32[1] as f64, ls_min_f32[2] as f64];
    let lmax = [ls_max_f32[0] as f64, ls_max_f32[1] as f64, ls_max_f32[2] as f64];

    // Quantize positions to exact 16-bit coordinates FIRST so embedded VUXB AABBs/splits match 100%.
    let mut q_points_flat = Vec::with_capacity(n * 3);
    let mut pos_q_all = Vec::with_capacity(n);
    for s in splats {
        let qx = quantize_u16_range(s.center.x, pmin[0], pmax[0]);
        let qy = quantize_u16_range(s.center.y, pmin[1], pmax[1]);
        let qz = quantize_u16_range(s.center.z, pmin[2], pmax[2]);
        pos_q_all.push([qx, qy, qz]);
        q_points_flat.push(dequantize_u16_range(qx, pmin[0], pmax[0]));
        q_points_flat.push(dequantize_u16_range(qy, pmin[1], pmax[1]));
        q_points_flat.push(dequantize_u16_range(qz, pmin[2], pmax[2]));
    }

    let min_leaf = if n >= 256 {
        (n / 20).clamp(48, 64)
    } else {
        16
    };
    let (vuxb_bytes, leaf_groups, internal_groups) =
        encode_vuxb_spatial_for_vuxs(&q_points_flat, n, min_leaf)?;

    let lod_count = internal_groups.len();
    let vuxb_len = u32::try_from(vuxb_bytes.len()).map_err(|_| VuxError::CorruptStream)?;
    let lod_u32 = u32::try_from(lod_count).map_err(|_| VuxError::CorruptStream)?;

    let total_bytes = VUXS_HEADER_BYTES + vuxb_bytes.len() + (lod_count + n) * VUXS_SPLAT_BYTES + 4;
    let mut out = Vec::with_capacity(total_bytes);
    out.resize(VUXS_HEADER_BYTES, 0);

    out[0..6].copy_from_slice(&VUXS_MAGIC_VERSION);
    out[6..8].copy_from_slice(&1u16.to_le_bytes()); // flags = 1 (16-bit quantization)
    out[8..12].copy_from_slice(&(n as u32).to_le_bytes());
    out[12..16].copy_from_slice(&lod_u32.to_le_bytes());
    out[16..20].copy_from_slice(&vuxb_len.to_le_bytes());
    out[20] = max_sh_deg;
    for j in 0..3 {
        out[24 + j * 4..28 + j * 4].copy_from_slice(&pos_min_f32[j].to_le_bytes());
        out[36 + j * 4..40 + j * 4].copy_from_slice(&pos_max_f32[j].to_le_bytes());
        out[48 + j * 4..52 + j * 4].copy_from_slice(&ls_min_f32[j].to_le_bytes());
        out[60 + j * 4..64 + j * 4].copy_from_slice(&ls_max_f32[j].to_le_bytes());
    }
    let hcrc = crc32_ieee(&out[0..72]);
    out[72..76].copy_from_slice(&hcrc.to_le_bytes());

    out.extend_from_slice(&vuxb_bytes);

    // Emit merged internal-node multi-scale Gaussian LOD summaries in exact VUXB pre-order.
    let mut rec = [0u8; VUXS_SPLAT_BYTES];
    for idxs in &internal_groups {
        let merged = merge_splat_group(splats, idxs);
        let pq = [
            quantize_u16_range(merged.center.x, pmin[0], pmax[0]),
            quantize_u16_range(merged.center.y, pmin[1], pmax[1]),
            quantize_u16_range(merged.center.z, pmin[2], pmax[2]),
        ];
        pack_splat_16(&merged, pq, lmin, lmax, &mut rec);
        out.extend_from_slice(&rec);
    }

    // Emit splat records in canonical VUXB leaf_id order (`leaf_id = 0..leaf_count`).
    for idxs in &leaf_groups {
        for &i in idxs {
            pack_splat_16(&splats[i], pos_q_all[i], lmin, lmax, &mut rec);
            out.extend_from_slice(&rec);
        }
    }

    let pcrc = crc32_ieee(&out);
    out.extend_from_slice(&pcrc.to_le_bytes());
    Ok(out)
}

impl<'a> VuxsView<'a> {
    /// Parses and validates a `.vuxs` container and its embedded `VUXB` spatial tree.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, VuxError> {
        if bytes.len() < VUXS_HEADER_BYTES + 4 {
            return Err(VuxError::InvalidFormat);
        }
        if bytes[0..6] != VUXS_MAGIC_VERSION {
            return Err(VuxError::InvalidFormat);
        }
        let header_crc = u32::from_le_bytes([bytes[72], bytes[73], bytes[74], bytes[75]]);
        if crc32_ieee(&bytes[0..72]) != header_crc {
            return Err(VuxError::ChecksumMismatch);
        }

        let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
        if (flags & !0x0001) != 0 {
            return Err(VuxError::UnsupportedFlags(flags));
        }
        let splat_count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let lod_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let vuxb_byte_len = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let sh_degree = bytes[20];
        if sh_degree > 3 {
            return Err(VuxError::CorruptStream);
        }

        let read_f32_3 = |off: usize| -> Result<[f32; 3], VuxError> {
            let mut out = [0.0f32; 3];
            for (j, slot) in out.iter_mut().enumerate() {
                let s = off + j * 4;
                let v = f32::from_le_bytes([bytes[s], bytes[s + 1], bytes[s + 2], bytes[s + 3]]);
                if !v.is_finite() {
                    return Err(VuxError::CorruptStream);
                }
                *slot = v;
            }
            Ok(out)
        };
        let pos_min = read_f32_3(24)?;
        let pos_max = read_f32_3(36)?;
        let log_scale_min = read_f32_3(48)?;
        let log_scale_max = read_f32_3(60)?;
        for j in 0..3 {
            if pos_max[j] < pos_min[j] || log_scale_max[j] < log_scale_min[j] {
                return Err(VuxError::CorruptStream);
            }
        }

        let vuxb_end = VUXS_HEADER_BYTES
            .checked_add(vuxb_byte_len as usize)
            .ok_or(VuxError::CorruptStream)?;
        let lod_bytes = (lod_count as usize)
            .checked_mul(VUXS_SPLAT_BYTES)
            .ok_or(VuxError::CorruptStream)?;
        let splat_bytes = (splat_count as usize)
            .checked_mul(VUXS_SPLAT_BYTES)
            .ok_or(VuxError::CorruptStream)?;
        let lod_end = vuxb_end
            .checked_add(lod_bytes)
            .ok_or(VuxError::CorruptStream)?;
        let splats_end = lod_end
            .checked_add(splat_bytes)
            .ok_or(VuxError::CorruptStream)?;
        let expected_eof = splats_end.checked_add(4).ok_or(VuxError::CorruptStream)?;
        if expected_eof != bytes.len() {
            return Err(VuxError::CorruptStream);
        }

        let payload_crc = u32::from_le_bytes([
            bytes[splats_end],
            bytes[splats_end + 1],
            bytes[splats_end + 2],
            bytes[splats_end + 3],
        ]);
        if crc32_ieee(&bytes[0..splats_end]) != payload_crc {
            return Err(VuxError::ChecksumMismatch);
        }

        let vuxb_slice = &bytes[VUXS_HEADER_BYTES..vuxb_end];
        let lod_slice = &bytes[vuxb_end..lod_end];
        let splats_slice = &bytes[lod_end..splats_end];

        let mut leaf_offsets = Vec::new();
        if splat_count > 0 {
            let vuxb_view = VuxbView::parse(vuxb_slice)?;
            if vuxb_view.header().dims != 3
                || vuxb_view.header().record_count != splat_count as u64
            {
                return Err(VuxError::CorruptStream);
            }
            let lc = vuxb_view.header().leaf_count as usize;
            let expected_internal = vuxb_view.header().node_count.saturating_sub(vuxb_view.header().leaf_count);
            if expected_internal != lod_count {
                return Err(VuxError::CorruptStream);
            }
            leaf_offsets = vec![u32::MAX; lc];
            let mut running = 0u32;
            let mut stack: Vec<&'a [u8]> = Vec::with_capacity(64);
            stack.push(vuxb_view.tree_bytes());
            while let Some(rem) = stack.pop() {
                if rem.is_empty() {
                    return Err(VuxError::CorruptStream);
                }
                let tag = rem[0];
                if tag == crate::vuxb::NODE_TAG_LEAF
                    || tag == crate::vuxb::NODE_TAG_INCOMPRESSIBLE_RAW
                {
                    let (lid, pcnt, _, _) = vuxb_view.parse_leaf_for_vuxs(rem)?;
                    let idx = lid as usize;
                    if idx >= lc || leaf_offsets[idx] != u32::MAX {
                        return Err(VuxError::CorruptStream);
                    }
                    leaf_offsets[idx] = running;
                    running = running.checked_add(pcnt).ok_or(VuxError::CorruptStream)?;
                } else {
                    let (hlen, rskip, _) = vuxb_view.parse_internal_for_vuxs(rem)?;
                    let after = &rem[hlen..];
                    stack.push(&after[rskip..]);
                    stack.push(&after[..rskip]);
                }
            }
            if running != splat_count {
                return Err(VuxError::CorruptStream);
            }
        } else if vuxb_byte_len != 0 || lod_count != 0 {
            return Err(VuxError::CorruptStream);
        }

        Ok(Self {
            bytes,
            header: VuxsHeader {
                flags,
                splat_count,
                lod_count,
                vuxb_byte_len,
                sh_degree,
                pos_min,
                pos_max,
                log_scale_min,
                log_scale_max,
            },
            vuxb_slice,
            lod_slice,
            splats_slice,
            leaf_offsets,
        })
    }

    #[inline]
    pub fn header(&self) -> &VuxsHeader {
        &self.header
    }

    #[inline]
    pub fn splat_count(&self) -> usize {
        self.header.splat_count as usize
    }

    #[inline]
    pub fn lod_count(&self) -> usize {
        self.header.lod_count as usize
    }

    #[inline]
    pub fn total_bytes(&self) -> usize {
        self.bytes.len()
    }

    fn decode_record_at(&self, slice: &[u8], idx: usize, cluster_id: u32) -> GaussianSplat3D {
        let off = idx * VUXS_SPLAT_BYTES;
        let pmin = [
            self.header.pos_min[0] as f64,
            self.header.pos_min[1] as f64,
            self.header.pos_min[2] as f64,
        ];
        let pmax = [
            self.header.pos_max[0] as f64,
            self.header.pos_max[1] as f64,
            self.header.pos_max[2] as f64,
        ];
        let lmin = [
            self.header.log_scale_min[0] as f64,
            self.header.log_scale_min[1] as f64,
            self.header.log_scale_min[2] as f64,
        ];
        let lmax = [
            self.header.log_scale_max[0] as f64,
            self.header.log_scale_max[1] as f64,
            self.header.log_scale_max[2] as f64,
        ];
        unpack_splat_16(
            &slice[off..off + VUXS_SPLAT_BYTES],
            pmin,
            pmax,
            lmin,
            lmax,
            cluster_id,
        )
    }

    /// Decodes all splats in leaf order, enforcing `DecodeBudget`.
    pub fn decode_all(&self, budget: &DecodeBudget) -> Result<Vec<GaussianSplat3D>, VuxError> {
        let n = self.splat_count();
        check_splat_budget(n, budget)?;
        let mut out = Vec::with_capacity(n);
        if n == 0 {
            return Ok(out);
        }
        let vuxb = VuxbView::parse(self.vuxb_slice)?;
        let mut stack: Vec<&'a [u8]> = Vec::with_capacity(64);
        stack.push(vuxb.tree_bytes());
        while let Some(rem) = stack.pop() {
            let tag = rem[0];
            if tag == crate::vuxb::NODE_TAG_LEAF || tag == crate::vuxb::NODE_TAG_INCOMPRESSIBLE_RAW {
                let (lid, cnt, _, _) = vuxb.parse_leaf_for_vuxs(rem)?;
                let base = self.leaf_offsets[lid as usize] as usize;
                for i in 0..(cnt as usize) {
                    out.push(self.decode_record_at(self.splats_slice, base + i, lid));
                }
            } else {
                let (hlen, rskip, _) = vuxb.parse_internal_for_vuxs(rem)?;
                let after = &rem[hlen..];
                stack.push(&after[rskip..]);
                stack.push(&after[..rskip]);
            }
        }
        Ok(out)
    }

    /// Multi-scale Gaussian LOD traversal emitting at most `max_splats` from the embedded `VUXB`
    /// hierarchy by greedily expanding the highest-count internal nodes first.
    pub fn decode_lod(
        &self,
        max_splats: usize,
        budget: &DecodeBudget,
    ) -> Result<Vec<GaussianSplat3D>, VuxError> {
        let n = self.splat_count();
        if n == 0 || max_splats == 0 {
            return Ok(Vec::new());
        }
        if max_splats >= n {
            return self.decode_all(budget);
        }
        check_splat_budget(max_splats, budget)?;

        let vuxb = VuxbView::parse(self.vuxb_slice)?;
        // Pre-index internal node pre-order ids and subtree sizes.
        struct TreeSlot<'b> {
            slice: &'b [u8],
            is_leaf: bool,
            leaf_id: u32,
            lod_idx: usize,
            count: u32,
            left_bytes: usize,
            right_bytes: usize,
        }
        let mut preorder: Vec<TreeSlot<'a>> = Vec::with_capacity(vuxb.header().node_count as usize);
        let mut stack: Vec<&'a [u8]> = Vec::with_capacity(64);
        stack.push(vuxb.tree_bytes());
        let mut next_lod = 0usize;

        while let Some(rem) = stack.pop() {
            let tag = rem[0];
            if tag == crate::vuxb::NODE_TAG_LEAF || tag == crate::vuxb::NODE_TAG_INCOMPRESSIBLE_RAW {
                let (lid, cnt, _, _) = vuxb.parse_leaf_for_vuxs(rem)?;
                preorder.push(TreeSlot {
                    slice: rem,
                    is_leaf: true,
                    leaf_id: lid,
                    lod_idx: 0,
                    count: cnt,
                    left_bytes: 0,
                    right_bytes: 0,
                });
            } else {
                let (hlen, rskip, _) = vuxb.parse_internal_for_vuxs(rem)?;
                let cnt = u32::from_le_bytes([rem[9], rem[10], rem[11], rem[12]]);
                let lod_idx = next_lod;
                next_lod += 1;
                preorder.push(TreeSlot {
                    slice: rem,
                    is_leaf: false,
                    leaf_id: 0,
                    lod_idx,
                    count: cnt,
                    left_bytes: hlen,
                    right_bytes: hlen + rskip,
                });
                let after = &rem[hlen..];
                stack.push(&after[rskip..]);
                stack.push(&after[..rskip]);
            }
        }

        // Map byte pointer (slice.as_ptr() as usize) or offset -> preorder index via stack build:
        // Actually `VuxsView` tree traversal is easier using explicit byte offset from tree_bytes!
        let find_slot = |ptr_addr: usize| -> Option<usize> {
            preorder
                .binary_search_by_key(&ptr_addr, |s| s.slice.as_ptr() as usize)
                .ok()
        };
        let slot_cost = |idx: usize| -> usize {
            if preorder[idx].is_leaf {
                preorder[idx].count as usize
            } else {
                1
            }
        };

        let mut frontier: Vec<usize> = vec![0];
        let mut estimated_splats = slot_cost(0);
        while estimated_splats < max_splats {
            // Find largest-count internal node on frontier whose expansion fits within max_splats.
            let mut best_pos: Option<(usize, usize, usize, usize)> = None;
            let mut best_cnt = 0u32;
            for (fi, &pi) in frontier.iter().enumerate() {
                if !preorder[pi].is_leaf && preorder[pi].count > best_cnt {
                    let base_addr = preorder[pi].slice.as_ptr() as usize;
                    let li = find_slot(base_addr + preorder[pi].left_bytes)
                        .ok_or(VuxError::CorruptStream)?;
                    let ri = find_slot(base_addr + preorder[pi].right_bytes)
                        .ok_or(VuxError::CorruptStream)?;
                    let next_est = estimated_splats - 1 + slot_cost(li) + slot_cost(ri);
                    if next_est <= max_splats {
                        best_cnt = preorder[pi].count;
                        best_pos = Some((fi, li, ri, next_est));
                    }
                }
            }
            let Some((fi, li, ri, next_est)) = best_pos else {
                break;
            };
            frontier.swap_remove(fi);
            frontier.push(li);
            frontier.push(ri);
            estimated_splats = next_est;
        }

        let mut out = Vec::with_capacity(max_splats);
        for &pi in &frontier {
            if out.len() >= max_splats {
                break;
            }
            let slot = &preorder[pi];
            if slot.is_leaf {
                let base = self.leaf_offsets[slot.leaf_id as usize] as usize;
                for i in 0..(slot.count as usize) {
                    if out.len() >= max_splats {
                        break;
                    }
                    out.push(self.decode_record_at(self.splats_slice, base + i, slot.leaf_id));
                }
            } else {
                out.push(self.decode_record_at(self.lod_slice, slot.lod_idx, pi as u32));
            }
        }
        Ok(out)
    }

    /// Zero-full-decode `O(h)` frustum query pruning subtrees outside the camera frustum via
    /// conservative `VUXB` AABBs and returning all splats whose centers lie inside the frustum.
    pub fn query_frustum(
        &self,
        camera: &Camera3D,
        viewport: Viewport,
        budget: &DecodeBudget,
    ) -> Result<Vec<GaussianSplat3D>, VuxError> {
        let frustum = FrustumRig::from_camera(camera, viewport)?;
        if self.splat_count() == 0 {
            return Ok(Vec::new());
        }
        let vuxb = VuxbView::parse(self.vuxb_slice)?;
        let mut out = Vec::new();
        let mut stack: Vec<&'a [u8]> = Vec::with_capacity(64);
        stack.push(vuxb.tree_bytes());

        while let Some(rem) = stack.pop() {
            let tag = rem[0];
            if tag == crate::vuxb::NODE_TAG_LEAF || tag == crate::vuxb::NODE_TAG_INCOMPRESSIBLE_RAW {
                let (lid, cnt, aabb_opt, _) = vuxb.parse_leaf_for_vuxs(rem)?;
                if let Some((mn, mx)) = aabb_opt
                    && !frustum.aabb_intersects(mn, mx)
                {
                    continue;
                }
                let base = self.leaf_offsets[lid as usize] as usize;
                for i in 0..(cnt as usize) {
                    let s = self.decode_record_at(self.splats_slice, base + i, lid);
                    if frustum.contains_point(s.center) {
                        check_splat_budget(out.len() + 1, budget)?;
                        out.push(s);
                    }
                }
            } else {
                let (hlen, rskip, aabb_opt) = vuxb.parse_internal_for_vuxs(rem)?;
                if let Some((mn, mx)) = aabb_opt
                    && !frustum.aabb_intersects(mn, mx)
                {
                    continue;
                }
                let after = &rem[hlen..];
                stack.push(&after[rskip..]);
                stack.push(&after[..rskip]);
            }
        }
        Ok(out)
    }

    /// Exact branch-and-bound `k`-NN query over the embedded `VUXB` spatial tree.
    pub fn query_knn(
        &self,
        target: Vec3,
        k: usize,
        budget: &DecodeBudget,
    ) -> Result<Vec<(f64, GaussianSplat3D)>, VuxError> {
        target.require_finite()?;
        let n = self.splat_count();
        if k == 0 || n == 0 {
            return Ok(Vec::new());
        }
        let k_eff = k.min(n);
        check_splat_budget(k_eff, budget)?;

        let vuxb = VuxbView::parse(self.vuxb_slice)?;
        let mut best: Vec<(f64, GaussianSplat3D)> = Vec::with_capacity(k_eff);
        let mut stack: Vec<(&'a [u8], f64)> = Vec::with_capacity(64);
        stack.push((vuxb.tree_bytes(), 0.0));

        while let Some((rem, lb_d)) = stack.pop() {
            let worst_d = if best.len() == k_eff {
                best[k_eff - 1].0
            } else {
                f64::INFINITY
            };
            if lb_d > worst_d * (1.0 + 1.0e-12) {
                continue;
            }
            let tag = rem[0];
            if tag == crate::vuxb::NODE_TAG_LEAF || tag == crate::vuxb::NODE_TAG_INCOMPRESSIBLE_RAW {
                let (lid, cnt, aabb_opt, _) = vuxb.parse_leaf_for_vuxs(rem)?;
                if let Some((mn, mx)) = aabb_opt
                    && aabb_point_dist(mn, mx, target) > worst_d * (1.0 + 1.0e-12)
                {
                    continue;
                }
                let base = self.leaf_offsets[lid as usize] as usize;
                for i in 0..(cnt as usize) {
                    let s = self.decode_record_at(self.splats_slice, base + i, lid);
                    let d = (s.center - target).length();
                    if best.len() == k_eff && d >= best[k_eff - 1].0 {
                        continue;
                    }
                    let pos = best.partition_point(|&(ed, _)| ed <= d);
                    if best.len() < k_eff {
                        best.insert(pos, (d, s));
                    } else if pos < k_eff {
                        best.pop();
                        best.insert(pos, (d, s));
                    }
                }
            } else {
                let (hlen, rskip, aabb_opt) = vuxb.parse_internal_for_vuxs(rem)?;
                let node_lb = if let Some((mn, mx)) = aabb_opt {
                    let d = aabb_point_dist(mn, mx, target);
                    if d > worst_d * (1.0 + 1.0e-12) {
                        continue;
                    }
                    d
                } else {
                    0.0
                };
                let after = &rem[hlen..];
                let left = &after[..rskip];
                let right = &after[rskip..];

                // Peek child AABBs for tighter best-first push ordering.
                let left_lb = peek_child_aabb_dist(&vuxb, left, target).max(node_lb);
                let right_lb = peek_child_aabb_dist(&vuxb, right, target).max(node_lb);
                if left_lb <= right_lb {
                    stack.push((right, right_lb));
                    stack.push((left, left_lb));
                } else {
                    stack.push((left, left_lb));
                    stack.push((right, right_lb));
                }
            }
        }
        Ok(best)
    }
}

/// Evaluates whether a world-space point `p` lies inside the `Camera3D` frustum.
pub fn point_in_frustum(camera: &Camera3D, viewport: Viewport, p: Vec3) -> Result<bool, VuxError> {
    p.require_finite()?;
    let f = FrustumRig::from_camera(camera, viewport)?;
    Ok(f.contains_point(p))
}

struct FrustumRig {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    half_w: f64,
    half_h: f64,
    ortho_w: f64,
    ortho_h: f64,
    z_near: f64,
    z_far: f64,
    orthographic: bool,
    /// 6 outward-or-inward half-space normals & thresholds: `n . (p - eye) >= d`.
    planes: [(Vec3, f64); 6],
}

impl FrustumRig {
    fn from_camera(cam: &Camera3D, vp: Viewport) -> Result<Self, VuxError> {
        cam.eye.require_finite()?;
        cam.target.require_finite()?;
        cam.up.require_finite()?;
        require_finite(cam.fov_y_rad)?;
        require_finite(cam.z_near)?;
        require_finite(cam.z_far)?;
        require_finite(cam.zoom)?;
        require_finite(vp.dpi_scale)?;
        if vp.width < 2
            || vp.height < 2
            || cam.fov_y_rad <= 0.0
            || cam.fov_y_rad >= PI
            || cam.z_near <= 0.0
            || cam.z_far <= cam.z_near
            || cam.zoom <= 0.0
        {
            return Err(VuxError::InvalidDimension);
        }
        let to_target = cam.target - cam.eye;
        let focus_dist = to_target.length();
        let forward = to_target.try_normalize()?;
        let right = forward.cross(cam.up).try_normalize()?;
        let up = right.cross(forward).try_normalize()?;
        let aspect = (vp.width as f64) / (vp.height as f64);
        let half_h = tan_f64(0.5 * cam.fov_y_rad) / cam.zoom;
        let half_w = half_h * aspect;
        let ortho_h = focus_dist.max(1.0) * half_h;
        let ortho_w = ortho_h * aspect;

        let planes = if cam.orthographic {
            [
                (forward, cam.z_near),
                (-forward, -cam.z_far),
                (right, -ortho_w),
                (-right, -ortho_w),
                (up, -ortho_h),
                (-up, -ortho_h),
            ]
        } else {
            [
                (forward, cam.z_near),
                (-forward, -cam.z_far),
                (forward * half_w + right, 0.0),
                (forward * half_w - right, 0.0),
                (forward * half_h + up, 0.0),
                (forward * half_h - up, 0.0),
            ]
        };

        Ok(Self {
            eye: cam.eye,
            right,
            up,
            forward,
            half_w,
            half_h,
            ortho_w,
            ortho_h,
            z_near: cam.z_near,
            z_far: cam.z_far,
            orthographic: cam.orthographic,
            planes,
        })
    }

    #[inline]
    fn contains_point(&self, p: Vec3) -> bool {
        let rel = p - self.eye;
        let tx = rel.dot(self.right);
        let ty = rel.dot(self.up);
        let zd = rel.dot(self.forward);
        if zd < self.z_near || zd > self.z_far {
            return false;
        }
        if self.orthographic {
            abs_f64(tx) <= self.ortho_w && abs_f64(ty) <= self.ortho_h
        } else {
            abs_f64(tx) <= zd * self.half_w && abs_f64(ty) <= zd * self.half_h
        }
    }

    #[inline]
    fn aabb_intersects(&self, mn: [f64; 3], mx: [f64; 3]) -> bool {
        let eps = 1.0e-9;
        for &(n, d) in &self.planes {
            // Maximum of n . (x - eye) over x in [mn, mx].
            let px = if n.x >= 0.0 { mx[0] } else { mn[0] };
            let py = if n.y >= 0.0 { mx[1] } else { mn[1] };
            let pz = if n.z >= 0.0 { mx[2] } else { mn[2] };
            let val = n.x * (px - self.eye.x) + n.y * (py - self.eye.y) + n.z * (pz - self.eye.z);
            if val < d - eps {
                return false;
            }
        }
        true
    }
}

#[inline]
fn aabb_point_dist(mn: [f64; 3], mx: [f64; 3], p: Vec3) -> f64 {
    let dx = if p.x < mn[0] {
        mn[0] - p.x
    } else if p.x > mx[0] {
        p.x - mx[0]
    } else {
        0.0
    };
    let dy = if p.y < mn[1] {
        mn[1] - p.y
    } else if p.y > mx[1] {
        p.y - mx[1]
    } else {
        0.0
    };
    let dz = if p.z < mn[2] {
        mn[2] - p.z
    } else if p.z > mx[2] {
        p.z - mx[2]
    } else {
        0.0
    };
    sqrt_f64(dx * dx + dy * dy + dz * dz)
}

fn peek_child_aabb_dist<'a>(vuxb: &VuxbView<'a>, slice: &'a [u8], target: Vec3) -> f64 {
    if slice.is_empty() {
        return 0.0;
    }
    let tag = slice[0];
    let aabb_opt = if tag == crate::vuxb::NODE_TAG_LEAF
        || tag == crate::vuxb::NODE_TAG_INCOMPRESSIBLE_RAW
    {
        vuxb.parse_leaf_for_vuxs(slice).ok().and_then(|x| x.2)
    } else {
        vuxb.parse_internal_for_vuxs(slice).ok().and_then(|x| x.2)
    };
    match aabb_opt {
        Some((mn, mx)) => aabb_point_dist(mn, mx, target),
        None => 0.0,
    }
}

fn check_splat_budget(count: usize, budget: &DecodeBudget) -> Result<(), VuxError> {
    if count > budget.max_records {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: count,
        });
    }
    let bytes = count
        .checked_mul(core::mem::size_of::<GaussianSplat3D>())
        .ok_or(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: usize::MAX,
        })?;
    if bytes > budget.max_alloc_bytes {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: bytes,
        });
    }
    Ok(())
}

#[inline]
fn f32_step_down(v: f32) -> f32 {
    if v.is_nan() || v == f32::NEG_INFINITY {
        return v;
    }
    if v == 0.0 {
        return -f32::MIN_POSITIVE;
    }
    let bits = v.to_bits();
    let next = if v > 0.0 { bits - 1 } else { bits + 1 };
    f32::from_bits(next)
}

#[inline]
fn f32_step_up(v: f32) -> f32 {
    if v.is_nan() || v == f32::INFINITY {
        return v;
    }
    if v == 0.0 {
        return f32::MIN_POSITIVE;
    }
    let bits = v.to_bits();
    let next = if v > 0.0 { bits + 1 } else { bits - 1 };
    f32::from_bits(next)
}

#[inline]
fn quantize_u16_range(v: f64, lo: f64, hi: f64) -> u16 {
    if hi <= lo {
        return 0;
    }
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    round_ties_even_f64(t * 65_535.0).clamp(0.0, 65_535.0) as u16
}

#[inline]
fn dequantize_u16_range(q: u16, lo: f64, hi: f64) -> f64 {
    if hi <= lo {
        lo
    } else {
        lo + ((q as f64) / 65_535.0) * (hi - lo)
    }
}

#[inline]
fn quantize_bits_range(v: f64, lo: f64, hi: f64, max_q: u32) -> u32 {
    if hi <= lo {
        return 0;
    }
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    round_ties_even_f64(t * (max_q as f64)).clamp(0.0, max_q as f64) as u32
}

#[inline]
fn dequantize_bits_range(q: u32, lo: f64, hi: f64, max_q: u32) -> f64 {
    if hi <= lo {
        lo
    } else {
        lo + ((q as f64) / (max_q as f64)) * (hi - lo)
    }
}

fn pack_splat_16(
    s: &GaussianSplat3D,
    pos_q: [u16; 3],
    ls_min: [f64; 3],
    ls_max: [f64; 3],
    out: &mut [u8; VUXS_SPLAT_BYTES],
) {
    out[0..2].copy_from_slice(&pos_q[0].to_le_bytes());
    out[2..4].copy_from_slice(&pos_q[1].to_le_bytes());
    out[4..6].copy_from_slice(&pos_q[2].to_le_bytes());

    out[6] = quantize_bits_range(ln_f64(s.scale.x), ls_min[0], ls_max[0], 255) as u8;
    out[7] = quantize_bits_range(ln_f64(s.scale.y), ls_min[1], ls_max[1], 255) as u8;
    out[8] = quantize_bits_range(ln_f64(s.scale.z), ls_min[2], ls_max[2], 255) as u8;

    // Smallest-3 quaternion (2 + 3*9 = 29 bits) + opacity (7) + OKLCH (7 + 6 + 7 = 20) = 56 bits.
    let mut q = s.rot_quat;
    let mut max_i = 0usize;
    let mut max_a = abs_f64(q[0]);
    for (i, &qv) in q.iter().enumerate().skip(1) {
        let av = abs_f64(qv);
        if av > max_a {
            max_a = av;
            max_i = i;
        }
    }
    if q[max_i] < 0.0 {
        for v in &mut q {
            *v = -*v;
        }
    }
    let mut small = [0.0f64; 3];
    let mut si = 0usize;
    for (i, &qv) in q.iter().enumerate() {
        if i != max_i {
            small[si] = qv;
            si += 1;
        }
    }
    let inv_sqrt2 = core::f64::consts::FRAC_1_SQRT_2;
    let qc0 = quantize_bits_range(small[0], -inv_sqrt2, inv_sqrt2, 511) as u64;
    let qc1 = quantize_bits_range(small[1], -inv_sqrt2, inv_sqrt2, 511) as u64;
    let qc2 = quantize_bits_range(small[2], -inv_sqrt2, inv_sqrt2, 511) as u64;

    let op_q = quantize_bits_range(s.opacity, 0.0, 1.0, 127) as u64;
    let l_q = quantize_bits_range(s.color.l, 0.0, 1.0, 127) as u64;
    let c_q = quantize_bits_range(s.color.c, 0.0, 0.35, 63) as u64;
    let mut h_norm = fmod_f64(s.color.h, TAU);
    if h_norm < 0.0 {
        h_norm += TAU;
    }
    let h_q = quantize_bits_range(h_norm, 0.0, TAU, 127) as u64;

    let packed56: u64 = (max_i as u64)
        | (qc0 << 2)
        | (qc1 << 11)
        | (qc2 << 20)
        | (op_q << 29)
        | (l_q << 36)
        | (c_q << 43)
        | (h_q << 49);
    let le = packed56.to_le_bytes();
    out[9..16].copy_from_slice(&le[0..7]);
}

fn unpack_splat_16(
    rec: &[u8],
    pmin: [f64; 3],
    pmax: [f64; 3],
    ls_min: [f64; 3],
    ls_max: [f64; 3],
    cluster_id: u32,
) -> GaussianSplat3D {
    let qx = u16::from_le_bytes([rec[0], rec[1]]);
    let qy = u16::from_le_bytes([rec[2], rec[3]]);
    let qz = u16::from_le_bytes([rec[4], rec[5]]);
    let center = Vec3::new(
        dequantize_u16_range(qx, pmin[0], pmax[0]),
        dequantize_u16_range(qy, pmin[1], pmax[1]),
        dequantize_u16_range(qz, pmin[2], pmax[2]),
    );
    let scale = Vec3::new(
        exp_f64(dequantize_bits_range(rec[6] as u32, ls_min[0], ls_max[0], 255)),
        exp_f64(dequantize_bits_range(rec[7] as u32, ls_min[1], ls_max[1], 255)),
        exp_f64(dequantize_bits_range(rec[8] as u32, ls_min[2], ls_max[2], 255)),
    );

    let mut le = [0u8; 8];
    le[0..7].copy_from_slice(&rec[9..16]);
    let p56 = u64::from_le_bytes(le);

    let inv_sqrt2 = core::f64::consts::FRAC_1_SQRT_2;
    let max_i = (p56 & 3) as usize;
    let qc0 = ((p56 >> 2) & 511) as u32;
    let qc1 = ((p56 >> 11) & 511) as u32;
    let qc2 = ((p56 >> 20) & 511) as u32;
    let c0 = dequantize_bits_range(qc0, -inv_sqrt2, inv_sqrt2, 511);
    let c1 = dequantize_bits_range(qc1, -inv_sqrt2, inv_sqrt2, 511);
    let c2 = dequantize_bits_range(qc2, -inv_sqrt2, inv_sqrt2, 511);
    let rem = (1.0 - (c0 * c0 + c1 * c1 + c2 * c2)).max(0.0);
    let largest = sqrt_f64(rem);

    let small = [c0, c1, c2];
    let mut rot_quat = [0.0f64; 4];
    let mut si = 0usize;
    for (i, qslot) in rot_quat.iter_mut().enumerate() {
        if i == max_i {
            *qslot = largest;
        } else {
            *qslot = small[si];
            si += 1;
        }
    }
    let qn = sqrt_f64(
        rot_quat[0] * rot_quat[0]
            + rot_quat[1] * rot_quat[1]
            + rot_quat[2] * rot_quat[2]
            + rot_quat[3] * rot_quat[3],
    )
    .max(1.0e-12);
    for qv in &mut rot_quat {
        *qv /= qn;
    }

    let op_q = ((p56 >> 29) & 127) as u32;
    let l_q = ((p56 >> 36) & 127) as u32;
    let c_q = ((p56 >> 43) & 63) as u32;
    let h_q = ((p56 >> 49) & 127) as u32;

    let opacity = dequantize_bits_range(op_q, 0.0, 1.0, 127);
    let color = OklchColor::new(
        dequantize_bits_range(l_q, 0.0, 1.0, 127),
        dequantize_bits_range(c_q, 0.0, 0.35, 63),
        dequantize_bits_range(h_q, 0.0, TAU, 127),
        1.0,
    );

    GaussianSplat3D {
        center,
        scale,
        rot_quat,
        opacity,
        color,
        sh_offset: 0,
        sh_degree: 0,
        cluster_id,
    }
}

/// Merges a group of splats into a single multi-scale LOD Gaussian via moment matching.
fn merge_splat_group(splats: &[GaussianSplat3D], indices: &[usize]) -> GaussianSplat3D {
    if indices.is_empty() {
        return splats[0];
    }
    if indices.len() == 1 {
        return splats[indices[0]];
    }
    let inv_n = 1.0 / (indices.len() as f64);
    let mut mu = Vec3::ZERO;
    let mut op = 0.0f64;
    let mut l_acc = 0.0f64;
    let mut c_acc = 0.0f64;
    let mut hx = 0.0f64;
    let mut hy = 0.0f64;

    for &idx in indices {
        let s = &splats[idx];
        mu = mu + s.center * inv_n;
        op += s.opacity * inv_n;
        l_acc += s.color.l * inv_n;
        c_acc += s.color.c * inv_n;
        let (sh, ch) = vux_math::det_f64::sin_cos_f64(s.color.h);
        hx += ch * inv_n;
        hy += sh * inv_n;
    }

    // Moment-matched 3x3 covariance: E[Sigma_i + (mu_i - mu)(mu_i - mu)^T].
    let mut cov = [[0.0f64; 3]; 3];
    for &idx in indices {
        let s = &splats[idx];
        let ci = s.covariance_3d();
        let d = s.center - mu;
        let dv = [d.x, d.y, d.z];
        for r in 0..3 {
            for c in 0..3 {
                cov[r][c] += (ci.m[r][c] + dv[r] * dv[c]) * inv_n;
            }
        }
    }

    // Diagonal extent fallback / fast variance axes.
    let sx = sqrt_f64(cov[0][0].max(1.0e-8));
    let sy = sqrt_f64(cov[1][1].max(1.0e-8));
    let sz = sqrt_f64(cov[2][2].max(1.0e-8));
    let mut hue = atan2_f64(hy, hx);
    if hue < 0.0 {
        hue += TAU;
    }

    GaussianSplat3D {
        center: mu,
        scale: Vec3::new(sx, sy, sz),
        rot_quat: [1.0, 0.0, 0.0, 0.0],
        opacity: op.clamp(0.0, 1.0),
        color: OklchColor::new(l_acc.clamp(0.0, 1.0), c_acc.max(0.0), hue, 1.0),
        sh_offset: 0,
        sh_degree: 0,
        cluster_id: splats[indices[0]].cluster_id,
    }
}
