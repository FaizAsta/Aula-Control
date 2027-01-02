//! Music rhythm: bars drawn from the PC's own sound (WASAPI loopback, never the mic).
use aula_protocol::live::{F75_KEYS, HEIGHT, WIDTH};
use std::sync::{Arc, Mutex};

pub type Frame = Arc<Mutex<Vec<[u8; 3]>>>;
const BANDS: usize = 12;
const WINDOW: usize = 1024;

fn power(samples: &[f32], freq: f32, rate: f32) -> f32 {
    let k = 2.0 * (std::f32::consts::TAU * freq / rate).cos();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for &s in samples {
        (a, b) = (s + k * a - b, a);
    }
    (a * a + b * b - k * a * b).max(0.0).sqrt() / samples.len() as f32
}

#[derive(Default)]
struct Bars {
    level: [f32; BANDS],
    peak: f32,
}

impl Bars {
    fn draw(&mut self, samples: &[f32], rate: f32, frame: &Frame) {
        let amp: [f32; BANDS] = std::array::from_fn(|band| {
            let low = 50.0 * 1.52f32.powi(band as i32);
            let top = [1.0, 1.17, 1.35]
                .map(|m| power(samples, low * m, rate))
                .into_iter()
                .fold(0.0, f32::max);
            top * (low / 200.0).max(0.5).sqrt()
        });
        self.peak = amp.into_iter().fold((self.peak * 0.99).max(0.002), f32::max);
        for (level, amp) in self.level.iter_mut().zip(amp) {
            *level = (amp / self.peak).max(*level * 0.75);
        }
        let colors = F75_KEYS
            .iter()
            .map(|&(_, x, y, w, h)| {
                let col = (((x + w / 2.0) / WIDTH * BANDS as f32) as usize).min(BANDS - 1);
                if 1.0 - (y + h / 2.0) / HEIGHT > self.level[col] {
                    return [0; 3];
                }
                // Rainbow from left to right.
                let hue = col as f32 / BANDS as f32 * 5.0;
                [0.0, 2.0, 4.0].map(|at: f32| {
                    let d = (hue - at).rem_euclid(6.0);
                    ((d.min(6.0 - d) * -1.0 + 2.0).clamp(0.0, 1.0) * 255.0) as u8
                })
            })
            .collect();
        if let Ok(mut f) = frame.lock() {
            *f = colors;
        }
    }
}

#[cfg(not(windows))]
pub fn run(_: Frame) -> Result<(), String> {
    Err("Music rhythm needs Windows.".to_owned())
}

#[cfg(windows)]
pub use wasapi::run;

