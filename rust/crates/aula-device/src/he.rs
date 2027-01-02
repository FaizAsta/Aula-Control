//! F75 HE over USB-C or 2.4G: every frame is answered before the next one goes.
use crate::hid::Found;
use crate::transport::CommError;
use aula_protocol::devices::LinkKind;
use aula_protocol::he::{self, HEAD, REPLY};
use hidapi::{HidApi, HidDevice, HidError};
use std::time::{Duration, Instant};

fn io(e: HidError) -> CommError {
    CommError::Io(std::io::Error::other(e.to_string()))
}

pub struct He {
    dev: HidDevice,
    size: usize,
    pub wired: bool,
}

impl He {
    pub fn open(found: &Found) -> Result<Self, String> {
        let wired = found.device.link == LinkKind::Wired;
        let pages: &[u16] = if wired { &[0xff68, 0xff80, 0xff60, 0xff00, 0xff01, 0xff5b] } else { &[0xff60] };
        let (_, path) = pages
            .iter()
            .find_map(|page| found.candidates.iter().find(|c| c.0 == *page))
            .ok_or("The F75 HE lighting interface was not found.")?;
        let dev = HidApi::new().and_then(|api| api.open_path(path)).map_err(|e| e.to_string())?;
        Ok(Self { dev, size: if wired { 64 } else { 32 }, wired })
    }

    fn transact(&self, req: &[u8]) -> Result<Vec<u8>, CommError> {
        let mut buf = [0u8; 65];
        let mut out = vec![0u8]; // report id
        out.extend_from_slice(req);
        for _ in 0..3 {
            // Drop whatever is already waiting.
            for _ in 0..32 {
                if self.dev.read_timeout(&mut buf, 0).map_err(io)? == 0 {
                    break;
                }
            }
            self.dev.write(&out).map_err(io)?;
            let end = Instant::now() + Duration::from_millis(600);
            while Instant::now() < end {
                let n = self.dev.read_timeout(&mut buf, 50).map_err(io)?;
                let mut r = &buf[..n];
                if r.len() == self.size + 1 && r[0] == 0 {
                    r = &r[1..];
                }
                if r.len() >= HEAD + usize::from(req[2]) && r[0] == REPLY && r[1] == req[1] && r[3..5] == req[3..5] {
                    return Ok(r.to_vec());
                }
            }
        }
        Err(CommError::Failed("The F75 HE did not answer. Press a key to wake it, and close the official AULA driver.".to_owned()))
    }

    fn read(&self, frames: Vec<Vec<u8>>) -> Result<Vec<u8>, CommError> {
        let mut out = Vec::new();
        for req in frames {
            let reply = self.transact(&req)?;
            out.extend_from_slice(&reply[HEAD..HEAD + usize::from(req[2])]);
        }
        Ok(out)
    }

    fn send(&self, frames: Vec<Vec<u8>>) -> Result<(), CommError> {
        for f in frames {
            self.transact(&f)?;
        }
        Ok(())
    }

    pub fn key_colours(&self) -> Result<Vec<u8>, CommError> {
        self.read(he::get_keys_frames(self.size))
    }

    pub fn set_key_colours(&self, table: &[u8]) -> Result<(), CommError> {
        self.send(he::set_keys_frames(table, self.size))
    }

    pub fn key_map(&self, layer: u8) -> Result<Vec<u8>, CommError> {
        self.read(he::get_map_frames(layer, self.size))
    }

    pub fn set_key_map(&self, layer: u8, data: &[u8]) -> Result<(), CommError> {
        self.send(he::set_map_frames(layer, data, self.size))
    }

    pub fn info(&self) -> Result<he::Info, CommError> {
        let data = self.read(he::info_frames(self.size))?;
        he::parse_info(&data).ok_or_else(|| CommError::Failed("The F75 HE sent an unreadable description.".to_owned()))
    }

    pub fn lighting_block(&self) -> Result<[u8; 16], CommError> {
        let mut block = [0; 16];
        block.copy_from_slice(&self.read(he::get_light_frames(self.size))?);
        Ok(block)
    }

    pub fn set_lighting(&self, data: &[u8; 16]) -> Result<(), CommError> {
        self.transact(&he::set_light_frame(data, self.size)).map(|_| ())
    }
}
