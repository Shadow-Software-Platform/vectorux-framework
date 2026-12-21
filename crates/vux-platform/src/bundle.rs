//! Deterministic `.vuxbundle` Archive Codec (`VUX-SPEC-12` Phase `P4.1`, Risks `R-04`, `R-07`, `R-11`).
//!
//! Uses clean-room `vux-splat::gzip` (`compress_gzip` / `decompress_gzip`) with:
//! - Hard decompression bomb limit (`MAX_BUNDLE_UNCOMPRESSED_BYTES = 64 MiB`).
//! - Strict pre-extraction validation of EVERY relative path (zip-slip `../../`, absolute paths,
//!   backslashes, drive letters, NUL bytes) AND EVERY per-file + root SHA-256 BEFORE writing
//!   a single byte to disk (`0` bytes written on ANY invalid or malicious bundle!).
//! - Explicit `v2 -> v1` downgrade guard (`ERR_BUNDLE_DOWNGRADE_UNSUPPORTED`).

use std::collections::BTreeMap;
use std::path::Path;

use vux_math::sha256;
use vux_splat::gzip::{compress_gzip, decompress_gzip};

use crate::PlatformError;
use crate::project_store::{ProjectStore, atomic_write_file, sha256_hex, validate_rel_path};

/// 8-byte magic header for deterministic `.vuxbundle` archives.
pub const BUNDLE_MAGIC: &[u8; 8] = b"VUXBUNDL";
/// Current `.vuxbundle` archive schema version (`2`).
pub const BUNDLE_SCHEMA_VERSION: u16 = 2;
/// Hard ceiling on uncompressed `.vuxbundle` payload (`64 MiB`, blocks `100 MiB` bombs!).
pub const MAX_BUNDLE_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;
/// Maximum file entries allowed in a single `.vuxbundle`.
pub const MAX_BUNDLE_ENTRIES: usize = 4_096;

/// Single validated file entry inside a `.vuxbundle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleEntry {
    pub path: String,
    pub sha256: [u8; 32],
    pub bytes: Vec<u8>,
}

/// Parsed in-memory deterministic `.vuxbundle` representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedBundle {
    pub schema_version: u16,
    pub flags: u16,
    pub entries: Vec<BundleEntry>,
    pub root_sha256: [u8; 32],
}

/// Machine-readable report returned by [`export_bundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleExportReport {
    pub schema_version: u16,
    pub entry_count: usize,
    pub uncompressed_bytes: usize,
    pub compressed_bytes: usize,
    pub root_sha256: String,
    pub bundle_sha256: String,
}

/// Machine-readable report returned by [`import_bundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleImportReport {
    pub schema_version: u16,
    pub imported_files: usize,
    pub total_bytes_written: usize,
    pub root_sha256: String,
}

/// Deterministic structural diff between two `.vuxbundle` archives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub modified: Vec<String>,
    pub unchanged: Vec<String>,
}

/// Validates a bundle-relative path (alias to [`validate_rel_path`]).
pub fn validate_bundle_rel_path(rel: &str) -> Result<String, PlatformError> {
    validate_rel_path(rel)
}

fn compute_root_sha256(entries: &[BundleEntry]) -> [u8; 32] {
    let mut buf = Vec::new();
    for e in entries {
        buf.extend_from_slice(&(e.path.len() as u32).to_le_bytes());
        buf.extend_from_slice(e.path.as_bytes());
        buf.extend_from_slice(&(e.bytes.len() as u64).to_le_bytes());
        buf.extend_from_slice(&e.sha256);
    }
    sha256(&buf)
}

