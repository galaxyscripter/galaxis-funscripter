//! Script shaping, in script space (0–100), before the feel preset and the device's range:
//!
//! script fixes (sensitivity, limits, invert, per axis) → ignore micro-movements → curve
//! (linear / smooth / ease) + turnaround softness → smoothing → humanize
//!
//! Nothing here can push a value outside 0–100, and the motion pipeline after it still
//! applies the range limits and speed cap, so shaping can never make motion unsafe.
//! Any change (new smoothing preset, fix or source) crossfades from the old motion.

use crate::funscript::{Action, Script};
use crate::gain;
use crate::motion::{limit, neutral, Fade, AXES};
use crate::scripts::ScriptSet;
use crate::tcode::Axis;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    /// Straight lines between script points (what the script author drew).
    Linear,
    /// Smooth curve through the points that never overshoots them (monotone cubic).
    Smooth,
    /// Slow in and out of every change of direction, over the whole stroke.
    Ease,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shaping {
    pub curve: Curve,
    /// Per axis: averages the script over a window of this many ms, centred on now.
    /// Centred, because the script's future is known: smoothing adds no lag.
    pub window_ms: [f64; AXES],
    /// The motion slows into and out of each change of direction over about this long.
    pub turn_ms: f64,
    /// Moves smaller than this (% of travel) are skipped. 0 keeps every point.
    pub micro: f64,
    /// Slow, natural variation in timing (± ms) and depth (± %).
    pub human_ms: f64,
    pub human_depth: f64,
    /// Curve into limits instead of flat-topping.
    pub soft: bool,
}

impl Default for Shaping {
    fn default() -> Self {
        Shaping {
            curve: Curve::Linear,
            window_ms: [0.0; AXES],
            turn_ms: 0.0,
            micro: 0.0,
            human_ms: 0.0,
            human_depth: 0.0,
            soft: false,
        }
    }
}

pub const WINDOW_MAX_MS: f64 = 1500.0;

impl Shaping {
    pub fn sanitised(self) -> Shaping {
        let num = |v: f64, hi: f64| if v.is_finite() { v.clamp(0.0, hi) } else { 0.0 };
        Shaping {
            curve: self.curve,
            window_ms: self.window_ms.map(|w| num(w, WINDOW_MAX_MS)),
            turn_ms: num(self.turn_ms, 500.0),
            micro: num(self.micro, 50.0),
            human_ms: num(self.human_ms, 250.0),
            human_depth: num(self.human_depth, 40.0),
            soft: self.soft,
        }
    }
}

/// Corrections for one axis of one video's script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisFix {
    /// Scales movement around the middle; 1 = as written.
    pub sensitivity: f64,
    pub lo: f64,
    pub hi: f64,
    pub invert: bool,
    /// Added to the video's timing offset. Positive = this axis moves later.
    pub offset_ms: f64,
}

impl Default for AxisFix {
    fn default() -> Self {
        AxisFix {
            sensitivity: 1.0,
            lo: 0.0,
            hi: 100.0,
            invert: false,
            offset_ms: 0.0,
        }
    }
}

impl AxisFix {
    pub fn sanitised(self) -> AxisFix {
        let num =
            |v: f64, lo: f64, hi: f64, d: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let (a, b) = (
            num(self.lo, 0.0, 100.0, 0.0),
            num(self.hi, 0.0, 100.0, 100.0),
        );
        AxisFix {
            sensitivity: num(self.sensitivity, 0.0, 3.0, 1.0),
            lo: a.min(b),
            hi: a.max(b),
            invert: self.invert,
            offset_ms: num(self.offset_ms, -2000.0, 2000.0, 0.0),
        }
    }

