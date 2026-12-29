//! The app's own settings file: `%APPDATA%\\Aula Control Rust\\settings.txt`, one
//! `key=value` per line. Separate from the current app's settings.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

fn file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("Aula Control Rust").join("settings.txt"))
}

pub fn load() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(path) = file() else { return map };
    let Ok(text) = fs::read_to_string(path) else { return map };
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    map
}

pub fn save(map: &BTreeMap<String, String>) -> io::Result<()> {
    let Some(path) = file() else { return Ok(()) };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut text = String::new();
    for (k, v) in map {
        text.push_str(&format!("{k}={v}\n"));
    }
    fs::write(path, text)
}
