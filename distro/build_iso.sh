#!/usr/bin/env bash
set -euo pipefail

# Builds a bootable hybrid BIOS+UEFI Debian Bookworm Live ISO (vectorux-os-2.0.0-amd64.iso)
# with full daily-driver CLI utilities, automatic DHCP networking, normal sudo user `vux`,
# pre-populated Documents/, and ZERO X11/Wayland/GTK/Qt/FreeType/Fontconfig bloat.

DEB_PATH="${1:?path to vectorux-os_2.0.0_amd64.deb required}"
OUT_DIR="${2:-distro/out}"
ISO_NAME="vectorux-os-2.2.0-amd64.iso"
WORK_DIR="$(mktemp -d /tmp/vux-iso.XXXXXX)"
cleanup() {
    set +e
    for m in proc sys dev; do
        if mountpoint -q "$WORK_DIR/chroot/$m" 2>/dev/null; then
            umount -lf "$WORK_DIR/chroot/$m" 2>/dev/null || true
        fi
    done
    if ! mountpoint -q "$WORK_DIR/chroot/proc" 2>/dev/null \
       && ! mountpoint -q "$WORK_DIR/chroot/sys" 2>/dev/null \
       && ! mountpoint -q "$WORK_DIR/chroot/dev" 2>/dev/null; then
        rm -rf "$WORK_DIR"
    else
        echo "[VECTORUX-OS] WARNING: skipping rm -rf '$WORK_DIR' because chroot mount(s) remain active" >&2
    fi
}
trap cleanup EXIT

mkdir -p "$WORK_DIR/chroot" "$WORK_DIR/iso/live" "$WORK_DIR/iso/boot/grub" "$OUT_DIR"

echo "[VECTORUX-OS] Step 1/5: debootstrap minimal Debian Bookworm (zero X11/Wayland/FreeType)"
debootstrap --arch=amd64 --variant=minbase bookworm "$WORK_DIR/chroot" http://deb.debian.org/debian

mount --bind /dev "$WORK_DIR/chroot/dev"
mount -t proc proc "$WORK_DIR/chroot/proc"
mount -t sysfs sysfs "$WORK_DIR/chroot/sys"

echo "[VECTORUX-OS] Step 2/5: installing kernel, live-boot, networking, daily-driver CLI suite, and vectorux-os.deb"
cp "$DEB_PATH" "$WORK_DIR/chroot/tmp/vectorux-os.deb"
chroot "$WORK_DIR/chroot" /bin/bash -e <<'CHROOT_EOF'
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
    linux-image-amd64 \
    live-boot \
    systemd-sysv \
    systemd-resolved \
    sudo \
    kbd \
    iproute2 \
    iputils-ping \
    curl \
    wget \
    ca-certificates \
    openssh-client \
    procps \
    less \
    file \
    tar \
    gzip \
    unzip \
    python3 \
    git \
    nano \
    parted \
    e2fsprogs \
    dosfstools \
    rsync \
    extlinux \
    syslinux-common \
    usbutils \
    pciutils \
    vpx-tools \
    opus-tools \
    alsa-utils \
    libjpeg-turbo-progs \
    netpbm \
    webp
# Install pinned pure-Python yt-dlp 2026.12.06 (zero FreeType/X11) verified against upstream SHA2-256SUMS
YTDLP_TAG="2026.12.06"
YTDLP_SHA256="72dc239eb5d7706361f166198753981d5353ef2d44672d0a5034a57ce595b26d"
curl -fsSL "https://github.com/yt-dlp/yt-dlp/releases/download/${YTDLP_TAG}/yt-dlp" -o /usr/local/bin/yt-dlp
echo "${YTDLP_SHA256}  /usr/local/bin/yt-dlp" | sha256sum -c -
chmod 0755 /usr/local/bin/yt-dlp
dpkg -i /tmp/vectorux-os.deb
rm -f /tmp/vectorux-os.deb

