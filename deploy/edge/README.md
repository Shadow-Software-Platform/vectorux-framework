# VectorUX SaaS Edge Gateway (`VUX-SPEC-12` Phase `P5.1`)

Production edge proxy configuration terminating external client transport in front of stateless `vux-platform` workers:

- **TLS 1.3 (`RFC 8446`)**: `TLSv1_3` minimum/maximum enforced in `envoy.yaml` (`R-01`: zero custom TLS or Curve25519 in Rust core).
- **HTTP/2 (`RFC 9113`) + WebSocket/SSE Fanout (`R-02`)**: `alpn_protocols: ["h2", "http/1.1"]`, dedicated `/ws/sync` upgrade route and `/api/genui/stream` zero-timeout SSE route, `8 KiB` request header cap.
- **Health/Readiness Probing**: Active HTTP checks against `/api/ready` (`wal_valid == true`, `z_buffer_bytes == 0`).
- **Defense in Depth**: Downstream `vux-platform` still enforces Ed25519 (`RFC 8032`) capability verification (`kid`/`jti`/`token_epoch`/`±30 s` skew), 4-role RBAC (`Owner`/`Editor`/`Viewer`/`Agent`), strict `Origin` CSWSH checks, and `v1 -> v2` schema negotiation on every request and WebSocket upgrade.