    /// `k`: the feel preset's intensity. `cap`: the fastest the axis may move, script %/s.
    fn apply(&self, axis: Axis, actions: &[Action], k: f64, cap: f64, soft: bool) -> Vec<Action> {
        let c = neutral(axis);
        let k = self.sensitivity * k;
        let flipped: Vec<Action> = actions
            .iter()
            .map(|a| Action {
                at: a.at,
                pos: if self.invert { 100.0 - a.pos } else { a.pos },
            })
            .collect();
        // Vibration and suction are levels, not strokes: scaled from zero.
        let grown = if c > 0.0 {
            gain::grow(&flipped, k, cap)
        } else {
            flipped
                .iter()
                .map(|a| Action {
                    at: a.at,
                    pos: a.pos * k,
                })
                .collect()
        };
        let wide: Vec<f64> = grown.iter().map(|a| a.pos).collect();
        let reach = wide
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        actions
            .iter()
            .zip(wide)
            .map(|(a, v)| Action {
                at: a.at,
                pos: limit(v, self.lo, self.hi, reach.0, reach.1, soft),
            })
            .collect()
    }
}

/// One script, prepared for fast lookups with the current shaping.
#[derive(Debug, Clone)]
struct Prepared {
    actions: Vec<Action>,
    /// Monotone cubic slopes at each action (position per ms).
    slopes: Vec<f64>,
    /// Each action is a change of direction (or a hold, or an end).
    turn: Vec<bool>,
}

impl Prepared {
    fn new(
        axis: Axis,
        script: &Script,
        fix: &AxisFix,
        (k, cap): (f64, f64),
        shaping: &Shaping,
    ) -> Prepared {
        let fixed = fix.apply(axis, &script.actions, k, cap, shaping.soft);
        let actions = drop_micro(&fixed, shaping.micro);
        let n = actions.len();
        let turn = (0..n)
            .map(|i| {
                if i == 0 || i + 1 == n {
                    return true;
                }
                let a = actions[i].pos - actions[i - 1].pos;
                let b = actions[i + 1].pos - actions[i].pos;
                a * b <= 0.0
            })
            .collect();
        let slopes = monotone_slopes(&actions);
        Prepared {
            actions,
            slopes,
            turn,
        }
    }

    /// Position at `t` before smoothing and humanize.
    fn base(&self, t: f64, curve: Curve, turn_ms: f64) -> f64 {
        let a = &self.actions;
        let (first, last) = (a[0], a[a.len() - 1]);
        if t <= first.at as f64 {
            return first.pos;
        }
        if t >= last.at as f64 {
            return last.pos;
        }
        let i = a.partition_point(|x| (x.at as f64) <= t) - 1;
        let (p, n) = (a[i], a[i + 1]);
        let h = (n.at - p.at) as f64;
        let u = (t - p.at as f64) / h;
        let linear = p.pos + (n.pos - p.pos) * u;
        let base = match curve {
            Curve::Linear | Curve::Ease => linear,
            Curve::Smooth => {
                // Cubic Hermite with Fritsch–Carlson slopes: stays between p and n.
                let (u2, u3) = (u * u, u * u * u);
                let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
                let h10 = u3 - 2.0 * u2 + u;
                let h01 = -2.0 * u3 + 3.0 * u2;
                let h11 = u3 - u2;
                h00 * p.pos + h10 * h * self.slopes[i] + h01 * n.pos + h11 * h * self.slopes[i + 1]
            }
        };
        // How much of this stroke the turnaround softness covers.
        let w = if curve == Curve::Ease {
            1.0
        } else {
            (2.0 * turn_ms / h).min(1.0)
        };
        if w <= 0.0 {
            return base;
        }
        // Turnaround easing: slow in/out only at ends that change direction.
        let ease = |u: f64| match (self.turn[i], self.turn[i + 1]) {
            (true, true) => u * u * (3.0 - 2.0 * u),
            (true, false) => u * u * (2.0 - u),
            (false, true) => {
                let s = 1.0 - u;
                1.0 - s * s * (2.0 - s)
            }
            (false, false) => u,
        };
        let mut f = ease(u);
        // Once the whole stroke is eased, more softness lingers at the ends: eased again, up to
        // twice over. Each pass keeps 0–1 and stays monotone, so it still can't overshoot.
        let mut more = (2.0 * turn_ms / h - 1.0).clamp(0.0, 2.0);
        while more > 0.0 {
            f += (ease(f) - f) * more.min(1.0);
            more -= 1.0;
        }
        let eased = p.pos + (n.pos - p.pos) * f;
        // Both are monotone between p and n, so the mix is too: no overshoot.
        base + (eased - base) * w
    }
}

