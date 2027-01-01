//! The main app's lit keyboard (src/js/preview.js): the same effect maths and the same layers of light.
use crate::boards::Board;
use eframe::egui::{
    self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2,
};
use std::f32::consts::TAU;

type Rgb = [f32; 3];
pub const CYCLE: [[u8; 3]; 7] = [
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [255, 255, 0],
    [255, 0, 255],
    [0, 255, 255],
    [255, 255, 255],
];

fn frac(v: f32) -> f32 {
    v - v.floor()
}
fn hash(n: f32) -> f32 {
    let v = (n as f64 * 127.1 + 311.7).sin() * 43758.5453;
    (v - v.floor()) as f32
}
fn scale(c: Rgb, f: f32) -> Rgb {
    [c[0] * f, c[1] * f, c[2] * f]
}
fn peak(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2])
}

fn hsv(h: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(1.0) * 6.0;
    let (f, i) = (frac(h), h as usize % 6);
    let (q, t) = (v * (1.0 - f), v * f);
    scale(
        [
            [v, t, 0.0],
            [q, v, 0.0],
            [0.0, v, t],
            [0.0, q, v],
            [t, 0.0, v],
            [v, 0.0, q],
        ][i],
        255.0,
    )
}

/// The colour of every key at time `t`. `base` is None for multicolour; `pressed` is 0..1 per key.
pub fn frame(
    board: &Board,
    mode: u8,
    t: f32,
    speed: u8,
    base: Option<Rgb>,
    palette: &[[u8; 3]; 7],
    pressed: &[f32],
) -> Vec<Rgb> {
    // Back from picture fractions to key units.
    let min = |i: usize| board.keys.iter().map(|k| k.rect[i]).fold(1.0f32, f32::min);
    let (x0, y0, ux, uy) = (min(0), min(1), min(2), min(3));
    let keys: Vec<(f32, f32, f32)> = board
        .keys
        .iter()
        .map(|k| ((k.rect[0] - x0) / ux, (k.rect[1] - y0) / uy, k.rect[2] / ux))
        .collect();
    let width = keys.iter().map(|k| k.0 + k.2).fold(1.0, f32::max);
    let height = keys.iter().map(|k| k.1 + 1.0).fold(1.0, f32::max);
    // The snake's path: row by row, every other row backwards.
    let mut rows: Vec<i32> = keys.iter().map(|k| (k.1 * 10.0).round() as i32).collect();
    let row_of = rows.clone();
    rows.sort();
    rows.dedup();
    let mut path: Vec<usize> = (0..keys.len()).collect();
    path.sort_by_key(|&i| {
        let r = rows.binary_search(&row_of[i]).unwrap_or(0);
        let x = (keys[i].0 * 100.0) as i32;
        (r, if r % 2 == 1 { -x } else { x })
    });
    let mut cycle: Vec<Rgb> = palette
        .iter()
        .filter(|c| c.iter().any(|&v| v >= 3))
        .map(|c| c.map(f32::from))
        .collect();
    if cycle.is_empty() {
        cycle = CYCLE.iter().map(|c| c.map(f32::from)).collect();
    }
    let sp = 0.35 + f32::from(speed) * 0.45;

    keys.iter()
        .enumerate()
        .map(|(i, &(x, y, w))| {
            let (nx, ny) = ((x + w / 2.0) / width, (y + 0.5) / height);
            let h = hash(i as f32 + 1.0);
            let tint =
                |hue: f32, f: f32| base.map_or_else(|| scale(hsv(hue, 1.0), f), |b| scale(b, f));
            let (cx, cy) = (nx - 0.5, ny - 0.5);
            let angle = cy.atan2(cx * 2.2) / TAU;
            let dist = (cx * 2.2).hypot(cy);
            match mode {
                1 => tint(nx * 0.9, 1.0),
                2 => {
                    let ph = t / (std::f32::consts::PI / sp);
                    let f = 0.5 - 0.5 * (TAU * frac(ph)).cos();
                    scale(
                        base.unwrap_or(cycle[ph as usize % cycle.len()]),
                        0.03 + 0.97 * f,
                    )
                }
                3 => {
                    let pos = t / (2.2 / sp);
                    let (n, f) = (pos as usize, frac(pos));
                    let (a, b) = (cycle[n % cycle.len()], cycle[(n + 1) % cycle.len()]);
                    let m = ((f - 0.9) / 0.1).clamp(0.0, 1.0);
                    let m = m * m * (3.0 - 2.0 * m);
                    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * m)
                }
                4 => tint(h, (1.0 - (t * sp * 0.9 + h * 5.0) % 5.0 * 1.6).max(0.0)),
                5 => {
                    let col = (nx * 16.0).floor();
                    let dy =
                        frac(t * sp * 0.35 * (0.6 + hash(col + 3.0)) + hash(col + 9.0) * 3.0) - ny;
                    let f = if (0.0..0.45).contains(&dy) {
                        1.0 - dy / 0.45
                    } else {
                        0.0
                    };
                    tint(hash(col), f * f)
                }
                6 => {
                    let a = angle + t * 0.1 * sp;
                    base.map_or_else(
                        || hsv(a, 1.0),
                        |b| scale(b, 0.2 + 0.8 * (0.5 + 0.5 * (a * TAU * 2.0).sin())),
                    )
                }
                7 => {
                    let mut f = 0.0f32;
                    for j in 0..3 {
                        let p = t / (3.2 / sp) + j as f32 * 0.37;
                        let (n, r) = (p.floor(), frac(p) * 1.4);
                        let rx = (hash(n * 3.0 + j as f32) - 0.5) * 1.6;
                        let ry = (hash(n * 5.0 + j as f32) - 0.5) * 0.8;
                        let d = ((cx - rx * 0.5) * 2.2).hypot(cy - ry * 0.5);
                        f = f.max((-(d - r).powi(2) / 0.015).exp() * (1.0 - r / 1.4));
                    }
                    tint(nx, f)
                }
                8 => tint(
                    h,
                    (0.04 + (t * sp * 1.3 + h * 40.0).sin().max(0.0).powi(6)).min(1.0),
                ),
                10 => {
                    let n = keys.len();
                    let head = (t * sp * 14.0) as usize % n;
                    let behind = (head + n - path.iter().position(|&p| p == i).unwrap_or(0)) % n;
                    tint(behind as f32 / 12.0, (1.0 - behind as f32 / 10.0).max(0.0))
                }
                11 => {
                    let v = 0.5
                        + 0.5 * (nx * 7.0 - t * sp * 2.0 + (ny * 3.0 + t * sp).sin() * 1.4).sin();
                    base.map_or_else(
                        || hsv(nx * 1.1 - t * 0.15 * sp + v * 0.2, 0.35 + 0.65 * v),
                        |b| scale(b, 0.15 + 0.85 * v),
                    )
                }
                12 => tint(h, 0.06 + 0.94 * pressed.get(i).copied().unwrap_or(0.0)),
                13 => {
                    let f = 0.5 + 0.5 * (nx * 8.0 - t * sp * 3.0 + ny * 2.0).sin();
                    base.map_or_else(
                        || hsv(nx * 0.6 + t * 0.05, 0.2 + 0.8 * f),
                        |b| scale(b, 0.1 + 0.9 * f),
                    )
                }
                15 => hsv(
                    angle + t * 0.1 * sp,
                    0.25 + 0.75 * (0.5 + 0.5 * ((angle * 3.0 + t * 0.25 * sp) * TAU).sin()),
                ),
                16 => hsv(ny * 0.7 - t * 0.2 * sp + nx * 0.1, 1.0),
                17 => hsv(
                    dist * 1.1 - t * 0.18 * sp,
                    0.6 + 0.4 * (dist * 10.0 - t * sp * 3.0).sin(),
                ),
                _ => [0.0; 3],
            }
        })
        .collect()
}

