#![forbid(unsafe_code)]
//! Deterministic Canonical JSON, RFC 8949 / RFC 8746 CBOR, and JUnit XML Codecs.
//!
//! Architectural guarantees (`VUX-SPEC-03` §3.6, `DEF-P3-08`):
//! - Zero third-party dependencies (`std` + `vux-math` only).
//! - Strict `BTreeMap` key ordering (zero `HashMap` iteration nondeterminism).
//! - Finite-float guarding (`NaN`/`±Inf` rejected with `Err(VuxError::NonFiniteInput)`).
//! - Exact RFC 8259 JSON escaping, RFC 8949 untyped CBOR, RFC 8746 Typed Array CBOR
//!   (Tag 85 little-endian `f32`, Tag 86 little-endian `f64`, optional Tag 40 2D matrix),
//!   and valid JUnit XML test report serialization.
//! - Zero strawman hand-rolled DEFLATE/LZ4 compressors (external C codecs live in host Python).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use vux_math::{VuxError, sha256};

// ============================================================================
// Hex & Deterministic Digest Utilities
// ============================================================================

/// Formats a 32-byte SHA-256 digest as canonical lowercase 64-character hexadecimal.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha256(bytes);
    bytes_to_hex(&digest)
}

/// Formats arbitrary bytes as canonical lowercase hexadecimal.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

// ============================================================================
// Deterministic Canonical JSON Writer (RFC 8259, BTreeMap-Sorted, Finite-Guarded)
// ============================================================================

/// Canonical JSON DOM value backed strictly by `BTreeMap` (zero `HashMap`).
#[derive(Debug, Clone, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    pub fn obj() -> BTreeMap<String, JsonVal> {
        BTreeMap::new()
    }

    pub fn from_obj(map: BTreeMap<String, JsonVal>) -> Self {
        Self::Obj(map)
    }

    pub fn str_val<S: Into<String>>(s: S) -> Self {
        Self::Str(s.into())
    }

    /// Serializes this value into compact deterministic RFC 8259 JSON (sorted keys).
    pub fn to_canonical_json(&self) -> Result<String, VuxError> {
        let mut out = String::with_capacity(256);
        write_json_val(self, &mut out, None, 0)?;
        Ok(out)
    }

    /// Serializes this value into pretty-printed deterministic RFC 8259 JSON (2-space indent, sorted keys).
    pub fn to_pretty_json(&self) -> Result<String, VuxError> {
        let mut out = String::with_capacity(512);
        write_json_val(self, &mut out, Some(2), 0)?;
        out.push('\n');
        Ok(out)
    }
}

/// Escapes a Rust `&str` as an RFC 8259 JSON string literal including surrounding quotes.
pub fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Formats a finite `f64` canonically (normalizing `-0.0` to `0.0`, rejecting `NaN`/`±Inf`).
pub fn push_json_f64(out: &mut String, v: f64) -> Result<(), VuxError> {
    if !v.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    let clean = if v == 0.0 { 0.0 } else { v };
    let _ = write!(out, "{}", clean);
    Ok(())
}

fn write_indent(out: &mut String, spaces: usize) {
    for _ in 0..spaces {
        out.push(' ');
    }
}

fn write_json_val(
    val: &JsonVal,
    out: &mut String,
    indent_step: Option<usize>,
    depth: usize,
) -> Result<(), VuxError> {
    match val {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Int(i) => {
            let _ = write!(out, "{}", i);
        }
        JsonVal::Uint(u) => {
            let _ = write!(out, "{}", u);
        }
        JsonVal::Float(f) => push_json_f64(out, *f)?,
        JsonVal::Str(s) => push_json_string(out, s),
        JsonVal::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push('[');
            let child_depth = depth + 1;
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if let Some(step) = indent_step {
                    out.push('\n');
                    write_indent(out, child_depth * step);
                }
                write_json_val(item, out, indent_step, child_depth)?;
            }
            if let Some(step) = indent_step {
                out.push('\n');
                write_indent(out, depth * step);
            }
            out.push(']');
        }
        JsonVal::Obj(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push('{');
            let child_depth = depth + 1;
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                if let Some(step) = indent_step {
                    out.push('\n');
                    write_indent(out, child_depth * step);
                }
                push_json_string(out, k);
                if indent_step.is_some() {
                    out.push_str(": ");
                } else {
                    out.push(':');
                }
                write_json_val(v, out, indent_step, child_depth)?;
            }
            if let Some(step) = indent_step {
                out.push('\n');
                write_indent(out, depth * step);
            }
            out.push('}');
        }
    }
    Ok(())
}

