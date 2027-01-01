//! The keyboard worker: a thread that scans for keyboards, connects, writes and reads the
//! battery, so the window never waits on USB. The window sends `Command`s and reads `Reply`s.

use crate::battery::{self, Reading};
use crate::max_memory::{self, Memory};
use crate::win;
use aula_device::hid::{self, Found, HidFeatureIo, HidPacketIo};
use aula_device::max::Max;
use aula_device::{Blocks, CommError, Engine, FeatureTransport, Link, Probe, Transport};
use aula_protocol::devices::{DEVICES, Family, LinkKind};
use aula_protocol::f75 as p;
use aula_protocol::max::{self as m, Lighting, Settings};
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_secs(15);
/// While charging the level is moving, so it is read more often.
const CHARGE_POLL: Duration = Duration::from_secs(5);
/// After this many seconds without input on the computer the keyboard is left to fall
/// asleep, apart from one look every `QUIET_POLL`.
const QUIET_AFTER: u64 = 20;
const QUIET_POLL: Duration = Duration::from_secs(300);
/// How often plugged and unplugged links are looked for.
const LINKS: Duration = Duration::from_secs(3);

/// One effect's own settings, as the keyboard remembers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectMemory {
    pub mode: u8,
    pub brightness: u8,
    pub speed: u8,
    pub color_index: u8,
    pub palette: [[u8; 3]; 7],
}

/// What the Lighting page shows about the keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedView {
    pub mode: u8,
    pub brightness: u8,
    pub speed: u8,
    pub color_index: u8,
    pub palette: [[u8; 3]; 7],
    /// The light-off timer, in the keyboard's own unit (seconds / 30).
    pub sleep: u8,
    /// The per-key colour block as the keyboard has it.
    pub colors: Vec<u8>,
    /// Empty where the keyboard has one setting for all effects (F75 HE).
    pub effects: Vec<EffectMemory>,
    /// Set for an F75 Max.
    pub max: Option<MaxView>,
}

/// What only the F75 Max has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaxView {
    pub lighting: Lighting,
    pub own: BTreeMap<u8, Lighting>,
    pub settings: Settings,
    pub per_key: bool,
    pub cable: bool,
    pub dongle: bool,
    /// A link that is plugged in but has to be confirmed as an F75 Max first.
    pub ask: Option<(u16, u16)>,
}

impl MaxView {
    pub fn own_of(&self, mode: u8) -> Lighting {
        max_memory::own_of(&self.lighting, &self.own, mode)
    }
}

/// The changes to write. Only what the person changed is set.
#[derive(Clone, Debug, Default)]
pub struct Edit {
    pub mode: Option<u8>,
    pub brightness: Option<u8>,
    pub speed: Option<u8>,
    pub color_index: Option<u8>,
    pub palette: Option<(usize, [u8; 3])>,
    pub sleep: Option<u8>,
    /// Painted keys that differ: (LED number, colour). Switches the keyboard to Per-key.
    pub keys: Vec<(u8, [u8; 3])>,
    /// F75 Max: the whole lighting block, and the whole settings block.
    pub max_lighting: Option<Lighting>,
    pub max_settings: Option<Settings>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.mode.is_none()
            && self.brightness.is_none()
            && self.speed.is_none()
            && self.color_index.is_none()
            && self.palette.is_none()
            && self.sleep.is_none()
            && self.keys.is_empty()
            && self.max_lighting.is_none()
            && self.max_settings.is_none()
    }
}

#[derive(Clone)]
pub struct FoundInfo {
    pub product: String,
    pub vid: u16,
    pub pid: u16,
    pub family: Family,
    pub wired: bool,
    pub label: &'static str,
    pub supported: bool,
    /// The person has to say it is an F75 Max before anything is sent to it.
    pub ask: bool,
    /// Its name is another model's, so nothing is sent to it.
    pub refused: bool,
}

pub enum Command {
    Scan,
    Connect(usize),
    /// The person says the device with these USB ids is an F75 Max.
    Confirm(u16, u16),
    Apply(Edit),
    Keys(crate::keymap::Job),
    Reset,
    ReadBattery,
    ClearHistory,
    Disconnect,
    /// Loop these (milliseconds, colour per key) frames on the keyboard.
    Play(Vec<(u32, Vec<[u8; 3]>)>),
    Stop,
}

