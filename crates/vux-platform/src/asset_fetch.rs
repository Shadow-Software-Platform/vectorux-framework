//! SSRF-Hardened Asset URI Validator & Bounded `.spz` Decompression Guard (`VUX-SPEC-12` P6, `R-04`, `R-07`).
//!
//! Strictly enforces:
//! - Scheme allowlist (`https://`, `asset://`, `vuxs://` ONLY; blocks `file://`, `http://`, `ftp://`, `gopher://`, `data:`, etc.).
//! - Zero-leak IPv4/IPv6 CIDR denylist blocking cloud metadata (`169.254.169.254`), loopback (`127/8`, `::1`),
//!   RFC 1918 private ranges (`10/8`, `172.16/12`, `192.168/16`), CGNAT (`100.64/10`), link-local (`fe80::/10`),
//!   unique-local (`fc00::/7`), IPv4-mapped IPv6 (`::ffff:*`), obfuscated integer/hex/octal IPs, `localhost`,
//!   `*.local`, `*.internal`, userinfo (`@`), and `..` traversal.
//! - Streaming `.spz` decompression cap (`MAX_SPZ_UNCOMPRESSED_BYTES = 64 MiB`, `MAX_SPLAT_COUNT = 250_000`)
//!   blocking `.spz` gzip bombs in `< 100 ms` with `0` OOM allocation.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};
use vux_bsp::DecodeBudget;
use vux_splat::spz::parse_spz;

use crate::PlatformError;
use crate::quota::{MAX_SPLAT_COUNT, MAX_SPZ_UNCOMPRESSED_BYTES};

/// Policy governing permitted external/internal asset references in SaaS workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetFetchPolicy {
    pub allow_asset_scheme: bool,
    pub allow_vuxs_scheme: bool,
    pub allow_https: bool,
    /// Optional explicit hostname allowlist for `https://` assets (lowercase FQDN).
    pub allowed_https_hosts: Option<Vec<String>>,
    pub max_spz_uncompressed_bytes: usize,
    pub max_splat_count: usize,
}

impl Default for AssetFetchPolicy {
    fn default() -> Self {
        Self {
            allow_asset_scheme: true,
            allow_vuxs_scheme: true,
            allow_https: true,
            allowed_https_hosts: None,
            max_spz_uncompressed_bytes: MAX_SPZ_UNCOMPRESSED_BYTES,
            max_splat_count: MAX_SPLAT_COUNT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedAssetUri {
    Asset(String),
    Vuxs(String),
    Https { host: String, uri: String },
}

/// Validates an untrusted asset URI against strict SSRF & path-traversal defenses (`R-07`).
pub fn validate_asset_uri(
    uri: &str,
    policy: &AssetFetchPolicy,
) -> Result<ValidatedAssetUri, PlatformError> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err(PlatformError::InvalidPath(String::from(
            "asset URI empty or exceeds 2048 bytes",
        )));
    }
    if trimmed
        .bytes()
        .any(|b| b < 0x20 || b == 0x7f || b == b'\\')
    {
        return Err(PlatformError::InvalidPath(String::from(
            "asset URI contains control character or backslash",
        )));
    }

    let Some((scheme_raw, rest)) = trimmed.split_once("://") else {
        return Err(PlatformError::Forbidden(format!(
            "SSRF guard: asset URI missing allowed scheme (https://, asset://, vuxs://): '{trimmed}'"
        )));
    };
    let scheme = scheme_raw.to_ascii_lowercase();

    match scheme.as_str() {
        "asset" => {
            if !policy.allow_asset_scheme {
                return Err(PlatformError::Forbidden(String::from("asset:// scheme disabled")));
            }
            validate_virtual_asset_path(rest)?;
            Ok(ValidatedAssetUri::Asset(trimmed.to_string()))
        }
        "vuxs" => {
            if !policy.allow_vuxs_scheme {
                return Err(PlatformError::Forbidden(String::from("vuxs:// scheme disabled")));
            }
            validate_virtual_asset_path(rest)?;
            Ok(ValidatedAssetUri::Vuxs(trimmed.to_string()))
        }
        "https" => {
            if !policy.allow_https {
                return Err(PlatformError::Forbidden(String::from("https:// fetch disabled")));
            }
            let (authority, path_and_q) = match rest.find(['/', '?', '#']) {
                Some(idx) => (&rest[..idx], &rest[idx..]),
                None => (rest, ""),
            };
            if authority.is_empty() || authority.contains('@') {
                return Err(PlatformError::Forbidden(String::from(
                    "SSRF guard: empty authority or forbidden userinfo '@' in https:// URI",
                )));
            }
            if path_and_q.contains("..") {
                return Err(PlatformError::InvalidPath(String::from(
                    "SSRF guard: path traversal '..' rejected in https:// URI",
                )));
            }
            let host = extract_and_validate_public_host(authority)?;
            if let Some(ref allowlist) = policy.allowed_https_hosts
                && !allowlist.iter().any(|h| h.eq_ignore_ascii_case(&host))
            {
                return Err(PlatformError::Forbidden(format!(
                    "SSRF guard: host '{host}' not in tenant allowlist"
                )));
            }
            Ok(ValidatedAssetUri::Https {
                host,
                uri: trimmed.to_string(),
            })
        }
        other => Err(PlatformError::Forbidden(format!(
            "SSRF guard: forbidden URI scheme '{other}://' (only https://, asset://, vuxs:// allowed)"
        ))),
    }
}

fn validate_virtual_asset_path(rest: &str) -> Result<(), PlatformError> {
    if rest.is_empty() || rest.starts_with('/') || rest.contains("..") || rest.contains('@') {
        return Err(PlatformError::InvalidPath(format!(
            "unsafe virtual asset path: '{rest}'"
        )));
    }
    for seg in rest.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(PlatformError::InvalidPath(format!(
                "invalid path segment in virtual asset URI: '{rest}'"
            )));
        }
    }
    Ok(())
}

