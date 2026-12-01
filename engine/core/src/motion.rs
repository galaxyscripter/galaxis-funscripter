//! The per-axis motion pipeline, run every tick:
//!
//! shaped script position (see `shaping`) → feel preset (intensity, range) → live nudges →
//! device range (soft limits) → speed cap → acceleration limit → range clamp → TCode
//!
//! Every value sent to the device passes through `Motion::step`, so the device's range and
//! speed cap can't be bypassed by anything upstream. Feel presets, nudges and range edits
//! blend over a short time instead of jumping.

use crate::tcode::Axis;

/// Limits for one axis, in device units (0–100 = the axis's full travel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisLimits {
    pub min: f64,
    pub max: f64,
    /// Fastest allowed movement, in % of full travel per second.
    pub speed_cap: f64,
    /// Script 0 maps to max and 100 to min.
    pub invert: bool,
}

impl AxisLimits {
    /// Conservative starting limits: the full script range is squeezed into the middle of
    /// each axis's travel, and speed is capped well below the SR6's maximum.
    pub fn default_for(axis: Axis) -> AxisLimits {
        let (min, max, speed_cap) = match axis {
            Axis::Stroke => (10.0, 90.0, 500.0),
            Axis::Surge | Axis::Sway => (25.0, 75.0, 350.0),
            Axis::Twist | Axis::Roll | Axis::Pitch => (25.0, 75.0, 350.0),
            Axis::Vibe | Axis::Suction => (0.0, 100.0, 1000.0),
        };
        AxisLimits {
            min,
            max,
            speed_cap,
            invert: false,
        }
    }

    /// Fixes swapped or out-of-range values.
    pub fn sanitised(self) -> AxisLimits {
        let clean = |v: f64, d: f64| {
            if v.is_finite() {
                v.clamp(0.0, 100.0)
            } else {
                d
            }
        };
        let (mut min, mut max) = (clean(self.min, 0.0), clean(self.max, 100.0));
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        let speed_cap = if self.speed_cap.is_finite() && self.speed_cap > 0.0 {
            self.speed_cap.min(5000.0)
        } else {
            500.0
        };
        AxisLimits {
            min,
            max,
            speed_cap,
            invert: self.invert,
        }
    }
}

/// Resting position: the middle for linear and rotation axes, off for vibration and suction.
pub fn neutral(axis: Axis) -> f64 {
    match axis {
        Axis::Vibe | Axis::Suction => 0.0,
        _ => 50.0,
    }
}

/// What an axis should do this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// Follow a script position (0–100), mapped into the axis's range.
    Script(f64),
    /// Go to the axis's resting position.
    Neutral,
    /// Go to a device position directly (test sliders), clamped to the range.
    Absolute(f64),
    /// Stay where it is.
    Hold,
}

/// Gentle speed used when easing to rest (pause, seek, end, no script), % per second.
pub const EASE_SPEED: f64 = 40.0;
/// After a jump (seek, resume, stall), the speed cap ramps from EASE_SPEED up to full over this long.
pub const RAMP_MS: f64 = 600.0;
/// Default preset blend.
pub const BLEND_MS: f64 = 500.0;
/// Live nudges and device range edits blend over this long.
pub const NUDGE_MS: f64 = 300.0;
/// Acceleration limit bounds, % of travel per second².
pub const ACCEL_MIN: f64 = 200.0;
pub const ACCEL_MAX: f64 = 50000.0;
const SPEED_MAX: f64 = 5000.0;

pub const AXES: usize = Axis::ALL.len();

/// A feel preset on one axis, relative to the device's safe range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeelAxis {
    /// Range inside the device range, 0–100 % of it.
    pub lo: f64,
    pub hi: f64,
    /// Movement around the middle of that range: 1 = as scripted.
    pub gain: f64,
    /// Extra speed cap, %/s (never above the device's own).
    pub speed: f64,
    pub invert: bool,
}

impl Default for FeelAxis {
    fn default() -> Self {
        FeelAxis {
            lo: 0.0,
            hi: 100.0,
            gain: 1.0,
            speed: SPEED_MAX,
            invert: false,
        }
    }
}

