//! The frame pacing the three ways of running ticks share (the window's loop, the ticks beside the drawing and the simulation thread):
//! how much time a frame may owe, what a tick is expected to cost, what the drawing is taught to hide and when a tick is counted
//! (SPEC-044). A stalled frame (the autosave, a tick of the `pool tuner`'s probe, the machine) must not leave a burst of ticks that
//! the time panel reads as speed: the time of a stall is lost, as in the game (`Time.maximumDeltaTime = Time.fixedDeltaTime`).

/// A frame may owe this many times what the recent frames took (more is a stall).
pub const STALL_FACTOR: f64 = 2.0;
/// ...but never less than this many seconds (a jittery frame of a 30 Hz game is not a stall).
pub const DEBT_FLOOR_SECS: f64 = 0.05;
/// ...nor more than this (the old clamp of one frame).
pub const DEBT_CEIL_SECS: f64 = 0.25;
/// The frame time assumed before any frame has been seen.
const FIRST_FRAME_SECS: f64 = 1.0 / 30.0;
/// This many stalled frames in a row are not a stall but the new speed of the frames.
const STALL_RUN_ADOPTED: u32 = 3;
/// The most the drawing may be taught to hide (the room a batch of ticks gets beyond a frame of the minimum FPS).
pub const OVERLAP_HIDDEN_CEILING_SECS: f64 = 0.25;
/// A sample of the drawing this many times the learned one (and 50 ms more) is a stall, not the display.
const HIDDEN_STALL_FACTOR: f64 = 3.0;
const HIDDEN_STALL_MARGIN_SECS: f64 = 0.05;

/// The length of each frame of the window, read on the monotonic clock (SPEC-051). macroquad's `get_frame_time` is a difference of
/// `SystemTime` (the wall clock, which the system may correct) taken before the buffers are swapped, so it can be negative, zero or
/// a jump; the pacing, the time panel's windows and the debt all run on this one instead, and `wall_time` is then the real time elapsed.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameClock {
    last: Option<std::time::Instant>,
}

impl FrameClock {
    /// Seconds since the previous call (a frame of 1/60 s the first time).
    pub fn lap(&mut self) -> f64 {
        self.lap_at(std::time::Instant::now())
    }

    /// [`FrameClock::lap`] at the instant `now` (tests).
    pub fn lap_at(&mut self, now: std::time::Instant) -> f64 {
        let dt = self
            .last
            .map_or(1.0 / 60.0, |last| now.saturating_duration_since(last).as_secs_f64());
        self.last = Some(now);
        dt
    }
}

/// What the recent frames took: the debt one frame may leave is bounded by it.
#[derive(Clone, Debug, Default)]
pub struct FramePace {
    typical: f64,
    stalled_run: u32,
}

impl FramePace {
    /// Tests: the frames of `secs` are the ordinary ones (a model machine whose frames are long owes all of their time).
    #[cfg(test)]
    pub fn adopt(&mut self, secs: f64) {
        self.typical = secs;
        self.stalled_run = 0;
    }

    /// The real seconds of `frame_dt` that the simulation owes: all of an ordinary frame, a few frames' worth of a stalled one.
    /// A frame rate that really fell (3 frames in a row over the bound) becomes the new ordinary.
    pub fn debt_secs(&mut self, frame_dt: f64) -> f64 {
        let dt = if frame_dt.is_finite() {
            frame_dt.clamp(0.0, DEBT_CEIL_SECS)
        } else {
            0.0
        };
        let typical = if self.typical > 0.0 {
            self.typical
        } else {
            FIRST_FRAME_SECS
        };
        let cap = (STALL_FACTOR * typical).clamp(DEBT_FLOOR_SECS, DEBT_CEIL_SECS);
        if dt <= cap {
            self.typical = if self.typical > 0.0 {
                0.9 * self.typical + 0.1 * dt.max(1e-4)
            } else {
                dt.max(1e-4)
            };
            self.stalled_run = 0;
            return dt;
        }
        self.stalled_run += 1;
        if self.stalled_run >= STALL_RUN_ADOPTED {
            self.typical = dt;
            self.stalled_run = 0;
            return dt;
        }
        cap
    }
}

/// The average cost of a tick after one that took `took` seconds: it rises quickly and falls slowly, so that the room of a batch is
/// never counted on a cost that is lower than the ticks have lately had (`0.7 old + 0.3 new` stayed behind after an expensive tick).
#[must_use]
pub fn next_tick_cost(old: f64, took: f64) -> f64 {
    if old <= 0.0 {
        took
    } else if took > old {
        0.3 * old + 0.7 * took
    } else {
        0.95 * old + 0.05 * took
    }
}

