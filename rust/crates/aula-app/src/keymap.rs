//! Key assignment for the F75 family, as in the current app (keys.js and keyassign.js):
//! a layer is 512 bytes, four per key.

use aula_device::{CommError, Link};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub type Code = [u8; 4];
/// The normal and the Fn layer. The Fn layer is missing where the keyboard does not hand it over.
pub type Layers = [Option<Vec<u8>>; 2];

pub const MODS: [(&str, u8); 8] = [
    ("L Ctrl", 0x01), ("L Shift", 0x02), ("L Alt", 0x04), ("L Win", 0x08),
    ("R Ctrl", 0x10), ("R Shift", 0x20), ("R Alt", 0x40), ("R Win", 0x80),
];
pub const CATS: [&str; 8] = [
    "Letters", "Numbers", "Symbols", "Editing", "Navigation", "F1 to F24", "Keypad", "Media",
];
const MEDIA: [(u16, &str); 18] = [
    (0xcd, "Play/Pause"), (0xb5, "Next"), (0xb6, "Previous"), (0xb7, "Stop"), (0xe2, "Mute"),
    (0xe9, "Vol +"), (0xea, "Vol -"), (0x6f, "Br +"), (0x70, "Br -"), (0x183, "Media"),
    (0x18a, "Mail"), (0x192, "Calc"), (0x194, "PC"), (0x221, "Search"), (0x223, "Web"),
    (0x224, "Back"), (0x225, "Fwd"), (0x227, "Reload"),
];
const NAMED: [(u8, &str); 40] = [
    (0x28, "Enter"), (0x29, "Esc"), (0x2a, "Bksp"), (0x2b, "Tab"), (0x2c, "Space"), (0x2d, "-"),
    (0x2e, "="), (0x2f, "["), (0x30, "]"), (0x31, "\\"), (0x33, ";"), (0x34, "'"), (0x35, "`"),
    (0x36, ","), (0x37, "."), (0x38, "/"), (0x39, "Caps"), (0x46, "PrtSc"), (0x47, "ScrLk"),
    (0x48, "Pause"), (0x49, "Ins"), (0x4a, "Home"), (0x4b, "PgUp"), (0x4c, "Del"), (0x4d, "End"),
    (0x4e, "PgDn"), (0x4f, "Right"), (0x50, "Left"), (0x51, "Down"), (0x52, "Up"),
    (0x53, "NumLk"), (0x54, "Num /"), (0x55, "Num *"), (0x56, "Num -"), (0x57, "Num +"),
    (0x58, "Num Ent"), (0x62, "Num 0"), (0x63, "Num ."), (0x64, "ISO \\"), (0x65, "Menu"),
];

fn name(usage: u8) -> Option<String> {
    Some(match usage {
        0x04..=0x1d => char::from(b'A' + usage - 0x04).to_string(),
        0x1e..=0x26 => (usage - 0x1d).to_string(),
        0x27 => "0".to_owned(),
        0x3a..=0x45 => format!("F{}", usage - 0x39),
        0x59..=0x61 => format!("Num {}", usage - 0x58),
        0x68..=0x73 => format!("F{}", usage - 0x68 + 13),
        _ => NAMED.iter().find(|n| n.0 == usage)?.1.to_owned(),
    })
}

/// The buttons of one category, with the code each one writes.
pub fn choices(cat: usize) -> Vec<(String, Code)> {
    let usages: Vec<u8> = match cat {
        0 => (0x04..=0x1d).collect(),
        1 => (0x1e..=0x27).collect(),
        2 => (0x2d..=0x31).chain(0x33..=0x38).collect(),
        3 => vec![0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x39, 0x49, 0x4c, 0x65],
        4 => vec![0x4a, 0x4d, 0x4b, 0x4e, 0x52, 0x51, 0x50, 0x4f, 0x46, 0x47, 0x48],
        5 => (0x3a..=0x45).chain(0x68..=0x73).collect(),
        6 => (0x53..=0x63).collect(),
        _ => {
            return MEDIA
                .iter()
                .map(|&(u, n)| (n.to_owned(), [2, 0, (u >> 8) as u8, u as u8]))
                .collect();
        }
    };
    usages
        .into_iter()
        .filter_map(|u| Some((name(u)?, [0, 0, 0, u])))
        .collect()
}

pub fn mod_names(mods: u8) -> String {
    let on: Vec<&str> = MODS.iter().filter(|m| mods & m.1 != 0).map(|m| m.0).collect();
    on.join(" + ")
}

fn known(c: Code) -> Option<String> {
    match c {
        [0, 0, 0, 0] => Some("Not set".to_owned()),
        [0, m, 0, 0] => Some(mod_names(m)),
        [0, 0, 0, u] => name(u),
        [0, m, 0, u] => Some(format!("{} + {}", mod_names(m), name(u)?)),
        [2, 0, h, l] => {
            let u = u16::from_be_bytes([h, l]);
            MEDIA.iter().find(|x| x.0 == u).map(|x| x.1.to_owned())
        }
        [3, _, _, i] => Some(format!("Macro {}", u16::from(i) + 1)),
        [0x0d, 0, 0, 0] => Some("Fn".to_owned()),
        _ => None,
    }
}

pub fn label(c: Code) -> String {
    known(c).unwrap_or_else(|| "Special key".to_owned())
}

/// Fn and codes the app does not understand are never written over.
pub fn protected(c: Code) -> bool {
    c[0] == 0x0d || known(c).is_none()
}

