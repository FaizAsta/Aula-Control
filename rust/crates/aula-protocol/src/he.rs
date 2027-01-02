//! F75 HE framing and lighting (port of `js/he.js`). It can build only three commands:
//! read info, read lighting and write lighting.

pub const REPLY: u8 = 0x55;
pub const HEAD: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lighting {
    pub mode: u8,
    pub rgb: [u8; 3],
    pub colorful: bool,
    pub brightness: u8,
    pub speed: u8,
    pub direction: u8,
}

pub struct Info {
    /// It names itself as another Hall-effect model.
    pub other_model: bool,
    pub percent: Option<u8>,
    pub charging: bool,
}

fn has_color(mode: u8) -> bool {
    matches!(mode, 1..=5 | 7 | 9..=14 | 16)
}

fn frame(cmd: u8, len: usize, offset: usize, last: bool, size: usize) -> Vec<u8> {
    let mut f = vec![0; size];
    f[..5].copy_from_slice(&[0xaa, cmd, len as u8, offset as u8, (offset >> 8) as u8]);
    f[6] = u8::from(last);
    f
}

fn reads(cmd: u8, total: usize, size: usize) -> Vec<Vec<u8>> {
    let page = size - HEAD;
    (0..total).step_by(page).map(|at| frame(cmd, page.min(total - at), at, at + page >= total, size)).collect()
}

pub fn info_frames(size: usize) -> Vec<Vec<u8>> {
    reads(0x10, 0x38, size)
}

pub fn get_light_frames(size: usize) -> Vec<Vec<u8>> {
    reads(0x13, 16, size)
}

/// The 16 bytes fit one frame on both links.
pub fn set_light_frame(data: &[u8; 16], size: usize) -> Vec<u8> {
    let mut f = frame(0x23, 16, 0, true, size);
    f[HEAD..HEAD + 16].copy_from_slice(data);
    f
}

/// The light number of every key, row by row.
pub const LEDS: [u8; 80] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 92, 106, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43,
    44, 60, 105, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 76, 108, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 90, 107, 80, 81, 82, 83, 84, 85, 88, 89, 91,
];

fn writes(cmd: u8, data: &[u8], size: usize) -> Vec<Vec<u8>> {
    let page = size - HEAD;
    data.chunks(page)
        .enumerate()
        .map(|(i, c)| {
            let mut f = frame(cmd, c.len(), i * page, i * page + c.len() >= data.len(), size);
            f[HEAD..HEAD + c.len()].copy_from_slice(c);
            f
        })
        .collect()
}

/// Per-key colours: 128 records of (key, r, g, b). 126 are read back.
pub fn key_table(colour: impl Fn(u8) -> [u8; 3]) -> Vec<u8> {
    (0..128u8).flat_map(|i| { let [r, g, b] = colour(i); [i, r, g, b] }).collect()
}

pub fn get_keys_frames(size: usize) -> Vec<Vec<u8>> {
    reads(0x14, 504, size)
}

pub fn set_keys_frames(table: &[u8], size: usize) -> Vec<Vec<u8>> {
    writes(0x24, table, size)
}

/// Layer 0 is the normal one, 1 is Fn.
pub fn get_map_frames(layer: u8, size: usize) -> Vec<Vec<u8>> {
    reads(if layer == 0 { 0x12 } else { 0x16 }, 504, size)
}

pub fn set_map_frames(layer: u8, data: &[u8], size: usize) -> Vec<Vec<u8>> {
    writes(if layer == 0 { 0x22 } else { 0x26 }, data, size)
}

/// A key record of this keyboard in the F75 form the Keys page uses. Unknown ones start with 0xff.
pub fn to_f75(c: [u8; 4]) -> [u8; 4] {
    match c {
        [0, 0, 0, 0] => c,
        [2, m, 0, 0] if m != 0 => [0, m, 0, 0],
        [2, 0, u @ 0xe0..=0xe7, 0] => [0, 1 << (u - 0xe0), 0, 0],
        [2, m, u @ 1..=0xdf, 0] => [0, m, 0, u],
        [3, lo, hi, 0] => [2, 0, hi, lo],
        _ => [0xff, c[0], c[1], c[2]],
    }
}

pub fn from_f75(c: [u8; 4]) -> Option<[u8; 4]> {
    match c {
        [0, 0, 0, 0] => Some(c),
        [0, m, 0, 0] if m.is_power_of_two() => Some([2, 0, 0xe0 + m.trailing_zeros() as u8, 0]),
        [0, m, 0, u] => Some([2, m, u, 0]),
        [2, 0, h, l] => Some([3, l, h, 0]),
        _ => None,
    }
}

/// Off goes out as Static in black. Bytes this app does not set are kept from `base`.
pub fn lighting_payload(l: &Lighting, base: Option<[u8; 16]>) -> [u8; 16] {
    let off = l.mode == 0;
    let mode = if off { 1 } else { l.mode.min(20) };
    let mut p = base.unwrap_or([0; 16]);
    p[0] = mode;
    p[1..4].copy_from_slice(&if off { [0; 3] } else { l.rgb });
    p[4] = 0xff;
    p[8] = u8::from(!off && (!has_color(mode) || l.colorful));
    p[9] = l.brightness.min(9);
    p[10] = l.speed.min(5);
    p[11] = if matches!(mode, 10..=12 | 16 | 18) { l.direction.min(1) } else { 0 };
    p[14] = 0xaa;
    p[15] = 0x55;
    p
}

pub fn parse_lighting(p: &[u8]) -> Option<Lighting> {
    if p.len() < 16 || p[..16].iter().all(|&v| v == 0) {
        return None;
    }
    let mut mode = if p[0] == 21 { 0 } else { p[0] };
    if mode > 20 {
        return None;
    }
    if mode == 1 && p[1..4] == [0, 0, 0] && p[8] == 0 {
        mode = 0;
    }
    Some(Lighting {
        mode,
        rgb: [p[1], p[2], p[3]],
        colorful: has_color(mode) && p[8] == 1,
        brightness: p[9].min(9),
        speed: p[10].min(5),
        direction: p[11].min(1),
    })
}

pub fn parse_info(p: &[u8]) -> Option<Info> {
    if p.len() < 20 {
        return None;
    }
    let id = (u16::from_le_bytes([p[4], p[5]]), u16::from_le_bytes([p[6], p[7]]));
    let others = [(0x0c45, 0x80a2), (0x0c45, 0x80b2), (0x0c45, 0x80a1), (0x38a6, 0x2722), (0x38a6, 0x2723), (0x38a6, 0x2724)];
    Some(Info {
        other_model: others.contains(&id),
        percent: Some(p[17]).filter(|v| (1..=100).contains(v)),
        charging: matches!(p[18], 1 | 2),
    })
}

/// What a USB product name says: `Some(true)` an F75 HE, `Some(false)` another model.
pub fn name_model(name: &str) -> Option<bool> {
    let n = name.to_lowercase().replace([' ', '-'], "");
    if n.contains("f75he") {
        return Some(true);
    }
    let numbered = |key: &str| n.match_indices(key).any(|(i, _)| n[i + key.len()..].starts_with(|c: char| c.is_ascii_digit()));
    let other = ["mini", "win", "hero"].iter().any(|k| numbered(k)) || ["60he", "68he", "84he"].iter().any(|k| n.contains(k));
    other.then_some(false)
}
