//! `VUX-SPEC-12` Phase `P5` Automated Verification & Mandatory Negative Controls:
//! - Two-client chaos harness (`500` concurrent interleaved edits + disconnect/reconnect replay -> identical `VuxScreenGraph` SHA-256 `< 100 ms`; per-user undo; `is_ancestor` cycle rejection).
//! - `GET /api/health`, `/api/ready`, `/api/metrics` HTTP `200` valid JSON (`wal_head_sha256`, `active_ws_conns`).
//! - Ed25519 (`RFC 8032`) `kid` key rotation, `±30 s` clock-skew bounds, `jti` & `token_epoch` revocation.
//! - Negative controls: `Viewer`/`Agent` `403` (`0` WAL mutations); CSWSH/revoked `jti`/stale `token_epoch` WS `403`/`401` (`0` WS sessions); `v1` `HELLO` `ERR_SCHEMA_MISMATCH` & `.vuxbundle` `v2 -> v1` `ERR_BUNDLE_DOWNGRADE_UNSUPPORTED`.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vux_platform::{
    AuthVerifier, DaemonConfig, Ed25519Issuer, HealthSnapshot, HlcStamp, LwwDocument,
    MAX_CLOCK_SKEW_SECS, MetricsSnapshot, PlatformError, ProjectStore, PropField, PropValue, Role,
    SyncOp, SyncRelayHub, SyncWireMsg, TokenClaims, export_bundle, import_bundle, now_epoch_secs,
    read_ws_frame, spawn_platform_daemon, write_ws_frame,
};

fn temp_test_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "vux_p5_{tag}_{}_{}",
        std::process::id(),
        now_epoch_secs()
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).expect("create temp test dir");
    p
}

fn send_raw_http(addr: std::net::SocketAddr, raw: &str) -> String {
    let mut s = TcpStream::connect(addr).expect("connect daemon");
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    s.write_all(raw.as_bytes()).expect("write request");
    s.flush().expect("flush request");
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

const MAX_WS_ERROR_FRAME_BYTES: usize = 4096;

fn parse_json_string(input: &str) -> Result<(String, &str), String> {
    let rest = input
        .strip_prefix('"')
        .ok_or_else(|| String::from("expected opening quote"))?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Ok((out, &rest[idx + 1..])),
            '\\' => {
                let (_, esc) = chars
                    .next()
                    .ok_or_else(|| String::from("unterminated escape sequence"))?;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => return Err(format!("unsupported JSON escape '\\{other}'")),
                }
            }
            c if c.is_control() => {
                return Err(String::from("unescaped control character in JSON string"));
            }
            c => out.push(c),
        }
    }
    Err(String::from("unterminated JSON string"))
}

/// Strictly validates and decodes a bounded flat `SyncWireMsg::Error` JSON envelope
/// without invoking unbounded generic `serde_json` deserialization on raw socket bytes.
fn parse_bounded_wire_error(payload: &[u8]) -> Result<(String, String), String> {
    if payload.len() > MAX_WS_ERROR_FRAME_BYTES {
        return Err(format!(
            "wire error frame {} exceeds MAX_WS_ERROR_FRAME_BYTES ({MAX_WS_ERROR_FRAME_BYTES})",
            payload.len()
        ));
    }
    let text = std::str::from_utf8(payload).map_err(|e| format!("invalid UTF-8: {e}"))?;
    let mut rest = text
        .trim()
        .strip_prefix('{')
        .ok_or_else(|| String::from("expected JSON object"))?
        .trim_start();

    let mut msg_type: Option<String> = None;
    let mut code: Option<String> = None;
    let mut message: Option<String> = None;

    while !rest.starts_with('}') {
        let (key, after_key) = parse_json_string(rest)?;
        let after_colon = after_key
            .trim_start()
            .strip_prefix(':')
            .ok_or_else(|| String::from("expected ':' after object key"))?
            .trim_start();
        let (val, after_val) = parse_json_string(after_colon)?;
        match key.as_str() {
            "type" => {
                if msg_type.replace(val).is_some() {
                    return Err(String::from("duplicate 'type' field"));
                }
            }
            "code" => {
                if code.replace(val).is_some() {
                    return Err(String::from("duplicate 'code' field"));
                }
            }
            "message" => {
                if message.replace(val).is_some() {
                    return Err(String::from("duplicate 'message' field"));
                }
            }
            other => return Err(format!("unexpected wire error field '{other}'")),
        }
        rest = after_val.trim_start();
        if let Some(next) = rest.strip_prefix(',') {
            rest = next.trim_start();
            if rest.starts_with('}') {
                return Err(String::from("trailing comma in JSON object"));
            }
        } else if !rest.starts_with('}') {
            return Err(String::from("expected ',' or '}' in JSON object"));
        }
    }

    let trailing = rest
        .strip_prefix('}')
        .ok_or_else(|| String::from("expected closing '}'"))?
        .trim();
    if !trailing.is_empty() {
        return Err(String::from("unexpected trailing data after JSON object"));
    }

    let msg_type = msg_type.ok_or_else(|| String::from("missing 'type' field"))?;
    if msg_type != "ERROR" {
        return Err(format!("expected type ERROR, got {msg_type:?}"));
    }
    let code = code.ok_or_else(|| String::from("missing 'code' field"))?;
    let message = message.ok_or_else(|| String::from("missing 'message' field"))?;
    Ok((code, message))
}

