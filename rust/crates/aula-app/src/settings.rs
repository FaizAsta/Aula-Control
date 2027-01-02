//! The app's own files in `%APPDATA%\Aula Control Rust\`. `settings.txt` and the others
//! are one `key=value` per line. Separate from the current app's settings.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

const SETTINGS: &str = "settings.txt";

/// Where the app keeps its files (`None` without `%APPDATA%`).
pub fn path(name: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    // Linux: $XDG_CONFIG_HOME, or else ~/.config.
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("Aula Control Rust").join(name))
}

pub fn read_text(name: &str) -> String {
    path(name).and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default()
}

pub fn write_text(name: &str, text: &str) -> io::Result<()> {
    let Some(path) = path(name) else { return Ok(()) };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, text)
}

pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect()
}

pub fn text(map: &BTreeMap<String, String>) -> String {
    map.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
}

pub fn load() -> BTreeMap<String, String> {
    parse(&read_text(SETTINGS))
}

pub fn save(map: &BTreeMap<String, String>) -> io::Result<()> {
    write_text(SETTINGS, &text(map))
}
