#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod applybar;
mod boards;
mod frost;
mod gif;
mod glass;
mod i18n;
mod i18n_ru;
mod link;
mod preview;
mod settings;

use boards::{BOARDS, Board, Effect};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Margin, Rect, RichText, Sense, Stroke,
    pos2, vec2,
};
use i18n::{tr, trf};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::task::Poll;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Set by build.yml. Plain text, so Cargo's version rules don't apply to it.
const VERSION: &str = match option_env!("AULA_VERSION") {
    Some(v) => v,
    None => "dev",
};

const SWATCHES: [u32; 9] = [
    0xffffff, 0xff2d2d, 0xff7a00, 0xffd400, 0x00d26a, 0x00e5ff, 0x2f5bff, 0x8a2be2, 0xff2fa0,
];

/// The colours of the current app's Classic style (app.css).
#[derive(Clone, Copy)]
struct Pal {
    bg: Color32,
    surface: Color32,
    surface2: Color32,
    raise: Color32,
    line: Color32,
    line2: Color32,
    text: Color32,
    muted: Color32,
    soft: Color32,
    hi: Color32,
    blue: Color32,
    ok: Color32,
    accent: Color32,
}

fn pal(dark: bool) -> Pal {
    let c = |r, g, b| Color32::from_rgb(r, g, b);
    let blue = c(59, 133, 247);
    let ok = c(95, 217, 154);
    if dark {
        Pal {
            bg: c(15, 17, 21),
            surface: c(23, 26, 32),
            surface2: c(31, 35, 43),
            raise: c(42, 47, 58),
            line: Color32::from_white_alpha(18),
            line2: Color32::from_white_alpha(38),
            text: c(238, 240, 245),
            muted: c(146, 152, 169),
            soft: Color32::from_white_alpha(13),
            hi: Color32::from_white_alpha(28),
            blue,
            ok,
            accent: blue,
        }
    } else {
        Pal {
            bg: c(232, 236, 243),
            surface: c(255, 255, 255),
            surface2: c(243, 245, 250),
            raise: c(223, 228, 238),
            line: Color32::from_black_alpha(23),
            line2: Color32::from_black_alpha(46),
            text: c(19, 24, 36),
            muted: c(86, 96, 116),
            soft: Color32::from_black_alpha(13),
            hi: Color32::from_black_alpha(28),
            blue,
            ok,
            accent: blue,
        }
    }
}

fn visuals(p: Pal, dark: bool) -> egui::Visuals {
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.selection.bg_fill = p.blue;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(11);
        w.fg_stroke = Stroke::new(1.0, p.text);
    }
    v.widgets.inactive.bg_fill = p.raise;
    v.widgets.inactive.weak_bg_fill = p.raise;
    v.widgets.hovered.weak_bg_fill = p.surface2;
    v
}

// Motion, after classic-motion.css. Springs are (natural frequency, damping ratio), fitted to its curves.

/// A damped spring kept per id: returns position and speed.
fn spring(ctx: &egui::Context, id: egui::Id, from: f32, to: f32, w: f32, z: f32) -> (f32, f32) {
    let now = ctx.input(|i| i.time);
    let (mut x, mut v, last) = ctx.data(|d| d.get_temp::<(f32, f32, f64)>(id)).unwrap_or((from, 0.0, now));
    // After resting, the first step is one frame, not the whole idle time.
    let mut dt = (now - last).min(if v == 0.0 { 1.0 / 60.0 } else { 0.05 }) as f32;
    while dt > 0.0 {
        let h = dt.min(0.004);
        v += (w * w * (to - x) - 2.0 * z * w * v) * h;
        x += v * h;
        dt -= h;
    }
    if (to - x).abs() < 0.002 && v.abs() < 0.02 {
        (x, v) = (to, 0.0);
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (x, v, now)));
    (x, v)
}

/// The selection highlight: springs to cell `index`, stretching along the way and squashing across.
fn glide(ctx: &egui::Context, id: egui::Id, index: usize, first: Rect, step: f32) -> Rect {
    let (at, v) = spring(ctx, id, index as f32, index as f32, 12.5, 0.85);
    let s = (v.abs() / 8.0).min(1.0);
    let r = first.translate(vec2(at * step, 0.0));
    Rect::from_center_size(r.center(), vec2(r.width() * (1.0 + 0.25 * s), r.height() * (1.0 - 0.14 * s)))
}

/// A page slides in from the side it lies on (`cmPage`).
fn turn(ui: &mut egui::Ui, id: &str, index: usize, add: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::new(id);
    let now = ui.input(|i| i.time);
    let (mut last, mut start, mut dir) = ui.data(|d| d.get_temp::<(usize, f64, f32)>(id)).unwrap_or((index, -10.0, 1.0));
    if last != index {
        dir = if index > last { 1.0 } else { -1.0 };
        (last, start) = (index, now);
    }
    ui.data_mut(|d| d.insert_temp(id, (last, start, dir)));
    let t = (now - start) as f32;
    let mut dx = 0.0;
    if t < 0.6 {
        dx = dir * 48.0 * (1.0 + 12.8 * t) * (-12.8 * t).exp();
        ui.ctx().request_repaint();
    }
    let rect = ui.available_rect_before_wrap().translate(vec2(dx, 0.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), add);
}

/// Under a Classic control that sits on the background picture: the picture blurred, then the
/// control's own colour. Paints nothing and returns false without a picture or with Blur off.
fn frosted(painter: &egui::Painter, rect: Rect, radius: u8, tint: Color32) -> bool {
    if !frost::picture() {
        return false;
    }
    painter.add(frost::page(rect, radius));
    painter.rect_filled(rect, CornerRadius::same(radius), tint);
    true
}

/// A header pill: glass, frosted over a background picture, or a plain soft plate.
fn header_plate(painter: &egui::Painter, rect: Rect, radius: u8, p: Pal) {
    if frosted(painter, rect, radius, p.surface.gamma_multiply(0.7)) {
        painter.rect_stroke(rect, CornerRadius::same(radius), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    } else {
        glass::plate(painter, rect, radius, p.soft);
    }
}

/// A rounded, slightly see-through group like `.group` in the current app
/// (a glass surface when Liquid glass is on).
fn group(ui: &mut egui::Ui, p: Pal, add: impl FnOnce(&mut egui::Ui)) {
    let glass_on = glass::get().is_some();
    let slot = ui.painter().add(egui::Shape::Noop);
    let blurred = frost::picture();
    // As in the current app, a card over a picture keeps a little more of its own colour.
    let keep = if blurred { 0.7 } else { 0.58 };
    let fill = if glass_on { Color32::TRANSPARENT } else { p.surface.gamma_multiply(keep) };
    let edge = if glass_on { Stroke::NONE } else { Stroke::new(1.0, p.line) };
    let shown = egui::Frame::new()
        .fill(fill)
        .stroke(edge)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    if glass_on {
        ui.painter().set(slot, glass::surface(shown.response.rect, 20.0));
    } else if blurred {
        ui.painter().set(slot, frost::page(shown.response.rect, 20));
    }
    ui.add_space(14.0);
}

fn card(ui: &mut egui::Ui, p: Pal, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    group(ui, p, |ui| {
        ui.label(RichText::new(tr(title)).strong().size(14.0));
        ui.add_space(8.0);
        add(ui);
    });
}

/// Segmented control, as `.seg` in app.css: equal cells, a sliding highlight, never wider
/// than its own size (even inside a right-aligned row).
fn pills(ui: &mut egui::Ui, p: Pal, current: &mut usize, items: &[(usize, &str)]) {
    let font = FontId::proportional(13.0);
    let widest = items
        .iter()
        .map(|(_, l)| ui.painter().layout_no_wrap(tr(l).to_owned(), font.clone(), p.text).size().x)
        .fold(0.0, f32::max);
    let n = items.len() as f32;
    // `.seg-theme` is 252 wide.
    let min = if matches!(items[0].1, "Dark" | "Classic") { 252.0 } else { 0.0 };
    let total = (n * (widest + 24.0) + 4.0 * (n - 1.0) + 8.0).max(min);
    let cell = (total - 8.0 - 4.0 * (n - 1.0)) / n;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 42.0), Sense::hover());
    let back = if frosted(ui.painter(), rect, 13, p.bg.gamma_multiply(0.7)) { Color32::TRANSPARENT } else { p.bg };
    ui.painter().rect(rect, CornerRadius::same(13), back, Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    let at = |i: f32| Rect::from_min_size(rect.min + vec2(4.0 + i * (cell + 4.0), 4.0), vec2(cell, 34.0));
    let chosen = items.iter().position(|(id, _)| id == current);
    if let Some(i) = chosen {
        let lit = glide(ui.ctx(), ui.id().with(("seg_at", items[0].1)), i, at(0.0), cell + 4.0);
        let edge = Stroke::new(1.0, p.accent.gamma_multiply(0.6));
        ui.painter().rect(lit, CornerRadius::same(9), p.accent.gamma_multiply(0.2), edge, egui::StrokeKind::Inside);
    }
    for (i, (id, label)) in items.iter().enumerate() {
        let r = at(i as f32);
        let resp = ui.interact(r, ui.id().with(("pill", *id, *label)), Sense::click());
        let color = if chosen == Some(i) { p.hi } else if resp.hovered() { p.text } else { p.muted };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, tr(label), font.clone(), color);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *current = *id;
        }
    }
}

/// The drop-down's opening, measured frame by frame from a recording of an iOS menu:
/// A damped spring from 0 to 1: `w` is how quick it is, `z` how little it bounces.
fn rise(t: f32, w: f32, z: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let d = w * (1.0 - z * z).sqrt();
    1.0 - (-z * w * t).exp() * ((d * t).cos() + z * w / d * (d * t).sin())
}

fn soft(from: f32, to: f32, t: f32) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// What a drop-down's content is drawn with. Positions are those of the finished menu.
struct Menu {
    painter: egui::Painter,
    rect: Rect,
    size: egui::Vec2,
    blur: f32,
    alpha: f32,
    hover: Option<egui::Pos2>,
    click: Option<egui::Pos2>,
}

impl Menu {
    fn at(&self, x: f32, y: f32) -> egui::Pos2 {
        self.rect.min + vec2(x * self.rect.width() / self.size.x, y * self.rect.height() / self.size.y)
    }

    /// Highlights a row under the pointer and says whether it was clicked.
    fn row(&self, p: Pal, y: f32, h: f32) -> bool {
        let r = Rect::from_min_max(self.at(6.0, y), self.at(self.size.x - 6.0, y + h));
        if self.hover.is_some_and(|q| r.contains(q)) {
            self.painter.rect_filled(r, CornerRadius::same(12), p.soft);
        }
        self.click.is_some_and(|q| r.contains(q))
    }

    /// egui cannot blur, so while out of focus the text is faint copies spread round its spot.
    fn text(&self, x: f32, y: f32, text: &str, size: f32, color: Color32) {
        let k = (self.rect.width() / self.size.x).min(1.0);
        let font = FontId::proportional((size * k).round().max(4.0));
        let (at, align) = (self.at(x, y), egui::Align2::LEFT_CENTER);
        if self.blur < 0.4 {
            self.painter.text(at, align, text, font, color.gamma_multiply(self.alpha));
            return;
        }
        for i in 0..12 {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            let r = if i % 2 == 0 { self.blur } else { self.blur * 0.5 };
            let faint = color.gamma_multiply(self.alpha * 0.16);
            self.painter.text(at + vec2(a.cos(), a.sin()) * r, align, text, font.clone(), faint);
        }
    }
}

/// The y of a rounded rect's top or bottom edge at `x`, and how steeply the edge runs there.
fn edge_at(rect: Rect, radius: f32, x: f32, top: bool) -> (f32, f32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.001);
    let past = if x < rect.left() + r {
        x - (rect.left() + r)
    } else if x > rect.right() - r {
        x - (rect.right() - r)
    } else {
        0.0
    };
    let past = past.max(-0.9 * r).min(0.9 * r);
    let rise = (r * r - past * past).sqrt();
    if top {
        (rect.top() + r - rise, past / rise)
    } else {
        (rect.bottom() - r + rise, -past / rise)
    }
}

/// One half of a drop's neck. Each side leaves the rounded `mass` along its edge, `base` out from
/// `at`, and curves in to `tip`, `waist` out from it. A mesh, as egui only fills convex paths.
#[allow(clippy::too_many_arguments)]
fn neck_half(mass: Rect, radius: f32, top: bool, at: f32, base: f32, tip: egui::Pos2, waist: f32, feather: f32, color: Color32) -> egui::Mesh {
    const STEPS: u32 = 20;
    let toward = if top { -1.0 } else { 1.0 };
    let side = |sign: f32| {
        let x = (at + sign * base).max(mass.left() + 1.0).min(mass.right() - 1.0);
        let (y, slope) = edge_at(mass, radius, x, top);
        let y = y - toward; // starts a point inside the mass, so no seam shows
        let end = pos2(tip.x + sign * waist, tip.y);
        let turn = (y + slope * (end.x - x)).max(y.min(tip.y)).min(y.max(tip.y));
        (sign, pos2(x, y), pos2(end.x, turn), end)
    };
    let sides = [side(-1.0), side(1.0)];
    let mut mesh = egui::Mesh::default();
    for i in 0..=STEPS {
        let u = i as f32 / STEPS as f32;
        let v = 1.0 - u;
        for (sign, from, turn, end) in sides {
            let point = pos2(
                v * v * from.x + 2.0 * v * u * turn.x + u * u * end.x,
                v * v * from.y + 2.0 * v * u * turn.y + u * u * end.y,
            );
            let along = (turn - from) * v + (end - turn) * u;
            let mut out = vec2(along.y, -along.x).normalized();
            if out == vec2(0.0, 0.0) {
                out = vec2(sign, 0.0);
            } else if out.x * sign + out.y * toward < 0.0 {
                out = -out;
            }
            // a clear vertex outside each solid one softens the edge
            mesh.colored_vertex(point + out * feather, Color32::TRANSPARENT);
            mesh.colored_vertex(point, color);
        }
    }
    for row in 0..STEPS {
        let k = row * 4;
        for (a, b) in [(0, 1), (1, 3), (3, 2)] {
            mesh.add_triangle(k + a, k + b, k + a + 4);
            mesh.add_triangle(k + b, k + b + 4, k + a + 4);
        }
    }
    mesh
}

/// The round end of a neck's tip, a mesh like the neck so that it can be frosted like it.
fn tip_disc(at: egui::Pos2, radius: f32, feather: f32, color: Color32) -> egui::Mesh {
    const SIDES: u32 = 16;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(at, color);
    for i in 0..=SIDES {
        let angle = i as f32 / SIDES as f32 * std::f32::consts::TAU;
        let out = vec2(angle.cos(), angle.sin());
        mesh.colored_vertex(at + out * radius, color);
        mesh.colored_vertex(at + out * (radius + feather), Color32::TRANSPARENT);
    }
    for i in 0..SIDES {
        let k = 1 + i * 2;
        mesh.add_triangle(0, k, k + 2);
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    mesh
}

/// The neck a drop-down's drop hangs by: liquid between what is left of the button (`blob`) and
/// the drop (`body`). It thins, parts into two tips and draws back as `n` runs from 0 to 1.
#[allow(clippy::too_many_arguments)]
fn liquid_neck(blob: Rect, body: Rect, radius: f32, size: f32, up: bool, n: f32, feather: f32, color: Color32) -> Vec<egui::Mesh> {
    const BREAK: f32 = 0.68;
    const TIP: f32 = 2.0;
    let (from, to) = if up { (blob.top(), body.bottom()) } else { (blob.bottom(), body.top()) };
    if (to - from) * (if up { -1.0 } else { 1.0 }) <= 0.0 {
        return Vec::new(); // the drop has not left the button yet
    }
    let x = blob.center().x;
    let inset = (radius * 0.6).min(body.width() / 2.0);
    let under = x.max(body.left() + inset).min(body.right() - inset);
    let mid = pos2((x + under) / 2.0, (from + to) / 2.0);
    let (base_a, base_b) = (size * 0.6, size * 0.85);
    let half = |mass: Rect, radius: f32, top: bool, at: f32, base: f32, tip: egui::Pos2, waist: f32| {
        neck_half(mass, radius, top, at, base, tip, waist, feather, color)
    };
    let blob_radius = blob.height() / 2.0;
    if n < BREAK {
        let waist = (base_a * 0.62 * (1.0 - soft(0.42, BREAK, n))).max(TIP);
        return vec![
            half(blob, blob_radius, up, x, base_a, mid, waist),
            half(body, radius, !up, under, base_b, mid, waist),
        ];
    }
    let gone = (n - BREAK) / (1.0 - BREAK);
    let keep = 1.0 - gone;
    let end = TIP * keep;
    let tip_a = pos2(x + (mid.x - x) * keep, from + (mid.y - from) * keep);
    let tip_b = pos2(under + (mid.x - under) * keep, to + (mid.y - to) * keep);
    vec![
        half(blob, blob_radius, up, x, base_a * (1.0 - 0.5 * gone), tip_a, end),
        half(body, radius, !up, under, base_b * (1.0 - 0.5 * gone), tip_b, end),
        tip_disc(tip_a, end, feather, color),
        tip_disc(tip_b, end, feather, color),
    ]
}

/// A menu that pours out of `anchor` and settles just below it; closing plays it backwards.
/// `add` draws the content and returns true once something was chosen.
fn liquid_menu(ctx: &egui::Context, p: Pal, id: egui::Id, anchor: Rect, size: egui::Vec2, open: &mut bool, add: impl FnOnce(&Menu) -> bool) {
    let key = id.with("drop");
    let now = ctx.input(|i| i.time);
    let (mut t, last) = ctx.data(|d| d.get_temp::<(f32, f64)>(key)).unwrap_or((0.0, now));
    if !*open && now - last > 0.1 {
        t = 0.0;
    }
    let dt = (now - last).min(1.0 / 30.0) as f32;
    // Closing skips the last of the settling and runs a little faster than opening.
    t = if *open { (t + dt).min(0.6) } else { (t.min(0.45) - dt * 1.2).max(0.0) };
    if t <= 0.0 && !*open {
        ctx.data_mut(|d| d.remove::<(f32, f64)>(key));
        frost::release(ctx, key);
        return;
    }
    // Classic blur: the menu opens once there is a picture of what it will cover.
    let shot = if frost::on() {
        match frost::shot(ctx, key, (0, 0)) {
            Poll::Pending => return,
            Poll::Ready(shot) => shot,
        }
    } else {
        None
    };
    ctx.data_mut(|d| d.insert_temp(key, (t, now)));
    if t < 0.6 || !*open {
        ctx.request_repaint();
    }

    let travel = rise(t, 16.0, 0.65);
    let kw = rise(t - 0.03, 14.0, 0.82);
    let kh = rise(t - 0.05, 13.0, 0.82);
    let round = 1.0 - soft(0.2, 0.46, t);

    let screen = ctx.content_rect();
    // The menu rests a little below its button, or above it when there is no room.
    let up = anchor.bottom() + 8.0 + size.y > screen.bottom() - 8.0;
    let rightwards = anchor.right() - size.x < screen.left() + 8.0;
    let place = |w: f32, h: f32, travel: f32| {
        let fall = (anchor.height() + 8.0) * travel;
        let x = if rightwards { anchor.left() } else { anchor.right() - w };
        let y = if up { anchor.bottom() - fall - h } else { anchor.top() + fall };
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    };
    let w = anchor.width() + (size.x - anchor.width()) * kw;
    let h = anchor.height() + (size.y - anchor.height()) * kh;
    let rect = place(w, h, travel);
    let full = place(size.x, size.y, 1.0);
    let pill = w.min(h) / 2.0;
    let radius = (22.0 + (pill - 22.0) * round).clamp(0.0, 255.0);
    let corner = CornerRadius::same(radius as u8);

    let mut done = false;
    egui::Area::new(id.with("menu")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ctx, |ui| {
        let (_, resp) = ui.allocate_exact_size(rect.size(), Sense::click());
        let painter = ui.ctx().layer_painter(ui.layer_id());
        let cover = (t / 0.03).min(1.0);
        let fill = p.surface2.gamma_multiply(cover);
        let shade = egui::Color32::from_black_alpha((90.0 * kw) as u8);
        let shadow = egui::epaint::Shadow { offset: [0, 10], blur: 34, spread: 0, color: shade };
        painter.add(shadow.as_shape(rect, corner));
        // The drop still hangs from the button by a liquid neck that thins, breaks and draws back.
        let neck = (t > 0.04 && t < 0.30).then(|| (t - 0.04) / 0.26);
        // Classic blur: the whole drop is one frosted piece, the same tint over the blurred window
        // in the body, the neck and what is left on the button.
        let tint = match &shot {
            Some(_) => fill.gamma_multiply(if ui.visuals().dark_mode { 0.58 } else { 0.7 }),
            None => fill,
        };
        let left = neck.map(|n| Rect::from_center_size(anchor.center(), anchor.size() * (1.0 - 0.6 * n)));
        if let Some(left) = left {
            let round = (left.height() / 2.0) as u8;
            if let Some(shot) = &shot {
                painter.add(shot.shape(left, round, cover));
            }
            painter.rect_filled(left, CornerRadius::same(round), tint);
        }
        if glass::get().is_some() {
            painter.add(glass::surface(rect, radius));
            painter.rect_filled(rect, corner, fill.gamma_multiply(0.7));
        } else if let Some(shot) = &shot {
            painter.add(shot.shape(rect, radius as u8, cover));
            painter.rect_filled(rect, corner, tint);
        } else {
            painter.rect_filled(rect, corner, fill);
        }
        painter.rect_stroke(rect, corner, Stroke::new(1.0, p.line2.gamma_multiply(cover)), egui::StrokeKind::Inside);
        // The neck goes over the body's edge, so that no line shows where the two join.
        if let Some((n, left)) = neck.zip(left) {
            let feather = 1.0 / ui.ctx().pixels_per_point();
            for mesh in liquid_neck(left, rect, radius, anchor.height(), up, n, feather, tint) {
                if let Some(shot) = &shot {
                    painter.add(shot.mesh(&mesh, cover));
                }
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        let ready = *open && t > 0.3;
        let menu = Menu {
            painter: painter.with_clip_rect(rect),
            rect,
            size,
            blur: 7.0 * (1.0 - soft(0.14, 0.44, t)),
            alpha: soft(0.1, 0.3, t),
            hover: resp.hover_pos().filter(|_| ready),
            click: resp.interact_pointer_pos().filter(|_| ready && resp.clicked()),
        };
        done = add(&menu);
    });
    let press = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.interact_pos() } else { None });
    let outside = press.is_some_and(|q| !full.contains(q) && !anchor.contains(q));
    if done || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *open = false;
        ctx.request_repaint();
    }
}

