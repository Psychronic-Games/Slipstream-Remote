//! Cross-platform backend: screen capture via `xcap` (DXGI/WGC on Windows,
//! ScreenCaptureKit on macOS) or our pure-Rust X11 capture on Linux, and
//! `enigo` for input.

#[cfg(not(target_os = "linux"))]
use std::time::{Duration, Instant};
use std::{sync::mpsc, thread};

use anyhow::{Context, Result, anyhow};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
#[cfg(not(target_os = "linux"))]
use slipstream_codec::{PixelFormat, RawFrame};
use slipstream_core::proto::{DisplayInfo, InputEvent, MouseButton};
#[cfg(not(target_os = "linux"))]
use xcap::Monitor;

#[cfg(not(target_os = "linux"))]
use crate::FrameSlot;
#[cfg(target_os = "windows")]
use crate::win_cursor::{current as pointer_now, draw as draw_pointer};
use crate::{Backend, FrameStream, HeldInputs, keymap, pointer::PointerSink};

// macOS capture already shows the pointer.
#[cfg(target_os = "macos")]
fn pointer_now() -> Option<()> {
    None
}
#[cfg(target_os = "macos")]
fn draw_pointer(_: &mut [u8], _: u32, _: u32, _: u32, _: (i32, i32), _: (), _: bool) {}

pub struct GenericBackend {
    displays: Vec<DisplayInfo>,
    input: mpsc::Sender<InputCmd>,
    #[cfg(target_os = "windows")]
    curtain: Option<crate::privacy::Curtain>,
    /// Capture's count of screen changes when `displays` was last listed.
    #[cfg(target_os = "linux")]
    geometry_epoch: u64,
}

/// Work for the input thread.
enum InputCmd {
    Event(DisplayInfo, InputEvent),
    /// Block (or unblock) the local keyboard and mouse: privacy mode.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    BlockLocal(bool),
}

impl GenericBackend {
    pub fn open() -> Result<Self> {
        let displays = list_displays()?;
        let (tx, rx) = mpsc::channel();
        thread::Builder::new().name("input".into()).spawn(move || input_worker(rx))?;
        Ok(Self {
            displays,
            input: tx,
            #[cfg(target_os = "windows")]
            curtain: None,
            #[cfg(target_os = "linux")]
            geometry_epoch: crate::x11::geometry_epoch(),
        })
    }
}

#[cfg(target_os = "linux")]
fn list_displays() -> Result<Vec<DisplayInfo>> {
    crate::x11::list_displays()
}

#[cfg(not(target_os = "linux"))]
fn list_displays() -> Result<Vec<DisplayInfo>> {
    let monitors = Monitor::all().context("listing monitors")?;
    let mut out: Vec<DisplayInfo> = monitors
        .iter()
        .enumerate()
        .map(|(i, m)| DisplayInfo {
            index: i as u32,
            name: m.friendly_name().or_else(|_| m.name()).unwrap_or_else(|_| format!("Display {}", i + 1)),
            width: m.width().unwrap_or(0),
            height: m.height().unwrap_or(0),
            x: m.x().unwrap_or(0),
            y: m.y().unwrap_or(0),
            primary: m.is_primary().unwrap_or(i == 0),
        })
        .collect();
    if out.is_empty() {
        return Err(anyhow!("no displays found"));
    }
    if !out.iter().any(|d| d.primary) {
        out[0].primary = true;
    }
    Ok(out)
}

