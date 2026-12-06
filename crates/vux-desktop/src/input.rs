//! Zero-`unsafe` Linux Multi-Device `evdev` Input Subsystem (`input.rs`).
//!
//! Spawns safe reader threads across `/dev/input/event0..event31` (with hotplug rescan)
//! supporting:
//! - VirtualBox seamless USB Tablet (`ABS_X`/`ABS_Y` `0..=32767`)
//! - VirtualBox Guest Additions mouse integration (`ABS_X`/`ABS_Y` `0..=65535`)
//! - PS/2 & USB relative mice (`REL_X`, `REL_Y`, `REL_WHEEL`, `BTN_LEFT/RIGHT/MIDDLE`)
//! - Full US QWERTY keyboards (`EV_KEY`, Shift, Ctrl, Alt, Super, CapsLock, Arrows, F1-F12)

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

/// Decoded 24-byte Linux `struct input_event` (64-bit little-endian).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawInputEvent {
    pub ev_type: u16,
    pub code: u16,
    pub value: i32,
}

impl RawInputEvent {
    pub const EV_SYN: u16 = 0x00;
    pub const EV_KEY: u16 = 0x01;
    pub const EV_REL: u16 = 0x02;
    pub const EV_ABS: u16 = 0x03;

    pub const REL_X: u16 = 0x00;
    pub const REL_Y: u16 = 0x01;
    pub const REL_WHEEL: u16 = 0x08;

    pub const ABS_X: u16 = 0x00;
    pub const ABS_Y: u16 = 0x01;

    pub const BTN_LEFT: u16 = 0x110;
    pub const BTN_RIGHT: u16 = 0x111;
    pub const BTN_MIDDLE: u16 = 0x112;

    pub const KEY_ESC: u16 = 1;
    pub const KEY_BACKSPACE: u16 = 14;
    pub const KEY_TAB: u16 = 15;
    pub const KEY_ENTER: u16 = 28;
    pub const KEY_LEFTCTRL: u16 = 29;
    pub const KEY_LEFTSHIFT: u16 = 42;
    pub const KEY_RIGHTSHIFT: u16 = 54;
    pub const KEY_LEFTALT: u16 = 56;
    pub const KEY_SPACE: u16 = 57;
    pub const KEY_CAPSLOCK: u16 = 58;
    pub const KEY_F1: u16 = 59;
    pub const KEY_F2: u16 = 60;
    pub const KEY_F3: u16 = 61;
    pub const KEY_F4: u16 = 62;
    pub const KEY_F5: u16 = 63;
    pub const KEY_F11: u16 = 87;
    pub const KEY_F12: u16 = 88;
    pub const KEY_KPENTER: u16 = 96;
    pub const KEY_RIGHTCTRL: u16 = 97;
    pub const KEY_SYSRQ: u16 = 99;
    pub const KEY_RIGHTALT: u16 = 100;
    pub const KEY_HOME: u16 = 102;
    pub const KEY_UP: u16 = 103;
    pub const KEY_PAGEUP: u16 = 104;
    pub const KEY_LEFT: u16 = 105;
    pub const KEY_RIGHT: u16 = 106;
    pub const KEY_END: u16 = 107;
    pub const KEY_DOWN: u16 = 108;
    pub const KEY_PAGEDOWN: u16 = 109;
    pub const KEY_DELETE: u16 = 111;
    pub const KEY_LEFTMETA: u16 = 125;
    pub const KEY_RIGHTMETA: u16 = 126;

    /// Parses one 24-byte Linux `input_event` packet cleanly without `unsafe`.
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
}

/// Mouse button identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Keyboard modifier flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyMods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
    pub caps_lock: bool,
}

