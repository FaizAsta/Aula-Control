//! Updates and "What's new", as in the current app (updater.js). Downloads use ureq
//! (with Windows' own TLS and certificates) and checksums use sha2.

use crate::motion;
use eframe::egui::{self, vec2};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::iter::Peekable;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const API: &str = "https://api.github.com/repos/FaizAsta/Aula-Control/releases";
const PAGE: &str = "https://github.com/FaizAsta/Aula-Control/releases";
const FILES: &str = "https://github.com/FaizAsta/Aula-Control/releases/download/";
/// The release file this app updates itself from on Linux.
const LINUX_FILE: &str = "Aula-Control-Rust-Linux-x86_64";
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

// ---- versions: beta.2 is newer than beta.1, and the final release is newer than its betas
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Num(u32),
    Word(String),
}
type Version = ([u32; 3], bool, Vec<Part>);

fn parse(s: &str) -> Option<Version> {
    let s = s.trim().trim_start_matches('v').split('+').next()?;
    let cut = s.find(['-', '_', ' ']).unwrap_or(s.len());
    let mut n = s[..cut].split('.').map(|p| p.parse::<u32>().ok());
    let nums = [n.next()??, n.next()??, n.next()??];
    let mut pre = Vec::new();
    let mut word = String::new();
    for c in s[cut..].chars().chain(['.']) {
        let sep = matches!(c, '.' | '-' | '_' | ' ');
        let turn = c.is_ascii_digit() && word.ends_with(|w: char| w.is_ascii_alphabetic());
        if (sep || turn) && !word.is_empty() {
            pre.push(word.parse().map_or_else(|_| Part::Word(word.to_lowercase()), Part::Num));
            word.clear();
        }
        if !sep {
            word.push(c);
        }
    }
    Some((nums, pre.is_empty(), pre))
}

/// The version as the release tags write it: 1.6.3 or 1.6.3-beta.2.
fn tidy(v: &Version) -> String {
    let mut s = format!("{}.{}.{}", v.0[0], v.0[1], v.0[2]);
    for (i, part) in v.2.iter().enumerate() {
        s.push(if i == 0 { '-' } else { '.' });
        match part {
            Part::Num(n) => s += &n.to_string(),
            Part::Word(w) => s += w,
        }
    }
    s
}

// ---- just enough JSON for GitHub's replies
enum Json {
    Other,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}
static NOTHING: Json = Json::Other;
type Chars<'a> = Peekable<std::str::Chars<'a>>;

impl Json {
    fn get(&self, key: &str) -> &Json {
        match self {
            Json::Obj(o) => o.iter().find(|(k, _)| k == key).map_or(&NOTHING, |(_, v)| v),
            _ => &NOTHING,
        }
    }
    fn str(&self) -> &str {
        if let Json::Str(s) = self { s } else { "" }
    }
    fn yes(&self) -> bool {
        matches!(self, Json::Bool(true))
    }
}

fn space(c: &mut Chars) {
    while c.next_if(|x| x.is_whitespace()).is_some() {}
}

fn string(c: &mut Chars) -> Option<String> {
    let mut units: Vec<u16> = Vec::new();
    loop {
        let ch = match c.next()? {
            '"' => return Some(String::from_utf16_lossy(&units)),
            '\\' => match c.next()? {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'u' => {
                    let mut n = 0;
                    for _ in 0..4 {
                        n = n * 16 + c.next()?.to_digit(16)?;
                    }
                    units.push(n as u16);
                    continue;
                }
                other => other,
            },
            other => other,
        };
        units.extend_from_slice(ch.encode_utf16(&mut [0; 2]));
    }
}

fn value(c: &mut Chars) -> Option<Json> {
    space(c);
    Some(match c.next()? {
        '"' => Json::Str(string(c)?),
        '[' => {
            let mut list = Vec::new();
            loop {
                space(c);
                if c.next_if_eq(&']').is_some() {
                    break Json::Arr(list);
                }
                list.push(value(c)?);
                space(c);
                c.next_if_eq(&',');
            }
        }
        '{' => {
            let mut fields = Vec::new();
            loop {
                space(c);
                match c.next()? {
                    '}' => break Json::Obj(fields),
                    ',' => {}
                    '"' => {
                        let key = string(c)?;
                        space(c);
                        c.next_if_eq(&':')?;
                        fields.push((key, value(c)?));
                    }
                    _ => return None,
                }
            }
        }
        first => {
            let mut word = String::from(first);
            while let Some(ch) = c.next_if(|x| x.is_ascii_alphanumeric() || "+-.".contains(*x)) {
                word.push(ch);
            }
            match word.as_str() {
                "true" => Json::Bool(true),
                "false" => Json::Bool(false),
                "null" => Json::Other,
                n => Json::Num(n.parse().ok()?),
            }
        }
    })
}