// ============================================================================
// Flat Typed JSON Matrix Baseline Encoders (ADR-04 / ADR-07 Baselines)
// ============================================================================

/// Encodes an `M x N` matrix as compact flat JSON array-of-arrays (`[[v0,v1,...],...]`)
/// quantized to `f32` or `f64` precision matching the wire dataset baseline.
pub fn encode_json_matrix_compact(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    as_f32: bool,
) -> Result<Vec<u8>, VuxError> {
    if flat_records.len() != record_count.saturating_mul(dims) {
        return Err(VuxError::InvalidDimension);
    }
    let mut out = String::with_capacity(record_count.saturating_mul(dims).saturating_mul(10) + 16);
    out.push('[');
    for r in 0..record_count {
        if r > 0 {
            out.push(',');
        }
        out.push('[');
        let row = &flat_records[r * dims..(r + 1) * dims];
        for (c, &v) in row.iter().enumerate() {
            if c > 0 {
                out.push(',');
            }
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            if as_f32 {
                let vf = v as f32;
                let clean = if vf == 0.0 { 0.0f32 } else { vf };
                let _ = write!(out, "{}", clean);
            } else {
                let clean = if v == 0.0 { 0.0f64 } else { v };
                let _ = write!(out, "{}", clean);
            }
        }
        out.push(']');
    }
    out.push(']');
    Ok(out.into_bytes())
}

/// Encodes an `M x N` matrix as object-keyed JSON (`[{"d0":v0,"d1":v1,...},...]`).
pub fn encode_json_matrix_objects(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    as_f32: bool,
) -> Result<Vec<u8>, VuxError> {
    if flat_records.len() != record_count.saturating_mul(dims) {
        return Err(VuxError::InvalidDimension);
    }
    let mut out = String::with_capacity(record_count.saturating_mul(dims).saturating_mul(16) + 16);
    out.push('[');
    for r in 0..record_count {
        if r > 0 {
            out.push(',');
        }
        out.push('{');
        let row = &flat_records[r * dims..(r + 1) * dims];
        for (c, &v) in row.iter().enumerate() {
            if c > 0 {
                out.push(',');
            }
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            let _ = write!(out, "\"d{}\":", c);
            if as_f32 {
                let vf = v as f32;
                let clean = if vf == 0.0 { 0.0f32 } else { vf };
                let _ = write!(out, "{}", clean);
            } else {
                let clean = if v == 0.0 { 0.0f64 } else { v };
                let _ = write!(out, "{}", clean);
            }
        }
        out.push('}');
    }
    out.push(']');
    Ok(out.into_bytes())
}

// ============================================================================
// Pure-Rust RFC 8949 + RFC 8746 CBOR Encoder & Verifier Decoder
// ============================================================================

/// RFC 8746 Tag 40: Row-major multi-dimensional array (`[dims, typed_array]`).
pub const CBOR_TAG_MULTIDIM_ROW_MAJOR: u64 = 40;
/// RFC 8746 Tag 85: IEEE-754 binary32 little-endian typed array (`f32` LE).
pub const CBOR_TAG_F32_LE_TYPED_ARRAY: u64 = 85;
/// RFC 8746 Tag 86: IEEE-754 binary64 little-endian typed array (`f64` LE).
pub const CBOR_TAG_F64_LE_TYPED_ARRAY: u64 = 86;

/// Pure-Rust RFC 8949 / RFC 8746 deterministic CBOR byte stream encoder.
#[derive(Debug, Default, Clone)]
pub struct CborEncoder {
    buf: Vec<u8>,
}

#[allow(dead_code)]
impl CborEncoder {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Encodes CBOR major type `major` (`0..=7`) and shortest-form argument `arg` (RFC 8949 §4.2.1).
    pub fn write_type_and_arg(&mut self, major: u8, arg: u64) {
        let prefix = (major & 0x07) << 5;
        if arg < 24 {
            self.buf.push(prefix | (arg as u8));
        } else if arg <= u8::MAX as u64 {
            self.buf.push(prefix | 24);
            self.buf.push(arg as u8);
        } else if arg <= u16::MAX as u64 {
            self.buf.push(prefix | 25);
            self.buf.extend_from_slice(&(arg as u16).to_be_bytes());
        } else if arg <= u32::MAX as u64 {
            self.buf.push(prefix | 26);
            self.buf.extend_from_slice(&(arg as u32).to_be_bytes());
        } else {
            self.buf.push(prefix | 27);
            self.buf.extend_from_slice(&arg.to_be_bytes());
        }
    }

