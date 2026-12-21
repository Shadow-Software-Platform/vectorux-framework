//! `.vuxproj/` Local & SaaS Project Store with SHA-256 Hash-Chained WAL & Atomic Crash Recovery
//! (`VUX-SPEC-12` Phase `P4.1`).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use vux_math::sha256;

use crate::PlatformError;

/// Canonical `.vuxproj/` schema version (`VUX-SPEC-12` P1/P4).
pub const PROJECT_SCHEMA_VERSION: u16 = 2;
/// Genesis `prev_hash` for sequence #1 in `wal/journal.ndjson`.
pub const WAL_GENESIS_PREV_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// Project manifest persisted atomically at `.vuxproj/manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectManifest {
    pub schema_version: u16,
    pub min_supported_schema: u16,
    pub project_id: String,
    pub name: String,
    pub created_at_ms: u64,
}

/// Single SHA-256 hash-chained WAL record stored as one canonical JSON line in `.vuxproj/wal/journal.ndjson`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalRecord {
    pub seq: u64,
    pub prev_hash: String,
    pub hash: String,
    pub timestamp_ms: u64,
    pub actor: String,
    pub op: String,
    pub path: String,
    pub payload_sha256: String,
}

/// Result of verifying the complete SHA-256 WAL chain.
#[derive(Debug, Clone, PartialEq)]
pub struct WalVerificationReport {
    pub valid: bool,
    pub record_count: u64,
    pub last_seq: u64,
    pub head_sha256: String,
    pub elapsed_ms: f64,
}

/// Result of crash recovery (removing leftover `.vuxtmp` files and truncating any partial/corrupt tail line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalRecoveryReport {
    pub recovered_seq: u64,
    pub head_sha256: String,
    pub truncated_tail_bytes: usize,
    pub cleaned_tmp_files: usize,
    pub elapsed_ms_x100: u64,
}

/// Clean-room lowercase hex SHA-256 helper.
pub fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(bytes);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn json_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn extract_json_string(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = line.find(&needle)? + needle.len();
    let mut out = String::new();
    let mut esc = false;
    for ch in line[start..].chars() {
        if esc {
            match ch {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                other => out.push(other),
            }
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_json_u64(line: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\":");
    let start = line.find(&needle)? + needle.len();
    let rest = line[start..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<u64>().ok()
}

/// Validates a project-relative POSIX path, blocking zip-slip (`..`), absolute paths, Windows
/// drive letters/backslashes, NUL bytes, and reserved `.vuxproj` internal prefixes.
pub fn validate_rel_path(rel: &str) -> Result<String, PlatformError> {
    if rel.is_empty() || rel.len() > 256 {
        return Err(PlatformError::InvalidPath(format!(
            "relative path length invalid: '{}'",
            rel
        )));
    }
    if rel.starts_with('/') || rel.starts_with('\\') || rel.contains('\\') || rel.contains('\0') {
        return Err(PlatformError::InvalidPath(format!(
            "absolute/backslash/NUL path rejected: '{}'",
            rel
        )));
    }
    if rel.len() >= 2 && rel.as_bytes()[1] == b':' {
        return Err(PlatformError::InvalidPath(format!(
            "drive-prefixed path rejected: '{}'",
            rel
        )));
    }
    let mut cleaned_segs: Vec<&str> = Vec::new();
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PlatformError::InvalidPath(format!(
                "path traversal/empty segment rejected: '{}'",
                rel
            )));
        }
        if seg.bytes().any(|b| b < 0x20 || b == b':' || b == b'*' || b == b'?' || b == b'"' || b == b'<' || b == b'>' || b == b'|') {
            return Err(PlatformError::InvalidPath(format!(
                "unsafe path character in '{}'",
                rel
            )));
        }
        cleaned_segs.push(seg);
    }
    Ok(cleaned_segs.join("/"))
}

