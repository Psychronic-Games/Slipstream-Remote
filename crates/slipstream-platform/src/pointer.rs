//! The mouse pointer apart from the picture.
//!
//! Drawn into captured frames, the pointer a viewer sees is as late as the
//! video: it trails the hand by a round trip plus encoding. A capture given
//! a [`PointerSink`] leaves the pointer out of its frames and reports its
//! shape and position here instead, so the viewer can draw it itself, under
//! its own mouse, at once. One [`PointerFeed`] serves all of a session's
//! captures (the pointer is on one screen at a time).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::watch;

/// The largest pointer picture sent (Windows' biggest accessibility pointer
/// is 256 pixels); anything larger is cropped.
pub const MAX_EDGE: u32 = 256;
/// Shapes remembered by their system handle (animated pointers have one a
/// frame).
const SHAPES: usize = 64;

/// A pointer picture: straight-alpha RGBA, with the pixel that points.
#[derive(Debug, PartialEq, Eq)]
pub struct PointerShape {
    /// Unique within its feed.
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    pub rgba: Vec<u8>,
}

/// Where the pointer is and what it looks like.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PointerState {
    /// The display it's on and its place there, in that display's pixels
    /// (`None`: on no captured display).
    pub at: Option<(u32, i32, i32)>,
    pub shape: Option<Arc<PointerShape>>,
}

pub struct PointerFeed {
    state: watch::Sender<PointerState>,
    /// By the system's own handle or serial, so a shape is read (and sent)
    /// once however often the pointer changes back to it.
    shapes: Mutex<(u32, HashMap<u64, Arc<PointerShape>>)>,
}

impl PointerFeed {
    pub fn new() -> (Arc<Self>, watch::Receiver<PointerState>) {
        let (state, rx) = watch::channel(PointerState::default());
        (Arc::new(Self { state, shapes: Mutex::new((0, HashMap::new())) }), rx)
    }

    /// The reporting end for one display's capture.
    pub fn sink(self: &Arc<Self>, display: u32) -> PointerSink {
        PointerSink { feed: self.clone(), display }
    }

    fn shape(&self, key: u64, load: impl FnOnce() -> Option<RawShape>) -> Option<Arc<PointerShape>> {
        let mut shapes = self.shapes.lock().unwrap();
        if let Some(shape) = shapes.1.get(&key) {
            return Some(shape.clone());
        }
        let raw = load()?.cropped()?;
        if shapes.1.len() >= SHAPES {
            shapes.1.clear();
        }
        shapes.0 += 1;
        let shape = Arc::new(PointerShape {
            id: shapes.0,
            width: raw.width,
            height: raw.height,
            hot_x: raw.hot_x,
            hot_y: raw.hot_y,
            rgba: raw.rgba,
        });
        shapes.1.insert(key, shape.clone());
        Some(shape)
    }
}

/// A pointer picture as a backend read it.
pub struct RawShape {
    pub width: u32,
    pub height: u32,
    pub hot_x: u32,
    pub hot_y: u32,
    /// Straight alpha, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl RawShape {
    /// Within [`MAX_EDGE`], or `None` if it isn't a picture at all.
    fn cropped(mut self) -> Option<Self> {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 || self.rgba.len() < w * h * 4 {
            return None;
        }
        let (cw, ch) = (w.min(MAX_EDGE as usize), h.min(MAX_EDGE as usize));
        if (cw, ch) != (w, h) {
            let mut out = Vec::with_capacity(cw * ch * 4);
            for row in self.rgba.chunks_exact(w * 4).take(ch) {
                out.extend_from_slice(&row[..cw * 4]);
            }
            self.rgba = out;
            (self.width, self.height) = (cw as u32, ch as u32);
        }
        self.rgba.truncate(cw * ch * 4);
        self.hot_x = self.hot_x.min(self.width - 1);
        self.hot_y = self.hot_y.min(self.height - 1);
        Some(self)
    }
}

/// One display's capture reports the pointer here instead of drawing it.
pub struct PointerSink {
    feed: Arc<PointerFeed>,
    display: u32,
}

impl PointerSink {
    /// The pointer now: its place on this display in pixels (`None` when
    /// it's elsewhere), and its shape. `key` is whatever names the shape on
    /// this system; `load` reads it, and is called only for a key not seen
    /// before.
    pub fn set(&self, at: Option<(i32, i32)>, key: u64, load: impl FnOnce() -> Option<RawShape>) {
        let Some((x, y)) = at else { return self.gone() };
        let shape = self.feed.shape(key, load);
        let at = Some((self.display, x, y));
        self.feed.state.send_if_modified(|state| {
            // A shape that can't be read keeps the last one.
            let shape = shape.or_else(|| state.shape.clone());
            let changed = state.at != at || state.shape.as_ref().map(|s| s.id) != shape.as_ref().map(|s| s.id);
            state.at = at;
            state.shape = shape;
            changed
        });
    }

