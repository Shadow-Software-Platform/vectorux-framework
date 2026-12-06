#!/usr/bin/env bash
set -euo pipefail

# End-to-end VectorUX OS 2.0 (Debian Bookworm) build orchestrator.
# Run inside distro/Dockerfile.builder (privileged) or on any Debian Bookworm amd64 host.

echo "[VECTORUX-OS] 1/3: compiling zero-dep vux-desktop 2.0 and vux-cli (release)"
cargo build --release -p vux-desktop -p vux-cli
cargo test --release -p vux-desktop

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
echo "[VECTORUX-OS] 2/3: building vectorux-os_2.2.0_amd64.deb"
./distro/build_deb.sh "$TARGET_DIR/release/vux-desktop" "$TARGET_DIR/release/vux" distro/out

echo "[VECTORUX-OS] 3/3: building bootable Debian Bookworm ISO (vectorux-os-2.2.0-amd64.iso)"
./distro/build_iso.sh distro/out/vectorux-os_2.2.0_amd64.deb distro/out