/// Atomic crash-safe write: creates `<path>.vuxtmp`, writes all bytes, calls `sync_all()`,
/// and renames into `<path>`.
pub fn atomic_write_file(path: &Path, bytes: &[u8]) -> Result<(), PlatformError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| PlatformError::Io(format!("create_dir_all '{}': {e}", parent.display())))?;
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| PlatformError::InvalidPath(path.display().to_string()))?;
    let tmp_path = path.with_file_name(format!("{file_name}.vuxtmp"));
    {
        let mut f = File::create(&tmp_path)
            .map_err(|e| PlatformError::Io(format!("create '{}': {e}", tmp_path.display())))?;
        f.write_all(bytes)
            .map_err(|e| PlatformError::Io(format!("write '{}': {e}", tmp_path.display())))?;
        f.sync_all()
            .map_err(|e| PlatformError::Io(format!("sync_all '{}': {e}", tmp_path.display())))?;
    }
    // Windows fs::rename replaces existing files on NTFS via MoveFileExW; remove fallback if needed.
    if let Err(e) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let _ = fs::remove_file(path);
            fs::rename(&tmp_path, path).map_err(|e2| {
                PlatformError::Io(format!(
                    "atomic rename '{}' -> '{}': {e2}",
                    tmp_path.display(),
                    path.display()
                ))
            })?;
        } else {
            return Err(PlatformError::Io(format!(
                "atomic rename '{}' -> '{}': {e}",
                tmp_path.display(),
                path.display()
            )));
        }
    }
    Ok(())
}

impl WalRecord {
    pub fn compute_hash(
        seq: u64,
        prev_hash: &str,
        timestamp_ms: u64,
        actor: &str,
        op: &str,
        path: &str,
        payload_sha256: &str,
    ) -> String {
        let canonical = format!(
            "vux-wal-v2|{seq}|{prev_hash}|{timestamp_ms}|{actor}|{op}|{path}|{payload_sha256}"
        );
        sha256_hex(canonical.as_bytes())
    }

    pub fn to_json_line(&self) -> String {
        format!(
            "{{\"seq\":{},\"prev_hash\":\"{}\",\"hash\":\"{}\",\"timestamp_ms\":{},\"actor\":\"{}\",\"op\":\"{}\",\"path\":\"{}\",\"payload_sha256\":\"{}\"}}",
            self.seq,
            json_escape(&self.prev_hash),
            json_escape(&self.hash),
            self.timestamp_ms,
            json_escape(&self.actor),
            json_escape(&self.op),
            json_escape(&self.path),
            json_escape(&self.payload_sha256),
        )
    }

    pub fn parse_json_line(line: &str) -> Result<Self, PlatformError> {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
            return Err(PlatformError::InvalidFormat(String::from(
                "truncated or malformed WAL JSON record",
            )));
        }
        let seq = extract_json_u64(trimmed, "seq")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL seq")))?;
        let prev_hash = extract_json_string(trimmed, "prev_hash")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL prev_hash")))?;
        let hash = extract_json_string(trimmed, "hash")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL hash")))?;
        let timestamp_ms = extract_json_u64(trimmed, "timestamp_ms")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL timestamp_ms")))?;
        let actor = extract_json_string(trimmed, "actor")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL actor")))?;
        let op = extract_json_string(trimmed, "op")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL op")))?;
        let path = extract_json_string(trimmed, "path")
            .ok_or_else(|| PlatformError::InvalidFormat(String::from("missing WAL path")))?;
        let payload_sha256 = extract_json_string(trimmed, "payload_sha256").ok_or_else(|| {
            PlatformError::InvalidFormat(String::from("missing WAL payload_sha256"))
        })?;
        Ok(Self {
            seq,
            prev_hash,
            hash,
            timestamp_ms,
            actor,
            op,
            path,
            payload_sha256,
        })
    }
}

/// Manages one `.vuxproj/` project workspace with hash-chained WAL and atomic file storage.
#[derive(Debug, Clone)]
pub struct ProjectStore {
    root: PathBuf,
}

impl ProjectStore {
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn meta_dir(&self) -> PathBuf {
        self.root.join(".vuxproj")
    }

    pub fn manifest_path(&self) -> PathBuf {
        self.meta_dir().join("manifest.json")
    }

    pub fn wal_path(&self) -> PathBuf {
        self.meta_dir().join("wal").join("journal.ndjson")
    }

    pub fn files_dir(&self) -> PathBuf {
        self.meta_dir().join("files")
    }

