//! The few things Windows is asked directly: how long the computer has been idle, and
//! the local time zone.

use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since 1970 (UTC).
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Day number since 1970 of a calendar date (the reverse of `civil` in main.rs).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((month + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(windows)]
mod sys {
    #[repr(C)]
    pub struct LastInput {
        pub size: u32,
        pub tick: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct Clock {
        pub year: u16,
        pub month: u16,
        pub weekday: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub ms: u16,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn GetLastInputInfo(info: *mut LastInput) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetTickCount() -> u32;
        pub fn GetLocalTime(time: *mut Clock);
        pub fn GetSystemTime(time: *mut Clock);
    }
}

/// Seconds since the last keyboard or mouse input on the computer (0 if unknown).
pub fn idle_seconds() -> u64 {
    #[cfg(windows)]
    {
        let mut last = sys::LastInput { size: size_of::<sys::LastInput>() as u32, tick: 0 };
        // SAFETY: `last` is a valid LASTINPUTINFO with its size filled in.
        if unsafe { sys::GetLastInputInfo(&mut last) } != 0 {
            // SAFETY: GetTickCount takes nothing and cannot fail.
            let now = unsafe { sys::GetTickCount() };
            return u64::from(now.wrapping_sub(last.tick)) / 1000;
        }
    }
    0
}

/// Local time minus UTC, in milliseconds, as it is now.
#[cfg(windows)]
pub fn utc_offset_ms() -> i64 {
    let (mut local, mut utc) = (sys::Clock::default(), sys::Clock::default());
    // SAFETY: both are valid SYSTEMTIME structs for Windows to fill.
    unsafe {
        sys::GetLocalTime(&mut local);
        sys::GetSystemTime(&mut utc);
    }
    let seconds = |c: &sys::Clock| {
        days_from_civil(i64::from(c.year), u32::from(c.month), u32::from(c.day)) * 86_400
            + i64::from(c.hour) * 3600
            + i64::from(c.minute) * 60
            + i64::from(c.second)
    };
    // Zones are whole minutes; rounding hides the moment between the two calls.
    (seconds(&local) - seconds(&utc) + 30).div_euclid(60) * 60_000
}

#[cfg(not(windows))]
pub fn utc_offset_ms() -> i64 {
    i64::from(local().gmtoff) * 1000
}

/// The C library's `struct tm` on Linux.
#[cfg(not(windows))]
#[repr(C)]
pub struct Tm {
    pub sec: i32,
    pub min: i32,
    pub hour: i32,
    pub day: i32,
    /// 0 is January.
    pub month: i32,
    /// Years since 1900.
    pub year: i32,
    /// 0 is Sunday.
    pub weekday: i32,
    yearday: i32,
    dst: i32,
    pub gmtoff: std::ffi::c_long,
    zone: *const std::ffi::c_char,
}

/// The local time now.
#[cfg(not(windows))]
pub fn local() -> Tm {
    unsafe extern "C" {
        fn localtime_r(time: *const std::ffi::c_long, out: *mut Tm) -> *mut Tm;
    }
    let now = (now_ms() / 1000) as std::ffi::c_long;
    // SAFETY: all zeros is a valid `Tm` (its pointer is then null).
    let mut tm: Tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the whole call.
    unsafe { localtime_r(&now, &mut tm) };
    tm
}

#[cfg(test)]
mod tests {
    #[test]
    fn day_numbers() {
        assert_eq!(super::days_from_civil(1970, 1, 1), 0);
        assert_eq!(super::days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(super::days_from_civil(2026, 12, 31), 20_818);
    }
}
