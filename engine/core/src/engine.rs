//! The motion engine: a fixed-rate tick loop that follows the video and drives the device.
//!
//! Every tick: read the player's state → sync clock → pick each axis's target → motion
//! pipeline (range, speed cap) → send only the axes that changed as one TCode line.
//!
//! Safety rules live here, not in the UI:
//! - Safe start: on connect the device moves slowly to rest; nothing else moves until play.
//! - Ease, never snap: pause, end, a missing script or a seek ease gently / ramp back up.
//! - Watchdog: if mpv's time stops advancing while playing, output stops (hold position);
//!   if the tick loop itself stalls, a second thread sends DSTOP.
//! - E-stop: DSTOP, then the device is disconnected. Reconnecting goes through safe start.
//! - Disconnect: a failed write or a vanished USB port stops everything and is reported.

use crate::clock::{MediaSample, SyncClock};
use crate::device::{Device, DeviceInfo};
use crate::generate::{self, Rule};
use crate::motion::{AxisLimits, Fade, FeelAxis, Motion, Nudge, Target, AXES, NUDGE_MS};
use crate::scripts::{AxisScript, ScriptSet};
use crate::shaping::{AxisFix, Shaper, Shaping};
use crate::tcode::{self, Axis};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub type LogFn = Arc<dyn Fn(&str, &str) + Send + Sync>;

/// Tick period. 100 Hz: smooth on the SR6 and well within 115200 baud for 8 axes.
pub const TICK_MS: f64 = 10.0;
/// Safe-start move to rest takes this long.
pub const HOME_MS: f64 = 2000.0;
/// Default stall watchdog: a tick gap longer than this counts as a loop stall. The watchdog
/// thread sends DSTOP after twice as long, and the video counts as stalled after three times
/// (its time only moves once per frame).
pub const WATCHDOG_MS: f64 = 250.0;
/// How often to check the USB port still exists.
const ALIVE_CHECK_MS: f64 = 500.0;

/// The player's state, as the engine sees it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MediaStatus {
    pub loaded: bool,
    pub playing: bool,
    pub buffering: bool,
    pub seeking: bool,
    pub ended: bool,
    pub time_ms: f64,
    pub seek_count: u64,
    pub speed: f64,
}

pub trait MediaSource: Send + Sync {
    fn status(&self) -> MediaStatus;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No device.
    Disconnected,
    /// Safe start: moving slowly to rest after connecting.
    Homing,
    /// Connected and at rest; waiting for the first play.
    Waiting,
    /// Following the scripts.
    Playing,
    /// Easing to / holding at rest (paused, ended, no script).
    Resting,
    /// mpv stopped advancing while playing; output held.
    Stalled,
    /// Test sliders in the Device panel are moving an axis.
    Testing,
    /// E-stop pressed; disconnected until reconnected.
    Stopped,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::Disconnected => "disconnected",
            Phase::Homing => "homing",
            Phase::Waiting => "waiting",
            Phase::Playing => "playing",
            Phase::Resting => "resting",
            Phase::Stalled => "stalled",
            Phase::Testing => "testing",
            Phase::Stopped => "stopped",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Status {
    pub phase: Phase,
    pub device: Option<String>,
    pub info: DeviceInfo,
    pub armed: bool,
    pub positions: [f64; AXES],
    pub lines_sent: u64,
    pub last_line: String,
    pub error: Option<String>,
    pub stalls: u64,
    pub delay_ms: f64,
    pub limits: [AxisLimits; AXES],
    pub motion_paused: bool,
    /// Milliseconds of count-in left before the device starts (0 = none).
    pub count_in_left: f64,
    pub script_axes: Vec<Axis>,
    pub script_errors: Vec<String>,
}

/// Where an axis's motion comes from, per video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    File,
    Tracked,
    Generated,
    Off,
}

pub struct State {
    motion: Motion,
    clock: SyncClock,
    device: Option<Box<dyn Device>>,
    info: DeviceInfo,
    shaper: Shaper,
    /// The feel preset's intensity per axis.
    gains: [f64; AXES],
    /// The video's own scripts.
    base: ScriptSet,
    /// Axes tracked from the video (Studio).
    tracked: Vec<AxisScript>,
    /// Where each axis's motion comes from.
    sources: [Source; AXES],
    /// Axes to generate from the stroke: the whole axis when its source is Generated,
    /// otherwise only inside its long gaps.
    rules: [Option<Rule>; AXES],
    gap_ms: i64,
    /// Changes ease in, so a new offset never makes the motion jump.
    delay: Fade<1>,
    watchdog_ms: f64,
    /// Tick period now in use.
    pub tick_ms: f64,
    home_ms: f64,
    device_accel: f64,
    preset_accel: f64,
    armed: bool,
    homing_until: Option<f64>,
    was_playing: bool,
    /// Motion pause: the video plays on while the device rests at centre.
    motion_paused: bool,
    /// Paused video: hold where it is instead of easing to centre.
    hold_when_paused: bool,
    /// Wait this long after pressing play before the device starts.
    count_in_ms: f64,
    play_started: f64,
    counting: bool,
    test: [Option<f64>; AXES],
    last_sent: [Option<u32>; AXES],
    lines_sent: u64,
    last_line: String,
    error: Option<String>,
    stalls: u64,
    stopped: bool,
    last_media_time: f64,
    last_seeks: u64,
    last_media_change_at: f64,
    stalled: bool,
    last_alive_check: f64,
    last_tick: Option<f64>,
    phase: Phase,
    log: LogFn,
}

