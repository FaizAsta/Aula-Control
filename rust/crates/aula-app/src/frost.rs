//! The Classic look's blur (Settings > Theme > Blur), in place of the current app's
//! `backdrop-filter`. egui cannot read what is already drawn, so there are two sources:
//!
//! - what sits on the page (cards, tabs, tiles, header pills) only has the background behind
//!   it, and shows a blurred copy of the background picture;
//! - what floats over other controls (menus, the unsaved changes bar) blurs a screenshot of
//!   the window, taken while it is still hidden.

use eframe::egui::{
    self, Color32, CornerRadius, Mesh, Pos2, Rect, Shape, TextureHandle, TextureId,
    epaint::RectShape, pos2,
};
use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::task::Poll;

/// The page behind everything while Classic blur is on.
#[derive(Clone, Copy)]
pub struct Page {
    /// The blurred background picture, if one is chosen.
    pub picture: Option<TextureId>,
    /// The whole window, and which part of the picture it shows.
    pub window: Rect,
    pub uv: Rect,
    /// How strongly the picture is painted over the page colour.
    pub opacity: u8,
    pub color: Color32,
}

thread_local! {
    static PAGE: Cell<Option<Page>> = const { Cell::new(None) };
}

pub fn set(page: Option<Page>) {
    PAGE.set(page);
}

/// Whether Classic blur is on.
pub fn on() -> bool {
    PAGE.get().is_some()
}

/// Whether there is a background picture to frost.
pub fn picture() -> bool {
    PAGE.get().is_some_and(|p| p.picture.is_some())
}

/// The page as it looks through frosted glass, cut to a rounded shape. Nothing when blur is off.
pub fn page(rect: Rect, radius: u8) -> Shape {
    let Some(page) = PAGE.get() else {
        return Shape::Noop;
    };
    let corner = CornerRadius::same(radius);
    let flat = Shape::Rect(RectShape::filled(rect, corner, page.color));
    let Some(picture) = page.picture else {
        return flat;
    };
    let tint = Color32::from_white_alpha(page.opacity);
    let blurred = RectShape::filled(rect, corner, tint)
        .with_texture(picture, part(page.window, page.uv, rect));
    Shape::Vec(vec![flat, Shape::Rect(blurred)])
}

/// The part of `uv` (which covers `whole`) that lies under `rect`.
fn part(whole: Rect, uv: Rect, rect: Rect) -> Rect {
    let at = |p: Pos2| {
        pos2(
            uv.left() + (p.x - whole.left()) / whole.width() * uv.width(),
            uv.top() + (p.y - whole.top()) / whole.height() * uv.height(),
        )
    };
    Rect::from_min_max(at(rect.min), at(rect.max))
}

/// Blurs and lifts the colours, like `blur() saturate(1.45)`. `sigma` is in pixels of `small`.
pub fn soften(small: &image::RgbaImage, sigma: f32) -> egui::ColorImage {
    let mut out = image::imageops::blur(small, sigma);
    for px in out.pixels_mut() {
        let [r, g, b, a] = px.0;
        let grey = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
        let lift = |c: u8| (grey + (f32::from(c) - grey) * 1.45).clamp(0.0, 255.0) as u8;
        px.0 = [lift(r), lift(g), lift(b), a];
    }
    egui::ColorImage::from_rgba_unmultiplied(
        [out.width() as usize, out.height() as usize],
        out.as_raw(),
    )
}

/// A blurred picture of the window, for one floating surface.
#[derive(Clone)]
pub struct Shot {
    tex: TextureHandle,
    window: Rect,
}

impl Shot {
    /// The picture as far as it lies under `rect`.
    pub fn shape(&self, rect: Rect, radius: u8, alpha: f32) -> Shape {
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let tint = Color32::WHITE.gamma_multiply(alpha);
        let cut = RectShape::filled(rect, CornerRadius::same(radius), tint);
        Shape::Rect(cut.with_texture(self.tex.id(), part(self.window, all, rect)))
    }

