//! The "Unsaved changes" bar, as `.applybar` in the current app: it floats over the foot of the
//! window, rises in and drops away, shows the write going from the computer to the keyboard,
//! then holds the result for a moment.

use crate::i18n::tr;
use crate::{Pal, frost, glass, link, motion};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, emath::TSTransform, epaint::Mesh, pos2, vec2,
};
use std::f32::consts::TAU;
use std::task::Poll;
use std::time::Duration;

const HEIGHT: f32 = 52.0;
const FROM_BOTTOM: f32 = 18.0;
const ENTER: f64 = 0.42;
const LEAVE: f64 = 0.22;
/// Room to leave under a page, so its last controls can be scrolled clear of the bar.
pub const CLEARANCE: f32 = HEIGHT + FROM_BOTTOM + 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Ok,
    Warn,
    Bad,
}

impl Outcome {
    /// How long the result stays on screen, in seconds.
    pub fn hold(self) -> f64 {
        if self == Outcome::Ok { 1.3 } else { 1.9 }
    }
}

/// What was pressed this frame.
pub enum Press {
    Nothing,
    Apply,
    Revert,
}

#[derive(Clone, Copy)]
enum Look {
    Unsaved,
    Sending,
    Done(Outcome, f64),
}

#[derive(Default)]
pub struct ApplyBar {
    /// How much of the write has gone out, 0 to 1.
    progress: f32,
    /// A result that has arrived and has not been timed yet.
    arrived: Option<Outcome>,
    /// The result on show and when it ends.
    held: Option<(Outcome, f64)>,
    up: bool,
    since: f64,
    leaving: Option<f64>,
    /// What the bar said last, so it can keep saying it while it drops away.
    last: Option<(&'static str, Look)>,
    /// The page and scroll position under the bar, for its blur.
    pub behind: (usize, i32),
}

impl ApplyBar {
    pub fn started(&mut self) {
        (self.progress, self.arrived, self.held) = (0.0, None, None);
    }

    pub fn progress(&mut self, done: f32) {
        self.progress = done.clamp(0.0, 1.0);
    }

    pub fn finished(&mut self, outcome: Outcome) {
        self.arrived = Some(outcome);
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_up(&self) -> bool {
        self.up
    }

    /// Draws the bar over the page. `edit` is what differs from the keyboard, `busy` is true
    /// while it is being written.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        p: Pal,
        dark: bool,
        edit: Option<&link::Edit>,
        busy: bool,
    ) -> Press {
        let now = ctx.input(|i| i.time);
        if let Some(outcome) = self.arrived.take() {
            self.held = Some((outcome, now + outcome.hold()));
        }
        if let Some((_, until)) = self.held {
            if now >= until {
                self.held = None;
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(until - now));
            }
        }
        // New changes matter more than the last result.
        let wanted = if busy {
            let phase = if self.progress <= 0.0 {
                "Preparing"
            } else if self.progress >= 1.0 {
                "Verifying"
            } else {
                "Transmitting"
            };
            Some((phase, Look::Sending))
        } else if let Some(edit) = edit {
            Some((describe(edit), Look::Unsaved))
        } else {
            self.held.map(|(o, until)| {
                let text = match o {
                    Outcome::Ok => "Sent to keyboard",
                    Outcome::Warn => "Sent, check the result",
                    Outcome::Bad => "Could not send",
                };
                (text, Look::Done(o, until - o.hold()))
            })
        };
        if wanted.is_some() {
            if !self.up || self.leaving.is_some() {
                (self.up, self.since, self.leaving) = (true, now, None);
            }
            self.last = wanted;
        } else if self.up
            && now - *self.leaving.get_or_insert(now) >= if motion::calm() { 0.0 } else { LEAVE }
        {
            (self.up, self.leaving) = (false, None);
        }
        let id = egui::Id::unique("apply_bar");
        let Some((message, look)) = self.last.filter(|_| self.up) else {
            frost::release(ctx, id);
            return Press::Nothing;
        };
        // Classic blur: the bar rises once there is a picture of what it will cover.
        let shot = if frost::on() {
            match frost::shot(ctx, id, self.behind) {
                Poll::Pending => {
                    self.since = now;
                    return Press::Nothing;
                }
                Poll::Ready(shot) => shot,
            }
        } else {
            None
        };