    /// Major type 0: unsigned integer `0..=2^64-1`.
    pub fn write_uint(&mut self, v: u64) {
        self.write_type_and_arg(0, v);
    }

    /// Major type 0/1: signed integer (`i64`).
    pub fn write_int(&mut self, v: i64) {
        if v >= 0 {
            self.write_type_and_arg(0, v as u64);
        } else {
            // RFC 8949 §3.1: negative value is `-1 - n`, so `n = (-1 - v) as u64` (safe at i64::MIN).
            let n = (-1i128 - (v as i128)) as u64;
            self.write_type_and_arg(1, n);
        }
    }

    /// Major type 2: definite-length byte string.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_type_and_arg(2, bytes.len() as u64);
        self.buf.extend_from_slice(bytes);
    }

    /// Major type 3: definite-length UTF-8 text string.
    pub fn write_text(&mut self, text: &str) {
        self.write_type_and_arg(3, text.len() as u64);
        self.buf.extend_from_slice(text.as_bytes());
    }

    /// Major type 4: definite-length array header.
    pub fn write_array_header(&mut self, len: usize) {
        self.write_type_and_arg(4, len as u64);
    }

    /// Major type 5: definite-length map header.
    pub fn write_map_header(&mut self, pairs: usize) {
        self.write_type_and_arg(5, pairs as u64);
    }

    /// Major type 6: semantic tag number.
    pub fn write_tag(&mut self, tag: u64) {
        self.write_type_and_arg(6, tag);
    }

    /// Major type 7: boolean (`0xF4` false, `0xF5` true).
    pub fn write_bool(&mut self, b: bool) {
        self.buf.push(if b { 0xF5 } else { 0xF4 });
    }

    /// Major type 7: null (`0xF6`).
    pub fn write_null(&mut self) {
        self.buf.push(0xF6);
    }

    /// Major type 7 (`0xFA`): IEEE-754 single-precision binary32 big-endian float.
    pub fn write_f32(&mut self, v: f32) -> Result<(), VuxError> {
        if !v.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        self.buf.push(0xFA);
        self.buf.extend_from_slice(&v.to_bits().to_be_bytes());
        Ok(())
    }

    /// Major type 7 (`0xFB`): IEEE-754 double-precision binary64 big-endian float.
    pub fn write_f64(&mut self, v: f64) -> Result<(), VuxError> {
        if !v.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        self.buf.push(0xFB);
        self.buf.extend_from_slice(&v.to_bits().to_be_bytes());
        Ok(())
    }

    /// RFC 8746 Tag 85: flat little-endian `f32` typed array (`0xD8 0x55 <bstr>`).
    pub fn write_rfc8746_f32_le_array(&mut self, values: &[f32]) -> Result<(), VuxError> {
        self.write_tag(CBOR_TAG_F32_LE_TYPED_ARRAY);
        let byte_len = values.len().checked_mul(4).ok_or(VuxError::DomainOverflow)?;
        self.write_type_and_arg(2, byte_len as u64);
        self.buf.reserve(byte_len);
        for &v in values {
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            self.buf.extend_from_slice(&v.to_le_bytes());
        }
        Ok(())
    }

    /// RFC 8746 Tag 86: flat little-endian `f64` typed array (`0xD8 0x56 <bstr>`).
    pub fn write_rfc8746_f64_le_array(&mut self, values: &[f64]) -> Result<(), VuxError> {
        self.write_tag(CBOR_TAG_F64_LE_TYPED_ARRAY);
        let byte_len = values.len().checked_mul(8).ok_or(VuxError::DomainOverflow)?;
        self.write_type_and_arg(2, byte_len as u64);
        self.buf.reserve(byte_len);
        for &v in values {
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            self.buf.extend_from_slice(&v.to_le_bytes());
        }
        Ok(())
    }
}