fn extract_and_validate_public_host(authority: &str) -> Result<String, PlatformError> {
    if authority.contains('%') {
        return Err(PlatformError::Forbidden(String::from(
            "SSRF guard: percent-encoding or IPv6 zone ID rejected in authority",
        )));
    }
    let host_raw = if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6_part, tail)) = after_open.split_once(']') else {
            return Err(PlatformError::Forbidden(String::from(
                "SSRF guard: malformed IPv6 bracket authority",
            )));
        };
        if !tail.is_empty() && !tail.starts_with(':') {
            return Err(PlatformError::Forbidden(String::from(
                "SSRF guard: invalid suffix after IPv6 host",
            )));
        }
        if let Some(port_s) = tail.strip_prefix(':')
            && port_s.parse::<u16>().is_err()
        {
            return Err(PlatformError::Forbidden(String::from(
                "SSRF guard: invalid port in authority",
            )));
        }
        let ip6: Ipv6Addr = ipv6_part.parse().map_err(|_| {
            PlatformError::Forbidden(format!("SSRF guard: invalid IPv6 literal '{ipv6_part}'"))
        })?;
        if is_forbidden_ipv6(ip6) {
            return Err(PlatformError::Forbidden(format!(
                "SSRF guard: private/loopback/link-local/mapped IPv6 '{ip6}' blocked"
            )));
        }
        return Ok(format!("[{ip6}]"));
    } else {
        match authority.rsplit_once(':') {
            Some((h, port_s)) => {
                if port_s.parse::<u16>().is_err() {
                    return Err(PlatformError::Forbidden(String::from(
                        "SSRF guard: invalid port number",
                    )));
                }
                h
            }
            None => authority,
        }
    };

    let host = host_raw.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err(PlatformError::Forbidden(String::from(
            "SSRF guard: empty host",
        )));
    }
    // Block internal / cloud metadata hostnames
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host == "metadata"
        || host == "instance-data"
        || host == "metadata.google.internal"
    {
        return Err(PlatformError::Forbidden(format!(
            "SSRF guard: internal/metadata hostname '{host}' blocked"
        )));
    }
    // Block standard IPv4 literal in private/loopback/metadata/reserved CIDRs
    if let Ok(ip4) = host.parse::<Ipv4Addr>() {
        if is_forbidden_ipv4(ip4) {
            return Err(PlatformError::Forbidden(format!(
                "SSRF guard: private/loopback/metadata IPv4 '{ip4}' blocked"
            )));
        }
        return Ok(host);
    }
    // Block obfuscated numeric IPv4 forms (decimal integer `2130706433`, hex `0x7f000001`, octal `0177.0.0.1`, short `127.1`)
    if looks_like_obfuscated_ip(&host) {
        return Err(PlatformError::Forbidden(format!(
            "SSRF guard: obfuscated numeric IP host '{host}' blocked"
        )));
    }
    // Require valid public DNS label syntax with at least one dot
    if !host.contains('.')
        || host
            .split('.')
            .any(|lbl| lbl.is_empty() || !lbl.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    {
        return Err(PlatformError::Forbidden(format!(
            "SSRF guard: non-FQDN or malformed hostname '{host}' blocked"
        )));
    }
    Ok(host)
}

