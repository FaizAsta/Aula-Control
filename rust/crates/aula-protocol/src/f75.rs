//! The F75 family wire format: the 20-byte dongle packets, the 520-byte cable
//! feature reports, and the fields inside the LED block (port of `protocol.js`).

use std::collections::HashMap;

pub const REPORT_ID: u8 = 0x13;
pub const PACKET_LEN: usize = 20;
pub const CHUNK: usize = 14;
pub const LED_SIZE: usize = 128;

/// Command ids of the dongle protocol.
pub mod cmd {
    pub const SET_MATRIX: u8 = 0x01;
    pub const SET_COLORS: u8 = 0x02;
    pub const SET_LED: u8 = 0x04;
    pub const SET_RGBTAB: u8 = 0x09;
    pub const GET_ONLINE: u8 = 0x07;
    pub const GET_MATRIX: u8 = 0x41;
    pub const GET_COLORS: u8 = 0x42;
    pub const GET_LED: u8 = 0x44;
    pub const GET_RGBTAB: u8 = 0x49;
    pub const GET_STATUS: u8 = 0x4a;
    pub const EVENT: u8 = 0x0a;
    pub const SAVE: u8 = 0x0a;
    pub const REALTIME: u8 = 0x88;
}

pub const FEATURE_ID: u8 = 0x06;
/// Length of a cable feature report, with the report id.
pub const FEATURE_LEN: usize = 520;
pub const FEATURE_HEAD: usize = 8;

/// One block that can be read and written over the cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wire {
    pub read: u8,
    pub write: u8,
    pub size: u16,
    /// The least that is taken for a real key layer (0 for the other blocks).
    pub min: u16,
}

pub const WIRE_LED: Wire = Wire {
    read: 0x84,
    write: 0x04,
    size: 0x80,
    min: 0,
};
pub const WIRE_RGB: Wire = Wire {
    read: 0x8a,
    write: 0x0a,
    size: 0x200,
    min: 0,
};
pub const WIRE_COLORS: Wire = Wire {
    read: 0x86,
    write: 0x06,
    size: 0x17a,
    min: 0,
};
pub const WIRE_MATRIX: Wire = Wire {
    read: 0x83,
    write: 0x03,
    size: 0x200,
    min: 0x80,
};

/// Byte positions inside the 128-byte LED block.
pub const OFF_APPLY: usize = 0x09;
pub const OFF_MODE: usize = 0x0a;
pub const OFF_KNOB: usize = 0x0b;
pub const OFF_COLOR_MODE: usize = 0x0c;
pub const OFF_SLEEP: usize = 0x18;
pub const OFF_SLOTS: usize = 0x3a;

pub const MODE_CUSTOM: u8 = 21;
pub const MODE_OFF: u8 = 0;
pub const LEVEL_MAX: u8 = 4;
pub const BRIGHT_CAP: u8 = 9;
pub const MULTICOLOR: u8 = 7;
const COLOR_LIGHTS: usize = 126;

/// One built-in lighting effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effect {
    pub mode: u8,
    pub name: &'static str,
    pub speed: bool,
    pub color: bool,
    pub multi: bool,
    pub custom: bool,
    pub off: bool,
    pub slot: i32,
    pub bright_slot: i32,
    pub colorful: bool,
}

const fn fx(mode: u8, name: &'static str, speed: bool, color: bool, multi: bool) -> Effect {
    let custom = mode == MODE_CUSTOM;
    Effect {
        mode,
        name,
        speed,
        color,
        multi,
        custom,
        off: false,
        slot: if custom { 18 } else { mode as i32 - 1 },
        bright_slot: mode as i32 - 1,
        colorful: !custom && !color && !multi,
    }
}

pub const EFFECTS: [Effect; 16] = [
    fx(1, "Static", false, true, false),
    fx(2, "Breathing", true, true, true),
    fx(3, "Rainbow", true, false, false),
    fx(4, "Flash away", true, true, true),
    fx(5, "Raindrops", true, true, true),
    fx(6, "Rainbow wheel", true, true, true),
    fx(7, "Ripples", true, true, true),
    fx(8, "Twinkling stars", true, true, true),
    fx(10, "Snake", true, true, true),
    fx(11, "Neon stream", true, true, true),
    fx(12, "Reactive", true, true, true),
    fx(13, "Sine wave", true, true, true),
    fx(15, "Windmill", true, false, false),
    fx(16, "Color waterfall", true, false, false),
    fx(17, "Blossom", true, false, false),
    fx(21, "Per-key", false, false, false),
];