/// Encodes an `M x N` matrix as canonical RFC 8949 array-of-arrays untyped CBOR (`0xFA` f32 or `0xFB` f64).
pub fn encode_cbor_rfc8949_matrix(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    as_f32: bool,
) -> Result<Vec<u8>, VuxError> {
    if flat_records.len() != record_count.saturating_mul(dims) {
        return Err(VuxError::InvalidDimension);
    }
    let elem_bytes = if as_f32 { 5 } else { 9 };
    let mut enc = CborEncoder::with_capacity(record_count * (dims * elem_bytes + 3) + 16);
    enc.write_array_header(record_count);
    for r in 0..record_count {
        enc.write_array_header(dims);
        let row = &flat_records[r * dims..(r + 1) * dims];
        if as_f32 {
            for &v in row {
                enc.write_f32(v as f32)?;
            }
        } else {
            for &v in row {
                enc.write_f64(v)?;
            }
        }
    }
    Ok(enc.into_bytes())
}

/// Encodes an `M x N` matrix as RFC 8746 Tag 40 multi-dimensional typed array wrapping Tag 85 (`f32` LE) or Tag 86 (`f64` LE).
pub fn encode_cbor_rfc8746_matrix(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    as_f32: bool,
) -> Result<Vec<u8>, VuxError> {
    if flat_records.len() != record_count.saturating_mul(dims) {
        return Err(VuxError::InvalidDimension);
    }
    let p_bytes = if as_f32 { 4 } else { 8 };
    let payload_bytes = flat_records
        .len()
        .checked_mul(p_bytes)
        .ok_or(VuxError::DomainOverflow)?;
    let mut enc = CborEncoder::with_capacity(payload_bytes + 32);
    // Tag 40: row-major 2D array = [ [record_count, dims], Tag(85|86)(bstr) ]
    enc.write_tag(CBOR_TAG_MULTIDIM_ROW_MAJOR);
    enc.write_array_header(2);
    enc.write_array_header(2);
    enc.write_uint(record_count as u64);
    enc.write_uint(dims as u64);
    if as_f32 {
        enc.write_tag(CBOR_TAG_F32_LE_TYPED_ARRAY);
        enc.write_type_and_arg(2, payload_bytes as u64);
        for &v in flat_records {
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            enc.buf.extend_from_slice(&(v as f32).to_le_bytes());
        }
    } else {
        enc.write_tag(CBOR_TAG_F64_LE_TYPED_ARRAY);
        enc.write_type_and_arg(2, payload_bytes as u64);
        for &v in flat_records {
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            enc.buf.extend_from_slice(&v.to_le_bytes());
        }
    }
    Ok(enc.into_bytes())
}

/// Decodes and validates an RFC 8746 Tag 40 + Tag 85/86 matrix back to `(record_count, dims, Vec<f64>)`.
#[allow(dead_code)]
pub fn decode_cbor_rfc8746_matrix(bytes: &[u8]) -> Result<(usize, usize, Vec<f64>), VuxError> {
    let mut pos = 0usize;
    let (m0, tag40) = read_cbor_head(bytes, &mut pos)?;
    if m0 != 6 || tag40 != CBOR_TAG_MULTIDIM_ROW_MAJOR {
        return Err(VuxError::InvalidFormat);
    }
    let (m1, pair_len) = read_cbor_head(bytes, &mut pos)?;
    if m1 != 4 || pair_len != 2 {
        return Err(VuxError::InvalidFormat);
    }
    let (m2, dims_len) = read_cbor_head(bytes, &mut pos)?;
    if m2 != 4 || dims_len != 2 {
        return Err(VuxError::InvalidFormat);
    }
    let (mr, rows) = read_cbor_head(bytes, &mut pos)?;
    let (mc, cols) = read_cbor_head(bytes, &mut pos)?;
    if mr != 0 || mc != 0 {
        return Err(VuxError::InvalidFormat);
    }
    let (mt, typed_tag) = read_cbor_head(bytes, &mut pos)?;
    if mt != 6 || (typed_tag != CBOR_TAG_F32_LE_TYPED_ARRAY && typed_tag != CBOR_TAG_F64_LE_TYPED_ARRAY)
    {
        return Err(VuxError::InvalidFormat);
    }
    let (mb, blen) = read_cbor_head(bytes, &mut pos)?;
    if mb != 2 {
        return Err(VuxError::InvalidFormat);
    }
    let blen_usize = usize::try_from(blen).map_err(|_| VuxError::CorruptStream)?;
    let end = pos.checked_add(blen_usize).ok_or(VuxError::CorruptStream)?;
    if end != bytes.len() {
        return Err(VuxError::CorruptStream);
    }
    let rows_u = usize::try_from(rows).map_err(|_| VuxError::CorruptStream)?;
    let cols_u = usize::try_from(cols).map_err(|_| VuxError::CorruptStream)?;
    let count = rows_u.checked_mul(cols_u).ok_or(VuxError::CorruptStream)?;
    let p_bytes = if typed_tag == CBOR_TAG_F32_LE_TYPED_ARRAY {
        4
    } else {
        8
    };
    if count.checked_mul(p_bytes) != Some(blen_usize) {
        return Err(VuxError::CorruptStream);
    }
    let payload = &bytes[pos..end];
    let mut out = Vec::with_capacity(count);
    if p_bytes == 4 {
        for chunk in payload.as_chunks::<4>().0 {
            let v = f32::from_le_bytes(*chunk) as f64;
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            out.push(v);
        }
    } else {
        for chunk in payload.as_chunks::<8>().0 {
            let v = f64::from_le_bytes(*chunk);
            if !v.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            out.push(v);
        }
    }
    Ok((rows_u, cols_u, out))
}

