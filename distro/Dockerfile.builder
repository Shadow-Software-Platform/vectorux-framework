# Reproducible Debian Bookworm builder + QEMU boot verifier for VectorUX OS
FROM rust:1.90-bookworm

ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    debootstrap \
    squashfs-tools \
    xorriso \
    grub-pc-bin \
    grub-efi-amd64-bin \
    mtools \
    dosfstools \
    dpkg-dev \
    qemu-system-x86 \
    python3 \
    python3-pil \
    && apt-get clean && rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