/// Encodes a deterministic sorted map of `(rel_path -> bytes)` into a gzip-compressed `.vuxbundle`.
pub fn encode_bundle_from_map(
    files: &BTreeMap<String, Vec<u8>>,
    schema_version: u16,
) -> Result<(Vec<u8>, BundleExportReport), PlatformError> {
    if files.len() > MAX_BUNDLE_ENTRIES {
        return Err(PlatformError::PayloadTooLarge(format!(
            "bundle entry count {} exceeds MAX_BUNDLE_ENTRIES ({MAX_BUNDLE_ENTRIES})",
            files.len()
        )));
    }
    let mut entries = Vec::with_capacity(files.len());
    let mut raw = Vec::new();
    raw.extend_from_slice(BUNDLE_MAGIC);
    raw.extend_from_slice(&schema_version.to_le_bytes());
    raw.extend_from_slice(&0u16.to_le_bytes());
    raw.extend_from_slice(&(files.len() as u32).to_le_bytes());

    for (rel, data) in files {
        let clean = validate_bundle_rel_path(rel)?;
        let digest = sha256(data);
        raw.extend_from_slice(&(clean.len() as u32).to_le_bytes());
        raw.extend_from_slice(clean.as_bytes());
        raw.extend_from_slice(&(data.len() as u64).to_le_bytes());
        raw.extend_from_slice(&digest);
        raw.extend_from_slice(data);
        if raw.len() + 32 > MAX_BUNDLE_UNCOMPRESSED_BYTES {
            return Err(PlatformError::PayloadTooLarge(format!(
                "bundle uncompressed size exceeds {MAX_BUNDLE_UNCOMPRESSED_BYTES} B"
            )));
        }
        entries.push(BundleEntry {
            path: clean,
            sha256: digest,
            bytes: data.clone(),
        });
    }
    let root_sha = compute_root_sha256(&entries);
    raw.extend_from_slice(&root_sha);

    let compressed = compress_gzip(&raw)
        .map_err(|e| PlatformError::InvalidFormat(format!("gzip compress failed: {e:?}")))?;
    let report = BundleExportReport {
        schema_version,
        entry_count: entries.len(),
        uncompressed_bytes: raw.len(),
        compressed_bytes: compressed.len(),
        root_sha256: hex_32(&root_sha),
        bundle_sha256: sha256_hex(&compressed),
    };
    Ok((compressed, report))
}

/// Exports a `.vuxproj/` project store into deterministic `.vuxbundle` bytes.
pub fn export_bundle(
    project_dir: &Path,
    compat_export_v1: bool,
) -> Result<(Vec<u8>, BundleExportReport), PlatformError> {
    let store = ProjectStore::open(project_dir)?;
    let files = store.collect_all_files()?;
    let ver = if compat_export_v1 {
        1
    } else {
        BUNDLE_SCHEMA_VERSION
    };
    encode_bundle_from_map(&files, ver)
}

/// Strictly parses & verifies a `.vuxbundle` completely in memory BEFORE touching the filesystem!
pub fn parse_bundle(compressed_bytes: &[u8]) -> Result<ParsedBundle, PlatformError> {
    let raw = decompress_gzip(compressed_bytes, MAX_BUNDLE_UNCOMPRESSED_BYTES).map_err(|e| {
        let msg = format!("{e:?}");
        if msg.contains("Overflow") || msg.contains("Limit") || msg.contains("TooLarge") {
            PlatformError::PayloadTooLarge(format!(
                "bundle gzip expansion exceeds MAX_BUNDLE_UNCOMPRESSED_BYTES ({MAX_BUNDLE_UNCOMPRESSED_BYTES}): {msg}"
            ))
        } else {
            PlatformError::InvalidFormat(format!("bundle gzip decode failed: {msg}"))
        }
    })?;

    if raw.len() < 16 + 32 || &raw[0..8] != BUNDLE_MAGIC {
        return Err(PlatformError::InvalidFormat(String::from(
            "invalid .vuxbundle magic header",
        )));
    }
    let schema_version = u16::from_le_bytes([raw[8], raw[9]]);
    let flags = u16::from_le_bytes([raw[10], raw[11]]);
    let entry_count = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]) as usize;
    if schema_version == 0 || schema_version > BUNDLE_SCHEMA_VERSION {
        return Err(PlatformError::InvalidFormat(format!(
            "unsupported .vuxbundle schema_version {schema_version}"
        )));
    }
    if entry_count > MAX_BUNDLE_ENTRIES {
        return Err(PlatformError::PayloadTooLarge(format!(
            "bundle entry_count {entry_count} exceeds MAX_BUNDLE_ENTRIES ({MAX_BUNDLE_ENTRIES})"
        )));
    }

    let body_end = raw.len() - 32;
    let mut expected_root = [0u8; 32];
    expected_root.copy_from_slice(&raw[body_end..]);

    let mut pos = 16usize;
    let mut entries = Vec::with_capacity(entry_count);
    for _ in 0..entry_count {
        if pos + 4 > body_end {
            return Err(PlatformError::InvalidFormat(String::from(
                "truncated bundle path length",
            )));
        }
        let path_len = u32::from_le_bytes([raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]]) as usize;
        pos += 4;
        if path_len == 0 || path_len > 256 || pos + path_len + 8 + 32 > body_end {
            return Err(PlatformError::InvalidFormat(String::from(
                "invalid or truncated bundle entry header",
            )));
        }
        let path_str = core::str::from_utf8(&raw[pos..pos + path_len])
            .map_err(|_| PlatformError::InvalidPath(String::from("non-UTF8 bundle path")))?;
        // CRITICAL: reject zip-slip (`../../`), absolute paths, drive letters BEFORE any disk I/O!
        let clean_path = validate_bundle_rel_path(path_str)?;
        pos += path_len;

        let data_len = u64::from_le_bytes([
            raw[pos],
            raw[pos + 1],
            raw[pos + 2],
            raw[pos + 3],
            raw[pos + 4],
            raw[pos + 5],
            raw[pos + 6],
            raw[pos + 7],
        ]) as usize;
        pos += 8;

        let mut file_sha = [0u8; 32];
        file_sha.copy_from_slice(&raw[pos..pos + 32]);
        pos += 32;

        if pos.saturating_add(data_len) > body_end {
            return Err(PlatformError::InvalidFormat(String::from(
                "truncated bundle entry bytes",
            )));
        }
        let data = raw[pos..pos + data_len].to_vec();
        pos += data_len;

        let actual_sha = sha256(&data);
        if actual_sha != file_sha {
            return Err(PlatformError::InvalidFormat(format!(
                "bundle entry '{clean_path}' SHA-256 mismatch"
            )));
        }
        entries.push(BundleEntry {
            path: clean_path,
            sha256: file_sha,
            bytes: data,
        });
    }

    if pos != body_end {
        return Err(PlatformError::InvalidFormat(String::from(
            "trailing unconsumed bytes in .vuxbundle",
        )));
    }
    let computed_root = compute_root_sha256(&entries);
    if computed_root != expected_root {
        return Err(PlatformError::InvalidFormat(String::from(
            "bundle manifest root SHA-256 mismatch",
        )));
    }

    Ok(ParsedBundle {
        schema_version,
        flags,
        entries,
        root_sha256: computed_root,
    })
}