        // Rise in with a little bounce, drop away quickly (`barIn` and `barOut`).
        let (opacity, dy, scale) = match self.leaving {
            _ if motion::calm() => (1.0, 0.0, 1.0),
            Some(start) => {
                let t = ease(((now - start) / LEAVE) as f32, [0.42, 0.0, 1.0, 1.0]);
                (1.0 - t, 14.0 * t, 1.0 - 0.02 * t)
            }
            None => {
                let t = ease(((now - self.since) / ENTER) as f32, [0.3, 1.4, 0.5, 1.0]);
                (t.clamp(0.0, 1.0), 18.0 * (1.0 - t), 0.96 + 0.04 * t)
            }
        };
        if self.leaving.is_some() || now - self.since < ENTER || busy {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(33)); // the blinking dot
        }

        let screen = ctx.content_rect();
        let width = (screen.width() - 44.0).min(700.0);
        let corner = pos2(
            screen.center().x - width / 2.0,
            screen.bottom() - FROM_BOTTOM - HEIGHT,
        );
        let mut press = Press::Nothing;
        // Middle: above the page, below the drop-down menus.
        let area = egui::Area::new(id)
            .order(egui::Order::Middle)
            .fixed_pos(corner)
            .constrain(false)
            .fade_in(false)
            .interactable(self.leaving.is_none());
        let shown = area.show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            // Takes the clicks, so none reach the controls underneath.
            let (bar, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
            plate(ui.painter(), bar, p, dark, shot.as_ref());
            let live = self.leaving.is_none();
            let pressed = self.contents(ui, bar, p, dark, message, look, now);
            if live {
                press = pressed;
            }
        });
        let pivot = pos2(screen.center().x, corner.y + HEIGHT / 2.0).to_vec2();
        let transform = TSTransform::new(pivot * (1.0 - scale) + vec2(0.0, dy), scale);
        ctx.set_transform_layer(shown.response.layer_id, transform);
        press
    }

    #[allow(clippy::too_many_arguments)]
    fn contents(
        &self,
        ui: &mut egui::Ui,
        bar: Rect,
        p: Pal,
        dark: bool,
        message: &str,
        look: Look,
        now: f64,
    ) -> Press {
        let tone = Tones::new(dark);
        let sending = matches!(look, Look::Sending);
        let done = match look {
            Look::Done(o, _) => Some(o),
            _ => None,
        };
        let idle = !sending && done.is_none();
        let bold = FontId::new(13.0, FontFamily::Name("bold".into()));
        let plain = FontId::proportional(13.0);
        let width_of = |ui: &egui::Ui, text: &str, font: &FontId| {
            ui.painter()
                .layout_no_wrap(text.to_owned(), font.clone(), p.text)
                .size()
                .x
        };

        // Apply: the primary button, which turns into the result.
        let label = tr(match done {
            _ if sending => "Sending…",
            Some(Outcome::Ok) => "Sent",
            Some(Outcome::Warn) => "Check",
            Some(Outcome::Bad) => "Failed",
            None => "Apply to keyboard",
        });
        let tick = if done == Some(Outcome::Ok) { 16.0 } else { 0.0 };
        let apply_width = width_of(ui, label, &bold) + tick + 32.0;
        let mut right = bar.right() - 9.0;
        let apply = Rect::from_min_size(
            pos2(right - apply_width, bar.center().y - 17.0),
            vec2(apply_width, 34.0),
        );
        right = apply.left() - 10.0;

        let revert_text = tr("Revert");
        let revert_width = width_of(ui, revert_text, &plain) + 32.0;
        let revert = Rect::from_min_size(
            pos2(right - revert_width, apply.top()),
            vec2(revert_width, 34.0),
        );
        right = revert.left() - 10.0;

        let mut press = Press::Nothing;

        let (resp, r) = button(ui, revert, "apply_bar_revert", revert_text, idle);
        let from = motion::mark(ui);
        let hot = idle && resp.hovered();
        let dim = if idle { 1.0 } else { 0.4 };
        let liquid = glass::control(r);
        let classic = liquid.is_none();
        if let Some(shape) = liquid {
            ui.painter().add(shape);
        }
        if hot {
            ui.painter().rect_filled(r, CornerRadius::same(17), p.soft);
        }
        if classic {
            ui.painter().rect_stroke(
                r,
                CornerRadius::same(17),
                Stroke::new(1.0, p.line2.gamma_multiply(dim)),
                StrokeKind::Inside,
            );
        }
        let color = if hot {
            p.text
        } else {
            p.muted.gamma_multiply(dim)
        };
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            revert_text,
            plain.clone(),
            color,
        );
        if idle {
            motion::touch(ui.ctx(), ui.painter(), &resp, r, 17.0, p.text, dark);
            motion::press(ui.ctx(), &resp, r, from, 1.0);
        }
        if resp.clicked() {
            press = Press::Revert;
        }

        // A small pop as the result lands.
        let target = match look {
            Look::Done(_, start) => {
                let t = ease(((now - start) / 0.5) as f32, [0.3, 1.4, 0.5, 1.0]);
                if t < 1.0 {
                    ui.ctx().request_repaint();
                }
                Rect::from_center_size(apply.center(), apply.size() * (0.93 + 0.07 * t))
            }
            _ => apply,
        };
        let (resp, r) = button(ui, target, "apply_bar_apply", label, idle);
        let (fill, ink) = match done {
            Some(Outcome::Ok) => (
                tone.ok,
                if dark {
                    Color32::from_rgb(4, 33, 15)
                } else {
                    Color32::WHITE
                },
            ),
            Some(Outcome::Warn) => (
                tone.warn,
                if dark {
                    Color32::from_rgb(43, 28, 0)
                } else {
                    Color32::WHITE
                },
            ),
            Some(Outcome::Bad) => (
                tone.bad,
                if dark {
                    Color32::from_rgb(45, 7, 7)
                } else {
                    Color32::WHITE
                },
            ),
            None if sending => (tone.off, tone.off_ink),
            None => (
                if resp.hovered() {
                    tone.button_hover
                } else {
                    tone.button
                },
                tone.button_ink,
            ),
        };
        let round = CornerRadius::same((r.height() / 2.0) as u8);
        // While there is something to apply, a ring leaves the button every few seconds (`askRing`).
        if idle && !resp.hovered() && !motion::calm() {
            let t = (now - self.since - 0.9) / 2.8;
            let phase = t.fract() as f32;
            if t >= 0.0 && phase < 0.7 {
                let e = ease(phase / 0.7, [0.0, 0.0, 0.58, 1.0]);
                let spread = 11.0 * e;
                let line = Stroke::new(spread.max(0.5), p.accent.gamma_multiply(0.5 * (1.0 - e)));
                let around = CornerRadius::same((r.height() / 2.0 + spread) as u8);
                ui.painter()
                    .rect_stroke(r.expand(spread), around, line, StrokeKind::Inside);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        let from = motion::mark(ui);
        // Liquid glass: the primary button is accent-tinted glass, until it shows a result.
        let liquid = glass::control(r).filter(|_| done.is_none() && !sending);
        let ink = if liquid.is_some() { p.text } else { ink };
        if let Some(shape) = liquid {
            let keep = if resp.hovered() { 0.52 } else { 0.38 };
            ui.painter().add(shape);
            ui.painter()
                .rect_filled(r, round, tone.button.gamma_multiply(keep));
        } else {
            ui.painter().rect_filled(r, round, fill);
        }
        // A band of light crosses the button as the pointer arrives (`sheen`).
        let swept = motion::since(ui.ctx(), resp.id.with("sheen"), idle && resp.hovered());
        if let Some(t) = swept.filter(|t| *t < 0.7) {
            sheen(
                ui.painter(),
                r,
                ease(t / 0.7, [0.2, 0.7, 0.2, 1.0]),
                p.accent,
            );
            ui.ctx().request_repaint();
        }
        if sending {
            stripes(ui.painter(), r, now);
        }
        let text_at = r.center() + vec2(tick / 2.0, 0.0);
        let text = ui
            .painter()
            .text(text_at, Align2::CENTER_CENTER, label, bold.clone(), ink);
        if let Look::Done(Outcome::Ok, start) = look {
            let at = pos2(text.left() - 16.0, r.center().y);
            // The tick grows as it lands (`tick`).
            let grown = if motion::calm() {
                1.0
            } else {
                ease(((now - start) / 0.4) as f32, [0.3, 1.4, 0.5, 1.0])
            };
            let middle = at + vec2(5.0, 0.0);
            let mark: Vec<Pos2> = [vec2(-5.0, 0.0), vec2(-1.5, 3.5), vec2(5.0, -4.0)]
                .into_iter()
                .map(|v| middle + v * grown)
                .collect();
            ui.painter().add(Shape::line(mark, Stroke::new(2.0, ink)));
        }
        if idle {
            motion::touch(
                ui.ctx(),
                ui.painter(),
                &resp,
                r,
                r.height() / 2.0,
                p.accent,
                dark,
            );
            motion::press(ui.ctx(), &resp, r, from, 1.0);
        }
        if resp.clicked() {
            press = Press::Apply;
        }

        // The link from the computer to the keyboard, while writing and while the result is up.
        if !idle {
            let link =
                Rect::from_min_max(pos2(right - 214.0, bar.top()), pos2(right, bar.bottom()));
            self.transfer(ui, link, p, &tone, done, now);
            right = link.left() - 10.0;
        }

        // The dot and what is going on.
        let dot = pos2(bar.left() + 24.0, bar.center().y);
        let dot_color = match done {
            Some(Outcome::Ok) => tone.ok,
            Some(Outcome::Bad) => tone.bad,
            Some(Outcome::Warn) => tone.warn,
            None => tone
                .warn
                .gamma_multiply(0.65 + 0.35 * (TAU * (now % 1.2) as f32 / 1.2).cos()),
        };
        ui.painter().circle_filled(dot, 4.0, dot_color);
        let mut job = egui::text::LayoutJob::simple_singleline(
            tr(message).to_owned(),
            FontId::proportional(13.5),
            p.text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((right - dot.x - 14.0).max(0.0));
        let galley = ui.painter().layout_job(job);
        let at = pos2(dot.x + 14.0, bar.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, p.text);
        press
    }

    /// Computer, track, keyboard and percentage. The fill is the real progress; the moving
    /// packets only show that data is going.
    fn transfer(
        &self,
        ui: &mut egui::Ui,
        r: Rect,
        p: Pal,
        tone: &Tones,
        done: Option<Outcome>,
        now: f64,
    ) {
        let y = r.center().y;
        let preparing = done.is_none() && self.progress <= 0.0;
        let checking = done.is_none() && self.progress >= 1.0;
        let lit = if done.is_none() { p.accent } else { p.muted };

        let pc = pos2(r.left(), y - 9.0);
        computer(ui.painter(), pc, Stroke::new(1.3, lit));
        let end = pos2(r.right() - 36.0 - 8.0 - 18.0, y - 9.0);
        if done == Some(Outcome::Ok) {
            let mark =
                [(5.0, 12.5), (9.5, 17.0), (19.0, 7.5)].map(|(x, y)| end + vec2(x, y) * 0.75);
            ui.painter()
                .add(Shape::line(mark.to_vec(), Stroke::new(2.0, tone.ok)));
        } else {
            // The keyboard nods while it is receiving.
            let bob = if done.is_none() && !preparing {
                (now as f32 * TAU / 0.9).sin() * 0.5 + 0.5
            } else {
                0.0
            };
            keyboard(
                ui.painter(),
                end + vec2(9.0, 9.0 - bob),
                0.75 * (1.0 + 0.1 * bob),
                Stroke::new(1.3, lit),
            );
        }

        let track = Rect::from_min_max(pos2(r.left() + 26.0, y - 3.0), pos2(end.x - 8.0, y + 3.0));
        let round = CornerRadius::same(3);
        ui.painter().rect(
            track,
            round,
            p.bg,
            Stroke::new(1.0, p.line),
            StrokeKind::Inside,
        );
        let filled = ui.ctx().animate_value_with_time(
            egui::Id::unique("apply_bar_fill"),
            self.progress,
            0.14,
        );
        if filled > 0.0 {
            let part = Rect::from_min_size(track.min, vec2((track.width() * filled).max(6.0), 6.0));
            match done {
                Some(o) => {
                    let color = match o {
                        Outcome::Ok => tone.ok,
                        Outcome::Warn => tone.warn,
                        Outcome::Bad => tone.bad,
                    };
                    ui.painter().rect_filled(part, round, color);
                }
                None => {
                    ui.painter()
                        .rect_filled(part, round, p.accent.gamma_multiply(0.75));
                }
            }
        }
        if done.is_none() {
            let (period, strength) = if preparing { (1.7, 0.55) } else { (1.05, 1.0) };
            let clip = ui.painter().with_clip_rect(track.intersect(ui.clip_rect()));
            for k in 0..3 {
                let mut t = ((now / period + f64::from(k) / 3.0) % 1.0) as f32;
                if checking {
                    t = 1.0 - t; // reading back: the packets come the other way
                }
                let x = track.left() - 20.0 + (track.width() + 20.0) * t;
                let packet = Rect::from_min_max(
                    pos2(x, track.top() + 1.0),
                    pos2(x + 16.0, track.bottom() - 1.0),
                );
                fade(
                    &clip,
                    packet,
                    Color32::from_white_alpha((240.0 * strength) as u8),
                );
            }
        }
        let percent = format!("{}%", (self.progress * 100.0).round());
        let font = FontId::new(12.0, FontFamily::Name("bold".into()));
        ui.painter().text(
            pos2(r.right(), y),
            Align2::RIGHT_CENTER,
            percent,
            font,
            p.text,
        );
    }
}

/// "Unsaved changes to ...", worded as `describeDirty` in the current app.
fn describe(e: &link::Edit) -> &'static str {
    let lighting = e.mode.is_some()
        || e.brightness.is_some()
        || e.speed.is_some()
        || e.color_index.is_some()
        || e.sleep.is_some()
        || e.max_lighting.is_some()
        || !e.keys.is_empty();
    match (lighting, e.palette.is_some()) {
        (true, true) => "Unsaved changes to lighting and colours",
        (true, false) => "Unsaved changes to lighting",
        (false, true) => "Unsaved changes to colours",
        (false, false) => "Unsaved changes",
    }
}

