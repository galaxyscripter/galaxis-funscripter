//! Extra axes made from a stroke script, by rules (no machine learning), and script
//! simplification.
//!
//! Every generator works from the stroke's turning points (the tops and bottoms of each
//! stroke), so the new axes move in time with it:
//! - Pitch tilts with depth: forward at the bottom of a stroke, back at the top.
//! - Surge leans in while the stroke goes down and back while it comes up, more when faster.
//! - Twist turns one way on one stroke and the other way on the next, as deep as the stroke.
//! - Roll rocks side to side like twist, half a stroke later and a little smaller.
//! - Sway drifts slowly from side to side over about four strokes.
//!
//! Intensity (0–100) scales how far each axis moves from centre; smoothing (0–100) averages
//! neighbouring points. Long pauses in the stroke bring the axis back to centre.

use crate::funscript::{Action, Script};
use crate::tcode::Axis;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rule {
    /// 0–100.
    pub intensity: f64,
    /// 0–100.
    pub smoothing: f64,
}

/// A pause in the stroke longer than this sends generated axes back to centre.
const PAUSE_MS: i64 = 2500;

/// The stroke's turning points (and its first and last point).
fn turning_points(a: &[Action]) -> Vec<Action> {
    let mut out: Vec<Action> = Vec::new();
    for (i, x) in a.iter().enumerate() {
        if i == 0 || i + 1 == a.len() {
            out.push(*x);
            continue;
        }
        let d1 = x.pos - a[i - 1].pos;
        let d2 = a[i + 1].pos - x.pos;
        if d1 * d2 < 0.0 || (d1 != 0.0 && d2 == 0.0) {
            out.push(*x);
        }
    }
    out
}

fn smooth(points: &mut [Action], smoothing: f64) {
    let r = (smoothing.clamp(0.0, 100.0) / 100.0 * 3.0).round() as usize;
    if r == 0 || points.len() < 3 {
        return;
    }
    let src: Vec<f64> = points.iter().map(|p| p.pos).collect();
    for i in 0..points.len() {
        let (lo, hi) = (i.saturating_sub(r), (i + r).min(src.len() - 1));
        let mut sum = 0.0;
        let mut wsum = 0.0;
        for (j, v) in src.iter().enumerate().take(hi + 1).skip(lo) {
            let w = (r + 1 - i.abs_diff(j)) as f64;
            sum += v * w;
            wsum += w;
        }
        points[i].pos = sum / wsum;
    }
}

/// Adds a return to centre around long pauses, so a still stroke means a still axis.
fn settle_in_pauses(points: Vec<Action>) -> Vec<Action> {
    let mut out: Vec<Action> = Vec::with_capacity(points.len());
    for p in points {
        if let Some(prev) = out.last().copied() {
            if p.at - prev.at > PAUSE_MS && (prev.pos != 50.0 || p.pos != 50.0) {
                out.push(Action {
                    at: prev.at + 600,
                    pos: 50.0,
                });
                out.push(Action {
                    at: p.at - 600,
                    pos: 50.0,
                });
            }
        }
        out.push(p);
    }
    out
}

