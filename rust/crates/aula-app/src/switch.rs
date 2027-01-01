//! The current app's on/off switch: `js/lg-switch.js`, with its shader run on the CPU.
//! 64x28 track, 40x24 knob that swells into a glass lens while held; tap or drag.

use eframe::egui::{self, Color32, Rect, Sense, Vec2, pos2, vec2};

/// Room around the track for the swollen knob and its shadow.
const CANVAS: Vec2 = vec2(104.0, 52.0);

pub fn show(ui: &mut egui::Ui, on: &mut bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(64.0, 28.0), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (ctx, id) = (ui.ctx().clone(), resp.id);
    let down = resp.is_pointer_button_down_on();
    // (knob position, distance dragged) while the pointer is down
    let mut drag = ctx.data(|d| d.get_temp::<(f32, f32)>(id));
    if down {
        let dx = ctx.input(|i| i.pointer.delta().x);
        let (pos, far) = drag.unwrap_or((f32::from(u8::from(*on)), 0.0));
        drag = Some(((pos + dx / 20.0).clamp(0.0, 1.0), far + dx.abs()));
        ctx.data_mut(|d| d.insert_temp(id, drag.unwrap()));
    } else if let Some((pos, far)) = drag.take() {
        ctx.data_mut(|d| d.remove::<(f32, f32)>(id));
        if far > 3.0 {
            *on = pos >= 0.5;
        } else if resp.contains_pointer() {
            *on = !*on;
        }
    } else if resp.clicked() {
        *on = !*on; // keyboard, or press and release within one frame
    }

    let rest = f32::from(u8::from(*on));
    let goal = drag.filter(|d| d.1 > 3.0).map_or(rest, |d| d.0);
    // spring(ctx, id, from, to, sqrt(stiffness), damping), values from lg-switch.js
    let s = |name: &str, from: f32, to: f32, w: f32, z: f32| {
        crate::spring(&ctx, id.with(name), from, to, w, z)
    };
    let (x, speed) = s("x", goal, goal, 31.6, 1.0);
    let held = down || (x - goal).abs() > 0.025;
    let big = if held { 1.5 } else { 1.0 };
    let p = s("p", 0.0, f32::from(u8::from(held)), 31.6, 1.0)
        .0
        .clamp(0.0, 1.0);
    let sx = s("sx", 1.0, big, 15.8, 0.6).0;
    let sy = s("sy", 1.0, big, 15.8, 0.7).0;
    let v = s("v", 0.0, speed, 17.3, 0.5).0 / 50.0;
    let scale = vec2(
        sx / (1.0 - (v * 0.75).clamp(-0.2, 0.2)),
        sy * (1.0 - (v * 0.25).clamp(-0.2, 0.2)),
    );

    let (off, lit) = if ui.visuals().dark_mode {
        ([120.0, 120.0, 128.0, 0.36], [48.0, 209.0, 88.0, 1.0])
    } else {
        ([120.0, 120.0, 120.0, 0.2], [52.0, 199.0, 89.0, 1.0])
    };
    let f = x.clamp(0.0, 1.0);
    let c: [f32; 4] = std::array::from_fn(|i| off[i] + (lit[i] - off[i]) * f);
    let track = [
        c[0] / 255.0 * c[3],
        c[1] / 255.0 * c[3],
        c[2] / 255.0 * c[3],
        c[3],
    ];

    let dpr = ctx.pixels_per_point().min(3.0);
    let knob = (20.0 * x - 10.0) * dpr;
    let key = [
        x,
        p,
        scale.x,
        scale.y,
        track[0],
        track[1],
        track[2],
        track[3],
        dpr,
    ];
    let art = Knob {
        dpr,
        x: knob,
        p,
        scale,
        // Liquid glass uses the Classic switch too: solid white knob at rest.
        glass: false,
        reach: 0.75,
        bend: (5.0, 10.0),
    };
    let (outer, fill) = (vec2(32.0, 14.0) * dpr, track);
    draw(ui, id, rect.center(), CANVAS, &key, || {
        paint(&art, CANVAS, |t, k, soft| {
            let a = 1.0 - smooth(-soft, soft, sd(t, outer, 14.0 * dpr) * k);
            fill.map(|c| c * a)
        })
    });
}

