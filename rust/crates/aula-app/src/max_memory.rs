//! What the app last sent to the F75 Max (the counterpart of `aula.max.v1` in the
//! current app). The keyboard cannot be asked, so this is the only record of it.

use crate::settings;
use aula_protocol::max::{Lighting, Settings};
use std::collections::{BTreeMap, BTreeSet};

const FILE: &str = "f75max.txt";
const CONFIRMED: &str = "f75max-confirmed.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// The effect last sent, with its values.
    pub lighting: Lighting,
    /// What every other effect was left with.
    pub own: BTreeMap<u8, Lighting>,
    pub settings: Settings,
    /// Painted keys: light number to colour.
    pub keys: BTreeMap<u8, [u8; 3]>,
    /// The keyboard shows the painted keys rather than an effect.
    pub per_key: bool,
}

/// An effect's own colour, brightness, speed and direction: as it was last left, else
/// the defaults.
pub fn own_of(lighting: &Lighting, own: &BTreeMap<u8, Lighting>, mode: u8) -> Lighting {
    if mode == lighting.mode {
        *lighting
    } else {
        own.get(&mode).copied().unwrap_or(Lighting { mode, ..Lighting::default() })
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn unhex(text: &str) -> Option<[u8; 3]> {
    let v = u32::from_str_radix(text, 16).ok().filter(|_| text.len() == 6)?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn numbers(text: &str) -> Vec<u8> {
    text.split(',').filter_map(|v| v.parse().ok()).collect()
}

fn write_lighting(l: &Lighting) -> String {
    let [r, g, b] = l.rgb;
    format!("{},{r},{g},{b},{},{},{},{}", l.mode, u8::from(l.colorful), l.brightness, l.speed, l.direction)
}

fn read_lighting(text: &str) -> Option<Lighting> {
    match numbers(text)[..] {
        [mode, r, g, b, colorful, brightness, speed, direction] => Some(Lighting {
            mode: mode.min(19),
            rgb: [r, g, b],
            colorful: colorful == 1,
            brightness: brightness.clamp(1, 5),
            speed: speed.clamp(1, 5),
            direction: direction.min(3),
        }),
        _ => None,
    }
}

impl Memory {
    pub fn load() -> Self {
        Self::from_text(&settings::read_text(FILE))
    }

    pub fn save(&self) {
        let _ = settings::write_text(FILE, &self.to_text());
    }

    /// Remembers `l` as sent, keeping what the previous effect had.
    pub fn put(&mut self, l: Lighting) {
        if l.mode != self.lighting.mode {
            self.own.insert(self.lighting.mode, self.lighting);
        }
        self.own.remove(&l.mode);
        self.lighting = l;
        self.per_key = false;
    }

    /// Back to the defaults. Over the dongle (`everything` false) the painted keys and
    /// key locks were not written, so they stay remembered.
    pub fn reset(&mut self, everything: bool) {
        let old = self.settings;
        self.lighting = Lighting::default();
        self.own.clear();
        self.per_key = false;
        self.settings = Settings::default();
        if everything {
            self.keys.clear();
        } else {
            self.settings.win_lock = old.win_lock;
            self.settings.alt_f4_lock = old.alt_f4_lock;
            self.settings.alt_tab_lock = old.alt_tab_lock;
        }
    }

    fn to_text(&self) -> String {
        let s = self.settings;
        let mut map = BTreeMap::new();
        map.insert("lighting".to_owned(), write_lighting(&self.lighting));
        for (mode, l) in &self.own {
            map.insert(format!("own.{mode}"), write_lighting(l));
        }
        let flags = [s.win_lock, s.alt_f4_lock, s.alt_tab_lock, s.fn_switch].map(u8::from);
        map.insert("settings".to_owned(), format!("{},{},{},{},{},{}", s.response, s.sleep, flags[0], flags[1], flags[2], flags[3]));
        let keys: Vec<String> = self.keys.iter().map(|(led, c)| format!("{led}:{}", hex(*c))).collect();
        map.insert("keys".to_owned(), keys.join(";"));
        map.insert("perkey".to_owned(), u8::from(self.per_key).to_string());
        settings::text(&map)
    }

    fn from_text(text: &str) -> Self {
        let map = settings::parse(text);
        let mut m = Self::default();
        if let Some(l) = map.get("lighting").and_then(|v| read_lighting(v)) {
            m.lighting = l;
        }
        for (key, value) in &map {
            if let (Some(mode), Some(l)) = (key.strip_prefix("own.").and_then(|v| v.parse::<u8>().ok()), read_lighting(value)) {
                m.own.insert(mode, l);
            }
        }
        if let Some([response, sleep, win, f4, tab, fun]) = map.get("settings").map(|v| numbers(v)).and_then(|v| <[u8; 6]>::try_from(v).ok()) {
            m.settings = Settings { response: response.clamp(1, 5), sleep: sleep.min(3), win_lock: win == 1, alt_f4_lock: f4 == 1, alt_tab_lock: tab == 1, fn_switch: fun == 1 };
        }
        for item in map.get("keys").map_or("", String::as_str).split(';') {
            if let Some((led, colour)) = item.split_once(':')
                && let (Ok(led @ 1..=125), Some(c)) = (led.parse::<u8>(), unhex(colour))
            {
                m.keys.insert(led, c);
            }
        }
        m.per_key = map.get("perkey").is_some_and(|v| v == "1");
        m
    }
}

/// The USB ids the person said are an F75 Max although the name does not say so.
pub fn load_confirmed() -> BTreeSet<(u16, u16)> {
    settings::read_text(CONFIRMED)
        .lines()
        .filter_map(|l| {
            let (vid, pid) = l.trim().split_once(':')?;
            Some((u16::from_str_radix(vid, 16).ok()?, u16::from_str_radix(pid, 16).ok()?))
        })
        .collect()
}

pub fn save_confirmed(ids: &BTreeSet<(u16, u16)>) {
    let text: String = ids.iter().map(|(vid, pid)| format!("{vid:04x}:{pid:04x}\n")).collect();
    let _ = settings::write_text(CONFIRMED, &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_remembered_comes_back() {
        let mut m = Memory::default();
        m.put(Lighting { mode: 1, rgb: [1, 2, 3], colorful: false, brightness: 2, speed: 5, direction: 3 });
        m.settings.win_lock = true;
        m.keys.insert(121, [255, 0, 16]);
        m.per_key = true;
        assert_eq!(Memory::from_text(&m.to_text()), m);
        assert_eq!(Memory::from_text("nonsense"), Memory::default());
    }

    #[test]
    fn every_effect_keeps_its_own_values() {
        let mut m = Memory::default();
        let wave = m.lighting;
        let red = Lighting { mode: 1, rgb: [255, 0, 0], ..wave };
        m.put(red);
        assert_eq!(own_of(&m.lighting, &m.own, wave.mode), wave);
        m.put(wave);
        assert_eq!(own_of(&m.lighting, &m.own, 1), red);
        assert_eq!(own_of(&m.lighting, &m.own, 7), Lighting { mode: 7, ..Lighting::default() });
    }
}