/// Generates `axis` from `stroke`. Returns None for axes there's no rule for.
pub fn generate(stroke: &Script, axis: Axis, rule: Rule) -> Option<Script> {
    let a = &stroke.actions;
    let amp = rule.intensity.clamp(0.0, 100.0) / 100.0 * 50.0;
    let turns = turning_points(a);
    let mut pts: Vec<Action> = match axis {
        Axis::Pitch => a
            .iter()
            .map(|x| Action {
                at: x.at,
                pos: 50.0 + (x.pos - 50.0) / 50.0 * amp * 0.8,
            })
            .collect(),
        Axis::Surge => {
            let mut v = Vec::with_capacity(a.len() * 2);
            for w in a.windows(2) {
                v.push(Action {
                    at: w[0].at,
                    pos: 50.0,
                });
                let dt = (w[1].at - w[0].at).max(1) as f64;
                let speed = (w[1].pos - w[0].pos) / dt * 1000.0; // %/s, negative = going down
                let lean = (-speed / 400.0).clamp(-1.0, 1.0);
                v.push(Action {
                    at: (w[0].at + w[1].at) / 2,
                    pos: 50.0 + lean * amp,
                });
            }
            if let Some(last) = a.last() {
                v.push(Action {
                    at: last.at,
                    pos: 50.0,
                });
            }
            v
        }
        Axis::Twist | Axis::Roll => {
            let roll = axis == Axis::Roll;
            let mut v = Vec::with_capacity(turns.len());
            for (k, t) in turns.iter().enumerate() {
                let depth = if k == 0 {
                    0.0
                } else {
                    ((t.pos - turns[k - 1].pos).abs() / 100.0).min(1.0)
                };
                // One way on one stroke, the other way on the next (a stroke = two turning
                // points); roll is half a stroke behind twist.
                let cycle = (k + usize::from(roll)) / 2;
                let sign = if cycle % 2 == 0 { 1.0 } else { -1.0 };
                let scale = if roll { 0.7 } else { 1.0 };
                v.push(Action {
                    at: t.at,
                    pos: 50.0 + sign * amp * scale * depth,
                });
            }
            v
        }
        Axis::Sway => turns
            .iter()
            .enumerate()
            .map(|(k, t)| Action {
                at: t.at,
                pos: 50.0 + amp * 0.8 * (std::f64::consts::TAU * k as f64 / 8.0).sin(),
            })
            .collect(),
        Axis::Stroke | Axis::Vibe | Axis::Suction => return None,
    };
    smooth(&mut pts, rule.smoothing);
    let mut pts = settle_in_pauses(pts);
    for p in &mut pts {
        p.pos = p.pos.clamp(0.0, 100.0);
    }
    pts.dedup_by_key(|p| p.at);
    if pts.is_empty() {
        return None;
    }
    Some(Script { actions: pts })
}

/// Crossfade between the script and generated motion at each end of a filled gap.
const GAP_FADE_MS: i64 = 600;

/// Stretches of `actions` longer than `gap_ms` in which nothing happens, inside the span the
/// stroke covers: before the first point, after the last, and between points (or a run of
/// points that hardly move).
pub fn gaps(actions: &[Action], span: (i64, i64), gap_ms: i64) -> Vec<(i64, i64)> {
    let gap = gap_ms.max(2 * GAP_FADE_MS + 200);
    let mut out = Vec::new();
    let Some((first, last)) = actions.first().zip(actions.last()) else {
        if span.1 - span.0 > gap {
            out.push(span);
        }
        return out;
    };
    if first.at - span.0 > gap {
        out.push((span.0, first.at));
    }
    let mut start = *first;
    for (k, a) in actions.iter().enumerate().skip(1) {
        let prev = actions[k - 1];
        // A long stretch without points is a gap even if the script ends up elsewhere.
        if a.at - prev.at > gap {
            if prev.at - start.at > gap {
                out.push((start.at, prev.at));
            }
            out.push((prev.at, a.at));
            start = *a;
        } else if (a.pos - start.pos).abs() > 2.0 {
            if prev.at - start.at > gap {
                out.push((start.at, prev.at));
            }
            start = *a;
        }
    }
    if last.at - start.at > gap {
        out.push((start.at, last.at));
    }
    if span.1 - last.at > gap {
        out.push((last.at, span.1));
    }
    out
}

/// `script` with `generated` motion inside its long gaps, eased in and out.
pub fn fill_gaps(script: &Script, generated: &Script, span: (i64, i64), gap_ms: i64) -> Script {
    let mut out: Vec<Action> = Vec::with_capacity(script.actions.len());
    let gaps = gaps(&script.actions, span, gap_ms);
    let inside = |t: i64| gaps.iter().any(|(a, b)| t > *a && t < *b);
    out.extend(script.actions.iter().filter(|a| !inside(a.at)));
    for (a, b) in &gaps {
        let first = script.actions.first().is_none_or(|f| *b <= f.at);
        let last = script.actions.last().is_none_or(|l| *a >= l.at);
        // No crossfade needed where there is no script on that side.
        let from = if first { *a } else { a + GAP_FADE_MS };
        let to = if last { *b } else { b - GAP_FADE_MS };
        out.extend(
            generated
                .actions
                .iter()
                .filter(|g| g.at >= from && g.at <= to)
                .copied(),
        );
    }
    out.sort_by_key(|a| a.at);
    out.dedup_by_key(|a| a.at);
    Script { actions: out }
}

