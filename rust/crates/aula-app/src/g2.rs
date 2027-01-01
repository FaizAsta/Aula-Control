//! G2 corners, as in the web app (src/js/g2.js, css/glass-g2.css): a superellipse of n = 2.5
//! with a bigger radius. Pills and circles keep their round ends.

use eframe::egui::{
    self, Color32, CornerRadius, LayerId, Mesh, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
    epaint::{RectShape, Vertex},
    layers::ShapeIdx,
    pos2, vec2,
};

const N: f32 = 2.5;
const FIT: f32 = 0.34;
const SEGS: usize = 12;

fn round_end(rect: Rect, r: f32) -> bool {
    r >= rect.width().min(rect.height()) / 2.0 - 0.5
}

/// The radius a box gets. Small ones keep theirs, bigger ones grow (11 to 15, 14 to 24, 20 to 34),
/// but not past 34% of the shorter side, and never below what they had.
pub fn radius(rect: Rect, r: f32) -> f32 {
    if r <= 9.0 || round_end(rect, r) {
        return r;
    }
    let big: f32 = if r <= 12.0 {
        15.0
    } else if r <= 17.0 {
        24.0
    } else {
        34.0
    };
    big.min((rect.width().min(rect.height()) * FIT).floor())
        .max(r)
}

/// The outline of a box, clockwise, each point with the direction pointing into the box.
/// `radii` are top right, bottom right, bottom left, top left.
pub fn outline(rect: Rect, radii: [f32; 4]) -> Vec<(Pos2, Vec2)> {
    let half = (rect.width().min(rect.height()) / 2.0).max(0.0);
    let corners = [
        (vec2(1.0, -1.0), rect.right_top(), -90.0_f32),
        (vec2(1.0, 1.0), rect.right_bottom(), 0.0),
        (vec2(-1.0, 1.0), rect.left_bottom(), 90.0),
        (vec2(-1.0, -1.0), rect.left_top(), 180.0),
    ];
    let bent = |v: f32, e: f32| v.abs().powf(e).copysign(v);
    let mut out = Vec::new();
    for ((side, tip, start), r) in corners.into_iter().zip(radii) {
        let r = r.clamp(0.0, half);
        if r <= 0.0 {
            out.push((tip, -side.normalized()));
            continue;
        }
        let n = if r < half - 0.5 { N } else { 2.0 };
        let centre = tip - side * r;
        for i in 0..=SEGS {
            let (sin, cos) = (start + 90.0 * i as f32 / SEGS as f32)
                .to_radians()
                .sin_cos();
            let point = centre + vec2(bent(cos, 2.0 / n), bent(sin, 2.0 / n)) * r;
            let normal = vec2(bent(cos, 2.0 - 2.0 / n), bent(sin, 2.0 - 2.0 / n)).normalized();
            out.push((point, -normal));
        }
    }
    out
}

fn path(rect: Rect, radii: [f32; 4]) -> Vec<Pos2> {
    let mut points: Vec<Pos2> = outline(rect, radii).into_iter().map(|(p, _)| p).collect();
    points.dedup_by(|a, b| a.distance(*b) < 0.05);
    points
}

/// The G2 form of a rounded box, or None to leave it as egui draws it.
fn g2_rect(r: &RectShape) -> Option<Shape> {
    let rect = r.rect;
    let c = r.corner_radius;
    let old = [c.ne, c.se, c.sw, c.nw].map(f32::from);
    if rect.width().min(rect.height()) < 8.0 || !old.iter().any(|&v| v > 0.0 && !round_end(rect, v))
    {
        return None;
    }
    let new = old.map(|v| radius(rect, v));
    // A shadow stays a soft rectangle; only its radius follows.
    if r.blur_width > 0.0 {
        let mut soft = r.clone();
        soft.corner_radius = CornerRadius {
            ne: new[0] as u8,
            se: new[1] as u8,
            sw: new[2] as u8,
            nw: new[3] as u8,
        };
        return Some(Shape::Rect(soft));
    }
    let points = path(rect, new);
    let mut parts = Vec::new();
    if let Some(brush) = &r.brush {
        let uv = brush.uv;
        let at = |p: Pos2| {
            pos2(
                uv.left() + (p.x - rect.left()) / rect.width() * uv.width(),
                uv.top() + (p.y - rect.top()) / rect.height() * uv.height(),
            )
        };
        let count = points.len() as u32;
        let mut mesh = Mesh::with_texture(brush.fill_texture_id);
        for p in std::iter::once(rect.center()).chain(points) {
            mesh.vertices.push(Vertex {
                pos: p,
                uv: at(p),
                color: r.fill,
            });
        }
        for i in 0..count {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % count);
        }
        parts.push(Shape::mesh(mesh));
    } else {
        parts.push(Shape::convex_polygon(points, r.fill, Stroke::NONE));
    }
    if r.stroke.width > 0.0 && r.stroke.color != Color32::TRANSPARENT {
        // Where the middle of the line runs.
        let shift = match r.stroke_kind {
            StrokeKind::Inside => -0.5,
            StrokeKind::Middle => 0.0,
            StrokeKind::Outside => 0.5,
        } * r.stroke.width;
        let line = path(
            rect.expand(shift),
            new.map(|v| if v > 0.0 { (v + shift).max(0.0) } else { 0.0 }),
        );
        parts.push(Shape::closed_line(line, r.stroke));
    }
    Some(Shape::Vec(parts))
}

fn reshape(shape: &mut Shape) {
    match shape {
        Shape::Vec(list) => list.iter_mut().for_each(reshape),
        Shape::Rect(r) => {
            if let Some(new) = g2_rect(r) {
                *shape = new;
            }
        }
        _ => {}
    }
}

/// Gives every rounded box painted this frame the G2 corner. Call once, after all painting.
pub fn smooth(ctx: &egui::Context) {
    let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    if !layers.contains(&LayerId::background()) {
        layers.push(LayerId::background());
    }
    ctx.graphics_mut(|graphics| {
        for id in layers {
            let Some(list) = graphics.get_mut(id) else {
                continue;
            };
            let count = list.all_entries().len();
            for i in 0..count {
                list.mutate_shape(ShapeIdx(i), |clipped| reshape(&mut clipped.shape));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))
    }

    #[test]
    fn radii_grow_but_fit_the_box() {
        assert_eq!(radius(boxed(468.0, 300.0), 20.0), 34.0);
        assert_eq!(radius(boxed(468.0, 74.0), 20.0), 25.0);
        assert_eq!(radius(boxed(120.0, 30.0), 99.0), 99.0);
        assert_eq!(radius(boxed(40.0, 40.0), 8.0), 8.0);
    }

    #[test]
    fn outline_stays_inside_the_box() {
        let rect = boxed(200.0, 100.0);
        assert!(
            path(rect, [34.0; 4])
                .iter()
                .all(|p| rect.expand(0.01).contains(*p))
        );
    }
}