impl State {
    pub fn new(log: LogFn) -> State {
        State {
            motion: Motion::new(),
            clock: SyncClock::new(),
            device: None,
            info: DeviceInfo::default(),
            shaper: Shaper::new(),
            gains: [1.0; AXES],
            base: ScriptSet::default(),
            tracked: Vec::new(),
            sources: [Source::File; AXES],
            rules: [None; AXES],
            gap_ms: 10_000,
            delay: Fade::new([0.0]),
            watchdog_ms: WATCHDOG_MS,
            tick_ms: TICK_MS,
            home_ms: HOME_MS,
            device_accel: 0.0,
            preset_accel: 0.0,
            armed: false,
            homing_until: None,
            was_playing: false,
            motion_paused: false,
            hold_when_paused: false,
            count_in_ms: 0.0,
            play_started: 0.0,
            counting: false,
            test: [None; AXES],
            last_sent: [None; AXES],
            lines_sent: 0,
            last_line: String::new(),
            error: None,
            stalls: 0,
            stopped: false,
            last_media_time: f64::NAN,
            last_seeks: 0,
            last_media_change_at: 0.0,
            stalled: false,
            last_alive_check: 0.0,
            last_tick: None,
            phase: Phase::Disconnected,
            log,
        }
    }

    /// Takes over a freshly connected device and starts the safe-start move to rest.
    pub fn connect(&mut self, now: f64, device: Box<dyn Device>, info: DeviceInfo) {
        self.device = None;
        (self.log)(
            "info",
            &format!("device connected: {} ({})", device.label(), info.name),
        );
        self.device = Some(device);
        self.info = info;
        self.error = None;
        self.stopped = false;
        self.armed = false;
        self.test = [None; AXES];
        self.motion.reset_to_rest();
        let rest: Vec<(Axis, f64)> = self
            .info
            .axes
            .iter()
            .map(|&a| (a, self.motion.rest(a)))
            .collect();
        let line = tcode::line(&rest, Some(self.home_ms as u32));
        for &(a, p) in &rest {
            self.last_sent[a as usize] = Some(tcode::magnitude(p));
        }
        self.homing_until = Some(now + self.home_ms + 200.0);
        self.phase = Phase::Homing;
        self.send(&line);
    }

    pub fn disconnect(&mut self, reason: Option<String>) {
        if let Some(d) = self.device.take() {
            match &reason {
                Some(r) => (self.log)("warn", &format!("device {} disconnected: {r}", d.label())),
                None => (self.log)("info", &format!("device {} disconnected", d.label())),
            }
        }
        if reason.is_some() {
            self.error = reason;
        }
        self.armed = false;
        self.homing_until = None;
        self.test = [None; AXES];
        self.last_sent = [None; AXES];
        self.phase = if self.stopped {
            Phase::Stopped
        } else {
            Phase::Disconnected
        };
    }

    /// Emergency stop: halt the device immediately and disconnect it.
    pub fn estop(&mut self) {
        if let Some(d) = self.device.as_mut() {
            let _ = d.write_line("DSTOP\n");
        }
        (self.log)("warn", "E-STOP");
        self.stopped = true;
        self.disconnect(None);
        self.phase = Phase::Stopped;
    }

    /// A new video's scripts. Sources, rules and tracked axes go back to nothing.
    pub fn set_scripts(&mut self, scripts: ScriptSet) {
        self.base = scripts;
        self.tracked.clear();
        self.sources = [Source::File; AXES];
        self.rules = [None; AXES];
        self.shaper.set_scripts(self.base.clone());
    }

    /// Axes tracked from this video; crossfades if one is in use.
    pub fn set_tracked(&mut self, tracked: Vec<AxisScript>) {
        self.tracked = tracked;
        self.rebuild();
    }

    pub fn tracked(&self) -> &[AxisScript] {
        &self.tracked
    }

    /// Where each axis comes from, and what to generate from the stroke.
    pub fn set_sources(
        &mut self,
        sources: [Source; AXES],
        rules: [Option<Rule>; AXES],
        gap_ms: f64,
    ) {
        self.sources = sources;
        self.rules = rules;
        self.gap_ms = if gap_ms.is_finite() {
            gap_ms.clamp(2000.0, 600_000.0) as i64
        } else {
            10_000
        };
        self.rebuild();
    }

    fn own(&self, axis: Axis, source: Source) -> Option<&AxisScript> {
        let list = match source {
            Source::File => &self.base.scripts,
            Source::Tracked => &self.tracked,
            Source::Generated | Source::Off => return None,
        };
        list.iter().find(|s| s.axis == axis)
    }

    /// The video's own script for `axis`, whatever source is chosen.
    pub fn file_script(&self, axis: Axis) -> Option<&AxisScript> {
        self.own(axis, Source::File)
    }

    /// The stroke script beside the video, whatever source is chosen.
    pub fn file_stroke(&self) -> Option<&AxisScript> {
        self.own(Axis::Stroke, Source::File)
    }

    /// The stroke that plays, if any: what the other axes are generated from.
    pub fn stroke(&self) -> Option<&AxisScript> {
        self.own(Axis::Stroke, self.sources[0])
            .or_else(|| self.own(Axis::Stroke, Source::File))
            .or_else(|| self.own(Axis::Stroke, Source::Tracked))
    }

    /// What `axis` plays with its current source and rule.
    fn resolve(&self, axis: Axis) -> Option<AxisScript> {
        let i = axis as usize;
        let source = self.sources[i];
        let own = self.own(axis, source).cloned();
        if source == Source::Off || axis == Axis::Stroke {
            return own;
        }
        let Some(rule) = self.rules[i] else {
            return own;
        };
        let Some(stroke) = self.stroke() else {
            return own;
        };
        let Some(gen) = generate::generate(&stroke.script, axis, rule) else {
            return own;
        };
        let span = (
            stroke.script.actions.first().map_or(0, |a| a.at),
            stroke.script.duration_ms(),
        );
        Some(AxisScript {
            axis,
            path: stroke.path.clone(),
            script: match own {
                Some(o) => generate::fill_gaps(&o.script, &gen, span, self.gap_ms),
                None => gen,
            },
        })
    }

