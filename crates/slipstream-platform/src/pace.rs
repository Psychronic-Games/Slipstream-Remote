//! Pace of the host's video pipeline stages (capture, encoding, waiting):
//! logged now and then, so a slow stage shows in the log (the service's is
//! readable from Config), and kept live for the viewer to ask for.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

/// Each stage's latest figures: (name, frames a second, ms per frame, when).
static LIVE: Mutex<Vec<(&'static str, f32, f32, Instant)>> = Mutex::new(Vec::new());

/// The stages that reported in the last few seconds: (name, frames a
/// second, milliseconds per frame).
pub fn live() -> Vec<(String, f32, f32)> {
    let live = LIVE.lock().unwrap();
    live.iter().filter(|s| s.3.elapsed() < Duration::from_secs(5)).map(|s| (s.0.to_string(), s.1, s.2)).collect()
}

struct Window {
    since: Instant,
    frames: u32,
    busy: Duration,
}

impl Window {
    fn new() -> Self {
        Self { since: Instant::now(), frames: 0, busy: Duration::ZERO }
    }

    fn add(&mut self, took: Duration) {
        self.frames += 1;
        self.busy += took;
    }

    /// (frames a second, ms per frame) once `span` has passed.
    fn take(&mut self, span: Duration) -> Option<(f32, f32)> {
        let elapsed = self.since.elapsed();
        if elapsed < span {
            return None;
        }
        let r =
            (self.frames as f32 / elapsed.as_secs_f32(), self.busy.as_secs_f32() * 1000.0 / self.frames.max(1) as f32);
        *self = Self::new();
        Some(r)
    }
}

/// One stage's pace.
pub struct Pace {
    what: &'static str,
    log: Window,
    live: Window,
}

impl Pace {
    pub fn new(what: &'static str) -> Self {
        Self { what, log: Window::new(), live: Window::new() }
    }

    /// The stage's name.
    pub fn what(&self) -> &'static str {
        self.what
    }

    /// One frame that took `took` in this stage.
    pub fn add(&mut self, took: Duration) {
        self.log.add(took);
        self.live.add(took);
        if let Some((fps, ms)) = self.live.take(Duration::from_secs(2)) {
            let mut live = LIVE.lock().unwrap();
            live.retain(|s| s.0 != self.what);
            live.push((self.what, fps, ms, Instant::now()));
        }
        if let Some((fps, ms)) = self.log.take(Duration::from_secs(30)) {
            tracing::info!("{}: {fps:.1} frames a second, {ms:.1} ms each", self.what);
        }
    }
}

/// An even frame clock: frames go out on a steady beat of `interval`, not
/// "some time after the last one".
///
/// The old gates let a frame through once 80% (capture) or 90% (encoding)
/// of the interval had passed since the last. Whatever woke the thread (a
/// changed screen, a pointer poll, a coarse system timer) then set the
/// pace: frames 13 to 21 ms apart at "60 a second", more than 60 of them
/// in a busy second, and motion that visibly sped up and slowed down.
///
/// While frames keep coming each is due exactly one interval after the
/// last was due, so a slightly late one doesn't push the rest back. After
/// a pause (a still screen, a full link) the first frame goes at once and
/// the beat starts again from it.
#[derive(Debug, Clone)]
pub struct Cadence {
    interval: Duration,
    due: Instant,
}

impl Cadence {
    pub fn new(interval: Duration) -> Self {
        Self { interval, due: Instant::now() }
    }

    pub fn set_interval(&mut self, interval: Duration) {
        self.interval = interval;
    }

    /// How long until the next frame may go (zero: now).
    pub fn wait(&self) -> Duration {
        self.wait_at(Instant::now())
    }

    fn wait_at(&self, now: Instant) -> Duration {
        self.due.saturating_duration_since(now)
    }

    /// A frame goes now: sets when the next is due.
    pub fn tick(&mut self) {
        self.tick_at(Instant::now());
    }

    fn tick_at(&mut self, now: Instant) {
        // On the beat (or a little late): keep it. Much later, the beat was
        // lost to a pause or a slow frame: start again from here, without a
        // short interval to catch up.
        let late = now.saturating_duration_since(self.due);
        self.due = if late <= self.interval / 4 { self.due + self.interval } else { now + self.interval };
    }
}

/// While held, short waits on Windows are accurate to a millisecond. By
/// default they round up to the system timer's 15.6 ms: a pointer polled
/// "every 4 ms" was read 64 times a second, out of step with the frames,
/// and sleeps before a frame overshot by most of a frame. Nothing to do on
/// other systems.
pub struct FineTimers(());

impl FineTimers {
    pub fn hold() -> Self {
        #[cfg(windows)]
        // SAFETY: plain call; paired with timeEndPeriod in Drop.
        unsafe {
            windows_sys::Win32::Media::timeBeginPeriod(1);
        }
        Self(())
    }
}

impl Drop for FineTimers {
    fn drop(&mut self) {
        #[cfg(windows)]
        // SAFETY: ends the period begun in `hold`.
        unsafe {
            windows_sys::Win32::Media::timeEndPeriod(1);
        }
    }
}

#[cfg(test)]
mod cadence_tests {
    use super::*;

    #[test]
    fn frames_keep_an_even_beat_and_a_pause_starts_it_again() {
        let interval = Duration::from_millis(16);
        let mut c = Cadence::new(interval);
        let start = c.due;
        assert_eq!(c.wait_at(start), Duration::ZERO, "the first frame goes at once");
        c.tick_at(start);
        assert_eq!(c.wait_at(start + Duration::from_millis(5)), Duration::from_millis(11), "never early");
        // A frame 3 ms late doesn't move the next one.
        c.tick_at(start + Duration::from_millis(19));
        assert_eq!(c.due, start + interval * 2);
        // After a pause the beat starts from the frame that ended it.
        let later = start + Duration::from_millis(500);
        assert_eq!(c.wait_at(later), Duration::ZERO);
        c.tick_at(later);
        assert_eq!(c.due, later + interval);
        // A slow frame (well past due) isn't followed by a short interval.
        c.tick_at(later + interval + Duration::from_millis(10));
        assert_eq!(c.due, later + interval * 2 + Duration::from_millis(10));
    }
}