    /// Initializes a new `.vuxproj/` project store with genesis WAL record #1.
    pub fn init(root: &Path, project_id: &str, name: &str) -> Result<Self, PlatformError> {
        fs::create_dir_all(root.join(".vuxproj").join("wal"))
            .map_err(|e| PlatformError::Io(format!("mkdir wal: {e}")))?;
        fs::create_dir_all(root.join(".vuxproj").join("files"))
            .map_err(|e| PlatformError::Io(format!("mkdir files: {e}")))?;
        let store = Self {
            root: root.to_path_buf(),
        };
        let manifest = ProjectManifest {
            schema_version: PROJECT_SCHEMA_VERSION,
            min_supported_schema: PROJECT_SCHEMA_VERSION,
            project_id: project_id.to_string(),
            name: name.to_string(),
            created_at_ms: now_epoch_ms(),
        };
        let manifest_json = format!(
            "{{\n  \"schema_version\": {},\n  \"min_supported_schema\": {},\n  \"project_id\": \"{}\",\n  \"name\": \"{}\",\n  \"created_at_ms\": {}\n}}\n",
            manifest.schema_version,
            manifest.min_supported_schema,
            json_escape(&manifest.project_id),
            json_escape(&manifest.name),
            manifest.created_at_ms,
        );
        atomic_write_file(&store.manifest_path(), manifest_json.as_bytes())?;
        if !store.wal_path().exists() {
            atomic_write_file(&store.wal_path(), b"")?;
            store.append_wal("system", "project.init", "manifest.json", manifest_json.as_bytes())?;
        }
        Ok(store)
    }

    /// Opens an existing `.vuxproj/` store.
    pub fn open(root: &Path) -> Result<Self, PlatformError> {
        let store = Self {
            root: root.to_path_buf(),
        };
        if !store.manifest_path().is_file() {
            return Err(PlatformError::NotFound(format!(
                "missing .vuxproj/manifest.json in '{}'",
                root.display()
            )));
        }
        Ok(store)
    }

    pub fn read_manifest(&self) -> Result<ProjectManifest, PlatformError> {
        let raw = fs::read_to_string(self.manifest_path())
            .map_err(|e| PlatformError::Io(format!("read manifest: {e}")))?;
        Ok(ProjectManifest {
            schema_version: extract_json_u64(&raw, "schema_version").unwrap_or(2) as u16,
            min_supported_schema: extract_json_u64(&raw, "min_supported_schema").unwrap_or(2)
                as u16,
            project_id: extract_json_string(&raw, "project_id")
                .unwrap_or_else(|| String::from("default")),
            name: extract_json_string(&raw, "name")
                .unwrap_or_else(|| String::from("VectorUX Project")),
            created_at_ms: extract_json_u64(&raw, "created_at_ms").unwrap_or(0),
        })
    }

    /// Atomically writes a project file under `.vuxproj/files/<rel>` and appends a SHA-256 WAL entry.
    pub fn write_project_file(
        &self,
        actor: &str,
        rel_path: &str,
        bytes: &[u8],
    ) -> Result<WalRecord, PlatformError> {
        let clean = validate_rel_path(rel_path)?;
        let abs = self.files_dir().join(&clean);
        atomic_write_file(&abs, bytes)?;
        self.append_wal(actor, "file.write", &clean, bytes)
    }

    /// Reads a project file under `.vuxproj/files/<rel>` with strict path confinement.
    pub fn read_project_file(&self, rel_path: &str) -> Result<Vec<u8>, PlatformError> {
        let clean = validate_rel_path(rel_path)?;
        let abs = self.files_dir().join(&clean);
        if !abs.is_file() {
            return Err(PlatformError::NotFound(format!("file '{clean}' not found")));
        }
        fs::read(&abs).map_err(|e| PlatformError::Io(format!("read '{clean}': {e}")))
    }

    /// Lists all files inside `.vuxproj/files/` sorted deterministically by POSIX relative path.
    pub fn collect_all_files(&self) -> Result<BTreeMap<String, Vec<u8>>, PlatformError> {
        let mut out = BTreeMap::new();
        let base = self.files_dir();
        if !base.is_dir() {
            return Ok(out);
        }
        collect_files_rec(&base, &base, &mut out)?;
        Ok(out)
    }