/// The Liquid glass slider (`js/lg-slider.js`): a 6 px bar and a 40x24 glass thumb.
/// `goal` is where the thumb is headed, 0 to 1; the caller handles the pointer.
pub fn slider(ui: &mut egui::Ui, id: egui::Id, rect: Rect, goal: f32, down: bool) {
    let ctx = ui.ctx().clone();
    let s = |name: &str, from: f32, to: f32, w: f32, z: f32| {
        crate::spring(&ctx, id.with(name), from, to, w, z)
    };
    let (width, span) = (rect.width(), (rect.width() - 40.0).max(0.0));
    let (x, speed) = s("x", goal, goal, 31.6, 1.0);
    let held = down || (x - goal).abs() * span > 1.5;
    let big = if held { 1.5 } else { 1.0 };
    let p = s("p", 0.0, f32::from(u8::from(held)), 31.6, 1.0)
        .0
        .clamp(0.0, 1.0);
    let sx = s("sx", 1.0, big, 15.8, 0.6).0;
    let sy = s("sy", 1.0, big, 15.8, 0.7).0;
    let v = s("v", 0.0, speed * span, 17.3, 0.5).0.abs() / 1500.0;
    let scale = vec2(
        sx / (1.0 - (v * 0.75).min(0.2)),
        sy * (1.0 - (v * 0.25).min(0.2)),
    );

    let x = x.clamp(0.0, 1.0);
    let off = if ui.visuals().dark_mode {
        [120.0, 120.0, 128.0, 0.36]
    } else {
        [120.0, 120.0, 120.0, 0.2]
    };
    let off = [
        off[0] / 255.0 * off[3],
        off[1] / 255.0 * off[3],
        off[2] / 255.0 * off[3],
        off[3],
    ];
    let on = [59.0 / 255.0, 133.0 / 255.0, 247.0 / 255.0, 1.0];
    let dpr = ctx.pixels_per_point().min(3.0);
    let size = vec2(width + 48.0, 64.0);
    let (half, hh) = (width / 2.0 * dpr, 3.0 * dpr);
    let art = Knob {
        dpr,
        x: (-width / 2.0 + 20.0 + span * x) * dpr,
        p,
        scale,
        glass: true,
        reach: 1.0,
        bend: (10.0, 14.0),
    };
    let end = (-width / 2.0 + width * x) * dpr;
    let key = [x, p, scale.x, scale.y, width, off[3], dpr];
    draw(ui, id, rect.center(), size, &key, || {
        paint(&art, size, |t, k, soft| {
            let cover = |d: f32| 1.0 - smooth(-soft, soft, d * k);
            let len = (end + half).max(0.0);
            let fr = hh.min(0.5 * len);
            let track = cover(sd(t, vec2(half, hh), hh));
            let done = cover(sd(
                t - vec2(0.5 * (end - half), 0.0),
                vec2(0.5 * len, fr),
                fr,
            )) * smooth(0.0, 1.5 * dpr, len);
            std::array::from_fn(|i| on[i] * done + off[i] * track * (1.0 - done))
        })
    });
}

/// Shows the picture, making it again only when `key` changed.
fn draw(
    ui: &egui::Ui,
    id: egui::Id,
    centre: egui::Pos2,
    size: Vec2,
    key: &[f32],
    make: impl FnOnce() -> egui::ColorImage,
) {
    let ctx = ui.ctx();
    let key: Vec<i32> = key.iter().map(|n| (n * 1000.0) as i32).collect();
    let tid = id.with("tex");
    let tex = match ctx.data(|d| d.get_temp::<(Vec<i32>, egui::TextureHandle)>(tid)) {
        Some((k, t)) if k == key => t,
        old => {
            let img = make();
            let t = match old {
                Some((_, mut t)) => {
                    t.set(img, egui::TextureOptions::LINEAR);
                    t
                }
                None => ctx.load_texture("knob", img, egui::TextureOptions::LINEAR),
            };
            ctx.data_mut(|d| d.insert_temp(tid, (key, t.clone())));
            t
        }
    };
    let dpr = ctx.pixels_per_point().min(3.0);
    let min = ((centre - size / 2.0).to_vec2() * dpr).round() / dpr;
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(
        tex.id(),
        Rect::from_min_size(min.to_pos2(), size),
        uv,
        Color32::WHITE,
    );
}

/// Signed distance to a rounded box.
fn sd(p: Vec2, h: Vec2, r: f32) -> f32 {
    let q = vec2(p.x.abs(), p.y.abs()) - (h - Vec2::splat(r));
    vec2(q.x.max(0.0), q.y.max(0.0)).length() - r + q.x.max(q.y).min(0.0)
}

