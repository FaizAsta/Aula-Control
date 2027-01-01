//! The 2.4G dongle (20-byte packets) and USB-C cable (520-byte feature reports)
//! transports, with the same retries and checksum rules as the current app.

use aula_protocol::f75 as p;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io;
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum CommError {
    Io(io::Error),
    Failed(String),
}

impl fmt::Display for CommError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommError::Io(e) => write!(f, "{e}"),
            CommError::Failed(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for CommError {}

impl From<io::Error> for CommError {
    fn from(e: io::Error) -> Self {
        CommError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, CommError>;

pub(crate) fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(CommError::Failed(message.into()))
}

/// What the dongle link has to do: write one packet, read one packet.
pub trait PacketIo: Send {
    /// `packet` is 20 bytes with the report id (0x13) first.
    fn send(&mut self, packet: &[u8]) -> io::Result<()>;
    /// The next report from the keyboard, or `None` if nothing came in time.
    fn recv(&mut self, timeout: Duration) -> io::Result<Option<Vec<u8>>>;
}

/// What the cable link has to do: write a feature report, read a feature report.
pub trait FeatureIo: Send {
    fn send_feature(&mut self, data: &[u8]) -> io::Result<()>;
    fn get_feature(&mut self) -> io::Result<Vec<u8>>;
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub requests: u32,
    pub tx: u32,
    pub rx: u32,
    pub retries: u32,
    pub timeouts: u32,
    pub bad_sum: u32,
    pub dropped: u32,
    pub stray: u32,
    pub malformed: u32,
    pub rtt_n: u32,
    pub rtt_sum_ms: u64,
    pub rtt_max_ms: u64,
    pub rtt_last_ms: u64,
}

impl Stats {
    fn note_rtt(&mut self, since: Instant) {
        let ms = since.elapsed().as_millis() as u64;
        self.rtt_n += 1;
        self.rtt_sum_ms += ms;
        self.rtt_last_ms = ms;
        self.rtt_max_ms = self.rtt_max_ms.max(ms);
    }

    /// "good", "fair", "poor" or "unknown" (fewer than five requests so far).
    pub fn quality(&self) -> &'static str {
        if self.requests < 5 {
            return "unknown";
        }
        let lost = f64::from(self.retries + self.dropped) / f64::from(self.requests);
        if lost < 0.05 {
            "good"
        } else if lost < 0.2 {
            "fair"
        } else {
            "poor"
        }
    }
}

/// A key press or knob turn the keyboard reports on its own (command 0x0a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: u8,
    pub value: u8,
}

const SUM_TRUST: u32 = 3;
const SUM_RUN_LIMIT: u32 = 6;

#[derive(Default)]
struct SumRec {
    good: u32,
    bad: u32,
    run: u32,
    strict: bool,
}

pub struct Transport<IO: PacketIo> {
    io: IO,
    pub timeout: Duration,
    queue: VecDeque<[u8; p::PACKET_LEN]>,
    sums: HashMap<u8, SumRec>,
    pub stats: Stats,
    pub events: Vec<Event>,
}

impl<IO: PacketIo> Transport<IO> {
    pub fn new(io: IO) -> Self {
        Self {
            io,
            timeout: Duration::from_millis(1000),
            queue: VecDeque::new(),
            sums: HashMap::new(),
            stats: Stats::default(),
            events: Vec::new(),
        }
    }

    pub fn io_mut(&mut self) -> &mut IO {
        &mut self.io
    }

    /// Commands whose checksum is being enforced (the keyboard fills it in).
    pub fn checked_commands(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self
            .sums
            .iter()
            .filter(|(_, r)| r.strict)
            .map(|(c, _)| *c)
            .collect();
        v.sort_unstable();
        v
    }

