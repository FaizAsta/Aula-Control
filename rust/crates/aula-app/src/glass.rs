//! The Liquid glass look, built without a custom shader: a glass surface is the blurred
//! background picture cut to the panel's shape, a tint, a ring along the edge that shows
//! the picture bent inwards (the lens), and a thin bright rim.

use eframe::egui::{
    self, Color32, Mesh, Pos2, Rect, Shape, Stroke, TextureId, epaint::Vertex, pos2,
};
use std::cell::RefCell;

#[derive(Clone, Copy)]
pub struct Glass {
    /// The blurred background picture, if there is one.
    pub tex: Option<TextureId>,
    /// The whole window, and which part of the picture it shows.
    pub window: Rect,
    pub uv: Rect,
    /// 0 to 1: how much of the page shows through.
    pub transparency: f32,
    /// Width of the bent edge ring in points.
    pub edge: f32,
    /// How far the picture is pushed at the edge, in points.
    pub refraction: f32,
    /// Edge shape: false is Circle, true is Squircle.
    pub squircle: bool,
    /// Rim thickness, 1 is the usual one and 0 has no white rim.
    pub rim: f32,
    /// Colour fringe, 0 to 1.
    pub chroma: f32,
    pub ios27: bool,
    pub dark: bool,
}

thread_local! {
    static CURRENT: RefCell<Option<Glass>> = const { RefCell::new(None) };
}

pub fn set(g: Option<Glass>) {
    CURRENT.with(|c| *c.borrow_mut() = g);
}

pub fn get() -> Option<Glass> {
    CURRENT.with(|c| *c.borrow())
}

/// Loops of points the bent ring is made of, so that the bend can follow a curve.
const STEPS: usize = 8;

/// The share of the rim's pull that is left at depth `t` (0 on the rim, 1 where the bend
/// ends), as `bend()` in `js/glass.js` has it.
fn bend(t: f32, squircle: bool, ios27: bool) -> f32 {
    let u = (1.0 - t).clamp(0.0, 1.0);
    let n: f32 = if squircle { 4.0 } else { 2.0 };
    if !ios27 {
        return u.powf(n);
    }
    // `lens()` of js/glass-engine27.js: a convex bezel bending rays by Snell's law.
    let q = (1.0 - u.powf(n)).max(0.0001);
    let (h, slope) = (q.powf(1.0 / n), u.powf(n - 1.0) * q.powf(1.0 / n - 1.0));
    let t1 = (slope * 1.2).atan();
    let t2 = (t1.sin() / 1.5).asin();
    h * (t1 - t2).tan() * u.powf(1.5) / if squircle { 0.4495 } else { 0.2135 }
}

/// Points around a rounded rectangle (clockwise) with the direction pointing inwards.
fn uv_at(g: &Glass, p: Pos2) -> Pos2 {
    let tx = (p.x - g.window.left()) / g.window.width();
    let ty = (p.y - g.window.top()) / g.window.height();
    pos2(
        g.uv.left() + tx * g.uv.width(),
        g.uv.top() + ty * g.uv.height(),
    )
}

/// The shapes of one glass surface (empty when the Classic look is on).
pub fn surface(rect: Rect, radius: f32) -> Shape {
    let Some(g) = get() else { return Shape::Noop };
    draw(g, rect, radius)
}

/// Glass for what floats over other controls (the drop-down menus): the same surface, but it
/// shows and bends `tex`, a blurred picture of the whole window, instead of the background.
pub fn over(rect: Rect, radius: f32, tex: TextureId, window: Rect) -> Shape {
    let Some(g) = get() else { return Shape::Noop };
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    draw(
        Glass {
            tex: Some(tex),
            window,
            uv,
            ..g
        },
        rect,
        radius,
    )
}

