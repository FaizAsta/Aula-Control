//! The Liquid glass look, built without a custom shader: a glass surface is the blurred
//! background picture cut to the panel's shape, a tint, a ring along the edge that shows
//! the picture bent inwards (the lens), and a thin bright rim.

use eframe::egui::{self, epaint::Vertex, pos2, vec2, Color32, Mesh, Pos2, Rect, Shape, Stroke, TextureId, Vec2};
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
    /// 0 to 100: thickness of the rim.
    pub rim: f32,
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

/// Points around a rounded rectangle (clockwise) with the direction pointing inwards.
fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(1.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0_f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    let segs = 6;
    let mut v = Vec::new();
    for (c, start) in corners {
        for i in 0..=segs {
            let a = (start + 90.0 * i as f32 / segs as f32).to_radians();
            let dir = vec2(a.cos(), a.sin());
            v.push((c + dir * r, -dir));
        }
    }
    v
}

fn uv_at(g: &Glass, p: Pos2) -> Pos2 {
    let tx = (p.x - g.window.left()) / g.window.width();
    let ty = (p.y - g.window.top()) / g.window.height();
    pos2(g.uv.left() + tx * g.uv.width(), g.uv.top() + ty * g.uv.height())
}

/// The shapes of one glass surface (empty when the Classic look is on).
pub fn surface(rect: Rect, radius: f32) -> Shape {
    let Some(g) = get() else { return Shape::Noop };
    if rect.width() < 4.0 || rect.height() < 4.0 {
        return Shape::Noop;
    }
    let pts = outline(rect, radius);
    let n = pts.len();
    let mut shapes: Vec<Shape> = Vec::new();
    let alpha = ((1.0 - g.transparency).clamp(0.0, 1.0) * 255.0) as u8;
    if let Some(tex) = g.tex {
        let mut m = Mesh::with_texture(tex);
        let color = Color32::from_white_alpha(alpha);
        m.vertices.push(Vertex { pos: rect.center(), uv: uv_at(&g, rect.center()), color });
        for (p, _) in &pts {
            m.vertices.push(Vertex { pos: *p, uv: uv_at(&g, *p), color });
        }
        for i in 0..n {
            m.indices.extend_from_slice(&[0, 1 + i as u32, 1 + ((i + 1) % n) as u32]);
        }
        shapes.push(Shape::mesh(m));
    }
    let tint = match (g.dark, g.tex.is_some()) {
        (true, true) => Color32::from_black_alpha(45),
        (true, false) => Color32::from_white_alpha(16),
        (false, true) => Color32::from_white_alpha(70),
        (false, false) => Color32::from_white_alpha(150),
    };
    let mut fill = Mesh::default();
    fill.colored_vertex(rect.center(), tint);
    for (p, _) in &pts {
        fill.colored_vertex(*p, tint);
    }
    for i in 0..n {
        fill.add_triangle(0, 1 + i as u32, 1 + ((i + 1) % n) as u32);
    }
    shapes.push(Shape::mesh(fill));
    if let Some(tex) = g.tex {
        let band = g.edge.clamp(2.0, (radius - 1.0).max(2.0));
        let mut ring = Mesh::with_texture(tex);
        let color = Color32::from_white_alpha(alpha.saturating_add(40));
        for (p, nrm) in &pts {
            let uv = uv_at(&g, *p);
            let dx = nrm.x * g.refraction / g.window.width() * g.uv.width();
            let dy = nrm.y * g.refraction / g.window.height() * g.uv.height();
            ring.vertices.push(Vertex { pos: *p, uv: pos2(uv.x + dx, uv.y + dy), color });
        }
        for (p, nrm) in &pts {
            let q = *p + *nrm * band;
            ring.vertices.push(Vertex { pos: q, uv: uv_at(&g, q), color });
        }
        for i in 0..n {
            let j = (i + 1) % n;
            let (oi, oj, ii, ij) = (i as u32, j as u32, (n + i) as u32, (n + j) as u32);
            ring.indices.extend_from_slice(&[oi, oj, ij, oi, ij, ii]);
        }
        shapes.push(Shape::mesh(ring));
    }
    let width = 1.0 + g.rim * 0.03;
    let rim_color = if g.dark { Color32::from_white_alpha(70) } else { Color32::from_white_alpha(110) };
    let line: Vec<Pos2> = pts.iter().map(|(p, _)| *p).collect();
    shapes.push(Shape::closed_line(line, Stroke::new(width, rim_color)));
    Shape::Vec(shapes)
}

/// A plain translucent plate for the Classic look, a glass surface for Liquid glass.
pub fn plate(painter: &egui::Painter, rect: Rect, radius: u8, fill: Color32) {
    if get().is_some() {
        painter.add(surface(rect, f32::from(radius)));
    } else {
        painter.rect_filled(rect, egui::CornerRadius::same(radius), fill);
    }
}