fn grad(p: Vec2, h: Vec2, r: f32) -> Vec2 {
    let q = vec2(p.x.abs(), p.y.abs()) - (h - Vec2::splat(r));
    let s = vec2(1.0_f32.copysign(p.x), 1.0_f32.copysign(p.y));
    let g = if q.x >= 0.0 || q.y >= 0.0 {
        let m = vec2(q.x.max(0.0), q.y.max(0.0));
        if m.length() > 0.0 {
            m.normalized()
        } else {
            vec2(0.0, 1.0)
        }
    } else if q.x >= q.y {
        vec2(1.0, 0.0)
    } else {
        vec2(0.0, 1.0)
    };
    vec2(s.x * g.x, s.y * g.y)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One knob. Lengths are screen pixels from the middle of the picture, except `bend`.
struct Knob {
    dpr: f32,
    x: f32,
    p: f32,
    scale: Vec2,
    glass: bool,
    /// How large the bar looks through a fully held knob.
    reach: f32,
    /// Depth and pull of the lens, in points.
    bend: (f32, f32),
}

/// The fragment shader. `bar(point, squash, blur)` is what lies under the knob.
fn paint(art: &Knob, size: Vec2, bar: impl Fn(Vec2, f32, f32) -> [f32; 4]) -> egui::ColorImage {
    let Knob {
        dpr,
        x: knob,
        p,
        scale,
        glass,
        reach,
        bend,
    } = *art;
    let (w, h) = (
        (size.x * dpr).round() as usize,
        (size.y * dpr).round() as usize,
    );
    let (half, r) = (vec2(20.0, 12.0) * dpr, 12.0 * dpr);
    // Glass at rest keeps the lens partly on.
    let lens = if glass { p.max(0.6) } else { p };
    let over = |alpha: f32, under: [f32; 4]| {
        let mut o = under.map(|c| c * (1.0 - alpha));
        o[3] += alpha;
        o
    };
    let content = |local: Vec2| {
        let ts = vec2(egui::lerp(2.0 / 3.0..=reach, lens), reach * lens);
        if ts.y < 0.001 {
            return [0.0; 4];
        }
        let s = vec2(local.x * scale.x, local.y * scale.y);
        let t = vec2(knob + s.x / ts.x, s.y / ts.y);
        bar(t, ts.y, (0.7 * dpr).max(5.0 * dpr * (1.0 - lens)))
    };
    let mut pixels = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let v = vec2(
                i as f32 + 0.5 - w as f32 / 2.0,
                j as f32 + 0.5 - h as f32 / 2.0,
            );
            let local = vec2((v.x - knob) / scale.x, v.y / scale.y);
            let d = sd(local, half, r);
            let cover = (0.5 - d * scale.x.min(scale.y)).clamp(0.0, 1.0);
            let sigma = 4.0 * dpr * 0.57735 + 0.5;
            let so = sd(local - vec2(0.0, 4.0 * dpr / 6.0), half, r) * scale.y;
            let shadow =
                (if glass { 0.14 } else { 0.05 }) * (1.0 - smooth(-1.6 * sigma, 1.6 * sigma, so));
            let mut out = over(shadow, bar(v, 1.0, 0.5 * dpr));
            if cover > 0.0 {
                // The lens bends what is behind it near the rim, with a little colour split.
                let (depth, inside) = (bend.0 * dpr * lens, (-d).max(0.0));
                let mut k = if depth > 0.01 && inside < depth {
                    let e = 1.0 - inside / depth;
                    let pull = (1.0 - (1.0 - e * e).max(0.0).sqrt()) * -bend.1 * dpr * lens;
                    let g = grad(local, half, (r * 1.5).min(half.y)).normalized();
                    let q = local + pull * g;
                    let dp = pull * g * ((local.x * local.y) / (half.x * half.y));
                    let c: [[f32; 4]; 7] =
                        std::array::from_fn(|n| content(q + dp * (1.0 - n as f32 / 3.0)));
                    [
                        (c[0][0] + c[1][0] + c[2][0]) / 3.5 + c[6][0] / 7.0,
                        c[1][1] / 7.0 + (c[2][1] + c[3][1] + c[4][1]) / 3.5,
                        (c[4][2] + c[5][2] + c[6][2]) / 3.0,
                        c.iter().map(|x| x[3]).sum::<f32>() / 7.0,
                    ]
                } else {
                    content(local)
                };
                // Solid white at rest, clear glass while held, with an inner shadow.
                let white = (1.0 - p) * if glass { 0.45 } else { 1.0 };
                k = k.map(|x| white + x * (1.0 - white));
                if p > 0.001 {
                    let ir = 4.0 * dpr * p;
                    let is = ir * 0.57735 + 0.5;
                    let o = sd(local - vec2(0.0, ir), half, r) * scale.y;
                    k = over(0.15 * p * smooth(-1.6 * is, 1.6 * is, o), k);
                }
                if glass {
                    // A bright rim, strongest along the top and bottom.
                    let edge = (1.0 - inside * scale.x.min(scale.y) / (1.5 * dpr)).clamp(0.0, 1.0);
                    let rim = edge * (0.35 + 0.55 * (local.y / half.y).abs().min(1.0));
                    k = k.map(|x| rim + x * (1.0 - rim));
                }
                out = std::array::from_fn(|n| out[n] + (k[n] - out[n]) * cover);
            }
            let b = out.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8);
            pixels.push(Color32::from_rgba_premultiplied(b[0], b[1], b[2], b[3]));
        }
    }
    egui::ColorImage::new([w, h], pixels)
}
