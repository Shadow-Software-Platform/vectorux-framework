//! Asymmetric Ed25519 (`RFC 8032`) Capability Auth, `kid` Key Rotation, `jti` Deny-List,
//! Per-Principal `token_epoch` Revocation & `±30 s` Clock-Skew Bounds (`VUX-SPEC-12` P5.2, `R-01`).
//!
//! Uses vetted constant-time `ed25519-dalek` strictly in Ring-3 `vux-platform` — NEVER custom Curve25519.
//! Stateless SaaS worker pods hold only `KeyRing` public verifying keys; only the auth issuer holds signing keys.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use vux_math::sha256;

use crate::PlatformError;
use crate::rbac::Role;

/// Normative `±30 s` clock-skew tolerance (`VUX-SPEC-12` `R-01`).
pub const MAX_CLOCK_SKEW_SECS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct TokenHeader {
    alg: String,
    typ: String,
    kid: String,
}

/// Signed capability claims embedded inside every SaaS Ed25519 bearer token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: String,
    pub tenant_id: String,
    pub role: Role,
    pub kid: String,
    pub jti: String,
    pub token_epoch: u64,
    pub iat: u64,
    pub exp: u64,
}

/// Public-key verification ring keyed by `kid` (`Key ID`) for zero-downtime key rotation.
#[derive(Debug, Clone, Default)]
pub struct KeyRing {
    keys: BTreeMap<String, VerifyingKey>,
}