/// The Support menu (support.js, support.css).
fn support_menu(ctx: &egui::Context, p: Pal, open: &mut bool) {
    let at: Rect = ctx.data(|d| d.get_temp(egui::Id::new("support_at"))).unwrap_or(Rect::ZERO);
    let icons: [(&str, &[u8], Color32); 3] = [
        ("sup-discord", include_bytes!("../assets/sup-discord.png"), Color32::from_rgb(88, 101, 242)),
        ("sup-github", include_bytes!("../assets/sup-github.png"), Color32::from_rgb(36, 41, 47)),
        ("sup-website", include_bytes!("../assets/sup-website.png"), Color32::TRANSPARENT),
    ];
    liquid_menu(ctx, p, egui::Id::new("support_menu"), at, vec2(340.0, 190.0), open, |m| {
        let mut chosen = false;
        m.text(16.0, 20.0, tr("Need help or have an idea?"), 11.5, p.muted);
        for (k, ((label, hint, url), (name, png, tile))) in LINKS.iter().zip(icons).enumerate() {
            let y = 34.0 + k as f32 * 50.0;
            if m.row(p, y, 50.0) {
                ctx.open_url(egui::OpenUrl::new_tab(*url));
                chosen = true;
            }
            let key = egui::Id::new(name);
            let tex = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)).or_else(|| {
                let img = image::load_from_memory(png).ok()?.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                let t = ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR);
                ctx.data_mut(|d| d.insert_temp(key, t.clone()));
                Some(t)
            });
            let square = Rect::from_min_max(m.at(16.0, y + 8.0), m.at(50.0, y + 42.0));
            m.painter.rect_filled(square, CornerRadius::same(10), tile.gamma_multiply(m.alpha));
            if let Some(t) = tex {
                let inner = if k == 2 { square } else { square.shrink(if k == 0 { 8.0 } else { 7.0 }) };
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                m.painter.image(t.id(), inner, uv, Color32::WHITE.gamma_multiply(m.alpha));
            }
            m.text(62.0, y + 17.0, tr(label), 13.5, p.text);
            m.text(62.0, y + 34.0, tr(hint), 11.0, p.muted);
        }
        chosen
    });
}

/// Lets the frameless window be resized by dragging its edges and corners.
fn resize_edges(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let rect = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 6.0;
    let (l, r) = (pos.x - rect.left() < m, rect.right() - pos.x < m);
    let (t, b) = (pos.y - rect.top() < m, rect.bottom() - pos.y < m);
    use egui::ResizeDirection as D;
    let dir = match (l, r, t, b) {
        (true, _, true, _) => D::NorthWest,
        (_, true, true, _) => D::NorthEast,
        (true, _, _, true) => D::SouthWest,
        (_, true, _, true) => D::SouthEast,
        (true, ..) => D::West,
        (_, true, ..) => D::East,
        (_, _, true, _) => D::North,
        (_, _, _, true) => D::South,
        _ => return,
    };
    let cursor = match dir {
        D::West | D::East => egui::CursorIcon::ResizeHorizontal,
        D::North | D::South => egui::CursorIcon::ResizeVertical,
        D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
        D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

/// One choice in the Background row: a small preview with its name underneath.
fn bg_tile(ui: &mut egui::Ui, p: Pal, label: &str, selected: bool, thumb: Option<&egui::TextureHandle>, plus: bool) -> bool {
    let mut clicked = false;
    ui.vertical(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2(112.0, 68.0), Sense::click());
        let edge = if selected { Stroke::new(2.0, p.text) } else { Stroke::new(1.0, p.line2) };
        ui.painter().rect(r, CornerRadius::same(12), Color32::from_rgb(10, 12, 15), edge, egui::StrokeKind::Inside);
        if let Some(t) = thumb {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter().image(t.id(), r.shrink(2.0), uv, Color32::WHITE);
        } else if plus {
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "+", FontId::proportional(26.0), p.muted);
        } else {
            let line = Stroke::new(1.0, p.line2);
            ui.painter().line_segment([r.left_top() + vec2(2.0, 2.0), r.right_bottom() - vec2(2.0, 2.0)], line);
        }
        let color = if selected { p.text } else { p.muted };
        let short: String = tr(label).chars().take(16).collect();
        ui.label(RichText::new(short).size(12.5).color(color));
        clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    });
    clicked
}

fn hash(i: usize, k: usize) -> f32 {
    (i.wrapping_mul(2_654_435_761).wrapping_add(k.wrapping_mul(40_503)) % 1000) as f32 / 1000.0
}

/// What one key shows for an effect at a moment: a rough picture of the real effect.
fn fx_color(effect: &str, i: usize, x: f32, y: f32, time: f32, base: Color32) -> Option<Color32> {
    if effect == "Off" {
        return None;
    }
    let hue = |h: f32| -> Color32 {
        egui::ecolor::Hsva::new(h.rem_euclid(1.0), 0.9, 1.0, 1.0).into()
    };
    let has = |s: &str| effect.contains(s);
    let wave = |v: f32| (v * 0.5 + 0.5).clamp(0.0, 1.0);
    let sparkle = wave((time * 1.6 + hash(i, 1) * std::f32::consts::TAU).sin()).powi(6);
    Some(if has("Breath") {
        base.gamma_multiply(wave((time * 2.0).sin()))
    } else if effect == "Rainbow" || has("Spectrum") {
        hue(time * 0.12)
    } else if has("Ripple") {
        let d = ((x - 0.5) * 2.0).hypot(y - 0.5);
        base.gamma_multiply(wave((d * 14.0 - time * 4.0).sin()).powi(3))
    } else if has("Snake") {
        let head = (time * 7.0) % 20.0;
        let at = x * 16.0 + y * 2.0;
        base.gamma_multiply(if (at - head).abs() < 2.5 { 1.0 } else { 0.06 })
    } else if has("Windmill") {
        hue((y - 0.5).atan2(x - 0.5) / std::f32::consts::TAU + time * 0.3)
    } else if has("Rainbow") || has("Wave") || has("Stream") || has("Waterfall") || has("Neon") {
        hue(x * 0.8 + time * 0.2 + (y * 4.0 + time).sin() * 0.04)
    } else if has("Twinkl") || has("Star") || has("Rain") || has("Flash") || has("Blossom") {
        hue(hash(i, 2)).gamma_multiply(sparkle)
    } else if has("Reactive") || has("Point") {
        base.gamma_multiply(0.12)
    } else if effect == "Per-key" || has("Custom") {
        hue(hash(i, 3))
    } else {
        base
    })
}

/// The soft radial light behind the keyboard.
fn glow(painter: &egui::Painter, rect: Rect, color: Color32) {
    let mut mesh = egui::Mesh::default();
    let c = rect.center();
    let hot = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 75);
    mesh.colored_vertex(c, hot);
    let n: u32 = 48;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let at = pos2(c.x + a.cos() * rect.width() * 0.62, c.y + a.sin() * rect.height() * 0.95);
        mesh.colored_vertex(at, Color32::TRANSPARENT);
    }
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 2 + i);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A small rounded label on the stage. Returns its width.
#[allow(clippy::too_many_arguments)]
fn chip(ui: &egui::Ui, p: Pal, x: f32, right: bool, cy: f32, text: &str, dot: Option<Color32>, hot: bool) -> f32 {
    let text = tr(text);
    let color = if hot { p.accent } else { p.muted };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(11.5), color);
    let w = galley.size().x + 20.0 + if dot.is_some() { 14.0 } else { 0.0 };
    let left = if right { x - w } else { x };
    let r = Rect::from_min_size(pos2(left, cy - 11.0), vec2(w, 22.0));
    let fill = if hot { p.accent.gamma_multiply(0.14) } else { p.bg.gamma_multiply(0.78) };
    let edge = if hot { Stroke::new(1.0, p.accent.gamma_multiply(0.7)) } else { Stroke::new(1.0, p.line) };
    if glass::get().is_some() {
        ui.painter().add(glass::surface(r, 11.0));
        if hot {
            ui.painter().rect_stroke(r, CornerRadius::same(11), edge, egui::StrokeKind::Inside);
        }
    } else {
        // Over a picture, a chip that is not lit is frosted instead of nearly solid.
        let blurred = frosted(ui.painter(), r, 11, p.surface.gamma_multiply(0.7));
        let over = if blurred && !hot { Color32::TRANSPARENT } else { fill };
        ui.painter().rect(r, CornerRadius::same(11), over, edge, egui::StrokeKind::Inside);
    }
    let mut at = left + 10.0;
    if let Some(d) = dot {
        ui.painter().circle_filled(pos2(at + 3.0, cy), 3.0, d);
        at += 14.0;
    }
    ui.painter().galley(pos2(at, cy - galley.size().y / 2.0), galley, color);
    w
}

fn chip_inline(ui: &mut egui::Ui, p: Pal, text: &str, hot: bool) {
    let color = if hot { p.accent } else { p.muted };
    let fill = if hot { p.accent.gamma_multiply(0.12) } else { p.soft };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, if hot { Color32::TRANSPARENT } else { p.line }))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(tr(text)).size(11.5).color(color));
        });
}

/// The little rising bars next to "Level n of m".
fn bars(ui: &mut egui::Ui, p: Pal, level: usize, max: usize) {
    let (rect, _) = ui.allocate_exact_size(vec2(max as f32 * 5.0, 14.0), Sense::hover());
    for i in 0..max {
        let h = 4.0 + i as f32 * 8.0 / max as f32;
        let x = rect.left() + i as f32 * 5.0;
        let bar = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + 3.0, rect.bottom()));
        ui.painter().rect_filled(bar, 1.0, if i < level { p.accent } else { p.raise });
    }
}

/// The wide slider with a white pill handle.
fn slider(ui: &mut egui::Ui, p: Pal, value: &mut u8, max: u8) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click_and_drag());
    let (l, r) = (rect.left() + 20.0, rect.right() - 20.0);
    if let Some(at) = response.interact_pointer_pos() {
        *value = (((at.x - l) / (r - l)).clamp(0.0, 1.0) * f32::from(max)).round() as u8;
    }
    let x = l + (r - l) * f32::from(*value) / f32::from(max);
    let cy = rect.center().y;
    let track = |to: f32| Rect::from_min_max(pos2(rect.left(), cy - 3.0), pos2(to, cy + 3.0));
    ui.painter().rect_filled(track(rect.right()), CornerRadius::same(3), p.raise);
    ui.painter().rect_filled(track(x), CornerRadius::same(3), p.blue);
    let handle = Rect::from_center_size(pos2(x, cy), vec2(40.0, 24.0));
    ui.painter().rect_filled(handle, CornerRadius::same(12), Color32::WHITE);
}

fn icon(painter: &egui::Painter, kind: usize, c: egui::Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    let kind_edge = egui::StrokeKind::Inside;
    match kind {
        0 => {
            painter.circle_stroke(c + vec2(0.0, -2.0), 5.5, s);
            painter.line_segment([c + vec2(-3.0, 6.0), c + vec2(3.0, 6.0)], s);
        }
        1 => {
            for (dx, dy) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
                let r = Rect::from_center_size(c + vec2(dx, dy), vec2(6.0, 6.0));
                painter.rect_stroke(r, 1.5, s, kind_edge);
            }
        }
        2 => {
            painter.rect_stroke(Rect::from_center_size(c, vec2(16.0, 11.0)), 2.5, s, kind_edge);
            for dx in [-4.0, 0.0, 4.0] {
                painter.circle_filled(c + vec2(dx, -1.5), 0.9, col);
            }
            painter.line_segment([c + vec2(-4.0, 2.0), c + vec2(4.0, 2.0)], s);
        }
        3 => {
            painter.rect_stroke(Rect::from_center_size(c + vec2(0.0, -1.0), vec2(15.0, 10.0)), 2.0, s, kind_edge);
            painter.line_segment([c + vec2(-3.0, 6.0), c + vec2(3.0, 6.0)], s);
        }
        _ => {
            for (dy, kx) in [(-3.5, 3.0), (3.5, -3.0)] {
                painter.line_segment([c + vec2(-7.0, dy), c + vec2(7.0, dy)], s);
                painter.circle_filled(c + vec2(kx, dy), 2.6, col);
            }
        }
    }
}

