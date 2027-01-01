//! Per-key > Image (port of `sampleKeys` in `js/image-paint.js`, with its starting frame:
//! the biggest one of the keyboard's shape that fits the picture, in the middle).

use image::RgbaImage;

/// Left out of each side of a key, so the gap between keys does not bleed in.
const INSET: f32 = 0.18;

/// The colour of every key. `keys` are left, top, width, height in any one unit; the
/// first is a 1 by 1 key (Esc), which gives the size of a key unit.
pub fn sample(img: &RgbaImage, keys: &[[f32; 4]]) -> Vec<[u8; 3]> {
    let (width, height) = (img.width() as f32, img.height() as f32);
    let Some(&[_, _, unit_w, unit_h]) = keys.first() else { return Vec::new() };
    if width == 0.0 || height == 0.0 {
        return vec![[0; 3]; keys.len()];
    }
    let left = keys.iter().map(|k| k[0]).fold(f32::MAX, f32::min);
    let top = keys.iter().map(|k| k[1]).fold(f32::MAX, f32::min);
    // In key units, as the current app's layouts are.
    let units: Vec<[f32; 4]> = keys.iter().map(|k| [(k[0] - left) / unit_w, (k[1] - top) / unit_h, k[2] / unit_w, k[3] / unit_h]).collect();
    let board_w = units.iter().map(|k| k[0] + k[2]).fold(0.0, f32::max);
    let board_h = units.iter().map(|k| k[1] + k[3]).fold(0.0, f32::max);
    let (picture, board) = (width / height, board_w / board_h);
    let (w, h) = if picture > board { (board / picture, 1.0) } else { (1.0, picture / board) };
    let (fx, fy, fw, fh) = ((1.0 - w) / 2.0 * width, (1.0 - h) / 2.0 * height, w * width, h * height);
    units
        .iter()
        .map(|&[x, y, kw, kh]| {
            let across = |share: f32| fx + (x + kw * share) / board_w * fw;
            let down = |share: f32| fy + (y + kh * share) / board_h * fh;
            average(img, across(INSET), down(INSET), across(1.0 - INSET), down(1.0 - INSET))
        })
        .collect()
}

/// The average colour in a box of pixels, at least one pixel. See-through counts as black.
fn average(img: &RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32) -> [u8; 3] {
    let (w, h) = img.dimensions();
    let (ax, ay) = ((x0.max(0.0) as u32).min(w - 1), (y0.max(0.0) as u32).min(h - 1));
    let (bx, by) = ((x1.ceil() as u32).clamp(ax + 1, w), (y1.ceil() as u32).clamp(ay + 1, h));
    let mut sum = [0u64; 3];
    for y in ay..by {
        for x in ax..bx {
            let p = img.get_pixel(x, y).0;
            for (total, v) in sum.iter_mut().zip(p) {
                *total += u64::from(v) * u64::from(p[3]) / 255;
            }
        }
    }
    let n = u64::from(bx - ax) * u64::from(by - ay);
    sum.map(|v| ((v + n / 2) / n) as u8)
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    #[test]
    fn keys_take_the_colour_under_them() {
        let img = RgbaImage::from_fn(160, 60, |x, _| if x < 80 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) });
        let keys = [[0.0, 0.0, 1.0, 1.0], [15.0, 5.0, 1.0, 1.0]];
        assert_eq!(super::sample(&img, &keys), [[255, 0, 0], [0, 0, 255]]);
    }
}
