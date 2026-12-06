#!/usr/bin/env bash
set -euo pipefail

# Builds vectorux-os_2.0.0_amd64.deb containing vux-desktop 2.0, vux CLI, systemd units,
# automatic systemd-networkd DHCP, silent fbcon sysctl, disk installer, and OS branding.

DESKTOP_BIN="${1:?path to vux-desktop binary required}"
CLI_BIN="${2:?path to vux binary required}"
OUT_DIR="${3:-distro/out}"
PKG_VER="2.2.0"
ARCH="amd64"
PKG_NAME="vectorux-os_${PKG_VER}_${ARCH}"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p \
  "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/sbin" \
  "$STAGE/etc/systemd/system" \
  "$STAGE/etc/systemd/network" \
  "$STAGE/etc/sysctl.d" \
  "$STAGE/usr/share/vectorux" \
  "$STAGE/etc/vectorux" \
  "$OUT_DIR"

install -m 0755 "$DESKTOP_BIN" "$STAGE/usr/bin/vux-desktop"
install -m 0755 "$CLI_BIN" "$STAGE/usr/bin/vux"
install -m 0755 distro/config/vux-install "$STAGE/usr/sbin/vux-install"
install -m 0644 distro/config/vux-desktop.service "$STAGE/etc/systemd/system/vux-desktop.service"
install -m 0644 distro/config/vux-tty.service "$STAGE/etc/systemd/system/vux-tty.service"
install -m 0644 distro/config/20-wired.network "$STAGE/etc/systemd/network/20-wired.network"
install -m 0644 distro/config/99-vectorux-sysctl.conf "$STAGE/etc/sysctl.d/99-vectorux-sysctl.conf"
install -m 0644 distro/config/welcome.html "$STAGE/usr/share/vectorux/welcome.html"
install -m 0644 distro/config/os-release "$STAGE/etc/vectorux/os-release"

cat > "$STAGE/DEBIAN/control" <<'EOF'
Package: vectorux-os
Version: 2.2.0
Section: misc
Priority: optional
Architecture: amd64
Maintainer: Shadow Software Platform <engineering@shadow-software-platform.org>
Description: VectorUX OS 2.0 Aurora Pure-Vector Desktop Environment & CLI
 Provides the zero-dependency, zero-unsafe pure-vector Linux desktop compositor
 (vux-desktop 2.0) with 8 native interactive applications (Bash Terminal, File
 Manager, Code Editor, Vector HTML5/SVG Browser, Live System Monitor, Scientific
 Calculator, Vector Drawing Studio, Settings), direct /dev/fb0 + Linux evdev
 mouse/tablet/keyboard support, automatic DHCP networking, and vux CLI.
 Requires zero Xorg, Wayland, GTK, Qt, FreeType, or Fontconfig packages.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
cp -f /etc/vectorux/os-release /etc/os-release || true
if [ -d /etc/systemd/system ]; then
    mkdir -p /etc/systemd/system/multi-user.target.wants
    mkdir -p /etc/systemd/system/network-online.target.wants
    ln -sf /etc/systemd/system/vux-desktop.service /etc/systemd/system/multi-user.target.wants/vux-desktop.service
    ln -sf /dev/null /etc/systemd/system/getty@tty1.service
    if [ -f /lib/systemd/system/systemd-networkd.service ]; then
        ln -sf /lib/systemd/system/systemd-networkd.service /etc/systemd/system/multi-user.target.wants/systemd-networkd.service
    fi
    if [ -f /lib/systemd/system/systemd-resolved.service ]; then
        ln -sf /lib/systemd/system/systemd-resolved.service /etc/systemd/system/multi-user.target.wants/systemd-resolved.service
    fi
fi
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postinst"

dpkg-deb --build --root-owner-group "$STAGE" "$OUT_DIR/${PKG_NAME}.deb"
sha256sum "$OUT_DIR/${PKG_NAME}.deb" > "$OUT_DIR/${PKG_NAME}.deb.sha256"
echo "[VECTORUX-OS] built Debian package: $OUT_DIR/${PKG_NAME}.deb"
