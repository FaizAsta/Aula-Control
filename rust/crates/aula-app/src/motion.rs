//! The current app's animations (css/motion.css, js/classic-motion.js, js/glass-motion.js,
//! js/glide.js and the home screens), drawn with egui. With Windows' animation effects
//! turned off, nothing moves.

use crate::applybar::{Outcome, ease};
use crate::i18n::tr;
use crate::{Pal, glass, rise, soft, spring};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, LayerId, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, TextureId, Vec2,
    emath::TSTransform, epaint::Vertex, layers::ShapeIdx, pos2, vec2,
};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------- reduced motion

static CALM: AtomicBool = AtomicBool::new(false);

/// Whether animations are turned off.
pub fn calm() -> bool {
    CALM.load(Ordering::Relaxed)
}

/// Reads Windows' "Animation effects" switch again.
pub fn read_system() {
    CALM.store(!animations_on(), Ordering::Relaxed);
}

#[cfg(windows)]
fn animations_on() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, value: u32, data: *mut i32, flags: u32) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut on = 1i32;
    // SAFETY: for this action `data` is a BOOL (an i32), and it outlives the call.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on, 0) };
    ok == 0 || on != 0
}

#[cfg(not(windows))]
fn animations_on() -> bool {
    true
}

// ---------------------------------------------------------------- moving what was painted

/// A place in a layer's paint list, to move what is painted after it.
#[derive(Clone, Copy)]
pub struct Mark {
    layer: LayerId,
    from: usize,
    clip: Rect,
}

pub fn mark(ui: &egui::Ui) -> Mark {
    let layer = ui.layer_id();
    let from = ui.ctx().graphics_mut(|g| g.get_mut(layer).map_or(0, |list| list.all_entries().len()));
    Mark { layer, from, clip: ui.clip_rect() }
}

/// Shows what was painted since `from` sized by `scale` about `pivot` and moved by `offset`.
/// Layout and what can be clicked stay where they are.
pub fn shift(ctx: &egui::Context, from: Mark, offset: Vec2, scale: f32, pivot: Pos2) {
    if offset == Vec2::ZERO && scale == 1.0 {
        return;
    }
    let t = TSTransform::new(pivot.to_vec2() * (1.0 - scale) + offset, scale);
    ctx.graphics_mut(|g| {
        let Some(list) = g.get_mut(from.layer) else { return };
        let count = list.all_entries().len();
        for i in from.from..count {
            list.mutate_shape(ShapeIdx(i), |clipped| {
                clipped.shape.transform(t);
                clipped.clip_rect = (t * clipped.clip_rect).intersect(from.clip);
            });
        }
    });
}

/// Runs `add`, then shows what it painted moved, sized and faded.
pub fn moved<R>(
    ui: &mut egui::Ui,
    offset: Vec2,
    scale: f32,
    pivot: Pos2,
    alpha: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let from = mark(ui);
    let out = ui
        .scope(|ui| {
            if alpha < 1.0 {
                ui.multiply_opacity(alpha.max(0.0));
            }
            add(ui)
        })
        .inner;
    shift(ui.ctx(), from, offset, scale, pivot);
    out
}

// ---------------------------------------------------------------- entrances

thread_local! {
    /// When the page on show came up, and how many of its cards have been drawn this frame.
    static SCENE: Cell<(f64, u32)> = const { Cell::new((0.0, 0)) };
}

/// Starts a frame of the page that came up at `since`.
pub fn scene(since: f64) {
    SCENE.set((since, 0));
}

/// The delay of the next card of the page (`riseIn`: .03, .10, .17, .24, .31 s).
pub fn next_delay() -> f32 {
    let (since, n) = SCENE.get();
    SCENE.set((since, n + 1));
    0.03 + 0.07 * n.min(4) as f32
}

/// How far something that comes in `delay` seconds after `since` has arrived: 0 to 1.
pub fn arrive_from(ctx: &egui::Context, since: f64, delay: f32) -> f32 {
    let t = (ctx.input(|i| i.time) - since) as f32 - delay;
    if calm() || t >= 0.7 {
        return 1.0;
    }
    ctx.request_repaint();
    rise(t, 13.0, 0.9)
}

/// `arrive_from` the moment the page on show came up.
pub fn arrive(ctx: &egui::Context, delay: f32) -> f32 {
    arrive_from(ctx, SCENE.get().0, delay)
}

// ---------------------------------------------------------------- press and hover