fn make_claims(sub: &str, role: Role, jti: &str, token_epoch: u64, now: u64) -> TokenClaims {
    TokenClaims {
        sub: sub.to_string(),
        tenant_id: String::from("tenant_alpha"),
        role,
        kid: String::new(),
        jti: jti.to_string(),
        token_epoch,
        iat: now,
        exp: now + 300,
    }
}

#[test]
fn p5_two_client_500_chaos_edits_reconnect_replay_per_user_undo_and_cycle_rejection() {
    let mut hub = SyncRelayHub::new("chaos_screen", 2);
    let mut client_a = LwwDocument::new();
    let mut client_b = LwwDocument::new();

    // Generate 500 deterministic interleaved edits from Alice & Bob (creates, moves, labels,
    // fractional reorders, reparents, deletes, restores).
    let mut alice_ops: Vec<SyncOp> = Vec::new();
    let mut bob_ops: Vec<SyncOp> = Vec::new();

    // Seed 20 shared nodes (10 Alice, 10 Bob)
    for i in 0..10u64 {
        let key_a = LwwDocument::fractional_key_between(None, None);
        alice_ops.push(SyncOp::CreateNode {
            op_id: format!("a_create_{i}"),
            node_id: format!("node_a_{i}"),
            parent_id: None,
            order_key: format!("{key_a}{i:02}"),
            label: format!("Alice Node {i}"),
            x: (i as i64) * 30,
            y: 20,
            w: 160,
            h: 48,
            fill_hex: String::from("#2666e4"),
            stamp: HlcStamp::new(1000 + i, 0, "alice"),
        });
        bob_ops.push(SyncOp::CreateNode {
            op_id: format!("b_create_{i}"),
            node_id: format!("node_b_{i}"),
            parent_id: None,
            order_key: format!("b{i:02}"),
            label: format!("Bob Node {i}"),
            x: (i as i64) * 30,
            y: 120,
            w: 160,
            h: 48,
            fill_hex: String::from("#059669"),
            stamp: HlcStamp::new(1000 + i, 0, "bob"),
        });
    }

    // 240 more edits from Alice + 240 more edits from Bob = 500 total concurrent ops!
    for step in 0..240u64 {
        let target_shared = format!("node_a_{}", step % 10);
        let target_b = format!("node_b_{}", step % 10);
        let ts = 2000 + step * 3;
        match step % 5 {
            0 => {
                alice_ops.push(SyncOp::SetProp {
                    op_id: format!("a_x_{step}"),
                    node_id: target_shared.clone(),
                    field: PropField::X,
                    value: PropValue::Int((step as i64) * 7),
                    stamp: HlcStamp::new(ts, 1, "alice"),
                });
                bob_ops.push(SyncOp::SetProp {
                    op_id: format!("b_x_{step}"),
                    node_id: target_shared,
                    field: PropField::X,
                    value: PropValue::Int((step as i64) * 9),
                    stamp: HlcStamp::new(ts, 1, "bob"), // identical (ts, counter) -> actor tiebreak ("bob" > "alice")
                });
            }
            1 => {
                alice_ops.push(SyncOp::SetProp {
                    op_id: format!("a_lbl_{step}"),
                    node_id: target_b.clone(),
                    field: PropField::Label,
                    value: PropValue::Text(format!("A-Edit-{step}")),
                    stamp: HlcStamp::new(ts + 1, 0, "alice"),
                });
                bob_ops.push(SyncOp::SetProp {
                    op_id: format!("b_lbl_{step}"),
                    node_id: target_b,
                    field: PropField::Label,
                    value: PropValue::Text(format!("B-Edit-{step}")),
                    stamp: HlcStamp::new(ts, 0, "bob"),
                });
            }
            2 => {
                let mid = LwwDocument::fractional_key_between(Some("a"), Some("z"));
                alice_ops.push(SyncOp::SetProp {
                    op_id: format!("a_ord_{step}"),
                    node_id: target_shared,
                    field: PropField::OrderKey,
                    value: PropValue::Text(format!("{mid}{step:03}")),
                    stamp: HlcStamp::new(ts, 2, "alice"),
                });
                bob_ops.push(SyncOp::SetProp {
                    op_id: format!("b_fill_{step}"),
                    node_id: target_b,
                    field: PropField::FillHex,
                    value: PropValue::Text(String::from("#0ea5e9")),
                    stamp: HlcStamp::new(ts, 2, "bob"),
                });
            }
            3 => {
                // Structural delete + restore tombstone interleaving
                alice_ops.push(SyncOp::DeleteNode {
                    op_id: format!("a_del_{step}"),
                    node_id: format!("node_a_{}", (step % 5) + 5),
                    stamp: HlcStamp::new(ts, 0, "alice"),
                });
                bob_ops.push(SyncOp::RestoreNode {
                    op_id: format!("b_res_{step}"),
                    node_id: format!("node_a_{}", (step % 5) + 5),
                    stamp: HlcStamp::new(ts + 1, 0, "bob"),
                });
            }
            _ => {
                // Acyclic reparenting (lower index under node_a_0 / node_b_0)
                let child_a = format!("node_a_{}", (step % 4) + 1);
                let child_b = format!("node_b_{}", (step % 4) + 1);
                alice_ops.push(SyncOp::ReparentNode {
                    op_id: format!("a_rep_{step}"),
                    node_id: child_a,
                    new_parent_id: Some(String::from("node_a_0")),
                    new_order_key: format!("m{step:03}"),
                    stamp: HlcStamp::new(ts, 0, "alice"),
                });
                bob_ops.push(SyncOp::ReparentNode {
                    op_id: format!("b_rep_{step}"),
                    node_id: child_b,
                    new_parent_id: Some(String::from("node_b_0")),
                    new_order_key: format!("n{step:03}"),
                    stamp: HlcStamp::new(ts, 0, "bob"),
                });
            }
        }
    }
    assert_eq!(alice_ops.len() + bob_ops.len(), 500);

    let t0 = Instant::now();
    // First 250 ops delivered while both online; next 250 while Client B is offline & then reconnected!
    for i in 0..125 {
        let a_op = alice_ops[i].clone();
        let b_op = bob_ops[i].clone();
        hub.submit_op(Role::Editor, a_op.clone()).expect("hub a");
        hub.submit_op(Role::Editor, b_op.clone()).expect("hub b");
        // Deliver in opposite order to A and B to prove commutativity!
        client_a.apply_op(&a_op).expect("a<-a");
        client_a.apply_op(&b_op).expect("a<-b");
        client_b.apply_op(&b_op).expect("b<-b");
        client_b.apply_op(&a_op).expect("b<-a");
    }
    let b_offline_seq = hub.head_seq();

    // Client B disconnects; Alice pushes remaining 125 ops to hub, Bob queues 125 offline ops locally!
    for i in 125..250 {
        let a_op = alice_ops[i].clone();
        hub.submit_op(Role::Editor, a_op.clone()).expect("hub a offline");
        client_a.apply_op(&a_op).expect("a local");
        client_b.apply_op(&bob_ops[i]).expect("b local offline");
    }

    // Client B reconnects: pushes offline queue to hub and replays missed ops since `b_offline_seq`!
    for op in &bob_ops[125..250] {
        hub.submit_op(Role::Editor, op.clone()).expect("hub b reconnect");
    }
    let SyncWireMsg::ReplayBatch { ops: missed_for_b, .. } = hub.pull_since(b_offline_seq) else {
        panic!("expected ReplayBatch for B");
    };
    for item in missed_for_b {
        client_b.apply_op(&item.op).expect("b replay");
    }
    // Client A pulls Bob's newly uploaded offline ops
    let SyncWireMsg::ReplayBatch { ops: missed_for_a, .. } = hub.pull_since(b_offline_seq) else {
        panic!("expected ReplayBatch for A");
    };
    for item in missed_for_a {
        client_a.apply_op(&item.op).expect("a replay");
    }

    let sha_hub = hub.screen_graph_sha256().expect("hub sha");
    let sha_a = client_a.screen_graph_sha256("chaos_screen").expect("a sha");
    let sha_b = client_b.screen_graph_sha256("chaos_screen").expect("b sha");
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(sha_a, sha_b, "clients A and B MUST converge to identical VuxScreenGraph SHA-256");
    assert_eq!(sha_a, sha_hub, "clients MUST match relay hub canonical VuxScreenGraph SHA-256");
    assert!(
        elapsed_ms < 100.0,
        "500-op chaos convergence + replay must finish in < 100 ms, took {elapsed_ms:.2} ms"
    );

    // Per-user inverse-delta undo: Alice creates & edits a private node, Bob creates a node;
    // Alice undoing MUST NOT delete or alter Bob's node!
    let mut undo_doc = LwwDocument::new();
    undo_doc
        .apply_op(&SyncOp::CreateNode {
            op_id: "u1".into(),
            node_id: "alice_card".into(),
            parent_id: None,
            order_key: "a".into(),
            label: "Initial".into(),
            x: 10,
            y: 10,
            w: 120,
            h: 48,
            fill_hex: "#2666e4".into(),
            stamp: HlcStamp::new(5000, 0, "alice"),
        })
        .unwrap();
    undo_doc
        .apply_op(&SyncOp::CreateNode {
            op_id: "u2".into(),
            node_id: "bob_card".into(),
            parent_id: None,
            order_key: "b".into(),
            label: "Bob Stays Safe".into(),
            x: 200,
            y: 10,
            w: 120,
            h: 48,
            fill_hex: "#059669".into(),
            stamp: HlcStamp::new(5001, 0, "bob"),
        })
        .unwrap();
    undo_doc
        .apply_op(&SyncOp::SetProp {
            op_id: "u3".into(),
            node_id: "alice_card".into(),
            field: PropField::Label,
            value: PropValue::Text("Edited By Alice".into()),
            stamp: HlcStamp::new(5002, 0, "alice"),
        })
        .unwrap();

    // Alice Undo #1: reverts label back to "Initial" (Bob untouched!)
    let comp1 = undo_doc
        .undo_actor("alice", HlcStamp::new(5010, 0, "alice"))
        .expect("undo 1")
        .expect("comp 1");
    assert_eq!(undo_doc.get_node("alice_card").unwrap().label.value, "Initial");
    assert!(!undo_doc.get_node("bob_card").unwrap().deleted.value);
    assert_eq!(undo_doc.get_node("bob_card").unwrap().label.value, "Bob Stays Safe");
    let _ = comp1;

    // Alice Undo #2: tombstones alice_card (Bob STILL live & untouched!)
    let _ = undo_doc
        .undo_actor("alice", HlcStamp::new(5011, 0, "alice"))
        .expect("undo 2")
        .expect("comp 2");
    assert!(undo_doc.get_node("alice_card").unwrap().deleted.value);
    assert!(!undo_doc.get_node("bob_card").unwrap().deleted.value);

    // Ancestor cycle rejection: node_x -> node_y, then attempting node_y -> node_x MUST fail!
    undo_doc
        .apply_op(&SyncOp::CreateNode {
            op_id: "c1".into(),
            node_id: "parent_x".into(),
            parent_id: None,
            order_key: "c".into(),
            label: "Parent".into(),
            x: 0,
            y: 0,
            w: 100,
            h: 100,
            fill_hex: "#1e293b".into(),
            stamp: HlcStamp::new(6000, 0, "alice"),
        })
        .unwrap();
    undo_doc
        .apply_op(&SyncOp::CreateNode {
            op_id: "c2".into(),
            node_id: "child_y".into(),
            parent_id: Some("parent_x".into()),
            order_key: "d".into(),
            label: "Child".into(),
            x: 10,
            y: 10,
            w: 60,
            h: 40,
            fill_hex: "#334155".into(),
            stamp: HlcStamp::new(6001, 0, "alice"),
        })
        .unwrap();
    let cyc_err = undo_doc
        .apply_op(&SyncOp::ReparentNode {
            op_id: "c_cycle".into(),
            node_id: "parent_x".into(),
            new_parent_id: Some("child_y".into()),
            new_order_key: "e".into(),
            stamp: HlcStamp::new(6002, 0, "alice"),
        })
        .expect_err("ancestor cycle MUST be rejected");
    assert!(
        cyc_err.to_string().contains("ERR_ANCESTOR_CYCLE"),
        "expected ERR_ANCESTOR_CYCLE, got {cyc_err}"
    );
    assert_eq!(undo_doc.get_node("parent_x").unwrap().parent_id.value, None);
}