    /// The pointer isn't on this display (another capture may say where it is).
    pub fn gone(&self) {
        self.feed.state.send_if_modified(|state| {
            let here = state.at.is_some_and(|(d, ..)| d == self.display);
            if here {
                state.at = None;
            }
            here
        });
    }
}

impl Drop for PointerSink {
    fn drop(&mut self) {
        self.gone();
    }
}

/// A plain arrow, for backends with no pointer of their own (the test
/// pattern).
pub fn arrow() -> RawShape {
    const ROWS: [&str; 16] = [
        "X...........",
        "XX..........",
        "XOX.........",
        "XOOX........",
        "XOOOX.......",
        "XOOOOX......",
        "XOOOOOX.....",
        "XOOOOOOX....",
        "XOOOOOOOX...",
        "XOOOOOOOOX..",
        "XOOOOOXXXXX.",
        "XOOXOOX.....",
        "XOX.XOOX....",
        "XX..XOOX....",
        "X....XOOX...",
        ".....XXXX...",
    ];
    let mut rgba = Vec::with_capacity(12 * 16 * 4);
    for row in ROWS {
        for c in row.bytes() {
            rgba.extend_from_slice(match c {
                b'X' => &[0, 0, 0, 255],
                b'O' => &[255, 255, 255, 255],
                _ => &[0, 0, 0, 0],
            });
        }
    }
    RawShape { width: 12, height: 16, hot_x: 0, hot_y: 0, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_is_read_once_and_keeps_its_id() {
        let (feed, rx) = PointerFeed::new();
        let sink = feed.sink(0);
        let mut loads = 0;
        for key in [7, 9, 7, 7, 9] {
            sink.set(Some((1, 2)), key, || {
                loads += 1;
                Some(arrow())
            });
        }
        assert_eq!(loads, 2);
        let ids: Vec<u32> = [7, 9, 7].iter().map(|&k| feed.shape(k, || None).unwrap().id).collect();
        assert_eq!(ids, [1, 2, 1]);
        assert_eq!(rx.borrow().shape.as_ref().unwrap().id, 2);
    }

    #[test]
    fn only_changes_wake_and_one_display_has_the_pointer() {
        let (feed, mut rx) = PointerFeed::new();
        let (a, b) = (feed.sink(0), feed.sink(1));
        a.set(Some((10, 20)), 1, || Some(arrow()));
        assert!(rx.has_changed().unwrap());
        assert_eq!(rx.borrow_and_update().at, Some((0, 10, 20)));
        a.set(Some((10, 20)), 1, || Some(arrow()));
        assert!(!rx.has_changed().unwrap(), "nothing moved");
        // The other display's capture doesn't have it: no change.
        b.gone();
        assert!(!rx.has_changed().unwrap());
        b.set(Some((5, 5)), 1, || Some(arrow()));
        a.gone();
        assert_eq!(rx.borrow_and_update().at, Some((1, 5, 5)), "the display that lost it doesn't clear the other's");
        drop(b);
        assert_eq!(rx.borrow_and_update().at, None, "a capture that stops no longer has the pointer");
    }

    #[test]
    fn an_unreadable_shape_keeps_the_last_one() {
        let (feed, rx) = PointerFeed::new();
        let sink = feed.sink(0);
        sink.set(Some((0, 0)), 1, || Some(arrow()));
        sink.set(Some((3, 0)), 2, || None);
        assert_eq!(rx.borrow().at, Some((0, 3, 0)));
        assert_eq!(rx.borrow().shape.as_ref().unwrap().id, 1);
    }

    #[test]
    fn oversized_and_broken_shapes() {
        let big = RawShape { width: 300, height: 10, hot_x: 290, hot_y: 3, rgba: vec![9; 300 * 10 * 4] };
        let c = big.cropped().unwrap();
        assert_eq!((c.width, c.height, c.hot_x, c.rgba.len()), (256, 10, 255, 256 * 10 * 4));
        assert!(RawShape { width: 4, height: 4, hot_x: 0, hot_y: 0, rgba: vec![0; 8] }.cropped().is_none());
        assert!(RawShape { width: 0, height: 4, hot_x: 0, hot_y: 0, rgba: vec![] }.cropped().is_none());
        let a = arrow();
        assert_eq!(a.rgba.len(), (a.width * a.height * 4) as usize);
    }
}