pub enum Reply {
    Found(Vec<FoundInfo>),
    Connected { label: &'static str, view: LedView, history: Vec<Reading> },
    Asleep,
    /// How much of the change has gone out, from 0 to 1.
    Progress(f32),
    Keys(Result<crate::keymap::Layers, String>),
    Applied { view: LedView, ok: bool, note: String },
    Failed(String),
    /// `reading` is set when it was added to the history.
    Battery { percent: Option<u8>, charging: bool, reading: Option<Reading> },
    /// A cable or dongle of the connected keyboard came or went.
    Link { label: &'static str, view: LedView },
    HistoryCleared,
    /// The keyboard went away (unplugged or out of range).
    Lost,
    Playing(bool),
}

pub struct Handle {
    tx: Sender<Command>,
    pub rx: Receiver<Reply>,
}

impl Handle {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (tx, cmds) = channel();
        let (replies, rx) = channel();
        thread::spawn(move || {
            let worker = Worker {
                replies,
                ctx,
                found: Vec::new(),
                device: None,
                remember: None,
                confirmed: max_memory::load_confirmed(),
                family: "f75",
                history: Vec::new(),
                charge: Charge::default(),
                charging: false,
                read_at: Instant::now(),
                links_at: Instant::now(),
                play: None,
                fails: 0,
            };
            worker.run(cmds);
        });
        Self { tx, rx }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }
}

fn view_of(c: &Blocks, effect: Option<p::Effect>) -> LedView {
    let e = effect.as_ref();
    let mut palette = [[0u8; 3]; 7];
    if let Some(e) = e {
        for (j, slot) in palette.iter_mut().enumerate() {
            *slot = p::get_palette_color(&c.rgb, e, j);
        }
    }
    let effects = p::EFFECTS
        .iter()
        .map(|e| EffectMemory {
            mode: e.mode,
            brightness: p::get_brightness(&c.led, Some(e)),
            speed: p::get_speed(&c.led, Some(e)),
            color_index: p::get_color_index(&c.led, Some(e)),
            palette: std::array::from_fn(|j| p::get_palette_color(&c.rgb, e, j)),
        })
        .collect();
    LedView {
        effects,
        mode: p::get_mode(&c.led),
        brightness: p::get_brightness(&c.led, e),
        speed: p::get_speed(&c.led, e),
        color_index: p::get_color_index(&c.led, e),
        palette,
        sleep: p::get_sleep_value(&c.led),
        colors: c.colors.clone(),
        max: None,
    }
}

enum Fail {
    Lost(String),
    Other(String),
}

impl From<CommError> for Fail {
    fn from(e: CommError) -> Self {
        match e {
            CommError::Io(io) => Fail::Lost(io.to_string()),
            CommError::Failed(m) => Fail::Other(m),
        }
    }
}

fn fail_text(f: Fail) -> String {
    match f {
        Fail::Lost(m) | Fail::Other(m) => m,
    }
}

/// Whether a found device may be written to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Yes,
    Ask,
    No,
}

/// Other AULA models use the F75 Max's ids, so for those the name decides.
fn access(f: &Found, confirmed: &BTreeSet<(u16, u16)>) -> Access {
    if f.device.family != Family::Max {
        return Access::Yes;
    }
    match m::model_of_name(&f.product) {
        m::Model::Max => Access::Yes,
        m::Model::Other => Access::No,
        m::Model::Unknown if confirmed.contains(&(f.device.vid, f.device.pid)) => Access::Yes,
        m::Model::Unknown => Access::Ask,
    }
}

/// The keyboards to show. One F75 Max is one card: its cable stands for both links.
fn keyboards(confirmed: &BTreeSet<(u16, u16)>) -> Result<Vec<Found>, String> {
    let mut list = hid::scan()?;
    if list.iter().any(|f| f.device.id == "max-wired" && access(f, confirmed) == Access::Yes) {
        list.retain(|f| f.device.id != "max-dongle");
    }
    Ok(list)
}

enum Links {
    Same,
    Changed,
    Gone,
}

