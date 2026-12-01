#!/usr/bin/env bash
set -euo pipefail

# End-to-end VectorUX OS (Debian Bookworm) build & QEMU boot verification orchestrator.
# Run inside distro/Dockerfile.builder (privileged) or on any Debian Bookworm amd64 host:
#   docker build -f distro/Dockerfile.builder -t vectorux-os-builder .
#   docker run --rm --privileged -v "$PWD:/workspace" vectorux-os-builder ./distro/build_all.sh

echo "[VECTORUX-OS] 1/4: compiling zero-dep vux-desktop and vux-cli (release)"
cargo build --release -p vux-desktop -p vux-cli
cargo test --release -p vux-desktop

echo "[VECTORUX-OS] 2/4: building vectorux-os_1.0.0_amd64.deb"
./distro/build_deb.sh target/release/vux-desktop target/release/vux distro/out

echo "[VECTORUX-OS] 3/4: building bootable Debian Bookworm ISO (vectorux-os-1.0.0-amd64.iso)"
./distro/build_iso.sh distro/out/vectorux-os_1.0.0_amd64.deb distro/out

echo "[VECTORUX-OS] 4/4: boot-testing ISO in QEMU and capturing /dev/fb0 visual proof"
python3 distro/verify_qemu_boot.py distro/out/vectorux-os-1.0.0-amd64.iso proofs/distro
