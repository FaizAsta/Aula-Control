//! Screen sync: each key follows its place on the main screen.
use crate::music::Frame;

#[cfg(not(windows))]
pub fn run(_: Frame) -> Result<(), String> {
    Err("Screen sync needs Windows.".to_owned())
}

#[cfg(windows)]
pub use gdi::run;

#[cfg(windows)]
mod gdi {
    use super::Frame;
    use aula_protocol::live::{F75_KEYS, HEIGHT, WIDTH};
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::Arc;

    const W: i32 = 32;
    const H: i32 = 12;
    type Handle = *mut c_void;

    /// BITMAPINFO for an uncompressed picture.
    #[repr(C)]
    struct Info {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bits: u16,
        rest: [u32; 9],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(window: Handle) -> Handle;
        fn ReleaseDC(window: Handle, dc: Handle) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(dc: Handle) -> Handle;
        fn CreateCompatibleBitmap(dc: Handle, width: i32, height: i32) -> Handle;
        fn SelectObject(dc: Handle, object: Handle) -> Handle;
        fn SetStretchBltMode(dc: Handle, mode: i32) -> i32;
        fn StretchBlt(to: Handle, x: i32, y: i32, w: i32, h: i32, from: Handle, fx: i32, fy: i32, fw: i32, fh: i32, op: u32) -> i32;
        fn GetDIBits(dc: Handle, bitmap: Handle, start: u32, lines: u32, bits: *mut c_void, info: *mut Info, usage: u32) -> i32;
        fn DeleteObject(object: Handle) -> i32;
        fn DeleteDC(dc: Handle) -> i32;
    }

    /// Runs until the keyboard link drops its half of `frame`.
    pub fn run(frame: Frame) -> Result<(), String> {
        let mut pixels = [[0u8; 4]; (W * H) as usize];
        // Negative height: top row first.
        let mut info = Info { size: 40, width: W, height: -H, planes: 1, bits: 32, rest: [0; 9] };
        let mut colors = vec![[0u8; 3]; F75_KEYS.len()];
        // SAFETY: plain GDI calls; `pixels` holds exactly W x H 32-bit pixels.
        unsafe {
            let screen = GetDC(null_mut());
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, W, H);
            SetStretchBltMode(memory, 4); // HALFTONE averages the area.
            while Arc::strong_count(&frame) > 1 {
                let old = SelectObject(memory, bitmap);
                let (width, height) = (GetSystemMetrics(0), GetSystemMetrics(1));
                let copied = StretchBlt(memory, 0, 0, W, H, screen, 0, 0, width, height, 0x00cc_0020);
                SelectObject(memory, old);
                let lines = GetDIBits(screen, bitmap, 0, H as u32, pixels.as_mut_ptr().cast(), &mut info, 0);
                // Both fail on the lock screen: the last picture stays.
                if copied != 0 && lines != 0 {
                    for (color, &(_, x, y, w, h)) in colors.iter_mut().zip(F75_KEYS.iter()) {
                        let px = (((x + w / 2.0) / WIDTH * W as f32) as i32).clamp(0, W - 1);
                        let py = (((y + h / 2.0) / HEIGHT * H as f32) as i32).clamp(0, H - 1);
                        let [b, g, r, _] = pixels[(py * W + px) as usize];
                        // A little more colour, then smoothed so the keys do not flicker.
                        let grey = r.min(g).min(b) / 2;
                        for (old, new) in color.iter_mut().zip([r, g, b]) {
                            *old = ((u16::from(*old) + u16::from(new - grey)) / 2) as u8;
                        }
                    }
                    if let Ok(mut f) = frame.lock() {
                        f.clone_from(&colors);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(null_mut(), screen);
        }
        Ok(())
    }
}