    fn sum_accepts(&mut self, r: &[u8; p::PACKET_LEN]) -> bool {
        let cmd = r[1] & 0x7f;
        let rec = self.sums.entry(cmd).or_default();
        if p::sum_ok(r) {
            rec.good += 1;
            rec.run = 0;
            if !rec.strict && rec.bad == 0 && rec.good >= SUM_TRUST {
                rec.strict = true;
            }
            return true;
        }
        self.stats.bad_sum += 1;
        rec.bad += 1;
        if !rec.strict {
            return true;
        }
        rec.run += 1;
        if rec.run > SUM_RUN_LIMIT {
            rec.strict = false;
            return true;
        }
        self.stats.dropped += 1;
        false
    }

    fn on_report(&mut self, raw: &[u8]) {
        let Some(r) = p::normalize_input(raw) else {
            self.stats.malformed += 1;
            return;
        };
        self.stats.rx += 1;
        if !self.sum_accepts(&r) {
            return;
        }
        if r[1] == p::cmd::EVENT {
            self.events.push(Event {
                kind: r[5],
                value: r[6],
            });
            return;
        }
        if r[1] & 0x7f == p::cmd::REALTIME & 0x7f {
            return;
        }
        self.queue.push_back(r);
    }

    fn send(&mut self, packet: &[u8]) -> Result<()> {
        self.stats.tx += 1;
        self.io.send(packet)?;
        Ok(())
    }

    fn pump(&mut self, wait: Duration) -> Result<()> {
        if let Some(raw) = self.io.recv(wait)? {
            self.on_report(&raw);
        }
        Ok(())
    }

    /// Waits for a packet answering `cmd`.
    fn recv_cmd(&mut self, cmd: u8, timeout: Duration) -> Result<Option<[u8; p::PACKET_LEN]>> {
        let end = Instant::now() + timeout;
        loop {
            if let Some(i) = self.queue.iter().position(|r| r[1] & 0x7f == cmd) {
                return Ok(self.queue.remove(i));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.stats.timeouts += 1;
                return Ok(None);
            }
            self.pump(left)?;
        }
    }

    /// Asks for a block and joins the fragments of the answer.
    pub fn read_block(
        &mut self,
        cmd: u8,
        sub: u8,
        tries: u32,
        timeout: Option<Duration>,
    ) -> Result<Vec<u8>> {
        let timeout = timeout.unwrap_or(self.timeout);
        self.queue.clear();
        self.stats.requests += 1;
        for attempt in 1..=tries {
            if attempt > 1 {
                self.stats.retries += 1;
            }
            let sent_at = Instant::now();
            self.send(&p::build_packet(cmd, 1, 0, sub << 4, &[]))?;
            let mut first = true;
            let mut parts: HashMap<usize, Vec<u8>> = HashMap::new();
            let mut total = 0usize;
            while let Some(r) = self.recv_cmd(cmd, timeout)? {
                if first {
                    first = false;
                    self.stats.note_rtt(sent_at);
                }
                let f = p::parse_fragment(&r);
                if f.error {
                    break;
                }
                let idx = usize::from(f.idx);
                let had_other = parts.get(&idx).is_some_and(|had| *had != f.data);
                if usize::from(f.total) != total || had_other {
                    parts.clear();
                    total = usize::from(f.total);
                }
                parts.insert(idx, f.data);
                if p::has_all_parts(&parts, total) {
                    return Ok(p::join_parts(&parts, total));
                }
                if idx + 1 >= total {
                    break;
                }
            }
            if attempt < tries {
                sleep(Duration::from_millis(100));
            }
        }
        fail(format!("no answer to command 0x{cmd:02x}"))
    }