/// High-level input event delivered to the desktop compositor.
#[derive(Debug, Clone, PartialEq)]
pub enum InputMsg {
    MouseMoveRel { dx: i32, dy: i32 },
    MouseMoveAbs { norm_x: f32, norm_y: f32 },
    MouseButton { button: MouseButton, pressed: bool },
    MouseWheel { delta: i32 },
    Key { code: u16, pressed: bool, repeat: bool },
}

/// Maps a Linux `EV_KEY` scancode + modifier state into a printable ASCII character (US QWERTY).
pub fn keycode_to_char(code: u16, mods: KeyMods) -> Option<char> {
    let shift = mods.shift;
    let upper = mods.shift ^ mods.caps_lock;
    let ch = match code {
        2 => if shift { '!' } else { '1' },
        3 => if shift { '@' } else { '2' },
        4 => if shift { '#' } else { '3' },
        5 => if shift { '$' } else { '4' },
        6 => if shift { '%' } else { '5' },
        7 => if shift { '^' } else { '6' },
        8 => if shift { '&' } else { '7' },
        9 => if shift { '*' } else { '8' },
        10 => if shift { '(' } else { '9' },
        11 => if shift { ')' } else { '0' },
        12 => if shift { '_' } else { '-' },
        13 => if shift { '+' } else { '=' },
        16 => if upper { 'Q' } else { 'q' },
        17 => if upper { 'W' } else { 'w' },
        18 => if upper { 'E' } else { 'e' },
        19 => if upper { 'R' } else { 'r' },
        20 => if upper { 'T' } else { 't' },
        21 => if upper { 'Y' } else { 'y' },
        22 => if upper { 'U' } else { 'u' },
        23 => if upper { 'I' } else { 'i' },
        24 => if upper { 'O' } else { 'o' },
        25 => if upper { 'P' } else { 'p' },
        26 => if shift { '{' } else { '[' },
        27 => if shift { '}' } else { ']' },
        30 => if upper { 'A' } else { 'a' },
        31 => if upper { 'S' } else { 's' },
        32 => if upper { 'D' } else { 'd' },
        33 => if upper { 'F' } else { 'f' },
        34 => if upper { 'G' } else { 'g' },
        35 => if upper { 'H' } else { 'h' },
        36 => if upper { 'J' } else { 'j' },
        37 => if upper { 'K' } else { 'k' },
        38 => if upper { 'L' } else { 'l' },
        39 => if shift { ':' } else { ';' },
        40 => if shift { '"' } else { '\'' },
        41 => if shift { '~' } else { '`' },
        43 => if shift { '|' } else { '\\' },
        44 => if upper { 'Z' } else { 'z' },
        45 => if upper { 'X' } else { 'x' },
        46 => if upper { 'C' } else { 'c' },
        47 => if upper { 'V' } else { 'v' },
        48 => if upper { 'B' } else { 'b' },
        49 => if upper { 'N' } else { 'n' },
        50 => if upper { 'M' } else { 'm' },
        51 => if shift { '<' } else { ',' },
        52 => if shift { '>' } else { '.' },
        53 => if shift { '?' } else { '/' },
        57 => ' ',
        // Keypad digits & operators
        55 => '*',
        71 => '7',
        72 => '8',
        73 => '9',
        74 => '-',
        75 => '4',
        76 => '5',
        77 => '6',
        78 => '+',
        79 => '1',
        80 => '2',
        81 => '3',
        82 => '0',
        83 => '.',
        98 => '/',
        _ => return None,
    };
    Some(ch)
}