#[allow(dead_code)]
fn read_cbor_head(bytes: &[u8], pos: &mut usize) -> Result<(u8, u64), VuxError> {
    if *pos >= bytes.len() {
        return Err(VuxError::CorruptStream);
    }
    let b = bytes[*pos];
    *pos += 1;
    let major = b >> 5;
    let ai = b & 0x1F;
    let arg = match ai {
        0..=23 => ai as u64,
        24 => {
            if *pos + 1 > bytes.len() {
                return Err(VuxError::CorruptStream);
            }
            let v = bytes[*pos] as u64;
            *pos += 1;
            v
        }
        25 => {
            if *pos + 2 > bytes.len() {
                return Err(VuxError::CorruptStream);
            }
            let v = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]) as u64;
            *pos += 2;
            v
        }
        26 => {
            if *pos + 4 > bytes.len() {
                return Err(VuxError::CorruptStream);
            }
            let v = u32::from_be_bytes([
                bytes[*pos],
                bytes[*pos + 1],
                bytes[*pos + 2],
                bytes[*pos + 3],
            ]) as u64;
            *pos += 4;
            v
        }
        27 => {
            if *pos + 8 > bytes.len() {
                return Err(VuxError::CorruptStream);
            }
            let v = u64::from_be_bytes([
                bytes[*pos],
                bytes[*pos + 1],
                bytes[*pos + 2],
                bytes[*pos + 3],
                bytes[*pos + 4],
                bytes[*pos + 5],
                bytes[*pos + 6],
                bytes[*pos + 7],
            ]);
            *pos += 8;
            v
        }
        _ => return Err(VuxError::CorruptStream),
    };
    Ok((major, arg))
}

// ============================================================================
// Deterministic JUnit XML Report Emitter
// ============================================================================

#[derive(Debug, Clone)]
pub struct JunitCase {
    pub classname: String,
    pub name: String,
    pub time_sec: f64,
    pub failure_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct JunitSuite {
    pub name: String,
    pub cases: Vec<JunitCase>,
}

impl JunitSuite {
    pub fn failures(&self) -> usize {
        self.cases
            .iter()
            .filter(|c| c.failure_message.is_some())
            .count()
    }

    pub fn total_time_sec(&self) -> f64 {
        self.cases.iter().map(|c| c.time_sec.max(0.0)).sum()
    }
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// Serializes multiple `JunitSuite` instances into deterministic, XML-escaped JUnit XML.
pub fn render_junit_xml(suites: &[JunitSuite]) -> String {
    let total_tests: usize = suites.iter().map(|s| s.cases.len()).sum();
    let total_failures: usize = suites.iter().map(JunitSuite::failures).sum();
    let total_time: f64 = suites.iter().map(JunitSuite::total_time_sec).sum();

    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<testsuites name=\"VectorUXFramework\" tests=\"{}\" failures=\"{}\" errors=\"0\" time=\"{:.6}\">",
        total_tests, total_failures, total_time
    );

