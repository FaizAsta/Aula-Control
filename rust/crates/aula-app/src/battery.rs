//! Battery history and the sums on the Battery page (port of `js/battery.js` and the
//! alert rules in `engine.js` and `app.js`). Times are milliseconds since 1970.

use crate::i18n::trf;
use crate::settings;

pub const MIN: i64 = 60_000;
pub const HOUR: i64 = 60 * MIN;
pub const DAY: i64 = 24 * HOUR;
const LIMIT: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub t: i64,
    pub p: u8,
    /// Taken while charging.
    pub c: bool,
}

/// Adds a reading, unless it only repeats the last one within ten minutes.
pub fn record(history: &mut Vec<Reading>, r: Reading) -> bool {
    if history.last().is_some_and(|l| l.p == r.p && l.c == r.c && r.t - l.t < 10 * MIN) {
        return false;
    }
    history.push(r);
    if history.len() > LIMIT {
        let extra = history.len() - LIMIT;
        history.drain(..extra);
    }
    true
}

fn file(family: &str) -> String {
    format!("battery-{family}.txt")
}

fn from_text(text: &str) -> Vec<Reading> {
    text.lines()
        .filter_map(|line| {
            let mut part = line.split_whitespace();
            let t = part.next()?.parse::<i64>().ok()?;
            let p = part.next()?.parse::<u8>().ok().filter(|p| *p <= 100)?;
            Some(Reading { t, p, c: part.next()? == "1" })
        })
        .collect()
}

pub fn load(family: &str) -> Vec<Reading> {
    from_text(&settings::read_text(&file(family)))
}

pub fn save(family: &str, history: &[Reading]) {
    let text: String = history.iter().map(|r| format!("{} {} {}\n", r.t, r.p, u8::from(r.c))).collect();
    let _ = settings::write_text(&file(family), &text);
}

/// The unbroken run of charging readings at the end of the history.
fn charging_run(h: &[Reading]) -> &[Reading] {
    let from = h.iter().rposition(|r| !r.c).map_or(0, |i| i + 1);
    &h[from..]
}

/// Percent per minute while charging, from the last 20 minutes of the current charge.
pub fn charge_rate(h: &[Reading], now: i64) -> Option<f64> {
    let recent: Vec<&Reading> = charging_run(h).iter().filter(|r| now - r.t <= 20 * MIN).collect();
    let (a, b) = (recent.first()?, recent.last()?);
    if b.p < a.p.saturating_add(2) || b.t - a.t < MIN {
        return None;
    }
    Some(f64::from(b.p - a.p) / ((b.t - a.t) as f64 / MIN as f64))
}

/// Percent per minute on battery, from the last seven days.
pub fn drain_rate(h: &[Reading], now: i64) -> Option<f64> {
    let (mut drop, mut span) = (0u32, 0i64);
    for pair in h.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if now - b.t > 7 * DAY || a.c || b.c || b.p > a.p || b.t - a.t > 6 * HOUR {
            continue;
        }
        drop += u32::from(a.p - b.p);
        span += b.t - a.t;
    }
    if drop < 2 || span < 30 * MIN {
        return None;
    }
    Some(f64::from(drop) / (span as f64 / MIN as f64))
}

/// The readings since the last charge (or of the current one). False when no charge was seen.
pub fn since_charge(h: &[Reading], charging: bool, now: i64) -> (Vec<Reading>, bool) {
    let recent: Vec<Reading> = h.iter().filter(|r| now - r.t <= 7 * DAY).copied().collect();
    if charging {
        return (charging_run(&recent).to_vec(), true);
    }
    match recent.iter().rposition(|r| r.c) {
        Some(i) => (recent[i..].to_vec(), true),
        None => (recent, false),
    }
}

/// Local midnight of the day `back` days before `now`.
pub fn day_start(now: i64, back: i64, utc_offset: i64) -> i64 {
    ((now + utc_offset).div_euclid(DAY) - back) * DAY - utc_offset
}

/// 24 hourly bars: the last level of the hour, and whether any reading in it was charging.
pub fn hour_buckets(h: &[Reading], start: i64) -> [Option<(u8, bool)>; 24] {
    std::array::from_fn(|n| {
        let from = start + n as i64 * HOUR;
        h.iter()
            .filter(|r| r.t >= from && r.t < from + HOUR)
            .fold(None, |was: Option<(u8, bool)>, r| Some((r.p, r.c || was.is_some_and(|w| w.1))))
    })
}