/// The drawing-and-display time learned (`hidden`) after a frame whose ticks ran beside `beside` seconds of it. A frame that stalled (many
/// times the learned time) teaches nothing, unless it is the third in a row: then the display really is that slow (a window made bigger).
/// `stalled_run` counts the frames in a row that were left out.
#[must_use]
pub fn learn_hidden(hidden: f64, beside: f64, stalled_run: &mut u32) -> f64 {
    let beside = beside.clamp(0.0, OVERLAP_HIDDEN_CEILING_SECS);
    if hidden <= 0.0 {
        *stalled_run = 0;
        return beside;
    }
    if beside > HIDDEN_STALL_FACTOR * hidden + HIDDEN_STALL_MARGIN_SECS {
        *stalled_run += 1;
        if *stalled_run < STALL_RUN_ADOPTED {
            return hidden;
        }
    }
    *stalled_run = 0;
    if beside > hidden {
        0.5 * hidden + 0.5 * beside
    } else {
        0.8 * hidden + 0.2 * beside
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_clock_is_monotonic_and_never_negative() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut clock = FrameClock::default();
        assert_eq!(clock.lap_at(start), 1.0 / 60.0);
        let dt = clock.lap_at(start + Duration::from_millis(20));
        assert!((dt - 0.02).abs() < 1e-9);
        // An instant before the last one (the clock cannot go back, but the guard must hold) reads zero, not a negative frame.
        assert_eq!(clock.lap_at(start), 0.0);
    }

    #[test]
    fn a_frame_time_that_is_not_a_time_owes_nothing_and_leaves_the_pace_alone() {
        let mut pace = FramePace::default();
        pace.adopt(1.0 / 60.0);
        for bad in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
            assert_eq!(pace.debt_secs(bad), 0.0, "{bad}");
        }
        assert_eq!(pace.debt_secs(1.0 / 60.0), 1.0 / 60.0);
    }

    #[test]
    fn an_ordinary_frame_owes_all_of_its_time() {
        let mut pace = FramePace::default();
        for _ in 0..200 {
            assert_eq!(pace.debt_secs(1.0 / 60.0), 1.0 / 60.0);
        }
        // Jitter of a frame and a half is not a stall.
        assert_eq!(pace.debt_secs(0.025), 0.025);
    }

    #[test]
    fn a_stalled_frame_owes_a_couple_of_frames_not_its_whole_time() {
        let mut pace = FramePace::default();
        for _ in 0..200 {
            pace.debt_secs(1.0 / 60.0);
        }
        let owed = pace.debt_secs(0.25);
        assert!(owed <= 0.05, "owed {owed}");
        // The frames after it are ordinary again.
        assert_eq!(pace.debt_secs(1.0 / 60.0), 1.0 / 60.0);
    }

    #[test]
    fn frames_that_stay_slow_become_the_ordinary() {
        let mut pace = FramePace::default();
        for _ in 0..100 {
            pace.debt_secs(1.0 / 60.0);
        }
        let owed: Vec<f64> = (0..6).map(|_| pace.debt_secs(0.2)).collect();
        assert!(owed[0] <= 0.05 && owed[1] <= 0.05, "{owed:?}");
        assert!(owed[2..].iter().all(|owed| *owed == 0.2), "{owed:?}");
    }

    #[test]
    fn the_cost_of_a_tick_rises_fast_and_falls_slowly() {
        assert_eq!(next_tick_cost(0.0, 0.01), 0.01);
        let up = next_tick_cost(0.01, 0.05);
        assert!(up > 0.03, "{up}");
        let down = next_tick_cost(0.05, 0.01);
        assert!(down > 0.045, "{down}");
    }

    #[test]
    fn a_stalled_frame_does_not_teach_the_drawing_time() {
        let mut run = 0;
        let mut hidden = 0.0;
        for _ in 0..50 {
            hidden = learn_hidden(hidden, 0.008, &mut run);
        }
        let after = learn_hidden(hidden, 0.5, &mut run);
        assert_eq!(after, hidden);
        // A display that really is slow is learned from the third frame in a row.
        let mut slow = hidden;
        for _ in 0..3 {
            slow = learn_hidden(slow, 0.2, &mut run);
        }
        assert!(slow > 0.05, "{slow}");
    }
}
