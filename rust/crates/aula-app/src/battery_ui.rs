//! The Battery page, drawn from real readings (a made-up fortnight for the demo keyboard),
//! and what happens when a new level arrives.

use crate::battery::{self, Reading};
use crate::i18n::{tr, trf};
use crate::{
    App, LOW, MONTHS, Pal, applybar, civil, glass, group, link, motion, pill_btn, react, row, select, split, switch, win,
};
use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Rect, RichText, Sense, Shape, Stroke, pos2, vec2};
use std::time::{Duration, Instant};

const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const LOW_AT: [u8; 7] = [0, 10, 15, 20, 30, 40, 50];
const SLATE: Color32 = Color32::from_rgb(112, 122, 152);
const ESTIMATE: Color32 = Color32::from_rgb(60, 64, 76);
/// The legend's dot for the estimate, lighter than the area so it can be seen.
const ESTIMATE_DOT: Color32 = Color32::from_rgb(100, 104, 116);

/// What the page is drawn from.
struct Data {
    history: Vec<Reading>,
    now: i64,
    offset: i64,
    percent: Option<u8>,
    charging: bool,
    /// Percent per minute, towards full while charging and towards empty otherwise.
    rate: Option<f64>,
}

impl Data {
    /// Minutes until full or empty, when the readings allow a guess.
    fn minutes_left(&self) -> Option<f64> {
        let (rate, p) = (self.rate?, self.percent?);
        let to_go = if self.charging { 100u8.saturating_sub(p) } else { p };
        (rate > 0.0 && p < 100 && to_go > 0).then(|| f64::from(to_go) / rate)
    }
}

fn title(text: &str) -> RichText {
    RichText::new(tr(text)).size(14.0).family(FontFamily::Name("bold".into()))
}

fn ago(seconds: u64) -> String {
    if seconds < 60 {
        trf("{#n} s ago", &[("n", seconds.to_string())])
    } else if seconds < 3600 {
        trf("{#n} min ago", &[("n", (seconds / 60).to_string())])
    } else {
        trf("{#n} h ago", &[("n", (seconds / 3600).to_string())])
    }
}

fn pair(ui: &mut egui::Ui, p: Pal, name: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(name)).size(13.5).color(p.muted));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(tr(value)).size(13.5));
        });
    });
}

impl App {
    /// A level has been read: show it, and raise the low or full alert when it is due.
    pub(crate) fn new_level(&mut self, percent: u8) {
        if let Some(l) = self.live.as_mut() {
            l.battery = Some(percent);
        }
        self.battery_at = Some(Instant::now());
        let at = LOW_AT[self.picks.get("low").copied().unwrap_or(3).min(6)];
        let (low, full) = self.alerts.note(percent, at);
        if low {
            let text = trf("{#p}% left. Plug in the USB-C cable to charge.", &[("p", percent.to_string())]);
            self.alert = Some(format!("{}. {text}", tr("Keyboard battery is low")));
        }
        if full && self.flags.get("full").copied().unwrap_or(true) {
            self.alert = Some(format!("{}. {}", tr("Keyboard fully charged"), tr("Battery is at 100%. You can unplug the cable.")));
        }
    }

    pub(crate) fn battery(&mut self, ui: &mut egui::Ui, p: Pal) {
        let demo = self.live.is_none();
        let now = win::now_ms();
        let history = if demo { battery::demo_history(now, 78) } else { self.history.clone() };
        let percent = self.live.as_ref().map_or(Some(78), |l| l.battery);
        let charging = !demo && self.charging;
        let rate = if charging { battery::charge_rate(&history, now) } else { battery::drain_rate(&history, now) };
        let data = Data { history, now, offset: win::utc_offset_ms(), percent, charging, rate };
        let max = self.max_view().cloned();
        let is_max = self.board == 3;
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        // The left column stays 340 px wide, as `.split-battery` does in the current app.
        let ratio = 340.0 / (ui.available_width() - 22.0);
        split(ui, ratio, |ui, right| {
            if right {
                self.battery_activity(ui, p, &data);
                since_charge(ui, p, &data);
            } else {
                self.battery_level(ui, p, &data, max.as_ref());
                self.battery_alerts(ui, p, is_max);
            }
        });
    }

