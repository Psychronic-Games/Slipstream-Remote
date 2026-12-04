//! Even frame pacing on the viewer: a small, adaptive playout buffer.
//!
//! Frames leave the host at an even pace (each carries the time it was
//! captured) but arrive unevenly: the network delays some packets more
//! than others, and a host encoding on its processor takes longer over
//! some frames. Shown the moment they arrive, motion speeds up and slows
//! down many times a second, which reads as stutter even at a full frame
//! rate. So each frame is shown at its capture time plus a fixed delay:
//! the shortest trip seen lately, plus a margin that covers most of the
//! recent lateness. On a steady link the margin is next to nothing; on an
//! uneven one it grows to a few milliseconds, at most [`MAX_MARGIN`].
//! Frames later than that are shown at once. Acknowledgements don't wait:
//! the host's view of the link is unchanged.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// The most a frame is ever held back.
pub(crate) const MAX_MARGIN: Duration = Duration::from_millis(50);
/// How long the shortest trip is remembered (two halves of this): the two
/// computers' clocks drift apart, and routes change.
const BASE_WINDOW: Duration = Duration::from_secs(10);
/// Frames whose lateness sets the margin (about two seconds of motion).
const SAMPLES: usize = 120;
/// A jump this big in a frame's trip is a new stream (its clock starts
/// again), not lateness.
const RESET_US: i64 = 1_000_000;

pub(crate) struct Playout {
    origin: Instant,
    /// Shortest trip (arrival minus capture time, µs) in the current and
    /// the previous half window.
    base: [Option<i64>; 2],
    base_started: Instant,
    late: VecDeque<i64>,
    margin_us: f64,
    last_shown: Option<Instant>,
    enabled: bool,
}

impl Playout {
    pub(crate) fn new() -> Self {
        Self::with(std::env::var_os("SLIPSTREAM_NO_SMOOTHING").is_none())
    }

    fn with(enabled: bool) -> Self {
        let now = Instant::now();
        Self {
            origin: now,
            base: [None, None],
            base_started: now,
            late: VecDeque::with_capacity(SAMPLES),
            margin_us: 0.0,
            last_shown: None,
            enabled,
        }
    }

    /// The margin in use, for the statistics.
    pub(crate) fn margin(&self) -> Duration {
        Duration::from_micros(self.margin_us as u64)
    }

    /// When to show a frame captured at `timestamp_us` (the host's clock)
    /// that arrived, decoded, at `arrived`. Never before `arrived`, never
    /// more than [`MAX_MARGIN`] after it, never before the frame before.
    pub(crate) fn schedule(&mut self, timestamp_us: u64, arrived: Instant) -> Instant {
        if !self.enabled {
            return arrived;
        }
        let trip = arrived.saturating_duration_since(self.origin).as_micros() as i64 - timestamp_us as i64;
        if self.base().is_some_and(|base| (trip - base).abs() > RESET_US) {
            self.base = [None, None];
            self.late.clear();
            self.margin_us = 0.0;
            self.base_started = arrived;
        }
        if arrived.saturating_duration_since(self.base_started) > BASE_WINDOW / 2 {
            self.base = [None, self.base[0]];
            self.base_started = arrived;
        }
        self.base[0] = Some(self.base[0].map_or(trip, |b| b.min(trip)));
        let base = self.base().unwrap_or(trip);
        let late = trip - base;
        if self.late.len() == SAMPLES {
            self.late.pop_front();
        }
        self.late.push_back(late);

        // Most of the recent lateness (19 frames in 20), reached quickly
        // when frames start coming late and given up slowly: a margin that
        // followed every quiet second would itself be uneven.
        let mut sorted: Vec<i64> = self.late.iter().copied().collect();
        sorted.sort_unstable();
        let wanted =
            (sorted[(sorted.len() * 95 / 100).min(sorted.len() - 1)] as f64).min(MAX_MARGIN.as_micros() as f64);
        self.margin_us += (wanted - self.margin_us) * if wanted > self.margin_us { 0.25 } else { 0.02 };

        let due = late as f64 - self.margin_us;
        let mut show = if due >= 0.0 { arrived } else { arrived + Duration::from_micros((-due) as u64) };
        if let Some(last) = self.last_shown {
            show = show.max(last);
        }
        show = show.min(arrived + MAX_MARGIN);
        self.last_shown = Some(show);
        show
    }