/// One effect card: a tiny keyboard that plays the effect, its name and a short label.
#[allow(clippy::too_many_arguments)]
fn effect_tile(ui: &mut egui::Ui, p: Pal, board: &Board, e: &Effect, picked: bool, width: f32, aspect: f32, base: Color32, time: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 101.0), Sense::click());
    let down = response.is_pointer_button_down_on();
    let (goal, w, z) = if down { (0.97, 40.0, 0.86) } else { (1.0, 16.0, 0.45) };
    let (scale, _) = spring(ui.ctx(), response.id, 1.0, goal, w, z);
    let rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let width = rect.width();
    let painter = ui.painter_at(rect.expand(2.0));
    let fill = if picked {
        p.accent.gamma_multiply(0.10)
    } else if response.hovered() {
        p.surface2
    } else {
        p.surface.gamma_multiply(0.58)
    };
    let edge = if picked { Stroke::new(1.5, p.accent) } else { Stroke::new(1.0, p.line) };
    if glass::get().is_some() {
        painter.add(glass::surface(rect, 14.0));
        if picked {
            painter.rect_stroke(rect, CornerRadius::same(14), edge, egui::StrokeKind::Inside);
        }
    } else {
        let lift = if picked || response.hovered() { p.surface2.gamma_multiply(0.8) } else { p.surface.gamma_multiply(0.7) };
        let blurred = frosted(&painter, rect, 14, lift);
        let over = if blurred && !picked { Color32::TRANSPARENT } else { fill };
        painter.rect(rect, CornerRadius::same(14), over, edge, egui::StrokeKind::Inside);
    }
    let view = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(width - 14.0, (width - 14.0) / aspect));
    painter.rect_filled(view, CornerRadius::same(8), Color32::from_rgb(12, 14, 18));
    // As in the current app, only the selected and the hovered tile play; the rest hold still.
    let t = if picked || response.hovered() { time } else { 2.0 };
    let n = board.keys.len();
    // Made-up key presses, so reactive effects have something to react to.
    let mut pressed = vec![0.0; n];
    for back in 0..4 {
        let step = (t / 0.35).floor() - back as f32;
        pressed[(step.max(0.0) as usize * 37) % n] = (-(t - step * 0.35) / 0.55).exp();
    }
    let tone = [f32::from(base.r()), f32::from(base.g()), f32::from(base.b())];
    let colors = preview::frame(board, e.mode, t, 2, (e.tag != "Multicolour").then_some(tone), &preview::CYCLE, &pressed);
    for (k, key) in board.keys.iter().enumerate() {
        let [x, y, w, h] = key.rect;
        let at = view.min + vec2(x * view.width(), y * view.height());
        let r = Rect::from_min_size(at, vec2(w * view.width(), h * view.height())).shrink(0.5);
        let c = if e.mode == 21 {
            fx_color(e.name, k, x, y, t, base).unwrap_or(base)
        } else {
            let v = colors[k];
            if v[0].max(v[1]).max(v[2]) < 3.0 { Color32::from_rgb(30, 33, 40) } else { Color32::from_rgb(v[0] as u8, v[1] as u8, v[2] as u8) }
        };
        painter.rect_filled(r, 1.0, c);
    }
    let name = FontId::new(12.5, FontFamily::Name("bold".into()));
    let name_color = if picked { p.accent } else { p.text };
    painter.text(pos2(rect.left() + 10.0, rect.bottom() - 28.0), egui::Align2::LEFT_CENTER, tr(e.name), name, name_color);
    let tag_color = if picked { p.accent } else { p.muted };
    painter.text(pos2(rect.left() + 10.0, rect.bottom() - 13.0), egui::Align2::LEFT_CENTER, tr(e.tag), FontId::proportional(11.0), tag_color);
    if picked {
        painter.circle_filled(pos2(rect.right() - 14.0, rect.bottom() - 28.0), 3.0, p.ok);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn painter_track(ui: &egui::Ui, p: Pal, rect: Rect) {
    ui.painter().rect_filled(rect, CornerRadius::same(13), p.bg);
}

const DEMOS: [(&str, &str); 5] = [
    ("Demo AULA F75", "Simulated \u{b7} try every control without hardware"),
    ("Demo AULA F75 Pro", "Simulated \u{b7} try every control without hardware"),
    ("Demo AULA F87 / F87 Pro", "Simulated \u{b7} try every control without hardware"),
    ("Demo F75 Max", "Simulated \u{b7} all F75 Max pages"),
    ("Demo F75 HE", "Simulated \u{b7} all F75 HE pages"),
];

fn hue(h: f32) -> Color32 {
    egui::ecolor::Hsva::new(h.rem_euclid(1.0), 0.9, 1.0, 1.0).into()
}

/// A point on the outline of a pill, going clockwise from the top middle.
fn stadium(rect: Rect, t: f32) -> egui::Pos2 {
    let r = rect.height() / 2.0;
    let l = rect.width() - rect.height();
    let arc = std::f32::consts::PI * r;
    let mut d = t * (2.0 * l + 2.0 * arc);
    let (cx, cy) = (rect.center().x, rect.center().y);
    if d < l / 2.0 {
        return pos2(cx + d, cy - r);
    }
    d -= l / 2.0;
    if d < arc {
        let a = d / r;
        return pos2(cx + l / 2.0 + a.sin() * r, cy - a.cos() * r);
    }
    d -= arc;
    if d < l {
        return pos2(cx + l / 2.0 - d, cy + r);
    }
    d -= l;
    if d < arc {
        let a = d / r;
        return pos2(cx - l / 2.0 - a.sin() * r, cy + a.cos() * r);
    }
    d -= arc;
    pos2(cx - l / 2.0 + d, cy - r)
}

/// The white button with the turning rainbow edge (Start, Continue).
fn rainbow_pill(ui: &mut egui::Ui, rect: Rect, label: &str, time: f32) -> bool {
    let resp = ui.interact(rect, ui.id().with(("rainbow", label)), Sense::click());
    let painter = ui.painter_at(rect.expand(4.0));
    let r = (rect.height() / 2.0) as u8;
    painter.rect_filled(rect, CornerRadius::same(r), Color32::from_rgb(244, 245, 250));
    let n = 96;
    let line = rect.shrink(1.0);
    for i in 0..n {
        let a = stadium(line, i as f32 / n as f32);
        let b = stadium(line, (i + 1) as f32 / n as f32);
        painter.line_segment([a, b], Stroke::new(2.2, hue(i as f32 / n as f32 * 0.8 + time * 0.08)));
    }
    let font = FontId::new(rect.height() * 0.28, FontFamily::Name("bold".into()));
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, tr(label), font, Color32::from_rgb(17, 20, 26));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn ghost_pill(ui: &mut egui::Ui, p: Pal, rect: Rect, label: &str, back: bool) -> bool {
    let resp = ui.interact(rect, ui.id().with(("ghost", label)), Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    let edge = Stroke::new(1.0, if resp.hovered() { p.line2 } else { p.line });
    let r = CornerRadius::same((rect.height() / 2.0) as u8);
    painter.rect(rect, r, Color32::TRANSPARENT, edge, egui::StrokeKind::Inside);
    let text = if back { format!("\u{2039}  {}", tr(label)) } else { tr(label).to_owned() };
    let font = FontId::proportional(rect.height() * 0.42);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, font, p.muted);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Breaks `text` into lines no wider than `width` (the text is translated first).
fn wrap_lines(painter: &egui::Painter, text: &str, size: f32, width: f32) -> Vec<String> {
    let font = FontId::proportional(size);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in tr(text).split_whitespace() {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        let w = painter.layout_no_wrap(candidate.clone(), font.clone(), Color32::WHITE).size().x;
        if w > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A short paragraph, wrapped to `width`; `at` is the middle of its first line.
#[allow(clippy::too_many_arguments)]
fn paragraph(painter: &egui::Painter, at: egui::Pos2, center: bool, text: &str, size: f32, line_height: f32, width: f32, color: Color32) {
    let align = if center { egui::Align2::CENTER_CENTER } else { egui::Align2::LEFT_CENTER };
    for (i, line) in wrap_lines(painter, text, size, width).iter().enumerate() {
        let pos = pos2(at.x, at.y + i as f32 * line_height);
        painter.text(pos, align, line, FontId::proportional(size), color);
    }
}

fn txt(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: &str, size: f32, bold: bool, color: Color32) {
    let family = if bold { FontFamily::Name("bold".into()) } else { FontFamily::Proportional };
    painter.text(at, align, tr(text), FontId::new(size, family), color);
}

fn check(painter: &egui::Painter, c: egui::Pos2, r: f32) {
    painter.circle_filled(c, r, Color32::from_rgb(110, 200, 250));
    let s = Stroke::new(r * 0.2, Color32::WHITE);
    painter.line_segment([c + vec2(-r * 0.4, 0.0), c + vec2(-r * 0.1, r * 0.3)], s);
    painter.line_segment([c + vec2(-r * 0.1, r * 0.3), c + vec2(r * 0.45, -r * 0.3)], s);
}

const PALETTE: [u32; 10] = [
    0xff3030, 0xff7a00, 0xffd400, 0x00d26a, 0x00e5ff, 0x2f5bff, 0x8a2be2, 0xff2fa0, 0xffffff, 0x000000,
];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Calendar date from a day count since 1970.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(t, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn section(ui: &mut egui::Ui, p: Pal, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(tr(title)).size(17.0).strong());
    ui.add_space(8.0);
    group(ui, p, add);
}

fn pill_btn(ui: &mut egui::Ui, p: Pal, label: &str, enabled: bool, filled: bool) -> bool {
    ui.spacing_mut().button_padding = vec2(14.0, 6.0);
    let fill = if filled { p.raise } else { Color32::TRANSPARENT };
    let color = if enabled { p.text } else { p.muted.gamma_multiply(0.6) };
    let button = egui::Button::new(RichText::new(tr(label)).size(13.0).color(color))
        .fill(fill)
        .stroke(Stroke::new(1.0, if filled { Color32::TRANSPARENT } else { p.line2 }))
        .corner_radius(CornerRadius::same(99))
        .min_size(vec2(0.0, 32.0));
    ui.add_enabled(enabled, button).clicked()
}

/// A wide segmented control (Select / Brush, Solid / Gradient / Image, ...).
fn wide_seg(ui: &mut egui::Ui, p: Pal, current: &mut usize, labels: &[&str], width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
    if !frosted(ui.painter(), rect, 21, p.bg.gamma_multiply(0.7)) {
        ui.painter().rect_filled(rect, CornerRadius::same(21), p.bg);
    }
    let cell = (rect.width() - 8.0) / labels.len() as f32;
    if *current < labels.len() {
        let first = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(cell, 34.0));
        let r = glide(ui.ctx(), ui.id().with(("wide_at", labels[0])), *current, first, cell);
        let edge = Stroke::new(1.0, p.accent.gamma_multiply(0.75));
        ui.painter().rect(r, CornerRadius::same(17), p.accent.gamma_multiply(0.2), edge, egui::StrokeKind::Inside);
    }
    for (k, label) in labels.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(4.0 + k as f32 * cell, 4.0), vec2(cell, 34.0));
        let on = *current == k;
        let resp = ui.interact(r, ui.id().with(("seg", *label, k)), Sense::click());
        let font = FontId::new(13.5, FontFamily::Name("bold".into()));
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, tr(label), font, if on { p.text } else { p.muted });
        if resp.clicked() {
            *current = k;
        }
    }
}

fn gradient_bar(painter: &egui::Painter, rect: Rect, a: [u8; 3], b: [u8; 3]) {
    let n = 28;
    let r = (rect.height() / 2.0) as u8;
    let (ca, cb) = (Color32::from_rgb(a[0], a[1], a[2]), Color32::from_rgb(b[0], b[1], b[2]));
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let slice = Rect::from_min_max(
            pos2(rect.left() + rect.width() * t0, rect.top()),
            pos2(rect.left() + rect.width() * t1 + 0.6, rect.bottom()),
        );
        let (l, rr) = (if i == 0 { r } else { 0 }, if i == n - 1 { r } else { 0 });
        let radius = CornerRadius { nw: l, sw: l, ne: rr, se: rr };
        painter.rect_filled(slice, radius, ca.lerp_to_gamma(cb, (t0 + t1) / 2.0));
    }
}

/// English / Русский / العربية as one segmented control (the Arabic word is a picture).
fn lang_seg(ui: &mut egui::Ui, p: Pal, current: &mut usize, arabic: Option<&egui::TextureHandle>) {
    let (rect, _) = ui.allocate_exact_size(vec2(300.0, 42.0), Sense::hover());
    if !frosted(ui.painter(), rect, 21, p.bg.gamma_multiply(0.7)) {
        ui.painter().rect_filled(rect, CornerRadius::same(21), p.bg);
    }
    let cell = (rect.width() - 8.0) / 3.0;
    let names = ["English", "\u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439}", ""];
    let first = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(cell, 34.0));
    let lit = glide(ui.ctx(), ui.id().with("lang_at"), (*current).min(2), first, cell);
    let edge = Stroke::new(1.0, p.accent.gamma_multiply(0.75));
    ui.painter().rect(lit, CornerRadius::same(17), p.accent.gamma_multiply(0.2), edge, egui::StrokeKind::Inside);
    for (k, name) in names.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(4.0 + k as f32 * cell, 4.0), vec2(cell, 34.0));
        let on = *current == k;
        let resp = ui.interact(r, ui.id().with(("lang_seg", k)), Sense::click());
        let color = if on { p.text } else { p.muted };
        if k == 2 {
            if let Some(t) = arabic {
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                ui.painter().image(t.id(), Rect::from_center_size(r.center(), vec2(40.0, 19.0)), uv, color);
            }
        } else {
            let font = FontId::new(13.5, FontFamily::Name("bold".into()));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *name, font, color);
        }
        if resp.clicked() {
            *current = k;
        }
    }
}

fn swatches(ui: &mut egui::Ui, p: Pal, color: &mut [u8; 3]) {
    ui.horizontal_wrapped(|ui| {
        for hex in SWATCHES {
            let c = Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
            let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 15.0, c);
            if *color == [c.r(), c.g(), c.b()] {
                let ring = Stroke::new(2.0, p.text);
                ui.painter().circle_stroke(rect.center(), 18.0, ring);
            }
            if response.clicked() {
                *color = [c.r(), c.g(), c.b()];
            }
        }
        ui.color_edit_button_srgb(color);
    });
}

const SLEEP: [&str; 9] = [
    "1 minute", "90 seconds", "2 minutes", "3 minutes", "4 minutes", "5 minutes", "10 minutes",
    "15 minutes", "20 minutes",
];
const LINKS: [(&str, &str, &str); 3] = [
    ("Discord", "Join the server, ask for help or share an idea", "https://discord.gg/BdeQygyRwN"),
    ("GitHub", "Source code and the latest releases", "https://github.com/FaizAsta/Aula-Control"),
    ("Website", "Screenshots and what the app can do", "https://faizasta.github.io/Aula-Control/#screenshots"),
];
/// The keyboard's own unit for the light-off timer (seconds / 30), in the same order as `SLEEP`.
const SLEEP_VALUES: [u8; 9] = [2, 3, 4, 6, 8, 10, 20, 30, 40];
const LOW: [&str; 7] = ["Never", "10%", "15%", "20%", "30%", "40%", "50%"];
const PRESETS: [(&str, [u8; 3], [u8; 3]); 6] = [
    ("Sunset", [255, 179, 0], [255, 47, 160]),
    ("Fire", [255, 212, 0], [255, 45, 45]),
    ("Ocean", [0, 229, 255], [47, 91, 255]),
    ("Aurora", [0, 210, 106], [138, 43, 226]),
    ("Candy", [255, 47, 160], [124, 214, 255]),
    ("Ice", [255, 255, 255], [0, 180, 255]),
];

/// An on/off switch like the current app's.
fn switch(ui: &mut egui::Ui, p: Pal, on: &mut bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let goal = if *on { 1.0 } else { 0.0 };
    let (t, _) = spring(ui.ctx(), response.id, goal, goal, 14.0, 0.7);
    let track = p.raise.lerp_to_gamma(Color32::from_rgb(48, 209, 88), t.clamp(0.0, 1.0));
    ui.painter().rect_filled(rect, CornerRadius::same(12), track);
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
}

fn select(ui: &mut egui::Ui, id: &str, current: &mut usize, options: &[&str]) {
    let p = pal(ui.visuals().dark_mode);
    let id = ui.id().with(id);
    let (rect, resp) = ui.allocate_exact_size(vec2(160.0, 32.0), Sense::click());
    ui.painter().rect_filled(rect, CornerRadius::same(16), p.raise);
    let text = pos2(rect.left() + 14.0, rect.center().y);
    ui.painter().text(text, egui::Align2::LEFT_CENTER, tr(options[*current]), FontId::proportional(13.0), p.text);
    let c = pos2(rect.right() - 16.0, rect.center().y);
    let line = Stroke::new(1.4, p.muted);
    ui.painter().line_segment([c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0)], line);
    ui.painter().line_segment([c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], line);
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        open = !open;
    }
    let size = vec2(200.0, 12.0 + options.len() as f32 * 32.0);
    let mut chosen = *current;
    liquid_menu(ui.ctx(), p, id, rect, size, &mut open, |m| {
        let mut picked = false;
        for (i, option) in options.iter().enumerate() {
            let y = 6.0 + i as f32 * 32.0;
            if m.row(p, y, 32.0) {
                (chosen, picked) = (i, true);
            }
            if i == *current {
                let tick = Stroke::new(1.6, p.text.gamma_multiply(m.alpha));
                m.painter.line_segment([m.at(16.0, y + 16.0), m.at(20.0, y + 20.0)], tick);
                m.painter.line_segment([m.at(20.0, y + 20.0), m.at(27.0, y + 12.0)], tick);
            }
            m.text(38.0, y + 16.0, tr(option), 13.5, p.text);
        }
        picked
    });
    *current = chosen;
    ui.data_mut(|d| d.insert_temp(id, open));
}

/// A settings row: title and hint on the left, the control on the right.
fn row(ui: &mut egui::Ui, p: Pal, title: &str, hint: &str, ctl: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width() * 0.72);
            ui.label(RichText::new(tr(title)).size(13.5).strong());
            if !hint.is_empty() {
                ui.label(RichText::new(tr(hint)).size(12.0).color(p.muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(Align::Center), ctl);
    });
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);
}

/// A column of fixed width laid out top to bottom, wherever it sits (even inside a row).
/// Returns the space it used.
fn column(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) -> Rect {
    ui.allocate_ui(vec2(width, 10.0), |ui| {
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    })
    .response
    .rect
}

/// Two columns; `add` is called once for each side (false = left, true = right).
fn split(ui: &mut egui::Ui, ratio: f32, mut add: impl FnMut(&mut egui::Ui, bool)) {
    let gap = 22.0;
    let left = (ui.available_width() - gap) * ratio;
    let right = ui.available_width() - gap - left - 8.0;
    ui.horizontal_top(|ui| {
        column(ui, left, |ui| add(ui, false));
        ui.add_space(gap);
        column(ui, right, |ui| add(ui, true));
    });
}

/// A real keyboard that is connected.
struct Live {
    label: &'static str,
    view: link::LedView,
    battery: Option<u8>,
    busy: bool,
}