    fn battery_level(&mut self, ui: &mut egui::Ui, p: Pal, data: &Data, max: Option<&link::MaxView>) {
        let demo = self.live.is_none();
        let label = self.live.as_ref().map_or("", |l| l.label);
        let on_dongle = max.map_or(label == "2.4G dongle", |m| m.dongle);
        group(ui, p, |ui| {
            let (percent, charging) = (data.percent, data.charging);
            ui.horizontal(|ui| {
                let shown = percent.map_or("\u{2014}".to_owned(), |v| format!("{v}%"));
                ui.label(RichText::new(shown).size(46.0).strong());
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let text = match data.minutes_left() {
                        Some(minutes) => battery::estimate(minutes, charging),
                        None => tr(match percent {
                            Some(100) => {
                                if charging { "Fully charged" } else { "Full" }
                            }
                            _ if charging => "Charging",
                            None => "No reading yet",
                            Some(0..=10) => "Charge soon",
                            Some(11..=25) => "Getting low",
                            _ => "Good",
                        })
                        .to_owned(),
                    };
                    ui.label(RichText::new(text).size(13.5).color(p.muted));
                });
            });
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
            if let Some(shape) = glass::control(bar) {
                ui.painter().add(shape);
            } else {
                ui.painter().rect_filled(bar, CornerRadius::same(13), p.bg);
            }
            let level = f32::from(percent.unwrap_or(if charging { 100 } else { 0 })) / 100.0;
            let colour = match percent {
                Some(0..=15) => Color32::from_rgb(229, 72, 77),
                Some(16..=39) => Color32::from_rgb(255, 170, 0),
                Some(_) => p.ok,
                None => p.ok.gamma_multiply(0.35),
            };
            if level > 0.0 {
                // The level fills from empty as the page comes up (`.bat-bar i`).
                let t = ((ui.input(|i| i.time) - self.page_since) as f32 / 0.6).clamp(0.0, 1.0);
                let grown = if motion::calm() { 1.0 } else { applybar::ease(t, [0.2, 0.7, 0.2, 1.0]) };
                if t < 1.0 {
                    ui.ctx().request_repaint();
                }
                ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * level * grown, 26.0)), CornerRadius::same(13), colour);
            }
            ui.add_space(4.0);
            let status = if charging {
                "Charging"
            } else if percent.is_some() {
                "Running on battery"
            } else {
                ""
            };
            ui.label(RichText::new(tr(status)).size(13.0).color(p.muted));
            ui.add_space(10.0);
            let source = if demo {
                "Demo keyboard"
            } else if on_dongle {
                "2.4G dongle"
            } else if max.is_some() {
                "\u{2014}"
            } else {
                label
            };
            pair(ui, p, "Source", source);
            let updated = self.battery_at.filter(|_| !demo).map_or("\u{2014}".to_owned(), |t| ago(t.elapsed().as_secs()));
            pair(ui, p, "Updated", &updated);
            ui.add_space(8.0);
            if pill_btn(ui, p, "Read battery now", !demo, true) {
                self.link.send(link::Command::ReadBattery);
            }
            let hint = if demo {
                ""
            } else if charging && percent.is_none() {
                "Plugged in over USB-C, so the keyboard is charging. The cable has no battery report, so there is no percentage and no fully charged alert. Switch the keyboard to the 2.4G dongle (leave the cable plugged in to charge) to see the level rise."
            } else if charging && percent == Some(100) {
                "Fully charged. You can unplug the cable."
            } else if charging {
                "Charging. The level is read every few seconds and goes up as the keyboard charges."
            } else if percent.is_some() {
                ""
            } else if on_dongle {
                "The keyboard did not report a battery level. Press a key on it, then read again."
            } else {
                "The USB-C cable has no battery report. Switch the keyboard to the 2.4G dongle to read it."
            };
            if !hint.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(tr(hint)).size(12.0).color(p.muted));
            }
            if let Some((vid, pid)) = max.and_then(|m| m.ask) {
                ui.add_space(6.0);
                let note = "A device with the F75 Max\u{2019}s USB ids is plugged in, but its name does not say which model it is. Confirm only if it is your F75 Max\u{2019}s.";
                ui.label(RichText::new(tr(note)).size(12.0).color(p.muted));
                if pill_btn(ui, p, "It is an F75 Max", true, true) {
                    self.link.send(link::Command::Confirm(vid, pid));
                }
            }
        });
    }

    fn battery_alerts(&mut self, ui: &mut egui::Ui, p: Pal, is_max: bool) {
        group(ui, p, |ui| {
            row(ui, p, "Low battery alert at or below", "", |ui| {
                select(ui, "low", self.pick("low", 3), &LOW);
            });
            row(ui, p, "Tell me when it is fully charged", "", |ui| {
                switch(ui, p, self.flag("full", true));
            });
            let note = "Alerts show inside this app while it is running. Windows notifications are not built yet.";
            ui.label(RichText::new(tr(note)).size(12.0).color(p.muted));
            if !is_max {
                let note = "The red breathing light for a low battery is not built in this app yet.";
                ui.label(RichText::new(tr(note)).size(12.0).color(p.muted));
            }
        });
    }

    fn battery_activity(&mut self, ui: &mut egui::Ui, p: Pal, data: &Data) {
        group(ui, p, |ui| {
            let start = battery::day_start(data.now, self.day as i64, data.offset);
            let points: Vec<&Reading> = data.history.iter().filter(|r| r.t >= start && r.t < start + battery::DAY).collect();
            ui.horizontal(|ui| {
                ui.label(title("Battery activity"));
                let low = points.iter().map(|r| r.p).min();
                let high = points.iter().map(|r| r.p).max();
                if let (Some(low), Some(high)) = (low, high) {
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let args = [("n", points.len().to_string()), ("a", low.to_string()), ("b", high.to_string())];
                        ui.label(RichText::new(trf("{#n} readings, low {#a}%, high {#b}%", &args)).size(13.0).strong());
                    });
                }
            });
            ui.add_space(6.0);

            let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            let cell = strip.width() / 7.0;
            for k in 0..7usize {
                let back = 6 - k;
                let day = (battery::day_start(data.now, back as i64, data.offset) + data.offset).div_euclid(battery::DAY);
                let (_, _, date) = civil(day);
                let r = Rect::from_min_size(strip.min + vec2(k as f32 * cell, 0.0), vec2(cell, 40.0)).shrink2(vec2(2.0, 0.0));
                let response = ui.interact(r, ui.scope_id().with(("day", k)), Sense::click());
                let from = motion::mark(ui);
                if back == self.day {
                    if let Some(shape) = glass::control(r) {
                        ui.painter().add(shape);
                    } else {
                        ui.painter().rect_filled(r, CornerRadius::same(14), p.raise);
                    }
                }
                let color = if back == self.day { p.text } else { p.muted };
                let font = FontId::new(15.0, FontFamily::Name("bold".into()));
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, date.to_string(), font, color);
                react(ui, p, &response, r, 14.0, p.accent, from, 0.0);
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.day = back;
                }
            }
            let day = (start + data.offset).div_euclid(battery::DAY);
            let (_, month, date) = civil(day);
            // Day 0, 1 January 1970, was a Thursday.
            let name = match self.day {
                0 => "Today",
                1 => "Yesterday",
                _ => WEEKDAYS[(day + 4).rem_euclid(7) as usize],
            };
            let heading = format!("{date} {} {}", tr(MONTHS[(month - 1) as usize]), tr(name));
            ui.label(RichText::new(heading).size(13.0).color(p.muted));

            let (area, response) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
            let plot = Rect::from_min_max(area.min + vec2(0.0, 28.0), area.max - vec2(40.0, 28.0));
            let painter = ui.painter_at(area);
            painter.rect_filled(plot, 0.0, p.bg.gamma_multiply(0.8));
            let y = |v: f32| plot.bottom() - v / 100.0 * plot.height();
            let small = FontId::proportional(11.5);
            let label = |x: f32, y: f32, text: &str| {
                painter.text(pos2(x, y), egui::Align2::LEFT_CENTER, text, small.clone(), p.muted);
            };
            label(plot.right() + 8.0, plot.top(), "100");
            label(plot.right() + 8.0, plot.bottom(), "0");
            label(plot.right() + 8.0, plot.bottom() + 14.0, "(%)");
            label(plot.left(), plot.bottom() + 14.0, "12 AM");
            label(plot.center().x, plot.bottom() + 14.0, "12 PM");

            let today = self.day == 0;
            if points.is_empty() {
                let text = if today {
                    "History builds up while the app is running and the keyboard reports its battery."
                } else {
                    "No readings on this day. The app records the battery only while it is running."
                };
                painter.text(plot.center(), egui::Align2::CENTER_CENTER, tr(text), small.clone(), p.muted);
            } else {
                let slot = plot.width() / 24.0;
                let thick = (slot * 0.52).min(24.0);
                let now_x = plot.left() + ((data.now - start) as f32 / battery::DAY as f32).clamp(0.0, 1.0) * plot.width();
                // Where the level is heading by the end of the day.
                if today
                    && let (Some(v), Some(rate)) = (data.percent, data.rate)
                {
                    let minutes = (battery::DAY - (data.now - start)) as f64 / battery::MIN as f64;
                    let end = if data.charging { (f64::from(v) + rate * minutes).min(100.0) } else { (f64::from(v) - rate * minutes).max(0.0) };
                    let corners = vec![pos2(now_x, y(f32::from(v))), pos2(plot.right(), y(end as f32)), pos2(plot.right(), plot.bottom()), pos2(now_x, plot.bottom())];
                    painter.add(Shape::convex_polygon(corners, ESTIMATE, Stroke::NONE));
                }
                let bars = battery::hour_buckets(&data.history, start);
                for (hour, bar) in bars.iter().enumerate() {
                    let Some((level, charged)) = *bar else { continue };
                    let x = plot.left() + hour as f32 * slot + (slot - thick) / 2.0;
                    let top = y(f32::from(level)).min(plot.bottom() - 3.0);
                    let rect = Rect::from_min_max(pos2(x, top), pos2(x + thick, plot.bottom()));
                    painter.rect_filled(rect, CornerRadius::same((thick / 2.0).min(7.0) as u8), if charged { p.ok } else { SLATE });
                }
                if today && let Some(v) = data.percent {
                    painter.vline(now_x, plot.top() - 6.0..=plot.bottom(), Stroke::new(2.0, p.text));
                    let x = now_x.clamp(plot.left() + 26.0, plot.right() - 26.0);
                    let bubble = Rect::from_center_size(pos2(x, plot.top() - 18.0), vec2(48.0, 26.0));
                    painter.rect_filled(bubble, CornerRadius::same(13), p.raise);
                    let font = FontId::new(13.0, FontFamily::Name("bold".into()));
                    painter.text(bubble.center(), egui::Align2::CENTER_CENTER, v.to_string(), font, p.text);
                }
                if let Some(at) = response.hover_pos()
                    && plot.contains(at)
                    && let Some(Some((level, _))) = bars.get(((at.x - plot.left()) / slot) as usize)
                {
                    let hour = ((at.x - plot.left()) / slot) as usize;
                    let text = format!("{hour}:00  {level}%");
                    response.on_hover_text(text);
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (name, color) in [("Battery level", SLATE), ("Charging", p.ok), ("Estimated battery level", ESTIMATE_DOT)] {
                    let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 5.0, color);
                    ui.label(RichText::new(tr(name)).size(13.0).color(p.muted));
                    ui.add_space(10.0);
                }
            });
            ui.add_space(6.0);
            let can_clear = self.live.is_some() && !self.history.is_empty();
            if pill_btn(ui, p, "Clear history", can_clear, false) {
                self.link.send(link::Command::ClearHistory);
            }
        });
    }
}