/// Added light (the canvas's "lighter"): `c` at strength `a`.
fn add(c: Rgb, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    Color32::from_rgb_additive((c[0] * a) as u8, (c[1] * a) as u8, (c[2] * a) as u8)
}

/// An elliptical gradient through `stops` of (radius 0..1, colour); the first stop is the centre.
fn radial(painter: &Painter, c: Pos2, rx: f32, ry: f32, stops: &[(f32, Color32)]) {
    const N: u32 = 24;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(c, stops[0].1);
    for (ring, &(r, color)) in stops.iter().skip(1).enumerate() {
        for i in 0..N {
            let a = i as f32 / N as f32 * TAU;
            mesh.colored_vertex(c + vec2(a.cos() * rx * r, a.sin() * ry * r), color);
        }
        let (now, before) = (1 + ring as u32 * N, (ring as u32).saturating_sub(1) * N + 1);
        for i in 0..N {
            let j = (i + 1) % N;
            if ring == 0 {
                mesh.add_triangle(0, now + i, now + j);
            } else {
                mesh.add_triangle(before + i, now + i, now + j);
                mesh.add_triangle(before + i, now + j, before + j);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn hue_of(c: Rgb) -> Rgb {
    scale(c, 255.0 / peak(c).max(1.0))
}

/// The average colour, as a full-strength hue, and its luminance 0..1.
pub fn mean(colors: &[Rgb]) -> (Rgb, f32) {
    let n = colors.len().max(1) as f32;
    let m: Rgb = std::array::from_fn(|i| colors.iter().map(|c| c[i]).sum::<f32>() / n);
    (hue_of(m), (m[0] + m[1] + m[2]) / 765.0)
}

/// The pool of light under the case. Draw it before the picture of the board.
pub fn underglow(painter: &Painter, rect: Rect, colors: &[Rgb]) {
    let (h, lum) = mean(colors);
    if lum > 0.02 {
        let a = ((0.14 + lum * 1.2).min(0.55) * 255.0) as u8;
        let hot = Color32::from_rgba_unmultiplied(h[0] as u8, h[1] as u8, h[2] as u8, a);
        let rx = rect.width() * 0.56;
        radial(
            painter,
            pos2(rect.center().x, rect.top() + rect.height() * 0.84),
            rx,
            rx * 0.3,
            &[(0.0, hot), (1.0, Color32::TRANSPARENT)],
        );
    }
}

/// Light between the keys, then the caps back on top of it, then the glow under the front of each cap.
pub fn light(
    painter: &Painter,
    picture: egui::TextureId,
    rect: Rect,
    board: &Board,
    colors: &[Rgb],
) {
    let cell = |r: [f32; 4]| {
        Rect::from_min_size(
            rect.min + vec2(r[0] * rect.width(), r[1] * rect.height()),
            vec2(r[2] * rect.width(), r[3] * rect.height()),
        )
    };
    let u = board.keys.iter().map(|k| k.rect[2]).fold(1.0f32, f32::min) * rect.width();
    for (key, &c) in board.keys.iter().zip(colors) {
        let bright = peak(c) / 255.0;
        if bright < 0.02 {
            continue;
        }
        let (at, hc, s) = (cell(key.rect), hue_of(c), (bright * 1.15).min(1.0));
        let rad = u * (0.55 + at.width() / u * 0.42);
        radial(
            painter,
            at.center(),
            rad,
            rad,
            &[(0.0, add(hc, 0.2 * s)), (1.0, Color32::TRANSPARENT)],
        );
        let slot = at.shrink(u * 0.02);
        for (width, a) in [
            (0.16, (0.035 * s).min(0.05)),
            (0.06, (0.05 + 0.22 * s).min(0.28)),
        ] {
            painter.rect_stroke(
                slot,
                u * 0.14,
                Stroke::new(u * width, add(hc, a)),
                StrokeKind::Middle,
            );
        }
    }
    for (key, &c) in board.keys.iter().zip(colors) {
        let cap = cell(key.rect).shrink(u * 0.05);
        let uv = |p: Pos2| {
            pos2(
                (p.x - rect.left()) / rect.width(),
                (p.y - rect.top()) / rect.height(),
            )
        };
        let shape = egui::epaint::RectShape::filled(
            cap,
            CornerRadius::same((u * 0.1) as u8),
            Color32::WHITE,
        );
        painter.add(shape.with_texture(picture, Rect::from_min_max(uv(cap.min), uv(cap.max))));
        let bright = peak(c) / 255.0;
        if bright > 0.02 {
            let (hc, edge) = (hue_of(c), (0.2 + 0.8 * (bright * 1.3).min(1.0)).min(1.0));
            let at = pos2(cap.center().x, cap.bottom() - u * 0.04);
            let stops = [
                (0.0, add(hc, 0.42 * edge)),
                (0.55, add(hc, 0.15 * edge)),
                (1.0, Color32::TRANSPARENT),
            ];
            radial(painter, at, cap.width() * 0.5, u * 0.17, &stops);
        }
    }
}