struct App {
    bar: applybar::ApplyBar,
    page: usize,
    setpage: usize,
    board: usize,
    effect: usize,
    brightness: u8,
    speed: usize,
    color: [u8; 3],
    theme: usize,
    applied: Option<bool>,
    painted: HashMap<(usize, usize), Color32>,
    pictures: Vec<Option<egui::TextureHandle>>,
    flags: HashMap<&'static str, bool>,
    picks: HashMap<&'static str, usize>,
    selected: HashSet<(usize, usize)>,
    grad: [[u8; 3]; 2],
    pk_bright: u8,
    glow: Color32,
    shots: Vec<Option<egui::TextureHandle>>,
    hex: String,
    link: link::Handle,
    live: Option<Live>,
    found: Vec<link::FoundInfo>,
    note: String,
    color_index: u8,
    palette_edit: Option<(usize, [u8; 3])>,
    bg: Option<(egui::TextureHandle, [f32; 2])>,
    bg_blur: Option<egui::TextureHandle>,
    /// The background picture as Classic cards show it.
    bg_frost: Option<egui::TextureHandle>,
    bg_path: String,
    saved: BTreeMap<String, String>,
    gif: Option<(String, gif::Frames)>,
    gif_bright: u32,
    gif_speed: u32,
    playing: bool,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        // Segoe UI, like the current app's text. Falls back to egui's own font.
        let mut fonts = egui::FontDefinitions::default();
        let mut bold = vec![];
        for (name, file) in [("segoeb", "segoeuib.ttf"), ("segoe", "segoeui.ttf")] {
            if let Ok(bytes) = std::fs::read(format!("C:\\Windows\\Fonts\\{file}")) {
                fonts
                    .font_data
                    .insert(name.to_owned(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
                bold.push(name.to_owned());
                if name == "segoe" {
                    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
                        list.insert(0, name.to_owned());
                    }
                }
            }
        }
        bold.push("Ubuntu-Light".to_owned());
        let mut legend = vec!["legend".to_owned()];
        legend.extend(bold.iter().cloned());
        let legend_font = egui::FontData::from_static(include_bytes!("../assets/Montserrat-700.ttf"));
        fonts
            .font_data
            .insert("legend".to_owned(), std::sync::Arc::new(legend_font));
        fonts.families.insert(FontFamily::Name("legend".into()), legend);
        fonts.families.insert(FontFamily::Name("bold".into()), bold);
        ctx.set_fonts(fonts);
        let mut app = Self {
            page: 7,
            setpage: 2,
            board: 0,
            effect: 0,
            brightness: 4,
            speed: 2,
            color: [124, 214, 255],
            theme: 2,
            applied: None,
            painted: HashMap::new(),
            pictures: vec![None; BOARDS.len()],
            flags: HashMap::new(),
            picks: HashMap::new(),
            selected: HashSet::new(),
            grad: [[255, 179, 0], [255, 47, 160]],
            pk_bright: 4,
            glow: Color32::from_rgb(255, 200, 0),
            shots: vec![None; 3],
            hex: "#7cd6ff".to_owned(),
            link: link::Handle::spawn(ctx.clone()),
            live: None,
            found: Vec::new(),
            note: String::new(),
            color_index: 0,
            palette_edit: None,
            bar: Default::default(),
            bg: None,
            bg_blur: None,
            bg_frost: None,
            bg_path: String::new(),
            saved: BTreeMap::new(),
            gif: None,
            gif_bright: 100,
            gif_speed: 100,
            playing: false,
        };
        app.restore(ctx);
        app
    }

    fn flag(&mut self, key: &'static str, default: bool) -> &mut bool {
        self.flags.entry(key).or_insert(default)
    }

    fn pick(&mut self, key: &'static str, default: usize) -> &mut usize {
        self.picks.entry(key).or_insert(default)
    }

    /// The paint colour for a key at (x, y) in picture fractions: solid or gradient.
    fn paint_at(&self, x: f32, y: f32) -> Color32 {
        let c = |v: [u8; 3]| Color32::from_rgb(v[0], v[1], v[2]);
        if self.picks.get("mode").copied().unwrap_or(0) != 1 {
            return c(self.color);
        }
        let t = match self.picks.get("dir").copied().unwrap_or(0) {
            0 => x,
            1 => y,
            _ => (x + y) / 2.0,
        };
        c(self.grad[0]).lerp_to_gamma(c(self.grad[1]), t.clamp(0.0, 1.0))
    }

    /// Loads the saved settings and the background picture.
    fn restore(&mut self, ctx: &egui::Context) {
        let m = settings::load();
        if let Some(v) = m.get("theme").and_then(|v| v.parse().ok()) {
            self.theme = v;
        }
        for (key, default) in [("style", 0usize), ("lang", 0), ("opacity", 50), ("glass_t", 40), ("glass_e", 14), ("glass_r", 60), ("glass_rim", 0)] {
            let v = m.get(key).and_then(|v| v.parse().ok()).unwrap_or(default);
            *self.pick(key, default) = v;
        }
        for (key, default) in [("blur", true), ("frost", false), ("stagebg", false), ("onboarded", false)] {
            let v = m.get(key).map_or(default, |v| v == "1");
            *self.flag(key, default) = v;
        }
        if let Some(path) = m.get("bg") {
            if !path.is_empty() {
                self.set_background(ctx, path.clone());
            }
        }
        self.saved = self.snapshot();
    }

    /// Everything that is kept between runs.
    fn snapshot(&self) -> BTreeMap<String, String> {
        let mut m = BTreeMap::new();
        m.insert("theme".to_owned(), self.theme.to_string());
        for (key, default) in [("style", 0usize), ("lang", 0), ("opacity", 50), ("glass_t", 40), ("glass_e", 14), ("glass_r", 60), ("glass_rim", 0)] {
            m.insert(key.to_owned(), self.picks.get(key).copied().unwrap_or(default).to_string());
        }
        for (key, default) in [("blur", true), ("frost", false), ("stagebg", false), ("onboarded", false)] {
            let v = self.flags.get(key).copied().unwrap_or(default);
            m.insert(key.to_owned(), u8::from(v).to_string());
        }
        m.insert("bg".to_owned(), self.bg_path.clone());
        m
    }