    /// Appends one cryptographically chained WAL record and `sync_all()`s the journal.
    pub fn append_wal(
        &self,
        actor: &str,
        op: &str,
        path: &str,
        payload: &[u8],
    ) -> Result<WalRecord, PlatformError> {
        let report = self.verify_wal_chain()?;
        let next_seq = report.last_seq.saturating_add(1);
        let prev_hash = if report.last_seq == 0 {
            WAL_GENESIS_PREV_HASH.to_string()
        } else {
            report.head_sha256
        };
        let ts = now_epoch_ms();
        let payload_sha256 = sha256_hex(payload);
        let hash = WalRecord::compute_hash(next_seq, &prev_hash, ts, actor, op, path, &payload_sha256);
        let rec = WalRecord {
            seq: next_seq,
            prev_hash,
            hash,
            timestamp_ms: ts,
            actor: actor.to_string(),
            op: op.to_string(),
            path: path.to_string(),
            payload_sha256,
        };
        let mut line = rec.to_json_line();
        line.push('\n');
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.wal_path())
            .map_err(|e| PlatformError::Io(format!("open WAL: {e}")))?;
        f.write_all(line.as_bytes())
            .map_err(|e| PlatformError::Io(format!("append WAL: {e}")))?;
        f.sync_all()
            .map_err(|e| PlatformError::Io(format!("sync WAL: {e}")))?;
        Ok(rec)
    }

    /// Verifies the entire SHA-256 hash chain in `.vuxproj/wal/journal.ndjson`.
    pub fn verify_wal_chain(&self) -> Result<WalVerificationReport, PlatformError> {
        let t0 = Instant::now();
        let wp = self.wal_path();
        if !wp.exists() {
            return Ok(WalVerificationReport {
                valid: true,
                record_count: 0,
                last_seq: 0,
                head_sha256: WAL_GENESIS_PREV_HASH.to_string(),
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
            });
        }
        let raw = fs::read_to_string(&wp)
            .map_err(|e| PlatformError::Io(format!("read WAL: {e}")))?;
        let mut expected_seq = 1u64;
        let mut prev_hash = WAL_GENESIS_PREV_HASH.to_string();
        let mut count = 0u64;

        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let rec = WalRecord::parse_json_line(line)?;
            if rec.seq != expected_seq {
                return Err(PlatformError::WalSequenceGap {
                    expected: expected_seq,
                    actual: rec.seq,
                });
            }
            if rec.prev_hash != prev_hash {
                return Err(PlatformError::WalHashMismatch {
                    seq: rec.seq,
                    expected: prev_hash,
                    actual: rec.prev_hash,
                });
            }
            let recomputed = WalRecord::compute_hash(
                rec.seq,
                &rec.prev_hash,
                rec.timestamp_ms,
                &rec.actor,
                &rec.op,
                &rec.path,
                &rec.payload_sha256,
            );
            if recomputed != rec.hash {
                return Err(PlatformError::WalHashMismatch {
                    seq: rec.seq,
                    expected: recomputed,
                    actual: rec.hash,
                });
            }
            prev_hash = rec.hash;
            expected_seq += 1;
            count += 1;
        }

        Ok(WalVerificationReport {
            valid: true,
            record_count: count,
            last_seq: count,
            head_sha256: prev_hash,
            elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        })
    }

    /// Crash-recovery routine (`SIGKILL` mid-write `.vuxtmp` + truncated WAL tail record):
    /// Removes orphaned `.vuxtmp` files, truncates any incomplete/corrupt trailing WAL bytes back
    /// to the last cryptographically valid SHA-256 record, and re-verifies in `< 50 ms`.
    pub fn recover_from_crash(&self) -> Result<WalRecoveryReport, PlatformError> {
        let t0 = Instant::now();
        let cleaned_tmp_files = clean_tmp_files_rec(&self.meta_dir())?;

        let wp = self.wal_path();
        let raw_bytes = if wp.is_file() {
            fs::read(&wp).map_err(|e| PlatformError::Io(format!("read WAL for recovery: {e}")))?
        } else {
            Vec::new()
        };

        let mut valid_lines: Vec<String> = Vec::new();
        let mut valid_byte_len = 0usize;
        let mut expected_seq = 1u64;
        let mut prev_hash = WAL_GENESIS_PREV_HASH.to_string();

        // Split by '\n' preserving exact byte accounting; stop at the first corrupt/partial tail record.
        let mut cursor = 0usize;
        while cursor < raw_bytes.len() {
            let nl_rel = raw_bytes[cursor..].iter().position(|&b| b == b'\n');
            let (line_bytes, next_cursor) = match nl_rel {
                Some(rel) => (&raw_bytes[cursor..cursor + rel], cursor + rel + 1),
                None => (&raw_bytes[cursor..], raw_bytes.len()),
            };
            let Ok(line_str) = core::str::from_utf8(line_bytes) else {
                break;
            };
            if line_str.trim().is_empty() {
                cursor = next_cursor;
                continue;
            }
            let Ok(rec) = WalRecord::parse_json_line(line_str) else {
                break;
            };
            let recomputed = WalRecord::compute_hash(
                rec.seq,
                &rec.prev_hash,
                rec.timestamp_ms,
                &rec.actor,
                &rec.op,
                &rec.path,
                &rec.payload_sha256,
            );
            if rec.seq != expected_seq || rec.prev_hash != prev_hash || recomputed != rec.hash {
                break;
            }
            prev_hash = rec.hash;
            expected_seq += 1;
            valid_lines.push(line_str.trim().to_string());
            valid_byte_len = next_cursor;
            cursor = next_cursor;
        }

        let truncated_tail_bytes = raw_bytes.len().saturating_sub(valid_byte_len);
        if truncated_tail_bytes > 0 {
            let mut repaired = String::new();
            for l in &valid_lines {
                repaired.push_str(l);
                repaired.push('\n');
            }
            atomic_write_file(&wp, repaired.as_bytes())?;
        }

        let verify = self.verify_wal_chain()?;
        let elapsed_ms_x100 = (t0.elapsed().as_secs_f64() * 100_000.0) as u64;
        Ok(WalRecoveryReport {
            recovered_seq: verify.last_seq,
            head_sha256: verify.head_sha256,
            truncated_tail_bytes,
            cleaned_tmp_files,
            elapsed_ms_x100,
        })
    }
}