impl FeelAxis {
    pub fn sanitised(self) -> FeelAxis {
        let num =
            |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let (a, b) = (
            num(self.lo, 0.0, 100.0, 0.0),
            num(self.hi, 0.0, 100.0, 100.0),
        );
        FeelAxis {
            lo: a.min(b),
            hi: a.max(b),
            gain: num(self.gain, 0.0, 2.0, 1.0),
            speed: if self.speed.is_finite() && self.speed > 0.0 {
                self.speed.clamp(10.0, SPEED_MAX)
            } else {
                SPEED_MAX
            },
            invert: self.invert,
        }
    }
}

/// Temporary changes made while playing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nudge {
    /// Stroke length, 1 = as the preset has it.
    pub length: f64,
    /// Stroke shift, % of the device range.
    pub depth: f64,
    /// Scales twist, roll, pitch, surge and sway.
    pub extra: f64,
    /// Scales every speed cap.
    pub speed: f64,
}

impl Default for Nudge {
    fn default() -> Self {
        Nudge {
            length: 1.0,
            depth: 0.0,
            extra: 1.0,
            speed: 1.0,
        }
    }
}

/// Numbers easing from one set of values to another.
#[derive(Debug, Clone, Copy)]
pub struct Fade<const N: usize> {
    from: [f64; N],
    to: [f64; N],
    ms: f64,
    elapsed: f64,
}

impl<const N: usize> Fade<N> {
    pub fn new(v: [f64; N]) -> Self {
        Fade {
            from: v,
            to: v,
            ms: 0.0,
            elapsed: 0.0,
        }
    }

    pub fn now(&self) -> [f64; N] {
        if self.elapsed >= self.ms {
            return self.to;
        }
        let w = self.elapsed / self.ms;
        // Smoothstep: starts and ends gently.
        let w = w * w * (3.0 - 2.0 * w);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * w)
    }

    /// Heads for `v` from wherever it is now.
    pub fn set(&mut self, v: [f64; N], ms: f64) {
        if v == self.to && !self.fading() {
            return;
        }
        self.from = self.now();
        self.to = v;
        self.ms = if ms.is_finite() {
            ms.clamp(0.0, 5000.0)
        } else {
            0.0
        };
        self.elapsed = 0.0;
    }

    pub fn advance(&mut self, dt: f64) {
        self.elapsed = (self.elapsed + dt).min(self.ms);
    }

    pub fn fading(&self) -> bool {
        self.elapsed < self.ms
    }
}

