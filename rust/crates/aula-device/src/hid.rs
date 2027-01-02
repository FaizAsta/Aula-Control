//! The real USB link (Windows and Linux): finds the keyboard's HID interfaces and reads and
//! writes reports through `hidapi`.

use crate::transport::{FeatureIo, PacketIo};
use aula_protocol::devices::{self, DeviceId};
use aula_protocol::f75 as p;
use hidapi::{HidApi, HidDevice};
use std::ffi::CString;
use std::io;
use std::time::Duration;

fn to_io(e: hidapi::HidError) -> io::Error {
    io::Error::other(e.to_string())
}

/// A keyboard (or dongle) that is plugged in.
pub struct Found {
    pub device: &'static DeviceId,
    /// The USB product name, empty when Windows gives none.
    pub product: String,
    /// Its vendor-defined HID interfaces, the most likely one first: (usage page, path).
    pub candidates: Vec<(u16, CString)>,
}

/// Lists the known keyboards that Windows can see right now.
pub fn scan() -> Result<Vec<Found>, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let mut found: Vec<Found> = Vec::new();
    for info in api.device_list() {
        let Some(device) = devices::find(info.vendor_id(), info.product_id()) else {
            continue;
        };
        if info.usage_page() < 0xff00 {
            continue;
        }
        let entry = (info.usage_page(), info.path().to_owned());
        match found.iter_mut().find(|f| f.device.id == device.id) {
            Some(f) => f.candidates.push(entry),
            None => found.push(Found {
                device,
                product: info.product_string().unwrap_or_default().trim().to_owned(),
                candidates: vec![entry],
            }),
        }
    }
    for f in &mut found {
        f.candidates
            .sort_by_key(|(page, _)| u8::from(*page != 0xff02));
    }
    Ok(found)
}

fn open_first(found: &Found) -> Result<HidDevice, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let mut last = String::from("no usable interface");
    for (_, path) in &found.candidates {
        match api.open_path(path.as_c_str()) {
            Ok(dev) => return Ok(dev),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

/// The dongle: 20-byte output and input reports.
pub struct HidPacketIo {
    dev: HidDevice,
}

impl HidPacketIo {
    pub fn open(found: &Found) -> Result<Self, String> {
        Ok(Self {
            dev: open_first(found)?,
        })
    }
}

impl PacketIo for HidPacketIo {
    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        self.dev.write(packet).map(|_| ()).map_err(to_io)
    }

    fn recv(&mut self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        let mut buf = [0u8; 65];
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        let n = self.dev.read_timeout(&mut buf, ms).map_err(to_io)?;
        Ok(if n == 0 {
            None
        } else {
            Some(buf[..n].to_vec())
        })
    }
}

/// The USB-C cable: 520-byte feature reports.
pub struct HidFeatureIo {
    dev: HidDevice,
}

impl HidFeatureIo {
    pub fn open(found: &Found) -> Result<Self, String> {
        Ok(Self {
            dev: open_first(found)?,
        })
    }
}

impl FeatureIo for HidFeatureIo {
    fn send_feature(&mut self, data: &[u8]) -> io::Result<()> {
        self.dev.send_feature_report(data).map_err(to_io)
    }

    fn get_feature(&mut self) -> io::Result<Vec<u8>> {
        let mut buf = vec![0u8; p::FEATURE_LEN];
        buf[0] = p::FEATURE_ID;
        let n = self.dev.get_feature_report(&mut buf).map_err(to_io)?;
        buf.truncate(n);
        Ok(buf)
    }
}
