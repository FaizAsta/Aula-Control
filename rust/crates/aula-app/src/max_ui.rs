//! The F75 Max's own controls: each effect's values, direction, the keyboard's settings
//! and reset.

use crate::i18n::tr;
use crate::{App, Pal, chip_inline, group, heading, link, pill_btn, pills, row, section, select, switch};
use aula_protocol::max::{self as m, Lighting};
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

const SLEEP: [&str; 4] = ["Never", "1 minute", "5 minutes", "30 minutes"];
const RESPONSE: [&str; 5] = [
    "Fastest. Wired 2 to 3 ms, 2.4G 5 to 6 ms.",
    "Wired 5 to 6 ms, 2.4G 7 to 9 ms.",
    "Wired 8 to 9 ms, 2.4G 10 to 12 ms.",
    "Wired 13 to 14 ms, 2.4G 15 to 17 ms.",
    "Most debounce. Wired 17 to 18 ms, 2.4G 19 to 21 ms.",
];
/// How long "Click again to reset" waits.
const CONFIRM: Duration = Duration::from_secs(4);

/// What kind of effect it is, worded as the current app words it (empty for Off).
pub(crate) fn tag(mode: u8) -> &'static str {
    match m::effect(mode) {
        Some(e) if e.mode != 0 && e.reactive => "Reacts to typing",
        Some(e) if e.mode != 0 && !e.color => "Multicolour",
        Some(e) if e.mode == 1 => "Single colour",
        Some(e) if e.mode != 0 => "Colour or multi",
        _ => "",
    }
}

/// The chips under the effect's name.
pub(crate) fn chips(ui: &mut egui::Ui, p: Pal, mode: u8) {
    let Some(e) = m::effect(mode).filter(|e| e.mode != 0) else { return };
    chip_inline(ui, p, tag(mode), true);
    chip_inline(ui, p, if e.mode == 1 { "Fixed speed" } else { "Adjustable speed" }, false);
    if e.direction {
        chip_inline(ui, p, "Adjustable direction", false);
    }
    chip_inline(ui, p, &format!("Mode {}", e.mode), false);
}

impl App {
    /// The connected F75 Max, if that is what is connected.
    pub(crate) fn max_view(&self) -> Option<&link::MaxView> {
        self.live.as_ref()?.view.max.as_ref()
    }

    /// What differs between the controls and what the Max was last sent. `mode` is the
    /// selected effect tile, `None` while the painted keys are showing.
    pub(crate) fn max_edit(&self, view: &link::MaxView, mode: Option<u8>, edit: &mut link::Edit) {
        let want = Lighting {
            mode: mode.unwrap_or(view.lighting.mode),
            rgb: self.color,
            colorful: self.color_index == 7,
            brightness: self.brightness.clamp(1, 5),
            speed: self.speed.min(4) as u8 + 1,
            direction: self.direction,
        };
        // Picking a tile while the painted keys show goes back to the effect.
        if want != view.lighting || (view.per_key && mode.is_some()) {
            edit.max_lighting = Some(want);
        }
        if self.max_settings != view.settings {
            edit.max_settings = Some(self.max_settings);
        }
    }

    pub(crate) fn direction_group(&mut self, ui: &mut egui::Ui, p: Pal) {
        group(ui, p, |ui| {
            heading(ui, p, 15, "Direction");
            ui.add_space(6.0);
            let mut direction = usize::from(self.direction);
            pills(ui, p, &mut direction, &[(0, "Right"), (1, "Down"), (2, "Left"), (3, "Up")]);
            self.direction = direction as u8;
        });
    }

    /// Settings > Keyboard: response, sleep, key locks and the Fn switch.
    pub(crate) fn max_settings_section(&mut self, ui: &mut egui::Ui, p: Pal) {
        let cable = self.max_view().is_none_or(|v| v.cable);
        section(ui, p, "F75 Max", |ui| {
            let mut response = usize::from(self.max_settings.response.clamp(1, 5));
            row(ui, p, "Key response", RESPONSE[response - 1], |ui| {
                pills(ui, p, &mut response, &[(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")]);
            });
            self.max_settings.response = response as u8;
            let mut sleep = usize::from(self.max_settings.sleep.min(3));
            row(ui, p, "Lights and keyboard go to sleep after", "", |ui| select(ui, "mx_sleep", &mut sleep, &SLEEP));
            self.max_settings.sleep = sleep as u8;
            row(ui, p, "Disable the Windows key", "", |ui| switch(ui, p, &mut self.max_settings.win_lock));
            row(ui, p, "Disable Alt + F4", "", |ui| switch(ui, p, &mut self.max_settings.alt_f4_lock));
            row(ui, p, "Disable Alt + Tab", "", |ui| switch(ui, p, &mut self.max_settings.alt_tab_lock));
            row(ui, p, "Swap F-keys and media keys", "", |ui| switch(ui, p, &mut self.max_settings.fn_switch));
            let note = "The keyboard cannot be asked what it holds, so Apply writes all of these from what this app last sent. Over 2.4G only response, sleep and the F-key swap are sent; the key locks need the USB-C cable.";
            ui.label(RichText::new(tr(note)).size(12.0).color(p.muted));
            if !cable {
                let orange = Color32::from_rgb(255, 170, 0);
                ui.label(RichText::new(tr("Connected over 2.4G only: the key locks will not be sent.")).size(12.0).color(orange));
            }
        });
        ui.add_space(12.0);
    }

    /// Under the Per-key tools: the Max has no per-key brightness, and needs the cable.
    pub(crate) fn max_per_key_row(&mut self, ui: &mut egui::Ui, p: Pal) {
        let note = "Painted colours are sent at full brightness on the F75 Max.";
        ui.label(RichText::new(tr(note)).size(12.5).color(p.muted));
        let Some(view) = self.max_view() else { return };
        let (cable, per_key) = (view.cable, view.per_key);
        if !cable {
            let note = "Per-key colours on the F75 Max need the USB-C cable.";
            ui.label(RichText::new(tr(note)).size(12.5).color(Color32::from_rgb(255, 170, 0)));
        }
        if per_key {
            return;
        }
        // The keyboard shows an effect, so unchanged colours would otherwise never be sent.
        // Every key, so that ones turned off since the last Apply go dark too.
        let keys: Vec<(u8, [u8; 3])> = crate::leds(3)
            .iter()
            .enumerate()
            .map(|(i, &led)| (led, self.painted.get(&(3, i)).map_or([0; 3], |c| [c.r(), c.g(), c.b()])))
            .collect();
        let ready = cable && keys.iter().any(|k| k.1 != [0; 3]) && self.live.as_ref().is_some_and(|l| !l.busy);
        if pill_btn(ui, p, "Show painted colours on the keyboard", ready, true) {
            self.send_edit(link::Edit { keys, ..Default::default() });
        }
    }

    /// The Reset keyboard button: a second click within a few seconds does it.
    pub(crate) fn reset_button(&mut self, ui: &mut egui::Ui, p: Pal) {
        let ready = self.live.as_ref().is_some_and(|l| l.view.max.is_some() && !l.busy);
        let armed = self.reset_armed.is_some_and(|t| t.elapsed() < CONFIRM);
        if armed {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        let label = if armed { "Click again to reset" } else { "Reset keyboard" };
        if pill_btn(ui, p, label, ready, true) {
            if armed {
                self.reset_armed = None;
                if let Some(l) = self.live.as_mut() {
                    l.busy = true;
                }
                self.sent = 0.0;
                self.bar.started();
                self.link.send(link::Command::Reset);
            } else {
                self.reset_armed = Some(Instant::now());
            }
        }
    }
}