fn collect_files_rec(
    base: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), PlatformError> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| PlatformError::Io(format!("read_dir '{}': {e}", dir.display())))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();
    for p in entries {
        let meta = fs::symlink_metadata(&p)
            .map_err(|e| PlatformError::Io(format!("stat '{}': {e}", p.display())))?;
        if meta.file_type().is_symlink() {
            return Err(PlatformError::InvalidPath(format!(
                "symlink rejected inside project store: '{}'",
                p.display()
            )));
        }
        if meta.is_dir() {
            collect_files_rec(base, &p, out)?;
        } else if meta.is_file() {
            let rel = p
                .strip_prefix(base)
                .map_err(|e| PlatformError::InvalidPath(e.to_string()))?;
            let norm = rel.to_string_lossy().replace('\\', "/");
            if norm.ends_with(".vuxtmp") {
                continue;
            }
            let clean = validate_rel_path(&norm)?;
            let data = fs::read(&p)
                .map_err(|e| PlatformError::Io(format!("read '{}': {e}", p.display())))?;
            out.insert(clean, data);
        }
    }
    Ok(())
}

fn clean_tmp_files_rec(dir: &Path) -> Result<usize, PlatformError> {
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut removed = 0usize;
    let entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| PlatformError::Io(format!("read_dir '{}': {e}", dir.display())))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    for p in entries {
        if p.is_dir() {
            removed += clean_tmp_files_rec(&p)?;
        } else if p.is_file()
            && p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.ends_with(".vuxtmp"))
        {
            fs::remove_file(&p)
                .map_err(|e| PlatformError::Io(format!("remove tmp '{}': {e}", p.display())))?;
            removed += 1;
        }
    }
    Ok(removed)
}