/// Atomically imports a validated `.vuxbundle` into `dest_dir` (creating/updating `.vuxproj/`).
///
/// Security guarantee: validates ENTIRE archive in memory first; on ANY zip-slip path,
/// decompression bomb, hash mismatch, or unsupported downgrade (`v2 -> v1`), writes **0 bytes**
/// to disk!
pub fn import_bundle(
    compressed_bytes: &[u8],
    dest_dir: &Path,
    target_schema: u16,
    compat_export_v1: bool,
) -> Result<BundleImportReport, PlatformError> {
    let parsed = parse_bundle(compressed_bytes)?;
    if parsed.schema_version > target_schema && !compat_export_v1 {
        return Err(PlatformError::BundleDowngradeUnsupported {
            bundle_schema: parsed.schema_version,
            target_schema,
        });
    }

    let store = if dest_dir.join(".vuxproj").join("manifest.json").is_file() {
        ProjectStore::open(dest_dir)?
    } else {
        ProjectStore::init(dest_dir, "imported", "Imported VectorUX Bundle")?
    };

    let mut total_written = 0usize;
    for entry in &parsed.entries {
        let abs = store.files_dir().join(&entry.path);
        atomic_write_file(&abs, &entry.bytes)?;
        store.append_wal("bundle.import", "file.import", &entry.path, &entry.bytes)?;
        total_written += entry.bytes.len();
    }

    Ok(BundleImportReport {
        schema_version: parsed.schema_version,
        imported_files: parsed.entries.len(),
        total_bytes_written: total_written,
        root_sha256: hex_32(&parsed.root_sha256),
    })
}

/// Computes a deterministic diff between two `.vuxbundle` archives.
pub fn diff_bundles(a_bytes: &[u8], b_bytes: &[u8]) -> Result<BundleDiff, PlatformError> {
    let a = parse_bundle(a_bytes)?;
    let b = parse_bundle(b_bytes)?;
    let map_a: BTreeMap<&str, [u8; 32]> = a.entries.iter().map(|e| (e.path.as_str(), e.sha256)).collect();
    let map_b: BTreeMap<&str, [u8; 32]> = b.entries.iter().map(|e| (e.path.as_str(), e.sha256)).collect();

    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut modified = Vec::new();
    let mut unchanged = Vec::new();

    for (&path, &sha_b) in &map_b {
        match map_a.get(path) {
            None => added.push(path.to_string()),
            Some(&sha_a) if sha_a != sha_b => modified.push(path.to_string()),
            Some(_) => unchanged.push(path.to_string()),
        }
    }
    for &path in map_a.keys() {
        if !map_b.contains_key(path) {
            removed.push(path.to_string());
        }
    }
    Ok(BundleDiff {
        added,
        removed,
        modified,
        unchanged,
    })
}

fn hex_32(d: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for &b in d {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}
