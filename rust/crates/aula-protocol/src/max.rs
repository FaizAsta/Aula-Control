//! The F75 Max wire format (port of `js/max.js`): 64-byte USB-C feature reports and
//! 32-byte 2.4G output reports. The keyboard cannot be asked what it holds.

/// Size of one USB-C packet.
pub const PACKET: usize = 64;
/// Size of one 2.4G report.
pub const REPORT: usize = 32;
/// The per-key table: nine packets.
pub const KEY_PACKETS: usize = 9;
pub const TABLE: usize = KEY_PACKETS * PACKET;
/// The lighting mode that shows the per-key table.
pub const USER_DEFINED: u8 = 0x80;
/// Painted colours go out at the keyboard's top brightness.
pub const FULL_BRIGHT: u8 = 5;

pub type Packet = [u8; PACKET];
pub type Report = [u8; REPORT];

/// What has to come back after a USB-C packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The keyboard must accept it.
    Ack,
    /// The keyboard must send it back unchanged.
    Echo,
    /// No reply is looked at.
    Send,
    /// Apply: a late acknowledgement is "not confirmed", not a failure.
    Soft,
}

pub type Step = (Packet, Kind);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lighting {
    pub mode: u8,
    pub rgb: [u8; 3],
    pub colorful: bool,
    /// 1 to 5.
    pub brightness: u8,
    /// 1 to 5.
    pub speed: u8,
    /// 0 to 3: right, down, left, up.
    pub direction: u8,
}

impl Default for Lighting {
    fn default() -> Self {
        Self { mode: 10, rgb: [0x6e, 0x7b, 0xff], colorful: true, brightness: 4, speed: 3, direction: 0 }
    }
}

/// Response time, sleep and key locks. They are always written all together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 1 (fastest) to 5 (most debounce).
    pub response: u8,
    /// 0 never, 1 one minute, 2 five minutes, 3 thirty minutes.
    pub sleep: u8,
    pub win_lock: bool,
    pub alt_f4_lock: bool,
    pub alt_tab_lock: bool,
    pub fn_switch: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { response: 2, sleep: 2, win_lock: false, alt_f4_lock: false, alt_tab_lock: false, fn_switch: false }
    }
}

/// What one of the firmware's effects can be told.
#[derive(Debug)]
pub struct Effect {
    pub mode: u8,
    pub color: bool,
    pub direction: bool,
    pub reactive: bool,
}

const fn fx(mode: u8, color: bool, direction: bool, reactive: bool) -> Effect {
    Effect { mode, color, direction, reactive }
}

/// The 20 effects; the mode number is the index.
pub static EFFECTS: [Effect; 20] = [
    fx(0, false, false, false),
    fx(1, true, false, false),
    fx(2, true, false, true),
    fx(3, true, false, true),
    fx(4, true, false, false),
    fx(5, true, true, false),
    fx(6, true, false, false),
    fx(7, true, false, false),
    fx(8, false, false, false),
    fx(9, true, false, false),
    fx(10, true, true, false),
    fx(11, true, true, false),
    fx(12, true, false, false),
    fx(13, true, false, true),
    fx(14, true, false, true),
    fx(15, true, false, true),
    fx(16, true, true, false),
    fx(17, true, false, false),
    fx(18, true, true, false),
    fx(19, true, true, false),
];

pub fn effect(mode: u8) -> Option<&'static Effect> {
    EFFECTS.get(usize::from(mode))
}

/// What a device on the F75 Max's USB ids says it is. Other AULA models share them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Max,
    /// Another model's name: nothing may be sent to it.
    Other,
    /// Says neither way: the person is asked before anything is written.
    Unknown,
}

pub fn model_of_name(name: &str) -> Model {
    let n = name.to_lowercase();
    // The current app's /f75\s*-?\s*max/i.
    let is_max = n.match_indices("f75").any(|(i, _)| {
        let rest = n[i + 3..].trim_start();
        rest.strip_prefix('-').unwrap_or(rest).trim_start().starts_with("max")
    });
    if is_max {
        Model::Max
    } else if ["s98", "l99", "f108", "f99", "f2088", "sc620", "s75", "h108"].iter().any(|o| n.contains(o)) {
        Model::Other
    } else {
        Model::Unknown
    }
}

// ---------------------------------------------------------------- USB-C