pub const EFFECT_OFF: Effect = Effect {
    mode: MODE_OFF,
    name: "Off",
    speed: false,
    color: false,
    multi: false,
    custom: false,
    off: true,
    slot: -1,
    bright_slot: -1,
    colorful: false,
};

/// The effect for a mode number, or `None` if the app does not know it.
pub fn effect_of(mode: u8) -> Option<Effect> {
    if mode == MODE_OFF {
        return Some(EFFECT_OFF);
    }
    EFFECTS.iter().copied().find(|e| e.mode == mode)
}

/// Sleep timer choices: seconds and the byte the keyboard stores (seconds / 30).
pub const SLEEP_SECONDS: [u16; 9] = [60, 90, 120, 180, 240, 300, 600, 900, 1200];

fn js_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

fn clamp(v: i64, lo: i64, hi: i64) -> i64 {
    v.max(lo).min(hi)
}

// ---------------------------------------------------------------- dongle packets

/// Sum of the first 19 bytes, modulo 256.
pub fn checksum(p: &[u8]) -> u8 {
    let mut s: u32 = 0;
    for b in p.iter().take(19) {
        s += u32::from(*b);
    }
    (s & 0xff) as u8
}

pub fn sum_ok(p: &[u8]) -> bool {
    p.len() >= PACKET_LEN && p[PACKET_LEN - 1] == checksum(p)
}

/// One 20-byte packet. At most 14 bytes of `data` are used.
pub fn build_packet(cmd: u8, total: u8, idx: u8, sub_len: u8, data: &[u8]) -> [u8; PACKET_LEN] {
    let mut p = [0u8; PACKET_LEN];
    p[0] = REPORT_ID;
    p[1] = cmd;
    p[2] = total;
    p[3] = idx;
    p[4] = sub_len;
    let n = data.len().min(CHUNK);
    p[5..5 + n].copy_from_slice(&data[..n]);
    p[19] = checksum(&p);
    p
}