trait Device: Send {
    fn keys(&mut self, _job: &crate::keymap::Job) -> Result<crate::keymap::Layers, Fail> {
        Err(Fail::Other("Key assignment is not available for this keyboard yet.".to_owned()))
    }
    fn connect(&mut self) -> Result<Probe, Fail>;
    fn view(&self) -> Option<LedView>;
    /// The link in use, when it can change while connected.
    fn label(&self) -> Option<&'static str>;
    fn apply(&mut self, edit: &Edit, progress: &mut dyn FnMut(f32)) -> Result<(bool, String), Fail>;
    fn reset(&mut self) -> Result<(bool, String), Fail>;
    /// Looks for links that came or went.
    fn links(&mut self, list: &[Found], confirmed: &BTreeSet<(u16, u16)>) -> Links;
    /// The battery level, or `None` if there is none to be had right now.
    fn read_battery(&mut self) -> Result<Option<u8>, Fail>;
    /// Whether the keyboard is charging. `rising` is what the readings say.
    fn charging(&self, list: &[Found], rising: bool) -> bool;
    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<(), Fail>;
}

impl<L: Link + Send> Device for Engine<L> {
    fn keys(&mut self, job: &crate::keymap::Job) -> Result<crate::keymap::Layers, Fail> {
        Ok(crate::keymap::run(&mut self.link, job)?)
    }

    fn connect(&mut self) -> Result<Probe, Fail> {
        Ok(Engine::connect(self)?)
    }

    fn view(&self) -> Option<LedView> {
        self.cur.as_ref().map(|c| view_of(c, self.effect()))
    }

    fn label(&self) -> Option<&'static str> {
        None
    }

    fn apply(&mut self, edit: &Edit, progress: &mut dyn FnMut(f32)) -> Result<(bool, String), Fail> {
        if let Some(mode) = edit.mode
            && !self.set_effect(mode)
        {
            return Err(Fail::Other("The app does not know that effect.".to_owned()));
        }
        if !edit.keys.is_empty() {
            if self.effect().is_none_or(|e| e.mode != p::MODE_CUSTOM) && !self.set_effect(p::MODE_CUSTOM) {
                return Err(Fail::Other("This keyboard has no per-key mode.".to_owned()));
            }
            self.set_key_colors(&edit.keys);
        }
        if let Some(v) = edit.brightness {
            self.set_brightness(f64::from(v));
        }
        if let Some(v) = edit.speed {
            self.set_speed(f64::from(v));
        }
        if let Some(v) = edit.color_index {
            self.set_color_index(f64::from(v));
        }
        if let Some((j, c)) = edit.palette {
            self.set_palette_color(j, [i32::from(c[0]), i32::from(c[1]), i32::from(c[2])]);
        }
        if let Some(v) = edit.sleep {
            self.set_sleep_value(f64::from(v));
        }
        let report = self.apply_reporting(progress)?;
        let note = if report.unverified.is_empty() { String::new() } else { "Could not read it back to check.".to_owned() };
        Ok((report.ok && report.mode_ok, note))
    }

    fn reset(&mut self) -> Result<(bool, String), Fail> {
        Err(Fail::Other("Reset is not built for this keyboard yet.".to_owned()))
    }

    fn links(&mut self, list: &[Found], _: &BTreeSet<(u16, u16)>) -> Links {
        let id = if self.link.wired() { "wired" } else { "dongle" };
        if list.iter().any(|f| f.device.id == id) { Links::Same } else { Links::Gone }
    }

    fn read_battery(&mut self) -> Result<Option<u8>, Fail> {
        if self.link.wired() {
            return Ok(None);
        }
        match self.link.read(p::cmd::GET_STATUS, 2, None) {
            Ok(d) => Ok(p::parse_battery(&d)),
            Err(CommError::Io(e)) => Err(Fail::Lost(e.to_string())),
            Err(CommError::Failed(_)) => Ok(None),
        }
    }

    fn charging(&self, list: &[Found], rising: bool) -> bool {
        // On the cable it charges; on the dongle the cable's own USB device shows it is plugged in.
        self.link.wired() || rising || list.iter().any(|f| f.device.id == "wired")
    }

    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<(), Fail> {
        Ok(self.link.live(rgb)?)
    }
}

/// The F75 Max: the cable takes every write, the dongle reports the battery. It cannot be
/// asked what it shows, so `memory` holds what was last sent.
struct MaxDevice {
    cable: Option<Max>,
    dongle: Option<Max>,
    ask: Option<(u16, u16)>,
    memory: Memory,
}