/// Skips points that move less than `threshold` from the last point kept.
/// The first and last points are always kept, and a hold (twitches that come back to where
/// they began) stays a hold instead of turning into a slow drift to the next point.
fn drop_micro(actions: &[Action], threshold: f64) -> Vec<Action> {
    if threshold <= 0.0 || actions.len() < 3 {
        return actions.to_vec();
    }
    let mut out = vec![actions[0]];
    let mut skipped: Option<Action> = None;
    let keep = |out: &mut Vec<Action>, a: Action, skipped: &mut Option<Action>| {
        let last = out[out.len() - 1];
        if let Some(s) = skipped.take() {
            if (s.pos - last.pos).abs() <= threshold / 2.0 {
                out.push(Action {
                    at: s.at,
                    pos: last.pos,
                });
            }
        }
        out.push(a);
    };
    for a in &actions[1..actions.len() - 1] {
        if (a.pos - out[out.len() - 1].pos).abs() >= threshold {
            keep(&mut out, *a, &mut skipped);
        } else {
            skipped = Some(*a);
        }
    }
    keep(&mut out, actions[actions.len() - 1], &mut skipped);
    out
}

/// Fritsch–Carlson slopes: zero at peaks and holds, so the curve never overshoots a point.
fn monotone_slopes(a: &[Action]) -> Vec<f64> {
    let n = a.len();
    if n < 2 {
        return vec![0.0; n];
    }
    let d: Vec<f64> = a
        .windows(2)
        .map(|w| (w[1].pos - w[0].pos) / ((w[1].at - w[0].at).max(1) as f64))
        .collect();
    let h: Vec<f64> = a
        .windows(2)
        .map(|w| (w[1].at - w[0].at).max(1) as f64)
        .collect();
    let mut m = vec![0.0; n];
    for k in 1..n - 1 {
        if d[k - 1] * d[k] <= 0.0 {
            continue;
        }
        let w1 = 2.0 * h[k] + h[k - 1];
        let w2 = h[k] + 2.0 * h[k - 1];
        m[k] = (w1 + w2) / (w1 / d[k - 1] + w2 / d[k]);
    }
    // Ends start and stop from rest.
    m
}

/// Slow, smooth pseudo-random wobble in -1..1, different per axis and per `seed`.
fn wobble(axis: Axis, seed: f64, t_ms: f64) -> f64 {
    let s = t_ms / 1000.0;
    let ph = axis as usize as f64 * 1.7 + seed * 2.3;
    0.55 * (s * 0.61 + ph).sin()
        + 0.3 * (s * 1.37 + ph * 1.9).sin()
        + 0.15 * (s * 2.93 + ph * 0.7).sin()
}

/// One complete way of playing the scripts: what's loaded, how it's fixed and shaped.
#[derive(Debug, Clone)]
struct Layer {
    shaping: Shaping,
    fixes: [AxisFix; AXES],
    /// Feel intensity, and the speed limit it has to respect (script %/s), per axis.
    gains: [(f64, f64); AXES],
    source: ScriptSet,
    prepared: [Option<Prepared>; AXES],
}

impl Layer {
    fn prepare(&mut self) {
        self.prepared = Axis::ALL.map(|a| {
            self.source
                .get(a)
                .filter(|s| !s.actions.is_empty())
                .map(|s| {
                    let i = a as usize;
                    Prepared::new(a, s, &self.fixes[i], self.gains[i], &self.shaping)
                })
        });
    }