/// A report as read from the keyboard, with or without the report id in front.
pub fn normalize_input(raw: &[u8]) -> Option<[u8; PACKET_LEN]> {
    let mut out = [0u8; PACKET_LEN];
    if raw.len() == PACKET_LEN && raw[0] == REPORT_ID {
        out.copy_from_slice(raw);
    } else if raw.len() == PACKET_LEN - 1 {
        out[0] = REPORT_ID;
        out[1..].copy_from_slice(raw);
    } else {
        return None;
    }
    Some(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fragment {
    pub cmd: u8,
    pub error: bool,
    pub total: u8,
    pub idx: u8,
    pub sub: u8,
    pub len: usize,
    pub data: Vec<u8>,
}

pub fn parse_fragment(r: &[u8; PACKET_LEN]) -> Fragment {
    let len = usize::from(r[4] & 0x0f).min(CHUNK);
    Fragment {
        cmd: r[1] & 0x7f,
        error: (r[1] & 0x80) != 0 || (r[2] & 0x80) != 0,
        total: r[2] & 0x7f,
        idx: r[3],
        sub: r[4] >> 4,
        len,
        data: r[5..5 + len].to_vec(),
    }
}

pub fn split_chunks(data: &[u8]) -> Vec<&[u8]> {
    data.chunks(CHUNK).collect()
}

pub fn has_all_parts(parts: &HashMap<usize, Vec<u8>>, total: usize) -> bool {
    total > 0 && (0..total).all(|k| parts.contains_key(&k))
}

pub fn join_parts(parts: &HashMap<usize, Vec<u8>>, total: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for k in 0..total {
        if let Some(part) = parts.get(&k) {
            out.extend_from_slice(part);
        }
    }
    out
}

/// The keyboard's "save" command.
pub fn build_save() -> [u8; PACKET_LEN] {
    build_packet(cmd::SAVE, 1, 0, 4, &[0x07])
}

// ---------------------------------------------------------------- cable feature reports

/// Too much data for one 520-byte report.
#[derive(Debug, PartialEq, Eq)]
pub struct TooMuchData;

/// One cable feature report: id, command, layer, address 00 00 01 00, size, data.
pub fn build_feature(
    cmd: u8,
    size: u16,
    data: &[u8],
    sub: u8,
) -> Result<[u8; FEATURE_LEN], TooMuchData> {
    if data.len() > FEATURE_LEN - FEATURE_HEAD {
        return Err(TooMuchData);
    }
    let mut p = [0u8; FEATURE_LEN];
    p[0] = FEATURE_ID;
    p[1] = cmd;
    p[2] = sub;
    p[4] = 0x01;
    p[6] = (size & 0xff) as u8;
    p[7] = (size >> 8) as u8;
    p[FEATURE_HEAD..FEATURE_HEAD + data.len()].copy_from_slice(data);
    Ok(p)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feature {
    pub cmd: u8,
    pub size: u16,
    pub data: Vec<u8>,
}

/// Reads a feature report. The report id in front is optional.
pub fn parse_feature(raw: &[u8], cmd: u8) -> Option<Feature> {
    if raw.len() < FEATURE_HEAD - 1 {
        return None;
    }
    let mut b = raw;
    if b.len() >= FEATURE_HEAD && b[0] == FEATURE_ID && b[1] == cmd {
        b = &b[1..];
    }
    if b[0] != cmd {
        return None;
    }
    let size = u16::from(b[5]) | (u16::from(b[6]) << 8);
    let have = b.len() - (FEATURE_HEAD - 1);
    let n = if size > 0 && usize::from(size) <= have {
        usize::from(size)
    } else {
        have
    };
    Some(Feature {
        cmd: b[0],
        size,
        data: b[FEATURE_HEAD - 1..FEATURE_HEAD - 1 + n].to_vec(),
    })
}

// ---------------------------------------------------------------- the LED block

pub fn is_valid_led(led: &[u8]) -> bool {
    led.len() >= LED_SIZE && led[0x7e] == 0x5a && led[0x7f] == 0xa5
}

fn slot_byte(slot: i32, i: usize) -> usize {
    OFF_SLOTS + 2 * slot as usize + i
}

pub fn get_mode(led: &[u8]) -> u8 {
    led[OFF_MODE]
}

pub fn set_mode(led: &mut [u8], mode: u8) {
    led[OFF_MODE] = mode;
}

fn bright_index(e: &Effect) -> i32 {
    if e.bright_slot >= 0 {
        e.bright_slot
    } else {
        e.slot
    }
}

pub fn get_brightness(led: &[u8], effect: Option<&Effect>) -> u8 {
    let Some(e) = effect else { return 0 };
    if e.slot < 0 {
        return 0;
    }
    let v = led[slot_byte(bright_index(e), 0)];
    if v <= BRIGHT_CAP { v } else { LEVEL_MAX }
}

pub fn set_brightness(led: &mut [u8], effect: Option<&Effect>, v: f64) {
    let Some(e) = effect else { return };
    if e.slot < 0 {
        return;
    }
    let level = clamp(js_round(v), 0, i64::from(BRIGHT_CAP)) as u8;
    led[slot_byte(bright_index(e), 0)] = level;
    if e.bright_slot >= 0 && e.bright_slot != e.slot {
        led[slot_byte(e.slot, 0)] = level;
    }
}

pub fn get_speed(led: &[u8], effect: Option<&Effect>) -> u8 {
    match effect {
        Some(e) if e.slot >= 0 => (led[slot_byte(e.slot, 1)] >> 4).min(LEVEL_MAX),
        _ => 0,
    }
}

pub fn set_speed(led: &mut [u8], effect: Option<&Effect>, v: f64) {
    let Some(e) = effect else { return };
    if e.slot < 0 {
        return;
    }
    let o = slot_byte(e.slot, 1);
    let level = clamp(js_round(v), 0, i64::from(LEVEL_MAX)) as u8;
    led[o] = (level << 4) | (led[o] & 0x0f);
}

pub fn get_color_index(led: &[u8], effect: Option<&Effect>) -> u8 {
    match effect {
        Some(e) if e.slot >= 0 => led[slot_byte(e.slot, 1)] & 0x0f,
        _ => 0,
    }
}

pub fn set_color_index(led: &mut [u8], effect: Option<&Effect>, idx: f64) {
    let Some(e) = effect else { return };
    if e.slot < 0 {
        return;
    }
    let o = slot_byte(e.slot, 1);
    let index = clamp(js_round(idx), 0, i64::from(MULTICOLOR)) as u8;
    led[o] = (led[o] & 0xf0) | index;
}

/// The colour index the keyboard will really use for this effect.
pub fn effective_color_index(led: &[u8], effect: Option<&Effect>) -> u8 {
    let Some(e) = effect else { return 0 };
    if e.slot < 0 {
        return 0;
    }
    if e.colorful {
        return MULTICOLOR;
    }
    let i = get_color_index(led, Some(e));
    if !e.multi && i == MULTICOLOR { 0 } else { i }
}

pub fn settle_color(led: &mut [u8], effect: Option<&Effect>) {
    let Some(e) = effect else { return };
    if e.slot < 0 || e.custom {
        return;
    }
    let idx = effective_color_index(led, Some(e));
    set_color_index(led, Some(e), f64::from(idx));
}

/// The LED block as it is written back: apply flag set for the cable's per-key mode,
/// colour mode 1 and the colour index settled (unless `colour` is false).
pub fn prepare_led_for_write(
    led: &[u8],
    effect: Option<&Effect>,
    wired: bool,
    colour: bool,
) -> Vec<u8> {
    let mut out = led.to_vec();
    out[OFF_APPLY] = u8::from(wired && out[OFF_MODE] == MODE_CUSTOM);
    if colour {
        out[OFF_COLOR_MODE] = 1;
        settle_color(&mut out, effect);
    }
    out
}

/// True if going from `before` to `after` changes the mode or a colour index.
pub fn edits_colour(before: &[u8], after: &[u8]) -> bool {
    if before.len() != after.len() || before[OFF_MODE] != after[OFF_MODE] {
        return true;
    }
    let mut i = OFF_SLOTS + 1;
    while i < OFF_SLOTS + 2 * 19 {
        if (before[i] ^ after[i]) & 0x0f != 0 {
            return true;
        }
        i += 2;
    }
    false
}

/// The remembered block, but with the knob byte the keyboard has now.
pub fn keep_led_for(remembered: &[u8], live: &[u8]) -> Vec<u8> {
    let mut out = remembered.to_vec();
    if live.len() == out.len() {
        out[OFF_KNOB] = live[OFF_KNOB];
    }
    out
}

/// Equal apart from the apply flag.
pub fn same_led(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .enumerate()
            .all(|(i, (x, y))| i == OFF_APPLY || x == y)
}

pub fn get_sleep_value(led: &[u8]) -> u8 {
    led[OFF_SLEEP]
}

pub fn set_sleep_value(led: &mut [u8], v: f64) {
    led[OFF_SLEEP] = clamp(js_round(v), 0, 255) as u8;
}

// ---------------------------------------------------------------- palettes and key colours

pub fn pal_offset(slot: i32, j: usize) -> usize {
    (slot + 1) as usize * 21 + j * 3
}

pub fn get_palette_color(rgb: &[u8], effect: &Effect, j: usize) -> [u8; 3] {
    let o = pal_offset(effect.slot, j);
    if o + 2 >= rgb.len() {
        return [0, 0, 0];
    }
    [rgb[o], rgb[o + 1], rgb[o + 2]]
}

pub fn set_palette_color(rgb: &mut [u8], effect: &Effect, j: usize, c: [i32; 3]) -> bool {
    let o = pal_offset(effect.slot, j);
    if o + 2 >= rgb.len() {
        return false;
    }
    for k in 0..3 {
        rgb[o + k] = c[k].clamp(0, 255) as u8;
    }
    true
}

/// How many keys the colour block holds (126 when it is the usual size).
pub fn led_count(len: usize) -> usize {
    if (COLOR_LIGHTS * 3..=128 * 3).contains(&len) {
        COLOR_LIGHTS
    } else {
        len / 3
    }
}

pub fn get_key_color(colors: &[u8], led: i64) -> [u8; 3] {
    let n = led_count(colors.len()) as i64;
    if led < 0 || led >= n {
        return [0, 0, 0];
    }
    let (l, n) = (led as usize, n as usize);
    [colors[l], colors[n + l], colors[2 * n + l]]
}

pub fn set_key_color(colors: &mut [u8], led: i64, c: [i32; 3]) -> bool {
    let n = led_count(colors.len()) as i64;
    if led < 0 || led >= n {
        return false;
    }
    let (l, n) = (led as usize, n as usize);
    colors[l] = c[0].clamp(0, 255) as u8;
    colors[n + l] = c[1].clamp(0, 255) as u8;
    colors[2 * n + l] = c[2].clamp(0, 255) as u8;
    true
}

/// Battery percentage from a status reply, or `None` if it is not a percentage.
pub fn parse_battery(data: &[u8]) -> Option<u8> {
    match data.first() {
        Some(&v) if v <= 100 => Some(v),
        _ => None,
    }
}

/// The factory colours of the seven palette slots.
pub const FACTORY_PALETTE: [[u8; 3]; 7] = [
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [255, 255, 0],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
];

/// The palette block as it comes from the factory (420 bytes).
pub fn default_rgb() -> Vec<u8> {
    let mut t = vec![0u8; 21 * 20];
    for slot in 0..19 {
        for (j, c) in FACTORY_PALETTE.iter().enumerate() {
            let o = pal_offset(slot, j);
            t[o..o + 3].copy_from_slice(c);
        }
    }
    t
}

/// An all-off per-key colour block for `n` keys.
pub fn default_colors(n: usize) -> Vec<u8> {
    vec![0; n * 3]
}