    fn rebuild(&mut self) {
        let set = ScriptSet {
            scripts: Axis::ALL
                .into_iter()
                .filter_map(|a| self.resolve(a))
                .collect(),
            errors: self.base.errors.clone(),
        };
        self.shaper.swap_scripts(set, NUDGE_MS);
    }

    /// Long gaps in each axis's own script while the stroke carries on: (axis, how many, ms).
    pub fn gaps(&self) -> Vec<(Axis, usize, i64)> {
        let Some(stroke) = self.stroke() else {
            return Vec::new();
        };
        let span = (
            stroke.script.actions.first().map_or(0, |a| a.at),
            stroke.script.duration_ms(),
        );
        Axis::ALL
            .into_iter()
            .filter(|a| *a != Axis::Stroke)
            .filter_map(|a| {
                let own = self.own(a, self.sources[a as usize])?;
                let g = generate::gaps(&own.script.actions, span, self.gap_ms);
                Some((a, g.len(), g.iter().map(|(x, y)| y - x).sum()))
            })
            .collect()
    }

    /// What an axis plays, point for point: its source as chosen, before any fix, preset or smoothing.
    pub fn raw(&self, axis: Axis) -> Option<AxisScript> {
        self.resolve(axis)
    }

    /// Axes whose motion is (partly) generated, as they play.
    pub fn generated(&self) -> Vec<AxisScript> {
        Axis::ALL
            .into_iter()
            .filter(|a| {
                *a != Axis::Stroke
                    && self.rules[*a as usize].is_some()
                    && self.sources[*a as usize] != Source::Off
            })
            .filter_map(|a| self.resolve(a))
            .collect()
    }

    /// A smoothing preset (with the video's own smoothing fixes already folded in).
    pub fn set_shaping(&mut self, shaping: Shaping, max_speed: f64, accel: f64, blend_ms: f64) {
        self.motion.set_shape(shaping.soft, max_speed);
        self.shaper.set_shaping(shaping, blend_ms);
        self.retune(blend_ms);
        self.preset_accel = accel;
        self.apply_accel();
    }

    /// Per-video script corrections (AXES order).
    pub fn set_fixes(&mut self, fixes: [AxisFix; AXES]) {
        self.shaper.set_fixes(fixes, NUDGE_MS);
    }

    /// Switches the feel preset, blending over `blend_ms`.
    pub fn set_feel(&mut self, feel: [FeelAxis; AXES], blend_ms: f64) {
        self.gains = feel.map(|f| f.sanitised().gain);
        // Intensity is worked into the script, stroke by stroke (see `gain`).
        self.motion
            .set_feel(feel.map(|f| FeelAxis { gain: 1.0, ..f }), blend_ms);
        self.retune(blend_ms);
    }

    /// Intensity and the speed it must stay under.
    fn retune(&mut self, ms: f64) {
        let g = Axis::ALL.map(|a| (self.gains[a as usize], self.motion.script_cap(a)));
        self.shaper.set_gains(g, ms);
    }

    /// Live nudges; `window_ms` is added to the smoothing window.
    pub fn set_nudge(&mut self, n: Nudge, window_ms: f64) {
        self.motion.set_nudge(n);
        self.shaper.set_extra_window(window_ms);
    }

    /// The device's safe range, set all at once (start-up, restore defaults).
    pub fn set_device(&mut self, limits: [AxisLimits; AXES], blend_ms: f64) {
        for a in Axis::ALL {
            self.motion.set_limits_over(a, limits[a as usize], blend_ms);
        }
        self.retune(blend_ms);
    }

    pub fn set_accel(&mut self, accel: f64) {
        self.device_accel = accel;
        self.apply_accel();
    }

    /// The lower of the device's and the smoothing preset's acceleration limits.
    fn apply_accel(&mut self) {
        let a = [self.device_accel, self.preset_accel]
            .into_iter()
            .filter(|v| v.is_finite() && *v > 0.0)
            .fold(f64::INFINITY, f64::min);
        self.motion.set_accel(if a.is_finite() { a } else { 0.0 });
    }

    /// Output rate in Hz (25–100).
    pub fn set_rate(&mut self, hz: f64) {
        if hz.is_finite() {
            self.tick_ms = (1000.0 / hz.clamp(25.0, 100.0)).round();
        }
    }

    /// Safe-start speed (%/s) and stall watchdog (ms), kept within safe bounds.
    pub fn set_safety(&mut self, start_speed: f64, watchdog_ms: f64) {
        if start_speed.is_finite() {
            self.home_ms = 50.0 / start_speed.clamp(5.0, 50.0) * 1000.0;
        }
        if watchdog_ms.is_finite() {
            self.watchdog_ms = watchdog_ms.clamp(100.0, 1000.0);
        }
    }

    /// What each scripted axis is asked to do between script times `from` and `to` (`points`
    /// samples, device units, before the speed cap). Used to draw the script view, so it
    /// shows the same shaping, intensity and range the device gets.
    pub fn preview(&self, from_ms: f64, to_ms: f64, points: usize) -> Vec<(Axis, Vec<f64>)> {
        let n = points.clamp(2, 4000);
        let span = to_ms - from_ms;
        Axis::ALL
            .iter()
            .filter(|a| self.shaper.has(**a))
            .map(|&a| {
                let v = (0..n)
                    .map(|k| {
                        let t = from_ms + span * k as f64 / (n - 1) as f64;
                        let p = self.shaper.settled_position(a, t).unwrap_or(50.0);
                        self.motion.map_script(a, p)
                    })
                    .collect();
                (a, v)
            })
            .collect()
    }