/// 0 to 1 as the pointer comes to rest on `resp`.
pub fn hover(ctx: &egui::Context, resp: &egui::Response) -> f32 {
    let goal = if resp.hovered() { 1.0 } else { 0.0 };
    spring(ctx, resp.id.with("hover"), 0.0, goal, 22.0, 0.95).0
}

/// The press and hover reaction of a control, applied to everything painted since `from`:
/// Classic squeezes in and rebounds, Liquid glass swells and wobbles. `lift` raises the
/// control under the pointer.
pub fn press(ctx: &egui::Context, resp: &egui::Response, rect: Rect, from: Mark, lift: f32) {
    if calm() {
        return;
    }
    let glass = glass::get().is_some();
    let long = rect.width().max(rect.height()).max(1.0);
    let held = if glass { (1.0 + 6.0 / long).clamp(1.02, 1.12) } else { (1.0 - 5.0 / long).clamp(0.9, 0.985) };
    let (goal, w, z) = match (resp.is_pointer_button_down_on(), glass) {
        (true, _) => (held, 41.9, 0.86),
        (false, true) => (1.0, 12.57, 0.5),
        (false, false) => (1.0, 14.96, 0.35),
    };
    let (scale, _) = spring(ctx, resp.id.with("press"), 1.0, goal, w, z);
    let up = if lift == 0.0 { 0.0 } else { lift * hover(ctx, resp) };
    shift(ctx, from, vec2(0.0, -up), scale, rect.center());
}