    /// Shows a picture behind the app (an empty path removes it).
    fn set_background(&mut self, ctx: &egui::Context, path: String) {
        if path.is_empty() {
            self.bg = None;
            self.bg_blur = None;
            self.bg_frost = None;
            self.bg_path.clear();
            return;
        }
        match image::open(&path) {
            Ok(img) => {
                // Only shrink pictures larger than 4K, so big screens stay sharp.
                let rgba = if img.width() > 3840 || img.height() > 2160 {
                    img.thumbnail(3840, 2160).to_rgba8()
                } else {
                    img.to_rgba8()
                };
                let size = [rgba.width() as usize, rgba.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                let tex = ctx.load_texture("background", pixels, egui::TextureOptions::LINEAR);
                // A small copy, stretched back up, is the frosted version for the glass.
                let small = img.thumbnail(384, 216).to_rgba8();
                let small_size = [small.width() as usize, small.height() as usize];
                let small_pixels = egui::ColorImage::from_rgba_unmultiplied(small_size, small.as_raw());
                self.bg_blur = Some(ctx.load_texture("background-blur", small_pixels, egui::TextureOptions::LINEAR));
                let soft = frost::soften(&img.thumbnail(320, 320).to_rgba8(), 4.0);
                self.bg_frost = Some(ctx.load_texture("background-frost", soft, egui::TextureOptions::LINEAR));
                self.bg = Some((tex, [size[0] as f32, size[1] as f32]));
                self.bg_path = path;
            }
            Err(e) => self.note = format!("Could not open that picture: {e}"),
        }
    }

    /// Takes in what the keyboard worker has to say.
    fn poll_link(&mut self) {
        while let Ok(reply) = self.link.rx.try_recv() {
            match reply {
                link::Reply::Found(list) => {
                    self.note = if list.is_empty() { "No keyboard found yet.".to_owned() } else { String::new() };
                    self.found = list;
                }
                link::Reply::Connected { label, view, battery } => {
                    self.playing = false;
                    self.live = Some(Live { label, view, battery, busy: false });
                    self.board = 0;
                    self.bar.reset();
                    self.sync_from_view();
                    self.page = 0;
                    self.note.clear();
                }
                link::Reply::Asleep => {
                    self.note = "The keyboard is asleep. Press a key on it, then search again.".to_owned();
                }
                link::Reply::Progress(done) => self.bar.progress(done),
                link::Reply::Applied { view, ok, note } => {
                    self.bar.finished(if ok { applybar::Outcome::Ok } else { applybar::Outcome::Warn });
                    if let Some(l) = self.live.as_mut() {
                        l.view = view;
                        l.busy = false;
                    }
                    self.palette_edit = None;
                    self.sync_from_view();
                    self.note = if ok { note } else { format!("Written, but the keyboard did not report the new values. {note}") };
                }
                link::Reply::Battery(b) => {
                    if let Some(l) = self.live.as_mut() {
                        l.battery = b;
                    }
                }
                link::Reply::Playing(on) => self.playing = on,
                link::Reply::Lost => {
                    self.playing = false;
                    self.live = None;
                    self.page = 6;
                    self.note = "The keyboard went away. Waiting for it to come back...".to_owned();
                }
                link::Reply::Failed(message) => {
                    if let Some(l) = self.live.as_mut() {
                        if l.busy {
                            self.bar.finished(applybar::Outcome::Bad);
                        }
                        l.busy = false;
                    }
                    self.note = message;
                }
            }
        }
    }

    /// Makes the controls show what the keyboard has.
    fn sync_from_view(&mut self) {
        let Some(live) = self.live.as_ref() else { return };
        let v = live.view.clone();
        if let Some(i) = BOARDS[self.board].effects.iter().position(|e| e.mode == v.mode) {
            self.effect = i;
        }
        self.brightness = v.brightness.min(9);
        self.speed = usize::from(v.speed.min(4));
        self.color_index = v.color_index.min(7);
        if let Some(i) = SLEEP_VALUES.iter().position(|s| *s == v.sleep) {
            *self.pick("sleep", 5) = i;
        }
        *self.flag("sleep_dirty", false) = false;
    }

    /// What differs between the controls and the keyboard.
    fn pending_edit(&self) -> Option<link::Edit> {
        let live = self.live.as_ref()?;
        let mode = BOARDS[self.board].effects.get(self.effect)?.mode;
        let mut e = link::Edit::default();
        if mode != live.view.mode {
            e.mode = Some(mode);
        }
        if self.brightness != live.view.brightness {
            e.brightness = Some(self.brightness);
        }
        if self.speed as u8 != live.view.speed {
            e.speed = Some(self.speed as u8);
        }
        if self.color_index != live.view.color_index {
            e.color_index = Some(self.color_index);
        }
        if let Some((j, c)) = self.palette_edit {
            if live.view.palette.get(j) != Some(&c) {
                e.palette = Some((j, c));
            }
        }
        if self.flags.get("sleep_dirty").copied().unwrap_or(false) {
            let want = SLEEP_VALUES[self.picks.get("sleep").copied().unwrap_or(5).min(8)];
            if want != live.view.sleep {
                e.sleep = Some(want);
            }
        }
        if e.is_empty() { None } else { Some(e) }
    }

    fn send_edit(&mut self, edit: link::Edit) {
        if let Some(l) = self.live.as_mut() {
            l.busy = true;
        }
        self.bar.started();
        self.link.send(link::Command::Apply(edit));
    }

    /// The colour the effect shows: the keyboard's palette entry, or the demo colour.
    fn base_color(&self) -> Color32 {
        if let Some(l) = &self.live {
            let j = usize::from(self.color_index.min(6));
            let c = match self.palette_edit {
                Some((k, c)) if k == j => c,
                _ => l.view.palette[j],
            };
            return Color32::from_rgb(c[0], c[1], c[2]);
        }
        Color32::from_rgb(self.color[0], self.color[1], self.color[2])
    }

    /// The effect's seven palette colours, plus multicolour when the effect has it.
    fn palette_swatches(&mut self, ui: &mut egui::Ui, p: Pal, multi: bool) {
        let Some(live) = self.live.as_ref() else { return };
        let palette = live.view.palette;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (j, shown) in palette.iter().enumerate() {
                let c = match self.palette_edit {
                    Some((k, c)) if k == j => c,
                    _ => *shown,
                };
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                ui.painter().circle_filled(r.center(), 14.0, Color32::from_rgb(c[0], c[1], c[2]));
                if usize::from(self.color_index) == j {
                    ui.painter().circle_stroke(r.center(), 17.0, Stroke::new(2.0, p.text));
                }
                if resp.clicked() {
                    self.color_index = j as u8;
                }
            }
            if multi {
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                for k in 0..12 {
                    let t = k as f32 / 12.0;
                    let a = t * std::f32::consts::TAU;
                    ui.painter().circle_filled(r.center() + vec2(a.cos(), a.sin()) * 8.0, 6.0, hue(t));
                }
                if self.color_index == 7 {
                    ui.painter().circle_stroke(r.center(), 17.0, Stroke::new(2.0, p.text));
                }
                if resp.clicked() {
                    self.color_index = 7;
                }
            }
        });
        if self.color_index <= 6 {
            let j = usize::from(self.color_index);
            let mut rgb = match self.palette_edit {
                Some((k, c)) if k == j => c,
                _ => palette[j],
            };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Edit this colour")).size(12.5).color(p.muted));
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    self.palette_edit = Some((j, rgb));
                }
            });
        }
    }

    /// Decodes a board's picture the first time it is shown.
    fn picture(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        if self.pictures[i].is_none() {
            let image = image::load_from_memory(BOARDS[i].picture).ok()?.to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            let name = BOARDS[i].name;
            self.pictures[i] = Some(ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR));
        }
        self.pictures[i].clone()
    }

    fn keyboard(&mut self, ui: &mut egui::Ui, p: Pal, board: &Board, area: Rect) {
        let Some(picture) = self.picture(ui.ctx(), self.board) else {
            return;
        };
        let full = picture.size_vec2();
        let mut h = area.height();
        let mut w = h * full.x / full.y;
        if w > area.width() {
            w = area.width();
            h = w * full.y / full.x;
        }
        let rect = Rect::from_center_size(area.center(), vec2(w, h));
        let response = ui.interact(rect, ui.id().with("keyboard"), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let time = ui.input(|i| i.time) as f32;
        let tool = self.picks.get("tool").copied().unwrap_or(0);
        let base = self.base_color();
        let dark = *self.flag("picture", false) || self.page == 2;
        // Keys that were clicked or typed, fading, for the Reactive effect.
        let now = ui.input(|i| i.time);
        let typed: Vec<&str> = ui.input(|i| i.events.iter().filter_map(|e| match e {
            egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(key.name()),
            _ => None,
        }).collect());
        let clicked = response.clicked().then(|| response.interact_pointer_pos()).flatten();
        let pressed: Vec<f32> = board.keys.iter().enumerate().map(|(i, k)| {
            let [x, y, kw, kh] = k.rect;
            let at = Rect::from_min_size(rect.min + vec2(x * w, y * h), vec2(kw * w, kh * h));
            let id = egui::Id::new(("press", self.board, i));
            if clicked.is_some_and(|q| at.contains(q)) || typed.iter().any(|n| n.eq_ignore_ascii_case(k.short)) {
                ui.data_mut(|d| d.insert_temp(id, now));
            }
            ui.data(|d| d.get_temp::<f64>(id)).map_or(0.0, |when| (-(now - when) / 0.55).exp() as f32)
        }).collect();
        let mode = board.effects.get(self.effect).map_or(0, |e| e.mode);
        let mut palette = self.live.as_ref().map_or(preview::CYCLE, |l| l.view.palette);
        if let Some((j, c)) = self.palette_edit {
            palette[j] = c;
        }
        let tone = |c: Color32| [f32::from(c.r()), f32::from(c.g()), f32::from(c.b())];
        let multi = self.color_index == 7;
        let mut colors = if mode == 21 {
            (0..board.keys.len()).map(|i| self.painted.get(&(self.board, i)).map_or([0.0; 3], |&c| tone(c))).collect()
        } else {
            preview::frame(board, mode, time, self.speed as u8, (!multi).then(|| tone(base)), &palette, &pressed)
        };
        let lit = self.page != 1 && !dark;
        let level = if lit { f32::from(self.brightness) / 9.0 } else { 0.0 };
        for c in &mut colors {
            *c = c.map(|v| v.clamp(0.0, 255.0) * level);
        }
        let stage = Rect::from_min_max(area.min - vec2(16.0, 14.0), area.max + vec2(16.0, 44.0));
        preview::underglow(&ui.painter_at(stage), rect, &colors);
        painter.image(picture.id(), rect, uv, Color32::WHITE);
        if lit {
            preview::light(&painter, picture.id(), rect, board, &colors);
        }
        for (index, key) in board.keys.iter().enumerate() {
            let [x, y, kw, kh] = key.rect;
            let at = Rect::from_min_size(rect.min + vec2(x * w, y * h), vec2(kw * w, kh * h));
            let (light, strength) = if self.page == 1 {
                let c = self.painted.get(&(self.board, index)).copied();
                (c, f32::from(self.pk_bright) / 4.0)
            } else {
                (None, 0.0)
            };
            let face = at.shrink2(vec2(at.width() * 0.06, at.height() * 0.1));
            if let (Some(c), false) = (light, dark) {
                painter.rect_filled(face, 4.0, c.gamma_multiply(0.35 * strength));
            }
            if response.hover_pos().is_some_and(|q| at.contains(q)) {
                painter.rect_filled(face, 4.0, Color32::from_white_alpha(30));
                if self.page == 1 && tool == 0 && response.dragged() {
                    self.selected.insert((self.board, index));
                }
                if self.page == 1 && response.clicked() {
                    let key_id = (self.board, index);
                    if tool == 1 {
                        let c = self.paint_at(x, y);
                        self.painted.insert(key_id, c);
                    } else if !self.selected.remove(&key_id) {
                        self.selected.insert(key_id);
                    }
                }
            }
            if self.page == 1 && self.selected.contains(&(self.board, index)) {
                painter.rect_stroke(face, 4.0, Stroke::new(2.0, p.blue), egui::StrokeKind::Inside);
            }
            let [ir, ig, ib] = key.ink;
            let text = if self.page == 2 { key.short } else { key.label };
            let size = at.height() * if text.chars().count() > 2 { 0.17 } else { 0.24 };
            painter.text(
                pos2(at.center().x, at.top() + at.height() * 0.38),
                egui::Align2::CENTER_CENTER,
                text,
                FontId::new(size, FontFamily::Name("legend".into())),
                Color32::from_rgb(ir, ig, ib),
            );
        }
        // The window's glow follows the colour the keyboard is showing right now.
        let (hue, lum) = preview::mean(&colors);
        self.glow = if lum > 0.02 {
            Color32::from_rgb(hue[0] as u8, hue[1] as u8, hue[2] as u8)
        } else {
            Color32::from_rgb(110, 116, 130)
        };
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }

    fn stage(&mut self, ui: &mut egui::Ui, p: Pal, board: &Board, rect: Rect) {
        let painter = ui.painter_at(rect);
        // Settings > Theme > Keyboard background (Classic): a card behind the keyboard.
        if glass::get().is_none() && *self.flag("stagebg", false) && !frosted(&painter, rect, 20, p.surface.gamma_multiply(0.7)) {
            painter.rect_filled(rect, CornerRadius::same(20), p.surface.gamma_multiply(0.58));
        }
        glow(&painter, rect, self.glow);
        painter.rect_stroke(rect, CornerRadius::same(20), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
        let inner = Rect::from_min_max(rect.min + vec2(16.0, 14.0), rect.max - vec2(16.0, 44.0));
        self.keyboard(ui, p, board, inner);
        let seg = Rect::from_min_size(pos2(rect.right() - 132.0, rect.top() + 10.0), vec2(120.0, 26.0));
        if !frosted(&painter, seg, 13, p.surface.gamma_multiply(0.7)) {
            painter.rect_filled(seg, CornerRadius::same(13), p.bg.gamma_multiply(0.78));
        }
        let picture = *self.flag("picture", false);
        for (k, label) in ["Live", "Picture"].iter().enumerate() {
            let r = Rect::from_min_size(seg.min + vec2(2.0 + k as f32 * 58.0, 2.0), vec2(58.0, 22.0));
            let on = (k == 1) == picture;
            let resp = ui.interact(r, ui.id().with(("view", k)), Sense::click());
            if on {
                let edge = Stroke::new(1.0, p.accent.gamma_multiply(0.7));
                painter.rect(r, CornerRadius::same(11), p.accent.gamma_multiply(0.2), edge, egui::StrokeKind::Inside);
            }
            let color = if on { p.accent } else { p.muted };
            painter.text(r.center(), egui::Align2::CENTER_CENTER, *label, FontId::proportional(12.0), color);
            if resp.clicked() {
                *self.flag("picture", false) = k == 1;
            }
        }
        let cy = rect.bottom() - 21.0;
        let x = rect.left() + 14.0;
        let w = chip(ui, p, x, false, cy, board.name, None, false);
        let source = self.live.as_ref().map_or("Demo keyboard", |l| l.label);
        chip(ui, p, x + w + 6.0, false, cy, source, Some(p.ok), false);
        let time = ui.input(|i| i.time) as f32;
        let effect = board.effects.get(self.effect);
        let mut x = rect.right() - 14.0;
        let dim = trf("Brightness {#a}/{#b}", &[("a", self.brightness.to_string()), ("b", "9".to_owned())]);
        x -= chip(ui, p, x, true, cy, &dim, None, false) + 6.0;
        if self.page == 1 {
            chip(ui, p, x, true, cy, "Per-key", None, true);
        } else if let Some(e) = effect {
            let speed = format!("Speed {}/5", self.speed + 1);
            x -= chip(ui, p, x, true, cy, &speed, None, false) + 6.0;
            if !e.tag.is_empty() && e.name != "Off" {
                let dot = if e.tag == "Multicolour" {
                    egui::ecolor::Hsva::new((time * 0.2).fract(), 0.9, 1.0, 1.0).into()
                } else {
                    Color32::from_rgb(self.color[0], self.color[1], self.color[2])
                };
                x -= chip(ui, p, x, true, cy, e.tag, Some(dot), false) + 6.0;
            }
            chip(ui, p, x, true, cy, e.name, None, true);
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, p: Pal, max: bool, maximized: bool) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::hover());
        let drag = ui.interact(rect, ui.id().with("drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        let painter = ui.painter_at(rect);
        let cy = rect.center().y;
        // The app's own icon, 22 px (index.html).
        let logo = Rect::from_center_size(pos2(rect.left() + 11.0, cy), vec2(22.0, 22.0));
        let key = egui::Id::new("brand_icon");
        let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(key)).or_else(|| {
            let img = image::load_from_memory(include_bytes!("../assets/brand.png")).ok()?.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            let t = ui.ctx().load_texture("brand", pixels, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(key, t.clone()));
            Some(t)
        });
        if let Some(t) = tex {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(t.id(), logo, uv, Color32::WHITE);
        }
        // The moving rainbow title (--rgb-text in app.css), Segoe UI Semibold 14.
        let stops: [u32; 7] = if p.text.r() < 128 {
            [0xe0245e, 0xd97706, 0x16a34a, 0x0891b2, 0x4f46e5, 0x9333ea, 0xe0245e]
        } else {
            [0xff6b8b, 0xffc15e, 0x7dff9d, 0x5ee6ff, 0x8f9bff, 0xd28bff, 0xff6b8b]
        };
        let rgb = |h: u32| Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8);
        let time = ui.input(|i| i.time);
        if ui.input(|i| i.focused) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        let mut job = egui::text::LayoutJob::default();
        let title = "Aula Control";
        let count = title.chars().count();
        for (k, ch) in title.chars().enumerate() {
            let at = (k as f64 / count as f64 / 3.0 + time * 2.0 / 4.0).fract() as f32 * 6.0;
            let i = (at as usize).min(5);
            let color = rgb(stops[i]).lerp_to_gamma(rgb(stops[i + 1]), at - i as f32);
            let font = FontId::new(14.0, FontFamily::Name("bold".into()));
            job.append(&ch.to_string(), 0.0, egui::TextFormat::simple(font, color));
        }
        let galley = painter.layout_job(job);
        let title_at = pos2(rect.left() + 32.0, cy - galley.size().y / 2.0);
        let title_rect = Rect::from_min_size(title_at, galley.size());
        painter.galley(title_at, galley, Color32::WHITE);
        if ui.interact(title_rect, ui.id().with("brand"), Sense::click()).clicked() {
            self.page = 6;
        }
        let pencil = pos2(title_rect.right() + 26.0, cy);
        // The Edit layout pencil, the same outline as index.html's (24 unit box, drawn 16 px).
        let at = |x: f32, y: f32| pencil + vec2(x - 12.0, y - 12.0) * (16.0 / 24.0);
        let line = Stroke::new(1.2, p.muted);
        let body = [(4.5, 19.5), (5.4, 15.4), (16.2, 4.6), (17.7, 4.0), (19.2, 4.6), (19.8, 6.1), (19.2, 7.6), (8.6, 18.6)];
        painter.add(egui::Shape::closed_line(body.iter().map(|&(x, y)| at(x, y)).collect(), line));
        painter.line_segment([at(14.6, 6.2), at(17.8, 9.4)], line);

        let all = [(0, "Lighting"), (1, "Per-key"), (2, "Keys (experimental)"), (3, "TFT Editor"), (4, "Settings")];
        let tabs: Vec<(usize, &str)> = all.into_iter().filter(|t| t.0 != 3 || max).collect();
        let n = tabs.len() as f32;
        let track = Rect::from_center_size(pos2(rect.center().x, cy), vec2(n * 50.0 + (n - 1.0) * 2.0 + 8.0, 38.0));
        header_plate(&painter, track, 19, p);
        if let Some(k) = tabs.iter().position(|t| t.0 == self.page) {
            let first = Rect::from_min_size(track.min + vec2(4.0, 4.0), vec2(50.0, 30.0));
            let lit = glide(ui.ctx(), egui::Id::new("tab_at"), k, first, 52.0);
            let edge = Stroke::new(1.0, p.accent.gamma_multiply(0.75));
            painter.rect(lit, CornerRadius::same(15), p.accent.gamma_multiply(0.18), edge, egui::StrokeKind::Inside);
        }
        for (k, (page, label)) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(track.min + vec2(4.0 + k as f32 * 52.0, 4.0), vec2(50.0, 30.0));
            let on = self.page == *page;
            let resp = ui.interact(r, ui.id().with(("tab", *page)), Sense::click());
            if !on && resp.hovered() {
                painter.rect_filled(r, CornerRadius::same(15), p.soft);
            }
            icon(&painter, *page, r.center(), if on { p.text } else { p.muted });
            if *page == 2 {
                painter.circle_filled(r.right_top() + vec2(-10.0, 8.0), 3.0, Color32::from_rgb(255, 170, 0));
            }
            if resp.on_hover_text(tr(label)).clicked() {
                self.page = *page;
            }
        }

        // Window buttons as in app.css: 42 x 32, 12 px from the window edge, thin 13 px icons.
        let mut x = ui.ctx().content_rect().right() - 12.0;
        for k in 0..3 {
            let r = Rect::from_min_size(pos2(x - 42.0, cy - 16.0), vec2(42.0, 32.0));
            x -= 42.0;
            let resp = ui.interact(r, ui.id().with(("win", k)), Sense::click());
            let top = ui.painter();
            let face = r.shrink2(vec2(1.0, 0.0));
            if frosted(top, face, 8, p.surface.gamma_multiply(0.7)) {
                top.rect_stroke(face, CornerRadius::same(8), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
            }
            let mut color = p.text.gamma_multiply(0.72);
            if resp.hovered() {
                let fill = if k == 0 { Color32::from_rgb(229, 72, 77) } else { p.soft };
                top.rect_filled(r, CornerRadius::same(8), fill);
                color = if k == 0 { Color32::WHITE } else { p.text };
            }
            let line = Stroke::new(1.2, color);
            let c = r.center();
            // A point of the 10 unit icon box.
            let at = |x: f32, y: f32| c + vec2(x - 5.0, y - 5.0) * 1.3;
            match k {
                0 => {
                    top.line_segment([at(1.5, 1.5), at(8.5, 8.5)], line);
                    top.line_segment([at(8.5, 1.5), at(1.5, 8.5)], line);
                }
                1 if maximized => {
                    let front = Rect::from_min_max(at(1.2, 2.9), at(7.1, 8.8));
                    top.rect_stroke(front, CornerRadius::same(2), line, egui::StrokeKind::Middle);
                    let back = [(2.9, 2.9), (3.2, 1.6), (4.3, 1.2), (7.4, 1.2), (8.5, 1.7), (8.8, 2.6), (8.8, 5.7), (8.3, 6.8), (7.1, 7.1)];
                    top.add(egui::Shape::line(back.iter().map(|&(x, y)| at(x, y)).collect(), line));
                }
                1 => {
                    let square = Rect::from_min_max(at(1.3, 1.3), at(8.7, 8.7));
                    top.rect_stroke(square, CornerRadius::same(2), line, egui::StrokeKind::Middle);
                }
                _ => {
                    top.line_segment([at(1.6, 5.0), at(8.4, 5.0)], line);
                }
            }
            if resp.clicked() {
                let cmd = match k {
                    0 => egui::ViewportCommand::Close,
                    1 => egui::ViewportCommand::Maximized(!maximized),
                    _ => egui::ViewportCommand::Minimized(true),
                };
                ui.ctx().send_viewport_cmd(cmd);
            }
        }
        x -= 8.0;
        let pill = Rect::from_min_size(pos2(x - 93.0, cy - 16.0), vec2(93.0, 32.0));
        x -= 101.0;
        header_plate(&painter, pill, 16, p);
        painter.circle_stroke(pos2(pill.left() + 20.0, cy), 6.0, Stroke::new(1.4, p.text));
        painter.circle_stroke(pos2(pill.left() + 20.0, cy), 2.4, Stroke::new(1.4, p.text));
        painter.text(pos2(pill.left() + 34.0, cy), egui::Align2::LEFT_CENTER, "Support", FontId::proportional(12.5), p.text);
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("support_at"), pill));
        if ui.interact(pill, ui.id().with("support"), Sense::click()).clicked() {
            let open = self.flag("support", false);
            *open = !*open;
        }
        let pill = Rect::from_min_size(pos2(x - 96.0, cy - 16.0), vec2(96.0, 32.0));
        x -= 104.0;
        header_plate(&painter, pill, 16, p);
        let track = Rect::from_min_size(pos2(pill.left() + 12.0, cy - 4.0), vec2(38.0, 8.0));
        painter.rect_filled(track, CornerRadius::same(4), p.raise);
        let percent = match &self.live {
            Some(l) => l.battery,
            None => Some(78),
        };
        let filled = 38.0 * f32::from(percent.unwrap_or(0)) / 100.0;
        painter.rect_filled(Rect::from_min_size(track.min, vec2(filled, 8.0)), CornerRadius::same(4), p.ok);
        let shown = percent.map_or("\u{2014}".to_owned(), |v| format!("{v}%"));
        painter.text(pos2(pill.left() + 56.0, cy), egui::Align2::LEFT_CENTER, shown, FontId::proportional(12.5), p.text);
        if ui.interact(pill, ui.id().with("battery"), Sense::click()).clicked() {
            self.page = 5;
        }
        painter.circle_filled(pos2(x - 4.0, cy), 4.0, p.ok);
    }

    /// The Custom side of the Lighting page: effects drawn by the app.
    fn custom_fx(&mut self, ui: &mut egui::Ui, p: Pal) {
        group(ui, p, |ui| {
            ui.label(RichText::new(tr("GIF lighting")).size(15.0).strong());
            let ready = self.live.is_some() && self.board == 0;
            let name = self.gif.as_ref().map_or("No GIF chosen", |g| g.0.as_str());
            ui.label(RichText::new(name).size(13.0).color(p.muted));
            ui.add_space(8.0);
            let mut changed = false;
            ui.horizontal(|ui| {
                if pill_btn(ui, p, "Choose GIF", true, true) {
                    if let Some(path) = rfd::FileDialog::new().add_filter("GIF", &["gif"]).pick_file() {
                        match gif::load(&path) {
                            Ok(frames) => {
                                let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                                self.gif = Some((name, frames));
                                changed = self.playing;
                            }
                            Err(e) => self.note = format!("Could not open that GIF: {e}"),
                        }
                    }
                }
                if self.playing {
                    if pill_btn(ui, p, "Stop", true, false) {
                        self.link.send(link::Command::Stop);
                    }
                } else if pill_btn(ui, p, "Play on keyboard", ready && self.gif.is_some(), true) {
                    changed = true;
                }
            });
            ui.add_space(8.0);
            let bright = egui::Slider::new(&mut self.gif_bright, 10..=100).suffix("%").text(tr("Brightness"));
            let a = ui.add(bright);
            let speed = egui::Slider::new(&mut self.gif_speed, 25..=300).suffix("%").text(tr("Speed"));
            let b = ui.add(speed);
            changed |= self.playing && (a.changed() || b.changed());
            if changed {
                if let Some((_, frames)) = &self.gif {
                    self.link.send(link::Command::Play(gif::adjust(frames, self.gif_bright, self.gif_speed)));
                }
            }
            if !ready {
                ui.label(RichText::new(tr("Connect an F75 keyboard to play.")).size(12.5).color(p.muted));
            }
        });
    }

    fn lighting(&mut self, ui: &mut egui::Ui, p: Pal, board: &Board) {
        let time = ui.input(|i| i.time) as f32;
        let aspect = self.picture(ui.ctx(), self.board).map_or(2.0, |t| t.size_vec2().x / t.size_vec2().y);
        let base = self.base_color();
        split(ui, 0.587, |ui, right| {
            if !right {
                group(ui, p, |ui| {
                    let effect = board.effects.get(self.effect);
                    let name = effect.map_or("", |e| e.name);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Effect")).size(15.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr(name)).size(12.5).strong().color(p.accent));
                        });
                    });
                    if let Some(e) = effect {
                        ui.label(RichText::new(tr(e.desc)).size(13.0).color(p.muted));
                        if e.name != "Off" {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                chip_inline(ui, p, e.tag, true);
                                chip_inline(ui, p, if e.speed { "Adjustable speed" } else { "Fixed speed" }, false);
                                if e.own {
                                    chip_inline(ui, p, "Own brightness", false);
                                }
                                chip_inline(ui, p, &format!("Mode {}", e.mode), false);
                            });
                        }
                    }
                });
                ui.vertical_centered(|ui| {
                    pills(ui, p, self.pick("stock", 0), &[(0, "Stock"), (1, "Custom")]);
                });
                ui.add_space(12.0);
                if *self.pick("stock", 0) == 1 {
                    self.custom_fx(ui, p);
                    return;
                }
                let gap = 10.0;
                let width = (ui.available_width() - gap * 4.0 - 1.0) / 5.0;
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                ui.horizontal_wrapped(|ui| {
                    for (i, e) in board.effects.iter().enumerate() {
                        if effect_tile(ui, p, board, e, self.effect == i, width, aspect, base, time) {
                            self.effect = i;
                        }
                    }
                });
            } else {
                group(ui, p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Brightness")).size(14.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let text = trf("Level {#a} of {#b}", &[("a", self.brightness.to_string()), ("b", "9".to_owned())]);
                            ui.label(RichText::new(tr(&text)).size(12.5).color(p.muted));
                            bars(ui, p, usize::from(self.brightness), 9);
                        });
                    });
                    slider(ui, p, &mut self.brightness, 9);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Off")).size(11.5).color(p.muted));
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr("Max")).size(11.5).color(p.muted));
                        });
                    });
                });
                group(ui, p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Speed")).size(14.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let text = trf("Level {#a} of {#b}", &[("a", (self.speed + 1).to_string()), ("b", "5".to_owned())]);
                            ui.label(RichText::new(tr(&text)).size(12.5).color(p.muted));
                            bars(ui, p, self.speed + 1, 5);
                        });
                    });
                    ui.add_space(6.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
                    painter_track(ui, p, rect);
                    let cell = (rect.width() - 8.0) / 5.0;
                    let first = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(cell, 34.0));
                    let lit = glide(ui.ctx(), ui.id().with("speed_at"), self.speed, first, cell);
                    let edge = Stroke::new(1.0, p.accent.gamma_multiply(0.75));
                    ui.painter().rect(lit, CornerRadius::same(10), p.accent.gamma_multiply(0.2), edge, egui::StrokeKind::Inside);
                    for k in 0..5 {
                        let r = Rect::from_min_size(rect.min + vec2(4.0 + k as f32 * cell, 4.0), vec2(cell, 34.0));
                        let on = self.speed == k;
                        let resp = ui.interact(r, ui.id().with(("speed", k)), Sense::click());
                        let color = if on { p.accent } else { p.muted };
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(14.0), color);
                        if resp.clicked() {
                            self.speed = k;
                        }
                    }
                });
                if board.effects.get(self.effect).is_some_and(|e| e.tag == "Single colour" || e.tag == "Colour or multi") {
                    group(ui, p, |ui| {
                        ui.label(RichText::new(tr("Colour")).size(14.0).strong());
                        ui.add_space(6.0);
                        if self.live.is_some() {
                            let multi = board.effects.get(self.effect).is_some_and(|e| e.tag == "Colour or multi");
                            self.palette_swatches(ui, p, multi);
                        } else {
                            swatches(ui, p, &mut self.color);
                        }
                    });
                }
                group(ui, p, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    row(ui, p, "Lights turn off after", "", |ui| {
                        let before = *self.pick("sleep", 5);
                        select(ui, "sleep", self.pick("sleep", 5), &SLEEP);
                        if *self.pick("sleep", 5) != before {
                            *self.flag("sleep_dirty", false) = true;
                        }
                    });
                });
            }
        });
    }

    fn perkey(&mut self, ui: &mut egui::Ui, p: Pal) {
        let board = self.board;
        let chosen = self.selected.iter().filter(|k| k.0 == board).count();
        group(ui, p, |ui| {
            let total = ui.available_width();
            let widths = [total * 0.29, total * 0.40, total * 0.27];
            let mut rects = vec![];
            ui.horizontal_top(|ui| {
                let tool = column(ui, widths[0], |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Tool")).size(15.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(trf(if chosen == 1 { "{n} key selected" } else { "{n} keys selected" }, &[("n", chosen.to_string())])).size(12.5).color(p.muted));
                        });
                    });
                    let w = ui.available_width();
                    wide_seg(ui, p, self.pick("tool", 0), &["Select", "Brush"], w);
                    ui.add_space(10.0);
                    ui.label(RichText::new(tr("Selection")).size(15.0).strong());
                    ui.horizontal_wrapped(|ui| {
                        if pill_btn(ui, p, "Select all", true, false) {
                            for i in 0..BOARDS[board].keys.len() {
                                self.selected.insert((board, i));
                            }
                        }
                        if pill_btn(ui, p, "Clear selection", chosen > 0, false) {
                            self.selected.clear();
                        }
                        if pill_btn(ui, p, "Turn all off", true, false) {
                            self.painted.clear();
                        }
                    });
                });
                ui.add_space(12.0);
                let colour = column(ui, widths[1], |ui| {
                    ui.label(RichText::new(tr("Colour")).size(15.0).strong());
                    let w = ui.available_width();
                    wide_seg(ui, p, self.pick("mode", 0), &["Solid", "Gradient", "Image"], w);
                    ui.add_space(10.0);
                    let mode = *self.pick("mode", 0);
                    match mode {
                        0 => {
                            ui.horizontal(|ui| {
                                let (sw, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                                let c = Color32::from_rgb(self.color[0], self.color[1], self.color[2]);
                                ui.painter().rect_filled(sw, CornerRadius::same(10), c);
                                let mut hex = self.hex.clone();
                                let edit = egui::TextEdit::singleline(&mut hex)
                                    .desired_width(86.0)
                                    .font(FontId::monospace(13.0));
                                let resp = ui.add(edit);
                                if resp.changed() {
                                    if let Some(v) = parse_hex(&hex) {
                                        self.color = v;
                                    }
                                    self.hex = hex;
                                } else if !resp.has_focus() {
                                    let v = self.color;
                                    self.hex = format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2]);
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for hexv in PALETTE {
                                    let c = Color32::from_rgb((hexv >> 16) as u8, (hexv >> 8) as u8, hexv as u8);
                                    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                                    ui.painter().circle_filled(r.center(), 11.5, c);
                                    ui.painter().circle_stroke(r.center(), 11.5, Stroke::new(1.0, p.line2));
                                    if resp.clicked() {
                                        self.color = [c.r(), c.g(), c.b()];
                                    }
                                }
                            });
                        }
                        1 => {
                            ui.horizontal(|ui| {
                                ui.label(tr("Start"));
                                ui.color_edit_button_srgb(&mut self.grad[0]);
                                ui.label(tr("End"));
                                ui.color_edit_button_srgb(&mut self.grad[1]);
                                if ui.button(tr("Swap")).clicked() {
                                    self.grad.swap(0, 1);
                                }
                            });
                            ui.add_space(8.0);
                            let dirs = [(0, "Left to right"), (1, "Top to bottom"), (2, "Diagonal")];
                            pills(ui, p, self.pick("dir", 0), &dirs);
                        }
                        _ => {
                            ui.label(RichText::new(tr("Painting from a picture is not built yet.")).color(p.muted));
                        }
                    }
                });
                ui.add_space(12.0);
                let presets = column(ui, widths[2], |ui| {
                    ui.label(RichText::new(tr("Presets")).size(15.0).strong());
                    ui.add_space(4.0);
                    let cell = (ui.available_width() - 16.0) / 3.0;
                    ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                    ui.horizontal_wrapped(|ui| {
                        for (_, a, b) in PRESETS {
                            let (r, resp) = ui.allocate_exact_size(vec2(cell, 28.0), Sense::click());
                            gradient_bar(ui.painter(), r, a, b);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.grad = [a, b];
                                *self.pick("mode", 0) = 1;
                            }
                        }
                    });
                    ui.add_space(70.0);
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if pill_btn(ui, p, "Fill all keys", true, true) {
                            for (i, key) in BOARDS[board].keys.iter().enumerate() {
                                let c = self.paint_at(key.rect[0], key.rect[1]);
                                self.painted.insert((board, i), c);
                            }
                        }
                        if pill_btn(ui, p, "Paint selected", chosen > 0, true) {
                            for (i, key) in BOARDS[board].keys.iter().enumerate() {
                                if self.selected.contains(&(board, i)) {
                                    let c = self.paint_at(key.rect[0], key.rect[1]);
                                    self.painted.insert((board, i), c);
                                }
                            }
                        }
                    });
                });
                rects = vec![tool, colour, presets];
            });
            let top = rects[1].top() - 4.0;
            let bottom = rects.iter().map(|r| r.bottom()).fold(0.0, f32::max);
            for r in &rects[..2] {
                ui.painter().vline(r.right() + 6.0, top..=bottom, Stroke::new(1.0, p.line));
            }
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("\u{2600}  Brightness")).size(14.0).strong().color(p.muted));
                let width = (ui.available_width() - 200.0).max(100.0);
                ui.allocate_ui(vec2(width, 40.0), |ui| slider(ui, p, &mut self.pk_bright, 4));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(tr("Apply Per-key first")).size(12.5).color(p.muted));
                    bars(ui, p, usize::from(self.pk_bright), 9);
                });
            });
        });
        let note = RichText::new(tr("Click or drag across the keys above to select them, then press Paint selected.")).size(13.0).color(p.muted);
        ui.label(note);
        let note = "Painting and brightness only change the preview. Press Apply to keyboard to write them and switch to the Per-key effect.";
        ui.label(RichText::new(note).size(13.0).color(p.muted));
    }

    fn keys_page(&mut self, ui: &mut egui::Ui, p: Pal) {
        ui.horizontal(|ui| {
            let orange = Color32::from_rgb(255, 170, 0);
            egui::Frame::new()
                .fill(orange.gamma_multiply(0.14))
                .stroke(Stroke::new(1.0, orange.gamma_multiply(0.7)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(10, 3))
                .show(ui, |ui| ui.label(RichText::new(tr("EXPERIMENTAL")).size(11.0).strong().color(orange)));
            let note = "Key assignment is experimental. Nothing is sent to the keyboard until you press Apply.";
            ui.label(RichText::new(note).size(13.0).color(p.muted));
        });
        ui.add_space(10.0);
        split(ui, 0.49, |ui, right| {
            if !right {
                group(ui, p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Key")).size(15.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr("Pick a key on the keyboard")).size(13.0).strong());
                        });
                    });
                    ui.add_space(6.0);
                    let w = ui.available_width();
                    wide_seg(ui, p, self.pick("layer", 0), &["Default", "FN1"], w);
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("What the key does on its own.")).size(13.0).color(p.muted));
                    ui.add_space(36.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Changes")).size(15.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr("None")).size(13.0).strong());
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        pill_btn(ui, p, "Apply to keyboard", false, true);
                        pill_btn(ui, p, "Discard", false, false);
                        pill_btn(ui, p, "Restore this key", false, false);
                        pill_btn(ui, p, "Restore this layer", false, false);
                    });
                    ui.add_space(6.0);
                    let note = "Changes go to the keyboard when you press Apply. Restore puts keys back as they were when you first opened this tab. The Fn key and the keyboard\u{2019}s special keys are never changed.";
                    ui.label(RichText::new(note).size(12.5).color(p.muted));
                });
            } else {
                group(ui, p, |ui| {
                    ui.label(RichText::new(tr("Assign")).size(15.0).strong());
                    ui.add_space(6.0);
                    let cats = ["Letters", "Numbers", "Symbols", "Editing", "Navigation", "F1 to F24", "Keypad", "Media"];
                    let chosen = *self.pick("cat", 0);
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in cats.iter().enumerate() {
                            let on = chosen == i;
                            let fill = if on { p.accent.gamma_multiply(0.18) } else { Color32::TRANSPARENT };
                            let edge = if on { p.accent.gamma_multiply(0.75) } else { p.line2 };
                            let button = egui::Button::new(RichText::new(*name).size(13.0)).fill(fill).stroke(Stroke::new(1.0, edge)).corner_radius(CornerRadius::same(99)).min_size(vec2(0.0, 30.0));
                            if ui.add(button).clicked() {
                                *self.pick("cat", 0) = i;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    let keys: Vec<String> = match chosen {
                        0 => ('A'..='Z').map(String::from).collect(),
                        1 => ('0'..='9').map(String::from).collect(),
                        2 => ["-", "=", "[", "]", "\\", ";", "'", ",", ".", "/", "`"].map(String::from).to_vec(),
                        3 => ["Esc", "Tab", "Caps", "Enter", "Bksp", "Del", "Ins", "Space"].map(String::from).to_vec(),
                        4 => ["Up", "Down", "Left", "Right", "Home", "End", "PgUp", "PgDn"].map(String::from).to_vec(),
                        5 => (1..=24).map(|n| format!("F{n}")).collect(),
                        6 => ["Num 0", "Num 1", "Num 2", "Num 3", "Num 4", "Num 5", "Num 6", "Num 7", "Num 8", "Num 9", "Num +", "Num -", "Num *", "Num /"].map(String::from).to_vec(),
                        _ => ["Play/Pause", "Next", "Previous", "Stop", "Vol +", "Vol -", "Mute"].map(String::from).to_vec(),
                    };
                    let gap = 8.0;
                    let width = (ui.available_width() - gap * 7.0 - 1.0) / 8.0;
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    ui.horizontal_wrapped(|ui| {
                        for key in &keys {
                            let (r, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
                            ui.painter().rect_filled(r, CornerRadius::same(10), p.bg.gamma_multiply(0.7));
                            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, key, FontId::proportional(13.0), p.muted.gamma_multiply(0.7));
                        }
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("With")).size(15.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr("No modifier")).size(13.0).strong());
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        for name in ["L Ctrl", "L Shift", "L Alt", "L Win", "R Ctrl", "R Shift", "R Alt", "R Win"] {
                            pill_btn(ui, p, name, false, false);
                        }
                        pill_btn(ui, p, "Use the modifiers alone", false, false);
                    });
                });
            }
        });
    }

    fn battery(&mut self, ui: &mut egui::Ui, p: Pal) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400) as i64;
        split(ui, 0.33, |ui, right| {
            if !right {
                group(ui, p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("78%")).size(46.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr("3 d 10 h left")).size(13.5).color(p.muted));
                        });
                    });
                    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                    ui.painter().rect_filled(bar, CornerRadius::same(13), p.bg);
                    let fill = Rect::from_min_size(bar.min, vec2(bar.width() * 0.78, 26.0));
                    ui.painter().rect_filled(fill, CornerRadius::same(13), p.ok);
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr("Running on battery")).size(13.0).color(p.muted));
                    ui.add_space(10.0);
                    for (k, v) in [("Source", "Demo keyboard"), ("Updated", "15 s ago")] {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(k).size(13.5).color(p.muted));
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(v).size(13.5));
                            });
                        });
                    }
                    ui.add_space(8.0);
                    pill_btn(ui, p, "Read battery now", true, true);
                });
                group(ui, p, |ui| {
                    row(ui, p, "Low battery alert at or below", "", |ui| {
                        select(ui, "low", self.pick("low", 3), &LOW);
                    });
                    let hint = "This only works while Aula Control is running in the background (hidden in the tray is fine). If the app is closed or quit, nothing watches the battery and the light will not turn red. Turn on Start with Windows in Settings > App to keep it running. Needs the 2.4G dongle or the USB-C cable. Hover the tray icon to see what the app uses right now.";
                    row(ui, p, "Red breathing light on the keyboard when it is low", hint, |ui| {
                        switch(ui, p, self.flag("lowlight", true));
                    });
                    row(ui, p, "Tell me when it is fully charged", "", |ui| {
                        switch(ui, p, self.flag("full", false));
                    });
                });
            } else {
                group(ui, p, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Battery activity")).size(14.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(tr("17 readings, low 78%, high 86%")).size(13.0).strong());
                        });
                    });
                    ui.add_space(6.0);
                    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                    let cell = strip.width() / 7.0;
                    for k in 0..7 {
                        let (_, _, d) = civil(now - 6 + k);
                        let r = Rect::from_min_size(strip.min + vec2(k as f32 * cell, 0.0), vec2(cell, 40.0)).shrink2(vec2(2.0, 0.0));
                        if k == 6 {
                            ui.painter().rect_filled(r, CornerRadius::same(14), p.raise);
                        }
                        let color = if k == 6 { p.text } else { p.muted };
                        let font = FontId::new(15.0, FontFamily::Name("bold".into()));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, d.to_string(), font, color);
                    }
                    let (_, m, d) = civil(now);
                    let label = format!("{d} {} {}", MONTHS[(m - 1) as usize], tr("Today"));
                    ui.label(RichText::new(label).size(13.0).color(p.muted));
                    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
                    let plot = Rect::from_min_max(area.min + vec2(0.0, 28.0), area.max - vec2(40.0, 28.0));
                    let painter = ui.painter_at(area);
                    painter.rect_filled(plot, 0.0, p.bg.gamma_multiply(0.8));
                    let now_x = plot.left() + plot.width() * 0.34;
                    for i in 0..9 {
                        let x = plot.left() + 8.0 + i as f32 * 28.5;
                        let bar = Rect::from_min_max(pos2(x, plot.top() + 21.0), pos2(x + 14.0, plot.bottom() - 1.0));
                        painter.rect_filled(bar, CornerRadius::same(7), Color32::from_rgb(112, 122, 152));
                    }
                    let top = plot.top() + 31.0;
                    let tail = vec![pos2(now_x, top), pos2(plot.right(), top + 19.0), pos2(plot.right(), plot.bottom()), pos2(now_x, plot.bottom())];
                    painter.add(egui::Shape::convex_polygon(tail, Color32::from_rgb(60, 64, 76), Stroke::NONE));
                    painter.vline(now_x, plot.top() - 6.0..=plot.bottom(), Stroke::new(2.0, Color32::WHITE));
                    let bubble = Rect::from_center_size(pos2(now_x, plot.top() - 18.0), vec2(48.0, 26.0));
                    painter.rect_filled(bubble, CornerRadius::same(13), p.raise);
                    painter.text(bubble.center(), egui::Align2::CENTER_CENTER, "78", FontId::new(13.0, FontFamily::Name("bold".into())), p.text);
                    let small = FontId::proportional(11.5);
                    painter.text(pos2(plot.right() + 8.0, plot.top()), egui::Align2::LEFT_CENTER, "100", small.clone(), p.muted);
                    painter.text(pos2(plot.right() + 8.0, plot.bottom()), egui::Align2::LEFT_CENTER, "0", small.clone(), p.muted);
                    painter.text(pos2(plot.right() + 8.0, plot.bottom() + 14.0), egui::Align2::LEFT_CENTER, "(%)", small.clone(), p.muted);
                    painter.text(pos2(plot.left(), plot.bottom() + 14.0), egui::Align2::LEFT_CENTER, "12 AM", small.clone(), p.muted);
                    painter.text(pos2(plot.center().x, plot.bottom() + 14.0), egui::Align2::LEFT_CENTER, "12 PM", small, p.muted);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        for (name, color) in [("Battery level", Color32::from_rgb(112, 122, 152)), ("Charging", p.ok), ("Estimated battery level", Color32::from_rgb(100, 104, 116))] {
                            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 5.0, color);
                            ui.label(RichText::new(name).size(13.0).color(p.muted));
                            ui.add_space(10.0);
                        }
                    });
                    ui.add_space(6.0);
                    pill_btn(ui, p, "Clear history", true, false);
                });
                group(ui, p, |ui| {
                    ui.label(RichText::new(tr("Since last charge")).size(14.0).strong());
                    ui.label(RichText::new(tr("Battery level   Estimated level")).size(12.5).color(p.muted));
                });
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui, p: Pal) {
        let width = ui.available_width().min(760.0);
        let side = (ui.available_width() - width) / 2.0;
        ui.horizontal_top(|ui| {
            ui.add_space(side);
            ui.vertical(|ui| {
                ui.set_width(width);
                let tabs = ["Keyboard", "App", "Theme", "About", "Debugging"];
                wide_seg(ui, p, &mut self.setpage, &tabs, width.min(560.0));
                ui.add_space(16.0);
                let at = self.setpage;
                turn(ui, "set-page", at, |ui| self.settings_body(ui, p));
                ui.add_space(6.0);
                let line = format!("Aula Control Rust {VERSION}  .  Unofficial and not affiliated with AULA.");
                ui.label(RichText::new(line).size(12.5).color(p.muted));
            });
        });
    }

    fn settings_body(&mut self, ui: &mut egui::Ui, p: Pal) {
        match self.setpage {
            0 => {
                section(ui, p, "Keyboard tools", |ui| {
                    let hint = "Off by default. When on, your settings are written back if the keyboard comes back with different ones, for example after sleep or a restart. When off, connecting changes nothing on the keyboard.\nNot used with the demo keyboard.";
                    row(ui, p, "Restore settings after a reset", hint, |ui| {
                        switch(ui, p, self.flag("restore", false));
                        pill_btn(ui, p, "Restore now", false, true);
                    });
                    let hint = "How many brightness steps the Lighting tab offers. It grows by itself when the keyboard reports a higher level, for example after you raise it with the keyboard's own brightness keys. A number above what your keyboard supports may do nothing.";
                    row(ui, p, "Brightness levels", hint, |ui| {
                        let levels = ["4", "5", "6", "7", "8", "9"];
                        select(ui, "levels", self.pick("levels", 0), &levels);
                    });
                    let hint = "Who dims the Per-key colours. \"Keyboard\" sends them at full strength and lets the keyboard apply its own brightness level, the one its Fn keys change too, so the slider and the Fn keys always agree. \"App\" dims the colours itself before sending them. Pick \"App\" if the brightness slider stops changing the Per-key lighting.";
                    row(ui, p, "Per-key brightness", hint, |ui| {
                        select(ui, "dim", self.pick("dim", 0), &["Keyboard", "App"]);
                    });
                    let hint = "Puts the lighting (effect, brightness, speed, colours), the per-key colours, the light-off timer and any keys you reassigned back to their defaults. On the F75 Max: lighting, response, sleep, key locks and per-key colours. On the F75 HE: lighting and per-key colours (its Hall-effect settings are not touched). The knob setting and the Fn layer's special keys stay as they are.";
                    row(ui, p, "Reset keyboard", hint, |ui| {
                        let _ = ui.button(tr("Reset keyboard"));
                    });
                });
                section(ui, p, "Backup", |ui| {
                    let hint = "Importing loads settings into the preview. Nothing is written until you press Apply.";
                    row(ui, p, "Keyboard settings", hint, |ui| {
                        let _ = ui.button(tr("Load original"));
                        let _ = ui.button(tr("Import"));
                        let _ = ui.button(tr("Export"));
                    });
                });
            }
            1 => {
                let arabic = self.shot(ui.ctx(), 2);
                section(ui, p, "Language", |ui| {
                    let hint = "The language of the whole app. Arabic is shown right to left.";
                    row(ui, p, "Language", hint, |ui| {
                        lang_seg(ui, p, self.pick("lang", 0), arabic.as_ref());
                    });
                });
                section(ui, p, "App", |ui| {
                    row(ui, p, "Keep running in the tray when closed", "", |ui| {
                        switch(ui, p, self.flag("tray", true));
                    });
                    row(ui, p, "Start with Windows", "", |ui| {
                        switch(ui, p, self.flag("login", false));
                    });
                    row(ui, p, "Start hidden in the tray", "Only when Windows starts the app.", |ui| {
                        switch(ui, p, self.flag("hidden", false));
                    });
                    let hint = "Looks on GitHub for a newer version when the app starts, then every few hours.";
                    row(ui, p, "Check for updates automatically", hint, |ui| {
                        switch(ui, p, self.flag("update", true));
                    });
                    let hint = "Also offers test versions (betas) before they are final. They may have bugs. Off by default.";
                    row(ui, p, "Get beta updates", hint, |ui| {
                        switch(ui, p, self.flag("beta", false));
                    });
                    row(ui, p, "Software update", "", |ui| {
                        let _ = ui.button(tr("Check for updates"));
                    });
                });
            }
            2 => {
                let dark_now = ui.visuals().dark_mode;
                section(ui, p, "Appearance", |ui| {
                    let hint = if self.theme == 2 {
                        trf("Following your system, which is {a} right now.", &[("a", tr(if dark_now { "dark" } else { "light" }).to_owned())])
                    } else {
                        "Dark, light, or the same as your system.".to_owned()
                    };
                    row(ui, p, "Theme", &hint, |ui| {
                        pills(ui, p, &mut self.theme, &[(0, "Dark"), (1, "Light"), (2, "System")]);
                    });
                    let hint = "Classic is the original look. Liquid glass makes the controls glass that blurs the picture behind them, like iOS.";
                    row(ui, p, "UI", hint, |ui| {
                        pills(ui, p, self.pick("style", 0), &[(0, "Classic"), (1, "Liquid glass")]);
                    });
                    let hint = "Opens the screen you saw when you first installed the app: pick Classic or Liquid glass and try each one\u{2019}s options on a live preview.";
                    row(ui, p, "Customisation screen", hint, |ui| {
                        pill_btn(ui, p, "Open", true, true);
                    });
                    let hint = "Frosted blur behind the tabs, cards, tiles and pop-ups. Turn it off for a flatter look that is lighter on the computer.";
                    row(ui, p, "Blur", hint, |ui| switch(ui, p, self.flag("blur", true)));
                    let hint = "A panel behind the keyboard picture, in the same style as the cards below it. Off by default: the keyboard sits straight on the page.";
                    row(ui, p, "Keyboard background", hint, |ui| switch(ui, p, self.flag("stagebg", false)));
                });
                if *self.pick("style", 0) == 1 {
                    section(ui, p, "Liquid glass", |ui| {
                        let rows = [
                            ("glass_t", "Transparency", "How much of the page shows through the glass.", 40usize, 100usize, "%"),
                            ("glass_e", "Edge width", "How wide the bent edge of every glass piece is.", 14, 40, " px"),
                            ("glass_r", "Refraction", "How strongly the picture bends at the edge.", 60, 150, " px"),
                            ("glass_rim", "Rim thickness", "The thin bright line around each piece.", 0, 100, "%"),
                        ];
                        for (key, title, hint, default, max, unit) in rows {
                            row(ui, p, title, hint, |ui| {
                                let value = *self.pick(key, default);
                                ui.label(RichText::new(format!("{value}{unit}")).size(13.0).color(p.muted));
                                ui.spacing_mut().slider_width = 140.0;
                                ui.add(egui::Slider::new(self.pick(key, default), 0..=max).show_value(false));
                            });
                        }
                        row(ui, p, "Reset", "Back to the default glass.", |ui| {
                            if pill_btn(ui, p, "Reset", true, true) {
                                for (key, _, _, default, _, _) in rows {
                                    *self.pick(key, default) = default;
                                }
                            }
                        });
                    });
                }
                section(ui, p, "Background", |ui| {
                    ui.label(RichText::new(tr("Choose a background")).size(15.0).strong());
                    let hint = "Tap one to use it behind the app, or tap + to add your own picture or video. None is on until you pick it.";
                    ui.label(RichText::new(tr(hint)).size(13.0).color(p.muted));
                    ui.add_space(10.0);
                    let has = !self.bg_path.is_empty();
                    let name = std::path::Path::new(&self.bg_path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_owned();
                    let thumb = self.bg.as_ref().map(|(t, _)| t.clone());
                    let ctx = ui.ctx().clone();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 20.0;
                        if bg_tile(ui, p, "None", !has, None, false) {
                            self.set_background(&ctx, String::new());
                        }
                        if has {
                            bg_tile(ui, p, &name, true, thumb.as_ref(), false);
                        }
                        if bg_tile(ui, p, "Add picture or video", false, None, true) {
                            let picked = rfd::FileDialog::new()
                                .add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "webp", "gif"])
                                .pick_file();
                            if let Some(file) = picked {
                                self.set_background(&ctx, file.to_string_lossy().into_owned());
                            }
                        }
                    });
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(8.0);
                    row(ui, p, "Opacity", "How strongly the picture or video shows. Lower is softer.", |ui| {
                        let value = *self.pick("opacity", 50);
                        ui.label(RichText::new(format!("{value}%")).size(13.0).color(p.muted));
                        ui.spacing_mut().slider_width = 105.0;
                        ui.add(egui::Slider::new(self.pick("opacity", 50), 0..=100).show_value(false));
                    });
                });
            }
            3 => group(ui, p, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Aula Control").size(22.0).strong());
                    let version = format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION"));
                    ui.label(RichText::new(version).size(12.0).color(p.muted));
                    ui.add_space(8.0);
                    ui.label(tr("A free, open-source app for AULA keyboards: lighting, battery, screen and per-key colours."));
                    ui.add_space(12.0);
                    let repo = LINKS[1].2;
                    if pill_btn(ui, p, "Star on GitHub", true, true) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(repo));
                    }
                    ui.label(RichText::new(tr("Enjoying the app? A star helps other people find it.")).size(12.0).color(p.muted));
                    ui.add_space(10.0);
                    if pill_btn(ui, p, "Report a problem", true, false) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{repo}/issues")));
                    }
                    if pill_btn(ui, p, "Join Discord", true, false) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(LINKS[0].2));
                    }
                    if pill_btn(ui, p, "Website", true, false) {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(LINKS[2].2));
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("Unofficial and not affiliated with AULA.")).size(12.0).color(p.muted));
                });
            }),
            _ => self.debugging(ui, p),
        }
    }

    fn shot(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        if self.shots[i].is_none() {
            let files: [&[u8]; 3] = [
                include_bytes!("../assets/classic.webp"),
                include_bytes!("../assets/glass.webp"),
                include_bytes!("../assets/arabic.png"),
            ];
            let image = image::load_from_memory(files[i]).ok()?.to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            let name = ["classic", "glass", "arabic"][i];
            self.shots[i] = Some(ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR));
        }
        self.shots[i].clone()
    }

    /// The start, language, style and connected-devices screens (laid out on a 1200 by 800 sheet).
    fn screens(&mut self, ui: &mut egui::Ui, p: Pal, dark: bool) {
        let full = ui.max_rect().expand2(vec2(22.0, 0.0));
        let painter = ui.painter_at(full);
        let s = (full.width() / 1200.0).min(full.height() / 800.0).clamp(0.55, 1.6);
        let o = full.center() - vec2(600.0, 400.0) * s;
        let pt = |x: f32, y: f32| pos2(o.x + x * s, o.y + y * s);
        let rc = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pt(x, y), vec2(w * s, h * s));
        let time = ui.input(|i| i.time) as f32;
        let center = egui::Align2::CENTER_CENTER;
        let ink = p.text;
        let soft = p.muted;
        let tint = if dark { Color32::from_rgb(70, 160, 190) } else { Color32::from_rgb(120, 180, 230) };
        painter.rect_filled(full, 0.0, if dark { Color32::from_rgb(9, 11, 14) } else { p.bg });
        glow(&painter, Rect::from_center_size(pt(600.0, 240.0), vec2(1100.0, 560.0) * s), tint);
        let grid = Stroke::new(1.0, if dark { Color32::from_white_alpha(5) } else { Color32::from_black_alpha(8) });
        let mut x = full.left() - (full.left() - o.x).rem_euclid(52.0 * s);
        while x < full.right() {
            painter.line_segment([pos2(x, full.top()), pos2(x, full.bottom())], grid);
            x += 52.0 * s;
        }
        let mut y = full.top() - (full.top() - o.y).rem_euclid(52.0 * s);
        while y < full.bottom() {
            painter.line_segment([pos2(full.left(), y), pos2(full.right(), y)], grid);
            y += 52.0 * s;
        }
        let blue = Color32::from_rgb(124, 214, 255);
        let mut next = None;
        match self.page {
            7 => {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("support_at"), rc(22.0, 64.0, 95.0, 30.0)));
                if ghost_pill(ui, p, rc(22.0, 64.0, 95.0, 30.0), "Support", false) {
                    let open = self.flag("support", false);
                    *open = !*open;
                }
                let logo = rc(566.0, 247.0, 68.0, 68.0);
                painter.rect_filled(logo, CornerRadius::same((20.0 * s) as u8), Color32::from_rgb(0, 87, 255));
                txt(&painter, logo.center(), center, "A", 38.0 * s, true, Color32::WHITE);
                let mut job = egui::text::LayoutJob::default();
                let font = FontId::new(74.0 * s, FontFamily::Name("bold".into()));
                let word = "AULA CONTROL";
                for (k, ch) in word.chars().enumerate() {
                    let color = if k < 4 {
                        ink
                    } else {
                        let t = k.saturating_sub(5) as f32 / 6.0;
                        Color32::from_rgb(88, 86, 240).lerp_to_gamma(Color32::from_rgb(232, 38, 110), t.max(0.0))
                    };
                    let gap = if k == 0 { 0.0 } else { 6.0 * s };
                    job.append(&ch.to_string(), gap, egui::TextFormat::simple(font.clone(), color));
                }
                let galley = painter.layout_job(job);
                let at = pt(600.0, 376.0) - galley.size() / 2.0;
                painter.galley(at, galley, ink);
                txt(&painter, pt(600.0, 433.0), center, "Lighting, battery and per-key RGB for your keyboard.", 14.5 * s, false, soft);
                let after_start = if *self.flag("onboarded", false) { 6 } else { 8 };
                if rainbow_pill(ui, rc(518.0, 482.0, 164.0, 56.0), "START  \u{2192}", time) {
                    next = Some(after_start);
                }
                txt(&painter, pt(600.0, 565.0), center, "Press Enter or click Start", 12.5 * s, false, soft);
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    next = Some(after_start);
                }
            }
            8 => {
                if ghost_pill(ui, p, rc(22.0, 64.0, 76.0, 30.0), "Back", true) {
                    next = Some(7);
                }
                let g = pt(600.0, 285.0);
                let line = Stroke::new(2.2 * s, blue);
                painter.circle_stroke(g, 19.0 * s, line);
                let ring: Vec<egui::Pos2> = (0..=32)
                    .map(|i| {
                        let a = i as f32 / 32.0 * std::f32::consts::TAU;
                        g + vec2(a.cos() * 8.0 * s, a.sin() * 19.0 * s)
                    })
                    .collect();
                painter.add(egui::Shape::line(ring, line));
                painter.line_segment([g + vec2(-19.0, 0.0) * s, g + vec2(19.0, 0.0) * s], line);
                for dy in [-9.0, 9.0] {
                    painter.line_segment([g + vec2(-16.5, dy) * s, g + vec2(16.5, dy) * s], line);
                }
                txt(&painter, pt(600.0, 342.0), center, "Choose your language", 34.0 * s, true, ink);
                let sub = "Pick the language the app should use. You can change it any time in Settings, App, Language.";
                paragraph(&painter, pt(600.0, 380.0), true, sub, 13.5 * s, 19.0 * s, 320.0 * s, soft);
                let chosen = *self.pick("lang", 0);
                for (k, x) in [240.0, 485.0, 729.0].into_iter().enumerate() {
                    let card = rc(x, 434.0, 231.0, 92.0);
                    let resp = ui.interact(card, ui.id().with(("lang", k)), Sense::click());
                    let on = chosen == k;
                    let r = CornerRadius::same((22.0 * s) as u8);
                    if on {
                        painter.rect_filled(card.translate(vec2(0.0, 6.0 * s)).expand(2.0), r, blue.gamma_multiply(0.14));
                    }
                    let fill = if on || resp.hovered() { Color32::from_rgb(38, 43, 54) } else { Color32::from_rgb(28, 31, 39) };
                    let edge = if on { Stroke::new(2.0, blue) } else { Stroke::new(1.0, p.line2) };
                    painter.rect(card, r, fill, edge, egui::StrokeKind::Inside);
                    if k == 2 {
                        if let Some(t) = self.shot(ui.ctx(), 2) {
                            let img = Rect::from_center_size(card.center(), vec2(66.5, 31.0) * s);
                            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                            painter.image(t.id(), img, uv, Color32::WHITE);
                        }
                    } else {
                        let name = if k == 0 { "English" } else { "\u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439}" };
                        txt(&painter, card.center() + vec2(if on { -8.0 } else { 0.0 }, 0.0) * s, center, name, 22.0 * s, true, Color32::WHITE);
                    }
                    if on {
                        check(&painter, card.right_center() - vec2(27.0, 0.0) * s, 10.0 * s);
                    }
                    if resp.clicked() {
                        *self.pick("lang", 0) = k;
                    }
                }
                if rainbow_pill(ui, rc(521.0, 542.0, 157.0, 46.0), "Continue", time) {
                    next = Some(9);
                }
            }
            9 => {
                if ghost_pill(ui, p, rc(22.0, 64.0, 76.0, 30.0), "Back", true) {
                    next = Some(8);
                }
                txt(&painter, pt(600.0, 113.0), center, "Which UI do you want to use?", 34.0 * s, true, ink);
                txt(&painter, pt(600.0, 151.0), center, "Pick the look you like. You can change it any time in Settings, Theme, UI.", 13.5 * s, false, soft);
                let glass = *self.pick("style", 0) == 1;
                if let Some(t) = self.shot(ui.ctx(), usize::from(glass)) {
                    let area = rc(240.0, 177.0, 720.0, 264.0);
                    let sized = egui::load::SizedTexture::from_handle(&t);
                    let image = egui::Image::from_texture(sized)
                        .uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 264.0 / 480.0)))
                        .fit_to_exact_size(area.size())
                        .corner_radius(CornerRadius::same((22.0 * s) as u8));
                    ui.put(area, image);
                }
                let cards = [
                    (240.0, "Classic", "The original look. Solid cards and soft shadows. Light on the computer and steady everywhere."),
                    (606.0, "Liquid glass", "Controls are see-through glass that blurs the picture behind them, like iOS."),
                ];
                for (k, (x, title, desc)) in cards.into_iter().enumerate() {
                    let card = rc(x, 453.0, 354.0, 84.0);
                    let resp = ui.interact(card, ui.id().with(("style", k)), Sense::click());
                    let on = glass == (k == 1);
                    let r = CornerRadius::same((20.0 * s) as u8);
                    if on {
                        painter.rect_filled(card.translate(vec2(0.0, 6.0 * s)).expand(2.0), r, blue.gamma_multiply(0.14));
                    }
                    let fill = if on || resp.hovered() { Color32::from_rgb(38, 43, 54) } else { Color32::from_rgb(28, 31, 39) };
                    let edge = if on { Stroke::new(2.0, blue) } else { Stroke::new(1.0, p.line2) };
                    painter.rect(card, r, fill, edge, egui::StrokeKind::Inside);
                    let left = card.left() + 16.0 * s;
                    txt(&painter, pos2(left, card.top() + 22.0 * s), egui::Align2::LEFT_CENTER, title, 17.0 * s, true, Color32::WHITE);
                    if k == 0 {
                        let badge = Rect::from_min_size(pos2(left + 74.0 * s, card.top() + 12.0 * s), vec2(54.0, 20.0) * s);
                        let green = Color32::from_rgb(95, 217, 154);
                        painter.rect(badge, CornerRadius::same((10.0 * s) as u8), green.gamma_multiply(0.12), Stroke::new(1.0, green.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                        txt(&painter, badge.center(), center, "Default", 11.0 * s, false, green);
                    }
                    let ink = Color32::from_rgb(150, 156, 172);
                    paragraph(&painter, pos2(left, card.top() + 45.0 * s), false, desc, 13.0 * s, 18.0 * s, 300.0 * s, ink);
                    if on {
                        check(&painter, card.right_top() + vec2(-27.0, 27.0) * s, 10.0 * s);
                    }
                    if resp.clicked() {
                        *self.pick("style", 0) = k;
                    }
                }
                let panel = rc(240.0, 549.0, 720.0, 106.0);
                painter.rect(panel, CornerRadius::same((20.0 * s) as u8), Color32::from_rgb(28, 31, 39).gamma_multiply(0.85), Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
                let rows = [("Blur", "Frosted blur behind the cards and pop-ups.", "blur", true, 569.0), ("Keyboard background", "A panel behind the keyboard picture.", "stagebg", false, 614.0)];
                for (title, hint, key, default, y) in rows {
                    txt(&painter, pt(256.0, y), egui::Align2::LEFT_CENTER, title, 15.0 * s, true, Color32::WHITE);
                    txt(&painter, pt(256.0, y + 20.0), egui::Align2::LEFT_CENTER, hint, 13.0 * s, false, Color32::from_rgb(150, 156, 172));
                    let track = rc(881.0, y - 12.0 + 10.0, 63.0, 28.0);
                    let resp = ui.interact(track, ui.id().with(("opt", key)), Sense::click());
                    let on = *self.flag(key, default);
                    if resp.clicked() {
                        *self.flag(key, default) = !on;
                    }
                    let t = ui.ctx().animate_bool(resp.id, on);
                    let color = Color32::from_rgb(58, 63, 74).lerp_to_gamma(Color32::from_rgb(48, 209, 88), t);
                    painter.rect_filled(track, CornerRadius::same((14.0 * s) as u8), color);
                    let kx = egui::lerp((track.left() + 14.0 * s)..=(track.right() - 14.0 * s), t);
                    painter.circle_filled(pos2(kx, track.center().y), 11.5 * s, Color32::WHITE);
                }
                if rainbow_pill(ui, rc(521.0, 684.0, 157.0, 46.0), "Continue", time) {
                    *self.flag("onboarded", false) = true;
                    next = Some(6);
                }
                txt(&painter, pt(600.0, 748.0), center, "The preview is shown over a background picture, which is optional (Settings, Theme).", 12.0 * s, false, Color32::from_rgb(120, 126, 142));
            }
            _ => {
                let demos = *self.flag("demos", false);
                if ghost_pill(ui, p, rc(22.0, 64.0, 76.0, 30.0), "Back", true) {
                    if demos {
                        *self.flag("demos", false) = false;
                    } else {
                        next = Some(9);
                    }
                }
                let (title, sub) = if demos {
                    ("Demo keyboards", "Simulated keyboards, no hardware needed. Changes stay in the demo. Use the arrows, then click one.")
                } else {
                    ("Connected devices", "No keyboard found yet. Plug in the 2.4G dongle or the USB-C cable, or press Demo keyboards to try the app.")
                };
                txt(&painter, pt(600.0, 79.0), center, title, 28.0 * s, true, ink);
                paragraph(&painter, pt(600.0, 113.0), true, sub, 13.5 * s, 20.0 * s, 440.0 * s, soft);
                if !demos {
                    let c = pt(600.0, 409.0);
                    let dot = Color32::from_rgb(77, 171, 255);
                    painter.circle_stroke(c, 56.0 * s, Stroke::new(1.5, dot.gamma_multiply(0.3)));
                    let t = (time * 0.4).fract();
                    painter.circle_stroke(c, (56.0 + t * 80.0) * s, Stroke::new(1.5, dot.gamma_multiply(0.25 * (1.0 - t))));
                    painter.circle_filled(c, 11.0 * s, dot.gamma_multiply(0.25));
                    painter.circle_filled(c, 6.0 * s, dot);
                    ui.ctx().request_repaint_after(Duration::from_millis(33));
                    if !*self.flag("scanned", false) {
                        *self.flag("scanned", false) = true;
                        self.link.send(link::Command::Scan);
                    }
                    if ghost_pill(ui, p, rc(470.0, 481.0, 113.0, 34.0), "Search again", false) {
                        self.note = "Searching...".to_owned();
                        self.link.send(link::Command::Scan);
                    }
                    let list: Vec<(usize, String, bool)> = self.found.iter().enumerate().map(|(i, f)| (i, f.label.to_owned(), f.supported)).collect();
                    for (n, (i, label, ok)) in list.iter().enumerate() {
                        let text = if *ok { label.clone() } else { format!("{label} (not supported yet)") };
                        if ghost_pill(ui, p, rc(420.0, 540.0 + 46.0 * n as f32, 360.0, 38.0), &text, false) && *ok {
                            self.note = "Connecting...".to_owned();
                            self.link.send(link::Command::Connect(*i));
                        }
                    }
                    if !self.note.is_empty() {
                        let note = self.note.clone();
                        txt(&painter, pt(600.0, 524.0), center, &note, 13.0 * s, false, soft);
                    }
                    if ghost_pill(ui, p, rc(593.0, 481.0, 137.0, 34.0), "Demo keyboards", false) {
                        *self.flag("demos", false) = true;
                    }
                } else {
                    let card = rc(212.0, 235.0, 776.0, 400.0);
                    let resp = ui.interact(card, ui.id().with("democard"), Sense::click());
                    let r = CornerRadius::same((26.0 * s) as u8);
                    painter.rect(card, r, Color32::from_rgb(28, 32, 40).gamma_multiply(0.85), Stroke::new(1.0, p.line2), egui::StrokeKind::Inside);
                    if let Some(t) = self.picture(ui.ctx(), self.board) {
                        let full_size = t.size_vec2();
                        let w = 650.0 * s;
                        let area = Rect::from_center_size(pt(600.0, 409.0), vec2(w, w * full_size.y / full_size.x));
                        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        painter.image(t.id(), area, uv, Color32::WHITE);
                    }
                    let tile = rc(236.0, 574.0, 46.0, 46.0);
                    painter.rect_filled(tile, CornerRadius::same((14.0 * s) as u8), Color32::from_rgb(52, 58, 72));
                    icon(&painter, 2, tile.center(), blue);
                    let (name, sub) = DEMOS[self.board];
                    txt(&painter, pt(292.0, 589.0), egui::Align2::LEFT_CENTER, name, 16.0 * s, true, Color32::WHITE);
                    let mono = FontId::new(12.5 * s, FontFamily::Monospace);
                    painter.text(pt(292.0, 609.0), egui::Align2::LEFT_CENTER, sub, mono, Color32::from_rgb(150, 156, 172));
                    txt(&painter, pt(962.0, 596.0), egui::Align2::RIGHT_CENTER, "Available", 12.5 * s, false, Color32::from_rgb(150, 156, 172));
                    painter.circle_filled(pt(884.0, 596.0), 4.0 * s, Color32::from_rgb(110, 116, 130));
                    if resp.clicked() {
                        self.effect = 0;
                        self.live = None;
                        self.link.send(link::Command::Disconnect);
                        next = Some(0);
                    }
                    let count = BOARDS.len();
                    for (symbol, step, x) in [("\u{2039}", count - 1, 166.0), ("\u{203A}", 1, 1034.0)] {
                        let c = pt(x, 437.0);
                        let area = Rect::from_center_size(c, vec2(48.0, 48.0) * s);
                        let arrow = ui.interact(area, ui.id().with(("arrow", step)), Sense::click());
                        let edge = Stroke::new(1.0, if arrow.hovered() { p.line2 } else { p.line });
                        painter.circle_stroke(c, 24.0 * s, edge);
                        txt(&painter, c, center, symbol, 24.0 * s, false, Color32::WHITE);
                        if arrow.clicked() {
                            self.board = (self.board + step) % count;
                        }
                    }
                    let mut x = 559.0;
                    for i in 0..count {
                        if i == self.board {
                            painter.rect_filled(rc(x, 652.0, 22.0, 7.0), CornerRadius::same((3.5 * s) as u8), Color32::from_rgb(77, 171, 255));
                            x += 32.0;
                        } else {
                            painter.circle_filled(pt(x + 3.5, 655.5), 3.5 * s, Color32::from_rgb(90, 96, 108));
                            x += 15.0;
                        }
                    }
                }
            }
        }
        if self.page <= 7 {
            support_menu(ui.ctx(), p, self.flag("support", false));
        }
        if let Some(page) = next {
            self.page = page;
        }
    }

    fn devices(&mut self, ui: &mut egui::Ui, p: Pal) {
        let time = ui.input(|i| i.time) as f32;
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new(tr("Connected devices")).size(22.0).strong());
            ui.add_space(10.0);
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 320.0), Sense::click());
            let painter = ui.painter_at(rect);
            for k in 0..3 {
                let t = (time * 0.35 + k as f32 / 3.0).fract();
                let ring = Stroke::new(1.5, p.blue.gamma_multiply(0.4 * (1.0 - t)));
                painter.circle_stroke(rect.center(), 70.0 + t * 230.0, ring);
            }
            if let Some(picture) = self.picture(ui.ctx(), self.board) {
                let full = picture.size_vec2();
                let w = (rect.width() - 200.0).clamp(200.0, 640.0);
                let area = Rect::from_center_size(rect.center(), vec2(w, w * full.y / full.x));
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(picture.id(), area, uv, Color32::WHITE);
            }
            if response.clicked() {
                self.page = 0;
            }
            let count = BOARDS.len();
            let arrows = [
                ("\u{2039}", count - 1, rect.left() + 40.0),
                ("\u{203A}", 1, rect.right() - 40.0),
            ];
            for (symbol, step, x) in arrows {
                let at = Rect::from_center_size(pos2(x, rect.center().y), vec2(44.0, 44.0));
                let arrow = egui::Button::new(RichText::new(symbol).size(22.0))
                    .corner_radius(CornerRadius::same(22));
                if ui.put(at, arrow).clicked() {
                    self.board = (self.board + step) % count;
                    self.effect = 0;
                }
            }
            let (dots, dots_response) =
                ui.allocate_exact_size(vec2(count as f32 * 18.0, 14.0), Sense::click());
            for i in 0..count {
                let at = pos2(dots.left() + 9.0 + i as f32 * 18.0, dots.center().y);
                let color = if i == self.board { p.text } else { p.raise };
                ui.painter().circle_filled(at, 4.0, color);
            }
            if let Some(at) = dots_response.interact_pointer_pos() {
                if dots_response.clicked() {
                    self.board = (((at.x - dots.left()) / 18.0) as usize).min(count - 1);
                    self.effect = 0;
                }
            }
            ui.add_space(6.0);
            ui.label(RichText::new(BOARDS[self.board].name).size(16.0).strong());
            ui.label(RichText::new(tr("Demo keyboard")).color(p.muted));
            ui.add_space(10.0);
            let _ = ui.button(tr("Search again"));
            ui.add_space(6.0);
            if ui.button(tr("Demo keyboards")).clicked() {
                let shown = self.flag("demos", false);
                *shown = !*shown;
            }
            if *self.flag("demos", false) {
                ui.horizontal_wrapped(|ui| {
                    for (i, b) in BOARDS.iter().enumerate() {
                        if ui.selectable_value(&mut self.board, i, b.name).clicked() {
                            self.effect = 0;
                            self.page = 0;
                        }
                    }
                });
            }
        });
    }

    fn debugging(&mut self, ui: &mut egui::Ui, p: Pal) {
        section(ui, p, "Diagnostics", |ui| {
            let hint = "One file with everything a developer needs: the compatibility report, the connection log and the whole traffic recording. Nothing personal: keyboard reports only, never what you type.";
            row(ui, p, "All logs", hint, |ui| {
                let _ = ui.button(tr("Save all logs"));
            });
            let hint = "Try a keyboard that speaks the F75 protocol but has other USB ids: add its ids to a small list. Nothing is written to it before you change a setting.";
            row(ui, p, "Add another keyboard", hint, |ui| {
                let _ = ui.button(tr("Open custom devices file"));
            });
        });
        section(ui, p, "Traffic recorder", |ui| {
            let hint = "Every report between a program and the keyboard, both ways, on the 2.4G dongle and on the USB-C cable. It keeps going while this window is in the background or in the tray.";
            row(ui, p, "Record keyboard traffic", hint, |ui| {
                switch(ui, p, self.flag("cap", false));
            });
            ui.horizontal(|ui| {
                let _ = ui.button(tr("Open folder"));
                let _ = ui.button(tr("Delete old captures"));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(tr("Show the last lines"));
                let _ = ui.button(tr("Refresh"));
            });
            ui.add_space(8.0);
            let note = "Save all logs (Diagnostics, above) puts this whole recording into the one file to send to the developer. It holds keyboard reports only, never what you type.";
            ui.label(RichText::new(note).size(12.0).color(p.muted));
        });
        section(ui, p, "Detected interfaces", |ui| {
            row(ui, p, "", "The AULA interfaces the app can see.", |ui| {
                let _ = ui.button(tr("Refresh"));
            });
            ui.label(RichText::new(tr("Demo mode is on, so real USB devices are ignored.")).size(12.5).color(p.muted));
            let note = "If something does not respond, close other programs that use the keyboard. Only one program can use it at a time.";
            ui.label(RichText::new(note).size(12.0).color(p.muted));
        });
        section(ui, p, "F75 Max screen", |ui| {
            let hint = "Which USB interfaces the screen can be reached through, on the cable and on the 2.4G dongle. It only reads what the keyboard already publishes and sends nothing.";
            row(ui, p, "", hint, |ui| {
                let _ = ui.button(tr("Check the screen"));
            });
        });
        section(ui, p, "Connection help", |ui| {
            let help = [
                ("2.4G dongle", "Battery, effects, colours and per-key lighting. The most tested option."),
                ("USB-C cable", "Tried automatically. Some units use a cable protocol this app cannot speak. If it stays silent, use the dongle."),
                ("Bluetooth", "Battery only, and only if Windows reports it. Windows does not allow lighting commands over Bluetooth."),
            ];
            for (title, text) in help {
                ui.label(RichText::new(tr(title)).strong());
                ui.label(RichText::new(tr(text)).size(12.0).color(p.muted));
                ui.add_space(6.0);
            }
        });
    }

    fn page(&mut self, ui: &mut egui::Ui, p: Pal, board: &Board) {
        match self.page {
            0 => self.lighting(ui, p, board),
            1 => self.perkey(ui, p),
            2 => self.keys_page(ui, p),
            4 => self.settings(ui, p),
            5 => self.battery(ui, p),
            _ => card(ui, p, "Not built yet", |ui| {
                ui.label(tr("This page is not built yet."));
            }),
        }
    }
}

