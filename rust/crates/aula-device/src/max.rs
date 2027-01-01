//! F75 Max over its two links (port of `js/max.js`): lighting, per-key colours, the
//! keyboard's settings, battery and reset. The keyboard cannot be read back.
use crate::hid::Found;
use aula_protocol::devices::LinkKind;
use aula_protocol::max::{self as m, Kind, Step};
use hidapi::{HidApi, HidDevice};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub use aula_protocol::max::{Lighting, Settings};

/// How long the keyboard is given to answer a battery query.
const BATTERY_WAIT: Duration = Duration::from_millis(1500);

pub struct Max {
    dev: HidDevice,
    wired: bool,
}

impl Max {
    pub fn open(found: &Found) -> Result<Self, String> {
        let wired = found.device.link == LinkKind::Wired;
        let page = if wired { 0xff13 } else { 0xff60 };
        let (_, path) = found.candidates.iter().find(|c| c.0 == page).ok_or("The F75 Max lighting interface was not found.")?;
        let dev = HidApi::new().and_then(|api| api.open_path(path)).map_err(|e| e.to_string())?;
        Ok(Self { dev, wired })
    }

    pub fn wired(&self) -> bool {
        self.wired
    }

    /// Runs USB-C steps; false when an apply was not acknowledged.
    fn run(&self, steps: &[Step]) -> Result<bool, String> {
        let pause = Duration::from_millis(35);
        let mut confirmed = true;
        for (bytes, kind) in steps {
            sleep(pause);
            let mut out = [0u8; 65];
            out[1..].copy_from_slice(bytes);
            self.dev.send_feature_report(&out).map_err(|e| e.to_string())?;
            if *kind == Kind::Send {
                sleep(pause);
                continue;
            }
            let end = Instant::now() + Duration::from_millis(1500);
            let fits = loop {
                sleep(pause);
                let mut reply = [0u8; 65];
                let ok = self.dev.get_feature_report(&mut reply).is_ok() && {
                    let r = &reply[1..];
                    if *kind == Kind::Echo { r == &bytes[..] } else { r[1] == bytes[1] && r[3] == 1 }
                };
                if ok || Instant::now() >= end {
                    break ok;
                }
            };
            if !fits {
                if *kind != Kind::Soft {
                    return Err(format!("The F75 Max did not accept step 04 {:02x}.", bytes[1]));
                }
                confirmed = false;
            }
        }
        Ok(confirmed)
    }

    /// One 2.4G report (its checksum is already in the last byte).
    fn report(&self, r: &m::Report) -> Result<(), String> {
        let mut out = [0u8; 33];
        out[1..].copy_from_slice(r);
        self.dev.write(&out).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn set_lighting(&self, l: &Lighting) -> Result<bool, String> {
        if self.wired {
            return self.run(&m::lighting_steps(l));
        }
        self.report(&m::rgb_commit_report())?;
        sleep(Duration::from_millis(50));
        self.report(&m::rgb_report(l)).map(|()| true)
    }

    /// Writes the whole per-key table (keys not listed go dark) and shows it.
    pub fn set_keys(&self, keys: &[(u8, [u8; 3])]) -> Result<bool, String> {
        if !self.wired {
            return Err("Per-key colours on the F75 Max need the USB-C cable.".to_owned());
        }
        let table = m::key_color_table(keys).ok_or("A light is outside the key table.")?;
        let first = self.run(&m::user_defined_steps(m::FULL_BRIGHT))?;
        Ok(self.run(&m::key_color_steps(&table))? && first)
    }

    /// Response, sleep, key locks and the Fn switch. Over 2.4G the key locks are not sent.
    pub fn set_settings(&self, s: &Settings) -> Result<bool, String> {
        if self.wired {
            return self.run(&m::settings_steps(s));
        }
        self.report(&m::response_report(s)).map(|()| true)
    }

    /// Lighting and settings back to their defaults. Over USB-C the per-key colours and
    /// key locks are reset too; the dongle cannot carry those.
    pub fn factory_reset(&self) -> Result<bool, String> {
        let lighting = Lighting::default();
        let settings = Settings::default();
        if self.wired {
            let table = m::key_color_table(&[]).ok_or("A light is outside the key table.")?;
            let mut keys = m::user_defined_steps(lighting.brightness);
            keys.extend(m::key_color_steps(&table));
            let mut confirmed = true;
            for steps in [keys, m::lighting_steps(&lighting), m::settings_steps(&settings)] {
                confirmed &= self.run(&steps)?;
            }
            return Ok(confirmed);
        }
        self.report(&m::rgb_commit_report())?;
        sleep(Duration::from_millis(50));
        self.report(&m::rgb_report(&lighting))?;
        sleep(Duration::from_millis(50));
        self.report(&m::response_report(&settings)).map(|()| true)
    }

    /// The battery level, which only the 2.4G dongle reports. `None` when nothing
    /// answers (asleep, out of range, or this is the cable).
    pub fn battery(&self) -> Result<Option<u8>, String> {
        if self.wired {
            return Ok(None);
        }
        let mut buf = [0u8; 65];
        // Answers to an earlier query that are still waiting are old news.
        for _ in 0..32 {
            if self.dev.read_timeout(&mut buf, 0).map_err(|e| e.to_string())? == 0 {
                break;
            }
        }
        self.report(&m::battery_query())?;
        let end = Instant::now() + BATTERY_WAIT;
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
            if left == 0 {
                return Ok(None);
            }
            let n = self.dev.read_timeout(&mut buf, left).map_err(|e| e.to_string())?;
            let got = &buf[..n];
            // Windows may keep the report id (0) in front.
            let unprefixed = match got {
                [0, rest @ ..] => rest,
                _ => got,
            };
            if let Some(percent) = m::parse_battery(got).or_else(|| m::parse_battery(unprefixed)) {
                return Ok(Some(percent));
            }
        }
    }
}