fn looks_like_obfuscated_ip(host: &str) -> bool {
    // Pure digits or 0x hex integer or all segments numeric/hex/octal
    if host.starts_with("0x") || host.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() <= 4
        && parts.iter().all(|p| {
            !p.is_empty()
                && (p.starts_with("0x")
                    && p.len() > 2
                    && p[2..].chars().all(|c| c.is_ascii_hexdigit())
                    || p.chars().all(|c| c.is_ascii_digit()))
        })
    {
        return true;
    }
    false
}

/// Returns `true` for any non-public IPv4 address (loopback, RFC 1918, cloud metadata `169.254/16`, CGNAT, multicast, reserved).
pub fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _d] = ip.octets();
    a == 0 // 0.0.0.0/8
        || a == 10 // 10.0.0.0/8 RFC 1918
        || (a == 100 && (64..=127).contains(&b)) // 100.64.0.0/10 CGNAT
        || a == 127 // 127.0.0.0/8 loopback
        || (a == 169 && b == 254) // 169.254.0.0/16 link-local & cloud metadata (169.254.169.254)
        || (a == 172 && (16..=31).contains(&b)) // 172.16.0.0/12 RFC 1918
        || (a == 192 && b == 0 && (c == 0 || c == 2)) // 192.0.0.0/24, TEST-NET-1
        || (a == 192 && b == 168) // 192.168.0.0/16 RFC 1918
        || (a == 198 && (18..=19).contains(&b)) // 198.18.0.0/15 benchmarking
        || a >= 224 // multicast, reserved, broadcast
}

/// Returns `true` for any non-public IPv6 address (unspecified, loopback, ULA, link-local, multicast, IPv4-mapped/NAT64/6to4/Teredo).
pub fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return true;
    }
    let segs = ip.segments();
    // Unique local fc00::/7 or link-local fe80::/10
    if (segs[0] & 0xfe00) == 0xfc00 || (segs[0] & 0xffc0) == 0xfe80 {
        return true;
    }
    // IPv4-mapped ::ffff:0:0/96 or IPv4-compatible ::/96
    if let Some(ip4) = ip.to_ipv4_mapped().or_else(|| ip.to_ipv4()) {
        return is_forbidden_ipv4(ip4);
    }
    // NAT64 64:ff9b::/96, 6to4 2002::/16, Teredo 2001::/32
    if (segs[0] == 0x0064 && segs[1] == 0xff9b)
        || segs[0] == 0x2002
        || (segs[0] == 0x2001 && segs[1] == 0x0000)
    {
        return true;
    }
    false
}

/// Validates and parses an untrusted `.spz` gzip stream under strict `R-04` bounds
/// (`MAX_SPZ_UNCOMPRESSED_BYTES = 64 MiB`, `MAX_SPLAT_COUNT = 250_000`), blocking
/// gzip decompression bombs deterministically BEFORE full allocation.
pub fn validate_spz_payload_bounded(
    bytes: &[u8],
    policy: &AssetFetchPolicy,
) -> Result<usize, PlatformError> {
    let max_bytes = policy
        .max_spz_uncompressed_bytes
        .min(MAX_SPZ_UNCOMPRESSED_BYTES);
    let max_splats = policy.max_splat_count.min(MAX_SPLAT_COUNT);
    let budget = DecodeBudget {
        max_alloc_bytes: max_bytes,
        max_records: max_splats,
    };
    let cloud = parse_spz(bytes, budget).map_err(|e| {
        let msg = format!("{e:?}");
        if msg.contains("ResourceLimitExceeded")
            || msg.contains("Budget")
            || msg.contains("Overflow")
            || msg.contains("TooLarge")
        {
            PlatformError::PayloadTooLarge(format!("R-04 .spz bomb/budget rejected: {msg}"))
        } else {
            PlatformError::InvalidFormat(format!("invalid .spz payload: {msg}"))
        }
    })?;
    if cloud.splats.len() > max_splats {
        return Err(PlatformError::PayloadTooLarge(format!(
            "R-04 .spz splat count {} exceeds cap {max_splats}",
            cloud.splats.len()
        )));
    }
    Ok(cloud.splats.len())
}
