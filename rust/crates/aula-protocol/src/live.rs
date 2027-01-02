//! Live colour frames for custom effects (port of the frame builders in screen-core.js).

/// (light number, x, y, width, height) in key units, generated from layout.js (F75).
#[rustfmt::skip]
pub const F75_KEYS: [(u8, f32, f32, f32, f32); 80] = [
    (0, 0.00, 0.00, 1.00, 1.00),
    (12, 2.00, 0.00, 1.00, 1.00),
    (18, 3.00, 0.00, 1.00, 1.00),
    (24, 4.00, 0.00, 1.00, 1.00),
    (30, 5.00, 0.00, 1.00, 1.00),
    (36, 6.25, 0.00, 1.00, 1.00),
    (42, 7.25, 0.00, 1.00, 1.00),
    (48, 8.25, 0.00, 1.00, 1.00),
    (54, 9.25, 0.00, 1.00, 1.00),
    (60, 10.50, 0.00, 1.00, 1.00),
    (66, 11.50, 0.00, 1.00, 1.00),
    (72, 12.50, 0.00, 1.00, 1.00),
    (78, 13.50, 0.00, 1.00, 1.00),
    (1, 0.00, 1.30, 1.00, 1.00),
    (7, 1.00, 1.30, 1.00, 1.00),
    (13, 2.00, 1.30, 1.00, 1.00),
    (19, 3.00, 1.30, 1.00, 1.00),
    (25, 4.00, 1.30, 1.00, 1.00),
    (31, 5.00, 1.30, 1.00, 1.00),
    (37, 6.00, 1.30, 1.00, 1.00),
    (43, 7.00, 1.30, 1.00, 1.00),
    (49, 8.00, 1.30, 1.00, 1.00),
    (55, 9.00, 1.30, 1.00, 1.00),
    (61, 10.00, 1.30, 1.00, 1.00),
    (67, 11.00, 1.30, 1.00, 1.00),
    (73, 12.00, 1.30, 1.00, 1.00),
    (79, 13.00, 1.30, 2.00, 1.00),
    (85, 15.00, 1.30, 1.00, 1.00),
    (2, 0.00, 2.30, 1.50, 1.00),
    (8, 1.50, 2.30, 1.00, 1.00),
    (14, 2.50, 2.30, 1.00, 1.00),
    (20, 3.50, 2.30, 1.00, 1.00),
    (26, 4.50, 2.30, 1.00, 1.00),
    (32, 5.50, 2.30, 1.00, 1.00),
    (38, 6.50, 2.30, 1.00, 1.00),
    (44, 7.50, 2.30, 1.00, 1.00),
    (50, 8.50, 2.30, 1.00, 1.00),
    (56, 9.50, 2.30, 1.00, 1.00),
    (62, 10.50, 2.30, 1.00, 1.00),
    (68, 11.50, 2.30, 1.00, 1.00),
    (74, 12.50, 2.30, 1.00, 1.00),
    (80, 13.50, 2.30, 1.50, 1.00),
    (86, 15.00, 2.30, 1.00, 1.00),
    (3, 0.00, 3.30, 1.75, 1.00),
    (9, 1.75, 3.30, 1.00, 1.00),
    (15, 2.75, 3.30, 1.00, 1.00),
    (21, 3.75, 3.30, 1.00, 1.00),
    (27, 4.75, 3.30, 1.00, 1.00),
    (33, 5.75, 3.30, 1.00, 1.00),
    (39, 6.75, 3.30, 1.00, 1.00),
    (45, 7.75, 3.30, 1.00, 1.00),
    (51, 8.75, 3.30, 1.00, 1.00),
    (57, 9.75, 3.30, 1.00, 1.00),
    (63, 10.75, 3.30, 1.00, 1.00),
    (69, 11.75, 3.30, 1.00, 1.00),
    (81, 12.75, 3.30, 2.25, 1.00),
    (87, 15.00, 3.30, 1.00, 1.00),
    (4, 0.00, 4.30, 2.25, 1.00),
    (10, 2.25, 4.30, 1.00, 1.00),
    (16, 3.25, 4.30, 1.00, 1.00),
    (22, 4.25, 4.30, 1.00, 1.00),
    (28, 5.25, 4.30, 1.00, 1.00),
    (34, 6.25, 4.30, 1.00, 1.00),
    (40, 7.25, 4.30, 1.00, 1.00),
    (46, 8.25, 4.30, 1.00, 1.00),
    (52, 9.25, 4.30, 1.00, 1.00),
    (58, 10.25, 4.30, 1.00, 1.00),
    (64, 11.25, 4.30, 1.00, 1.00),
    (70, 12.25, 4.30, 1.75, 1.00),
    (82, 14.00, 4.30, 1.00, 1.00),
    (88, 15.00, 4.30, 1.00, 1.00),
    (5, 0.00, 5.30, 1.25, 1.00),
    (11, 1.25, 5.30, 1.25, 1.00),
    (17, 2.50, 5.30, 1.25, 1.00),
    (35, 3.75, 5.30, 6.25, 1.00),
    (53, 10.00, 5.30, 1.25, 1.00),
    (59, 11.25, 5.30, 1.25, 1.00),
    (77, 13.00, 5.30, 1.00, 1.00),
    (83, 14.00, 5.30, 1.00, 1.00),
    (89, 15.00, 5.30, 1.00, 1.00),
];
pub const WIDTH: f32 = 16.0;
pub const HEIGHT: f32 = 6.3;

