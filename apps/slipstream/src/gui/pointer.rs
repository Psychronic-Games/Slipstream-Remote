//! The remote computer's pointer, drawn here rather than seen in its video.
//!
//! A pointer that's part of the picture trails the hand by the link's round
//! trip plus encoding and decoding, which is most of what makes a remote
//! desktop feel slow. Hosts that can leave it out of the picture send its
//! shape and position instead (`ViewerEvent::PointerShape` / `Pointer`),
//! and it's drawn under this computer's own mouse the moment that moves.
//! The host's position is drawn too when it isn't where this side last put
//! it: someone there moved the mouse, or the link is view-only.

use std::{
    cell::Cell,
    collections::HashMap,
    time::{Duration, Instant},
};

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

/// Shapes kept; past this only the one in use stays (hosts send a shape
/// again only after far more than this).
const SHAPES: usize = 128;
/// How far the host's pointer may be from where this side put it and still
/// count as the same place, in the host's pixels (rounding, and a host
/// that snaps the pointer to something).
const SAME_PLACE: f32 = 6.0;
/// After this side's last move, how long the host's reported position may
/// still be catching up, on top of two round trips.
const SETTLE: Duration = Duration::from_millis(350);

struct Shape {
    size: [usize; 2],
    hot: [u32; 2],
    rgba: Vec<u8>,
    texture: Option<egui::TextureHandle>,
}

/// One link's remote pointer.
#[derive(Default)]
pub struct HostPointer {
    shapes: HashMap<u32, Shape>,
    shape: u32,
    /// Display, then its place in that display's pixels.
    at: Option<(u32, i32, i32)>,
    /// The host reports its pointer (and so leaves it out of the video).
    fed: bool,
    /// When this side last moved the pointer over there.
    moved: Cell<Option<Instant>>,
}

impl HostPointer {
    /// Back to nothing: a restored link starts its shapes again.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn add_shape(&mut self, id: u32, width: u32, height: u32, hot_x: u32, hot_y: u32, rgba: Vec<u8>) {
        let size = [width as usize, height as usize];
        if size[0] == 0 || size[1] == 0 || rgba.len() != size[0] * size[1] * 4 {
            return;
        }
        if self.shapes.len() >= SHAPES {
            let current = self.shape;
            self.shapes.retain(|&id, _| id == current);
        }
        self.shapes.insert(id, Shape { size, hot: [hot_x, hot_y], rgba, texture: None });
    }

    pub fn set(&mut self, shape: u32, at: Option<(u32, i32, i32)>) {
        self.fed = true;
        self.at = at;
        // A shape that never arrived keeps the last one.
        if self.shapes.contains_key(&shape) {
            self.shape = shape;
        }
    }

    /// The host sends its pointer apart from the picture.
    pub fn fed(&self) -> bool {
        self.fed
    }

    /// There's a shape to draw under this computer's own mouse.
    pub fn drawable(&self) -> bool {
        self.fed && self.shapes.contains_key(&self.shape)
    }

    /// This side moved the pointer over there just now.
    pub fn note_move(&self) {
        self.moved.set(Some(Instant::now()));
    }

    /// The host's pointer on `display`, in its pixels.
    pub fn on(&self, display: u32) -> Option<(i32, i32)> {
        self.at.filter(|&(d, ..)| d == display).map(|(_, x, y)| (x, y))
    }

    /// Whether the host's own position (`host`) is worth drawing as well
    /// as, or instead of, the pointer under this computer's mouse: `sent`
    /// is where this side last put it (both in points), `scale` points per
    /// host pixel, `round_trip` the link's.
    pub fn shows_host(&self, local: bool, host: Pos2, sent: Option<Pos2>, scale: f32, round_trip: Duration) -> bool {
        if !local {
            return true;
        }
        let settling = self.moved.get().is_some_and(|t| t.elapsed() < SETTLE + round_trip * 2);
        apart(settling, host, sent, scale)
    }

    /// Draws the current shape with its pointing pixel at `at`, `scale`
    /// points to a host pixel.
    pub fn draw(&mut self, ctx: &egui::Context, painter: &egui::Painter, at: Pos2, scale: f32, opacity: f32) {
        let id = self.shape;
        let Some(shape) = self.shapes.get_mut(&id) else { return };
        let texture = shape.texture.get_or_insert_with(|| {
            let image = egui::ColorImage::from_rgba_unmultiplied(shape.size, &shape.rgba);
            ctx.load_texture(format!("remote-pointer-{id}"), image, egui::TextureOptions::LINEAR)
        });
        let rect = placed(at, shape.size, shape.hot, scale, ctx.pixels_per_point());
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(texture.id(), rect, uv, Color32::WHITE.gamma_multiply(opacity));
    }
}

/// Whether the host's pointer is somewhere other than where this side put
/// it (and has had time to get there).
fn apart(settling: bool, host: Pos2, sent: Option<Pos2>, scale: f32) -> bool {
    if settling {
        return false;
    }
    sent.is_none_or(|sent| (host - sent).length() > SAME_PLACE * scale.max(0.05) + 1.5)
}