/// Spawns zero-`unsafe` background threads monitoring all `/dev/input/event*` devices.
pub fn spawn_linux_input_hub() -> Receiver<InputMsg> {
    let (tx, rx) = mpsc::channel::<InputMsg>();

    thread::spawn(move || {
        let mut opened: HashSet<String> = HashSet::new();
        loop {
            for idx in 0..32 {
                let path = format!("/dev/input/event{idx}");
                if opened.contains(&path) {
                    continue;
                }
                if let Ok(file) = File::open(&path) {
                    let sys_name = fs::read_to_string(format!(
                        "/sys/class/input/event{idx}/device/name"
                    ))
                    .unwrap_or_default();
                    let abs_max = if sys_name.to_ascii_lowercase().contains("mouse integration") {
                        65_535.0f32
                    } else {
                        32_767.0f32
                    };
                    opened.insert(path.clone());
                    let tx_dev = tx.clone();
                    thread::spawn(move || {
                        run_evdev_reader(file, abs_max, tx_dev);
                    });
                }
            }
            thread::sleep(Duration::from_secs(2));
        }
    });

    rx
}

fn run_evdev_reader(mut file: File, initial_abs_max: f32, tx: Sender<InputMsg>) {
    let mut buf = [0u8; 24];
    let mut abs_max_x = initial_abs_max;
    let mut abs_max_y = initial_abs_max;
    let mut cur_abs_x: Option<i32> = None;
    let mut cur_abs_y: Option<i32> = None;
    let mut abs_dirty = false;
    let mut rel_dx = 0i32;
    let mut rel_dy = 0i32;

    while file.read_exact(&mut buf).is_ok() {
        let ev = RawInputEvent::from_bytes_le(&buf);
        match ev.ev_type {
            RawInputEvent::EV_REL => match ev.code {
                RawInputEvent::REL_X => rel_dx = rel_dx.saturating_add(ev.value),
                RawInputEvent::REL_Y => rel_dy = rel_dy.saturating_add(ev.value),
                RawInputEvent::REL_WHEEL => {
                    let _ = tx.send(InputMsg::MouseWheel { delta: ev.value });
                }
                _ => {}
            },
            RawInputEvent::EV_ABS => match ev.code {
                RawInputEvent::ABS_X => {
                    if ev.value as f32 > abs_max_x {
                        abs_max_x = 65_535.0;
                    }
                    cur_abs_x = Some(ev.value.max(0));
                    abs_dirty = true;
                }
                RawInputEvent::ABS_Y => {
                    if ev.value as f32 > abs_max_y {
                        abs_max_y = 65_535.0;
                    }
                    cur_abs_y = Some(ev.value.max(0));
                    abs_dirty = true;
                }
                _ => {}
            },
            RawInputEvent::EV_KEY => match ev.code {
                RawInputEvent::BTN_LEFT => {
                    let _ = tx.send(InputMsg::MouseButton {
                        button: MouseButton::Left,
                        pressed: ev.value != 0,
                    });
                }
                RawInputEvent::BTN_RIGHT => {
                    let _ = tx.send(InputMsg::MouseButton {
                        button: MouseButton::Right,
                        pressed: ev.value != 0,
                    });
                }
                RawInputEvent::BTN_MIDDLE => {
                    let _ = tx.send(InputMsg::MouseButton {
                        button: MouseButton::Middle,
                        pressed: ev.value != 0,
                    });
                }
                code => {
                    let pressed = ev.value != 0;
                    let repeat = ev.value == 2;
                    let _ = tx.send(InputMsg::Key {
                        code,
                        pressed,
                        repeat,
                    });
                }
            },
            RawInputEvent::EV_SYN => {
                if rel_dx != 0 || rel_dy != 0 {
                    let _ = tx.send(InputMsg::MouseMoveRel {
                        dx: rel_dx,
                        dy: rel_dy,
                    });
                    rel_dx = 0;
                    rel_dy = 0;
                }
                if abs_dirty {
                    if let (Some(ax), Some(ay)) = (cur_abs_x, cur_abs_y) {
                        let _ = tx.send(InputMsg::MouseMoveAbs {
                            norm_x: (ax as f32 / abs_max_x).clamp(0.0, 1.0),
                            norm_y: (ay as f32 / abs_max_y).clamp(0.0, 1.0),
                        });
                    }
                    abs_dirty = false;
                }
            }
            _ => {}
        }
    }
}