pub const F87_LEDS: [u8; 87] = [
    0, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90, 96, 1, 7, 13, 19, 25, 31, 37, 43,
    49, 55, 61, 67, 73, 79, 85, 91, 97, 2, 8, 14, 20, 26, 32, 38, 44, 50, 56, 62, 68, 74, 80, 86,
    92, 98, 3, 9, 15, 21, 27, 33, 39, 45, 51, 57, 63, 69, 81, 4, 10, 16, 22, 28, 34, 40, 46, 52,
    58, 64, 82, 94, 5, 11, 17, 35, 53, 59, 65, 83, 89, 95, 101,
];

type Place = (u8, f32, f32, f32, f32);

/// F87 keys on the same picture as `F75_KEYS`, placed from the (main, navigation) keys per row.
fn f87_keys() -> Vec<Place> {
    let rows = [(13, 3), (14, 3), (14, 3), (13, 0), (12, 1), (8, 3)];
    let mut places = Vec::new();
    for (row, (main, nav)) in rows.into_iter().enumerate() {
        for i in 0..main + nav {
            let x = if i < main {
                (i as f32 + 0.5) / main as f32 * 15.0
            } else {
                // A lone navigation key is the up arrow, in the middle column.
                15.75 + (i - main) as f32 + if nav == 1 { 1.0 } else { 0.0 }
            };
            places.push((x / 18.25 * WIDTH, (row as f32 + 0.5) / 6.0 * HEIGHT));
        }
    }
    F87_LEDS.iter().zip(places).map(|(&led, (x, y))| (led, x, y, 0.0, 0.0)).collect()
}

/// An F75 picture redrawn for the F87: each key takes the nearest F75 key's colour.
pub fn to_f87(rgb: &[[u8; 3]]) -> Vec<[u8; 3]> {
    f87_keys()
        .iter()
        .map(|&(_, x, y, ..)| {
            let far = |k: &Place| (k.1 + k.3 / 2.0 - x).powi(2) + (k.2 + k.4 / 2.0 - y).powi(2);
            F75_KEYS.iter().zip(rgb).min_by(|a, b| far(a.0).total_cmp(&far(b.0))).map_or([0; 3], |k| *k.1)
        })
        .collect()
}

/// The lights of the board a frame of this length is for.
fn keys_for(count: usize) -> Vec<Place> {
    if count == F87_LEDS.len() { f87_keys() } else { F75_KEYS.to_vec() }
}

/// Cable: R G B for each of 126 light numbers. `rgb` follows `F75_KEYS`.
pub fn cable_frame(rgb: &[[u8; 3]]) -> Vec<u8> {
    let mut out = vec![0u8; 126 * 3];
    for (key, c) in keys_for(rgb.len()).iter().zip(rgb) {
        let at = usize::from(key.0) * 3;
        if let Some(slot) = out.get_mut(at..at + 3) {
            slot.copy_from_slice(c);
        }
    }
    out
}

/// Dongle: eight slices, each as colour, key count, light numbers. Dark slices are left out.
pub fn dongle_frame(rgb: &[[u8; 3]]) -> Vec<u8> {
    let mut sums = [[0u32; 3]; 8];
    let mut leds: [Vec<u8>; 8] = Default::default();
    for (&(led, x, _, w, _), c) in keys_for(rgb.len()).iter().zip(rgb) {
        let band = (((x + w / 2.0) / WIDTH * 8.0).floor() as usize).min(7);
        for k in 0..3 {
            sums[band][k] += u32::from(c[k]);
        }
        leds[band].push(led);
    }
    let mut out = Vec::new();
    for (sum, group) in sums.iter().zip(&leds) {
        let n = group.len() as u32;
        if n == 0 {
            continue;
        }
        let c = sum.map(|v| ((2 * v + n) / (2 * n)) as u8);
        if c.iter().map(|&v| u32::from(v)).sum::<u32>() < 6 {
            continue;
        }
        out.extend_from_slice(&c);
        out.push(n as u8);
        out.extend_from_slice(group);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected length and hash come from running screen-core.js on the same colours.
    #[test]
    fn dongle_frame_matches_the_current_app() {
        let rgb: Vec<[u8; 3]> = (0..F75_KEYS.len())
            .map(|i| [0, 1, 2].map(|k| (((i * 3 + k) * 37) % 256) as u8))
            .collect();
        let frame = dongle_frame(&rgb);
        let hash = frame
            .iter()
            .fold(0u32, |h, &b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
        assert_eq!((frame.len(), hash), (112, 3773866212));
    }
}