    for suite in suites {
        let _ = writeln!(
            out,
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"0\" time=\"{:.6}\">",
            xml_escape(&suite.name),
            suite.cases.len(),
            suite.failures(),
            suite.total_time_sec()
        );
        for tc in &suite.cases {
            if let Some(msg) = &tc.failure_message {
                let _ = writeln!(
                    out,
                    "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.6}\">",
                    xml_escape(&tc.classname),
                    xml_escape(&tc.name),
                    tc.time_sec.max(0.0)
                );
                let _ = writeln!(
                    out,
                    "      <failure message=\"{}\">{}</failure>",
                    xml_escape(msg),
                    xml_escape(msg)
                );
                out.push_str("    </testcase>\n");
            } else {
                let _ = writeln!(
                    out,
                    "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.6}\"/>",
                    xml_escape(&tc.classname),
                    xml_escape(&tc.name),
                    tc.time_sec.max(0.0)
                );
            }
        }
        out.push_str("  </testsuite>\n");
    }

    out.push_str("</testsuites>\n");
    out
}

// ============================================================================
// Unit Tests: RFC 8949 Appendix A Golden Vectors, RFC 8746, JSON & JUnit XML
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc8949_appendix_a_golden_vectors() {
        // Unsigned integers (RFC 8949 Appendix A)
        let uint_cases: &[(u64, &str)] = &[
            (0, "00"),
            (1, "01"),
            (10, "0a"),
            (23, "17"),
            (24, "1818"),
            (25, "1819"),
            (100, "1864"),
            (1000, "1903e8"),
            (1_000_000, "1a000f4240"),
            (1_000_000_000_000, "1b000000e8d4a51000"),
        ];
        for &(val, expected_hex) in uint_cases {
            let mut enc = CborEncoder::new();
            enc.write_uint(val);
            assert_eq!(bytes_to_hex(enc.as_bytes()), expected_hex, "uint {}", val);
        }

        // Negative integers (RFC 8949 Appendix A)
        let neg_cases: &[(i64, &str)] = &[
            (-1, "20"),
            (-10, "29"),
            (-100, "3863"),
            (-1000, "3903e7"),
        ];
        for &(val, expected_hex) in neg_cases {
            let mut enc = CborEncoder::new();
            enc.write_int(val);
            assert_eq!(bytes_to_hex(enc.as_bytes()), expected_hex, "int {}", val);
        }

        // Simple values (false, true, null)
        let mut enc = CborEncoder::new();
        enc.write_bool(false);
        enc.write_bool(true);
        enc.write_null();
        assert_eq!(bytes_to_hex(enc.as_bytes()), "f4f5f6");

        // IEEE-754 single and double precision floats (RFC 8949 Appendix A)
        let mut e_f32_1 = CborEncoder::new();
        e_f32_1.write_f32(100_000.0).unwrap();
        assert_eq!(bytes_to_hex(e_f32_1.as_bytes()), "fa47c35000");

        let mut e_f32_max = CborEncoder::new();
        e_f32_max.write_f32(f32::MAX).unwrap();
        assert_eq!(bytes_to_hex(e_f32_max.as_bytes()), "fa7f7fffff");

        let mut e_f64_1 = CborEncoder::new();
        e_f64_1.write_f64(1.1).unwrap();
        assert_eq!(bytes_to_hex(e_f64_1.as_bytes()), "fb3ff199999999999a");

        let mut e_f64_big = CborEncoder::new();
        e_f64_big.write_f64(1.0e+300).unwrap();
        assert_eq!(bytes_to_hex(e_f64_big.as_bytes()), "fb7e37e43c8800759c");

        let mut e_f64_neg = CborEncoder::new();
        e_f64_neg.write_f64(-4.1).unwrap();
        assert_eq!(bytes_to_hex(e_f64_neg.as_bytes()), "fbc010666666666666");

        // Byte strings & text strings (RFC 8949 Appendix A)
        let mut e_bstr = CborEncoder::new();
        e_bstr.write_bytes(&[0x01, 0x02, 0x03, 0x04]);
        assert_eq!(bytes_to_hex(e_bstr.as_bytes()), "4401020304");

        let mut e_tstr = CborEncoder::new();
        e_tstr.write_text("IETF");
        assert_eq!(bytes_to_hex(e_tstr.as_bytes()), "6449455446");

        let mut e_esc = CborEncoder::new();
        e_esc.write_text("\"\\");
        assert_eq!(bytes_to_hex(e_esc.as_bytes()), "62225c");

        // Nested arrays [1, [2, 3], [4, 5]] (RFC 8949 Appendix A)
        let mut e_arr = CborEncoder::new();
        e_arr.write_array_header(3);
        e_arr.write_uint(1);
        e_arr.write_array_header(2);
        e_arr.write_uint(2);
        e_arr.write_uint(3);
        e_arr.write_array_header(2);
        e_arr.write_uint(4);
        e_arr.write_uint(5);
        assert_eq!(bytes_to_hex(e_arr.as_bytes()), "8301820203820405");

        // Map {"a": 1, "b": [2, 3]} (RFC 8949 Appendix A)
        let mut e_map = CborEncoder::new();
        e_map.write_map_header(2);
        e_map.write_text("a");
        e_map.write_uint(1);
        e_map.write_text("b");
        e_map.write_array_header(2);
        e_map.write_uint(2);
        e_map.write_uint(3);
        assert_eq!(bytes_to_hex(e_map.as_bytes()), "a26161016162820203");
    }