// ---- network and files
#[derive(Clone)]
struct Release {
    version: String,
    notes: String,
    url: String,
    size: u64,
    sha: String,
}

/// HTTPS only, redirects followed, proxy taken from the usual environment variables.
fn agent(status_is_error: bool, limit: Option<Duration>) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .http_status_as_error(status_is_error)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_global(limit)
        .user_agent("aula-control-updater")
        .build()
        .new_agent()
}

/// The HTTP status and the reply.
fn fetch(url: &str) -> Option<(u16, Json)> {
    let mut reply = agent(false, Some(Duration::from_secs(15))).get(url).call().ok()?;
    let code = reply.status().as_u16();
    let body = reply.body_mut().read_to_string().ok()?;
    let json = value(&mut body.chars().peekable()).unwrap_or(Json::Other);
    Some((code, json))
}

fn notes_of(release: &Json) -> String {
    release.get("body").str().chars().take(6000).collect()
}

fn check_now(beta: bool) -> Result<Option<Release>, &'static str> {
    let current = parse(crate::VERSION).ok_or("This is a development build.")?;
    let url = if beta {
        format!("{API}?per_page=30")
    } else {
        format!("{API}/latest")
    };
    let (code, body) = fetch(&url).ok_or("Could not reach GitHub. Check your internet connection.")?;
    match code {
        200 => {}
        403 | 429 => return Err("GitHub is limiting requests right now. Try again later."),
        404 => return Err("No release has been published on GitHub yet."),
        _ => return Err("GitHub answered with an error."),
    }
    let list = match &body {
        Json::Arr(a) => a.as_slice(),
        one => std::slice::from_ref(one),
    };
    let best = list
        .iter()
        .filter_map(|r| {
            let v = parse(r.get("tag_name").str())?;
            let pre = r.get("prerelease").yes() || !v.1;
            let wanted = !r.get("draft").yes() && (beta || !pre) && v > current;
            wanted.then_some((v, r))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    Ok(best.map(|(v, r)| {
        let mut found = Release {
            version: tidy(&v),
            notes: notes_of(r),
            url: String::new(),
            size: 0,
            sha: String::new(),
        };
        if let Json::Arr(assets) = r.get("assets") {
            let rust = assets.iter().find(|a| {
                let name = a.get("name").str();
                name.starts_with("Aula-Control-Rust")
                    && if cfg!(windows) { name.ends_with(".exe") } else { name == LINUX_FILE }
                    && a.get("browser_download_url").str().starts_with(FILES)
            });
            if let Some(a) = rust {
                found.url = a.get("browser_download_url").str().to_owned();
                if let Json::Num(n) = a.get("size") {
                    found.size = *n as u64;
                }
                let digest = a.get("digest").str();
                found.sha = digest.strip_prefix("sha256:").unwrap_or("").to_lowercase();
            }
        }
        found
    }))
}

/// Downloads next to the running exe and checks the size and checksum.
fn download(r: &Release, progress: impl Fn(f32)) -> Option<()> {
    let new = std::env::current_exe().ok()?.with_extension("new");
    // No limit on the whole download: a slow line may need minutes.
    let done = agent(true, None)
        .get(&r.url)
        .call()
        .ok()
        .and_then(|reply| save(reply.into_body().into_reader(), &new, r.size, &r.sha, progress));
    if done.is_none() {
        let _ = fs::remove_file(&new);
    }
    // A downloaded file is not runnable on Linux until it is marked so.
    #[cfg(unix)]
    if done.is_some() {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).ok()?;
    }
    done
}

/// Writes `from` to `path`. Succeeds only if the size and the SHA-256 match (when known).
fn save(mut from: impl Read, path: &Path, size: u64, sha: &str, progress: impl Fn(f32)) -> Option<()> {
    let mut file = fs::File::create(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    let mut got = 0u64;
    let mut told = Instant::now();
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        file.write_all(&buf[..n]).ok()?;
        hasher.update(&buf[..n]);
        got += n as u64;
        if told.elapsed() >= Duration::from_millis(200) {
            told = Instant::now();
            progress(got as f32 / size.max(1) as f32);
        }
    }
    let hex: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let matches = (size == 0 || got == size) && (sha.is_empty() || hex.eq_ignore_ascii_case(sha));
    matches.then_some(())
}