    /// Global delay plus the video's own offset. Eases from the old value.
    pub fn set_delay(&mut self, ms: f64) {
        let v = if ms.is_finite() {
            ms.clamp(-5000.0, 5000.0)
        } else {
            0.0
        };
        self.delay.set([v], NUDGE_MS);
    }

    /// For the tuning graph, between two script times: what is asked of an axis (presets and
    /// ranges applied, device units), and what the device would really do with it, speed and
    /// acceleration limits included. Simulated on a copy, so nothing moves.
    pub fn trace(
        &self,
        axis: Axis,
        from_ms: f64,
        to_ms: f64,
        points: usize,
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        if !self.shaper.has(axis) || !(from_ms.is_finite() && to_ms.is_finite()) || to_ms <= from_ms
        {
            return None;
        }
        let n = points.clamp(2, 4000);
        let mut motion = self.motion.clone();
        let at = |t: f64| self.shaper.settled_position(axis, t).unwrap_or(50.0);
        let mut targets = [Target::Hold; crate::motion::AXES];
        // Presets that are still fading in are shown where they end up.
        for _ in 0..30 {
            motion.step(100.0, &targets, false);
        }
        let asked = (0..n)
            .map(|k| {
                let t = from_ms + (to_ms - from_ms) * k as f64 / (n - 1) as f64;
                motion.map_script(axis, at(t))
            })
            .collect();
        // A run-up, so it starts in the right place at the right speed.
        let span = to_ms - from_ms;
        // Coarser over long stretches: the motion thread must never wait for a drawing.
        let tick = self.tick_ms.max(5.0).max(span / 1200.0).min(100.0);
        let mut t = from_ms - 1500.0;
        let mut last = (t, motion.positions()[axis as usize]);
        let mut sent = Vec::with_capacity(n);
        while sent.len() < n {
            t += tick;
            targets[axis as usize] = Target::Script(at(t));
            let p = motion.step(tick, &targets, false)[axis as usize];
            while sent.len() < n {
                let x = from_ms + span * sent.len() as f64 / (n - 1) as f64;
                if x > t {
                    break;
                }
                let u = ((x - last.0) / (t - last.0)).clamp(0.0, 1.0);
                sent.push(last.1 + (p - last.1) * u);
            }
            last = (t, p);
        }
        Some((asked, sent))
    }

    /// As written and as played, both in script space (0–100), for the smoothing graph.
    pub fn compare(
        &self,
        axis: Axis,
        from_ms: f64,
        to_ms: f64,
        points: usize,
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        if !self.shaper.has(axis) {
            return None;
        }
        let n = points.clamp(2, 4000);
        let at = |k: usize| from_ms + (to_ms - from_ms) * k as f64 / (n - 1) as f64;
        Some((
            (0..n)
                .map(|k| self.shaper.written(axis, at(k)).unwrap_or(50.0))
                .collect(),
            (0..n)
                .map(|k| self.shaper.settled_position(axis, at(k)).unwrap_or(50.0))
                .collect(),
        ))
    }

    /// The range the presets and nudges leave each axis, in device units.
    pub fn ranges(&self) -> [(f64, f64); AXES] {
        Axis::ALL.map(|a| self.motion.range(a))
    }

    pub fn set_limits(&mut self, axis: Axis, limits: AxisLimits) {
        self.motion.set_limits(axis, limits);
        self.retune(NUDGE_MS);
    }

    /// Pauses or resumes motion while the video keeps playing (eases, never snaps).
    pub fn set_motion_paused(&mut self, on: bool) {
        if self.motion_paused && !on {
            self.motion.note_jump();
        }
        if self.motion_paused != on {
            (self.log)(
                "info",
                if on {
                    "motion paused"
                } else {
                    "motion resumed"
                },
            );
        }
        self.motion_paused = on;
    }

    /// What the device does around pause and play.
    pub fn set_playback(&mut self, hold_when_paused: bool, count_in_ms: f64) {
        self.hold_when_paused = hold_when_paused;
        self.count_in_ms = if count_in_ms.is_finite() {
            count_in_ms.clamp(0.0, 10_000.0)
        } else {
            0.0
        };
    }

    /// Speed of the current script over time (stroke, or the first axis there is), 0–1 per bin.
    pub fn heatmap(&self, duration_ms: f64, bins: usize) -> Vec<f64> {
        let set = self.shaper.scripts();
        let script = set
            .get(Axis::Stroke)
            .or_else(|| set.scripts.first().map(|s| &s.script));
        match script {
            Some(s) => crate::heat::heat(&s.actions, duration_ms, bins),
            None => Vec::new(),
        }
    }

    /// Test slider: `Some(position)` moves the axis there while paused; `None` releases it.
    pub fn set_test(&mut self, axis: Axis, position: Option<f64>) {
        let i = axis as usize;
        if self.test[i].is_none() && position.is_some() {
            self.motion.note_jump();
        }
        self.test[i] = position.filter(|p| p.is_finite());
    }

    pub fn status(&self) -> Status {
        Status {
            phase: self.phase,
            device: self.device.as_ref().map(|d| d.label()),
            info: self.info.clone(),
            armed: self.armed,
            positions: self.motion.positions(),
            lines_sent: self.lines_sent,
            last_line: self.last_line.clone(),
            error: self.error.clone(),
            stalls: self.stalls,
            delay_ms: self.delay.now()[0],
            limits: self.motion.limits,
            motion_paused: self.motion_paused,
            count_in_left: if self.counting {
                (self.play_started + self.count_in_ms - self.last_tick.unwrap_or(0.0)).max(0.0)
            } else {
                0.0
            },
            script_axes: self
                .shaper
                .scripts()
                .scripts
                .iter()
                .map(|s| s.axis)
                .collect(),
            script_errors: self.shaper.scripts().errors.clone(),
        }
    }

