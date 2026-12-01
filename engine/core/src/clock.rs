//! Sync clock: a smooth, steady media time for the motion loop, locked to mpv.
//!
//! mpv reports its position once per video frame (every 33 ms at 30 fps), so reading it
//! directly would move the device in steps. The clock runs on its own between reports
//! and is nudged toward mpv's time on every report, so it never jumps during normal play.
//! A seek, a pause or a large disagreement re-anchors it immediately.

/// What the player reports at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MediaSample {
    /// mpv's playback position, milliseconds.
    pub time_ms: f64,
    /// Playing (not paused, not ended, file loaded).
    pub playing: bool,
    /// Changes on every seek or file load.
    pub seek_count: u64,
    /// Playback speed (1.0 = normal).
    pub speed: f64,
}

#[derive(Debug, Clone)]
pub struct SyncClock {
    /// Media time at `last_now`.
    media: f64,
    last_now: f64,
    last_speed: f64,
    /// How far the reports are from the clock on the whole; taken in little by little.
    drift: f64,
    /// Since when every report has been far off, and on which side.
    off: Option<(f64, f64)>,
    last_reported: f64,
    last_seek: u64,
    playing: bool,
    started: bool,
}

/// Reports this far off that stay so for `SURE_MS` aren't jitter: the clock takes mpv's time.
pub const RESYNC_MS: f64 = 120.0;
const SURE_MS: f64 = 300.0;
/// Beyond this it does so at once. (A covered window reports in bursts, up to 190 ms off either way.)
const FAR_MS: f64 = 400.0;
/// How much one report counts.
const PULL: f64 = 0.1;
/// Corrections change the clock's speed by at most this share, so it never stops or goes back.
const SLEW: f64 = 0.1;

impl Default for SyncClock {
    fn default() -> Self {
        SyncClock {
            media: 0.0,
            last_now: 0.0,
            last_speed: 1.0,
            drift: 0.0,
            off: None,
            last_reported: f64::NAN,
            last_seek: 0,
            playing: false,
            started: false,
        }
    }
}

impl SyncClock {
    pub fn new() -> SyncClock {
        SyncClock::default()
    }

    fn take(&mut self, time: f64) {
        self.media = time;
        self.drift = 0.0;
        self.off = None;
    }