    fn position(&self, axis: Axis, t: f64, extra_window: f64) -> Option<f64> {
        let p = self.prepared[axis as usize].as_ref()?;
        let s = &self.shaping;
        let mut t = t - self.fixes[axis as usize].offset_ms;
        if s.human_ms > 0.0 {
            // The same drift on every axis, so they stay together.
            t += s.human_ms * wobble(Axis::Stroke, 5.0, t);
        }
        let base = |t: f64| p.base(t, s.curve, s.turn_ms);
        // Smoothing: triangular-weighted average over a window centred on t.
        let w = (s.window_ms[axis as usize] + extra_window).clamp(0.0, WINDOW_MAX_MS);
        let mut pos = if w < 1.0 {
            base(t)
        } else {
            // Enough samples for the window: a wide one read too sparsely would ripple.
            let half = (w / 60.0).ceil().clamp(4.0, 25.0) as i32;
            let (mut sum, mut total) = (0.0, 0.0);
            for k in -half..=half {
                let wt = f64::from(half + 1 - k.abs());
                sum += wt * base(t + w * f64::from(k) / f64::from(2 * half));
                total += wt;
            }
            sum / total
        };
        let centre = neutral(axis);
        if s.human_depth > 0.0 {
            let d = s.human_depth / 100.0 * 2.0;
            // Depth breathes; the middle drifts by half as much.
            let depth = 1.0 - d * (0.5 + 0.5 * wobble(axis, 0.0, t));
            let drift = if centre > 0.0 {
                d * 25.0 * wobble(axis, 1.0, t)
            } else {
                0.0
            };
            pos = centre + (pos - centre) * depth + drift;
        }
        Some(if pos.is_finite() {
            pos.clamp(0.0, 100.0)
        } else {
            centre
        })
    }
}

/// The current video's scripts, shaped.
#[derive(Debug, Clone)]
pub struct Shaper {
    cur: Layer,
    /// What was playing before the last change, while crossfading from it.
    prev: Option<Box<Layer>>,
    fade: Fade<1>,
    /// Live smoothness nudge: ms added to every window.
    extra: Fade<1>,
}

impl Default for Shaper {
    fn default() -> Self {
        Shaper {
            cur: Layer {
                shaping: Shaping::default(),
                fixes: [AxisFix::default(); AXES],
                gains: [(1.0, f64::MAX); AXES],
                source: ScriptSet::default(),
                prepared: Default::default(),
            },
            prev: None,
            fade: Fade::new([1.0]),
            extra: Fade::new([0.0]),
        }
    }
}

impl Shaper {
    pub fn new() -> Shaper {
        Shaper::default()
    }

    pub fn shaping(&self) -> Shaping {
        self.cur.shaping
    }

    pub fn scripts(&self) -> &ScriptSet {
        &self.cur.source
    }

    /// Starts a crossfade from what's playing now (one already running just carries on).
    fn change(&mut self, ms: f64, f: impl FnOnce(&mut Layer)) {
        if ms > 0.0 && !self.cur.source.is_empty() && self.prev.is_none() {
            self.prev = Some(Box::new(self.cur.clone()));
            self.fade = Fade::new([0.0]);
            self.fade.set([1.0], ms);
        }
        f(&mut self.cur);
        self.cur.prepare();
    }

    /// A new video: no crossfade.
    pub fn set_scripts(&mut self, scripts: ScriptSet) {
        self.prev = None;
        self.change(0.0, |l| l.source = scripts);
    }

    /// The same video from different sources: crossfades.
    pub fn swap_scripts(&mut self, scripts: ScriptSet, ms: f64) {
        self.change(ms, |l| l.source = scripts);
    }

    pub fn set_shaping(&mut self, s: Shaping, ms: f64) {
        let s = s.sanitised();
        if s != self.cur.shaping {
            self.change(ms, |l| l.shaping = s);
        }
    }

    pub fn set_fixes(&mut self, fixes: [AxisFix; AXES], ms: f64) {
        let fixes = fixes.map(AxisFix::sanitised);
        if fixes != self.cur.fixes {
            self.change(ms, |l| l.fixes = fixes);
        }
    }

    /// The feel preset's intensity per axis, with the speed it must stay under (script %/s).
    pub fn set_gains(&mut self, gains: [(f64, f64); AXES], ms: f64) {
        let differs = (0..AXES).any(|i| {
            let (now, new) = (self.cur.gains[i], gains[i]);
            let used = |k: f64| (k * self.cur.fixes[i].sensitivity - 1.0).abs() > 1e-9;
            // The speed limit matters only where something grows.
            now.0 != new.0 || (now.1 - new.1).abs() > 0.01 && used(new.0)
        });
        if differs {
            self.change(ms, |l| l.gains = gains);
        } else {
            self.cur.gains = gains;
        }
    }