    fn send(&mut self, line: &str) {
        let Some(d) = self.device.as_mut() else {
            return;
        };
        match d.write_line(line) {
            Ok(()) => {
                self.lines_sent += 1;
                self.last_line = line.trim_end().to_string();
            }
            Err(e) => self.disconnect(Some(format!("lost connection ({e})"))),
        }
    }

    /// One tick at monotonic time `now` (ms).
    pub fn tick(&mut self, now: f64, m: MediaStatus) {
        let dt = match self.last_tick {
            Some(prev) => now - prev,
            None => self.tick_ms,
        };
        self.last_tick = Some(now);
        self.delay.advance(dt.clamp(0.0, 100.0));
        self.shaper.advance(dt.clamp(0.0, 100.0));
        if dt > self.watchdog_ms {
            self.stalls += 1;
            self.motion.note_jump();
            (self.log)("warn", &format!("tick loop stalled for {dt:.0} ms"));
        }

        let playing = m.loaded && m.playing && !m.ended;
        let seeks = m.seek_count;
        let going = self.was_playing && playing;
        let (t, jumped) = self.clock.update(
            now,
            MediaSample {
                time_ms: m.time_ms,
                playing,
                seek_count: m.seek_count,
                speed: m.speed,
            },
        );

        if jumped && going && seeks == self.last_seeks {
            (self.log)("info", &format!("clock put right at {:.2} s", t / 1000.0));
        }
        self.last_seeks = seeks;

        // Media watchdog: playing, but mpv's time isn't moving (and not on purpose).
        if m.time_ms != self.last_media_time || !playing || m.buffering || m.seeking {
            self.last_media_time = m.time_ms;
            self.last_media_change_at = now;
            if self.stalled {
                self.stalled = false;
                self.motion.note_jump();
                (self.log)("info", "video moving again; motion resumes");
            }
        } else if now - self.last_media_change_at > self.watchdog_ms * 3.0 && !self.stalled {
            self.stalled = true;
            self.stalls += 1;
            (self.log)("warn", "video stalled while playing; holding the device");
        }

        if self.device.is_none() {
            self.phase = if self.stopped {
                Phase::Stopped
            } else {
                Phase::Disconnected
            };
            self.was_playing = playing;
            return;
        }

        if now - self.last_alive_check >= ALIVE_CHECK_MS {
            self.last_alive_check = now;
            if !self.device.as_mut().is_some_and(|d| d.alive()) {
                self.disconnect(Some("device unplugged".into()));
                self.was_playing = playing;
                return;
            }
        }

        if let Some(until) = self.homing_until {
            if now < until {
                self.phase = Phase::Homing;
                self.was_playing = playing;
                return;
            }
            self.homing_until = None;
            self.motion.reset_to_rest();
        }

        if playing && !self.was_playing {
            self.play_started = now;
        }
        let was_counting = self.counting;
        self.counting = playing && now - self.play_started < self.count_in_ms;
        if was_counting && !self.counting {
            self.motion.note_jump();
        }

        // Nothing moves until play: the first play after connecting arms the device.
        // Playing also ends any test-slider movement.
        if playing {
            self.test = [None; AXES];
            self.armed = true;
        }
        self.was_playing = playing;
        if jumped {
            self.motion.note_jump();
        }

        let mut targets = [Target::Hold; AXES];
        let gentle;
        if playing && self.stalled {
            self.phase = Phase::Stalled;
            return;
        } else if !playing && self.test.iter().any(Option::is_some) {
            self.phase = Phase::Testing;
            for (i, t) in self.test.iter().enumerate() {
                if let Some(p) = t {
                    targets[i] = Target::Absolute(*p);
                }
            }
            gentle = false;
        } else if !self.armed {
            self.phase = Phase::Waiting;
            return;
        } else if playing
            && !self.motion_paused
            && !self.counting
            && !self.shaper.scripts().is_empty()
        {
            self.phase = Phase::Playing;
            let script_time = t - self.delay.now()[0];
            for &a in &self.info.axes {
                targets[a as usize] = match self.shaper.position(a, script_time) {
                    Some(p) => Target::Script(p),
                    None => Target::Neutral,
                };
            }
            gentle = false;
        } else {
            self.phase = Phase::Resting;
            // A paused video may hold position; everything else eases to centre.
            let hold = self.hold_when_paused && m.loaded && !m.ended && !m.playing;
            if !hold {
                targets = [Target::Neutral; AXES];
            }
            gentle = true;
        }

        let positions = self.motion.step(dt, &targets, gentle);
        let mut changed: Vec<(Axis, f64)> = Vec::new();
        for &a in &self.info.axes {
            let mag = tcode::magnitude(positions[a as usize]);
            if self.last_sent[a as usize] != Some(mag) {
                self.last_sent[a as usize] = Some(mag);
                changed.push((a, positions[a as usize]));
            }
        }
        if !changed.is_empty() {
            let line = tcode::line(&changed, Some(self.tick_ms as u32));
            self.send(&line);
        }
    }
}