impl MaxDevice {
    fn open(confirmed: &BTreeSet<(u16, u16)>) -> Result<Self, String> {
        let list = hid::scan()?;
        let mut d = Self { cable: None, dongle: None, ask: None, memory: Memory::load() };
        let error = d.refresh(&list, confirmed);
        if d.cable.is_none() && d.dongle.is_none() {
            return Err(error.unwrap_or_else(|| "The F75 Max was not found.".to_owned()));
        }
        Ok(d)
    }

    /// Opens the links that are plugged in and known to be an F75 Max, and lets go of the
    /// others. Returns why one could not be opened.
    fn refresh(&mut self, list: &[Found], confirmed: &BTreeSet<(u16, u16)>) -> Option<String> {
        let mut error = None;
        self.ask = None;
        for (id, slot) in [("max-wired", &mut self.cable), ("max-dongle", &mut self.dongle)] {
            match list.iter().find(|f| f.device.id == id).map(|f| (f, access(f, confirmed))) {
                Some((f, Access::Yes)) => {
                    if slot.is_none() {
                        match Max::open(f) {
                            Ok(hw) => *slot = Some(hw),
                            Err(e) => error = Some(e),
                        }
                    }
                }
                Some((f, Access::Ask)) => {
                    *slot = None;
                    self.ask = Some((f.device.vid, f.device.pid));
                }
                _ => *slot = None,
            }
        }
        error
    }

    fn writer(&self) -> Result<&Max, Fail> {
        self.cable.as_ref().or(self.dongle.as_ref()).ok_or_else(|| Fail::Lost("The keyboard went away.".to_owned()))
    }
}

impl Device for MaxDevice {
    fn connect(&mut self) -> Result<Probe, Fail> {
        Ok(Probe::Ready) // opening sends nothing
    }

    fn view(&self) -> Option<LedView> {
        let memory = &self.memory;
        let l = memory.lighting;
        let mut colors = p::default_colors(126);
        for (&led, &c) in &memory.keys {
            p::set_key_color(&mut colors, i64::from(led), c.map(i32::from));
        }
        // Every effect's own values, so picking a tile brings them back.
        let effects = m::EFFECTS
            .iter()
            .map(|e| {
                let own = max_memory::own_of(&l, &memory.own, e.mode);
                EffectMemory {
                    mode: e.mode,
                    brightness: own.brightness,
                    speed: own.speed.saturating_sub(1),
                    color_index: if own.colorful { 7 } else { 0 },
                    palette: [own.rgb; 7],
                }
            })
            .collect();
        Some(LedView {
            effects,
            mode: if memory.per_key { m::USER_DEFINED } else { l.mode },
            brightness: l.brightness,
            speed: l.speed.saturating_sub(1),
            color_index: if l.colorful { 7 } else { 0 },
            palette: [l.rgb; 7],
            sleep: 0,
            colors,
            max: Some(MaxView {
                lighting: l,
                own: memory.own.clone(),
                settings: memory.settings,
                per_key: memory.per_key,
                cable: self.cable.is_some(),
                dongle: self.dongle.is_some(),
                ask: self.ask,
            }),
        })
    }

