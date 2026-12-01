//! Script heatmap: how fast the script moves over time, for the timeline and library cards.

use crate::funscript::Action;

/// A bin moving this fast on average (% of travel per second) is full height.
const FULL_SPEED: f64 = 400.0;

/// Average speed of `actions` in `bins` equal slices of `duration_ms`, each 0–1.
pub fn heat(actions: &[Action], duration_ms: f64, bins: usize) -> Vec<f64> {
    let n = bins.clamp(1, 2000);
    let mut out = vec![0.0; n];
    if !(duration_ms.is_finite() && duration_ms > 0.0) {
        return out;
    }
    let width = duration_ms / n as f64;
    for w in actions.windows(2) {
        let (a, b) = (w[0].at as f64, w[1].at as f64);
        let travel = (w[1].pos - w[0].pos).abs();
        if b <= a || travel == 0.0 || b <= 0.0 || a >= duration_ms {
            continue;
        }
        let first = (a / width).floor().max(0.0) as usize;
        let last = ((b / width).floor() as usize).min(n - 1);
        for (i, v) in out.iter_mut().enumerate().take(last + 1).skip(first) {
            let (lo, hi) = (i as f64 * width, (i + 1) as f64 * width);
            let overlap = (b.min(hi) - a.max(lo)).max(0.0);
            *v += travel * overlap / (b - a);
        }
    }
    for v in &mut out {
        // Square root: slow sections stay visible beside fast ones.
        *v = (*v / (width / 1000.0) / FULL_SPEED).clamp(0.0, 1.0).sqrt();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_sections_are_hotter_and_pauses_are_zero() {
        let mut a = Vec::new();
        for i in 0..20 {
            a.push(Action {
                at: i * 500,
                pos: if i % 2 == 0 { 0.0 } else { 50.0 },
            });
        }
        for i in 0..20 {
            a.push(Action {
                at: 20_000 + i * 250,
                pos: if i % 2 == 0 { 0.0 } else { 100.0 },
            });
        }
        let h = heat(&a, 30_000.0, 30);
        assert_eq!(h.len(), 30);
        assert!(h[2] > 0.4 && h[22] > h[2] && h[22] <= 1.0);
        assert!(h[15] < 0.15 && h[28] == 0.0);
    }

    #[test]
    fn bad_input_is_flat() {
        assert_eq!(heat(&[], 1000.0, 4), vec![0.0; 4]);
        assert_eq!(
            heat(&[Action { at: 0, pos: 1.0 }], f64::NAN, 2),
            vec![0.0; 2]
        );
    }
}