/// The running engine: tick thread + watchdog thread around a shared `State`.
pub struct Engine {
    state: Arc<Mutex<State>>,
    started: Instant,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Engine {
    pub fn start(media: Arc<dyn MediaSource>, log: LogFn) -> Engine {
        let state = Arc::new(Mutex::new(State::new(log.clone())));
        let started = Instant::now();
        let stop = Arc::new(AtomicBool::new(false));
        let heartbeat = Arc::new(AtomicU64::new(0));
        let mut threads = Vec::new();

        {
            let (state, stop, heartbeat) = (state.clone(), stop.clone(), heartbeat.clone());
            threads.push(
                std::thread::Builder::new()
                    .name("galaxy-tick".into())
                    .spawn(move || {
                        let mut next = Instant::now();
                        while !stop.load(Ordering::Relaxed) {
                            let m = media.status();
                            let now = started.elapsed().as_secs_f64() * 1000.0;
                            let period = {
                                let mut s = state.lock().unwrap();
                                s.tick(now, m);
                                Duration::from_secs_f64(s.tick_ms / 1000.0)
                            };
                            heartbeat.store(now.to_bits(), Ordering::Relaxed);
                            next += period;
                            let now_i = Instant::now();
                            if next > now_i {
                                std::thread::sleep(next - now_i);
                            } else {
                                // Fell behind (e.g. the Mac slept): don't try to catch up.
                                next = now_i;
                            }
                        }
                    })
                    .expect("tick thread"),
            );
        }
        {
            let (state, stop) = (state.clone(), stop.clone());
            threads.push(
                std::thread::Builder::new()
                    .name("galaxy-watchdog".into())
                    .spawn(move || {
                        let mut tripped = false;
                        let mut limit = WATCHDOG_MS * 2.0;
                        while !stop.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(100));
                            let now = started.elapsed().as_secs_f64() * 1000.0;
                            let beat = f64::from_bits(heartbeat.load(Ordering::Relaxed));
                            if let Ok(s) = state.try_lock() {
                                limit = s.watchdog_ms * 2.0;
                            }
                            let silent = now - beat > limit;
                            if silent && !tripped {
                                // try_lock: if the tick thread is stuck holding the lock we can't help,
                                // but the device then receives nothing new and stops by itself.
                                if let Ok(mut s) = state.try_lock() {
                                    if let Some(d) = s.device.as_mut() {
                                        let _ = d.write_line("DSTOP\n");
                                        (s.log)("error", "watchdog: tick loop silent; sent DSTOP");
                                    }
                                    s.motion.note_jump();
                                    tripped = true;
                                }
                            } else if !silent {
                                tripped = false;
                            }
                        }
                    })
                    .expect("watchdog thread"),
            );
        }
        Engine {
            state,
            started,
            stop,
            threads,
        }
    }

    pub fn now_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    /// Runs `f` with the engine state locked.
    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    pub fn connect(&self, device: Box<dyn Device>, info: DeviceInfo) {
        let now = self.now_ms();
        self.with(|s| s.connect(now, device, info));
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        // Leave the device at rest-ish: stop motion before the port closes.
        if let Ok(mut s) = self.state.lock() {
            if let Some(d) = s.device.as_mut() {
                let _ = d.write_line("DSTOP\n");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::SR6_AXES;
    use crate::funscript::Script;
    use crate::scripts::AxisScript;
    use std::io;

    #[derive(Clone, Default)]
    struct Fake {
        lines: Arc<Mutex<Vec<String>>>,
        fail: Arc<AtomicBool>,
        gone: Arc<AtomicBool>,
    }

    impl Device for Fake {
        fn write_line(&mut self, line: &str) -> io::Result<()> {
            if self.fail.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "unplugged"));
            }
            self.lines.lock().unwrap().push(line.trim_end().to_string());
            Ok(())
        }
        fn alive(&mut self) -> bool {
            !self.gone.load(Ordering::Relaxed)
        }
        fn label(&self) -> String {
            "fake".into()
        }
    }

    fn quiet() -> LogFn {
        Arc::new(|_, _| {})
    }

    fn info() -> DeviceInfo {
        DeviceInfo {
            name: "SR6".into(),
            tcode: "TCode v0.3".into(),
            axes: SR6_AXES.to_vec(),
            raw: vec![],
        }
    }

    fn stroke_script() -> ScriptSet {
        // 0 → 100 → 0 every second.
        let mut actions = Vec::new();
        for i in 0..120 {
            actions.push(format!(
                "{{\"at\":{},\"pos\":{}}}",
                i * 500,
                if i % 2 == 0 { 0 } else { 100 }
            ));
        }
        let script = Script::parse(&format!("{{\"actions\":[{}]}}", actions.join(","))).unwrap();
        ScriptSet {
            scripts: vec![AxisScript {
                axis: Axis::Stroke,
                path: "x".into(),
                script,
            }],
            errors: vec![],
        }
    }

    fn media(time_ms: f64, playing: bool) -> MediaStatus {
        MediaStatus {
            loaded: true,
            playing,
            time_ms,
            seek_count: 1,
            speed: 1.0,
            ..Default::default()
        }
    }

    /// Runs ticks from `from` to `to` (ms) with the video playing/paused, mpv reporting every 33 ms.
    fn run(s: &mut State, from: f64, to: f64, playing: bool, media_start: f64) {
        let mut now = from;
        while now < to {
            let mt = if playing {
                media_start + ((now - from) / 33.0).floor() * 33.0
            } else {
                media_start
            };
            s.tick(now, media(mt, playing));
            now += TICK_MS;
        }
    }

    fn connected() -> (State, Fake) {
        let mut s = State::new(quiet());
        let f = Fake::default();
        s.connect(0.0, Box::new(f.clone()), info());
        (s, f)
    }

    #[test]
    fn safe_start_homes_slowly_then_waits_for_play() {
        let (mut s, f) = connected();
        {
            let lines = f.lines.lock().unwrap();
            assert_eq!(lines.len(), 1);
            assert!(lines[0].starts_with("L05000I2000"), "{}", lines[0]);
            assert!(lines[0].contains("R25000I2000"));
        }
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 4000.0, false, 0.0);
        assert_eq!(s.status().phase, Phase::Waiting);
        assert_eq!(
            f.lines.lock().unwrap().len(),
            1,
            "nothing moves before play"
        );
    }

    #[test]
    fn play_follows_script_within_limits() {
        let (mut s, f) = connected();
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 6000.0, true, 0.0);
        assert_eq!(s.status().phase, Phase::Playing);
        assert!(s.status().armed);
        let lines = f.lines.lock().unwrap();
        assert!(lines.len() > 100);
        // Stroke limits 10–90 → magnitudes 0999–8999 only.
        for l in lines.iter().skip(1) {
            for cmd in l.split(' ').filter(|c| c.starts_with("L0")) {
                let mag: u32 = cmd[2..6].parse().unwrap();
                assert!((999..=8999).contains(&mag), "{cmd}");
            }
        }
        // Only changed axes are sent: stroke has a script, the others rest at 50 and stay quiet.
        assert!(lines.iter().skip(2).all(|l| !l.contains("R0")));
    }

    #[test]
    fn pause_eases_back_to_rest() {
        let (mut s, _f) = connected();
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 5250.0, true, 0.0);
        let before = s.status().positions[0];
        run(&mut s, 5250.0, 5350.0, false, 2950.0);
        let after = s.status().positions[0];
        assert_eq!(s.status().phase, Phase::Resting);
        // 100 ms at the gentle easing speed.
        assert!((before - after).abs() <= crate::motion::EASE_SPEED * 0.1 + 1e-6);
        run(&mut s, 5350.0, 9000.0, false, 2950.0);
        assert!((s.status().positions[0] - 50.0).abs() < 1e-9);
    }

    #[test]
    fn estop_sends_dstop_and_disconnects() {
        let (mut s, f) = connected();
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 3000.0, true, 0.0);
        s.estop();
        assert_eq!(f.lines.lock().unwrap().last().unwrap(), "DSTOP");
        let n = f.lines.lock().unwrap().len();
        run(&mut s, 3000.0, 4000.0, true, 700.0);
        assert_eq!(f.lines.lock().unwrap().len(), n, "nothing after e-stop");
        assert_eq!(s.status().phase, Phase::Stopped);
        assert!(s.status().device.is_none());
    }

    #[test]
    fn write_failure_disconnects_cleanly() {
        let (mut s, f) = connected();
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 2300.0, false, 0.0);
        f.fail.store(true, Ordering::Relaxed);
        run(&mut s, 2300.0, 2600.0, true, 0.0);
        let st = s.status();
        assert_eq!(st.phase, Phase::Disconnected);
        assert!(st.error.unwrap().contains("lost connection"));
    }

    #[test]
    fn unplugged_port_is_noticed_while_idle() {
        let (mut s, f) = connected();
        run(&mut s, 10.0, 2300.0, false, 0.0);
        f.gone.store(true, Ordering::Relaxed);
        run(&mut s, 2300.0, 3000.0, false, 0.0);
        assert_eq!(s.status().phase, Phase::Disconnected);
        assert_eq!(s.status().error.as_deref(), Some("device unplugged"));
    }

    #[test]
    fn stalled_video_holds_the_device() {
        let (mut s, f) = connected();
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 3000.0, true, 0.0);
        // mpv keeps saying "playing" but its time is frozen at 1000 ms.
        let mut now = 3000.0;
        while now < 4500.0 {
            s.tick(now, media(1000.0, true));
            now += TICK_MS;
        }
        assert_eq!(s.status().phase, Phase::Stalled);
        let n = f.lines.lock().unwrap().len();
        while now < 5000.0 {
            s.tick(now, media(1000.0, true));
            now += TICK_MS;
        }
        assert_eq!(f.lines.lock().unwrap().len(), n, "no output while stalled");
    }

    #[test]
    fn test_slider_moves_an_axis_while_paused() {
        let (mut s, f) = connected();
        run(&mut s, 10.0, 2300.0, false, 0.0);
        s.set_test(Axis::Twist, Some(70.0));
        run(&mut s, 2300.0, 4000.0, false, 0.0);
        assert_eq!(s.status().phase, Phase::Testing);
        assert!((s.status().positions[Axis::Twist as usize] - 70.0).abs() < 1e-9);
        assert!(f.lines.lock().unwrap().iter().any(|l| l.contains("R06999")));
        s.set_test(Axis::Twist, None);
        run(&mut s, 4000.0, 4100.0, false, 0.0);
        assert_eq!(s.status().phase, Phase::Waiting);
    }

    #[test]
    fn delay_shifts_script_time() {
        let (mut s, _f) = connected();
        s.set_scripts(stroke_script());
        s.set_delay(250.0);
        // It eases in rather than jumping.
        assert_eq!(s.status().delay_ms, 0.0);
        run(&mut s, 10.0, 600.0, false, 0.0);
        assert_eq!(s.status().delay_ms, 250.0);
        s.set_delay(f64::NAN);
        run(&mut s, 600.0, 1200.0, false, 0.0);
        assert_eq!(s.status().delay_ms, 0.0);
    }

    #[test]
    fn engine_threads_start_and_stop() {
        struct Still;
        impl MediaSource for Still {
            fn status(&self) -> MediaStatus {
                MediaStatus::default()
            }
        }
        let e = Engine::start(Arc::new(Still), quiet());
        let f = Fake::default();
        e.connect(Box::new(f.clone()), info());
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(e.with(|s| s.status().phase), Phase::Homing);
        drop(e);
        assert_eq!(f.lines.lock().unwrap().last().unwrap(), "DSTOP");
    }

    #[test]
    fn intensity_and_preset_reach_the_device() {
        let (mut s, f) = connected();
        s.set_scripts(stroke_script());
        let mut fix = [AxisFix::default(); AXES];
        fix[0].sensitivity = 0.5;
        s.set_fixes(fix);
        let mut limits = Axis::ALL.map(AxisLimits::default_for);
        limits[0] = AxisLimits {
            min: 0.0,
            max: 100.0,
            speed_cap: 5000.0,
            invert: false,
        };
        s.set_device(limits, 0.0);
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 8000.0, true, 0.0);
        let lines = f.lines.lock().unwrap();
        let mags: Vec<u32> = lines
            .iter()
            .skip(1)
            .flat_map(|l| {
                l.split(' ')
                    .filter(|c| c.starts_with("L0"))
                    .map(|c| c[2..6].parse::<u32>().unwrap())
                    .collect::<Vec<_>>()
            })
            .collect();
        // 50% intensity on a 0–100 range: the device stays within 25–75.
        assert!(
            mags.iter().all(|m| (2499..=7500).contains(m)),
            "{:?}",
            mags.iter().max()
        );
        assert!(*mags.iter().max().unwrap() > 7000);
        let preview = s.preview(0.0, 500.0, 3);
        assert_eq!(preview.len(), 1);
        assert_eq!(preview[0].0, Axis::Stroke);
        assert_eq!(preview[0].1, vec![25.0, 50.0, 75.0]);
    }

    #[test]
    fn motion_pause_rests_while_the_video_plays_then_ramps_back() {
        let (mut s, _f) = connected();
        s.set_scripts(stroke_script());
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 5000.0, true, 0.0);
        s.set_motion_paused(true);
        run(&mut s, 5000.0, 8000.0, true, 2700.0);
        assert!(s.status().motion_paused);
        assert_eq!(s.status().phase, Phase::Resting);
        assert!((s.status().positions[0] - 50.0).abs() < 1e-9);
        s.set_motion_paused(false);
        let before = s.status().positions[0];
        run(&mut s, 8000.0, 8020.0, true, 5700.0);
        assert_eq!(s.status().phase, Phase::Playing);
        assert!((s.status().positions[0] - before).abs() < 4.0, "ramps up");
    }

    #[test]
    fn paused_video_can_hold_position() {
        let (mut s, _f) = connected();
        s.set_scripts(stroke_script());
        s.set_playback(true, 0.0);
        run(&mut s, 10.0, 2300.0, false, 0.0);
        run(&mut s, 2300.0, 5250.0, true, 0.0);
        let before = s.status().positions[0];
        run(&mut s, 5250.0, 8000.0, false, 2950.0);
        assert_eq!(s.status().positions[0], before);
        // The end of the video always eases to centre.
        let mut m = media(2950.0, false);
        m.ended = true;
        for k in 0..300 {
            s.tick(8000.0 + k as f64 * TICK_MS, m);
        }
        assert!((s.status().positions[0] - 50.0).abs() < 1e-9);
    }

    #[test]
    fn count_in_delays_the_first_motion() {
        let (mut s, f) = connected();
        s.set_scripts(stroke_script());
        s.set_playback(false, 3000.0);
        run(&mut s, 10.0, 2300.0, false, 0.0);
        let n = f.lines.lock().unwrap().len();
        run(&mut s, 2300.0, 5200.0, true, 0.0);
        assert_eq!(f.lines.lock().unwrap().len(), n, "still counting in");
        assert!(s.status().count_in_left > 0.0);
        run(&mut s, 5200.0, 6000.0, true, 2900.0);
        assert!(f.lines.lock().unwrap().len() > n);
        assert_eq!(s.status().count_in_left, 0.0);
    }

    #[test]
    fn sources_choose_what_each_axis_plays() {
        let (mut s, _f) = connected();
        s.set_scripts(stroke_script());
        let mut sources = [Source::File; AXES];
        let mut rules = [None; AXES];
        let rule = Rule {
            intensity: 60.0,
            smoothing: 0.0,
        };
        sources[Axis::Twist as usize] = Source::Generated;
        rules[Axis::Twist as usize] = Some(rule);
        // Surge has no script of its own: a rule alone generates it.
        rules[Axis::Surge as usize] = Some(rule);
        s.set_sources(sources, rules, 10_000.0);
        assert_eq!(
            s.status().script_axes,
            vec![Axis::Stroke, Axis::Surge, Axis::Twist]
        );
        assert_eq!(s.generated().len(), 2);
        let mut t = stroke_script().scripts;
        t[0].axis = Axis::Roll;
        s.set_tracked(t);
        sources[Axis::Roll as usize] = Source::Tracked;
        sources[0] = Source::Off;
        s.set_sources(sources, [None; AXES], 10_000.0);
        assert_eq!(s.status().script_axes, vec![Axis::Roll]);
        // The next video starts clean.
        s.set_scripts(stroke_script());
        assert_eq!(s.status().script_axes, vec![Axis::Stroke]);
        assert!(s.tracked().is_empty());
    }

    #[test]
    fn the_tuning_graph_shows_ranges_and_limits() {
        let mut s = State::new(quiet());
        s.set_scripts(stroke_script());
        let lim = |cap: f64| AxisLimits {
            min: 20.0,
            max: 80.0,
            speed_cap: cap,
            invert: false,
        };
        s.set_limits(Axis::Stroke, lim(5000.0));
        let (asked, sent) = s.trace(Axis::Stroke, 0.0, 2000.0, 201).unwrap();
        assert!(asked.iter().chain(&sent).all(|p| (19.9..=80.1).contains(p)));
        let far = |a: &[f64], b: &[f64]| {
            a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / a.len() as f64
        };
        let quick = far(&asked, &sent);
        s.set_limits(Axis::Stroke, lim(20.0));
        let (asked, sent) = s.trace(Axis::Stroke, 0.0, 2000.0, 201).unwrap();
        assert!(sent.windows(2).all(|w| (w[1] - w[0]).abs() < 0.21));
        assert!(far(&asked, &sent) > quick + 1.0);
        let before = s.motion.positions();
        let t = std::time::Instant::now();
        s.trace(Axis::Stroke, 0.0, 60_000.0, 600).unwrap();
        assert!(t.elapsed().as_millis() < 40, "{:?}", t.elapsed());
        assert_eq!(before, s.motion.positions(), "nothing moves");
        assert!(s.trace(Axis::Vibe, 0.0, 10.0, 5).is_none());
    }
}