    /// The picture seen through liquid glass: bent at the edge, with the glass's tint and rim.
    pub fn glass(&self, rect: Rect, radius: f32) -> Shape {
        crate::glass::over(rect, radius, self.tex.id(), self.window)
    }

    /// The picture cut to a mesh's shape instead of its colours; its soft edges stay soft.
    pub fn mesh(&self, shape: &Mesh, alpha: f32) -> Shape {
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let mut mesh = shape.clone();
        mesh.texture_id = self.tex.id();
        for vertex in &mut mesh.vertices {
            vertex.uv = part(self.window, all, Rect::from_min_max(vertex.pos, vertex.pos)).min;
            if vertex.color != Color32::TRANSPARENT {
                vertex.color = Color32::WHITE.gamma_multiply(alpha);
            }
        }
        Shape::mesh(mesh)
    }
}

/// Where the screenshot lands once the window's pixels have been read.
type Arrival = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

#[derive(Clone)]
struct Slot {
    asked: f64,
    arrival: Arrival,
    /// `None` while the picture is on its way.
    shot: Option<Option<Shot>>,
    behind: (usize, i32),
    seen: u64,
}

/// The blurred window behind the floating surface `id`; call it every frame the surface is
/// open. While `Pending` the caller draws nothing, so the surface is not in its own picture.
/// `behind` names what is underneath: once it changes the picture is out of date, and the
/// answer is `Ready(None)`.
pub fn shot(ctx: &egui::Context, id: egui::Id, behind: (usize, i32)) -> Poll<Option<Shot>> {
    let key = id.with("frost");
    let (now, window) = (ctx.input(|i| i.time), ctx.content_rect());
    let frame = ctx.cumulative_frame_nr();
    // A slot that was not used in the last frame belongs to an earlier opening.
    let mut slot = match ctx
        .data(|d| d.get_temp::<Slot>(key))
        .filter(|s| frame <= s.seen + 1)
    {
        Some(slot) => slot,
        None => {
            let arrival = Arrival::default();
            let to = arrival.clone();
            ctx.request_screenshot(move |image| {
                if let Ok(mut landed) = to.lock() {
                    *landed = Some(image);
                }
            });
            Slot {
                asked: now,
                arrival,
                shot: None,
                behind,
                seen: frame,
            }
        }
    };
    slot.seen = frame;
    match &slot.shot {
        None => {
            let image = slot
                .arrival
                .lock()
                .ok()
                .and_then(|mut landed| landed.take());
            if let Some(image) = image {
                (slot.shot, slot.behind) = (Some(frosted(ctx, &image, window)), behind);
            } else {
                if now - slot.asked > 0.4 {
                    slot.shot = Some(None); // none came: draw without
                }
                ctx.request_repaint();
            }
        }
        Some(Some(shot)) if slot.behind != behind || shot.window != window => {
            slot.shot = Some(None)
        }
        Some(_) => {}
    }
    let answer = slot.shot.clone().map_or(Poll::Pending, Poll::Ready);
    ctx.data_mut(|d| d.insert_temp(key, slot));
    answer
}

/// Forgets the picture of a closed surface, so the next opening takes a new one.
pub fn release(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<Slot>(id.with("frost")));
}

/// Shrinks and blurs a screenshot.
fn frosted(ctx: &egui::Context, image: &egui::ColorImage, window: Rect) -> Option<Shot> {
    let [width, height] = image.size;
    let bytes: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|c| [c.r(), c.g(), c.b(), 255])
        .collect();
    let full = image::RgbaImage::from_raw(width as u32, height as u32, bytes)?;
    let w = full.width().clamp(1, 320);
    let h = (full.height() * w / full.width().max(1)).max(1);
    let small = image::imageops::thumbnail(&full, w, h);
    // 16 points of blur, as the current app uses.
    // Liquid glass stays clearer, so that the bend at its edge can be seen.
    let points = if crate::glass::get().is_some() {
        9.0
    } else {
        16.0
    };
    let sigma = points * w as f32 / window.width().max(1.0);
    let tex = ctx.load_texture(
        "frost-shot",
        soften(&small, sigma),
        egui::TextureOptions::LINEAR,
    );
    Some(Shot { tex, window })
}