/// The colours the bar needs that the palette does not carry (app.css).
struct Tones {
    ok: Color32,
    warn: Color32,
    bad: Color32,
    button: Color32,
    button_hover: Color32,
    button_ink: Color32,
    off: Color32,
    off_ink: Color32,
}

impl Tones {
    fn new(dark: bool) -> Self {
        let c = |r, g, b| Color32::from_rgb(r, g, b);
        if dark {
            Self {
                ok: c(95, 217, 154),
                warn: c(242, 187, 79),
                bad: c(255, 122, 122),
                button: c(243, 245, 250),
                button_hover: Color32::WHITE,
                button_ink: c(17, 20, 26),
                off: c(93, 100, 117),
                off_ink: c(26, 29, 37),
            }
        } else {
            Self {
                ok: c(20, 138, 74),
                warn: c(178, 112, 0),
                bad: c(211, 48, 63),
                button: c(21, 26, 37),
                button_hover: Color32::BLACK,
                button_ink: Color32::WHITE,
                off: c(201, 207, 219),
                off_ink: c(125, 134, 153),
            }
        }
    }
}

/// The floating surface: a shadow, a fill and a thin ring. In Classic the fill is a tint over a
/// blur of what is behind, or nearly solid with Blur off (so nothing shows through the words).
/// Liquid glass adds its lens and rim.
fn plate(painter: &egui::Painter, rect: Rect, p: Pal, dark: bool, shot: Option<&frost::Shot>) {
    let round = CornerRadius::same(26);
    let shade = if dark {
        Color32::from_black_alpha(128)
    } else {
        Color32::from_rgba_unmultiplied(74, 88, 124, 128)
    };
    let shadow = egui::Shadow {
        offset: [0, 18],
        blur: 44,
        spread: 0,
        color: shade,
    };
    painter.add(shadow.as_shape(rect, round));
    let pop = if dark {
        Color32::from_rgb(31, 35, 43)
    } else {
        Color32::WHITE
    };
    if glass::get().is_some() {
        painter.rect_filled(rect, round, pop.gamma_multiply(0.86));
        painter.add(glass::surface(rect, 26.0));
    } else {
        let keep = if frost::on() {
            // Without a picture of the window (scrolled since), the frosted page stands in.
            painter.add(shot.map_or_else(|| frost::page(rect, 26), |s| s.shape(rect, 26, 1.0)));
            if dark { 0.58 } else { 0.7 }
        } else {
            0.985
        };
        painter.rect_filled(rect, round, pop.gamma_multiply(keep));
        painter.rect_stroke(rect, round, Stroke::new(1.0, p.line2), StrokeKind::Inside);
    }
}

