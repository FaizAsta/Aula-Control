//! The legends printed on the caps, placed and sized as the web app draws them (src/js/preview.js, boardart.js).

use crate::boards::Board;
use eframe::egui::{
    self, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2,
};

fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("legend".into()))
}

fn is_arrow(label: &str) -> bool {
    matches!(label, "←" | "↑" | "→" | "↓")
}

fn is_letter(label: &str) -> bool {
    label.len() == 1 && label.chars().all(|c| c.is_ascii_alphabetic())
}

/// The one size all words share on a board: a quarter of a key, less if the longest would not fit.
pub fn word_size(painter: &Painter, board: &Board, picture: Rect) -> f32 {
    let mut best = f32::MAX;
    for key in board.keys.iter() {
        if key.label.is_empty()
            || key.label.contains(' ')
            || is_arrow(key.label)
            || is_letter(key.label)
        {
            continue;
        }
        // The room the picture beside the word takes, in font sizes.
        let extra = match key.label {
            "Shift" => 1.45,
            "Enter" => 2.1,
            "Backspace" => 1.85,
            _ => 0.0,
        };
        let u = key.rect[3] * picture.height();
        let width = painter
            .layout_no_wrap(key.label.to_owned(), font(100.0), Color32::WHITE)
            .size()
            .x
            / 100.0;
        best = best
            .min(u * 0.24)
            .min((key.rect[2] * picture.width() - u * 0.41) / (width + extra));
    }
    best.max(7.0)
}

/// A line with a solid head, from `tail` to `tip`.
fn arrow(painter: &Painter, tail: Pos2, tip: Pos2, width: f32, head: f32, half: f32, ink: Color32) {
    let dir = (tip - tail).normalized();
    let side = vec2(-dir.y, dir.x) * half;
    let back = tip - dir * head;
    painter.line_segment([tail, tip - dir * (head * 0.5)], Stroke::new(width, ink));
    painter.add(Shape::convex_polygon(
        vec![tip, back + side, back - side],
        ink,
        Stroke::NONE,
    ));
}

/// Draws one key's legend. `at` is the key's whole slot, `key_x` its left as a share of the picture.
pub fn draw(painter: &Painter, at: Rect, key_x: f32, label: &str, ink: Color32, word: f32) {
    let u = at.height();
    // The top face of the cap inside its slot.
    let face = Rect::from_min_size(
        at.min + vec2(u * 0.125, u * 0.095),
        vec2(at.width() - u * 0.25, u * 0.566),
    );
    let lx = face.left() + u * 0.08;
    let row = |f: f32| face.top() + face.height() * f;
    let put = |x: f32, y: f32, text: &str, size: f32| {
        painter.text(pos2(x, y), Align2::LEFT_CENTER, text, font(size), ink);
    };

    if label.is_empty() {
        return;
    }
    if is_arrow(label) {
        let h = u * 0.4;
        let dir: Vec2 = match label {
            "←" => vec2(-1.0, 0.0),
            "→" => vec2(1.0, 0.0),
            "↑" => vec2(0.0, -1.0),
            _ => vec2(0.0, 1.0),
        };
        let reach = dir * (h * 0.525);
        arrow(
            painter,
            face.center() - reach,
            face.center() + reach,
            (h * 0.11).max(1.4),
            h * 0.36,
            h * 0.21,
            ink,
        );
    } else if let Some((lo, hi)) = label.split_once(' ') {
        // Digits and punctuation: the shifted symbol above, the key below.
        let tilde = hi == "~";
        let raise = if hi == "_" { u * 0.06 } else { 0.0 };
        put(
            lx,
            row(if tilde { 0.26 } else { 0.2 }) - raise,
            hi,
            (u * if tilde { 0.42 } else { 0.27 }).max(8.0),
        );
        let drop = if lo == "`" || lo == "'" {
            u * 0.07
        } else {
            0.0
        };
        put(lx, row(0.78) + drop, lo, (u * 0.31).max(8.5));
    } else if is_letter(label) {
        put(face.left() + face.width() * 0.2, row(0.46), label, u * 0.4);
    } else {
        let (h, y) = (word, row(0.5));
        let lw = (h * 0.13).max(1.2);
        let line = Stroke::new(lw, ink);
        let mut x = lx;
        match label {
            "Tab" => {
                // Two arrows against a bar, above and below the word.
                let (width, inset) = (h * 1.5, lw * 1.3);
                for (ty, left) in [(row(0.14), true), (row(0.86), false)] {
                    let bar = if left {
                        lx + lw / 2.0
                    } else {
                        lx + width - lw / 2.0
                    };
                    painter
                        .line_segment([pos2(bar, ty - h * 0.42), pos2(bar, ty + h * 0.42)], line);
                    let (a, b) = if left {
                        (lx + width, lx + inset)
                    } else {
                        (lx, lx + width - inset)
                    };
                    arrow(
                        painter,
                        pos2(a, ty),
                        pos2(b, ty),
                        lw,
                        h * 0.55,
                        h * 0.36,
                        ink,
                    );
                }
            }
            "Shift" => {
                let (width, height) = (h * 1.05, h * 1.15);
                let shape = [
                    (0.5, 0.0),
                    (1.0, 0.5),
                    (0.72, 0.5),
                    (0.72, 1.0),
                    (0.28, 1.0),
                    (0.28, 0.5),
                    (0.0, 0.5),
                ];
                let points = shape
                    .iter()
                    .map(|&(px, py)| pos2(lx + px * width, y - height / 2.0 + py * height))
                    .collect();
                painter.add(Shape::closed_line(
                    points,
                    Stroke::new((h * 0.12).max(1.2), ink),
                ));
                x += width + h * 0.4;
            }
            "Enter" => {
                let (width, base) = (h * 1.7, y + h * 0.12);
                painter.line_segment(
                    [pos2(lx + width, y - h * 0.5), pos2(lx + width, base)],
                    line,
                );
                arrow(
                    painter,
                    pos2(lx + width, base),
                    pos2(lx, base),
                    lw,
                    h * 0.5,
                    h * 0.3,
                    ink,
                );
                x += width + h * 0.4;
            }
            "Backspace" => {
                arrow(
                    painter,
                    pos2(lx + h * 1.5, y),
                    pos2(lx, y),
                    lw,
                    h * 0.55,
                    h * 0.36,
                    ink,
                );
                x += h * 1.5 + h * 0.35;
            }
            _ => {}
        }
        // Slanted on the real caps: these, and the left Ctrl but not the right one.
        let italics = matches!(label, "CapsLock" | "Shift" | "Tab" | "Win" | "Alt")
            || (label == "Ctrl" && key_x < 0.4);
        let mut job = egui::text::LayoutJob::default();
        job.append(
            label,
            0.0,
            egui::TextFormat {
                font_id: font(word),
                color: ink,
                italics,
                ..Default::default()
            },
        );
        let galley = painter.layout_job(job);
        painter.galley(pos2(x, y - galley.size().y / 2.0), galley, ink);
    }
}