    fn base(&self) -> Option<i64> {
        match self.base {
            [Some(a), Some(b)] => Some(a.min(b)),
            [a, b] => a.or(b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames captured every `every_ms`, each arriving `trip(n)` ms later:
    /// the intervals between showing them, in ms.
    fn shown(playout: &mut Playout, frames: u64, every_ms: u64, trip: impl Fn(u64) -> u64) -> Vec<f64> {
        let start = playout.origin + Duration::from_secs(1);
        let mut times = Vec::new();
        for n in 0..frames {
            let captured = n * every_ms * 1000;
            let arrived = start + Duration::from_micros(captured + trip(n) * 1000);
            let show = playout.schedule(captured, arrived);
            assert!(show >= arrived && show <= arrived + MAX_MARGIN);
            times.push(show);
        }
        times.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect()
    }

    fn unevenness(intervals: &[f64]) -> f64 {
        let mean = intervals.iter().sum::<f64>() / intervals.len() as f64;
        (intervals.iter().map(|i| (i - mean).powi(2)).sum::<f64>() / intervals.len() as f64).sqrt()
    }

    #[test]
    fn a_steady_link_adds_no_delay() {
        let mut playout = Playout::with(true);
        let intervals = shown(&mut playout, 300, 16, |_| 30);
        assert!(playout.margin() < Duration::from_millis(1));
        assert!(unevenness(&intervals) < 0.01);
    }

    #[test]
    fn uneven_arrivals_are_shown_evenly() {
        // Every third frame 12 ms late, every seventh 6 ms: at 60 fps that
        // swings the pace between 4 and 28 ms a frame.
        let trip = |n: u64| 30 + if n.is_multiple_of(3) { 12 } else { 0 } + if n.is_multiple_of(7) { 6 } else { 0 };
        let raw = shown(&mut Playout::with(false), 400, 16, trip);
        let mut playout = Playout::with(true);
        let smooth = shown(&mut playout, 400, 16, trip);
        assert!(unevenness(&raw) > 5.0, "the arrivals are uneven: {}", unevenness(&raw));
        // Once the margin has been learned (the first second).
        assert!(unevenness(&smooth[60..]) < 1.0, "shown evenly: {}", unevenness(&smooth[60..]));
        assert!(playout.margin() >= Duration::from_millis(11) && playout.margin() <= Duration::from_millis(19));
    }

    #[test]
    fn a_stall_is_not_waited_for() {
        let mut playout = Playout::with(true);
        // One frame in forty arrives 400 ms late: shown at once, and the
        // margin stays small for the others.
        shown(&mut playout, 400, 16, |n| 30 + if n % 40 == 39 { 400 } else { 0 });
        assert!(playout.margin() < Duration::from_millis(5), "{:?}", playout.margin());
    }

    #[test]
    fn a_new_stream_starts_again() {
        let mut playout = Playout::with(true);
        shown(&mut playout, 100, 16, |n| 30 + (n % 2) * 10);
        // The host's clock restarts (a new pipeline): no half-minute wait.
        let arrived = playout.origin + Duration::from_secs(60);
        assert_eq!(playout.schedule(0, arrived), arrived);
        assert!(playout.margin() < Duration::from_millis(1));
    }

    #[test]
    fn it_can_be_turned_off() {
        let mut playout = Playout::with(false);
        let arrived = playout.origin + Duration::from_millis(500);
        assert_eq!(playout.schedule(123, arrived), arrived);
    }
}
