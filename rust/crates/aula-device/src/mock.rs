//! Mock keyboards: they answer the dongle and cable protocols like a real F75,
//! so the transports can be tested (and the demo keyboard built) without hardware.

use crate::transport::{FeatureIo, PacketIo};
use aula_protocol::f75 as p;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::thread::sleep;
use std::time::Duration;

fn sample_led() -> Vec<u8> {
    let mut led: Vec<u8> = (0..p::LED_SIZE)
        .map(|i| ((i * 7 + 3) & 255) as u8)
        .collect();
    led[0x7e] = 0x5a;
    led[0x7f] = 0xa5;
    led[p::OFF_MODE] = 3;
    led
}

fn sample_layer(seed: usize) -> Vec<u8> {
    let mut v: Vec<u8> = (0..512).map(|i| ((i * 3 + seed) & 255) as u8).collect();
    v[508..].copy_from_slice(&[0x00, 0x00, 0x5a, 0xa5]);
    v
}

/// A keyboard behind the 2.4G dongle.
pub struct MockDongle {
    pub led: Vec<u8>,
    pub rgb: Vec<u8>,
    pub colors: Vec<u8>,
    pub matrix: [Vec<u8>; 2],
    pub battery: u8,
    /// How many acknowledgements to swallow (to test retries).
    pub drop_acks: u32,
    /// Answer nothing at all.
    pub silent: bool,
    /// Every packet that was sent to it.
    pub sent: Vec<Vec<u8>>,
    /// How many times the "save" command arrived.
    pub saved: u32,
    pending: VecDeque<Vec<u8>>,
    partial: HashMap<u8, HashMap<usize, Vec<u8>>>,
}

impl MockDongle {
    pub fn new() -> Self {
        Self {
            led: sample_led(),
            rgb: (0..512).map(|i| ((i * 5 + 1) & 255) as u8).collect(),
            colors: (0..378).map(|i| ((i * 11 + 2) & 255) as u8).collect(),
            matrix: [sample_layer(1), sample_layer(2)],
            battery: 78,
            drop_acks: 0,
            silent: false,
            sent: Vec::new(),
            saved: 0,
            pending: VecDeque::new(),
            partial: HashMap::new(),
        }
    }

    fn answer(&mut self, cmd: u8, data: &[u8], sub: u8) {
        let total = data.len().div_ceil(p::CHUNK) as u8;
        for (i, part) in data.chunks(p::CHUNK).enumerate() {
            let pkt = p::build_packet(cmd, total, i as u8, (sub << 4) | part.len() as u8, part);
            self.pending.push_back(pkt.to_vec());
        }
    }

    fn accept(&mut self, f: &p::Fragment) {
        let total = usize::from(f.total);
        let parts = self.partial.entry(f.cmd).or_default();
        parts.insert(usize::from(f.idx), f.data.clone());
        let joined = if p::has_all_parts(parts, total) {
            Some(p::join_parts(parts, total))
        } else {
            None
        };
        if let Some(data) = joined {
            self.partial.remove(&f.cmd);
            match f.cmd {
                p::cmd::SET_LED if data.len() == p::LED_SIZE => self.led = data,
                p::cmd::SET_RGBTAB => self.rgb = data,
                p::cmd::SET_COLORS => self.colors = data,
                p::cmd::SET_MATRIX => self.matrix[usize::from(f.sub & 1)] = data,
                _ => {}
            }
        }
        if self.drop_acks > 0 {
            self.drop_acks -= 1;
        } else {
            self.pending
                .push_back(p::build_packet(f.cmd, f.total, f.idx, 0, &[]).to_vec());
        }
    }
}

impl Default for MockDongle {
    fn default() -> Self {
        Self::new()
    }
}