fn draw(g: Glass, rect: Rect, radius: f32) -> Shape {
    if rect.width() < 4.0 || rect.height() < 4.0 {
        return Shape::Noop;
    }
    let radius = crate::g2::radius(rect, radius);
    let pts = crate::g2::outline(rect, [radius; 4]);
    let n = pts.len();
    let mut shapes: Vec<Shape> = Vec::new();
    if let Some(tex) = g.tex {
        let mut m = Mesh::with_texture(tex);
        let color = Color32::WHITE;
        m.vertices.push(Vertex {
            pos: rect.center(),
            uv: uv_at(&g, rect.center()),
            color,
        });
        for (p, _) in &pts {
            m.vertices.push(Vertex {
                pos: *p,
                uv: uv_at(&g, *p),
                color,
            });
        }
        for i in 0..n {
            m.indices
                .extend_from_slice(&[0, 1 + i as u32, 1 + ((i + 1) % n) as u32]);
        }
        shapes.push(Shape::mesh(m));
    }
    // Transparency: 0 is solid, 50 the usual tint, 100 none (tintScale and solidScale in js/glass.js).
    let c = g.transparency.clamp(0.0, 1.0) * 100.0;
    let (base, rgb) = if g.dark {
        (0.24, [28, 32, 40])
    } else {
        (0.3, [255, 255, 255])
    };
    let alpha = base * ((100.0 - c) / 50.0).min(1.0) + (1.0 - base) * ((50.0 - c) / 50.0).max(0.0);
    let tint = Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], (alpha * 255.0) as u8);
    let mut fill = Mesh::default();
    fill.colored_vertex(rect.center(), tint);
    for (p, _) in &pts {
        fill.colored_vertex(*p, tint);
    }
    for i in 0..n {
        fill.add_triangle(0, 1 + i as u32, 1 + ((i + 1) % n) as u32);
    }
    let side = rect.width().min(rect.height());
    // Under 36 points a surface is only frosted.
    if let Some(tex) = g.tex.filter(|_| side >= 36.0) {
        let panel = side > 100.0;
        let tight = if radius < side / 2.0 - 0.5 {
            radius * 0.7
        } else {
            radius - 1.0
        };
        let band = (g.edge * if panel { 1.6 } else { 1.0 }).clamp(2.0, tight.max(2.0));
        let amount = (g.refraction * if panel { 0.6 } else { 1.0 }).min(side * 0.3);
        let mut ca = g.chroma * 0.6;
        if amount > 0.0 {
            ca = ca.min(side * 0.1 / (2.0 * amount));
        }
        ca *= if side < 64.0 {
            0.0
        } else if panel {
            0.5
        } else {
            1.0
        };
        // Full brightness in both themes: the band has to match the middle of the surface where
        // it ends, or its inner edge shows as a box inside the glass.
        // With a fringe: green replaces what is there, then red and blue are added, each bent by its own amount.
        let passes = if ca < 0.01 {
            vec![(Color32::WHITE, 1.0)]
        } else {
            vec![
                (Color32::from_rgb(0, 255, 0), 1.0),
                (Color32::from_rgba_premultiplied(255, 0, 0, 0), 1.0 + ca),
                (Color32::from_rgba_premultiplied(0, 0, 255, 0), 1.0 - ca),
            ]
        };
        for (color, k) in passes {
            let steps: Vec<_> = (0..=STEPS)
                .map(|s| {
                    let t = s as f32 / STEPS as f32;
                    (band * t, amount * k * bend(t, g.squircle, g.ios27), color)
                })
                .collect();
            shapes.push(ring(&g, tex, &pts, &steps, |_| 1.0));
        }
    }
    shapes.push(Shape::mesh(fill));
    // The rim reflects the picture just inside it, strongest where the edge faces the top left.
    if let Some(tex) = g.tex.filter(|_| g.rim > 0.0) {
        let sharp = if g.ios27 { 2.2 } else { 1.3 };
        let width = (side * 0.05).clamp(2.0, 3.0) * g.rim;
        let pull = (side * 0.32).clamp(3.0, 9.0);
        let lit = Color32::from_rgba_premultiplied(255, 255, 255, 0);
        let steps = [(0.0, pull, lit), (width, pull, Color32::TRANSPARENT)];
        shapes.push(ring(&g, tex, &pts, &steps, move |nrm| {
            let d = nrm.x * 0.62 + nrm.y * 0.78;
            0.2 + if d > 0.0 { 0.8 } else { 0.5 } * d.abs().min(1.0).powf(sharp)
        }));
    }
    // A faint hairline smooths the mesh edge; the white one grows with Rim thickness.
    let alpha = (20.0 + 50.0 * g.rim).min(160.0) as u8;
    let line: Vec<Pos2> = pts.iter().map(|(p, _)| *p).collect();
    shapes.push(Shape::closed_line(
        line,
        Stroke::new(1.0, Color32::from_white_alpha(alpha)),
    ));
    Shape::Vec(shapes)
}

/// Glass for a control (switcher, drop-down, button): a pill with the extra shade the current
/// app puts on controls (`html.glass .ag` in css/glass.css). None in the Classic look.
pub fn control(rect: Rect) -> Option<Shape> {
    let g = get()?;
    let radius = (rect.width().min(rect.height()) / 2.0).min(255.0);
    // As --ag-tint: full up to 50 % transparency, gone at 100 %.
    let keep = ((1.0 - g.transparency) * 2.0).clamp(0.0, 1.0);
    let [r, gr, b] = if g.dark { [14, 18, 26] } else { [255, 255, 255] };
    let shade = Color32::from_rgba_unmultiplied(r, gr, b, (keep * 50.0) as u8);
    Some(Shape::Vec(vec![
        surface(rect, radius),
        Shape::rect_filled(rect, egui::CornerRadius::same(radius as u8), shade),
    ]))
}

/// A plain translucent plate for the Classic look, a glass surface for Liquid glass.
pub fn plate(painter: &egui::Painter, rect: Rect, radius: u8, fill: Color32) {
    if get().is_some() {
        painter.add(surface(rect, f32::from(radius)));
    } else {
        painter.rect_filled(rect, egui::CornerRadius::same(radius), fill);
    }
}

/// A band along the edge showing the picture bent inwards. Each step is (depth, pull, colour).
fn ring(
    g: &Glass,
    tex: TextureId,
    pts: &[(Pos2, egui::Vec2)],
    steps: &[(f32, f32, Color32)],
    light: impl Fn(egui::Vec2) -> f32,
) -> Shape {
    let n = pts.len();
    let mut mesh = Mesh::with_texture(tex);
    for &(depth, pull, color) in steps {
        for (p, nrm) in pts {
            let uv = uv_at(g, *p + *nrm * (depth + pull));
            mesh.vertices.push(Vertex {
                pos: *p + *nrm * depth,
                uv,
                color: color.gamma_multiply(light(*nrm)),
            });
        }
    }
    for step in 0..steps.len() - 1 {
        for i in 0..n {
            let j = (i + 1) % n;
            let (o, inner) = (step * n, (step + 1) * n);
            let (a, b, c, d) = (
                (o + i) as u32,
                (o + j) as u32,
                (inner + i) as u32,
                (inner + j) as u32,
            );
            mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    Shape::mesh(mesh)
}
