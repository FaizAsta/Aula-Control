//! The lighting engine for the F75 family: connect, read the keyboard's blocks, edit
//! them, and write them back the way the current app does (port of the core of
//! `engine.js`). A test records what the real engine sends to its mock keyboard and
//! checks that this one sends exactly the same bytes.

use crate::transport::{CommError, FeatureIo, FeatureTransport, PacketIo, Result, Transport, fail};
use aula_protocol::f75 as p;
use std::thread::sleep;
use std::time::Duration;

/// What the engine needs from a link, whether it is the dongle or the cable.
pub trait Link {
    /// The key layers: 0 is the normal one, 1 is Fn.
    fn read_layer(&mut self, layer: u8) -> Result<Vec<u8>>;
    fn write_layer(&mut self, layer: u8, data: &[u8]) -> Result<()>;
    fn read(&mut self, cmd: u8, tries: u32, timeout: Option<Duration>) -> Result<Vec<u8>>;
    fn write(&mut self, cmd: u8, data: &[u8]) -> Result<()>;
    /// `write`, calling `step` with (packets acknowledged, packets in the block) on the way.
    fn write_reporting(
        &mut self,
        cmd: u8,
        data: &[u8],
        step: &mut dyn FnMut(usize, usize),
    ) -> Result<()> {
        self.write(cmd, data)?;
        step(1, 1);
        Ok(())
    }
    fn commit(&mut self) -> Result<()>;
    fn wired(&self) -> bool;
    /// One live colour frame, one colour per key. Nothing is saved on the keyboard.
    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<()>;
    /// The cable may lack some blocks; the dongle must have them all.
    fn optional_blocks(&self) -> bool {
        false
    }
}

impl<IO: PacketIo> Link for Transport<IO> {
    fn read_layer(&mut self, layer: u8) -> Result<Vec<u8>> {
        self.read_block(p::cmd::GET_MATRIX, layer, 3, None)
    }
    fn write_layer(&mut self, layer: u8, data: &[u8]) -> Result<()> {
        self.write_block(p::cmd::SET_MATRIX, data, layer, None)
    }
    fn read(&mut self, cmd: u8, tries: u32, timeout: Option<Duration>) -> Result<Vec<u8>> {
        self.read_block(cmd, 0, tries, timeout)
    }
    fn write(&mut self, cmd: u8, data: &[u8]) -> Result<()> {
        self.write_block(cmd, data, 0, None)
    }
    fn write_reporting(
        &mut self,
        cmd: u8,
        data: &[u8],
        step: &mut dyn FnMut(usize, usize),
    ) -> Result<()> {
        self.write_block(cmd, data, 0, Some(step))
    }
    fn commit(&mut self) -> Result<()> {
        Transport::commit(self, Duration::from_millis(120))
    }
    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<()> {
        self.write_live(
            &aula_protocol::live::dongle_frame(rgb),
            Duration::from_millis(5),
        )
    }
    fn wired(&self) -> bool {
        false
    }
}