    /// Sends a block fragment by fragment, waiting for each acknowledgement.
    pub fn write_block(
        &mut self,
        cmd: u8,
        data: &[u8],
        sub: u8,
        mut on_packet: Option<&mut dyn FnMut(usize, usize)>,
    ) -> Result<()> {
        let tries = 5;
        let chunks = p::split_chunks(data);
        let total = chunks.len();
        self.queue.clear();
        for (idx, chunk) in chunks.iter().enumerate() {
            let pkt = p::build_packet(
                cmd,
                total as u8,
                idx as u8,
                (sub << 4) | chunk.len() as u8,
                chunk,
            );
            let mut ok = false;
            self.stats.requests += 1;
            for attempt in 1..=tries {
                if ok {
                    break;
                }
                if attempt > 1 {
                    self.stats.retries += 1;
                }
                self.queue.clear();
                let sent_at = Instant::now();
                self.send(&pkt)?;
                let end = Instant::now() + self.timeout;
                loop {
                    let left = end.saturating_duration_since(Instant::now());
                    let r = self.recv_cmd(cmd, left)?;
                    match r {
                        Some(x) if x[2] & 0x80 == 0 && usize::from(x[3]) != idx => {
                            self.stats.stray += 1;
                        }
                        Some(x) => {
                            ok = x[2] & 0x80 == 0 && usize::from(x[3]) == idx;
                            break;
                        }
                        None => break,
                    }
                }
                if ok {
                    self.stats.note_rtt(sent_at);
                } else if attempt < tries {
                    sleep(Duration::from_millis(100));
                }
            }
            if !ok {
                return fail(format!(
                    "write of fragment {}/{} was not acknowledged",
                    idx + 1,
                    total
                ));
            }
            if let Some(f) = on_packet.as_mut() {
                f(idx + 1, total);
            }
        }
        Ok(())
    }

    /// The keyboard's "save" command, then a short pause.
    pub fn commit(&mut self, settle: Duration) -> Result<()> {
        self.send(&p::build_save())?;
        sleep(settle);
        Ok(())
    }

