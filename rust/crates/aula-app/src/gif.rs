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

/// A picture or GIF as screen frames (milliseconds, RGB565), and the first one to show.
pub fn screen(path: &std::path::Path) -> Result<(Vec<(u32, Vec<u8>)>, image::RgbaImage), image::ImageError> {
    let fit = |img: image::RgbaImage| {
        let mut small = image::DynamicImage::ImageRgba8(img).resize_to_fill(128, 128, imageops::FilterType::Triangle).to_rgba8();
        for p in small.pixels_mut() {
            let a = u32::from(p.0[3]);
            p.0 = [0, 1, 2, 3].map(|k| if k == 3 { 255 } else { (u32::from(p.0[k]) * a / 255) as u8 });
        }
        small
    };
    let gif = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let mut source = Vec::new();
    if gif {
        for frame in GifDecoder::new(BufReader::new(File::open(path)?))?.into_frames().take(600) {
            let frame = frame?;
            let (n, d) = frame.delay().numer_denom_ms();
            let ms = n / d.max(1);
            source.push((if ms <= 10 { 100 } else { ms.clamp(20, 510) }, fit(frame.into_buffer())));
        }
    } else {
        source.push((100, fit(image::ImageReader::open(path)?.with_guessed_format()?.decode()?.to_rgba8())));
    }
    // At most 48 frames, spread evenly over the GIF's running time.
    let mut plan: Vec<(usize, f32)> = (0..source.len()).map(|i| (i, source[i].0 as f32)).collect();
    if source.len() > 48 {
        let slot = plan.iter().map(|f| f.1).sum::<f32>() / 48.0;
        let (mut i, mut start) = (0, 0.0);
        plan.clear();
        for j in 0..48 {
            while i < source.len() - 1 && start + source[i].0 as f32 <= j as f32 * slot {
                start += source[i].0 as f32;
                i += 1;
            }
            match plan.last_mut() {
                Some(last) if last.0 == i => last.1 += slot,
                _ => plan.push((i, slot)),
            }
        }
    }
    let first = source.first().map_or_else(|| image::RgbaImage::new(128, 128), |f| f.1.clone());
    let frames = plan
        .iter()
        .map(|&(i, ms)| {
            let px = source[i].1.pixels().flat_map(|p| {
                let [r, g, b, _] = p.0.map(u16::from);
                (((r & 0xf8) << 8) | ((g & 0xfc) << 3) | (b >> 3)).to_le_bytes()
            });
            ((ms.round() as u32).clamp(20, 510), px.collect())
        })
        .collect();
    Ok((frames, first))
}