#[test]
fn p5_ed25519_key_rotation_clock_skew_jti_and_epoch_revocation() {
    let mut issuer = Ed25519Issuer::from_seed("kid_2026_v1", [0x11u8; 32]);
    let mut verifier = AuthVerifier::new(issuer.public_keyring());
    let now = 1_800_000_000u64;

    let tok_v1 = issuer
        .issue_token(make_claims("usr_alice", Role::Editor, "jti_001", 1, now))
        .expect("issue v1");
    let claims = verifier.verify_token(&tok_v1, now).expect("verify v1");
    assert_eq!(claims.kid, "kid_2026_v1");
    assert_eq!(claims.role, Role::Editor);

    // Clock-skew ±30s boundary checks
    assert!(verifier.verify_token(&tok_v1, now - MAX_CLOCK_SKEW_SECS).is_ok());
    assert!(verifier.verify_token(&tok_v1, now - MAX_CLOCK_SKEW_SECS - 1).is_err());
    assert!(verifier.verify_token(&tok_v1, now + 300 + MAX_CLOCK_SKEW_SECS).is_ok());
    assert!(verifier.verify_token(&tok_v1, now + 300 + MAX_CLOCK_SKEW_SECS + 1).is_err());

    // Key rotation: rotate to kid_2026_v2; both v1 and v2 verify until v1 retired!
    issuer.rotate_key("kid_2026_v2", [0x22u8; 32]);
    verifier.update_keyring(issuer.public_keyring());
    let tok_v2 = issuer
        .issue_token(make_claims("usr_alice", Role::Owner, "jti_002", 2, now))
        .expect("issue v2");
    assert!(verifier.verify_token(&tok_v1, now).is_ok());
    assert!(verifier.verify_token(&tok_v2, now).is_ok());

    // Retire kid_2026_v1 -> tok_v1 rejected immediately, tok_v2 still valid!
    issuer.retire_key("kid_2026_v1");
    verifier.update_keyring(issuer.public_keyring());
    assert!(verifier.verify_token(&tok_v1, now).is_err());
    assert!(verifier.verify_token(&tok_v2, now).is_ok());

    // Revoke jti_002 -> rejected immediately!
    verifier.revoke_jti("jti_002");
    assert!(verifier.verify_token(&tok_v2, now).is_err());

    // Stale token_epoch revocation!
    let tok_ep2 = issuer
        .issue_token(make_claims("usr_bob", Role::Editor, "jti_003", 2, now))
        .expect("issue ep2");
    assert!(verifier.verify_token(&tok_ep2, now).is_ok());
    verifier.bump_subject_epoch("usr_bob", 3);
    assert!(verifier.verify_token(&tok_ep2, now).is_err());
}