fn command(code: u8, at: &[(usize, u8)]) -> Packet {
    let mut p = [0; PACKET];
    p[0] = 0x04;
    p[1] = code;
    for &(i, v) in at {
        p[i] = v;
    }
    p
}

fn begin() -> Step {
    (command(0x18, &[]), Kind::Ack)
}
fn apply() -> Step {
    (command(0x02, &[]), Kind::Soft)
}
fn save() -> Step {
    (command(0xf0, &[]), Kind::Send)
}

/// begin, select lighting, the payload, apply, save.
fn mode_steps(payload: Packet) -> Vec<Step> {
    vec![begin(), (command(0x13, &[(8, 1)]), Kind::Ack), (payload, Kind::Send), apply(), save()]
}

/// The 12 bytes both links carry: mode, colour, then colourful, brightness, speed, direction.
fn body(l: &Lighting) -> [u8; 12] {
    let mut b = [0; 12];
    b[0] = l.mode.min(19);
    if b[0] != 0 {
        b[1..4].copy_from_slice(&l.rgb);
        b[8] = u8::from(l.colorful);
        b[9] = l.brightness.clamp(1, 5);
        b[10] = l.speed.clamp(1, 5);
        b[11] = l.direction.min(3);
    }
    b
}

pub fn lighting_steps(l: &Lighting) -> Vec<Step> {
    let mut p = [0; PACKET];
    p[..12].copy_from_slice(&body(l));
    (p[14], p[15]) = (0xaa, 0x55);
    mode_steps(p)
}

/// The mode that shows the per-key table.
pub fn user_defined_steps(brightness: u8) -> Vec<Step> {
    let mut p = [0; PACKET];
    (p[0], p[9], p[14], p[15]) = (USER_DEFINED, brightness.clamp(1, 5), 0xaa, 0x55);
    mode_steps(p)
}

/// Four bytes per light at `light * 4`. Lights not listed are dark.
/// `None` if a light is outside the table.
pub fn key_color_table(keys: &[(u8, [u8; 3])]) -> Option<[u8; TABLE]> {
    let mut t = [0; TABLE];
    for &(led, [r, g, b]) in keys {
        let at = usize::from(led) * 4;
        if led == 0 || at + 3 >= TABLE - 2 {
            return None;
        }
        t[at..at + 4].copy_from_slice(&[led, r, g, b]);
    }
    (t[TABLE - 2], t[TABLE - 1]) = (0xaa, 0x55);
    Some(t)
}

pub fn key_color_steps(table: &[u8; TABLE]) -> Vec<Step> {
    let mut steps = vec![begin(), (command(0x23, &[(8, KEY_PACKETS as u8)]), Kind::Ack)];
    for chunk in table.as_chunks::<PACKET>().0 {
        let mut p = [0; PACKET];
        p.copy_from_slice(chunk);
        steps.push((p, Kind::Echo));
    }
    steps.extend([apply(), save()]);
    steps
}

/// One key layer (0 normal, 1 under Fn) from the app's key codes, four bytes per key. A zero
/// record keeps the factory key. `None` for a code this keyboard cannot take.
pub fn key_map_steps(layer: u8, codes: &[u8]) -> Option<Vec<Step>> {
    let mut t = [0; TABLE];
    for (i, code) in codes.chunks_exact(4).enumerate() {
        let record = match *code {
            [0, 0, 0, 0] => continue,
            [0, mods, 0, usage] => [2, mods, usage, 0],
            [2, 0, hi, lo] => [3, lo, hi, 0],
            _ => return None,
        };
        if i * 4 + 4 > TABLE - 2 {
            return None;
        }
        t[i * 4..i * 4 + 4].copy_from_slice(&record);
    }
    (t[TABLE - 2], t[TABLE - 1]) = (0xaa, 0x55);
    let select = if layer == 0 { 0x11 } else { 0x27 };
    let mut steps = vec![begin(), (command(select, &[(8, KEY_PACKETS as u8)]), Kind::Ack)];
    for chunk in t.as_chunks::<PACKET>().0 {
        steps.push((*chunk, Kind::Send));
    }
    steps.extend([apply(), save()]);
    Some(steps)
}