/// Keeps `x` inside `lo..hi`. `rlo`/`rhi` are how far it could go: when that is past a limit,
/// soft limits bend the approach (slope 1 at the knee, meeting the limit exactly at the far
/// end) instead of flat-topping; when it isn't, `x` is returned unchanged.
pub fn limit(x: f64, lo: f64, hi: f64, rlo: f64, rhi: f64, soft: bool) -> f64 {
    let plain = x.clamp(lo, hi);
    if !soft {
        return plain;
    }
    let c = (lo + hi) / 2.0;
    let (d, half, reach, sign) = if x >= c {
        (x - c, hi - c, rhi - c, 1.0)
    } else {
        (c - x, c - lo, c - rlo, -1.0)
    };
    if reach <= half + 1e-9 || half <= 0.0 {
        return plain;
    }
    // The knee must be low enough for the bend to stay monotonic.
    let knee = (half * 0.8).min(2.0 * half - reach).max(0.0);
    let span = reach.min(2.0 * half) - knee;
    if d <= knee || span <= 0.0 {
        return plain;
    }
    let u = ((d - knee) / span).min(1.0);
    let out = knee + span * u - (span - (half - knee)) * u * u;
    c + sign * out.min(half)
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Live {
    min: f64,
    max: f64,
    speed_cap: f64,
    invert: f64,
    lo: f64,
    hi: f64,
    gain: f64,
}

#[derive(Debug, Clone)]
pub struct Motion {
    /// The device's safe range, as last set (a change blends in over NUDGE_MS).
    pub limits: [AxisLimits; AXES],
    device: [Fade<4>; AXES],
    feel: [Fade<5>; AXES],
    nudge: Fade<4>,
    soft: bool,
    /// Speed cap from the smoothing preset, %/s.
    max_speed: Fade<1>,
    /// Acceleration limit in %/s²; 0 = off.
    accel: f64,
    pos: [f64; AXES],
    vel: [f64; AXES],
    /// Milliseconds since the last jump; below RAMP_MS the speed is ramping up.
    since_jump: f64,
}

fn device_values(l: AxisLimits) -> [f64; 4] {
    [l.min, l.max, l.speed_cap, f64::from(u8::from(l.invert))]
}

fn feel_values(f: FeelAxis) -> [f64; 5] {
    [f.lo, f.hi, f.gain, f.speed, f64::from(u8::from(f.invert))]
}

impl Default for Motion {
    fn default() -> Self {
        let limits = Axis::ALL.map(AxisLimits::default_for);
        Motion {
            limits,
            device: limits.map(|l| Fade::new(device_values(l))),
            feel: [Fade::new(feel_values(FeelAxis::default())); AXES],
            nudge: Fade::new([1.0, 0.0, 1.0, 1.0]),
            soft: false,
            max_speed: Fade::new([SPEED_MAX]),
            accel: 0.0,
            pos: Axis::ALL
                .map(|a| neutral(a).clamp(limits[a as usize].min, limits[a as usize].max)),
            vel: [0.0; AXES],
            since_jump: RAMP_MS,
        }
    }
}

impl Motion {
    pub fn new() -> Motion {
        Motion::default()
    }

    pub fn positions(&self) -> [f64; AXES] {
        self.pos
    }

    /// Everything in force this tick, blended.
    fn live(&self, i: usize) -> Live {
        let [min, max, cap, dinv] = self.device[i].now();
        let [lo, hi, gain, speed, finv] = self.feel[i].now();
        let [_, _, extra, slow] = self.nudge.now();
        let is_extra = (1..=5).contains(&i);
        Live {
            min,
            max,
            speed_cap: cap.min(speed).min(self.max_speed.now()[0]) * slow,
            // Inverted twice is not inverted.
            invert: dinv + finv - 2.0 * dinv * finv,
            lo,
            hi,
            gain: gain * if is_extra { extra } else { 1.0 },
        }
    }

    pub fn blending(&self) -> bool {
        self.feel.iter().any(Fade::fading)
    }

    /// The range the feel preset and nudges leave this axis, in device units.
    pub fn range(&self, axis: Axis) -> (f64, f64) {
        let (a, b) = (self.map_script(axis, 0.0), self.map_script(axis, 100.0));
        (a.min(b), a.max(b))
    }

    /// Where `axis` rests: its neutral, kept inside the preset's range.
    pub fn rest(&self, axis: Axis) -> f64 {
        let l = self.live(axis as usize);
        let at = |v: f64| l.min + v / 100.0 * (l.max - l.min);
        neutral(axis).clamp(at(l.lo), at(l.hi).max(at(l.lo)))
    }

    /// Script position (0–100) → device position with everything in force now.
    pub fn map_script(&self, axis: Axis, p: f64) -> f64 {
        let l = self.live(axis as usize);
        let p = if p.is_finite() {
            p.clamp(0.0, 100.0)
        } else {
            50.0
        };
        let p = p + (100.0 - 2.0 * p) * l.invert;
        // Feel: intensity around the middle, inside the preset's range.
        let c = neutral(axis);
        let x = limit(
            c + (p - c) * l.gain,
            0.0,
            100.0,
            c - c * l.gain,
            c + (100.0 - c) * l.gain,
            self.soft,
        );
        let mut y = l.lo + x / 100.0 * (l.hi - l.lo);
        // Live nudges: stroke only, kept inside the device range.
        if axis == Axis::Stroke {
            let [len, depth, _, _] = self.nudge.now();
            let (mid, half) = ((l.lo + l.hi) / 2.0, (l.hi - l.lo) / 2.0 * len);
            y = limit(
                mid + (y - mid) * len + depth,
                0.0,
                100.0,
                mid - half + depth,
                mid + half + depth,
                self.soft,
            );
        }
        l.min + y / 100.0 * (l.max - l.min)
    }

    /// Tells the pipeline the device is at its resting positions (after the safe-start move).
    pub fn reset_to_rest(&mut self) {
        for a in Axis::ALL {
            self.pos[a as usize] = self.rest(a);
        }
        self.vel = [0.0; AXES];
        self.since_jump = 0.0;
    }

    /// Something jumped (seek, resume, stall): ramp the speed back up from gentle.
    pub fn note_jump(&mut self) {
        self.since_jump = 0.0;
    }

    /// Changes one axis of the device's safe range; eases over NUDGE_MS.
    pub fn set_limits(&mut self, axis: Axis, limits: AxisLimits) {
        self.set_limits_over(axis, limits, NUDGE_MS);
    }

    pub fn set_limits_over(&mut self, axis: Axis, limits: AxisLimits, ms: f64) {
        let i = axis as usize;
        self.limits[i] = limits.sanitised();
        self.device[i].set(device_values(self.limits[i]), ms);
    }

    /// Switches the feel preset, blending over `ms`.
    pub fn set_feel(&mut self, feel: [FeelAxis; AXES], ms: f64) {
        for (f, v) in self.feel.iter_mut().zip(feel) {
            f.set(feel_values(v.sanitised()), ms);
        }
    }

    /// How fast (script %/s) an axis can be asked to move, with the ranges and caps in force.
    pub fn script_cap(&self, axis: Axis) -> f64 {
        let [min, max, cap, _] = self.device[axis as usize].to;
        let [lo, hi, _, speed, _] = self.feel[axis as usize].to;
        let reach = (max - min) * (hi - lo) / 10_000.0;
        if reach < 1e-6 {
            return f64::MAX;
        }
        cap.min(speed).min(self.max_speed.to[0]) / reach
    }

    pub fn set_nudge(&mut self, n: Nudge) {
        let num =
            |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.nudge.set(
            [
                num(n.length, 0.05, 2.0, 1.0),
                num(n.depth, -60.0, 60.0, 0.0),
                num(n.extra, 0.0, 1.0, 1.0),
                num(n.speed, 0.1, 1.0, 1.0),
            ],
            NUDGE_MS,
        );
    }

    /// Soft limits, and the smoothing preset's speed cap (0 = none beyond the device's).
    pub fn set_shape(&mut self, soft: bool, max_speed: f64) {
        self.soft = soft;
        let v = if max_speed.is_finite() && max_speed > 0.0 {
            max_speed.clamp(20.0, SPEED_MAX)
        } else {
            SPEED_MAX
        };
        self.max_speed.set([v], NUDGE_MS);
    }

    /// Acceleration limit in %/s²; 0 (or anything not positive) turns it off.
    pub fn set_accel(&mut self, accel: f64) {
        self.accel = if accel.is_finite() && accel > 0.0 {
            accel.clamp(ACCEL_MIN, ACCEL_MAX)
        } else {
            0.0
        };
    }

    pub fn accel(&self) -> f64 {
        self.accel
    }

    /// One tick of `dt_ms`. `gentle` caps every axis at EASE_SPEED (used when easing to rest).
    /// Returns the new device positions.
    pub fn step(&mut self, dt_ms: f64, targets: &[Target; AXES], gentle: bool) -> [f64; AXES] {
        let dt = dt_ms.clamp(0.0, 100.0);
        self.since_jump = (self.since_jump + dt).min(RAMP_MS);
        for f in &mut self.device {
            f.advance(dt);
        }
        for f in &mut self.feel {
            f.advance(dt);
        }
        self.nudge.advance(dt);
        self.max_speed.advance(dt);
        let ramp = self.since_jump / RAMP_MS;
        let secs = dt / 1000.0;
        for a in Axis::ALL {
            let i = a as usize;
            let l = self.live(i);
            let cur = self.pos[i];
            // 1. Where the script (or test slider) wants the axis, in device units.
            let desired = match targets[i] {
                // 2. Feel preset, live nudges and the device range.
                Target::Script(p) => self.map_script(a, p),
                Target::Neutral => self.rest(a),
                Target::Absolute(p) => {
                    if p.is_finite() {
                        p
                    } else {
                        cur
                    }
                }
                Target::Hold => cur,
            };
            // 3. Speed cap (gentle when easing; ramping up after a jump).
            let full = l.speed_cap;
            let cap = if gentle {
                full.min(EASE_SPEED)
            } else {
                EASE_SPEED.min(full) + (full - EASE_SPEED.min(full)) * ramp
            };
            let max_step = cap * secs;
            let mut next = cur + (desired - cur).clamp(-max_step, max_step);
            // 4. Acceleration limit: velocity changes by at most accel·dt per tick, and the
            //    axis slows early enough to stop at its target instead of overshooting.
            if self.accel > 0.0 && !gentle && secs > 0.0 {
                let dist = desired - cur;
                // Fastest speed that can still brake to zero within `dist` in whole ticks.
                let stop_speed = self.accel
                    * (-secs / 2.0 + (secs * secs / 4.0 + 2.0 * dist.abs() / self.accel).sqrt());
                let want = (dist / secs)
                    .clamp(-cap, cap)
                    .clamp(-stop_speed, stop_speed);
                let dv = self.accel * secs;
                let v = self.vel[i] + (want - self.vel[i]).clamp(-dv, dv);
                let v = v.clamp(-cap, cap);
                next = cur + v * secs;
                // Never pass the target because of leftover speed.
                if (dist > 0.0 && next > desired)
                    || (dist < 0.0 && next < desired)
                    || dist == 0.0 && v == 0.0
                {
                    next = desired.clamp(cur - max_step, cur + max_step);
                }
            }
            // 5. Range limits, last, on every value sent.
            let clamped = next.clamp(l.min, l.max);
            self.vel[i] = if secs > 0.0 {
                (clamped - cur) / secs
            } else {
                0.0
            };
            self.pos[i] = clamped;
        }
        self.pos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(t: Target) -> [Target; AXES] {
        [t; AXES]
    }

    fn only(axis: Axis, t: Target) -> [Target; AXES] {
        let mut ts = targets(Target::Hold);
        ts[axis as usize] = t;
        ts
    }

    impl Motion {
        fn set_limits_now(&mut self, axis: Axis, l: AxisLimits) {
            self.set_limits_over(axis, l, 0.0);
        }
    }

    fn settled() -> Motion {
        let mut m = Motion::new();
        m.since_jump = RAMP_MS;
        m
    }

    #[test]
    fn script_range_maps_into_profile_range() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 20.0,
                max: 80.0,
                speed_cap: 5000.0,
                invert: false,
            },
        );
        for _ in 0..100 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        }
        assert_eq!(m.positions()[0], 80.0);
        for _ in 0..100 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(0.0)), false);
        }
        assert_eq!(m.positions()[0], 20.0);
    }

    #[test]
    fn speed_cap_limits_each_step() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 0.0,
                max: 100.0,
                speed_cap: 200.0,
                invert: false,
            },
        );
        let start = m.positions()[0];
        let p = m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        // 200 %/s for 10 ms = 2 %.
        assert!((p[0] - (start + 2.0)).abs() < 1e-9);
    }

    #[test]
    fn test_slider_is_clamped_to_range() {
        let mut m = settled();
        for _ in 0..200 {
            m.step(10.0, &only(Axis::Twist, Target::Absolute(100.0)), false);
        }
        assert_eq!(m.positions()[Axis::Twist as usize], 75.0);
    }

    #[test]
    fn easing_to_rest_is_gentle() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 0.0,
                max: 100.0,
                speed_cap: 1000.0,
                invert: false,
            },
        );
        for _ in 0..100 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        }
        let before = m.positions()[0];
        let p = m.step(10.0, &targets(Target::Neutral), true);
        assert!((before - p[0] - EASE_SPEED * 0.01).abs() < 1e-9);
    }

    #[test]
    fn speed_ramps_up_after_a_jump() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 0.0,
                max: 100.0,
                speed_cap: 1000.0,
                invert: false,
            },
        );
        m.note_jump();
        let start = m.positions()[0];
        let first = m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false)[0] - start;
        // Just after the jump: barely faster than easing.
        assert!(first < 1.0, "first step {first}");
        for _ in 0..60 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(0.0)), false);
        }
        let a = m.positions()[0];
        let b = m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false)[0];
        // Ramp done: full 1000 %/s = 10 % per 10 ms.
        assert!((b - a - 10.0).abs() < 1e-9, "step {}", b - a);
    }

    #[test]
    fn narrowing_the_range_never_sends_outside_it() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 0.0,
                max: 100.0,
                speed_cap: 5000.0,
                invert: false,
            },
        );
        for _ in 0..50 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        }
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 30.0,
                max: 60.0,
                speed_cap: 5000.0,
                invert: false,
            },
        );
        let p = m.step(10.0, &targets(Target::Hold), false);
        assert_eq!(p[0], 60.0);
    }

    #[test]
    fn bad_values_are_contained() {
        let mut m = settled();
        let p = m.step(10.0, &only(Axis::Roll, Target::Script(f64::NAN)), false);
        assert!(p.iter().all(|v| v.is_finite()));
        let l = AxisLimits {
            min: 120.0,
            max: -5.0,
            speed_cap: f64::INFINITY,
            invert: false,
        }
        .sanitised();
        assert_eq!((l.min, l.max), (0.0, 100.0));
        assert!(l.speed_cap.is_finite());
    }

    #[test]
    fn huge_tick_gaps_dont_cause_big_jumps() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 0.0,
                max: 100.0,
                speed_cap: 500.0,
                invert: false,
            },
        );
        let start = m.positions()[0];
        // A 2-second stall counts as at most 100 ms of movement.
        let p = m.step(2000.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        assert!(p[0] - start <= 50.0 + 1e-9);
    }

    #[test]
    fn vibe_rests_at_zero() {
        let m = Motion::new();
        assert_eq!(m.rest(Axis::Vibe), 0.0);
        assert_eq!(m.rest(Axis::Stroke), 50.0);
    }

    fn wide(speed_cap: f64) -> AxisLimits {
        AxisLimits {
            min: 0.0,
            max: 100.0,
            speed_cap,
            invert: false,
        }
    }

    #[test]
    fn invert_flips_the_script() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 20.0,
                max: 80.0,
                speed_cap: 5000.0,
                invert: true,
            },
        );
        assert_eq!(m.map_script(Axis::Stroke, 100.0), 20.0);
        assert_eq!(m.map_script(Axis::Stroke, 0.0), 80.0);
        assert_eq!(m.map_script(Axis::Stroke, 25.0), 65.0);
    }

    fn feel0(lo: f64, hi: f64) -> [FeelAxis; AXES] {
        let mut f = [FeelAxis::default(); AXES];
        f[0].lo = lo;
        f[0].hi = hi;
        f
    }

    #[test]
    fn preset_switch_blends_instead_of_jumping() {
        let mut m = settled();
        m.set_limits_now(Axis::Stroke, wide(5000.0));
        m.set_feel(feel0(0.0, 40.0), 0.0);
        for _ in 0..50 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        }
        assert_eq!(m.positions()[0], 40.0);
        m.set_feel(feel0(60.0, 100.0), BLEND_MS);
        let mut prev = m.positions()[0];
        let mut biggest: f64 = 0.0;
        for _ in 0..(BLEND_MS as usize / 10) {
            let p = m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false)[0];
            biggest = biggest.max((p - prev).abs());
            prev = p;
        }
        assert_eq!(prev, 100.0);
        // 60 % of travel over 0.5 s, never more than a few % in one tick.
        assert!(biggest < 2.0, "biggest step {biggest}");
        assert!(!m.blending());
    }

    #[test]
    fn blending_invert_passes_smoothly_through_the_middle() {
        let mut m = settled();
        m.set_limits_now(Axis::Stroke, wide(5000.0));
        let mut f = feel0(0.0, 100.0);
        f[0].invert = true;
        m.set_feel(f, BLEND_MS);
        for _ in 0..25 {
            m.step(10.0, &targets(Target::Hold), false);
        }
        assert!((m.map_script(Axis::Stroke, 100.0) - 50.0).abs() < 1e-9);
        // Device invert and preset invert cancel out.
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                invert: true,
                ..wide(5000.0)
            },
        );
        m.set_feel(f, 0.0);
        assert_eq!(m.map_script(Axis::Stroke, 100.0), 100.0);
    }

    #[test]
    fn feel_is_relative_to_the_device_range() {
        let mut m = settled();
        m.set_limits_now(
            Axis::Stroke,
            AxisLimits {
                min: 20.0,
                max: 80.0,
                ..wide(5000.0)
            },
        );
        m.set_feel(feel0(30.0, 60.0), 0.0);
        assert_eq!(m.map_script(Axis::Stroke, 0.0), 38.0);
        assert_eq!(m.map_script(Axis::Stroke, 100.0), 56.0);
        let mut f = feel0(0.0, 100.0);
        f[0].gain = 0.5;
        m.set_feel(f, 0.0);
        assert_eq!(m.map_script(Axis::Stroke, 100.0), 65.0);
    }

    #[test]
    fn lowest_speed_cap_wins() {
        let mut m = settled();
        m.set_limits_now(Axis::Stroke, wide(400.0));
        let mut f = feel0(0.0, 100.0);
        f[0].speed = 9000.0;
        m.set_feel(f, 0.0);
        assert_eq!(m.live(0).speed_cap, 400.0);
        f[0].speed = 200.0;
        m.set_feel(f, 0.0);
        assert_eq!(m.live(0).speed_cap, 200.0);
        m.set_shape(false, 100.0);
        m.max_speed.advance(1000.0);
        assert_eq!(m.live(0).speed_cap, 100.0);
    }

    #[test]
    fn nudges_blend_and_never_leave_the_device_range() {
        for soft in [false, true] {
            let mut m = settled();
            m.set_limits_now(
                Axis::Stroke,
                AxisLimits {
                    min: 30.0,
                    max: 70.0,
                    ..wide(5000.0)
                },
            );
            m.set_shape(soft, 0.0);
            m.set_nudge(Nudge {
                length: 1.5,
                depth: 40.0,
                ..Nudge::default()
            });
            let before = m.map_script(Axis::Stroke, 100.0);
            assert!((before - 70.0).abs() < 1e-6, "starts where it was");
            for k in 0..60 {
                let p = m.step(
                    10.0,
                    &only(Axis::Stroke, Target::Script(f64::from(k % 2) * 100.0)),
                    false,
                );
                assert!((30.0..=70.0).contains(&p[0]));
            }
            assert!(m.map_script(Axis::Stroke, 0.0) > 35.0, "shifted up");
        }
        let mut m = settled();
        m.set_nudge(Nudge {
            length: f64::NAN,
            depth: f64::INFINITY,
            extra: -1.0,
            speed: 0.0,
        });
        assert!(m
            .step(400.0, &targets(Target::Script(80.0)), false)
            .iter()
            .all(|v| v.is_finite()));
    }

    #[test]
    fn soft_limits_bend_without_passing_the_limit_or_folding_back() {
        for reach in [55.0, 70.0, 99.0, 100.0, 140.0] {
            let mut prev = -1.0;
            for k in 0..=1000 {
                let x = 50.0 - reach + 2.0 * reach * f64::from(k) / 1000.0;
                let y = limit(x, 0.0, 100.0, 50.0 - reach, 50.0 + reach, true);
                assert!((0.0..=100.0).contains(&y), "{reach} {x} {y}");
                assert!(y >= prev - 1e-9, "monotonic at {reach} {x}");
                prev = y;
            }
            assert!(
                (prev - 100.0).abs() < 1e-6,
                "reaches the limit: {reach} {prev}"
            );
        }
        // Nothing can go past the limit: unchanged.
        assert_eq!(limit(97.0, 0.0, 100.0, 0.0, 100.0, true), 97.0);
        // Near the top it no longer sits flat.
        let a = limit(105.0, 0.0, 100.0, -20.0, 120.0, true);
        let b = limit(115.0, 0.0, 100.0, -20.0, 120.0, true);
        assert!(a < b && b < 100.0);
    }

    #[test]
    fn range_edits_ease_rather_than_snap() {
        let mut m = settled();
        m.set_limits_now(Axis::Stroke, wide(5000.0));
        for _ in 0..50 {
            m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false);
        }
        m.set_limits(
            Axis::Stroke,
            AxisLimits {
                max: 60.0,
                ..wide(5000.0)
            },
        );
        let p = m.step(10.0, &targets(Target::Hold), false)[0];
        assert!(p > 98.0, "{p}");
        for _ in 0..30 {
            m.step(10.0, &targets(Target::Hold), false);
        }
        assert_eq!(m.positions()[0], 60.0);
    }

    #[test]
    fn acceleration_limit_ramps_speed_and_stops_on_target() {
        let mut m = settled();
        m.set_limits_now(Axis::Stroke, wide(1000.0));
        m.set_accel(5000.0);
        let mut prev_v = 0.0;
        let mut p = m.positions()[0];
        for _ in 0..200 {
            let next = m.step(10.0, &only(Axis::Stroke, Target::Script(100.0)), false)[0];
            let v = (next - p) / 0.01;
            // Velocity changes by at most 5000 %/s² × 10 ms = 50 %/s per tick.
            assert!((v - prev_v).abs() <= 50.0 + 1e-6, "dv {}", v - prev_v);
            assert!(next <= 100.0);
            prev_v = v;
            p = next;
        }
        assert!((p - 100.0).abs() < 1e-6, "ended at {p}");
        m.set_accel(-1.0);
        assert_eq!(m.accel(), 0.0);
        m.set_accel(1.0);
        assert_eq!(m.accel(), ACCEL_MIN);
    }
}