    fn label(&self) -> Option<&'static str> {
        let id = if self.cable.is_some() { "max-wired" } else { "max-dongle" };
        DEVICES.iter().find(|d| d.id == id).map(|d| d.label)
    }

    fn apply(&mut self, edit: &Edit, progress: &mut dyn FnMut(f32)) -> Result<(bool, String), Fail> {
        progress(0.1);
        // Checked before anything is written.
        if !edit.keys.is_empty() && self.cable.is_none() {
            return Err(Fail::Other("Per-key colours on the F75 Max need the USB-C cable.".to_owned()));
        }
        let mut ok = true;
        let mut note = "";
        if let Some(l) = edit.max_lighting {
            let hw = self.writer()?;
            let wired = hw.wired();
            ok &= hw.set_lighting(&l).map_err(Fail::Other)?;
            if !wired {
                note = "Sent over 2.4G. The dongle does not confirm changes.";
            }
            self.memory.put(l);
            self.memory.save();
        }
        progress(0.4);
        if !edit.keys.is_empty() {
            let mut keys = self.memory.keys.clone();
            for &(led, c) in &edit.keys {
                if c == [0; 3] {
                    keys.remove(&led);
                } else {
                    keys.insert(led, c);
                }
            }
            let list: Vec<(u8, [u8; 3])> = keys.iter().map(|(&led, &c)| (led, c)).collect();
            if let Some(cable) = &self.cable {
                ok &= cable.set_keys(&list).map_err(Fail::Other)?;
            }
            self.memory.keys = keys;
            self.memory.per_key = true;
            self.memory.save();
        }
        progress(0.7);
        if let Some(s) = edit.max_settings {
            let hw = self.writer()?;
            let wired = hw.wired();
            ok &= hw.set_settings(&s).map_err(Fail::Other)?;
            if wired {
                self.memory.settings = s;
            } else {
                // The dongle carries no key locks, so those stay as they were.
                let old = self.memory.settings;
                self.memory.settings = Settings { win_lock: old.win_lock, alt_f4_lock: old.alt_f4_lock, alt_tab_lock: old.alt_tab_lock, ..s };
                note = if self.memory.settings == s {
                    "Sent over 2.4G. The dongle does not confirm changes."
                } else {
                    "Key locks need the USB-C cable; response, sleep and Fn were sent."
                };
            }
            self.memory.save();
        }
        progress(1.0);
        if !ok {
            note = "The keyboard did not confirm the last step; if nothing changed, try again.";
        }
        Ok((ok, note.to_owned()))
    }

    fn reset(&mut self) -> Result<(bool, String), Fail> {
        let hw = self.writer()?;
        let wired = hw.wired();
        let ok = hw.factory_reset().map_err(Fail::Other)?;
        self.memory.reset(wired);
        self.memory.save();
        let note = if !wired {
            "Lighting, response and sleep were reset. The per-key colours and key locks need the USB-C cable."
        } else if ok {
            "The keyboard is back to its defaults."
        } else {
            "The keyboard did not confirm the last step; if nothing changed, try again."
        };
        Ok((ok, note.to_owned()))
    }

    fn links(&mut self, list: &[Found], confirmed: &BTreeSet<(u16, u16)>) -> Links {
        let before = (self.cable.is_some(), self.dongle.is_some(), self.ask);
        self.refresh(list, confirmed);
        if self.cable.is_none() && self.dongle.is_none() {
            Links::Gone
        } else if before != (self.cable.is_some(), self.dongle.is_some(), self.ask) {
            Links::Changed
        } else {
            Links::Same
        }
    }

    fn read_battery(&mut self) -> Result<Option<u8>, Fail> {
        // A dongle that has just been pulled out is noticed by `links`.
        Ok(self.dongle.as_ref().and_then(|d| d.battery().ok().flatten()))
    }

    fn charging(&self, _: &[Found], _: bool) -> bool {
        false // the F75 Max does not say, and the current app shows none either
    }

    fn live(&mut self, _: &[[u8; 3]]) -> Result<(), Fail> {
        Err(Fail::Other("Not available on the F75 Max yet.".to_owned()))
    }
}

fn open_f75(f: &Found) -> Result<Box<dyn Device>, String> {
    match f.device.link {
        LinkKind::Dongle => HidPacketIo::open(f).map(|io| Box::new(Engine::new(Transport::new(io))) as Box<dyn Device>),
        LinkKind::Wired => HidFeatureIo::open(f).map(|io| Box::new(Engine::new(FeatureTransport::new(io))) as Box<dyn Device>),
    }
}

/// Which way the level has been going: a rise in the last 15 minutes means it is charging.
#[derive(Default)]
struct Charge {
    last: Option<(u8, Instant)>,
    rose: Option<Instant>,
}

impl Charge {
    fn note(&mut self, percent: u8) {
        if let Some((was, at)) = self.last
            && at.elapsed() < Duration::from_secs(20 * 60)
        {
            if percent > was {
                self.rose = Some(Instant::now());
            } else if percent < was {
                self.rose = None;
            }
        }
        self.last = Some((percent, Instant::now()));
    }

    fn rising(&self) -> bool {
        self.rose.is_some_and(|t| t.elapsed() < Duration::from_secs(15 * 60))
    }
}

/// Looped frames (milliseconds, colour per key) and when they started.
type Playing = (Vec<(u32, Vec<[u8; 3]>)>, Instant);