/// The level since the last charge (or during this one), with a dashed line to where it
/// is heading.
fn since_charge(ui: &mut egui::Ui, p: Pal, data: &Data) {
    group(ui, p, |ui| {
        let (mut points, known) = battery::since_charge(&data.history, data.charging, data.now);
        if let Some(v) = data.percent {
            points.push(Reading { t: data.now, p: v, c: data.charging });
        }
        let name = if data.charging {
            "This charge"
        } else if known {
            "Since last charge"
        } else {
            "Recent use"
        };
        if points.len() < 2 {
            ui.label(title(name));
            ui.label(RichText::new(tr("Readings since the last charge will show here.")).size(12.5).color(p.muted));
            return;
        }
        let (first, last) = (points[0], points[points.len() - 1]);
        ui.horizontal(|ui| {
            ui.label(title(name));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let text = if data.charging {
                    trf("+{#n}% so far", &[("n", last.p.saturating_sub(first.p).to_string())])
                } else {
                    trf("{#n}% used", &[("n", first.p.saturating_sub(last.p).to_string())])
                };
                ui.label(RichText::new(text).size(13.0).strong());
            });
        });
        let left = data.minutes_left();
        let end = left.map_or_else(|| (first.t + battery::HOUR).max(data.now), |m| data.now + (m * battery::MIN as f64) as i64);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
        let plot = Rect::from_min_max(area.min + vec2(0.0, 10.0), area.max - vec2(40.0, 24.0));
        let painter = ui.painter_at(area);
        let x = |t: i64| plot.left() + ((t - first.t) as f64 / (end - first.t).max(1) as f64) as f32 * plot.width();
        let y = |v: u8| plot.bottom() - f32::from(v) / 100.0 * plot.height();
        let colour = if data.charging { p.ok } else { SLATE };
        for step in points.windows(2) {
            let (a, b) = (step[0], step[1]);
            let (xa, xb) = (x(a.t), x(b.t));
            if xb > xa {
                let corners = vec![pos2(xa, y(a.p)), pos2(xb, y(b.p)), pos2(xb, plot.bottom()), pos2(xa, plot.bottom())];
                painter.add(Shape::convex_polygon(corners, colour.gamma_multiply(0.25), Stroke::NONE));
            }
        }
        painter.add(Shape::line(points.iter().map(|r| pos2(x(r.t), y(r.p))).collect(), Stroke::new(2.0, colour)));
        let small = FontId::proportional(11.5);
        let under = plot.bottom() + 14.0;
        if let (Some(minutes), Some(v)) = (left, data.percent) {
            let target = pos2(plot.right(), y(if data.charging { 100 } else { 0 }));
            painter.extend(Shape::dashed_line(&[pos2(x(data.now), y(v)), target], Stroke::new(1.5, p.muted), 4.0, 4.0));
            painter.text(pos2(plot.right(), under), egui::Align2::RIGHT_CENTER, battery::estimate(minutes, data.charging), small.clone(), p.text);
        }
        let local = first.t + data.offset;
        let (_, month, date) = civil(local.div_euclid(battery::DAY));
        let of_day = local.rem_euclid(battery::DAY) / battery::MIN;
        let from = format!("{date} {} {}:{:02}", tr(MONTHS[(month - 1) as usize]), of_day / 60, of_day % 60);
        painter.text(pos2(plot.left(), under), egui::Align2::LEFT_CENTER, from, small.clone(), p.muted);
        painter.text(pos2(plot.right() + 8.0, plot.top()), egui::Align2::LEFT_CENTER, "100", small.clone(), p.muted);
        painter.text(pos2(plot.right() + 8.0, plot.bottom()), egui::Align2::LEFT_CENTER, "0", small, p.muted);
    });
}