#[cfg(windows)]
mod wasapi {
    use super::{Bars, Frame, WINDOW};
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const ENUMERATOR: Guid = Guid(0xbcde0395, 0xe52f, 0x467c, [0x8e, 0x3d, 0xc4, 0x57, 0x92, 0x91, 0x69, 0x2e]);
    const I_ENUMERATOR: Guid = Guid(0xa95664d2, 0x9614, 0x4f35, [0xa7, 0x46, 0xde, 0x8d, 0xb6, 0x36, 0x17, 0xe6]);
    const I_CLIENT: Guid = Guid(0x1cb9ad4c, 0xdbfa, 0x4c32, [0xb1, 0x78, 0xc2, 0xf5, 0x68, 0xa7, 0x03, 0xb2]);
    const I_CAPTURE: Guid = Guid(0xc8adbd64, 0xe71e, 0x48a0, [0xa4, 0xde, 0x18, 0x5c, 0x39, 0x5c, 0xd3, 0x17]);

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
        fn CoCreateInstance(class: *const Guid, outer: *mut c_void, context: u32, id: *const Guid, out: *mut *mut c_void) -> i32;
        fn CoTaskMemFree(memory: *mut c_void);
    }

    /// A COM object, released when dropped.
    struct Com(*mut c_void);

    impl Com {
        /// SAFETY: `F` must be the signature of entry `i` of this object's vtable.
        unsafe fn method<F: Copy>(&self, i: usize) -> F {
            unsafe { std::mem::transmute_copy(&*(*(self.0 as *const *const usize)).add(i)) }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.0) };
            }
        }
    }

    fn check(code: i32) -> Result<(), String> {
        if code < 0 { Err(format!("Could not capture the system sound ({code:#010x}).")) } else { Ok(()) }
    }

    type Out = *mut *mut c_void;

    /// Captures until the keyboard link drops its half of `frame`.
    pub fn run(frame: Frame) -> Result<(), String> {
        // SAFETY: the vtable indices and signatures follow mmdeviceapi.h and audioclient.h.
        unsafe {
            CoInitializeEx(null_mut(), 0);
            let mut e = Com(null_mut());
            check(CoCreateInstance(&ENUMERATOR, null_mut(), 0x17, &I_ENUMERATOR, &mut e.0))?;
            let mut device = Com(null_mut());
            let endpoint: unsafe extern "system" fn(*mut c_void, i32, i32, Out) -> i32 = e.method(4);
            check(endpoint(e.0, 0, 0, &mut device.0))?;
            let mut client = Com(null_mut());
            let activate: unsafe extern "system" fn(*mut c_void, *const Guid, u32, *mut c_void, Out) -> i32 = device.method(3);
            check(activate(device.0, &I_CLIENT, 0x17, null_mut(), &mut client.0))?;
            let mut format: *mut c_void = null_mut();
            let mix: unsafe extern "system" fn(*mut c_void, Out) -> i32 = client.method(8);
            check(mix(client.0, &mut format))?;
            let bytes = format as *const u8;
            let channels = usize::from(bytes.add(2).cast::<u16>().read_unaligned());
            let rate = bytes.add(4).cast::<u32>().read_unaligned() as f32;
            let bits = bytes.add(14).cast::<u16>().read_unaligned();
            let init: unsafe extern "system" fn(*mut c_void, i32, u32, i64, i64, *const c_void, *const Guid) -> i32 = client.method(3);
            // Shared mode, loopback: what the speakers play.
            let started = init(client.0, 0, 0x0002_0000, 1_000_000, 0, format, std::ptr::null());
            CoTaskMemFree(format);
            check(started)?;
            if bits != 32 {
                return Err("This sound device's format is not supported.".to_owned());
            }
            let mut capture = Com(null_mut());
            let service: unsafe extern "system" fn(*mut c_void, *const Guid, Out) -> i32 = client.method(14);
            check(service(client.0, &I_CAPTURE, &mut capture.0))?;
            let start: unsafe extern "system" fn(*mut c_void) -> i32 = client.method(10);
            check(start(client.0))?;
            let next: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 = capture.method(5);
            let get: unsafe extern "system" fn(*mut c_void, *mut *const f32, *mut u32, *mut u32, *mut u64, *mut u64) -> i32 = capture.method(3);
            let release: unsafe extern "system" fn(*mut c_void, u32) -> i32 = capture.method(4);

            let mut samples = vec![0.0f32; WINDOW];
            let mut bars = Bars::default();
            let mut heard = Instant::now();
            while Arc::strong_count(&frame) > 1 {
                std::thread::sleep(Duration::from_millis(30));
                let mut size = 0;
                check(next(capture.0, &mut size))?;
                while size > 0 {
                    let (mut data, mut count, mut flags) = (std::ptr::null(), 0, 0);
                    check(get(capture.0, &mut data, &mut count, &mut flags, null_mut(), null_mut()))?;
                    // Flag 2 marks silence.
                    samples.extend((0..count as usize).map(|i| if flags & 2 != 0 { 0.0 } else { *data.add(i * channels) }));
                    check(release(capture.0, count))?;
                    heard = Instant::now();
                    check(next(capture.0, &mut size))?;
                }
                // No packets arrive while nothing plays.
                if heard.elapsed() > Duration::from_millis(200) {
                    samples.fill(0.0);
                }
                samples.drain(..samples.len().saturating_sub(WINDOW));
                bars.draw(&samples, rate, &frame);
            }
        }
        Ok(())
    }
}