/// A round light around `at`, cut to a rounded box: `stops` are (distance, colour), the
/// first at distance 0.
pub fn halo(painter: &Painter, rect: Rect, radius: f32, mut at: Pos2, stops: &[(f32, Color32)]) {
    const RAYS: u32 = 40;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let outside = |p: Pos2| {
        let d = p - rect.center();
        let q = vec2(d.x.abs() - (rect.width() / 2.0 - r), d.y.abs() - (rect.height() / 2.0 - r));
        vec2(q.x.max(0.0), q.y.max(0.0)).length() + q.x.max(q.y).min(0.0) - r
    };
    for _ in 0..24 {
        if outside(at) <= -0.5 {
            break;
        }
        at += (rect.center() - at) * 0.2;
    }
    let colour = |d: f32| {
        let next = stops.iter().position(|s| s.0 >= d).unwrap_or(stops.len() - 1).max(1);
        let (a, b) = (stops[next - 1], stops[next]);
        a.1.lerp_to_gamma(b.1, ((d - a.0) / (b.0 - a.0).max(0.001)).clamp(0.0, 1.0))
    };
    let rings = stops.len() as u32 - 1;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(at, stops[0].1);
    for i in 0..RAYS {
        let angle = i as f32 / RAYS as f32 * std::f32::consts::TAU;
        let dir = vec2(angle.cos(), angle.sin());
        // How far this ray goes before it leaves the box.
        let (mut near, mut far) = (0.0_f32, rect.width() + rect.height());
        for _ in 0..16 {
            let mid = (near + far) / 2.0;
            if outside(at + dir * mid) <= 0.0 {
                near = mid;
            } else {
                far = mid;
            }
        }
        for stop in &stops[1..] {
            let d = stop.0.min(near);
            mesh.colored_vertex(at + dir * d, colour(d));
        }
    }
    for i in 0..RAYS {
        let (a, b) = (1 + i * rings, 1 + (i + 1) % RAYS * rings);
        mesh.add_triangle(0, a, b);
        for k in 0..rings - 1 {
            mesh.add_triangle(a + k, a + k + 1, b + k);
            mesh.add_triangle(b + k, a + k + 1, b + k + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// What a click leaves on a control's face: a ripple from the pointer (Classic), or a light
/// under the pointer while it is held (Liquid glass). Call after painting the face.
pub fn touch(
    ctx: &egui::Context,
    painter: &Painter,
    resp: &egui::Response,
    rect: Rect,
    radius: f32,
    tint: Color32,
    dark: bool,
) {
    if calm() {
        return;
    }
    let glass = glass::get().is_some();
    let id = resp.id.with("touch");
    let now = ctx.input(|i| i.time);
    let down = resp.is_pointer_button_down_on();
    let (was, mut start, mut at) =
        ctx.data(|d| d.get_temp::<(bool, f64, Pos2)>(id)).unwrap_or((false, -10.0, rect.center()));
    // A click quicker than a frame never shows as held.
    let began = !was && (down || (resp.clicked() && now - start > 0.3));
    if began {
        start = now;
    }
    if (began || (glass && down))
        && let Some(p) = resp.interact_pointer_pos()
    {
        at = p;
    }
    ctx.data_mut(|d| d.insert_temp(id, (down, start, at)));
    if glass {
        let goal = if down { 1.0 } else { 0.0 };
        let level = ctx.animate_value_with_time(id.with("light"), goal, if down { 0.14 } else { 0.46 });
        if level <= 0.001 {
            return;
        }
        let r = (rect.width().max(rect.height()) * 0.85).clamp(46.0, 150.0);
        let (middle, ring) = if dark { (0.24, 0.08) } else { (0.7, 0.28) };
        let white = |a: f32| Color32::from_white_alpha((a * level * 255.0) as u8);
        halo(painter, rect, radius, at, &[(0.0, white(middle)), (r * 0.46, white(ring)), (r, Color32::TRANSPARENT)]);
        return;
    }
    let t = (now - start) as f32 / 0.62;
    if t >= 1.0 {
        return;
    }
    ctx.request_repaint();
    let corners = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()];
    let far = corners.iter().map(|c| c.distance(at)).fold(0.0, f32::max);
    let grown = far * (0.12 + 0.88 * ease(t, [0.2, 0.7, 0.2, 1.0]));
    let color = tint.gamma_multiply(0.34 * (1.0 - t));
    let stops = [(0.0, color), (grown * 0.7, color.gamma_multiply(0.75)), (grown, Color32::TRANSPARENT)];
    halo(painter, rect, radius, at, &stops);
}

// ---------------------------------------------------------------- popups

/// When something that was not on screen in the last frame came up.
pub fn appeared(ctx: &egui::Context, id: egui::Id) -> f64 {
    let (frame, now) = (ctx.cumulative_frame_nr(), ctx.input(|i| i.time));
    let (last, start) = ctx.data(|d| d.get_temp::<(u64, f64)>(id)).unwrap_or((frame, now));
    let start = if frame > last + 1 { now } else { start };
    ctx.data_mut(|d| d.insert_temp(id, (frame, start)));
    start
}

/// egui's own button with the app's press and ripple, where there is no palette at hand.
pub fn button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let from = mark(ui);
    let resp = ui.button(label);
    let (tint, dark) = (ui.visuals().selection.bg_fill, ui.visuals().dark_mode);
    let radius = resp.rect.height() / 2.0;
    touch(ui.ctx(), ui.painter(), &resp, resp.rect, radius, tint, dark);
    press(ui.ctx(), &resp, resp.rect, from, 0.0);
    resp
}

// ---------------------------------------------------------------- choosing

/// Seconds since `on` last became true while on screen.
pub fn since(ctx: &egui::Context, id: egui::Id, on: bool) -> Option<f32> {
    let now = ctx.input(|i| i.time);
    let (was, mut start) = ctx.data(|d| d.get_temp::<(bool, f64)>(id)).unwrap_or((on, -10.0));
    if on && !was {
        start = now;
    }
    ctx.data_mut(|d| d.insert_temp(id, (on, start)));
    (on && !calm() && start >= 0.0).then_some((now - start) as f32)
}

/// The little bounce of what has just been chosen: from `from` through `over` to 1 in 0.4 s.
pub fn pop(ctx: &egui::Context, id: egui::Id, on: bool, from: f32, over: f32) -> f32 {
    let Some(t) = since(ctx, id, on).map(|s| s / 0.4).filter(|t| *t < 1.0) else { return 1.0 };
    ctx.request_repaint();
    if t < 0.4 { from + (over - from) * soft(0.0, 0.4, t) } else { over + (1.0 - over) * soft(0.4, 1.0, t) }
}

/// The ring that leaves an effect tile as it is chosen.
pub fn burst(ctx: &egui::Context, painter: &Painter, id: egui::Id, on: bool, rect: Rect, radius: f32, color: Color32) {
    let Some(t) = since(ctx, id, on).filter(|t| *t < 0.65) else { return };
    ctx.request_repaint();
    let e = ease(t / 0.65, [0.2, 0.7, 0.2, 1.0]);
    let spread = 16.0 * e;
    let line = Stroke::new(spread.max(0.5), color.gamma_multiply(0.65 * (1.0 - e)));
    let round = CornerRadius::same((radius + spread) as u8);
    painter.rect_stroke(rect.expand(spread), round, line, StrokeKind::Inside);
}

/// A soft glow around the outside of a box.
pub fn aura(painter: &Painter, rect: Rect, radius: f32, color: Color32, strength: f32) {
    for k in 0..6 {
        let out = k as f32 * 2.0 + 1.0;
        let fade = (1.0 - k as f32 / 6.0).powi(2);
        let line = Stroke::new(2.0, color.gamma_multiply(strength * fade));
        painter.rect_stroke(rect.expand(out), CornerRadius::same((radius + out) as u8), line, StrokeKind::Middle);
    }
}

/// A picture turned by `angle` (radians) and sized by `scale` about its middle.
pub fn turned(painter: &Painter, texture: TextureId, rect: Rect, angle: f32, scale: f32, tint: Color32) {
    let (sin, cos) = angle.sin_cos();
    let mut mesh = Mesh::with_texture(texture);
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let v = vec2((x - 0.5) * rect.width(), (y - 0.5) * rect.height()) * scale;
        let pos = rect.center() + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
        mesh.vertices.push(Vertex { pos, uv: pos2(x, y), color: tint });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

// ---------------------------------------------------------------- the devices screens

/// When the keyboard a carousel shows changes: the one that is leaving, how far the change
/// has got (0 to 1) and which way it goes.
pub fn swipe(ctx: &egui::Context, id: egui::Id, index: usize, count: usize) -> Option<(usize, f32, f32)> {
    let now = ctx.input(|i| i.time);
    let (mut last, mut before, mut start) =
        ctx.data(|d| d.get_temp::<(usize, usize, f64)>(id)).unwrap_or((index, index, -10.0));
    if last != index {
        (before, last, start) = (last, index, now);
    }
    ctx.data_mut(|d| d.insert_temp(id, (last, before, start)));
    let t = (now - start) as f32 / 0.42;
    if calm() || t >= 1.0 || before >= count {
        return None;
    }
    ctx.request_repaint();
    // The short way round.
    let dir = if (index + count - before) % count <= count / 2 { 1.0 } else { -1.0 };
    Some((before, ease(t, [0.25, 0.1, 0.25, 1.0]), dir))
}

/// The keyboard picture gliding between the devices screen and the preview (glide.js).
#[derive(Clone, Copy)]
pub struct Flight {
    pub from: Rect,
    pub since: f64,
}

/// Draws the copy of the picture on its way to `to`, and returns how much of what is at `to`
/// should show already. 1 when nothing is flying. `dress` paints what goes on the picture (the
/// key legends).
pub fn flight(
    ctx: &egui::Context,
    flight: Option<Flight>,
    to: Rect,
    texture: TextureId,
    dress: impl FnOnce(&Painter, Rect),
) -> f32 {
    let Some(Flight { from, since }) = flight else { return 1.0 };
    let t = (ctx.input(|i| i.time) - since) as f32;
    if calm() || !(0.0..1.0).contains(&t) {
        return 1.0;
    }
    ctx.request_repaint();
    let e = ease(t / 0.82, [0.45, 0.05, 0.2, 1.0]);
    let at = Rect::from_min_max(from.min + (to.min - from.min) * e, from.max + (to.max - from.max) * e);
    let copy = 1.0 - ((t - 0.71) / 0.29).clamp(0.0, 1.0);
    let mut painter = ctx.layer_painter(LayerId::new(egui::Order::Foreground, egui::Id::unique("keyboard_flight")));
    painter.multiply_opacity(copy);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture, at, uv, Color32::WHITE);
    dress(&painter, at);
    ((t - 0.64) / 0.26).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------- data going to the keyboard

/// What the keyboard link is doing (`data-link` in motion.js).
#[derive(Clone, Copy, PartialEq)]
pub enum Link {
    Idle,
    Sending,
    Reading,
    Done(Outcome),
}

impl Link {
    fn moving(self) -> bool {
        matches!(self, Link::Sending | Link::Reading)
    }
}

fn tone(outcome: Outcome) -> Color32 {
    match outcome {
        Outcome::Ok => Color32::from_rgb(95, 217, 154),
        Outcome::Warn => Color32::from_rgb(242, 187, 79),
        Outcome::Bad => Color32::from_rgb(255, 122, 122),
    }
}

/// Behind the keyboard: a scan line, signal rings and streaks while it is written (and the
/// same in reverse while it is read back), then a ring. `age` counts from the state's start.
pub fn transfer(ctx: &egui::Context, painter: &Painter, stage: Rect, link: Link, age: f32, glow: Color32, dark: bool) {
    if calm() || link == Link::Idle {
        return;
    }
    let (w, h) = (stage.width(), stage.height());
    let middle = pos2(stage.center().x, stage.top() + h * 0.46);
    let ring = |scale: f32, radius: u8, line: Stroke| {
        let r = Rect::from_center_size(middle, vec2(w * 0.46, h * 0.62) * scale);
        painter.rect_stroke(r, CornerRadius::same(radius), line, StrokeKind::Middle);
    };
    if let Link::Done(outcome) = link {
        let t = age / 0.85;
        if t < 1.0 {
            ctx.request_repaint();
            let e = ease(t, [0.2, 0.7, 0.2, 1.0]);
            ring(0.92 + 0.4 * e, 26, Stroke::new(2.0, tone(outcome).gamma_multiply(0.9 * (1.0 - e))));
        }
        return;
    }
    ctx.request_repaint();
    let reading = link == Link::Reading;

    let e = ease((age / 1.5).fract(), [0.5, 0.0, 0.5, 1.0]);
    let along = if reading { 1.0 - e } else { e };
    let (width, left) = (w * 0.14, stage.left() + w * (-0.16 + 1.2 * along));
    let (soft_part, front) = if dark { (0.1, 0.28) } else { (0.18, 0.34) };
    let mut scan = Mesh::default();
    for (at, strength) in [(0.0, 0.0), (0.5, soft_part), (0.92, front), (1.0, 0.0)] {
        let x = left + width * if reading { 1.0 - at } else { at };
        let color = glow.gamma_multiply(strength);
        scan.colored_vertex(pos2(x, stage.top()), color);
        scan.colored_vertex(pos2(x, stage.bottom()), color);
    }
    for k in 0..3 {
        let i = k * 2;
        scan.add_triangle(i, i + 1, i + 2);
        scan.add_triangle(i + 1, i + 3, i + 2);
    }
    painter.add(egui::Shape::mesh(scan));

    for delay in [0.0, 0.9] {
        if age < delay {
            continue;
        }
        let mut t = ((age - delay) / 1.8).fract();
        if reading {
            t = 1.0 - t;
        }
        let strength = if t < 0.25 { t / 0.25 } else { (1.0 - t) / 0.75 };
        let e = ease(t, [0.2, 0.6, 0.3, 1.0]);
        ring(0.82 + 0.53 * e, 20, Stroke::new(1.5, glow.gamma_multiply(0.51 * strength)));
    }

    let lanes = [(0.24, 0.0), (0.37, 0.35), (0.50, 0.7), (0.63, 0.15), (0.76, 0.5)];
    for (k, (y, delay)) in lanes.into_iter().enumerate() {
        if age < delay {
            continue;
        }
        let t = ((age - delay) / 1.2).fract();
        let e = ease(t, [0.4, 0.0, 0.6, 1.0]);
        // Every other streak comes from the right. Sending flies in, reading flies out.
        let right = k % 2 == 1;
        let lane = w * 0.11;
        let travel = if reading { 0.36 - 0.48 * e } else { -0.12 + 0.48 * e };
        let x = if right { stage.right() - lane - travel * w } else { stage.left() + travel * w };
        let strength = (t / 0.15).min((1.0 - t) / 0.3).clamp(0.0, 1.0);
        let head = glow.gamma_multiply(strength);
        // The bright end leads.
        let (from, to) = if right == reading { (Color32::TRANSPARENT, head) } else { (head, Color32::TRANSPARENT) };
        let y = stage.top() + h * y;
        let mut streak = Mesh::default();
        streak.colored_vertex(pos2(x, y - 1.0), from);
        streak.colored_vertex(pos2(x, y + 1.0), from);
        streak.colored_vertex(pos2(x + lane, y - 1.0), to);
        streak.colored_vertex(pos2(x + lane, y + 1.0), to);
        streak.add_triangle(0, 1, 2);
        streak.add_triangle(1, 3, 2);
        painter.add(egui::Shape::mesh(streak));
    }
}

/// The status bar's chip for the link: three bars while data moves, then the result.
pub fn link_chip(ui: &egui::Ui, p: Pal, x: f32, cy: f32, link: Link, age: f32, glow: Color32) {
    let (text, color) = match link {
        Link::Idle => return,
        Link::Sending => (tr("Sending"), glow),
        Link::Reading => (tr("Reading"), glow),
        Link::Done(o) => {
            let text = match o {
                Outcome::Ok => tr("Done"),
                Outcome::Warn => tr("Check result"),
                Outcome::Bad => tr("Failed"),
            };
            (text, tone(o))
        }
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(11.5), color);
    let extra = if link.moving() { 16.0 } else { 0.0 };
    let w = galley.size().x + 20.0 + extra;
    // It pops in (`cardIn`).
    let grow = if calm() { 1.0 } else { rise(age, 24.0, 0.6) };
    if grow < 0.99 {
        ui.ctx().request_repaint();
    }
    let r = Rect::from_center_size(pos2(x + w / 2.0, cy), vec2(w, 22.0) * (0.85 + 0.15 * grow));
    let painter = ui.painter();
    painter.rect(r, CornerRadius::same(11), p.bg.gamma_multiply(0.78), Stroke::new(1.0, color.gamma_multiply(0.5)), StrokeKind::Inside);
    let mut at = x + 10.0;
    if link.moving() {
        for k in 0..3 {
            let mut phase = ((age - k as f32 * 0.15) / 0.8).rem_euclid(1.0);
            if link == Link::Reading {
                phase = 1.0 - phase;
            }
            let tall = if calm() { 0.65 } else { 0.65 - 0.35 * (phase * std::f32::consts::TAU).cos() };
            let bar = Rect::from_min_max(pos2(at + k as f32 * 4.5, cy + 5.5 - 11.0 * tall), pos2(at + k as f32 * 4.5 + 2.5, cy + 5.5));
            painter.rect_filled(bar, 1.0, color);
        }
        at += extra;
    }
    painter.galley(pos2(at, cy - galley.size().y / 2.0), galley, color);
}

/// The connection dot beating while data moves.
pub fn ping(ctx: &egui::Context, painter: &Painter, center: Pos2, color: Color32, link: Link) {
    if calm() || !link.moving() {
        return;
    }
    let t = (ctx.input(|i| i.time) / 0.8).fract() as f32;
    painter.circle_filled(center, 4.0 * (1.0 + 1.6 * t), color.gamma_multiply(0.5 * (1.0 - t)));
    ctx.request_repaint();
}

// ---------------------------------------------------------------- Classic <-> Liquid glass

/// Where a screenshot lands once the window's pixels have been read.
type Arrival = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

/// The cross-fade when the UI style changes: the old look stays up until a picture of it has
/// arrived, then the picture fades off the new one.
#[derive(Default)]
pub struct Dissolve {
    shown: Option<usize>,
    waiting: Option<(f64, Arrival)>,
    old: Option<(egui::TextureHandle, f64)>,
}

impl Dissolve {
    /// Takes the chosen style and returns the one to draw this frame with.
    pub fn style(&mut self, ctx: &egui::Context, chosen: usize) -> usize {
        let Some(shown) = self.shown else {
            self.shown = Some(chosen);
            return chosen;
        };
        if chosen == shown {
            self.waiting = None;
            return shown;
        }
        if calm() {
            self.shown = Some(chosen);
            return chosen;
        }
        let now = ctx.input(|i| i.time);
        match self.waiting.clone() {
            None => {
                let arrival = Arrival::default();
                let to = arrival.clone();
                ctx.request_screenshot(move |image| {
                    if let Ok(mut landed) = to.lock() {
                        *landed = Some(image);
                    }
                });
                self.waiting = Some((now, arrival));
            }
            Some((asked, arrival)) => {
                let image = arrival.lock().ok().and_then(|mut landed| landed.take());
                if image.is_some() || now - asked > 0.4 {
                    self.old = image.map(|image| {
                        let picture = (*image).clone();
                        (ctx.load_texture("old-style", picture, egui::TextureOptions::LINEAR), now)
                    });
                    self.waiting = None;
                    self.shown = Some(chosen);
                    return chosen;
                }
            }
        }
        ctx.request_repaint();
        shown
    }

    /// Lays the old picture over the new look while it fades. Call after all painting.
    pub fn draw(&mut self, ctx: &egui::Context) {
        let Some((texture, start)) = self.old.clone() else { return };
        let t = (ctx.input(|i| i.time) - start) as f32 / 0.65;
        if t >= 1.0 {
            self.old = None;
            return;
        }
        let alpha = 1.0 - ease(t, [0.32, 0.72, 0.0, 1.0]);
        let painter = ctx.layer_painter(LayerId::new(egui::Order::Foreground, egui::Id::unique("style_dissolve")));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(texture.id(), ctx.content_rect(), uv, Color32::WHITE.gamma_multiply(alpha));
        ctx.request_repaint();
    }
}