    #[test]
    fn rfc8746_tag85_tag86_and_matrix_round_trip() {
        let mut e85 = CborEncoder::new();
        e85.write_rfc8746_f32_le_array(&[1.0_f32, -2.5_f32]).unwrap();
        assert_eq!(bytes_to_hex(e85.as_bytes()), "d855480000803f000020c0");

        let mut e86 = CborEncoder::new();
        e86.write_rfc8746_f64_le_array(&[1.0_f64]).unwrap();
        assert_eq!(
            bytes_to_hex(e86.as_bytes()),
            "d85648000000000000f03f"
        );

        // 2x3 matrix round-trip in both f32 and f64
        let data = [1.25_f64, -3.5, 0.0, 42.0, -0.125, 7.5];
        let cbor32 = encode_cbor_rfc8746_matrix(&data, 2, 3, true).unwrap();
        let (r32, c32, d32) = decode_cbor_rfc8746_matrix(&cbor32).unwrap();
        assert_eq!((r32, c32), (2, 3));
        assert_eq!(d32, data);

        let cbor64 = encode_cbor_rfc8746_matrix(&data, 2, 3, false).unwrap();
        let (r64, c64, d64) = decode_cbor_rfc8746_matrix(&cbor64).unwrap();
        assert_eq!((r64, c64), (2, 3));
        assert_eq!(d64, data);

        // Non-finite floats strictly rejected
        assert_eq!(
            encode_cbor_rfc8746_matrix(&[f64::NAN], 1, 1, false),
            Err(VuxError::NonFiniteInput)
        );
    }

    #[test]
    fn canonical_json_sorting_escaping_and_finite_guards() {
        let mut m = JsonVal::obj();
        m.insert("zeta".into(), JsonVal::Float(-0.0));
        m.insert("alpha".into(), JsonVal::str_val("a\"b\\c\n\t\x07"));
        m.insert("beta".into(), JsonVal::Int(-42));
        let json = JsonVal::from_obj(m).to_canonical_json().unwrap();
        assert_eq!(
            json,
            "{\"alpha\":\"a\\\"b\\\\c\\n\\t\\u0007\",\"beta\":-42,\"zeta\":0}"
        );
        assert_eq!(
            JsonVal::Float(f64::INFINITY).to_canonical_json(),
            Err(VuxError::NonFiniteInput)
        );
    }

    #[test]
    fn junit_xml_emits_escaped_valid_structure() {
        let suites = vec![JunitSuite {
            name: "ADR<Suite>&1".into(),
            cases: vec![
                JunitCase {
                    classname: "vux.adr".into(),
                    name: "pass_case".into(),
                    time_sec: 0.012,
                    failure_message: None,
                },
                JunitCase {
                    classname: "vux.adr".into(),
                    name: "fail_case".into(),
                    time_sec: 0.005,
                    failure_message: Some("x < 0 & \"bad\"".into()),
                },
            ],
        }];
        let xml = render_junit_xml(&suites);
        assert!(xml.contains("tests=\"2\" failures=\"1\""));
        assert!(xml.contains("ADR&lt;Suite&gt;&amp;1"));
        assert!(xml.contains("&lt; 0 &amp; &quot;bad&quot;"));
    }
}