    /// Live colours for custom effects: realtime packets with a small gap between them.
    pub fn write_live(&mut self, payload: &[u8], gap: Duration) -> Result<()> {
        let total = payload.len().div_ceil(p::CHUNK);
        for (i, part) in payload.chunks(p::CHUNK).enumerate() {
            let pkt = p::build_packet(
                p::cmd::REALTIME,
                total as u8,
                i as u8,
                0x10 | part.len() as u8,
                part,
            );
            self.send(&pkt)?;
            sleep(gap);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- the cable

/// The block a cable read or write command stands for.
fn wire_for_read(cmd: u8) -> Option<(&'static str, p::Wire)> {
    match cmd {
        p::cmd::GET_LED => Some(("led", p::WIRE_LED)),
        p::cmd::GET_RGBTAB => Some(("rgb", p::WIRE_RGB)),
        p::cmd::GET_COLORS => Some(("colors", p::WIRE_COLORS)),
        p::cmd::GET_MATRIX => Some(("matrix", p::WIRE_MATRIX)),
        _ => None,
    }
}

fn wire_for_write(cmd: u8) -> Option<(&'static str, p::Wire)> {
    match cmd {
        p::cmd::SET_LED => Some(("led", p::WIRE_LED)),
        p::cmd::SET_RGBTAB => Some(("rgb", p::WIRE_RGB)),
        p::cmd::SET_COLORS => Some(("colors", p::WIRE_COLORS)),
        p::cmd::SET_MATRIX => Some(("matrix", p::WIRE_MATRIX)),
        _ => None,
    }
}

pub struct FeatureTransport<IO: FeatureIo> {
    io: IO,
    pub timeout: Duration,
    pub stats: Stats,
}

impl<IO: FeatureIo> FeatureTransport<IO> {
    pub fn new(io: IO) -> Self {
        Self {
            io,
            timeout: Duration::from_millis(1000),
            stats: Stats::default(),
        }
    }

    pub fn io_mut(&mut self) -> &mut IO {
        &mut self.io
    }

    fn send(&mut self, packet: &[u8]) -> Result<()> {
        self.stats.tx += 1;
        self.io.send_feature(packet)?;
        Ok(())
    }

    /// The block, if the answer holds a usable one.
    fn usable(name: &str, f: Option<p::Feature>) -> Option<Vec<u8>> {
        let f = f?;
        if name == "led" {
            let end = f.data.len().min(p::LED_SIZE);
            let led = f.data[..end].to_vec();
            return if p::is_valid_led(&led) {
                Some(led)
            } else {
                None
            };
        }
        if !(f.size > 0 && usize::from(f.size) <= f.data.len()) {
            return None;
        }
        if name == "matrix" {
            if f.data.len() < usize::from(p::WIRE_MATRIX.min) {
                return None;
            }
            let end = f.data.len().min(usize::from(p::WIRE_MATRIX.size));
            return Some(f.data[..end].to_vec());
        }
        if name == "colors" && (f.data.len() < 3 * 64 || f.data.len() % 3 != 0) {
            return None;
        }
        if name == "rgb" && f.data.len() < 21 * 20 {
            return None;
        }
        Some(f.data)
    }

    pub fn read_block(
        &mut self,
        cmd: u8,
        sub: u8,
        tries: u32,
        timeout: Option<Duration>,
    ) -> Result<Vec<u8>> {
        let Some((name, wire)) = wire_for_read(cmd) else {
            return fail(format!(
                "command 0x{cmd:02x} is not available over the USB-C cable"
            ));
        };
        let timeout = timeout.unwrap_or(self.timeout);
        let layer = if name == "matrix" { sub } else { 0 };
        let mut why = String::new();
        self.stats.requests += 1;
        for attempt in 1..=tries {
            if attempt > 1 {
                self.stats.retries += 1;
            }
            let sent_at = Instant::now();
            let request = p::build_feature(wire.read, wire.size, &[], layer)
                .map_err(|_| CommError::Failed("request too long".into()))?;
            self.send(&request)?;
            if name == "matrix" {
                sleep(Duration::from_millis(20));
            }
            let end = Instant::now() + timeout;
            let mut first = true;
            while first || Instant::now() < end {
                if !first {
                    sleep(Duration::from_millis(12));
                }
                first = false;
                self.stats.rx += 1;
                let raw = match self.io.get_feature() {
                    Ok(raw) => raw,
                    Err(e) => {
                        why = e.to_string();
                        continue;
                    }
                };
                if let Some(got) = Self::usable(name, p::parse_feature(&raw, wire.read)) {
                    self.stats.note_rtt(sent_at);
                    return Ok(got);
                }
            }
            self.stats.timeouts += 1;
            if attempt < tries {
                sleep(Duration::from_millis(60));
            }
        }
        let extra = if why.is_empty() {
            String::new()
        } else {
            format!(" ({why})")
        };
        fail(format!("no answer to command 0x{cmd:02x}{extra}"))
    }

    pub fn write_block(
        &mut self,
        cmd: u8,
        data: &[u8],
        sub: u8,
        on_packet: Option<&mut dyn FnMut(usize, usize)>,
    ) -> Result<()> {
        let Some((name, wire)) = wire_for_write(cmd) else {
            return fail(format!(
                "command 0x{cmd:02x} is not available over the USB-C cable"
            ));
        };
        if name == "matrix"
            && (data.len() < usize::from(wire.min)
                || data.len() > usize::from(wire.size)
                || data.len() % 4 != 0)
        {
            return fail("A key layer is whole keys of four bytes, at most 512 bytes.");
        }
        let size = if name == "rgb" {
            data.len().max(usize::from(wire.size))
        } else {
            data.len()
        };
        let mut body = vec![0u8; size];
        body[..data.len()].copy_from_slice(data);
        let layer = if name == "matrix" { sub } else { 0 };
        let packet = p::build_feature(wire.write, size as u16, &body, layer)
            .map_err(|_| CommError::Failed("data too long for one report".into()))?;
        self.send(&packet)?;
        let parts = data.len().div_ceil(p::CHUNK).max(1);
        if let Some(f) = on_packet {
            for i in 1..=parts {
                f(i, parts);
            }
        }
        Ok(())
    }

    pub fn commit(&mut self, settle: Duration) {
        sleep(settle);
    }

    /// One live colour frame for custom effects (the cable's direct command 0x08).
    pub fn write_direct(&mut self, rgb: &[u8]) -> Result<()> {
        let packet = p::build_feature(0x08, 0x17a, rgb, 0)
            .map_err(|_| CommError::Failed("frame too long".into()))?;
        self.send(&packet)
    }
}