    /// Media time (ms) now. `now_ms` is a monotonic wall clock.
    /// Returns `(time, jumped)`: `jumped` is true when the clock re-anchored (seek, resume,
    /// large drift), which the motion side treats like a seek.
    pub fn update(&mut self, now_ms: f64, s: MediaSample) -> (f64, bool) {
        let speed = if s.speed.is_finite() && s.speed > 0.0 {
            s.speed
        } else {
            1.0
        };
        let step = (now_ms - self.last_now).max(0.0) * self.last_speed;
        let mut jumped = false;

        if !self.started || s.seek_count != self.last_seek || !s.playing || !self.playing {
            // Seek, load, pause or resume: take mpv's time as-is.
            jumped =
                self.started && (s.seek_count != self.last_seek || (s.playing && !self.playing));
            self.take(s.time_ms);
            self.started = true;
        } else {
            let c = (self.drift * (step / 150.0).min(1.0)).clamp(-step * SLEW, step * SLEW);
            self.media += step + c;
            self.drift -= c;
            if s.time_ms != self.last_reported {
                // A new report while playing.
                let error = s.time_ms - self.media;
                self.drift += (error - self.drift) * PULL;
                self.off = (error.abs() > RESYNC_MS).then(|| match self.off {
                    Some((since, side)) if side == error.signum() => (since, side),
                    _ => (now_ms, error.signum()),
                });
                if error.abs() > FAR_MS || self.off.is_some_and(|o| now_ms - o.0 >= SURE_MS) {
                    self.take(s.time_ms);
                    jumped = true;
                }
            }
        }

        self.last_now = now_ms;
        self.last_speed = speed;
        self.last_reported = s.time_ms;
        self.last_seek = s.seek_count;
        self.playing = s.playing;
        (self.media, jumped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(time_ms: f64, playing: bool, seek_count: u64) -> MediaSample {
        MediaSample {
            time_ms,
            playing,
            seek_count,
            speed: 1.0,
        }
    }

    #[test]
    fn runs_smoothly_between_frame_reports() {
        let mut c = SyncClock::new();
        c.update(0.0, sample(1000.0, true, 1));
        // mpv still reports 1000 (same frame) 10 ms later; the clock keeps moving.
        let (t, jumped) = c.update(10.0, sample(1000.0, true, 1));
        assert_eq!(t, 1010.0);
        assert!(!jumped);
        let (t, _) = c.update(20.0, sample(1000.0, true, 1));
        assert_eq!(t, 1020.0);
    }

    #[test]
    fn small_drift_is_corrected_gradually() {
        let mut c = SyncClock::new();
        c.update(0.0, sample(0.0, true, 1));
        // mpv is 20 ms ahead from now on: no step, but soon nearly there.
        let mut last = 0.0;
        for i in 1..200 {
            let now = i as f64 * 10.0;
            let media = if i % 3 == 0 { now + 20.0 } else { f64::NAN };
            let media = if media.is_nan() {
                (i / 3 * 3) as f64 * 10.0 + 20.0
            } else {
                media
            };
            let (t, jumped) = c.update(now, sample(media, true, 1));
            assert!(
                !jumped && t - last >= 8.9 && t - last <= 11.1,
                "{}",
                t - last
            );
            last = t;
        }
        assert!((last - 1990.0 - 20.0).abs() < 4.0, "{last}");
    }

    #[test]
    fn bursts_of_reports_are_not_jumps() {
        // As measured with the window covered: three reports within 30 ms every 210 ms.
        let mut c = SyncClock::new();
        let mut last = 0.0;
        let mut seen = 0.0;
        for i in 0..3000 {
            let now = i as f64 * 10.0;
            match i % 21 {
                0 => seen = now - 150.0,
                1 => seen = now + 20.0,
                2 => seen = now + 150.0,
                _ => {}
            }
            let (t, jumped) = c.update(now, sample(seen.max(0.0), true, 1));
            assert!(!jumped);
            if i > 0 {
                assert!(t - last >= 8.9 && t - last <= 11.1);
            }
            assert!((t - now).abs() < 45.0, "{}", t - now);
            last = t;
        }
    }

    #[test]
    fn being_off_for_good_is_put_right() {
        let mut c = SyncClock::new();
        let mut when = None;
        for i in 0..100 {
            let now = i as f64 * 10.0;
            let off = if i >= 20 { 200.0 } else { 0.0 };
            if c.update(now, sample(now + off, true, 1)).1 && when.is_none() && i > 0 {
                when = Some(now);
            }
        }
        assert!(
            when.is_some_and(|w| (490.0..=520.0).contains(&w)),
            "{when:?}"
        );
    }

    #[test]
    fn large_drift_resyncs_immediately() {
        let mut c = SyncClock::new();
        c.update(0.0, sample(0.0, true, 1));
        let (t, jumped) = c.update(33.0, sample(500.0, true, 1));
        assert_eq!(t, 500.0);
        assert!(jumped);
    }

    #[test]
    fn seek_reanchors_and_reports_a_jump() {
        let mut c = SyncClock::new();
        c.update(0.0, sample(0.0, true, 1));
        c.update(10.0, sample(0.0, true, 1));
        let (t, jumped) = c.update(20.0, sample(60_000.0, true, 2));
        assert_eq!(t, 60_000.0);
        assert!(jumped);
    }

    #[test]
    fn paused_clock_holds_mpvs_time() {
        let mut c = SyncClock::new();
        c.update(0.0, sample(5000.0, false, 1));
        let (t, _) = c.update(500.0, sample(5000.0, false, 1));
        assert_eq!(t, 5000.0);
    }

    #[test]
    fn resume_counts_as_a_jump() {
        let mut c = SyncClock::new();
        c.update(0.0, sample(5000.0, false, 1));
        let (t, jumped) = c.update(100.0, sample(5000.0, true, 1));
        assert_eq!(t, 5000.0);
        assert!(jumped);
    }

    #[test]
    fn respects_playback_speed() {
        let mut c = SyncClock::new();
        c.update(
            0.0,
            MediaSample {
                time_ms: 0.0,
                playing: true,
                seek_count: 1,
                speed: 2.0,
            },
        );
        let (t, _) = c.update(
            10.0,
            MediaSample {
                time_ms: 0.0,
                playing: true,
                seek_count: 1,
                speed: 2.0,
            },
        );
        assert_eq!(t, 20.0);
    }
}