    /// Live smoothness, ms (can be negative).
    pub fn set_extra_window(&mut self, ms: f64) {
        let v = if ms.is_finite() {
            ms.clamp(-WINDOW_MAX_MS, WINDOW_MAX_MS)
        } else {
            0.0
        };
        self.extra.set([v], crate::motion::NUDGE_MS);
    }

    pub fn advance(&mut self, dt: f64) {
        self.extra.advance(dt);
        self.fade.advance(dt);
        if !self.fade.fading() {
            self.prev = None;
        }
    }

    pub fn has(&self, axis: Axis) -> bool {
        self.cur.prepared[axis as usize].is_some()
    }

    /// Shaped script position (0–100) for `axis` at script time `t`, or None without a script.
    pub fn position(&self, axis: Axis, t: f64) -> Option<f64> {
        let x = self.extra.now()[0];
        let now = self.cur.position(axis, t, x);
        let Some(prev) = &self.prev else { return now };
        let before = prev.position(axis, t, x);
        if now.is_none() && before.is_none() {
            return None;
        }
        let w = self.fade.now()[0];
        let (a, b) = (
            before.unwrap_or(neutral(axis)),
            now.unwrap_or(neutral(axis)),
        );
        Some(a + (b - a) * w)
    }

    /// The same, but only what's being moved to (drawing, not playing).
    pub fn settled_position(&self, axis: Axis, t: f64) -> Option<f64> {
        self.cur.position(axis, t, self.extra.now()[0])
    }