/// Where a shape goes for its pointing pixel to be at `at`, on whole
/// screen pixels (a pointer between pixels is a blurred one).
fn placed(at: Pos2, size: [usize; 2], hot: [u32; 2], scale: f32, pixels_per_point: f32) -> Rect {
    let snap = |v: f32| (v * pixels_per_point).round() / pixels_per_point;
    let min = pos2(snap(at.x - hot[0] as f32 * scale), snap(at.y - hot[1] as f32 * scale));
    Rect::from_min_size(min, vec2(size[0] as f32, size[1] as f32) * scale)
}

/// Points per host pixel for a display `width` pixels wide drawn across
/// `rect`. Never so small the pointer is lost on a big screen shown small:
/// at least 40% of its real size on this screen.
pub fn scale(rect: Rect, width: u32, pixels_per_point: f32) -> f32 {
    (rect.width() / width.max(1) as f32).max(0.4 / pixels_per_point.max(0.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer_with_shape() -> HostPointer {
        let mut p = HostPointer::default();
        p.add_shape(1, 2, 2, 0, 0, vec![255; 16]);
        p
    }

    #[test]
    fn drawn_locally_only_once_the_host_sends_a_shape() {
        let mut p = HostPointer::default();
        assert!(!p.fed() && !p.drawable());
        // A position naming a shape that never came: fed, nothing to draw.
        p.set(1, Some((0, 5, 5)));
        assert!(p.fed() && !p.drawable());
        p.add_shape(1, 2, 2, 0, 0, vec![255; 16]);
        p.set(1, Some((0, 5, 5)));
        assert!(p.drawable());
        assert_eq!(p.on(0), Some((5, 5)));
        assert_eq!(p.on(1), None);
        // An unknown shape keeps the last one.
        p.set(9, None);
        assert!(p.drawable());
        assert_eq!(p.on(0), None);
        p.reset();
        assert!(!p.fed());
    }

    #[test]
    fn broken_shapes_are_ignored_and_the_store_stays_small() {
        let mut p = HostPointer::default();
        p.add_shape(1, 2, 2, 0, 0, vec![0; 3]);
        p.add_shape(2, 0, 2, 0, 0, vec![]);
        assert!(p.shapes.is_empty());
        for id in 1..=SHAPES as u32 + 5 {
            p.add_shape(id, 1, 1, 0, 0, vec![0; 4]);
            p.set(id, None);
        }
        assert!(p.shapes.len() <= SHAPES);
        assert!(p.drawable(), "the shape in use is kept");
    }

    #[test]
    fn the_hosts_position_shows_when_it_isnt_ours() {
        let p = pointer_with_shape();
        let (here, there) = (pos2(100.0, 100.0), pos2(300.0, 120.0));
        let rtt = Duration::from_millis(50);
        // Watching only: the host's pointer is the only one.
        assert!(p.shows_host(false, here, Some(here), 1.0, rtt));
        // In control and still: the same place is one pointer, elsewhere two.
        assert!(!p.shows_host(true, here, Some(here), 1.0, rtt));
        assert!(!p.shows_host(true, pos2(103.0, 101.0), Some(here), 1.0, rtt), "rounding isn't elsewhere");
        assert!(p.shows_host(true, there, Some(here), 1.0, rtt));
        assert!(p.shows_host(true, there, None, 1.0, rtt));
        // Moving: the host's position is still on its way.
        p.note_move();
        assert!(!p.shows_host(true, there, Some(here), 1.0, rtt));
        assert!(apart(false, there, Some(here), 1.0) && !apart(true, there, Some(here), 1.0));
        // A big screen shown small: the same pixels are closer together.
        assert!(!apart(false, pos2(102.0, 100.0), Some(here), 0.25));
        assert!(apart(false, pos2(104.0, 100.0), Some(here), 0.25));
    }

    #[test]
    fn placed_by_its_pointing_pixel_on_whole_pixels() {
        let r = placed(pos2(50.3, 40.6), [32, 32], [4, 2], 1.0, 1.0);
        assert_eq!(r.min, pos2(46.0, 39.0));
        assert_eq!(r.size(), vec2(32.0, 32.0));
        // Half size on a 2x screen: half-point steps.
        let r = placed(pos2(50.3, 40.6), [32, 32], [4, 2], 0.5, 2.0);
        assert_eq!(r.min, pos2(48.5, 39.5));
        assert_eq!(r.size(), vec2(16.0, 16.0));
    }

    #[test]
    fn scale_follows_the_picture_but_keeps_the_pointer_visible() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(960.0, 540.0));
        assert_eq!(scale(rect, 1920, 1.0), 0.5);
        assert_eq!(scale(rect, 7680, 1.0), 0.4);
        assert_eq!(scale(rect, 7680, 2.0), 0.2);
    }
}