impl Backend for GenericBackend {
    fn name(&self) -> &'static str {
        if cfg!(target_os = "linux") { "x11" } else { "xcap" }
    }

    fn cursor_in_video(&self) -> bool {
        // Composited by us on X11 and Windows; macOS is unverified.
        cfg!(any(target_os = "linux", target_os = "windows"))
    }

    /// Listed afresh: the backend is kept between sessions, and monitors,
    /// resolutions and docking change in between.
    fn displays(&self) -> Vec<DisplayInfo> {
        list_displays().unwrap_or_else(|_| self.displays.clone())
    }

    #[cfg(target_os = "windows")]
    fn privacy_supported(&self) -> bool {
        crate::privacy::supported()
    }

    #[cfg(target_os = "windows")]
    fn set_privacy(&mut self, on: bool, who: &str) -> Result<()> {
        if on {
            if self.curtain.is_none() {
                self.curtain = Some(crate::privacy::Curtain::show(who)?);
            }
        } else {
            self.curtain = None;
        }
        let _ = self.input.send(InputCmd::BlockLocal(on));
        Ok(())
    }

    fn capture(&mut self, display: u32, max_fps: u32) -> Result<FrameStream> {
        self.start(display, max_fps, None)
    }

    fn separate_pointer(&self) -> bool {
        // Where we draw the pointer ourselves, we can leave it out.
        cfg!(any(target_os = "linux", target_os = "windows"))
    }

    fn capture_pointer(&mut self, display: u32, max_fps: u32, pointer: PointerSink) -> Result<FrameStream> {
        self.start(display, max_fps, Some(pointer))
    }

    fn inject(&mut self, display: u32, event: InputEvent) -> Result<()> {
        // A screen changed size or place while captured: map with the new one.
        #[cfg(target_os = "linux")]
        {
            let epoch = crate::x11::geometry_epoch();
            if epoch != self.geometry_epoch {
                self.geometry_epoch = epoch;
                if let Ok(fresh) = list_displays() {
                    self.displays = fresh;
                }
            }
        }
        let d = self.displays.get(display as usize).cloned().with_context(|| format!("display {display} not found"))?;
        self.input.send(InputCmd::Event(d, event)).map_err(|_| anyhow!("input worker stopped"))
    }
}

impl GenericBackend {
    /// Starts capturing `display`. With `sink`, the pointer stays out of
    /// the frames and is reported there (X11 and Windows).
    #[cfg(target_os = "linux")]
    fn start(&mut self, display: u32, max_fps: u32, sink: Option<PointerSink>) -> Result<FrameStream> {
        // Input is mapped with this list too: keep it current.
        if let Ok(fresh) = list_displays() {
            self.displays = fresh;
        }
        let d = self.displays.get(display as usize).cloned().with_context(|| format!("display {display} not found"))?;
        crate::x11::capture(d, max_fps, sink)
    }

    #[cfg(not(target_os = "linux"))]
    fn start(&mut self, display: u32, max_fps: u32, sink: Option<PointerSink>) -> Result<FrameStream> {
        // Input is mapped with this list too: keep it current.
        if let Ok(fresh) = list_displays() {
            self.displays = fresh;
        }
        let d = self.displays.get(display as usize).cloned().with_context(|| format!("display {display} not found"))?;
        let origin = (d.x, d.y);
        #[cfg(target_os = "windows")]
        let size = (d.width, d.height);
        let index = display as usize;
        Monitor::all()?.into_iter().nth(index).with_context(|| format!("display {display} not found"))?;
        let slot = FrameSlot::new();
        let producer = slot.clone();
        let min_interval = Duration::from_secs_f64(1.0 / max_fps.clamp(1, 240) as f64);
        // Monitor handles and the recorder (an AVCaptureSession on macOS)
        // aren't Send: create them on the capture thread.
        thread::Builder::new().name("capture".into()).spawn(move || {
            #[cfg(target_os = "windows")]
            windows_capture(&producer, min_interval, origin, size, sink.as_ref());
            // macOS capture shows the pointer itself.
            #[cfg(target_os = "macos")]
            drop(sink);
            #[cfg(target_os = "macos")]
            let Some(monitor) = Monitor::all().ok().and_then(|m| m.into_iter().nth(index)) else {
                producer.fail("display disappeared");
                return;
            };
            #[cfg(target_os = "macos")]
            match monitor.video_recorder() {
                Ok((recorder, frames)) => match recorder.start() {
                    Ok(()) => {
                        if record(&producer, &frames, min_interval, origin) {
                            producer.fail("capture ended");
                        }
                        let _ = recorder.stop();
                    }
                    Err(e) => {
                        tracing::warn!("video recorder didn't start ({e}), polling screenshots");
                        poll_screenshots(&producer, &monitor, min_interval, origin);
                    }
                },
                Err(e) => {
                    tracing::warn!("video recorder unavailable ({e}), polling screenshots");
                    poll_screenshots(&producer, &monitor, min_interval, origin);
                }
            }
        })?;
        Ok(FrameStream::new(slot))
    }
}