pub fn code_at(layer: &[u8], led: u8) -> Code {
    let i = usize::from(led) * 4;
    layer
        .get(i..i + 4)
        .and_then(|s| Code::try_from(s).ok())
        .unwrap_or_default()
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub leds: &'static [u8],
    pub esc: u8,
    pub fnk: u8,
}

/// One trip to the keyboard: read the layers, and first write `edits` if there are any.
pub struct Job {
    pub layout: Layout,
    pub layer: u8,
    pub edits: Vec<(u8, Code)>,
}

fn failed(message: &str) -> CommError {
    CommError::Failed(message.to_owned())
}

fn read(link: &mut impl Link, layer: u8, layout: Layout) -> Result<Vec<u8>, CommError> {
    let mut b = link.read_layer(layer)?;
    let need = layout.leds.iter().map(|&l| usize::from(l) + 1).max().unwrap_or(0) * 4;
    if b.len() < need {
        return Err(failed("The keyboard did not send its whole key table."));
    }
    b.truncate(512);
    Ok(b)
}

fn looks_like_base(b: &[u8], l: Layout) -> bool {
    let placed = code_at(b, l.esc) == [0, 0, 0, 0x29] || code_at(b, l.fnk)[0] == 0x0d;
    let understood = l.leds.iter().filter(|&&led| known(code_at(b, led)).is_some());
    placed && (b.len() >= 512 || understood.count() * 10 >= l.leds.len() * 9)
}

pub fn run(link: &mut impl Link, job: &Job) -> Result<Layers, CommError> {
    let l = job.layout;
    let base = read(link, 0, l)?;
    if !looks_like_base(&base, l) {
        return Err(failed(
            "The key table does not match this layout, so nothing was written. Check the model.",
        ));
    }
    // An Fn layer equal to the normal one means the keyboard cannot tell them apart.
    let second = read(link, 1, l).ok().filter(|f| *f != base);
    let mut layers = [Some(base), second];
    if job.edits.is_empty() {
        return Ok(layers);
    }
    let at = usize::from(job.layer.min(1));
    let Some(mut next) = layers[at].clone() else {
        return Err(failed("That layer is not available on this keyboard."));
    };
    for &(led, code) in &job.edits {
        if led == l.fnk || protected(code_at(&next, led)) {
            return Err(failed("The Fn key and special keys cannot be changed."));
        }
        let i = usize::from(led) * 4;
        next.get_mut(i..i + 4)
            .ok_or_else(|| failed("That key is outside the layer."))?
            .copy_from_slice(&code);
    }
    if let Err(e) = link.write_layer(job.layer, &next)
        && read(link, job.layer, l).ok().as_ref() != Some(&next)
    {
        return Err(e);
    }
    link.commit()?;
    let mut back = Vec::new();
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(200));
        back = read(link, job.layer, l)?;
        if job.edits.iter().all(|&(led, c)| code_at(&back, led) == c) {
            break;
        }
    }
    layers[at] = Some(back);
    Ok(layers)
}

/// The layers as first seen, kept for "Restore".
fn original_file(board: usize, layer: usize) -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    let name = format!("keys-original-{board}-{layer}.bin");
    Some(PathBuf::from(base).join("Aula Control Rust").join(name))
}

#[derive(Default)]
pub struct State {
    pub board: usize,
    pub layers: Option<Layers>,
    pub original: Layers,
    /// Changes not yet written: (layer, LED) to code.
    pub staged: BTreeMap<(u8, u8), Code>,
    pub picked: Option<usize>,
    pub mods: u8,
    pub asked: bool,
    pub busy: bool,
    pub note: String,
}

impl State {
    pub fn current(&self, layer: u8, led: u8) -> Option<Code> {
        let b = self.layers.as_ref()?.get(usize::from(layer))?.as_ref()?;
        Some(code_at(b, led))
    }

    pub fn original(&self, layer: u8, led: u8) -> Option<Code> {
        let b = self.original.get(usize::from(layer))?.as_ref()?;
        Some(code_at(b, led))
    }

    pub fn stage(&mut self, layer: u8, led: u8, code: Code) {
        if self.current(layer, led) == Some(code) {
            self.staged.remove(&(layer, led));
        } else {
            self.staged.insert((layer, led), code);
        }
    }

    /// What to print on a cap that no longer does its usual job.
    pub fn cap(&self, layer: u8, led: u8) -> Option<String> {
        let code = self.staged.get(&(layer, led)).copied().or_else(|| {
            let now = self.current(layer, led)?;
            (Some(now) != self.original(layer, led)).then_some(now)
        })?;
        Some(label(code))
    }

    pub fn received(&mut self, reply: Result<Layers, String>) {
        self.busy = false;
        let layers = match reply {
            Ok(layers) => layers,
            Err(message) => {
                self.note = message;
                return;
            }
        };
        for (i, layer) in layers.iter().enumerate() {
            let (Some(now), None) = (layer, &self.original[i]) else {
                continue;
            };
            let file = original_file(self.board, i);
            let saved = file.as_ref().and_then(|f| std::fs::read(f).ok());
            let saved = saved.filter(|b| b.len() == now.len());
            if saved.is_none()
                && let Some(f) = file
            {
                if let Some(dir) = f.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(f, now);
            }
            self.original[i] = Some(saved.unwrap_or_else(|| now.clone()));
        }
        self.layers = Some(layers);
        let landed: Vec<_> = self
            .staged
            .iter()
            .filter(|&(&(layer, led), &c)| self.current(layer, led) == Some(c))
            .map(|(&k, _)| k)
            .collect();
        for k in &landed {
            self.staged.remove(k);
        }
        self.note.clear();
    }
}