/// The hit area of one of the bar's buttons, and where to draw it. The caller presses and lifts
/// it with `motion::press`.
fn button(
    ui: &mut egui::Ui,
    rect: Rect,
    id: &str,
    label: &str,
    enabled: bool,
) -> (egui::Response, Rect) {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, egui::Id::unique(id), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if !enabled {
        return (resp, rect);
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.has_focus() {
        let ring = Stroke::new(2.0, ui.visuals().selection.bg_fill);
        ui.painter().rect_stroke(
            rect.expand(3.0),
            CornerRadius::same(20),
            ring,
            StrokeKind::Inside,
        );
    }
    (resp, rect)
}

/// Slanted stripes moving along a pill-shaped button while it sends.
fn stripes(painter: &egui::Painter, r: Rect, now: f64) {
    const PERIOD: f32 = 28.0;
    const WIDTH: f32 = 12.0;
    let lean = r.height() * 0.466;
    let pill = pill_outline(r);
    let mut x = r.left() - PERIOD + ((now / 0.7) % 1.0) as f32 * PERIOD;
    while x < r.right() + lean {
        let stripe = [
            pos2(x, r.top()),
            pos2(x + WIDTH, r.top()),
            pos2(x + WIDTH - lean, r.bottom()),
            pos2(x - lean, r.bottom()),
        ];
        let piece = clip_convex(&stripe, &pill);
        if piece.len() > 2 {
            painter.add(Shape::convex_polygon(
                piece,
                Color32::from_white_alpha(41),
                Stroke::NONE,
            ));
        }
        x += PERIOD;
    }
}

/// The clockwise outline of a pill filling `r`.
fn pill_outline(r: Rect) -> Vec<Pos2> {
    let radius = r.height() / 2.0;
    let mut pill = Vec::new();
    for (cx, start) in [(r.right() - radius, -90.0_f32), (r.left() + radius, 90.0)] {
        for i in 0..=12 {
            let a = (start + 15.0 * i as f32).to_radians();
            pill.push(pos2(cx, r.center().y) + vec2(a.cos(), a.sin()) * radius);
        }
    }
    pill
}

/// A soft slanted band of `color` on its way across a pill, `e` of the way from left to right.
fn sheen(painter: &egui::Painter, r: Rect, e: f32, color: Color32) {
    const SLICES: u32 = 10;
    let pill = pill_outline(r);
    let lean = r.height() * 0.176; // the band runs at 100 degrees
    let band = r.width() * 0.4;
    // Its left edge goes from -120% to 260% of the width, past the 30% where the light starts.
    let start = r.left() + r.width() * (-1.2 + 3.8 * e + 0.3);
    for i in 0..SLICES {
        let (a, b) = (i as f32 / SLICES as f32, (i + 1) as f32 / SLICES as f32);
        let strength = 1.0 - ((a + b) - 1.0).abs();
        let slice = [
            pos2(start + band * a + lean, r.top()),
            pos2(start + band * b + lean, r.top()),
            pos2(start + band * b - lean, r.bottom()),
            pos2(start + band * a - lean, r.bottom()),
        ];
        let piece = clip_convex(&slice, &pill);
        if piece.len() > 2 {
            painter.add(Shape::convex_polygon(
                piece,
                color.gamma_multiply(0.5 * strength),
                Stroke::NONE,
            ));
        }
    }
}

/// The part of `shape` inside the convex, clockwise outline `by`.
fn clip_convex(shape: &[Pos2], by: &[Pos2]) -> Vec<Pos2> {
    let mut out = shape.to_vec();
    for i in 0..by.len() {
        let (a, b) = (by[i], by[(i + 1) % by.len()]);
        if a.distance(b) < 0.01 {
            continue;
        }
        let side = |q: Pos2| (b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x);
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (from, to) = (input[j], input[(j + 1) % input.len()]);
            let (s, t) = (side(from), side(to));
            if s >= 0.0 {
                out.push(from);
            }
            if (s >= 0.0) != (t >= 0.0) {
                out.push(from + (to - from) * (s / (s - t)));
            }
        }
    }
    out
}