/// Streams the recorder's frames. It only delivers frames when the picture
/// changes, and they carry no pointer. So the latest clean frame is kept,
/// and pointer moves on a still screen (and changes that arrive while
/// throttled) still go out. Returns true if the recorder stopped (on
/// Windows, a desktop switch ends DXGI duplication), false once the
/// session closed the stream.
#[cfg(target_os = "macos")]
fn record(
    producer: &FrameSlot,
    frames: &mpsc::Receiver<xcap::Frame>,
    min_interval: Duration,
    origin: (i32, i32),
) -> bool {
    let poll = (min_interval / 4).max(Duration::from_millis(4));
    let mut cadence = crate::pace::Cadence::new(min_interval);
    let mut clean = None;
    let mut dirty = false;
    let mut shown = None;
    let mut waiting = false;
    let mut pace = crate::pace::Pace::new(if cfg!(windows) { "screen capture (DXGI)" } else { "screen capture" });
    while !producer.is_closed() {
        // With a frame waiting for its beat, wake exactly then.
        let timeout = if waiting { cadence.wait().clamp(Duration::from_millis(1), poll) } else { poll };
        match frames.recv_timeout(timeout) {
            Ok(f) => {
                clean = Some(frames.try_iter().last().unwrap_or(f));
                dirty = true;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return true,
        }
        let Some(f) = &clean else { continue };
        let pointer = pointer_now();
        waiting = dirty || pointer != shown;
        if !waiting || !cadence.wait().is_zero() {
            continue;
        }
        cadence.tick();
        waiting = false;
        let last = Instant::now();
        dirty = false;
        shown = pointer;
        let mut data = producer.buffer(f.raw.len());
        data.extend_from_slice(&f.raw);
        if let Some(p) = pointer {
            draw_pointer(&mut data, f.width, f.height, f.width * 4, origin, p, false);
        }
        producer.put(RawFrame {
            width: f.width,
            height: f.height,
            stride: f.width * 4,
            format: PixelFormat::Rgba,
            data,
        });
        pace.add(last.elapsed());
    }
    false
}

/// Windows capture: DXGI duplication (fast, and free while nothing changes)
/// whenever it works; in service mode that's the normal desktop. GDI
/// screenshots on the login screen and UAC's secure desktop (which the
/// service follows and duplication can't), and while duplication is
/// unavailable. A desktop switch ends duplication, and the loop picks again.
#[cfg(target_os = "windows")]
fn windows_capture(
    producer: &FrameSlot,
    min_interval: Duration,
    origin: (i32, i32),
    size: (u32, u32),
    sink: Option<&PointerSink>,
) {
    let normal_desktop = || !crate::windesk::following() || crate::windesk::on_default_desktop();
    let (mut failures, mut try_dxgi_at) = (0u32, Instant::now());
    while !producer.is_closed() {
        crate::windesk::follow();
        if Instant::now() >= try_dxgi_at && normal_desktop() {
            match crate::win_dxgi::Duplication::new(origin.0, origin.1) {
                Ok(mut dup) => {
                    failures = 0;
                    tracing::info!("screen capture: DXGI duplication");
                    // After a desktop switch the viewer still shows the old
                    // desktop until something changes: send it as it is.
                    if crate::windesk::following() {
                        gdi_once(producer, origin, size, sink);
                    }
                    if !dxgi_frames(producer, &mut dup, min_interval, origin, size, sink) {
                        return;
                    }
                    tracing::info!("screen capture: duplication ended (desktop switch or display change)");
                    continue;
                }
                Err(e) => {
                    failures += 1;
                    let wait = if failures < 5 { Duration::from_secs(2) } else { Duration::from_secs(60) };
                    tracing::info!("screen capture: DXGI duplication unavailable ({e:#}), using GDI");
                    try_dxgi_at = Instant::now() + wait;
                }
            }
        }
        if !gdi_until(producer, min_interval, origin, size, sink, || Instant::now() >= try_dxgi_at && normal_desktop())
        {
            return;
        }
    }
}

/// The pointer for a frame: with a `sink` it's reported there and stays out
/// of the picture (`None`); otherwise it's the one to draw.
#[cfg(target_os = "windows")]
fn pointer_for_frame(
    sink: Option<&PointerSink>,
    origin: (i32, i32),
    size: (u32, u32),
) -> Option<crate::win_cursor::Pointer> {
    let pointer = pointer_now();
    let Some(sink) = sink else { return pointer };
    match pointer {
        Some(p) => {
            let at = p.on_screen(origin, size);
            sink.set(at, p.key(), || crate::win_cursor::shape(p));
        }
        None => sink.gone(),
    }
    None
}

/// Streams duplicated frames. Duplication delivers a picture only when it
/// changes, without the pointer: the latest clean picture is kept, and
/// pointer moves on a still screen go out too (or, with a `sink`, are
/// reported there without a frame). True once duplication ended, false
/// when the session closed the stream.
#[cfg(target_os = "windows")]
fn dxgi_frames(
    producer: &FrameSlot,
    dup: &mut crate::win_dxgi::Duplication,
    min_interval: Duration,
    origin: (i32, i32),
    screen: (u32, u32),
    sink: Option<&PointerSink>,
) -> bool {
    let poll = (min_interval / 4).max(Duration::from_millis(4));
    let mut cadence = crate::pace::Cadence::new(min_interval);
    let mut size = None;
    let mut dirty = false;
    let mut shown = None;
    let mut waiting = false;
    let mut pace = crate::pace::Pace::new("screen capture (DXGI)");
    while !producer.is_closed() {
        // With a frame waiting for its beat, wake exactly then.
        let timeout = if waiting { cadence.wait().clamp(Duration::from_millis(1), poll) } else { poll };
        match dup.next(timeout.as_millis().max(1) as u32) {
            Ok(Some(s)) => {
                size = Some(s);
                dirty = true;
            }
            Ok(None) => {}
            Err(_) => return true,
        }
        let pointer = pointer_for_frame(sink, origin, screen);
        let Some((w, h)) = size else { continue };
        waiting = dirty || pointer != shown;
        if !waiting || !cadence.wait().is_zero() {
            continue;
        }
        cadence.tick();
        waiting = false;
        let last = Instant::now();
        dirty = false;
        shown = pointer;
        // Read straight from the graphics card's copy into the frame sent.
        let mut data = producer.buffer(w as usize * h as usize * 4);
        if dup.read(&mut data).is_err() {
            producer.reuse(data);
            return true;
        }
        if let Some(p) = pointer {
            draw_pointer(&mut data, w, h, w * 4, origin, p, true);
        }
        producer.put(RawFrame { width: w, height: h, stride: w * 4, format: PixelFormat::Bgra, data });
        pace.add(dup.last_copy + last.elapsed());
    }
    false
}

/// One GDI frame of the screen as it is now.
#[cfg(target_os = "windows")]
fn gdi_once(producer: &FrameSlot, origin: (i32, i32), (w, h): (u32, u32), sink: Option<&PointerSink>) {
    let Some(mut gdi) = crate::win_gdi::GdiCapture::new(origin.0, origin.1, w, h) else { return };
    let mut data = producer.buffer(w as usize * h as usize * 4);
    if gdi.grab(&mut data) {
        if let Some(p) = pointer_for_frame(sink, origin, (w, h)) {
            draw_pointer(&mut data, w, h, w * 4, origin, p, true);
        }
        producer.put(RawFrame { width: w, height: h, stride: w * 4, format: PixelFormat::Bgra, data });
    }
}

/// GDI capture following the input desktop, until `switch` says to try
/// something else (true) or the stream closes or fails (false).
#[cfg(target_os = "windows")]
fn gdi_until(
    producer: &FrameSlot,
    min_interval: Duration,
    origin: (i32, i32),
    size: (u32, u32),
    sink: Option<&PointerSink>,
    switch: impl Fn() -> bool,
) -> bool {
    let mut gdi: Option<crate::win_gdi::GdiCapture> = None;
    let mut failures = 0;
    let mut pace = crate::pace::Pace::new("screen capture (GDI)");
    let mut checked = Instant::now();
    // The last picture sent: GDI hands over the screen whether it changed
    // or not, and an unchanged one isn't sent again (as with DXGI), so a
    // still screen costs no encoding or bandwidth. The encoder keeps the
    // last frame for keyframes.
    let mut previous: Vec<u8> = Vec::new();
    while !producer.is_closed() {
        let t = Instant::now();
        if crate::windesk::follow() {
            gdi = None; // its screen DC belongs to the old desktop
        }
        if checked.elapsed() >= Duration::from_millis(500) {
            checked = Instant::now();
            if switch() {
                return true;
            }
        }
        if gdi.is_none() {
            gdi = crate::win_gdi::GdiCapture::new(origin.0, origin.1, size.0, size.1);
        }
        let (w, h) = size;
        let mut data = producer.buffer(w as usize * h as usize * 4);
        if gdi.as_mut().is_some_and(|g| g.grab(&mut data)) {
            failures = 0;
            if let Some(p) = pointer_for_frame(sink, origin, size) {
                draw_pointer(&mut data, w, h, w * 4, origin, p, true);
            }
            if data != previous {
                previous.clear();
                previous.extend_from_slice(&data);
                producer.put(RawFrame { width: w, height: h, stride: w * 4, format: PixelFormat::Bgra, data });
            } else {
                // Unchanged: the buffer goes back to the pool (dropping it
                // allocated a whole new screen's worth on the next poll).
                producer.reuse(data);
            }
            pace.add(t.elapsed());
        } else {
            producer.reuse(data);
            // A desktop switch can fail a few captures; keep trying a while.
            gdi = None;
            failures += 1;
            if failures > 50 {
                producer.fail("screen capture failed");
                return false;
            }
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        if let Some(rest) = min_interval.checked_sub(t.elapsed()) {
            thread::sleep(rest);
        }
    }
    false
}

/// Fallback: polls screenshots at the frame rate.
#[cfg(target_os = "macos")]
fn poll_screenshots(producer: &FrameSlot, monitor: &Monitor, min_interval: Duration, origin: (i32, i32)) {
    let mut failures = 0;
    while !producer.is_closed() {
        let t = Instant::now();
        match monitor.capture_image() {
            Ok(img) => {
                let (w, h) = img.dimensions();
                let mut data = img.into_raw();
                if let Some(p) = pointer_now() {
                    draw_pointer(&mut data, w, h, w * 4, origin, p, false);
                }
                producer.put(RawFrame { width: w, height: h, stride: w * 4, format: PixelFormat::Rgba, data });
            }
            Err(e) => {
                // A desktop switch (UAC prompt, login screen) can fail a
                // few captures; keep trying for a while in service mode.
                failures += 1;
                if failures > 50 {
                    producer.fail(format!("screenshot failed: {e}"));
                    return;
                }
                thread::sleep(Duration::from_millis(100));
                continue;
            }
        }
        failures = 0;
        if let Some(rest) = min_interval.checked_sub(t.elapsed()) {
            thread::sleep(rest);
        }
    }
}

fn input_worker(rx: mpsc::Receiver<InputCmd>) {
    let mut enigo = match Enigo::new(&Settings::default()) {
        Ok(e) => e,
        Err(e) => {
            tracing::error!("input injection unavailable: {e}");
            return;
        }
    };
    let mut held = HeldInputs::default();
    let mut wheel = (0.0f32, 0.0f32);
    let mut refused = false;
    let mut last_display = None;
    while let Ok(cmd) = rx.recv() {
        let (display, event) = match cmd {
            InputCmd::Event(d, e) => (d, e),
            InputCmd::BlockLocal(on) => {
                // Only an elevated process may (the service's host is SYSTEM);
                // otherwise the local user can still type, but sees the curtain.
                #[cfg(target_os = "windows")]
                {
                    crate::windesk::follow();
                    // SAFETY: plain call; the blocking thread's own SendInput still works.
                    let ok = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::BlockInput(on as i32) } != 0;
                    tracing::info!(on, ok, "local input blocking");
                }
                let _ = on;
                continue;
            }
        };
        // Service mode: inject on whichever desktop has input (login screen,
        // UAC prompt), and turn Ctrl+Alt+Del into the real thing.
        #[cfg(target_os = "windows")]
        {
            crate::windesk::follow();
            if let InputEvent::Key { code, down: true } = &event
                && code == "Delete"
                && crate::windesk::following()
                && ["ControlLeft", "ControlRight"].iter().any(|k| held.key_down(k))
                && ["AltLeft", "AltRight"].iter().any(|k| held.key_down(k))
                && crate::windesk::request_sas()
            {
                continue;
            }
        }
        for ev in held.process(event) {
            match apply(&mut enigo, &display, ev, &mut wheel) {
                // Once per run of refusals, not per mouse move.
                Err(e) if !refused => {
                    refused = true;
                    tracing::warn!(
                        "Windows refused the remote input ({e}): the window in front is probably running as administrator, which only the Slipstream service can control"
                    );
                }
                Err(_) => {}
                Ok(()) => refused = false,
            }
        }
        last_display = Some(display);
    }
    // Session over: never leave keys or buttons stuck down.
    if let Some(display) = last_display {
        for ev in held.release_all() {
            let _ = apply(&mut enigo, &display, ev, &mut wheel);
        }
    }
}

fn apply(enigo: &mut Enigo, d: &DisplayInfo, ev: InputEvent, wheel: &mut (f32, f32)) -> Result<()> {
    match ev {
        InputEvent::MouseMove { x, y } => {
            let px = d.x + (x.clamp(0.0, 1.0) * d.width.saturating_sub(1) as f32).round() as i32;
            let py = d.y + (y.clamp(0.0, 1.0) * d.height.saturating_sub(1) as f32).round() as i32;
            enigo.move_mouse(px, py, Coordinate::Abs)?;
        }
        InputEvent::MouseButton { button, down } => {
            let b = match button {
                MouseButton::Left => Button::Left,
                MouseButton::Right => Button::Right,
                MouseButton::Middle => Button::Middle,
                MouseButton::Back => Button::Back,
                MouseButton::Forward => Button::Forward,
            };
            enigo.button(b, if down { Direction::Press } else { Direction::Release })?;
        }
        InputEvent::Wheel { dx, dy } => {
            // Accumulate fractional (touchpad) scrolling into whole notches.
            wheel.0 += dx;
            wheel.1 += dy;
            let (sx, sy) = (wheel.0.trunc() as i32, wheel.1.trunc() as i32);
            wheel.0 -= sx as f32;
            wheel.1 -= sy as f32;
            // Protocol: positive = up/left; enigo: positive = down/right.
            if sy != 0 {
                enigo.scroll(-sy, Axis::Vertical)?;
            }
            if sx != 0 {
                enigo.scroll(-sx, Axis::Horizontal)?;
            }
        }
        InputEvent::Key { code, down } => {
            let Some(k) = keymap::lookup(&code) else { return Ok(()) };
            #[cfg(target_os = "windows")]
            let (raw, valid) = (k.win, k.win != 0);
            #[cfg(target_os = "macos")]
            let (raw, valid) = (k.mac, k.mac != 0xffff);
            #[cfg(target_os = "linux")]
            let (raw, valid) = (k.xkb, k.xkb != 0);
            if valid {
                enigo.raw(raw, if down { Direction::Press } else { Direction::Release })?;
            }
        }
        InputEvent::ReleaseAll => {}
        // Characters as such (Unicode input on Windows and macOS, keysyms on X11).
        InputEvent::Text(text) => enigo.text(&text)?,
    }
    Ok(())
}