impl App {
    /// The floating "Unsaved changes" bar, on every page of a keyboard.
    fn apply_bar(&mut self, ctx: &egui::Context, p: Pal, dark: bool) {
        if self.page >= 6 {
            self.bar.reset();
            return;
        }
        let edit = self.pending_edit();
        let busy = self.live.as_ref().is_some_and(|l| l.busy);
        match self.bar.show(ctx, p, dark, edit.as_ref(), busy) {
            applybar::Press::Apply => {
                if let Some(edit) = edit {
                    self.send_edit(edit);
                }
            }
            applybar::Press::Revert => {
                self.palette_edit = None;
                self.sync_from_view();
            }
            applybar::Press::Nothing => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let dark = match self.theme {
            0 => true,
            1 => false,
            _ => ui.ctx().system_theme() != Some(egui::Theme::Light),
        };
        let mut p = pal(dark);
        p.accent = self.glow;
        i18n::set_lang(self.picks.get("lang").copied().unwrap_or(0));
        self.poll_link();
        resize_edges(ui.ctx());
        if self.applied != Some(dark) {
            ui.ctx().set_visuals(visuals(p, dark));
            self.applied = Some(dark);
        }
        let screen = ui.ctx().content_rect();
        let back = ui.ctx().layer_painter(egui::LayerId::background());
        back.rect_filled(screen, 0.0, p.bg);
        let mut cover = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let opacity = (self.picks.get("opacity").copied().unwrap_or(50).min(100) as f32 * 2.55) as u8;
        if let Some((tex, size)) = &self.bg {
            let image_aspect = size[0] / size[1];
            let window_aspect = screen.width() / screen.height();
            cover = if window_aspect > image_aspect {
                let h = image_aspect / window_aspect;
                Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
            } else {
                let w = window_aspect / image_aspect;
                Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
            };
            back.image(tex.id(), screen, cover, Color32::from_white_alpha(opacity));
        }
        let setting = |key: &str, default: usize| self.picks.get(key).copied().unwrap_or(default) as f32;
        let glass_state = glass::Glass {
            tex: self.bg_blur.as_ref().map(|t| t.id()),
            window: screen,
            uv: cover,
            transparency: setting("glass_t", 40) / 100.0,
            edge: setting("glass_e", 14),
            refraction: setting("glass_r", 60),
            rim: setting("glass_rim", 0),
            dark,
        };
        let liquid = setting("style", 0) as usize == 1;
        glass::set(liquid.then_some(glass_state));
        let classic_blur = !liquid && self.flags.get("blur").copied().unwrap_or(true);
        frost::set(classic_blur.then(|| frost::Page {
            picture: self.bg.as_ref().and(self.bg_frost.as_ref()).map(|t| t.id()),
            window: screen,
            uv: cover,
            opacity,
            color: p.bg,
        }));
        let frame = egui::Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::symmetric(22, 0));
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if self.page >= 6 {
                self.screens(ui, p, dark);
                return;
            }
            let max = BOARDS[self.board].name.ends_with("Max");
            if self.page == 3 && !max {
                self.page = 0;
            }
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            self.header(ui, p, max, maximized);
            support_menu(ui.ctx(), p, self.flag("support", false));
            let board = &BOARDS[self.board];
            let height = (ui.max_rect().height() * 0.34).clamp(204.0, 340.0);
            let (_, stage) = ui.allocate_space(vec2(ui.available_width(), height));
            self.stage(ui, p, board, stage);
            ui.add_space(14.0);
            if !self.note.is_empty() {
                ui.label(RichText::new(self.note.clone()).size(12.5).color(p.muted));
            }
            ui.add_space(4.0);
            let scrolled = egui::ScrollArea::vertical().show(ui, |ui| {
                let at = self.page;
                turn(ui, "page", at, |ui| self.page(ui, p, board));
                if self.bar.is_up() {
                    ui.add_space(applybar::CLEARANCE);
                }
            });
            self.bar.behind = (self.page * 16 + self.setpage, scrolled.state.offset().y.round() as i32);
        });
        self.apply_bar(ui.ctx(), p, dark);
        let snap = self.snapshot();
        if snap != self.saved {
            let _ = settings::save(&snap);
            self.saved = snap;
        }
    }
}