/// "3 h 33 m left", "42 m until full", "2 d 4 h left".
pub fn estimate(minutes: f64, until_full: bool) -> String {
    let m = (minutes.round() as i64).max(1);
    let pick = |left: &'static str, full: &'static str| if until_full { full } else { left };
    if m < 60 {
        trf(pick("{#m} m left", "{#m} m until full"), &[("m", m.to_string())])
    } else if m < 48 * 60 {
        trf(pick("{#h} h {#m} m left", "{#h} h {#m} m until full"), &[("h", (m / 60).to_string()), ("m", (m % 60).to_string())])
    } else {
        let h = ((m % 1440) as f64 / 60.0).round() as i64;
        trf(pick("{#d} d {#h} h left", "{#d} d {#h} h until full"), &[("d", (m / 1440).to_string()), ("h", h.to_string())])
    }
}

/// The made-up fortnight the demo keyboard shows.
pub fn demo_history(now: i64, percent: u8) -> Vec<Reading> {
    let phase = f64::from(100u8.saturating_sub(percent)) / 0.95;
    (0..=336)
        .rev()
        .map(|k: i64| {
            let ph = (phase - k as f64 / 2.0).rem_euclid(75.0);
            let c = ph >= 72.0;
            let p = if c { 31.6 + (ph - 72.0) * 22.8 } else { 100.0 - ph * 0.95 };
            Reading { t: now - k * (HOUR / 2), p: p.round() as u8, c }
        })
        .collect()
}

/// The low alert fires once per drop and re-arms after the level recovers; the full
/// alert fires once per charge, and only when 100 follows a lower reading.
#[derive(Default)]
pub struct Alerts {
    low_done: bool,
    full_done: bool,
    last: Option<u8>,
}

impl Alerts {
    /// `low_at` 0 means never. Returns (low, full).
    pub fn note(&mut self, percent: u8, low_at: u8) -> (bool, bool) {
        let mut low = false;
        if low_at > 0 {
            if percent > low_at.saturating_add(5) {
                self.low_done = false;
            }
            if percent <= low_at && !self.low_done {
                (low, self.low_done) = (true, true);
            }
        }
        if percent <= 90 {
            self.full_done = false;
        }
        let full = percent >= 100 && !self.full_done && self.last.is_some_and(|was| was < 100);
        self.full_done |= full;
        self.last = Some(percent);
        (low, full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected values come from running `js/battery.js` on the same readings.
    const BASE: i64 = 1_800_000_000_000;

    fn history() -> Vec<Reading> {
        [(0, 80, false), (40, 78, false), (100, 75, false), (130, 75, true), (132, 78, true), (140, 84, true), (200, 90, false), (260, 88, false)]
            .map(|(m, p, c)| Reading { t: BASE + m * MIN, p, c })
            .to_vec()
    }

    fn levels(h: &[Reading]) -> Vec<u8> {
        h.iter().map(|r| r.p).collect()
    }

    #[test]
    fn rates_and_stretches_match_the_current_app() {
        let h = history();
        assert!((drain_rate(&h, BASE + 260 * MIN).unwrap() - 0.04375).abs() < 1e-9);
        assert!((charge_rate(&h[..6], BASE + 141 * MIN).unwrap() - 0.9).abs() < 1e-9);
        let (since, known) = since_charge(&h, false, BASE + 260 * MIN);
        assert_eq!((levels(&since), known), (vec![84, 90, 88], true));
        assert_eq!(levels(&since_charge(&h[..6], true, BASE + 141 * MIN).0), [75, 78, 84]);
        assert_eq!(hour_buckets(&h, BASE)[..5], [Some((78, false)), Some((75, false)), Some((84, true)), Some((90, false)), Some((88, false))]);
    }

    #[test]
    fn repeats_are_not_recorded_twice() {
        let mut h = Vec::new();
        let r = Reading { t: BASE, p: 50, c: false };
        assert!(record(&mut h, r));
        assert!(!record(&mut h, Reading { t: BASE + 9 * MIN, ..r }));
        assert!(record(&mut h, Reading { t: BASE + 10 * MIN, ..r }));
        assert_eq!(h.len(), 2);
        assert_eq!(from_text("5 50 1\nbroken\n6 200 0\n"), [Reading { t: 5, p: 50, c: true }]);
    }

    #[test]
    fn estimates_read_like_the_current_app() {
        assert_eq!(estimate(0.2, false), "1 m left");
        assert_eq!(estimate(213.0, true), "3 h 33 m until full");
        assert_eq!(estimate(2920.0, false), "2 d 1 h left");
    }

    #[test]
    fn alerts_fire_once() {
        let mut a = Alerts::default();
        assert_eq!(a.note(21, 20), (false, false));
        assert_eq!(a.note(20, 20), (true, false));
        assert_eq!(a.note(19, 20), (false, false));
        assert_eq!(a.note(26, 20), (false, false));
        assert_eq!(a.note(18, 20), (true, false));
        assert_eq!(a.note(100, 20), (false, true));
        assert_eq!(a.note(100, 20), (false, false));
    }
}