/// A running exe can be renamed but not overwritten: move it aside, put the new one in, start it.
fn install() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let (old, new) = (exe.with_extension("old"), exe.with_extension("new"));
    let _ = fs::remove_file(&old);
    fs::rename(&exe, &old)?;
    if let Err(e) = fs::rename(&new, &exe) {
        fs::rename(&old, &exe)?;
        return Err(e);
    }
    Command::new(&exe).spawn()?;
    Ok(())
}

fn data_file(name: &str) -> Option<PathBuf> {
    crate::settings::path(name)
}

/// Remembers the version that has run, so "What's new" shows once per update.
fn record() {
    if let Some(path) = data_file("lastver.txt") {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(path, crate::VERSION);
    }
}

// ---- state and window
enum Msg {
    Checked(Result<Option<Release>, &'static str>, bool),
    News(Option<String>),
    Progress(f32),
    Downloaded(bool),
}

pub struct Updater {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// Shown under "Software update" in Settings.
    pub status: String,
    offer: Option<Release>,
    show: bool,
    later: String,
    progress: Option<f32>,
    failed: &'static str,
    news: Option<String>,
    want_news: bool,
    next: Instant,
}

impl Updater {
    /// Call before the settings are first saved: an existing settings file means this is an update.
    pub fn new() -> Self {
        if let Ok(exe) = std::env::current_exe() {
            let _ = fs::remove_file(exe.with_extension("old"));
            let _ = fs::remove_file(exe.with_extension("new"));
        }
        let last = data_file("lastver.txt").and_then(|p| fs::read_to_string(p).ok());
        let used = data_file("settings.txt").is_some_and(|p| p.exists());
        let want_news = parse(crate::VERSION).is_some_and(|now| match last {
            Some(last) => parse(&last).is_some_and(|l| now > l),
            None => used,
        });
        if !want_news {
            record();
        }
        let (tx, rx) = channel();
        Self {
            tx,
            rx,
            status: String::new(),
            offer: None,
            show: false,
            later: String::new(),
            progress: None,
            failed: "",
            news: None,
            want_news,
            next: Instant::now() + Duration::from_secs(4),
        }
    }