/// A left-to-right fade from nothing to `color`.
fn fade(painter: &egui::Painter, r: Rect, color: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), Color32::TRANSPARENT);
    m.colored_vertex(r.right_top(), color);
    m.colored_vertex(r.right_bottom(), color);
    m.colored_vertex(r.left_bottom(), Color32::TRANSPARENT);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(m));
}

/// The monitor icon, 24 units drawn at 18 points.
fn computer(painter: &egui::Painter, at: Pos2, stroke: Stroke) {
    let q = |x: f32, y: f32| at + vec2(x, y) * 0.75;
    let screen = Rect::from_min_max(q(3.0, 4.5), q(21.0, 16.0));
    painter.rect_stroke(screen, CornerRadius::same(2), stroke, StrokeKind::Middle);
    painter.line_segment([q(8.5, 20.0), q(15.5, 20.0)], stroke);
    painter.line_segment([q(12.0, 16.0), q(12.0, 20.0)], stroke);
}

/// The keyboard icon, 24 units around `center`.
fn keyboard(painter: &egui::Painter, center: Pos2, unit: f32, stroke: Stroke) {
    let q = |x: f32, y: f32| center + vec2(x - 12.0, y - 12.0) * unit;
    painter.rect_stroke(
        Rect::from_min_max(q(2.0, 6.0), q(22.0, 18.0)),
        CornerRadius::same(2),
        stroke,
        StrokeKind::Middle,
    );
    for x in [6.0, 10.0, 14.0, 18.0] {
        painter.circle_filled(q(x, 10.0), 0.9, stroke.color);
    }
    painter.line_segment([q(7.0, 14.0), q(17.0, 14.0)], stroke);
}

/// CSS `cubic-bezier(x1, y1, x2, y2)` at time `x`.
pub fn ease(x: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let curve = |t: f32, a: f32, b: f32| {
        3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        if curve(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve((lo + hi) / 2.0, y1, y2)
}