struct Worker {
    replies: Sender<Reply>,
    ctx: egui::Context,
    found: Vec<Found>,
    device: Option<Box<dyn Device>>,
    /// The keyboard to bring back by itself if it goes away.
    remember: Option<(&'static str, Family)>,
    confirmed: BTreeSet<(u16, u16)>,
    /// Whose battery history this is.
    family: &'static str,
    history: Vec<Reading>,
    charge: Charge,
    charging: bool,
    read_at: Instant,
    links_at: Instant,
    play: Option<Playing>,
    fails: u32,
}

impl Worker {
    fn say(&self, reply: Reply) {
        let _ = self.replies.send(reply);
        self.ctx.request_repaint();
    }

    fn run(mut self, cmds: Receiver<Command>) {
        loop {
            if self.device.is_none() {
                self.play = None;
            }
            let wait = if self.play.is_some() {
                Duration::from_millis(33)
            } else if self.device.is_some() {
                Duration::from_secs(1)
            } else {
                Duration::from_secs(3)
            };
            match cmds.recv_timeout(wait) {
                Ok(command) => self.command(command),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Scan => match keyboards(&self.confirmed) {
                Ok(list) => {
                    let info = list
                        .iter()
                        .map(|f| {
                            let access = access(f, &self.confirmed);
                            FoundInfo {
                                product: f.product.clone(),
                                vid: f.device.vid,
                                pid: f.device.pid,
                                family: f.device.family,
                                wired: f.device.link == LinkKind::Wired,
                                label: f.device.label,
                                supported: f.device.supported && f.device.family != Family::He && access != Access::No,
                                ask: access == Access::Ask,
                                refused: access == Access::No,
                            }
                        })
                        .collect();
                    self.found = list;
                    self.say(Reply::Found(info));
                }
                Err(e) => self.say(Reply::Failed(e)),
            },
            Command::Connect(i) => self.connect(i),
            Command::Confirm(vid, pid) => {
                self.confirmed.insert((vid, pid));
                max_memory::save_confirmed(&self.confirmed);
                self.check_links();
            }
            Command::Apply(edit) => {
                // A keyboard effect replaces the app-drawn one.
                if self.play.take().is_some() {
                    self.say(Reply::Playing(false));
                }
                let Some(d) = self.device.as_mut() else { return };
                let (replies, ctx) = (&self.replies, &self.ctx);
                let result = d.apply(&edit, &mut |done| {
                    let _ = replies.send(Reply::Progress(done));
                    ctx.request_repaint();
                });
                self.written(result);
            }
            Command::Keys(job) => {
                if let Some(result) = self.device.as_mut().map(|d| d.keys(&job)) {
                    match result {
                        Ok(layers) => self.say(Reply::Keys(Ok(layers))),
                        Err(Fail::Lost(_)) => self.lost(),
                        Err(Fail::Other(m)) => self.say(Reply::Keys(Err(m))),
                    }
                }
            }
            Command::Reset => {
                if self.play.take().is_some() {
                    self.say(Reply::Playing(false));
                }
                if let Some(result) = self.device.as_mut().map(|d| d.reset()) {
                    self.written(result);
                }
            }
            Command::ReadBattery => self.read_battery(),
            Command::ClearHistory => {
                self.history.clear();
                battery::save(self.family, &self.history);
                self.say(Reply::HistoryCleared);
            }
            Command::Disconnect => {
                self.device = None;
                self.remember = None;
            }
            Command::Play(frames) => {
                if self.device.is_some() && !frames.is_empty() {
                    self.play = Some((frames, Instant::now()));
                    self.fails = 0;
                    self.say(Reply::Playing(true));
                }
            }
            Command::Stop => {
                self.play = None;
                self.say(Reply::Playing(false));
            }
        }
    }

    fn written(&mut self, result: Result<(bool, String), Fail>) {
        match result {
            Ok((ok, note)) => match self.device.as_ref().and_then(|d| d.view()) {
                Some(view) => self.say(Reply::Applied { view, ok, note }),
                None => self.say(Reply::Failed("The keyboard sent nothing usable.".to_owned())),
            },
            Err(Fail::Lost(_)) => self.lost(),
            Err(Fail::Other(m)) => self.say(Reply::Failed(m)),
        }
    }

    fn lost(&mut self) {
        self.device = None;
        self.play = None;
        self.say(Reply::Lost);
    }

    /// Opens, probes and reads a keyboard, and says what happened.
    fn connect(&mut self, i: usize) {
        self.play = None;
        let Some(f) = self.found.get(i) else {
            return self.say(Reply::Failed("Search again first.".to_owned()));
        };
        let (label, family) = (f.device.label, f.device.family);
        self.device = None;
        let opened = if family == Family::Max { MaxDevice::open(&self.confirmed).map(|d| Box::new(d) as Box<dyn Device>) } else { open_f75(f) };
        let mut d = match opened {
            Ok(d) => d,
            Err(e) => return self.say(Reply::Failed(e)),
        };
        match d.connect() {
            Ok(Probe::Ready) => {}
            Ok(Probe::Asleep) => return self.say(Reply::Asleep),
            Err(e) => return self.say(Reply::Failed(fail_text(e))),
        }
        let Some(view) = d.view() else {
            return self.say(Reply::Failed("The keyboard sent nothing usable.".to_owned()));
        };
        self.remember = Some((label, family));
        self.family = if family == Family::Max { "max" } else { "f75" };
        self.history = battery::load(self.family);
        self.charge = Charge::default();
        self.charging = false;
        let label = d.label().unwrap_or(label);
        self.device = Some(d);
        self.links_at = Instant::now();
        self.say(Reply::Connected { label, view, history: self.history.clone() });
        self.read_battery();
    }

    fn read_battery(&mut self) {
        let Some(d) = self.device.as_mut() else { return };
        self.read_at = Instant::now();
        let percent = match d.read_battery() {
            Ok(percent) => percent,
            Err(_) => return self.lost(),
        };
        let list = hid::scan().unwrap_or_default();
        if let Some(v) = percent {
            self.charge.note(v);
        }
        self.charging = d.charging(&list, self.charge.rising());
        let mut reading = None;
        if let Some(p) = percent {
            let r = Reading { t: win::now_ms(), p, c: self.charging };
            if battery::record(&mut self.history, r) {
                battery::save(self.family, &self.history);
                reading = Some(r);
            }
        }
        self.say(Reply::Battery { percent, charging: self.charging, reading });
    }

    /// Whether it is time to ask for the level again.
    fn due(&self) -> bool {
        let every = if win::idle_seconds() >= QUIET_AFTER {
            QUIET_POLL
        } else if self.charging {
            CHARGE_POLL
        } else {
            POLL
        };
        self.read_at.elapsed() >= every
    }

    fn check_links(&mut self) {
        self.links_at = Instant::now();
        let Some(d) = self.device.as_mut() else { return };
        let Ok(list) = hid::scan() else { return };
        match d.links(&list, &self.confirmed) {
            Links::Same => {}
            Links::Changed => {
                if let (Some(label), Some(view)) = (d.label(), d.view()) {
                    self.say(Reply::Link { label, view });
                }
                self.read_battery();
            }
            Links::Gone => self.lost(),
        }
    }

    fn tick(&mut self) {
        if self.play.is_some() {
            self.play_frame();
        } else if self.device.is_some() {
            if self.links_at.elapsed() >= LINKS {
                self.check_links();
            }
            if self.device.is_some() && self.due() {
                self.read_battery();
            }
        } else {
            self.reconnect();
        }
    }

    fn reconnect(&mut self) {
        let Some((label, family)) = self.remember else { return };
        let Ok(list) = keyboards(&self.confirmed) else { return };
        let at = list.iter().position(|f| {
            if family == Family::Max {
                f.device.family == Family::Max && access(f, &self.confirmed) == Access::Yes
            } else {
                f.device.label == label
            }
        });
        if let Some(i) = at {
            self.found = list;
            self.connect(i);
        }
    }

    fn play_frame(&mut self) {
        let (Some(d), Some((frames, start))) = (self.device.as_mut(), self.play.as_ref()) else { return };
        let total: u64 = frames.iter().map(|f| u64::from(f.0)).sum();
        let mut at = start.elapsed().as_millis() as u64 % total.max(1);
        let frame = frames.iter().find(|f| {
            let here = at < u64::from(f.0);
            at = at.saturating_sub(u64::from(f.0));
            here
        });
        match d.live(&frame.unwrap_or(&frames[0]).1) {
            Ok(()) => self.fails = 0,
            Err(e) => {
                self.fails += 1;
                if self.fails >= 4 {
                    self.play = None;
                    self.say(Reply::Playing(false));
                    match e {
                        Fail::Lost(_) => self.lost(),
                        Fail::Other(m) => self.say(Reply::Failed(m)),
                    }
                }
            }
        }
    }
}