impl KeyRing {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, kid: impl Into<String>, key: VerifyingKey) {
        self.keys.insert(kid.into(), key);
    }

    pub fn remove(&mut self, kid: &str) -> bool {
        self.keys.remove(kid).is_some()
    }

    pub fn get(&self, kid: &str) -> Option<&VerifyingKey> {
        self.keys.get(kid)
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

/// Auth-service Ed25519 signing issuer supporting live `kid` key rotation.
#[derive(Debug, Clone)]
pub struct Ed25519Issuer {
    active_kid: String,
    signing_key: SigningKey,
    public_ring: KeyRing,
}

impl Ed25519Issuer {
    /// Constructs a deterministic issuer from an explicit 32-byte Ed25519 seed.
    pub fn from_seed(kid: impl Into<String>, seed: [u8; 32]) -> Self {
        let kid_s = kid.into();
        let signing_key = SigningKey::from_bytes(&seed);
        let mut public_ring = KeyRing::new();
        public_ring.insert(kid_s.clone(), signing_key.verifying_key());
        Self {
            active_kid: kid_s,
            signing_key,
            public_ring,
        }
    }

    pub fn active_kid(&self) -> &str {
        &self.active_kid
    }

    /// Rotates active signing key to `new_kid` while preserving prior public keys in `public_ring`
    /// until retired via `retire_key`.
    pub fn rotate_key(&mut self, new_kid: impl Into<String>, new_seed: [u8; 32]) {
        let kid_s = new_kid.into();
        self.signing_key = SigningKey::from_bytes(&new_seed);
        self.public_ring
            .insert(kid_s.clone(), self.signing_key.verifying_key());
        self.active_kid = kid_s;
    }

    /// Retires an old public verification key by `kid`.
    pub fn retire_key(&mut self, kid: &str) -> bool {
        self.public_ring.remove(kid)
    }

    /// Exports only the public `KeyRing` for stateless worker verification pods.
    pub fn public_keyring(&self) -> KeyRing {
        self.public_ring.clone()
    }

    /// Signs `claims` with the active Ed25519 key (`EdDSA` / `RFC 8032`).
    pub fn issue_token(&self, mut claims: TokenClaims) -> Result<String, PlatformError> {
        claims.kid = self.active_kid.clone();
        let header = TokenHeader {
            alg: String::from("EdDSA"),
            typ: String::from("VUX-CAP"),
            kid: self.active_kid.clone(),
        };
        let header_json = serde_json::to_vec(&header)
            .map_err(|e| PlatformError::InvalidFormat(format!("serialize header: {e}")))?;
        let claims_json = serde_json::to_vec(&claims)
            .map_err(|e| PlatformError::InvalidFormat(format!("serialize claims: {e}")))?;
        let signing_input = format!(
            "{}.{}",
            base64url_encode(&header_json),
            base64url_encode(&claims_json)
        );
        let sig: Signature = self.signing_key.sign(signing_input.as_bytes());
        Ok(format!(
            "{signing_input}.{}",
            base64url_encode(&sig.to_bytes())
        ))
    }
}

/// Stateless worker token verifier holding public keys, `jti` deny-list, and `token_epoch` watermarks.
#[derive(Debug, Clone, Default)]
pub struct AuthVerifier {
    keyring: KeyRing,
    revoked_jtis: BTreeSet<String>,
    min_subject_epoch: BTreeMap<String, u64>,
    min_tenant_epoch: BTreeMap<String, u64>,
}

impl AuthVerifier {
    pub fn new(keyring: KeyRing) -> Self {
        Self {
            keyring,
            revoked_jtis: BTreeSet::new(),
            min_subject_epoch: BTreeMap::new(),
            min_tenant_epoch: BTreeMap::new(),
        }
    }

    pub fn update_keyring(&mut self, keyring: KeyRing) {
        self.keyring = keyring;
    }

    /// Adds a token `jti` to the immediate deny-list.
    pub fn revoke_jti(&mut self, jti: impl Into<String>) {
        self.revoked_jtis.insert(jti.into());
    }

    /// Advances the minimum valid `token_epoch` for a subject (`sub`), revoking all older tokens.
    pub fn bump_subject_epoch(&mut self, sub: impl Into<String>, new_min_epoch: u64) {
        let entry = self.min_subject_epoch.entry(sub.into()).or_insert(0);
        if new_min_epoch > *entry {
            *entry = new_min_epoch;
        }
    }

    /// Advances the minimum valid `token_epoch` for an entire tenant, revoking all older tokens.
    pub fn bump_tenant_epoch(&mut self, tenant_id: impl Into<String>, new_min_epoch: u64) {
        let entry = self.min_tenant_epoch.entry(tenant_id.into()).or_insert(0);
        if new_min_epoch > *entry {
            *entry = new_min_epoch;
        }
    }

    /// Verifies an Ed25519 capability token at wall-clock timestamp `now_secs` (`Unix seconds`).
    pub fn verify_token(&self, token: &str, now_secs: u64) -> Result<TokenClaims, PlatformError> {
        let mut parts = token.split('.');
        let (Some(b64_hdr), Some(b64_pay), Some(b64_sig), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(PlatformError::Unauthorized(String::from(
                "malformed bearer token structure",
            )));
        };

        let hdr_bytes = base64url_decode(b64_hdr)?;
        let pay_bytes = base64url_decode(b64_pay)?;
        let sig_bytes = base64url_decode(b64_sig)?;
        if sig_bytes.len() != 64 {
            return Err(PlatformError::Unauthorized(String::from(
                "invalid Ed25519 signature length",
            )));
        }
        let mut sig_arr = [0u8; 64];
        sig_arr.copy_from_slice(&sig_bytes);

        let header: TokenHeader = serde_json::from_slice(&hdr_bytes)
            .map_err(|_| PlatformError::Unauthorized(String::from("invalid token header JSON")))?;
        if header.alg != "EdDSA" || header.typ != "VUX-CAP" {
            return Err(PlatformError::Unauthorized(String::from(
                "unsupported token alg/typ (EdDSA/VUX-CAP required)",
            )));
        }

        let Some(vk) = self.keyring.get(&header.kid) else {
            return Err(PlatformError::Unauthorized(format!(
                "unknown or retired kid '{}'",
                header.kid
            )));
        };

        let signing_input = format!("{b64_hdr}.{b64_pay}");
        let signature = Signature::from_bytes(&sig_arr);
        vk.verify_strict(signing_input.as_bytes(), &signature)
            .map_err(|_| {
                PlatformError::Unauthorized(String::from("Ed25519 signature verification failed"))
            })?;

        let claims: TokenClaims = serde_json::from_slice(&pay_bytes)
            .map_err(|_| PlatformError::Unauthorized(String::from("invalid token claims JSON")))?;
        if claims.kid != header.kid {
            return Err(PlatformError::Unauthorized(String::from(
                "token header kid does not match claims kid",
            )));
        }
        if claims.sub.is_empty() || claims.tenant_id.is_empty() || claims.jti.is_empty() {
            return Err(PlatformError::Unauthorized(String::from(
                "empty required token claim (sub/tenant_id/jti)",
            )));
        }
        if claims.exp <= claims.iat {
            return Err(PlatformError::Unauthorized(String::from(
                "token exp must exceed iat",
            )));
        }
        if claims.iat > now_secs.saturating_add(MAX_CLOCK_SKEW_SECS) {
            return Err(PlatformError::Unauthorized(String::from(
                "token iat exceeds +30s clock-skew bound",
            )));
        }
        if now_secs > claims.exp.saturating_add(MAX_CLOCK_SKEW_SECS) {
            return Err(PlatformError::Unauthorized(String::from(
                "token expired beyond 30s clock-skew bound",
            )));
        }
        if self.revoked_jtis.contains(&claims.jti) {
            return Err(PlatformError::Unauthorized(format!(
                "token jti '{}' has been revoked",
                claims.jti
            )));
        }
        if let Some(&min_ep) = self.min_subject_epoch.get(&claims.sub)
            && claims.token_epoch < min_ep
        {
            return Err(PlatformError::Unauthorized(format!(
                "stale token_epoch {} < subject watermark {}",
                claims.token_epoch, min_ep
            )));
        }
        if let Some(&min_ep) = self.min_tenant_epoch.get(&claims.tenant_id)
            && claims.token_epoch < min_ep
        {
            return Err(PlatformError::Unauthorized(format!(
                "stale token_epoch {} < tenant watermark {}",
                claims.token_epoch, min_ep
            )));
        }
        Ok(claims)
    }

    /// Convenience wrapper using current host `SystemTime`.
    pub fn verify_token_now(&self, token: &str) -> Result<TokenClaims, PlatformError> {
        self.verify_token(token, now_epoch_secs())
    }
}

/// Clean-room RFC 2104 HMAC-SHA256 helper for local loopback session authentication.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let kh = sha256(key);
        k_block[..32].copy_from_slice(&kh);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);

    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn base64url_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((data.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= data.len() {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | (data[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    match data.len() - i {
        1 => {
            let n = (data[i] as u32) << 16;
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
        }
        2 => {
            let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 63) as usize] as char);
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

fn base64url_decode(s: &str) -> Result<Vec<u8>, PlatformError> {
    let bytes = s.as_bytes();
    if bytes.len() % 4 == 1 {
        return Err(PlatformError::Unauthorized(String::from(
            "invalid base64url length",
        )));
    }
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let a = val(bytes[i]).ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
        let b =
            val(bytes[i + 1]).ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
        let c =
            val(bytes[i + 2]).ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
        let d =
            val(bytes[i + 3]).ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xFF) as u8);
        out.push(((n >> 8) & 0xFF) as u8);
        out.push((n & 0xFF) as u8);
        i += 4;
    }
    match bytes.len() - i {
        2 => {
            let a =
                val(bytes[i]).ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
            let b = val(bytes[i + 1])
                .ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
            let n = (a << 18) | (b << 12);
            out.push(((n >> 16) & 0xFF) as u8);
        }
        3 => {
            let a =
                val(bytes[i]).ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
            let b = val(bytes[i + 1])
                .ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
            let c = val(bytes[i + 2])
                .ok_or_else(|| PlatformError::Unauthorized("bad base64url".into()))?;
            let n = (a << 18) | (b << 12) | (c << 6);
            out.push(((n >> 16) & 0xFF) as u8);
            out.push(((n >> 8) & 0xFF) as u8);
        }
        _ => {}
    }
    Ok(out)
}