impl<IO: FeatureIo> Link for FeatureTransport<IO> {
    fn read_layer(&mut self, layer: u8) -> Result<Vec<u8>> {
        self.read_block(p::cmd::GET_MATRIX, layer, 3, None)
    }
    fn write_layer(&mut self, layer: u8, data: &[u8]) -> Result<()> {
        self.write_block(p::cmd::SET_MATRIX, data, layer, None)
    }
    fn read(&mut self, cmd: u8, tries: u32, timeout: Option<Duration>) -> Result<Vec<u8>> {
        self.read_block(cmd, 0, tries, timeout)
    }
    fn write(&mut self, cmd: u8, data: &[u8]) -> Result<()> {
        self.write_block(cmd, data, 0, None)
    }
    fn write_reporting(
        &mut self,
        cmd: u8,
        data: &[u8],
        step: &mut dyn FnMut(usize, usize),
    ) -> Result<()> {
        self.write_block(cmd, data, 0, Some(step))
    }
    fn commit(&mut self) -> Result<()> {
        FeatureTransport::commit(self, Duration::from_millis(120));
        Ok(())
    }
    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<()> {
        self.write_direct(&aula_protocol::live::cable_frame(rgb))
    }
    fn wired(&self) -> bool {
        true
    }
    fn optional_blocks(&self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Led,
    Rgb,
    Colors,
}

const ORDER: [Block; 3] = [Block::Led, Block::Rgb, Block::Colors];

impl Block {
    fn index(self) -> usize {
        match self {
            Block::Led => 0,
            Block::Rgb => 1,
            Block::Colors => 2,
        }
    }
    fn get_cmd(self) -> u8 {
        match self {
            Block::Led => p::cmd::GET_LED,
            Block::Rgb => p::cmd::GET_RGBTAB,
            Block::Colors => p::cmd::GET_COLORS,
        }
    }
    fn set_cmd(self) -> u8 {
        match self {
            Block::Led => p::cmd::SET_LED,
            Block::Rgb => p::cmd::SET_RGBTAB,
            Block::Colors => p::cmd::SET_COLORS,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    pub led: Vec<u8>,
    pub rgb: Vec<u8>,
    pub colors: Vec<u8>,
}

impl Blocks {
    fn get(&self, b: Block) -> &Vec<u8> {
        match b {
            Block::Led => &self.led,
            Block::Rgb => &self.rgb,
            Block::Colors => &self.colors,
        }
    }
    fn get_mut(&mut self, b: Block) -> &mut Vec<u8> {
        match b {
            Block::Led => &mut self.led,
            Block::Rgb => &mut self.rgb,
            Block::Colors => &mut self.colors,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    Ready,
    /// The dongle answers but the keyboard is asleep or out of range.
    Asleep,
}

#[derive(Clone, Debug, Default)]
pub struct ApplyReport {
    pub written: Vec<Block>,
    pub committed: bool,
    /// Every changed byte was read back as written.
    pub ok: bool,
    pub mode_ok: bool,
    pub unverified: Vec<Block>,
}

fn round_js(x: f64) -> u64 {
    (x + 0.5).floor().max(0.0) as u64
}

/// The bytes of `fresh` with only my own edits (`last` to `cur`) laid over them.
fn merge_edits(fresh: &[u8], last: &[u8], cur: &[u8]) -> Vec<u8> {
    if last.len() != cur.len() || fresh.len() != cur.len() {
        return cur.to_vec();
    }
    let mut out = fresh.to_vec();
    for i in 0..cur.len() {
        if cur[i] != last[i] {
            out[i] = cur[i];
        }
    }
    out
}

fn changed_offsets(pre: &[u8], out: &[u8], skip: Option<usize>) -> Vec<usize> {
    let all = pre.len() != out.len();
    (0..out.len())
        .filter(|i| Some(*i) != skip && (all || pre[*i] != out[*i]))
        .collect()
}

fn holds_changes(got: &[u8], out: &[u8], idx: &[usize]) -> bool {
    got.len() == out.len() && idx.iter().all(|i| got[*i] == out[*i])
}

pub struct Engine<L: Link> {
    pub link: L,
    pub transport_timeout: Duration,
    /// How many brightness levels the keyboard offers (9 unless it reports more).
    pub bright_max: f64,
    pub dev0: Option<Blocks>,
    pub cur: Option<Blocks>,
    pub readable: [bool; 3],
    pub battery: Option<u8>,
    pub notes: Vec<String>,
    pub verify_delays: Vec<Duration>,
    unreadable: [bool; 3],
    /// The per-key colours last written, for a link that cannot read them back.
    last_colors: Option<Vec<u8>>,
}

impl<L: Link> Engine<L> {
    pub fn new(link: L) -> Self {
        Self {
            link,
            transport_timeout: Duration::from_millis(1000),
            bright_max: 9.0,
            dev0: None,
            cur: None,
            readable: [true; 3],
            battery: None,
            notes: Vec::new(),
            verify_delays: [0u64, 150, 250, 400, 600, 800]
                .iter()
                .map(|m| Duration::from_millis(*m))
                .collect(),
            unreadable: [false; 3],
            last_colors: None,
        }
    }

    fn timeout_ms(&self) -> f64 {
        self.transport_timeout.as_millis() as f64
    }

    /// A short, repeated attempt: (timeout, tries).
    fn burst(&self, window: f64) -> (Duration, u32) {
        let t = self.timeout_ms();
        let timeout = round_js(t * 0.4).max(30);
        let tries = round_js(t * window / (timeout as f64 + 100.0)).max(2);
        (Duration::from_millis(timeout), tries as u32)
    }

    fn led_block(&mut self, tries: u32, timeout: Option<Duration>) -> Option<Vec<u8>> {
        match self.link.read(p::cmd::GET_LED, tries, timeout) {
            Ok(d) if p::is_valid_led(&d) => Some(d[..p::LED_SIZE].to_vec()),
            _ => None,
        }
    }

    /// Finds out whether the keyboard is there and awake, then reads everything.
    pub fn connect(&mut self) -> Result<Probe> {
        let (timeout, tries) = self.burst(3.0);
        if self.link.wired() {
            if self.led_block(tries, Some(timeout)).is_none() {
                return fail("The keyboard did not answer over the USB-C cable.");
            }
        } else {
            let wait = Duration::from_millis(round_js(self.timeout_ms() * 0.3).max(30));
            let flag = match self.link.read(p::cmd::GET_ONLINE, 4, Some(wait)) {
                Ok(d) => d.first().map(|b| *b == 1),
                Err(_) => None,
            };
            let served = match flag {
                Some(true) | None => self.led_block(tries, Some(timeout)).is_some(),
                Some(false) => self
                    .led_block(
                        2,
                        Some(Duration::from_millis(
                            round_js(self.timeout_ms() * 0.3).max(30),
                        )),
                    )
                    .is_some(),
            };
            if !served {
                return if flag == Some(false) {
                    Ok(Probe::Asleep)
                } else {
                    fail("The keyboard did not answer.")
                };
            }
        }
        self.refresh()?;
        Ok(Probe::Ready)
    }

    /// Reads the lighting, palette and per-key colour blocks (and the battery).
    pub fn refresh(&mut self) -> Result<()> {
        let mut got = Blocks::default();
        let mut readable = [true; 3];
        for k in ORDER {
            let optional = self.link.optional_blocks() && k != Block::Led;
            if optional && self.unreadable[k.index()] {
                readable[k.index()] = false;
                continue;
            }
            let tries = if optional { 2 } else { 3 };
            match self.link.read(k.get_cmd(), tries, None) {
                Ok(d) => *got.get_mut(k) = d,
                Err(e) => {
                    if !optional {
                        return Err(e);
                    }
                    readable[k.index()] = false;
                    self.unreadable[k.index()] = true;
                    self.notes.push(format!(
                        "{k:?} block is not available on this connection: {e}"
                    ));
                }
            }
        }
        if !p::is_valid_led(&got.led) {
            return fail("The lighting block did not pass its integrity check.");
        }
        got.led.truncate(p::LED_SIZE);
        if readable[1] && got.rgb.is_empty() {
            readable[1] = false;
        }
        if !readable[1] {
            got.rgb = p::default_rgb();
        }
        if readable[2] && (got.colors.is_empty() || got.colors.len() % 3 != 0) {
            return fail("The per-key colour block has an unexpected size.");
        }
        if !readable[2] {
            got.colors = p::default_colors(126);
        }
        self.readable = readable;
        self.dev0 = Some(got.clone());
        self.cur = Some(got);
        if !self.link.wired() {
            self.battery = self
                .link
                .read(p::cmd::GET_STATUS, 2, None)
                .ok()
                .and_then(|d| p::parse_battery(&d));
        }
        Ok(())
    }

    // ------------------------------------------------------------ edits (nothing is sent yet)

    pub fn effect(&self) -> Option<p::Effect> {
        self.cur
            .as_ref()
            .and_then(|c| p::effect_of(p::get_mode(&c.led)))
    }

    pub fn set_effect(&mut self, mode: u8) -> bool {
        let Some(e) = p::effect_of(mode) else {
            return false;
        };
        match self.cur.as_mut() {
            Some(c) => {
                p::set_mode(&mut c.led, mode);
                p::settle_color(&mut c.led, Some(&e));
                true
            }
            None => false,
        }
    }

    pub fn set_brightness(&mut self, v: f64) {
        let e = self.effect();
        if let Some(c) = self.cur.as_mut() {
            p::set_brightness(&mut c.led, e.as_ref(), v.min(self.bright_max));
        }
    }

    pub fn set_speed(&mut self, v: f64) {
        let e = self.effect();
        if let Some(c) = self.cur.as_mut() {
            p::set_speed(&mut c.led, e.as_ref(), v);
        }
    }

    pub fn set_color_index(&mut self, i: f64) {
        let e = self.effect();
        if let Some(c) = self.cur.as_mut() {
            p::set_color_index(&mut c.led, e.as_ref(), i);
        }
    }

    pub fn set_palette_color(&mut self, j: usize, rgb: [i32; 3]) -> bool {
        let (Some(e), Some(c)) = (self.effect(), self.cur.as_mut()) else {
            return false;
        };
        p::set_palette_color(&mut c.rgb, &e, j, rgb)
    }

    pub fn set_sleep_value(&mut self, v: f64) {
        if let Some(c) = self.cur.as_mut() {
            p::set_sleep_value(&mut c.led, v);
        }
    }

    /// Paints keys by LED number. Nothing is sent until `apply`.
    pub fn set_key_colors(&mut self, keys: &[(u8, [u8; 3])]) {
        if let Some(cur) = self.cur.as_mut() {
            for &(led, c) in keys {
                p::set_key_color(&mut cur.colors, i64::from(led), c.map(i32::from));
            }
        }
    }

    pub fn dirty(&self) -> Vec<Block> {
        match (&self.cur, &self.dev0) {
            (Some(cur), Some(dev0)) => ORDER
                .into_iter()
                .filter(|k| cur.get(*k) != dev0.get(*k))
                .collect(),
            _ => Vec::new(),
        }
    }

    // ------------------------------------------------------------ writing

    /// After a write was not acknowledged: did it land anyway?
    fn landed(&mut self, k: Block, out: &[u8], err: &CommError) -> bool {
        let CommError::Failed(msg) = err else {
            return false;
        };
        if !msg.contains("not acknowledged") || !self.readable[k.index()] {
            return false;
        }
        sleep(Duration::from_millis(250));
        match self.link.read(k.get_cmd(), 1, None) {
            Ok(got) if k == Block::Led => p::same_led(&got, out),
            Ok(got) => got == out,
            Err(_) => false,
        }
    }

    fn read_back(&mut self, k: Block, out: &[u8], idx: &[usize]) -> Result<Vec<u8>> {
        let mut last: Option<Vec<u8>> = None;
        for pause in self.verify_delays.clone() {
            if !pause.is_zero() {
                sleep(pause);
            }
            match self.link.read(k.get_cmd(), 3, None) {
                Ok(d) => last = Some(d),
                Err(e) => {
                    if last.is_none() {
                        return Err(e);
                    }
                    break;
                }
            }
            if last.as_ref().is_some_and(|d| holds_changes(d, out, idx)) {
                break;
            }
        }
        match last {
            Some(d) => Ok(d),
            None => fail("nothing could be read back"),
        }
    }

    /// Writes what was edited. Painted keys are blocks of their own.
    pub fn apply(&mut self) -> Result<ApplyReport> {
        self.apply_reporting(&mut |_| {})
    }

    /// `apply`, telling `progress` how much of the data has gone out, from 0 to 1.
    pub fn apply_reporting(&mut self, progress: &mut dyn FnMut(f32)) -> Result<ApplyReport> {
        let (Some(mut cur), Some(dev0)) = (self.cur.clone(), self.dev0.clone()) else {
            return fail("The keyboard is not connected.");
        };
        let dirty = self.dirty();
        if dirty.is_empty() {
            return Ok(ApplyReport {
                ok: true,
                mode_ok: true,
                ..ApplyReport::default()
            });
        }
        let per_key_mode = p::get_mode(&cur.led) == p::MODE_CUSTOM;
        let wired = self.link.wired();
        let with_led = !wired && self.readable[Block::Rgb.index()];
        // Unedited per-key colours go along with a lighting write as the app holds them:
        // what the keyboard answers now may already be blank. A stand-in is never sent.
        let held = if self.readable[Block::Colors.index()] {
            Some(cur.colors.clone())
        } else {
            self.last_colors.clone()
        };
        let mut resend = false;
        if per_key_mode
            && dirty.contains(&Block::Led)
            && !dirty.contains(&Block::Colors)
            && let Some(colors) = held
        {
            cur.colors = colors;
            resend = true;
        }
        let mut keys: Vec<Block> = ORDER
            .into_iter()
            // A lighting write in per-key mode takes its colours with it, or the keys can go dark (never a stand-in).
            .filter(|k| {
                dirty.contains(k)
                    || (*k == Block::Colors && resend)
                    || (*k == Block::Rgb && dirty.contains(&Block::Led) && with_led)
            })
            .collect();
        if wired {
            keys.sort_by_key(|k| u8::from(*k == Block::Led));
        }
        if keys.contains(&Block::Led) && !p::is_valid_led(&cur.led) {
            return fail("Refusing to write a lighting block that fails its integrity check.");
        }

        // Read fresh copies first, so changes made on the keyboard meanwhile are kept.
        let mut base = cur.clone();
        let mut pre = dev0.clone();
        let mut pre_failed = false;
        for &k in &keys {
            if k == Block::Colors && resend {
                continue; // `base` already holds the app's copy
            }
            let mut fresh: Option<Vec<u8>> = None;
            if self.readable[k.index()] && !pre_failed {
                let tries = if k == Block::Led { 3 } else { 2 };
                match self.link.read(k.get_cmd(), tries, None) {
                    Ok(d) => fresh = Some(d),
                    Err(e) => {
                        pre_failed = true;
                        self.notes
                            .push(format!("could not re-read {k:?} before writing: {e}"));
                    }
                }
            }
            let usable = fresh
                .filter(|f| f.len() == cur.get(k).len() && (k != Block::Led || p::is_valid_led(f)));
            if let Some(f) = usable {
                *base.get_mut(k) = merge_edits(&f, dev0.get(k), cur.get(k));
                *pre.get_mut(k) = f;
            }
        }

        let mut out = cur.clone();
        for &k in &keys {
            *out.get_mut(k) = base.get(k).clone();
        }
        if keys.contains(&Block::Led) {
            let colour = dirty.contains(&Block::Rgb)
                || dirty.contains(&Block::Colors)
                || p::edits_colour(&dev0.led, &cur.led);
            let effect = p::effect_of(p::get_mode(&out.led));
            out.led = p::prepare_led_for_write(&out.led, effect.as_ref(), wired, colour);
        }
        let intended: Vec<Vec<usize>> = ORDER
            .iter()
            .map(|k| {
                changed_offsets(
                    pre.get(*k),
                    out.get(*k),
                    if *k == Block::Led {
                        Some(p::OFF_APPLY)
                    } else {
                        None
                    },
                )
            })
            .collect();

        let mut report = ApplyReport::default();
        let mut wrote_before = false;
        let total = keys.iter().map(|k| out.get(*k).len()).sum::<usize>().max(1) as f32;
        let mut done = 0;
        for &k in &keys {
            if wired && k == Block::Led && wrote_before {
                let _ = self.link.read(p::cmd::GET_LED, 1, None);
            }
            let size = out.get(k).len();
            let mut step = |sent: usize, of: usize| {
                progress((done as f32 + size as f32 * sent as f32 / of.max(1) as f32) / total)
            };
            if let Err(e) = self
                .link
                .write_reporting(k.set_cmd(), out.get(k), &mut step)
            {
                if !self.landed(k, &out.get(k).clone(), &e) {
                    return Err(e);
                }
                self.notes
                    .push(format!("{k:?} write was not acknowledged but it landed"));
            }
            if k == Block::Colors {
                self.last_colors = Some(out.colors.clone());
            }
            done += size;
            report.written.push(k);
            wrote_before = true;
            sleep(Duration::from_millis(40));
        }
        progress(1.0);
        report.committed = self.link.commit().is_ok();
        sleep(Duration::from_millis(60));

        let mut dev_new = dev0.clone();
        report.ok = true;
        report.mode_ok = true;
        for &k in &keys {
            *dev_new.get_mut(k) = out.get(k).clone();
            if !self.readable[k.index()] || (k == Block::Colors && resend) {
                continue;
            }
            match self.read_back(k, &out.get(k).clone(), &intended[k.index()]) {
                Ok(back) => {
                    if !holds_changes(&back, out.get(k), &intended[k.index()]) {
                        report.ok = false;
                    }
                    if k == Block::Led && back.get(p::OFF_MODE) != out.led.get(p::OFF_MODE) {
                        report.mode_ok = false;
                    }
                    *dev_new.get_mut(k) = back;
                }
                Err(e) => {
                    if k == Block::Led && self.link.optional_blocks() {
                        return Err(e);
                    }
                    report.unverified.push(k);
                }
            }
        }
        self.dev0 = Some(dev_new.clone());
        self.cur = Some(dev_new);
        Ok(report)
    }
}
