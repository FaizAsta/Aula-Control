//! GIF lighting: turns a GIF into one colour per key for every frame.

use aula_protocol::live::{F75_KEYS, HEIGHT, WIDTH};
use image::{AnimationDecoder, codecs::gif::GifDecoder, imageops};
use std::{fs::File, io::BufReader};

pub type Frames = Vec<(u32, Vec<[u8; 3]>)>;

pub fn load(path: &std::path::Path) -> Result<Frames, image::ImageError> {
    let file = BufReader::new(File::open(path)?);
    let mut out = Vec::new();
    // At most 600 frames, to keep memory and loading time small.
    for frame in GifDecoder::new(file)?.into_frames().take(600) {
        let frame = frame?;
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = n / d.max(1);
        let small = imageops::resize(frame.buffer(), 96, 54, imageops::FilterType::Triangle);
        let keys = F75_KEYS.iter().map(|&(_, x, y, w, h)| {
            let span = |a: f32, len: f32, of: f32, px: u32| {
                let from = ((a / of * px as f32) as u32).min(px - 1);
                from..(((a + len) / of * px as f32) as u32).clamp(from + 1, px)
            };
            let (mut sum, mut count) = ([0u32; 3], 0);
            for py in span(y, h, HEIGHT, 54) {
                for pxl in span(x, w, WIDTH, 96) {
                    let p = small.get_pixel(pxl, py).0;
                    for k in 0..3 {
                        sum[k] += u32::from(p[k]) * u32::from(p[3]) / 255;
                    }
                    count += 1;
                }
            }
            sum.map(|v| (v / count) as u8)
        });
        out.push((if ms < 20 { 100 } else { ms }, keys.collect()));
    }
    Ok(out)
}

/// The frames with brightness and speed (both percent) applied.
pub fn adjust(frames: &Frames, bright: u32, speed: u32) -> Frames {
    frames
        .iter()
        .map(|(ms, keys)| {
            let keys = keys
                .iter()
                .map(|c| c.map(|v| (u32::from(v) * bright / 100) as u8));
            ((ms * 100 / speed.max(1)).max(1), keys.collect())
        })
        .collect()
}
