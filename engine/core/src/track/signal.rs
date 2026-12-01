//! Turning followed motion into script points: rhythm, adaptive smoothing, peaks, ranges.

use crate::funscript::Action;

pub fn percentile(v: &[f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s: Vec<f32> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if s.is_empty() {
        return 0.0;
    }
    s.sort_by(f32::total_cmp);
    s[((s.len() - 1) as f32 * p.clamp(0.0, 1.0)).round() as usize]
}

/// Moving average over `2r + 1` samples; the ends use what there is.
fn mean_filter(v: &[f32], r: usize) -> Vec<f32> {
    let n = v.len();
    let mut sum = vec![0.0f64; n + 1];
    for i in 0..n {
        sum[i + 1] = sum[i] + f64::from(v[i]);
    }
    (0..n)
        .map(|i| {
            // Shrinks evenly near the ends, so a swing there isn't pulled to one side.
            let k = r.min(i).min(n - 1 - i).max(r.min(n - 1) / 3);
            let (lo, hi) = (i.saturating_sub(k), (i + k + 1).min(n));
            ((sum[hi] - sum[lo]) / (hi - lo) as f64) as f32
        })
        .collect()
}

/// Removes slow drift: everything slower than about `window` samples.
pub fn detrend(v: &[f32], window: usize) -> Vec<f32> {
    let r = (window / 2).max(1);
    // Twice: a smoother baseline than one box average gives.
    let base = mean_filter(&mean_filter(v, r), r / 2);
    v.iter().zip(base).map(|(a, b)| a - b).collect()
}

pub fn gaussian(v: &[f32], sigma: f32) -> Vec<f32> {
    if sigma < 0.3 || v.len() < 3 {
        return v.to_vec();
    }
    let r = (sigma * 3.0).ceil() as i32;
    let k: Vec<f32> = (-r..=r)
        .map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp())
        .collect();
    (0..v.len() as i32)
        .map(|i| {
            let (mut s, mut w) = (0.0, 0.0);
            for (j, kw) in (-r..=r).zip(&k) {
                if let Some(x) = v.get((i + j).max(-1) as usize) {
                    s += x * kw;
                    w += kw;
                }
            }
            s / w
        })
        .collect()
}

/// Steadiest repeat time in samples (between `lo` and `hi`) and how strong it is (0–1).
pub fn period(v: &[f32], lo: usize, hi: usize) -> Option<(f32, f32)> {
    let n = v.len();
    let hi = hi.min(n / 2);
    if hi <= lo + 2 {
        return None;
    }
    let mean = v.iter().sum::<f32>() / n as f32;
    let x: Vec<f32> = v.iter().map(|a| a - mean).collect();
    let corr = |lag: usize| -> f32 {
        let (mut ab, mut aa, mut bb) = (0.0f64, 1e-9, 1e-9);
        for i in 0..n - lag {
            let (a, b) = (f64::from(x[i]), f64::from(x[i + lag]));
            ab += a * b;
            aa += a * a;
            bb += b * b;
        }
        (ab / (aa * bb).sqrt()) as f32
    };
    let c: Vec<f32> = (lo..=hi).map(corr).collect();
    let peak = c.iter().copied().fold(0.0, f32::max);
    // The first strong peak, not a multiple of it.
    for i in 1..c.len() - 1 {
        if c[i] > 0.2 && c[i] >= peak * 0.8 && c[i] >= c[i - 1] && c[i] >= c[i + 1] {
            let d = c[i - 1] - 2.0 * c[i] + c[i + 1];
            let f = if d.abs() > 1e-9 {
                0.5 * (c[i - 1] - c[i + 1]) / d
            } else {
                0.0
            };
            return Some(((lo + i) as f32 + f, c[i].min(1.0)));
        }
    }
    None
}

/// Direction in which (x, y) varies most, as a unit vector, and how one-sided that is (0–1).
pub fn main_direction(x: &[f32], y: &[f32]) -> ((f32, f32), f32) {
    let (mut xx, mut xy, mut yy) = (0.0f64, 0.0, 0.0);
    for (a, b) in x.iter().zip(y) {
        xx += f64::from(a * a);
        xy += f64::from(a * b);
        yy += f64::from(b * b);
    }
    let t = 0.5 * (2.0 * xy).atan2(xx - yy);
    let d = ((xx - yy).powi(2) + 4.0 * xy * xy).sqrt();
    let share = if xx + yy > 1e-9 { d / (xx + yy) } else { 0.0 };
    ((t.cos() as f32, t.sin() as f32), share as f32)
}

/// Smooth where the motion is slow, light where it is fast.
pub fn adaptive_smooth(v: &[f32], fps: f32, period: Option<f32>) -> Vec<f32> {
    let p = period.unwrap_or(fps * 0.8);
    let light = gaussian(v, (p * 0.035).clamp(0.4, fps * 0.04));
    let heavy = gaussian(v, (p * 0.12).clamp(1.0, fps * 0.15));
    let speed: Vec<f32> = light
        .iter()
        .enumerate()
        .map(|(i, x)| (x - light[i.saturating_sub(1)]).abs())
        .collect();
    // Over about one stroke, so one stroke is treated alike from end to end.
    let speed = gaussian(&speed, (p * 0.5).max(1.0));
    let fast = percentile(&speed, 0.75).max(1e-6);
    light
        .iter()
        .zip(&heavy)
        .zip(&speed)
        .map(|((l, h), s)| {
            let w = ((s / fast - 0.15) / 0.45).clamp(0.0, 1.0);
            h + (l - h) * w
        })
        .collect()
}

