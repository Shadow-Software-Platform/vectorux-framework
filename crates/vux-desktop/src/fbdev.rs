//! Zero-`unsafe` Linux Framebuffer (`/dev/fb0`), `evdev` Input, and `/proc` Telemetry Driver.
//!
//! Uses only safe `std::fs::File` seek+write and `sysfs`/`procfs` reads — zero `unsafe` blocks,
//! zero `libc`, zero `mmap`, zero `ioctl`, zero X11/Wayland dependencies.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Linux framebuffer geometry & pixel format metadata from `/sys/class/graphics/fb0/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FbInfo {
    pub width: u32,
    pub height: u32,
    pub bits_per_pixel: u32,
    pub stride_bytes: u32,
}

impl FbInfo {
    /// Probes `/sys/class/graphics/fb0/` for resolution and bpp, falling back to `1024x768@32`.
    pub fn probe_sysfs() -> Self {
        let (width, height) = fs::read_to_string("/sys/class/graphics/fb0/virtual_size")
            .ok()
            .and_then(|s| {
                let mut parts = s.trim().split(',');
                let w = parts.next()?.trim().parse::<u32>().ok()?;
                let h = parts.next()?.trim().parse::<u32>().ok()?;
                if w >= 320 && h >= 240 {
                    Some((w, h))
                } else {
                    None
                }
            })
            .unwrap_or((1024, 768));

        let bits_per_pixel = fs::read_to_string("/sys/class/graphics/fb0/bits_per_pixel")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&b| b == 32 || b == 24 || b == 16)
            .unwrap_or(32);

        let stride_bytes = fs::read_to_string("/sys/class/graphics/fb0/stride")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .filter(|&st| st >= width * (bits_per_pixel / 8))
            .unwrap_or(width * (bits_per_pixel / 8));

        Self {
            width,
            height,
            bits_per_pixel,
            stride_bytes,
        }
    }
}

/// Safe Linux `/dev/fb0` framebuffer handle.
pub struct LinuxFbDevice {
    file: File,
    pub info: FbInfo,
    scratch: Vec<u8>,
}

impl LinuxFbDevice {
    /// Opens `/dev/fb0` (or custom path) for direct safe `seek(0) + write_all` frame blitting.
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let info = FbInfo::probe_sysfs();
        let buf_len = (info.stride_bytes as usize).saturating_mul(info.height as usize);
        Ok(Self {
            file,
            info,
            scratch: vec![0u8; buf_len],
        })
    }

    /// Converts row-major RGBA8 pixels into the framebuffer's native format (BGRA32 / BGR24 / RGB565)
    /// and writes the complete frame to offset 0 of `/dev/fb0`.
    pub fn present_rgba8(&mut self, rgba: &[u8], width: u32, height: u32) -> io::Result<()> {
        let copy_w = (width.min(self.info.width)) as usize;
        let copy_h = (height.min(self.info.height)) as usize;
        let src_w = width as usize;
        let stride = self.info.stride_bytes as usize;

        match self.info.bits_per_pixel {
            32 => {
                for y in 0..copy_h {
                    let src_row = y * src_w * 4;
                    let dst_row = y * stride;
                    for x in 0..copy_w {
                        let si = src_row + x * 4;
                        let di = dst_row + x * 4;
                        if si + 3 < rgba.len() && di + 3 < self.scratch.len() {
                            // Standard Linux vesafb/efifb/bochs-drm little-endian BGRA32
                            self.scratch[di] = rgba[si + 2];
                            self.scratch[di + 1] = rgba[si + 1];
                            self.scratch[di + 2] = rgba[si];
                            self.scratch[di + 3] = 0xFF;
                        }
                    }
                }
            }
            24 => {
                for y in 0..copy_h {
                    let src_row = y * src_w * 4;
                    let dst_row = y * stride;
                    for x in 0..copy_w {
                        let si = src_row + x * 4;
                        let di = dst_row + x * 3;
                        if si + 2 < rgba.len() && di + 2 < self.scratch.len() {
                            self.scratch[di] = rgba[si + 2];
                            self.scratch[di + 1] = rgba[si + 1];
                            self.scratch[di + 2] = rgba[si];
                        }
                    }
                }
            }
            _ => {
                // RGB565 fallback
                for y in 0..copy_h {
                    let src_row = y * src_w * 4;
                    let dst_row = y * stride;
                    for x in 0..copy_w {
                        let si = src_row + x * 4;
                        let di = dst_row + x * 2;
                        if si + 2 < rgba.len() && di + 1 < self.scratch.len() {
                            let r = (rgba[si] as u16) >> 3;
                            let g = (rgba[si + 1] as u16) >> 2;
                            let b = (rgba[si + 2] as u16) >> 3;
                            let px = (r << 11) | (g << 5) | b;
                            let bytes = px.to_le_bytes();
                            self.scratch[di] = bytes[0];
                            self.scratch[di + 1] = bytes[1];
                        }
                    }
                }
            }
        }

        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&self.scratch)?;
        self.file.flush()
    }
}

/// Decoded 24-byte Linux `struct input_event` (64-bit little-endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEvent {
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

impl InputEvent {
    pub const EV_KEY: u16 = 0x01;
    pub const EV_REL: u16 = 0x02;
    pub const KEY_F2: u16 = 60;
    pub const KEY_1: u16 = 2;
    pub const KEY_2: u16 = 3;
    pub const KEY_3: u16 = 4;
    pub const BTN_LEFT: u16 = 0x110;
    pub const REL_X: u16 = 0x00;
    pub const REL_Y: u16 = 0x01;

    /// Parses one 24-byte Linux `input_event` packet without `unsafe`.
    pub fn from_bytes_le(buf: &[u8; 24]) -> Self {
        let ev_type = u16::from_le_bytes([buf[16], buf[17]]);
        let code = u16::from_le_bytes([buf[18], buf[19]]);
        let value = i32::from_le_bytes([buf[20], buf[21], buf[22], buf[23]]);
        Self {
            ev_type,
            code,
            value,
        }
    }

    /// Reads one `input_event` from a `/dev/input/event*` file.
    pub fn read_from(file: &mut File) -> io::Result<Self> {
        let mut buf = [0u8; 24];
        file.read_exact(&mut buf)?;
        Ok(Self::from_bytes_le(&buf))
    }
}

/// Live Linux host telemetry read from `/etc/os-release`, `/proc/meminfo`, and `/proc/uptime`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemTelemetry {
    pub os_pretty_name: String,
    pub mem_used_mb: u64,
    pub mem_total_mb: u64,
    pub uptime_sec: u64,
}

/// Reads live OS/RAM/uptime telemetry on Linux, returning deterministic defaults elsewhere.
pub fn read_system_telemetry() -> SystemTelemetry {
    let os_pretty_name = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "VectorUX OS 1.0 (Debian Bookworm)".to_string());

    let (mem_total_mb, mem_used_mb) = fs::read_to_string("/proc/meminfo")
        .ok()
        .map(|content| {
            let mut total_kb = 0u64;
            let mut avail_kb = 0u64;
            for line in content.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    total_kb = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    avail_kb = rest
                        .split_whitespace()
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                }
            }
            let total_mb = (total_kb / 1024).max(1);
            let used_mb = total_kb.saturating_sub(avail_kb) / 1024;
            (total_mb, used_mb)
        })
        .unwrap_or((1024, 112));

    let uptime_sec = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| {
            s.split_whitespace()
                .next()?
                .split('.')
                .next()?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(4);

    SystemTelemetry {
        os_pretty_name,
        mem_used_mb,
        mem_total_mb,
        uptime_sec,
    }
}