echo "vectorux-os" > /etc/hostname
cat > /etc/hosts <<'HOSTS'
127.0.0.1 localhost
127.0.1.1 vectorux-os
HOSTS
ln -sf /run/systemd/resolve/stub-resolv.conf /etc/resolv.conf || true

echo "root:vectorux" | chpasswd
if ! id -u vux >/dev/null 2>&1; then
    useradd -m -s /bin/bash -G sudo,video,input,audio vux
    echo "vux:vux" | chpasswd
    echo "vux ALL=(ALL) NOPASSWD:ALL" > /etc/sudoers.d/vux
    chmod 0440 /etc/sudoers.d/vux
fi

# Pre-populate rich user Documents so VUX Files, Editor, Browser, and Terminal work immediately
mkdir -p /home/vux/Desktop /home/vux/Documents /home/vux/Projects
cat > /home/vux/Documents/README.txt <<'DOC'
VectorUX OS 2.0 (Aurora Analytical / Debian Bookworm)
=====================================================

Quick Shortcuts:
  Super (Windows key)  : Open Start Menu & Instant App Search
  F2                   : Toggle Full UI Wireframe / X-Ray Mode
  Ctrl + Alt + T       : Launch VUX Terminal
  Alt + Tab            : Switch Windows
  Alt + F4             : Close Focused Window
  Super + Left / Right : Snap Window Left / Right Half
  Super + Up           : Maximize Focused Window
  Ctrl + S (in Editor) : Save File Directly to Disk
  Right-Click Desktop  : Context Menu

Credentials:
  User: vux  (password: vux, passwordless sudo)
  Root: root (password: vectorux)

Install to Hard Disk / VirtualBox VDI:
  sudo vux-install /dev/sda
DOC

cat > /home/vux/Documents/hello.rs <<'RS'
// VectorUX OS 2.0 — Pure-Vector Rust Example
// Edit this file and press Ctrl+S to save directly to disk!

fn main() {
    let distro = "VectorUX OS 2.0 (Debian Bookworm)";
    let z_buffer_bytes = 0usize;
    let os_bitmap_fonts = 0usize;
    println!("{distro}: {z_buffer_bytes} B Z-buffer, {os_bitmap_fonts} OS fonts.");
}
RS

cat > /home/vux/Documents/demo.py <<'PY'
#!/usr/bin/env python3
"""Run me in VUX Terminal with: python3 ~/Documents/demo.py"""
import platform, os

print("VectorUX OS 2.0 Python Environment Ready")
print(f"Kernel : {platform.system()} {platform.release()} ({platform.machine()})")
print(f"CPUs   : {os.cpu_count()}")
PY

cp /usr/share/vectorux/welcome.html /home/vux/Documents/welcome.html
chown -R vux:vux /home/vux

# Ensure /etc/network/interfaces directory exists for live-boot init
mkdir -p /etc/network

apt-get clean
rm -rf /var/lib/apt/lists/* /tmp/* /var/tmp/*

# Enforce ZERO raster desktop bloat (no Xorg, Wayland, GTK, Qt, FreeType, Fontconfig)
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
# Keep /boot inside filesystem.squashfs so `vux-install` copies kernel+initrd for bootable disk installs!
mksquashfs "$WORK_DIR/chroot" "$WORK_DIR/iso/live/filesystem.squashfs" -comp xz

echo "[VECTORUX-OS] Step 4/5: installing GRUB hybrid BIOS+UEFI bootloader"
cp distro/config/grub.cfg "$WORK_DIR/iso/boot/grub/grub.cfg"

echo "[VECTORUX-OS] Step 5/5: generating hybrid bootable ISO via grub-mkrescue"
grub-mkrescue -o "$OUT_DIR/$ISO_NAME" "$WORK_DIR/iso"
sha256sum "$OUT_DIR/$ISO_NAME" > "$OUT_DIR/$ISO_NAME.sha256"
ls -lh "$OUT_DIR/$ISO_NAME"
echo "[VECTORUX-OS] bootable ISO ready: $OUT_DIR/$ISO_NAME"