/// Tops and bottoms: (position in samples, value). Swings smaller than `prominence` and
/// turns closer than `gap` samples are ignored.
pub fn peaks(v: &[f32], prominence: f32, gap: f32) -> Vec<(f32, f32)> {
    let n = v.len();
    if n < 3 {
        return Vec::new();
    }
    // Zigzag: a turn counts once the signal has come back by `prominence`.
    let mut out: Vec<(usize, f32)> = Vec::new();
    let (mut hi, mut lo) = ((0usize, v[0]), (0usize, v[0]));
    let mut dir = 0;
    for (i, &x) in v.iter().enumerate() {
        if x > hi.1 {
            hi = (i, x);
        }
        if x < lo.1 {
            lo = (i, x);
        }
        if dir >= 0 && hi.1 - x >= prominence {
            out.push(hi);
            dir = -1;
            lo = (i, x);
        } else if dir <= 0 && x - lo.1 >= prominence {
            out.push(lo);
            dir = 1;
            hi = (i, x);
        }
    }
    match dir {
        1 => out.push(hi),
        -1 => out.push(lo),
        _ => {}
    }
    // Turns too close together: drop the pair with the smallest swing.
    loop {
        let Some((k, _)) = out
            .windows(2)
            .enumerate()
            .filter(|(_, w)| ((w[1].0 - w[0].0) as f32) < gap)
            .min_by(|a, b| {
                (a.1[1].1 - a.1[0].1)
                    .abs()
                    .total_cmp(&(b.1[1].1 - b.1[0].1).abs())
            })
        else {
            break;
        };
        if out.len() <= 2 {
            break;
        }
        out.drain(k..k + 2);
    }
    // Between samples: the top of the parabola through the three around it.
    out.into_iter()
        .map(|(i, x)| {
            if i == 0 || i + 1 >= n {
                return (i as f32, x);
            }
            let (a, b, c) = (v[i - 1], v[i], v[i + 1]);
            let d = a - 2.0 * b + c;
            if d.abs() < 1e-6 {
                return (i as f32, x);
            }
            let f = (0.5 * (a - c) / d).clamp(-0.5, 0.5);
            (i as f32 + f, b - 0.25 * (a - c) * f)
        })
        .collect()
}

/// Script points from peaks: `at` of sample 0 is `start_ms`.
pub fn actions(p: &[(f32, f32)], start_ms: f64, fps: f64) -> Vec<Action> {
    let mut out: Vec<Action> = p
        .iter()
        .map(|(i, v)| Action {
            at: (start_ms + f64::from(*i) * 1000.0 / fps).round() as i64,
            pos: f64::from(*v).clamp(0.0, 100.0).round(),
        })
        .collect();
    out.dedup_by_key(|a| a.at);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(n: usize, p: f32, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f32::consts::TAU * i as f32 / p).sin())
            .collect()
    }

    #[test]
    fn finds_the_rhythm_not_a_multiple() {
        let mut v = wave(300, 23.0, 5.0);
        for (i, x) in v.iter_mut().enumerate() {
            *x += ((i * 7919) % 17) as f32 * 0.1;
        }
        let (p, s) = period(&v, 6, 90).unwrap();
        assert!((p - 23.0).abs() < 0.6 && s > 0.8, "{p} {s}");
        assert!(period(&vec![0.0; 300], 6, 90).is_none());
    }

    #[test]
    fn detrend_removes_drift_and_keeps_strokes() {
        let v: Vec<f32> = wave(600, 24.0, 10.0)
            .iter()
            .enumerate()
            .map(|(i, x)| x + i as f32 * 0.5)
            .collect();
        let d = detrend(&v, 90);
        assert!(percentile(&d, 0.95) > 8.0 && percentile(&d, 0.95) < 12.0);
        assert!((d.iter().sum::<f32>() / 600.0).abs() < 0.5);
    }

    #[test]
    fn peaks_land_on_the_turns() {
        let v = wave(240, 24.0, 10.0);
        let p = peaks(&v, 3.0, 5.0);
        let tops: Vec<f32> = p.iter().filter(|x| x.1 > 5.0).map(|x| x.0).collect();
        assert_eq!(tops.len(), 10);
        for (k, t) in tops.iter().enumerate() {
            assert!((t - (6.0 + 24.0 * k as f32)).abs() < 0.15, "{t}");
        }
        // Ripples are ignored.
        let noisy: Vec<f32> = v
            .iter()
            .enumerate()
            .map(|(i, x)| x + if i % 2 == 0 { 0.8 } else { -0.8 })
            .collect();
        assert!(peaks(&noisy, 4.0, 6.0).len() <= 22);
    }

    #[test]
    fn main_direction_is_found() {
        let t = wave(200, 20.0, 5.0);
        let x: Vec<f32> = t.iter().map(|v| v * 0.6).collect();
        let y: Vec<f32> = t.iter().map(|v| v * 0.8).collect();
        let (d, share) = main_direction(&x, &y);
        assert!((d.0.abs() - 0.6).abs() < 0.01 && (d.1.abs() - 0.8).abs() < 0.01 && share > 0.99);
    }

    #[test]
    fn slow_parts_are_smoothed_more() {
        let mut v = wave(200, 20.0, 10.0);
        v.extend(vec![0.0; 200]);
        for (i, x) in v.iter_mut().enumerate() {
            *x += if i % 2 == 0 { 0.5 } else { -0.5 };
        }
        let s = adaptive_smooth(&v, 30.0, Some(20.0));
        let rough = |r: std::ops::Range<usize>| r.map(|i| (s[i] - s[i - 1]).abs()).sum::<f32>();
        assert!(rough(300..390) < 6.0, "{}", rough(300..390));
        assert!(percentile(&s[20..180], 0.98) > 8.5);
    }
}