    /// The script alone, unfixed and unshaped (the grey "as written" line).
    pub fn written(&self, axis: Axis, t: f64) -> Option<f64> {
        self.cur.source.get(axis).map(|s| s.position_at(t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripts::AxisScript;
    use std::path::PathBuf;

    fn script(points: &[(i64, f64)]) -> Script {
        let actions: Vec<String> = points
            .iter()
            .map(|(at, pos)| format!("{{\"at\":{at},\"pos\":{pos}}}"))
            .collect();
        Script::parse(&format!("{{\"actions\":[{}]}}", actions.join(","))).unwrap()
    }

    fn shaper(points: &[(i64, f64)], s: Shaping) -> Shaper {
        let mut sh = Shaper::new();
        sh.set_shaping(s, 0.0);
        sh.set_scripts(ScriptSet {
            scripts: vec![AxisScript {
                axis: Axis::Stroke,
                path: PathBuf::from("x.funscript"),
                script: script(points),
            }],
            errors: vec![],
        });
        sh
    }

    const STROKES: &[(i64, f64)] = &[
        (0, 0.0),
        (400, 100.0),
        (700, 10.0),
        (1200, 90.0),
        (1500, 0.0),
    ];

    #[test]
    fn default_shaping_is_plain_linear() {
        let sh = shaper(STROKES, Shaping::default());
        let s = script(STROKES);
        for t in (0..1600).step_by(7) {
            let t = t as f64;
            assert!((sh.position(Axis::Stroke, t).unwrap() - s.position_at(t)).abs() < 1e-9);
        }
        assert_eq!(sh.position(Axis::Twist, 100.0), None);
    }

    #[test]
    fn smooth_curve_and_easing_never_overshoot() {
        for curve in [Curve::Linear, Curve::Smooth, Curve::Ease] {
            for turn_ms in [0.0, 50.0, 400.0] {
                let sh = shaper(
                    STROKES,
                    Shaping {
                        curve,
                        turn_ms,
                        ..Shaping::default()
                    },
                );
                let s = script(STROKES);
                for w in STROKES.windows(2) {
                    let (lo, hi) = (w[0].1.min(w[1].1), w[0].1.max(w[1].1));
                    for t in w[0].0..=w[1].0 {
                        let p = sh.position(Axis::Stroke, t as f64).unwrap();
                        assert!(
                            p >= lo - 1e-9 && p <= hi + 1e-9,
                            "{curve:?} {turn_ms} t={t} p={p}"
                        );
                    }
                    // Still passes through every script point.
                    let at = w[0].0 as f64;
                    assert!(
                        (sh.position(Axis::Stroke, at).unwrap() - s.position_at(at)).abs() < 1e-9
                    );
                }
            }
        }
    }

    #[test]
    fn easing_slows_turnarounds() {
        let lin = shaper(STROKES, Shaping::default());
        let eased = shaper(
            STROKES,
            Shaping {
                turn_ms: 400.0,
                ..Shaping::default()
            },
        );
        // Just after the peak at 400 ms, eased motion has moved less.
        let peak = 100.0;
        let a = peak - lin.position(Axis::Stroke, 420.0).unwrap();
        let b = peak - eased.position(Axis::Stroke, 420.0).unwrap();
        assert!(b < a * 0.5, "linear moved {a}, eased {b}");
    }

    #[test]
    fn smoothing_rounds_peaks_without_lag() {
        let sh = shaper(
            &[(0, 0.0), (500, 100.0), (1000, 0.0)],
            Shaping {
                window_ms: [250.0; AXES],
                ..Shaping::default()
            },
        );
        let peak = sh.position(Axis::Stroke, 500.0).unwrap();
        assert!(peak < 100.0 && peak > 80.0, "peak {peak}");
        // Symmetric around the peak: no delay introduced.
        let before = sh.position(Axis::Stroke, 450.0).unwrap();
        let after = sh.position(Axis::Stroke, 550.0).unwrap();
        assert!((before - after).abs() < 1e-9);
    }

    #[test]
    fn micro_movements_are_skipped() {
        let pts = &[
            (0, 50.0),
            (100, 52.0),
            (200, 49.0),
            (300, 51.0),
            (400, 90.0),
            (500, 10.0),
        ];
        let sh = shaper(
            pts,
            Shaping {
                micro: 5.0,
                ..Shaping::default()
            },
        );
        // The wiggle between 0 and 300 ms is gone, and the hold it was part of stays.
        assert_eq!(sh.position(Axis::Stroke, 200.0), Some(50.0));
        assert_eq!(sh.position(Axis::Stroke, 350.0), Some(70.0));
        assert_eq!(sh.position(Axis::Stroke, 500.0), Some(10.0));
    }

    #[test]
    fn strong_settings_really_change_the_motion() {
        let pts: Vec<(i64, f64)> = (0..40)
            .map(|k| (k * 300, if k % 2 == 0 { 0.0 } else { 100.0 }))
            .collect();
        let reach = |s: Shaping| {
            let sh = shaper(&pts, s);
            (3000..9000)
                .step_by(10)
                .map(|t| (sh.position(Axis::Stroke, t as f64).unwrap() - 50.0).abs())
                .fold(0.0, f64::max)
        };
        let window = |ms| Shaping {
            window_ms: [ms; AXES],
            ..Shaping::default()
        };
        assert!(reach(window(120.0)) > 40.0, "gentle end stays gentle");
        assert!(reach(window(900.0)) < 15.0, "{}", reach(window(900.0)));
        // Softness keeps growing after it covers the stroke, and never overshoots.
        let mut last = 100.0;
        for turn_ms in [50.0, 150.0, 250.0, 400.0] {
            let sh = shaper(
                &pts,
                Shaping {
                    turn_ms,
                    ..Shaping::default()
                },
            );
            let early = sh.position(Axis::Stroke, 45.0).unwrap();
            assert!(early < last, "{turn_ms}: {early} after {last}");
            last = early;
            for t in 0..300 {
                let p = sh.position(Axis::Stroke, t as f64).unwrap();
                assert!((0.0..=100.0).contains(&p));
            }
        }
    }

    #[test]
    fn slow_ramps_survive_the_micro_filter() {
        let pts: Vec<(i64, f64)> = (0..=40).map(|k| (k * 100, k as f64 * 2.0)).collect();
        let sh = shaper(
            &pts,
            Shaping {
                micro: 5.0,
                ..Shaping::default()
            },
        );
        for t in (0..4000).step_by(50) {
            let p = sh.position(Axis::Stroke, t as f64).unwrap();
            assert!((p - t as f64 * 0.02).abs() < 2.1, "t {t} p {p}");
        }
    }

    #[test]
    fn fixes_scale_limit_invert_and_shift_one_axis() {
        let mut sh = shaper(&[(0, 20.0), (1000, 80.0)], Shaping::default());
        let mut f = [AxisFix::default(); AXES];
        f[0].sensitivity = 0.5;
        sh.set_fixes(f, 0.0);
        assert_eq!(sh.position(Axis::Stroke, 0.0), Some(35.0));
        assert_eq!(sh.position(Axis::Stroke, 1000.0), Some(65.0));
        f[0].sensitivity = 2.0;
        sh.set_fixes(f, 0.0);
        assert_eq!(sh.position(Axis::Stroke, 1000.0), Some(100.0));
        f[0] = AxisFix {
            invert: true,
            lo: 30.0,
            hi: 60.0,
            offset_ms: 100.0,
            ..AxisFix::default()
        };
        sh.set_fixes(f, 0.0);
        assert_eq!(sh.position(Axis::Stroke, 0.0), Some(60.0));
        assert_eq!(sh.position(Axis::Stroke, 1100.0), Some(30.0));
        f[0].sensitivity = f64::NAN;
        f[0].lo = 90.0;
        f[0].hi = -4.0;
        let c = f[0].sanitised();
        assert_eq!((c.sensitivity, c.lo, c.hi), (1.0, 0.0, 90.0));
    }

    #[test]
    fn changes_crossfade_instead_of_jumping() {
        let mut sh = shaper(&[(0, 100.0), (10_000, 100.0)], Shaping::default());
        let mut f = [AxisFix::default(); AXES];
        f[0].invert = true;
        sh.set_fixes(f, 300.0);
        let mut last = sh.position(Axis::Stroke, 0.0).unwrap();
        assert_eq!(last, 100.0);
        for _ in 0..30 {
            sh.advance(10.0);
            let p = sh.position(Axis::Stroke, 0.0).unwrap();
            assert!((last - p).abs() < 6.0 && p <= last);
            last = p;
        }
        assert_eq!(last, 0.0);
        // Turning the axis off fades to its centre.
        sh.swap_scripts(ScriptSet::default(), 300.0);
        sh.advance(150.0);
        assert_eq!(sh.position(Axis::Stroke, 0.0), Some(25.0));
        sh.advance(200.0);
        assert_eq!(sh.position(Axis::Stroke, 0.0), None);
    }

    #[test]
    fn axes_can_have_their_own_window_and_a_live_nudge() {
        let mut w = [0.0; AXES];
        w[0] = 300.0;
        let mut sh = shaper(
            &[(0, 0.0), (500, 100.0), (1000, 0.0)],
            Shaping {
                window_ms: w,
                ..Shaping::default()
            },
        );
        let own = sh.position(Axis::Stroke, 500.0).unwrap();
        assert!(own < 90.0);
        sh.set_extra_window(-300.0);
        sh.advance(400.0);
        assert_eq!(sh.position(Axis::Stroke, 500.0), Some(100.0));
    }

    #[test]
    fn humanize_varies_but_stays_in_range() {
        let plain = shaper(STROKES, Shaping::default());
        let human = shaper(
            STROKES,
            Shaping {
                human_ms: 20.0,
                human_depth: 10.0,
                ..Shaping::default()
            },
        );
        let mut differs = false;
        for t in (0..1500).step_by(5) {
            let t = t as f64;
            let p = human.position(Axis::Stroke, t).unwrap();
            assert!((0.0..=100.0).contains(&p));
            differs |= (p - plain.position(Axis::Stroke, t).unwrap()).abs() > 0.5;
        }
        assert!(differs);
    }

    #[test]
    fn bad_settings_are_contained() {
        let s = Shaping {
            window_ms: [f64::NAN; AXES],
            turn_ms: 9000.0,
            micro: -3.0,
            human_ms: f64::INFINITY,
            human_depth: 50.0,
            ..Shaping::default()
        }
        .sanitised();
        assert_eq!(
            (
                s.window_ms[0],
                s.turn_ms,
                s.micro,
                s.human_ms,
                s.human_depth
            ),
            (0.0, 500.0, 0.0, 0.0, 40.0)
        );
    }
}