/// Puts the keyboard in live mode. `now` is year-2000, month, day, hour, minute, second, weekday.
pub fn live_begin(now: [u8; 7]) -> [Packet; 4] {
    let mut clock = [0; PACKET];
    clock[1] = 1;
    clock[2] = 0x5a;
    clock[3..9].copy_from_slice(&now[..6]);
    clock[10] = now[6];
    (clock[62], clock[63]) = (0xaa, 0x55);
    [command(0x18, &[]), command(0x28, &[(8, 1)]), clock, command(0x02, &[])]
}

/// One picture, never written to flash: `04 20`, 8 pages of `light r g b`, `04 02`.
pub fn live_frame(lights: &[(u8, [u8; 3])]) -> [Packet; 10] {
    let mut out = [[0; PACKET]; 10];
    out[0] = command(0x20, &[(8, 8)]);
    for (i, &(led, [r, g, b])) in lights.iter().take(8 * PACKET / 4).enumerate() {
        out[1 + i * 4 / PACKET][i * 4 % PACKET..][..4].copy_from_slice(&[led, r, g, b]);
    }
    out[9] = command(0x02, &[]);
    out
}

pub fn settings_steps(s: &Settings) -> Vec<Step> {
    let mut p = [0; PACKET];
    p[1] = 0x01;
    p[2] = u8::from(s.win_lock);
    p[3] = u8::from(s.alt_f4_lock);
    p[4] = u8::from(s.alt_tab_lock);
    p[5] = u8::from(s.fn_switch);
    p[6] = s.sleep.min(3);
    p[8] = s.response.clamp(1, 5);
    (p[62], p[63]) = (0xaa, 0x55);
    vec![begin(), (command(0x17, &[(2, 1), (8, 1)]), Kind::Ack), (p, Kind::Send), apply()]
}

// ---------------------------------------------------------------- 2.4G

fn with_checksum(mut r: Report) -> Report {
    r[REPORT - 1] = r[..REPORT - 1].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    r
}

/// Sent before a lighting report.
pub fn rgb_commit_report() -> Report {
    let mut r = [0; REPORT];
    r[0] = 0x0f;
    with_checksum(r)
}

pub fn rgb_report(l: &Lighting) -> Report {
    let mut r = [0; REPORT];
    (r[0], r[1], r[17], r[18]) = (0x05, 0x10, 0xaa, 0x55);
    r[3..15].copy_from_slice(&body(l));
    with_checksum(r)
}

/// Response, sleep and the Fn switch. The dongle carries no key locks.
pub fn response_report(s: &Settings) -> Report {
    let mut r = [0; REPORT];
    r[..8].copy_from_slice(&[0x07, 0x10, 0x00, 0x00, 0x01, 0x01, 0x01, 0x01]);
    r[8] = u8::from(s.fn_switch);
    r[9] = s.sleep.min(3);
    r[11] = s.response.clamp(1, 5);
    (r[17], r[18]) = (0xaa, 0x55);
    with_checksum(r)
}

pub fn battery_query() -> Report {
    let mut r = [0; REPORT];
    (r[0], r[1]) = (0x20, 0x01);
    with_checksum(r)
}

/// The percentage in a battery answer (`20 01 .. percent`), or `None` for any other report.
pub fn parse_battery(d: &[u8]) -> Option<u8> {
    match d {
        [0x20, 0x01, _, p, ..] if (1..=100).contains(p) => Some(*p),
        _ => None,
    }
}

/// The commands before and after a screen picture of `chunks` 4096-byte pieces.
pub fn screen_steps(chunks: u16) -> ([Step; 2], [Step; 1]) {
    let [lo, hi] = chunks.to_le_bytes();
    let header = command(0x72, &[(2, 1), (8, lo), (9, hi)]);
    ([begin(), (header, Kind::Ack)], [(command(0x02, &[]), Kind::Ack)])
}

/// A 256-byte header (count, delays in 2 ms ticks), then 128 x 128 RGB565 frames.
pub fn screen_stream(frames: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut s = vec![0; (256 + frames.len() * 32768).div_ceil(4096) * 4096];
    s[0] = frames.len() as u8;
    for (i, (ms, px)) in frames.iter().enumerate() {
        s[1 + i] = ms.div_ceil(2).clamp(1, 255) as u8;
        s[256 + i * 32768..][..32768].copy_from_slice(px);
    }
    s
}