#[test]
fn p5_live_saas_daemon_health_rbac_cswsh_revocation_and_schema_negative_controls() {
    let dir = temp_test_dir("saas_live");
    let issuer = Ed25519Issuer::from_seed("kid_live_1", [0x42u8; 32]);
    let verifier = Arc::new(Mutex::new(AuthVerifier::new(issuer.public_keyring())));
    let now = now_epoch_secs();

    let tok_owner = issuer
        .issue_token(make_claims("owner_1", Role::Owner, "jti_owner", 5, now))
        .unwrap();
    let tok_viewer = issuer
        .issue_token(make_claims("viewer_1", Role::Viewer, "jti_viewer", 5, now))
        .unwrap();
    let tok_agent = issuer
        .issue_token(make_claims("agent_1", Role::Agent, "jti_agent", 5, now))
        .unwrap();
    let tok_revoked_jti = issuer
        .issue_token(make_claims("editor_rev", Role::Editor, "jti_banned", 5, now))
        .unwrap();
    let tok_stale_epoch = issuer
        .issue_token(make_claims("editor_stale", Role::Editor, "jti_stale", 1, now))
        .unwrap();

    {
        let mut v = verifier.lock().unwrap();
        v.revoke_jti("jti_banned");
        v.bump_subject_epoch("editor_stale", 2);
    }

    let mut handle = spawn_platform_daemon(DaemonConfig {
        bind_host: String::from("127.0.0.1"),
        port: 0,
        project_dir: dir.clone(),
        studio_dir: PathBuf::from("studio"),
        min_supported_schema: 2,
        saas_auth: Some(Arc::clone(&verifier)),
    })
    .expect("spawn SaaS daemon");
    let addr = handle.addr;

    // 1. Positive: GET /api/health, /api/ready, /api/metrics return HTTP 200 valid JSON schema!
    for ep in ["/api/health", "/api/ready"] {
        let resp = send_raw_http(
            addr,
            &format!("GET {ep} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", addr.port()),
        );
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "{ep} must return 200: {resp}");
        let (_, body) = resp.split_once("\r\n\r\n").expect("split body");
        let snap: HealthSnapshot = serde_json::from_str(body).expect("parse HealthSnapshot");
        assert!(snap.ready && snap.wal_valid);
        assert_eq!(snap.wal_head_sha256.len(), 64);
        assert_eq!(snap.active_ws_conns, 0);
        assert_eq!(snap.z_buffer_bytes, 0);
    }
    let m_resp = send_raw_http(
        addr,
        &format!("GET /api/metrics HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", addr.port()),
    );
    assert!(m_resp.starts_with("HTTP/1.1 200 OK"));
    let (_, m_body) = m_resp.split_once("\r\n\r\n").unwrap();
    let metrics: MetricsSnapshot = serde_json::from_str(m_body).expect("parse MetricsSnapshot");
    assert_eq!(metrics.z_buffer_bytes, 0);

    let store = ProjectStore::open(&dir).expect("open store");
    let wal_before = store.verify_wal_chain().expect("wal before").last_seq;

    // 2. NEGATIVE CONTROL #1: Viewer AND Agent attempt DELETE /api/projects/:id and un-gated writes -> 403, 0 WAL mutations!
    for (role_lbl, tok) in [("Viewer", &tok_viewer), ("Agent", &tok_agent)] {
        let del_resp = send_raw_http(
            addr,
            &format!(
                "DELETE /api/projects/demo_proj HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok}\r\nConnection: close\r\n\r\n",
                addr.port()
            ),
        );
        assert!(
            del_resp.starts_with("HTTP/1.1 403 Forbidden"),
            "{role_lbl} DELETE /api/projects must be 403 Forbidden, got: {del_resp}"
        );

        let raw_surf_resp = send_raw_http(
            addr,
            &format!(
                "POST /api/surfaces/raw HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
                addr.port()
            ),
        );
        assert!(
            raw_surf_resp.starts_with("HTTP/1.1 403 Forbidden"),
            "{role_lbl} un-gated POST /api/surfaces/raw must be 403 Forbidden, got: {raw_surf_resp}"
        );

        let put_file_resp = send_raw_http(
            addr,
            &format!(
                "PUT /api/files/screens/hack.vuxdsl HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok}\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
                addr.port()
            ),
        );
        assert!(
            put_file_resp.starts_with("HTTP/1.1 403 Forbidden"),
            "{role_lbl} PUT /api/files must be 403 Forbidden, got: {put_file_resp}"
        );
    }
    let wal_after_denied = store.verify_wal_chain().expect("wal after denied").last_seq;
    assert_eq!(
        wal_before, wal_after_denied,
        "denied Viewer/Agent requests MUST produce 0 WAL mutations!"
    );

    // 3. NEGATIVE CONTROL #2: WebSocket upgrade with mismatched Origin (CSWSH), revoked jti, or stale token_epoch -> 403/401, 0 WS sessions!
    let ws_cswsh = send_raw_http(
        addr,
        &format!(
            "GET /ws/sync HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://evil.example\r\nAuthorization: Bearer {tok_owner}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            addr.port()
        ),
    );
    assert!(ws_cswsh.starts_with("HTTP/1.1 403 Forbidden"), "CSWSH must be 403: {ws_cswsh}");

    let ws_revoked = send_raw_http(
        addr,
        &format!(
            "GET /ws/sync HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://127.0.0.1:{}\r\nAuthorization: Bearer {tok_revoked_jti}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            addr.port(),
            addr.port()
        ),
    );
    assert!(ws_revoked.starts_with("HTTP/1.1 401 Unauthorized"), "revoked jti WS must be 401: {ws_revoked}");

    let ws_stale = send_raw_http(
        addr,
        &format!(
            "GET /ws/sync HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://127.0.0.1:{}\r\nAuthorization: Bearer {tok_stale_epoch}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            addr.port(),
            addr.port()
        ),
    );
    assert!(ws_stale.starts_with("HTTP/1.1 401 Unauthorized"), "stale token_epoch WS must be 401: {ws_stale}");
    assert_eq!(
        handle.ws_upgrades_total(),
        0,
        "CSWSH / revoked jti / stale token_epoch MUST produce 0 WebSocket sessions!"
    );

    // 4. NEGATIVE CONTROL #3a: Outdated v1 client HELLO { client_schema: 1 } against min_supported_schema: 2 -> ERR_SCHEMA_MISMATCH, 0 mutations!
    {
        let mut ws = TcpStream::connect(addr).expect("ws connect");
        let _ = ws.set_read_timeout(Some(Duration::from_secs(3)));
        let upgrade = format!(
            "GET /ws/sync HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://127.0.0.1:{}\r\nAuthorization: Bearer {tok_owner}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            addr.port(),
            addr.port()
        );
        ws.write_all(upgrade.as_bytes()).unwrap();
        let mut hdr_buf = vec![0u8; 512];
        let n = ws.read(&mut hdr_buf).unwrap();
        let hdr_str = String::from_utf8_lossy(&hdr_buf[..n]);
        assert!(hdr_str.starts_with("HTTP/1.1 101 Switching Protocols"), "valid owner WS upgrade: {hdr_str}");

        let hello_v1 = serde_json::to_vec(&SyncWireMsg::Hello {
            client_schema: 1,
            actor_id: String::from("legacy_v1_client"),
            last_seen_seq: 0,
        })
        .unwrap();
        write_ws_frame(&mut ws, 0x1, &hello_v1, Some([1, 2, 3, 4])).unwrap();
        let resp_frame = read_ws_frame(&mut ws, false).expect("read ERR_SCHEMA_MISMATCH frame");
        assert_eq!(
            resp_frame.opcode, 0x1,
            "expected RFC 6455 text frame for ERR_SCHEMA_MISMATCH"
        );
        let (code, message) =
            parse_bounded_wire_error(&resp_frame.payload).expect("parse bounded wire error");
        assert_eq!(code, "ERR_SCHEMA_MISMATCH");
        assert!(
            message.contains("client_schema v1"),
            "expected schema version details in error message, got {message:?}"
        );
        assert!(
            parse_bounded_wire_error(&[b' '; MAX_WS_ERROR_FRAME_BYTES + 1]).is_err(),
            "oversized wire error frame must be rejected"
        );
        assert!(
            parse_bounded_wire_error(
                br#"{"type":"ERROR","code":"ERR_SCHEMA_MISMATCH","message":"x","extra":"bad"}"#
            )
            .is_err(),
            "unknown fields in wire error frame must be rejected"
        );
    }
    assert_eq!(
        store.verify_wal_chain().unwrap().last_seq,
        wal_before,
        "ERR_SCHEMA_MISMATCH must produce 0 WAL mutations"
    );

    // 5. NEGATIVE CONTROL #3b: .vuxbundle v2 -> v1 downgrade without --compat-export-v1 -> ERR_BUNDLE_DOWNGRADE_UNSUPPORTED, 0 bytes written!
    let (v2_bundle, _rep) = export_bundle(&dir, false).expect("export v2 bundle");
    let downgrade_dest = temp_test_dir("downgrade_dest");
    let dg_err = import_bundle(&v2_bundle, &downgrade_dest, 1, false)
        .expect_err("v2 -> v1 downgrade without compat flag MUST fail");
    assert!(
        matches!(
            dg_err,
            PlatformError::BundleDowngradeUnsupported {
                bundle_schema: 2,
                target_schema: 1
            }
        ),
        "expected BundleDowngradeUnsupported, got {dg_err:?}"
    );
    assert!(
        !downgrade_dest.join(".vuxproj").exists(),
        "rejected downgrade must write 0 bytes to disk"
    );

    // 6. Positive + Negative GenUI Gate RBAC proof:
    //    - Viewer CANNOT POST /api/genui/apply (403)
    //    - Agent CAN POST valid GenUI delta (200) through GenUiVerificationGate
    //    - Agent CANNOT bypass INV-SPLAT-02 via POST /api/genui/apply (422, 0 WAL mutations)
    //    - Owner CAN DELETE /api/projects/demo_proj (200)
    let valid_genui = r#"{"kind":"genui_delta","surfaceId":"agent_ok","title":"Verified Agent Card","nodes":[{"id":"card_1","label":"OK","x":16,"y":16,"w":180,"h":48,"splatCount":128}]}"#;
    let viewer_genui = send_raw_http(
        addr,
        &format!(
            "POST /api/genui/apply HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok_viewer}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{valid_genui}",
            addr.port(),
            valid_genui.len()
        ),
    );
    assert!(viewer_genui.starts_with("HTTP/1.1 403 Forbidden"), "Viewer GenUI must be 403: {viewer_genui}");

    let bad_splat_genui = r#"{"kind":"genui_delta","surfaceId":"agent_bad","title":"Oversized Splat","maxSplats":2500000,"nodes":[{"id":"splat_1","label":"Bad","x":16,"y":16,"w":180,"h":48,"splatCount":2500000}]}"#;
    let wal_before_bad_genui = store.verify_wal_chain().unwrap().last_seq;
    let agent_bad = send_raw_http(
        addr,
        &format!(
            "POST /api/genui/apply HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok_agent}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad_splat_genui}",
            addr.port(),
            bad_splat_genui.len()
        ),
    );
    assert!(agent_bad.starts_with("HTTP/1.1 422 Unprocessable Entity"), "Agent INV-SPLAT-02 must be 422: {agent_bad}");
    assert_eq!(store.verify_wal_chain().unwrap().last_seq, wal_before_bad_genui);

    let agent_ok = send_raw_http(
        addr,
        &format!(
            "POST /api/genui/apply HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok_agent}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{valid_genui}",
            addr.port(),
            valid_genui.len()
        ),
    );
    assert!(agent_ok.starts_with("HTTP/1.1 200 OK"), "Agent valid GenUI must be 200: {agent_ok}");

    let owner_del = send_raw_http(
        addr,
        &format!(
            "DELETE /api/projects/demo_proj HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {tok_owner}\r\nConnection: close\r\n\r\n",
            addr.port()
        ),
    );
    assert!(owner_del.starts_with("HTTP/1.1 200 OK"), "Owner DELETE must succeed: {owner_del}");

    handle.stop();
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&downgrade_dest);
}