/// Fewer points, same motion: drops every point the line between its neighbours already
/// passes within `tolerance` (% of travel) of. First and last points are kept.
pub fn simplify(actions: &[Action], tolerance: f64) -> Vec<Action> {
    let n = actions.len();
    if n < 3 || tolerance <= 0.0 {
        return actions.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo + 1 {
            continue;
        }
        let (a, b) = (actions[lo], actions[hi]);
        let span = (b.at - a.at).max(1) as f64;
        let mut worst = (0.0, lo);
        for (i, p) in actions.iter().enumerate().take(hi).skip(lo + 1) {
            let line = a.pos + (b.pos - a.pos) * ((p.at - a.at) as f64 / span);
            let err = (p.pos - line).abs();
            if err > worst.0 {
                worst = (err, i);
            }
        }
        if worst.0 > tolerance {
            keep[worst.1] = true;
            stack.push((lo, worst.1));
            stack.push((worst.1, hi));
        }
    }
    actions
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(a, _)| *a)
        .collect()
}

/// A standard single-axis funscript file (positions rounded to whole numbers).
pub fn to_funscript(actions: &[Action]) -> String {
    let body: Vec<String> = actions
        .iter()
        .map(|a| {
            format!(
                "{{\"at\":{},\"pos\":{}}}",
                a.at,
                a.pos.round().clamp(0.0, 100.0) as i64
            )
        })
        .collect();
    format!(
        "{{\"version\":\"1.0\",\"inverted\":false,\"range\":100,\"metadata\":{{\"creator\":\"Galaxis Funscriptor (generated)\"}},\"actions\":[{}]}}\n",
        body.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strokes(n: usize, period: i64) -> Script {
        let actions = (0..n)
            .map(|i| Action {
                at: i as i64 * period / 2,
                pos: if i % 2 == 0 { 0.0 } else { 100.0 },
            })
            .collect();
        Script { actions }
    }

    const FULL: Rule = Rule {
        intensity: 100.0,
        smoothing: 0.0,
    };

    #[test]
    fn every_axis_stays_in_range_and_in_time() {
        let s = strokes(40, 800);
        for axis in [
            Axis::Surge,
            Axis::Sway,
            Axis::Twist,
            Axis::Roll,
            Axis::Pitch,
        ] {
            let g = generate(&s, axis, FULL).unwrap();
            assert!(
                g.actions.iter().all(|a| (0.0..=100.0).contains(&a.pos)),
                "{axis:?}"
            );
            assert!(
                g.actions.windows(2).all(|w| w[0].at < w[1].at),
                "{axis:?} sorted"
            );
            assert_eq!(g.actions.first().unwrap().at, 0);
            assert!(g.actions.last().unwrap().at <= s.duration_ms());
            assert!(
                g.actions.iter().any(|a| (a.pos - 50.0).abs() > 20.0),
                "{axis:?} moves"
            );
        }
        assert!(generate(&s, Axis::Stroke, FULL).is_none());
    }

    #[test]
    fn intensity_zero_is_still() {
        let s = strokes(20, 600);
        for axis in [
            Axis::Surge,
            Axis::Sway,
            Axis::Twist,
            Axis::Roll,
            Axis::Pitch,
        ] {
            let g = generate(
                &s,
                axis,
                Rule {
                    intensity: 0.0,
                    smoothing: 50.0,
                },
            )
            .unwrap();
            assert!(g.actions.iter().all(|a| a.pos == 50.0), "{axis:?}");
        }
    }

    #[test]
    fn twist_alternates_each_stroke_and_follows_depth() {
        let g = generate(&strokes(9, 1000), Axis::Twist, FULL).unwrap();
        let p: Vec<f64> = g.actions.iter().map(|a| a.pos).collect();
        // Turning points 1,2 one way; 3,4 the other; …
        assert!(p[1] > 90.0 && p[3] < 10.0 && p[5] > 90.0, "{p:?}");
        let shallow = Script {
            actions: (0..9)
                .map(|i| Action {
                    at: i * 500,
                    pos: if i % 2 == 0 { 40.0 } else { 60.0 },
                })
                .collect(),
        };
        let g = generate(&shallow, Axis::Twist, FULL).unwrap();
        assert!(g
            .actions
            .iter()
            .all(|a| (a.pos - 50.0).abs() <= 10.0 + 1e-9));
    }

    #[test]
    fn pitch_follows_depth_and_surge_leans_into_down_strokes() {
        let s = strokes(4, 1000);
        let pitch = generate(&s, Axis::Pitch, FULL).unwrap();
        assert_eq!(pitch.actions[0].pos, 10.0);
        assert_eq!(pitch.actions[1].pos, 90.0);
        let surge = generate(&s, Axis::Surge, FULL).unwrap();
        // 0 → 100 is going up (out): leans back; 100 → 0 leans in.
        assert!(
            surge.actions[1].pos < 50.0 && surge.actions[3].pos > 50.0,
            "{:?}",
            surge.actions
        );
    }

    #[test]
    fn pauses_return_to_centre() {
        let mut s = strokes(6, 600);
        let last = s.actions.last().unwrap().at;
        s.actions.push(Action {
            at: last + 10_000,
            pos: 0.0,
        });
        s.actions.push(Action {
            at: last + 10_300,
            pos: 100.0,
        });
        let g = generate(&s, Axis::Twist, FULL).unwrap();
        assert!(g
            .actions
            .iter()
            .any(|a| a.at > last && a.at < last + 10_000 && a.pos == 50.0));
    }

    #[test]
    fn smoothing_softens_the_swings() {
        let s = strokes(40, 800);
        let raw = generate(&s, Axis::Twist, FULL).unwrap();
        let soft = generate(
            &s,
            Axis::Twist,
            Rule {
                intensity: 100.0,
                smoothing: 100.0,
            },
        )
        .unwrap();
        let spread = |g: &Script| g.actions.iter().map(|a| (a.pos - 50.0).abs()).sum::<f64>();
        assert!(spread(&soft) < spread(&raw));
    }

    #[test]
    fn simplify_keeps_the_motion_with_fewer_points() {
        // A dense, wobbly sine.
        let dense: Vec<Action> = (0..2000)
            .map(|i| Action {
                at: i * 10,
                pos: 50.0 + 45.0 * (i as f64 * 0.01).sin(),
            })
            .collect();
        let s = simplify(&dense, 1.0);
        assert!(s.len() < dense.len() / 10, "{} points", s.len());
        assert_eq!(s.first(), dense.first());
        assert_eq!(s.last(), dense.last());
        let script = Script { actions: s };
        for a in &dense {
            assert!((script.position_at(a.at as f64) - a.pos).abs() <= 1.0 + 1e-9);
        }
        assert_eq!(simplify(&dense[..2], 1.0).len(), 2);
    }

    #[test]
    fn writes_a_standard_funscript() {
        let json = to_funscript(&[Action { at: 0, pos: 12.4 }, Action { at: 100, pos: 99.6 }]);
        let back = Script::parse(&json).unwrap();
        assert_eq!(
            back.actions,
            vec![
                Action { at: 0, pos: 12.0 },
                Action {
                    at: 100,
                    pos: 100.0
                }
            ]
        );
    }

    #[test]
    fn gaps_are_filled_and_the_rest_is_untouched() {
        let mut a: Vec<Action> = Vec::new();
        for k in 0..20 {
            a.push(Action {
                at: 5000 + k * 250,
                pos: if k % 2 == 0 { 20.0 } else { 80.0 },
            });
        }
        for k in 0..20 {
            a.push(Action {
                at: 30_000 + k * 250,
                pos: if k % 2 == 0 { 20.0 } else { 80.0 },
            });
        }
        let script = Script { actions: a.clone() };
        let gen = Script {
            actions: (0..400)
                .map(|k| Action {
                    at: k * 100,
                    pos: 50.0 + (k % 2) as f64 * 10.0,
                })
                .collect(),
        };
        let g = gaps(&a, (0, 40_000), 4000);
        assert_eq!(g.len(), 3, "{g:?}");
        let f = fill_gaps(&script, &gen, (0, 40_000), 4000);
        for x in &a {
            assert!(f.actions.contains(x));
        }
        let mid: Vec<_> = f
            .actions
            .iter()
            .filter(|x| x.at > 9750 && x.at < 30_000)
            .collect();
        assert!(mid.len() > 100);
        assert!(mid[0].at >= 9750 + GAP_FADE_MS && mid[mid.len() - 1].at <= 30_000 - GAP_FADE_MS);
        assert!(f.actions.windows(2).all(|w| w[0].at < w[1].at));
        // A script without gaps is returned as it was.
        assert_eq!(fill_gaps(&script, &gen, (5000, 9750), 60_000).actions, a);
    }

    #[test]
    fn a_flat_stretch_counts_as_a_gap() {
        let mut a: Vec<Action> = (0..10)
            .map(|k| Action {
                at: k * 300,
                pos: (k % 2) as f64 * 100.0,
            })
            .collect();
        a.extend((10..60).map(|k| Action {
            at: k * 300,
            pos: 50.0,
        }));
        a.extend((60..70).map(|k| Action {
            at: k * 300,
            pos: (k % 2) as f64 * 100.0,
        }));
        assert_eq!(gaps(&a, (0, 21_000), 5000).len(), 1);
    }
}
