//! The keyboard worker: a thread that scans for keyboards, connects and writes, so the
//! window never waits on USB. The window sends `Command`s and reads `Reply`s.

use eframe::egui;
use aula_device::hid::{self, Found, HidFeatureIo, HidPacketIo};
use aula_device::{Blocks, CommError, Engine, FeatureTransport, Link, Probe, Transport};
use aula_protocol::devices::{Family, LinkKind};
use aula_protocol::f75 as p;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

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
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.mode.is_none() && self.brightness.is_none() && self.speed.is_none() && self.color_index.is_none() && self.palette.is_none() && self.sleep.is_none()
    }
}

pub struct FoundInfo {
    pub label: &'static str,
    pub supported: bool,
}

pub enum Command {
    Scan,
    Connect(usize),
    Apply(Edit),
    Disconnect,
    /// Loop these (milliseconds, colour per key) frames on the keyboard.
    Play(Vec<(u32, Vec<[u8; 3]>)>),
    Stop,
}

pub enum Reply {
    Found(Vec<FoundInfo>),
    Connected { label: &'static str, view: LedView, battery: Option<u8> },
    Asleep,
    /// How much of the change has gone out, from 0 to 1.
    Progress(f32),
    Applied { view: LedView, ok: bool, note: String },
    Failed(String),
    Battery(Option<u8>),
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
        thread::spawn(move || worker(cmds, replies, ctx));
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
    LedView {
        mode: p::get_mode(&c.led),
        brightness: p::get_brightness(&c.led, e),
        speed: p::get_speed(&c.led, e),
        color_index: p::get_color_index(&c.led, e),
        palette,
        sleep: p::get_sleep_value(&c.led),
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

enum Poll {
    Battery(Option<u8>),
    Lost,
    Quiet,
}

trait Device: Send {
    fn connect(&mut self) -> Result<Probe, Fail>;
    fn view(&self) -> Option<LedView>;
    fn battery(&self) -> Option<u8>;
    fn apply(&mut self, edit: &Edit, progress: &mut dyn FnMut(f32)) -> Result<(bool, String), Fail>;
    fn poll(&mut self) -> Poll;
    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<(), Fail>;
}

impl<L: Link + Send> Device for Engine<L> {
    fn connect(&mut self) -> Result<Probe, Fail> {
        Ok(Engine::connect(self)?)
    }

    fn view(&self) -> Option<LedView> {
        self.cur.as_ref().map(|c| view_of(c, self.effect()))
    }

    fn battery(&self) -> Option<u8> {
        self.battery
    }

    fn apply(&mut self, edit: &Edit, progress: &mut dyn FnMut(f32)) -> Result<(bool, String), Fail> {
        if let Some(mode) = edit.mode {
            if !self.set_effect(mode) {
                return Err(Fail::Other("The app does not know that effect.".to_owned()));
            }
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

    fn live(&mut self, rgb: &[[u8; 3]]) -> Result<(), Fail> {
        Ok(self.link.live(rgb)?)
    }

    fn poll(&mut self) -> Poll {
        if self.link.wired() {
            return Poll::Quiet;
        }
        match self.link.read(p::cmd::GET_STATUS, 2, None) {
            Ok(d) => Poll::Battery(p::parse_battery(&d)),
            Err(CommError::Io(_)) => Poll::Lost,
            Err(CommError::Failed(_)) => Poll::Quiet,
        }
    }
}

fn open_device(f: &Found) -> Result<Box<dyn Device>, String> {
    match f.device.link {
        LinkKind::Dongle => HidPacketIo::open(f).map(|io| Box::new(Engine::new(Transport::new(io))) as Box<dyn Device>),
        LinkKind::Wired => HidFeatureIo::open(f).map(|io| Box::new(Engine::new(FeatureTransport::new(io))) as Box<dyn Device>),
    }
}

fn fail_text(f: Fail) -> String {
    match f {
        Fail::Lost(m) | Fail::Other(m) => m,
    }
}

fn worker(cmds: Receiver<Command>, replies: Sender<Reply>, ctx: egui::Context) {
    let mut found: Vec<Found> = Vec::new();
    let mut device: Option<Box<dyn Device>> = None;
    // The keyboard to bring back by itself if it goes away.
    let mut remember: Option<&'static str> = None;
    let say = |r: Reply| {
        let _ = replies.send(r);
        ctx.request_repaint();
    };
    // Opens, probes and reads a keyboard; says what happened and returns it when it is ready.
    let connect = |f: &Found| -> Option<Box<dyn Device>> {
        let label = f.device.label;
        match open_device(f) {
            Ok(mut d) => match d.connect() {
                Ok(Probe::Ready) => match d.view() {
                    Some(view) => {
                        say(Reply::Connected { label, view, battery: d.battery() });
                        Some(d)
                    }
                    None => {
                        say(Reply::Failed("The keyboard sent nothing usable.".to_owned()));
                        None
                    }
                },
                Ok(Probe::Asleep) => {
                    say(Reply::Asleep);
                    None
                }
                Err(e) => {
                    say(Reply::Failed(fail_text(e)));
                    None
                }
            },
            Err(e) => {
                say(Reply::Failed(e));
                None
            }
        }
    };
    let mut play: Option<(Vec<(u32, Vec<[u8; 3]>)>, Instant)> = None;
    let mut fails = 0;
    loop {
        if device.is_none() {
            play = None;
        }
        let wait = if play.is_some() { Duration::from_millis(33) } else if device.is_some() { Duration::from_secs(15) } else { Duration::from_secs(3) };
        match cmds.recv_timeout(wait) {
            Ok(Command::Scan) => match hid::scan() {
                Ok(list) => {
                    let info = list
                        .iter()
                        .map(|f| FoundInfo { label: f.device.label, supported: f.device.supported && f.device.family == Family::F75 })
                        .collect();
                    found = list;
                    say(Reply::Found(info));
                }
                Err(e) => say(Reply::Failed(e)),
            },
            Ok(Command::Connect(i)) => match found.get(i) {
                Some(f) => {
                    let label = f.device.label;
                    play = None;
                    device = connect(f);
                    if device.is_some() {
                        remember = Some(label);
                    }
                }
                None => say(Reply::Failed("Search again first.".to_owned())),
            },
            Ok(Command::Play(frames)) => {
                if device.is_some() && !frames.is_empty() {
                    play = Some((frames, Instant::now()));
                    fails = 0;
                    say(Reply::Playing(true));
                }
            }
            Ok(Command::Stop) => {
                play = None;
                say(Reply::Playing(false));
            }
            Ok(Command::Apply(edit)) => {
                // A keyboard effect replaces the app-drawn one.
                if play.take().is_some() {
                    say(Reply::Playing(false));
                }
                if let Some(d) = device.as_mut() {
                    match d.apply(&edit, &mut |done| say(Reply::Progress(done))) {
                        Ok((ok, note)) => match d.view() {
                            Some(view) => say(Reply::Applied { view, ok, note }),
                            None => say(Reply::Failed("The keyboard sent nothing usable.".to_owned())),
                        },
                        Err(Fail::Lost(_)) => {
                            device = None;
                            say(Reply::Lost);
                        }
                        Err(Fail::Other(m)) => say(Reply::Failed(m)),
                    }
                }
            }
            Ok(Command::Disconnect) => {
                device = None;
                remember = None;
            }
            Err(RecvTimeoutError::Timeout) => {
                if let (Some(d), Some((frames, start))) = (device.as_mut(), play.as_ref()) {
                    let total: u64 = frames.iter().map(|f| u64::from(f.0)).sum();
                    let mut at = start.elapsed().as_millis() as u64 % total.max(1);
                    let frame = frames.iter().find(|f| {
                        let here = at < u64::from(f.0);
                        at = at.saturating_sub(u64::from(f.0));
                        here
                    });
                    match d.live(&frame.unwrap_or(&frames[0]).1) {
                        Ok(()) => fails = 0,
                        Err(e) => {
                            fails += 1;
                            if fails >= 4 {
                                play = None;
                                say(Reply::Playing(false));
                                match e {
                                    Fail::Lost(_) => {
                                        device = None;
                                        say(Reply::Lost);
                                    }
                                    Fail::Other(m) => say(Reply::Failed(m)),
                                }
                            }
                        }
                    }
                } else if let Some(d) = device.as_mut() {
                    match d.poll() {
                        Poll::Battery(b) => say(Reply::Battery(b)),
                        Poll::Lost => {
                            device = None;
                            say(Reply::Lost);
                        }
                        Poll::Quiet => {}
                    }
                } else if let Some(label) = remember {
                    if let Ok(list) = hid::scan() {
                        if let Some(i) = list.iter().position(|f| f.device.label == label) {
                            device = connect(&list[i]);
                            found = list;
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}
