#!/usr/bin/env bash
set -euo pipefail

# Builds vectorux-os_1.0.0_amd64.deb containing vux-desktop, vux CLI, systemd units, and OS branding.
# Usage: ./distro/build_deb.sh <vux-desktop-bin> <vux-cli-bin> <out-dir>

DESKTOP_BIN="${1:?path to vux-desktop binary required}"
CLI_BIN="${2:?path to vux binary required}"
OUT_DIR="${3:-distro/out}"
PKG_VER="1.0.0"
ARCH="amd64"
PKG_NAME="vectorux-os_${PKG_VER}_${ARCH}"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p \
  "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/etc/systemd/system" \
  "$STAGE/usr/share/vectorux" \
  "$STAGE/etc/vectorux" \
  "$OUT_DIR"

install -m 0755 "$DESKTOP_BIN" "$STAGE/usr/bin/vux-desktop"
install -m 0755 "$CLI_BIN" "$STAGE/usr/bin/vux"
install -m 0644 distro/config/vux-desktop.service "$STAGE/etc/systemd/system/vux-desktop.service"
install -m 0644 distro/config/vux-tty.service "$STAGE/etc/systemd/system/vux-tty.service"
install -m 0644 distro/config/welcome.html "$STAGE/usr/share/vectorux/welcome.html"
install -m 0644 distro/config/os-release "$STAGE/etc/vectorux/os-release"

cat > "$STAGE/DEBIAN/control" <<'EOF'
Package: vectorux-os
Version: 1.0.0
Section: x11
Priority: optional
Architecture: amd64
Maintainer: Shadow Software Platform <engineering@shadow-software-platform.org>
Description: VectorUX OS Pure-Vector Desktop Environment & CLI (Zero-Raster, Zero-OS-Font)
 Provides the zero-dependency, zero-unsafe pure-vector Linux desktop compositor
 (vux-desktop) rendering directly to /dev/fb0 and Class-0 Braille TTY, together
 with the vux CLI and systemd boot units. Requires zero Xorg, Wayland, GTK, Qt,
 FreeType, or Fontconfig packages.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
cp -f /etc/vectorux/os-release /etc/os-release || true
if [ -d /etc/systemd/system ]; then
    mkdir -p /etc/systemd/system/multi-user.target.wants
    ln -sf /etc/systemd/system/vux-desktop.service /etc/systemd/system/multi-user.target.wants/vux-desktop.service
    ln -sf /dev/null /etc/systemd/system/getty@tty1.service
fi
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postinst"

dpkg-deb --build --root-owner-group "$STAGE" "$OUT_DIR/${PKG_NAME}.deb"
sha256sum "$OUT_DIR/${PKG_NAME}.deb" > "$OUT_DIR/${PKG_NAME}.deb.sha256"
echo "[VECTORUX-OS] built Debian package: $OUT_DIR/${PKG_NAME}.deb"