/// Windows' own frame and shadow for the frameless window: DWM draws them once the frame
/// reaches 1 px into the window.
#[cfg(windows)]
fn extend_window_frame(hwnd: isize) {
    /// The Win32 `MARGINS` struct.
    #[repr(C)]
    struct Margins {
        left: i32,
        right: i32,
        top: i32,
        bottom: i32,
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }
    let margins = Margins { left: 1, right: 1, top: 1, bottom: 1 };
    // SAFETY: `hwnd` is our own open window, and `margins` outlives the call.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
}

fn main() -> eframe::Result {
    let title = format!("Aula Control Rust {VERSION} (beta)");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            // The same icon as the current app, for the taskbar and Alt+Tab.
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../../../assets/icon.png")).expect("assets/icon.png is a PNG"))
            .with_decorations(false)
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([980.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Aula Control Rust",
        options,
        Box::new(|cc| {
            // Our frameless window gets winit's "undecorated shadow", which moves the drawing
            // area down 1 px. Windows then stretches every frame to fit and all of it blurs.
            // Turning it off also loses the frame and round corners, so ask Windows for those
            // directly: neither call moves the drawing area.
            #[cfg(windows)]
            if let Some(window) = cc.winit_window() {
                use winit::platform::windows::{CornerPreference, WindowExtWindows};
                use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                window.set_undecorated_shadow(false);
                window.set_corner_preference(CornerPreference::Round);
                if let Ok(handle) = window.window_handle()
                    && let RawWindowHandle::Win32(win32) = handle.as_raw()
                {
                    extend_window_frame(win32.hwnd.get());
                }
            }
            Ok(Box::new(App::new(&cc.egui_ctx)))
        }),
    )
}