    fn spawn(
        &self,
        ctx: &egui::Context,
        job: impl FnOnce(&Sender<Msg>, &egui::Context) -> Msg + Send + 'static,
    ) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let done = job(&tx, &ctx);
            let _ = tx.send(done);
            ctx.request_repaint();
        });
    }

    /// `asked` is true for the Settings button, which shows the window even after "Later".
    pub fn check(&mut self, ctx: &egui::Context, beta: bool, asked: bool) {
        self.status = "Checking\u{2026}".to_owned();
        self.spawn(ctx, move |_, _| Msg::Checked(check_now(beta), asked));
    }

    pub fn frame(&mut self, ctx: &egui::Context, auto: bool, beta: bool) {
        if std::mem::take(&mut self.want_news)
            && let Some(v) = parse(crate::VERSION)
        {
            self.spawn(ctx, move |_, _| {
                match fetch(&format!("{API}/tags/v{}", tidy(&v))) {
                    Some((200, body)) => Msg::News(Some(notes_of(&body))),
                    Some((404, _)) => Msg::News(Some(String::new())),
                    _ => Msg::News(None), // offline: asked again at the next start
                }
            });
        }
        let now = Instant::now();
        if auto && now >= self.next {
            self.next = now + EVERY;
            self.check(ctx, beta, false);
        }
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Checked(Ok(Some(r)), asked) => {
                    self.status = format!("Version {} is available.", r.version);
                    self.show = asked || r.version != self.later;
                    self.offer = Some(r);
                }
                Msg::Checked(Ok(None), _) => {
                    self.status = "You have the latest version.".to_owned();
                }
                Msg::Checked(Err(e), _) => self.status = e.to_owned(),
                Msg::News(Some(notes)) if notes.trim().is_empty() => record(),
                Msg::News(notes) => self.news = notes,
                Msg::Progress(p) => self.progress = Some(p),
                Msg::Downloaded(ok) => {
                    self.progress = None;
                    if ok && install().is_ok() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.failed = "The update failed. Use the download page instead.";
                    }
                }
            }
        }
        if auto {
            ctx.request_repaint_after(self.next.saturating_duration_since(now));
        }
        self.window(ctx);
    }

    fn window(&mut self, ctx: &egui::Context) {
        let news = self.news.clone();
        let offer = self.offer.clone().filter(|_| self.show);
        let (title, notes) = match (&news, &offer) {
            (Some(n), _) => (format!("What\u{2019}s new in {}", crate::VERSION), n.clone()),
            (None, Some(r)) => (format!("Version {} is available", r.version), r.notes.clone()),
            _ => return,
        };
        let screen = ctx.content_rect();
        let mut act = 0; // 1 close, 2 update, 3 download page
        egui::Area::new(egui::Id::unique("update_box"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                // Takes the clicks, so nothing behind the window can be pressed.
                ui.allocate_rect(screen, egui::Sense::click_and_drag());
                // The card comes in as the current app's does (`cardIn`).
                let since = motion::appeared(ui.ctx(), egui::Id::unique("update_box_in"));
                let there = motion::arrive_from(ui.ctx(), since, 0.05).min(1.0);
                let shade = egui::Color32::from_black_alpha((170.0 * there) as u8);
                ui.painter().rect_filled(screen, 0.0, shade);
                ui.multiply_opacity(there);
                let from = motion::mark(ui);
                let card = egui::Rect::from_center_size(screen.center(), vec2(480.0, 440.0));
                let fill = if ui.visuals().dark_mode { 26 } else { 245 };
                ui.painter()
                    .rect_filled(card, 16.0, egui::Color32::from_gray(fill));
                ui.scope_builder(egui::UiBuilder::new().max_rect(card.shrink(22.0)), |ui| {
                    ui.heading(title);
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .auto_shrink(false)
                        .show(ui, |ui| markdown(ui, &notes));
                    ui.add_space(8.0);
                    if news.is_none() && !self.failed.is_empty() {
                        ui.label(self.failed);
                    }
                    ui.horizontal(|ui| {
                        if news.is_some() {
                            if motion::button(ui, "OK").clicked() {
                                act = 1;
                            }
                        } else if let Some(done) = self.progress {
                            ui.add(egui::ProgressBar::new(done).text("Downloading\u{2026}"));
                        } else if let Some(r) = &offer {
                            if !r.url.is_empty() && motion::button(ui, "Update and restart").clicked() {
                                act = 2;
                            }
                            if motion::button(ui, "Download page").clicked() {
                                act = 3;
                            }
                            if motion::button(ui, "Later").clicked() {
                                act = 1;
                            }
                        }
                    });
                });
                let low = egui::vec2(0.0, 10.0 * (1.0 - there));
                motion::shift(ui.ctx(), from, low, 0.96 + 0.04 * there, card.center());
            });
        match act {
            1 if news.is_some() => {
                record();
                self.news = None;
            }
            1 => {
                self.show = false;
                self.later = offer.map(|r| r.version).unwrap_or_default();
            }
            2 => {
                if let Some(r) = offer {
                    self.failed = "";
                    self.progress = Some(0.0);
                    self.spawn(ctx, move |tx, ctx| {
                        let ok = download(&r, |p| {
                            let _ = tx.send(Msg::Progress(p));
                            ctx.request_repaint();
                        });
                        Msg::Downloaded(ok.is_some())
                    });
                }
            }
            3 => ctx.open_url(egui::OpenUrl::new_tab(PAGE)),
            _ => {}
        }
    }
}

/// Headings, bullets and paragraphs of a release text.
fn markdown(ui: &mut egui::Ui, md: &str) {
    for line in md.lines() {
        let t = line.trim().replace("**", "").replace('`', "");
        let title = t.starts_with('#') && t.to_lowercase().contains("new in");
        if title || t.starts_with("<!--") {
            continue;
        }
        if t.is_empty() {
            ui.add_space(4.0);
        } else if t.starts_with('#') {
            ui.strong(t.trim_start_matches('#').trim());
        } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            ui.label(format!("\u{2022} {item}"));
        } else {
            ui.label(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_is_accepted_only_when_size_and_checksum_match() {
        let path = std::env::temp_dir().join("aula-update-test.new");
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(save(&b"abc"[..], &path, 3, sha, |_| {}).is_some());
        assert!(save(&b"abc"[..], &path, 4, sha, |_| {}).is_none());
        assert!(save(&b"abd"[..], &path, 3, sha, |_| {}).is_none());
        let _ = fs::remove_file(path);
    }
}