impl PacketIo for MockDongle {
    fn send(&mut self, packet: &[u8]) -> io::Result<()> {
        self.sent.push(packet.to_vec());
        if self.silent {
            return Ok(());
        }
        let Some(r) = p::normalize_input(packet) else {
            return Ok(());
        };
        let f = p::parse_fragment(&r);
        match f.cmd {
            p::cmd::GET_LED => {
                let d = self.led.clone();
                self.answer(f.cmd, &d, f.sub);
            }
            p::cmd::GET_RGBTAB => {
                let d = self.rgb.clone();
                self.answer(f.cmd, &d, f.sub);
            }
            p::cmd::GET_COLORS => {
                let d = self.colors.clone();
                self.answer(f.cmd, &d, f.sub);
            }
            p::cmd::GET_MATRIX => {
                let d = self.matrix[usize::from(f.sub & 1)].clone();
                self.answer(f.cmd, &d, f.sub);
            }
            p::cmd::GET_STATUS => {
                let d = [self.battery];
                self.answer(f.cmd, &d, 0);
            }
            p::cmd::GET_ONLINE => self.answer(f.cmd, &[1], 0),
            p::cmd::SET_LED | p::cmd::SET_RGBTAB | p::cmd::SET_COLORS | p::cmd::SET_MATRIX => {
                self.accept(&f)
            }
            p::cmd::SAVE => self.saved += 1,
            _ => {}
        }
        Ok(())
    }

    fn recv(&mut self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        if let Some(r) = self.pending.pop_front() {
            return Ok(Some(r));
        }
        sleep(timeout.min(Duration::from_millis(1)));
        Ok(None)
    }
}

/// A keyboard on the USB-C cable.
pub struct MockCable {
    pub led: Vec<u8>,
    pub rgb: Vec<u8>,
    pub colors: Vec<u8>,
    pub matrix: [Vec<u8>; 2],
    pub sent: Vec<Vec<u8>>,
    /// Frames sent with the direct command.
    pub direct: Vec<Vec<u8>>,
    reply: Option<Vec<u8>>,
}

impl MockCable {
    pub fn new() -> Self {
        Self {
            led: sample_led(),
            rgb: (0..512).map(|i| ((i * 5 + 1) & 255) as u8).collect(),
            colors: (0..378).map(|i| ((i * 11 + 2) & 255) as u8).collect(),
            matrix: [sample_layer(1), sample_layer(2)],
            sent: Vec::new(),
            direct: Vec::new(),
            reply: None,
        }
    }

    fn respond(&mut self, cmd: u8, data: &[u8], sub: u8) {
        self.reply = p::build_feature(cmd, data.len() as u16, data, sub)
            .ok()
            .map(|a| a.to_vec());
    }
}

impl Default for MockCable {
    fn default() -> Self {
        Self::new()
    }
}

impl FeatureIo for MockCable {
    fn send_feature(&mut self, data: &[u8]) -> io::Result<()> {
        self.sent.push(data.to_vec());
        if data.len() < p::FEATURE_HEAD {
            return Ok(());
        }
        let cmd = data[1];
        let sub = data[2];
        let size = usize::from(data[6]) | (usize::from(data[7]) << 8);
        let end = (p::FEATURE_HEAD + size).min(data.len());
        let body = data[p::FEATURE_HEAD..end].to_vec();
        match cmd {
            c if c == p::WIRE_LED.read => {
                let d = self.led.clone();
                self.respond(cmd, &d, 0);
            }
            c if c == p::WIRE_RGB.read => {
                let d = self.rgb.clone();
                self.respond(cmd, &d, 0);
            }
            c if c == p::WIRE_COLORS.read => {
                let d = self.colors.clone();
                self.respond(cmd, &d, 0);
            }
            c if c == p::WIRE_MATRIX.read => {
                let d = self.matrix[usize::from(sub & 1)].clone();
                self.respond(cmd, &d, sub);
            }
            c if c == p::WIRE_LED.write => self.led = body,
            c if c == p::WIRE_RGB.write => self.rgb = body,
            c if c == p::WIRE_COLORS.write => self.colors = body,
            c if c == p::WIRE_MATRIX.write => self.matrix[usize::from(sub & 1)] = body,
            0x08 => self.direct.push(body),
            _ => {}
        }
        Ok(())
    }

    fn get_feature(&mut self) -> io::Result<Vec<u8>> {
        Ok(self.reply.clone().unwrap_or_else(|| {
            let mut v = vec![0u8; p::FEATURE_LEN];
            v[0] = p::FEATURE_ID;
            v
        }))
    }
}
