#!/usr/bin/env bash
set -euo pipefail

# Builds a bootable hybrid BIOS+UEFI Debian Bookworm Live ISO (vectorux-os-1.0.0-amd64.iso)
# with ZERO X11, ZERO Wayland, ZERO GTK/Qt, ZERO FreeType/Fontconfig, booting directly into
# the pure-vector vux-desktop compositor on /dev/fb0.
#
# Usage: ./distro/build_iso.sh <path-to-vectorux-os_1.0.0_amd64.deb> <out-dir>

DEB_PATH="${1:?path to vectorux-os_1.0.0_amd64.deb required}"
OUT_DIR="${2:-distro/out}"
ISO_NAME="vectorux-os-1.0.0-amd64.iso"
WORK_DIR="$(mktemp -d /tmp/vux-iso.XXXXXX)"
trap 'umount -lf "$WORK_DIR/chroot/proc" "$WORK_DIR/chroot/sys" "$WORK_DIR/chroot/dev" 2>/dev/null || true; rm -rf "$WORK_DIR"' EXIT

mkdir -p "$WORK_DIR/chroot" "$WORK_DIR/iso/live" "$WORK_DIR/iso/boot/grub" "$OUT_DIR"

echo "[VECTORUX-OS] Step 1/5: debootstrap minimal Debian Bookworm (zero X11/Wayland/FreeType)"
debootstrap --arch=amd64 --variant=minbase bookworm "$WORK_DIR/chroot" http://deb.debian.org/debian

mount --bind /dev "$WORK_DIR/chroot/dev"
mount -t proc proc "$WORK_DIR/chroot/proc"
mount -t sysfs sysfs "$WORK_DIR/chroot/sys"

echo "[VECTORUX-OS] Step 2/5: installing kernel, live-boot, systemd-sysv, and vectorux-os.deb"
cp "$DEB_PATH" "$WORK_DIR/chroot/tmp/vectorux-os.deb"
chroot "$WORK_DIR/chroot" /bin/bash -e <<'CHROOT_EOF'
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
    linux-image-amd64 \
    live-boot \
    systemd-sysv \
    kbd \
    iproute2 \
    ca-certificates
dpkg -i /tmp/vectorux-os.deb
rm -f /tmp/vectorux-os.deb
echo "vectorux-os" > /etc/hostname
echo "root:vectorux" | chpasswd
apt-get clean
rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/*

# Verify zero raster desktop bloat (no Xorg, Wayland, GTK, Qt, FreeType, Fontconfig)
if dpkg -l | grep -E '^(ii)\s+(xserver-xorg|libgtk|libqt|libfreetype|fontconfig)'; then
    echo "ERROR: forbidden raster desktop package detected!" >&2
    exit 1
fi
echo "[VECTORUX-OS] chroot audit PASS: 0 Xorg/GTK/Qt/FreeType/Fontconfig packages"
CHROOT_EOF

umount -lf "$WORK_DIR/chroot/proc" "$WORK_DIR/chroot/sys" "$WORK_DIR/chroot/dev" || true

echo "[VECTORUX-OS] Step 3/5: staging kernel + initrd + squashfs"
cp "$WORK_DIR/chroot"/boot/vmlinuz-* "$WORK_DIR/iso/live/vmlinuz"
cp "$WORK_DIR/chroot"/boot/initrd.img-* "$WORK_DIR/iso/live/initrd.img"
mksquashfs "$WORK_DIR/chroot" "$WORK_DIR/iso/live/filesystem.squashfs" -comp xz -e boot

echo "[VECTORUX-OS] Step 4/5: installing GRUB hybrid BIOS+UEFI bootloader"
cp distro/config/grub.cfg "$WORK_DIR/iso/boot/grub/grub.cfg"

echo "[VECTORUX-OS] Step 5/5: generating hybrid bootable ISO via grub-mkrescue"
grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$WORK_DIR/iso"
sha256sum "$OUT_DIR/$ISO_NAME" > "$OUT_DIR/$ISO_NAME.sha256"
ls -lh "$OUT_DIR/$ISO_NAME"
echo "[VECTORUX-OS] bootable ISO ready: $OUT_DIR/$ISO_NAME"
