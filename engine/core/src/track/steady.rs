//! Steadier boxes: short jumps taken out, trembling smoothed, strokes left as they are. What was
//! followed stays as it is; this is worked out from it, so it can be changed afterwards.

use super::result::{Body, Raw};
use std::collections::BTreeMap;

/// Unless said otherwise.
pub const USUAL: f32 = 0.4;

/// Fits a parabola over `h` frames on both sides of each: takes trembling out and leaves the tops
/// and bottoms of strokes where they are.
fn smooth(v: &[f32], h: usize) -> Vec<f32> {
    let n = v.len();
    if h < 1 || n < 3 {
        return v.to_vec();
    }
    (0..n)
        .map(|i| {
            // As far as there is on both sides; at the very ends as it is.
            let h = h.min(i).min(n - 1 - i);
            if h < 2 {
                return v[i];
            }
            let m = h as f32;
            let norm = (4.0 * m * m - 1.0) * (2.0 * m + 3.0) / 3.0;
            let mut s = 0.0;
            for (k, x) in v[i - h..=i + h].iter().enumerate() {
                let j = k as f32 - m;
                s += (3.0 * m * m + 3.0 * m - 1.0 - 5.0 * j * j) * x;
            }
            s / norm
        })
        .collect()
}

/// Stretches in which it is suddenly somewhere far off and comes back soon: from, until.
fn jumps(c: &[(f32, f32)], size: f32, fps: f32, fixed: &[usize]) -> (Vec<[usize; 2]>, f32) {
    let n = c.len();
    let step = |i: usize| (c[i].0 - c[i - 1].0).hypot(c[i].1 - c[i - 1].1);
    let mut all: Vec<f32> = (1..n).map(step).collect();
    if all.is_empty() {
        return (Vec::new(), f32::MAX);
    }
    all.sort_by(f32::total_cmp);
    // Far beyond how it usually moves, and far for its size.
    let far = (0.4 * size).max(all[all.len() * 9 / 10] * 2.5);
    let most = (fps * 1.2) as usize;
    let mut out: Vec<[usize; 2]> = Vec::new();
    let mut i = 1;
    while i < n {
        if step(i) > far {
            let from = c[i - 1];
            let back = (i + 1..(i + most).min(n)).find(|j| {
                let d = (c[*j].0 - from.0).hypot(c[*j].1 - from.1);
                step(*j) > far * 0.6 && d < size * 0.5
            });
            if let Some(j) = back.filter(|j| !fixed.iter().any(|f| (i..*j).contains(f))) {
                out.push([i, j]);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    (out, far)
}

/// One body, `k` 0–1. `pins`: frames (of the raw) where it was placed by hand: there it stays.
/// `soft` 0–1: how much more its motion is smoothed, strokes included.
fn body(b: &mut Body, pins: &[usize], k: f32, soft: f32, fps: f32) {
    let n = b.rect.len();
    // Base and tip move slowly, so they bear more.
    let slow = if matches!(b.id, super::plan::BASE | super::plan::TIP) {
        1.8
    } else {
        1.0
    };
    let mut i = 0;
    while i < n {
        if b.rect[i][2] <= 0.0 {
            i += 1;
            continue;
        }
        let z = (i..n).find(|j| b.rect[*j][2] <= 0.0).unwrap_or(n);
        let fixed: Vec<usize> = pins
            .iter()
            .filter(|p| (i..z).contains(p))
            .map(|p| p - i)
            .collect();
        let was: Vec<[f32; 4]> = b.rect[i..z].to_vec();
        let mid = |r: &[f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let mut c: Vec<(f32, f32)> = was.iter().map(mid).collect();
        let size = {
            let mut s: Vec<f32> = was.iter().map(|r| r[2].max(r[3])).collect();
            s.sort_by(f32::total_cmp);
            s[s.len() / 2].max(4.0)
        };
        let (mut short, far) = jumps(&c, size, fps, &fixed);
        if k <= 0.0 {
            short.clear();
        }
        for [a, e] in short {
            let (p, q) = (c[a - 1], c[e]);
            for m in a..e {
                let t = (m + 1 - a) as f32 / (e + 1 - a) as f32;
                c[m] = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
            }
            // Nothing it seemed to do meanwhile counts, the two jumps included.
            for m in a..=e {
                b.q[i + m] = 0.0;
                for t in &mut b.cells {
                    (t.x[i + m], t.y[i + m], t.q[i + m]) = (0.0, 0.0, 0.0);
                }
            }
        }
        let h = if k > 0.0 {
            (fps * (0.02 + 0.2 * k) * slow).round() as usize
        } else {
            0
        };
        // Twice over, so fast little movements go and slow large ones stay.
        let g = (fps * 0.5 * soft * soft.sqrt() * slow).round() as usize;
        // Where it moves on for good (a point put it elsewhere), nothing is drawn across.
        let mut ends = vec![0];
        ends.extend(
            (1..c.len()).filter(|m| (c[*m].0 - c[m - 1].0).hypot(c[*m].1 - c[m - 1].1) > far),
        );
        ends.push(c.len());
        let whole = |v: Vec<f32>, h: usize| -> Vec<f32> {
            ends.windows(2)
                .flat_map(|w| smooth(&v[w[0]..w[1]], h))
                .collect()
        };
        let piece = |m: usize| ends.partition_point(|e| *e <= m);
        let run = |v: Vec<f32>, h: usize| -> Vec<f32> {
            let mut s = whole(v.clone(), h);
            if g > 1 {
                s = whole(whole(s, g), g);
            }
            // Exactly through the points, easing off within half a second.
            let r: Vec<(usize, f32)> = fixed.iter().map(|f| (*f, v[*f] - s[*f])).collect();
            let reach = fps * 0.4;
            for (m, s) in s.iter_mut().enumerate() {
                let (mut sum, mut w) = (0.0, 0.0f32);
                for (f, d) in r.iter().filter(|r| piece(r.0) == piece(m)) {
                    let x = 1.0 - f.abs_diff(m) as f32 / reach;
                    if x > 0.0 {
                        let x = x * x / (1.0 - x + 1e-4);
                        sum += x * d;
                        w += x;
                    }
                }
                *s += sum / w.max(1.0);
            }
            s
        };
        let x = run(c.iter().map(|c| c.0).collect(), h);
        let y = run(c.iter().map(|c| c.1).collect(), h);
        let w = run(was.iter().map(|r| r[2]).collect(), h * 2);
        let l = run(was.iter().map(|r| r[3]).collect(), h * 2);
        if g > 1 {
            // What gets into the script as well.
            for t in &mut b.cells {
                for v in [&mut t.x, &mut t.y] {
                    let s = whole(whole(v[i..z].to_vec(), g), g);
                    v[i..z].copy_from_slice(&s);
                }
            }
        }
        for m in 0..z - i {
            let (w, l) = (w[m].max(1.0), l[m].max(1.0));
            b.rect[i + m] = [x[m] - w / 2.0, y[m] - l / 2.0, w, l];
        }
        if b.tilt.len() == n {
            let mut last = b.tilt[i];
            let v: Vec<f32> = b.tilt[i..z]
                .iter()
                .map(|a| {
                    use std::f32::consts::PI;
                    last += (a - last + PI).rem_euclid(2.0 * PI) - PI;
                    last
                })
                .collect();
            for (t, s) in b.tilt[i..z].iter_mut().zip(run(v, h + h / 2)) {
                *t = s;
            }
        }
        if b.at.len() == n && h > 1 {
            for d in 0..b.at[i].len() {
                if b.at[i..z].iter().all(|a| a.len() > d) {
                    let v = b.at[i..z].iter().map(|a| f32::from(a[d])).collect();
                    for (a, s) in b.at[i..z].iter_mut().zip(run(v, h)) {
                        a[d] = s.round() as i16;
                    }
                }
            }
        }
        i = z;
    }
}

/// `pins`: per part, the frames (of the video) where it was placed. `k`: per part, how steady.
pub fn steady(
    raw: &Raw,
    pins: &[(u32, usize)],
    k: &BTreeMap<u32, f32>,
    soft: &BTreeMap<u32, f32>,
    fps: f32,
) -> Raw {
    let mut r = raw.clone();
    for b in &mut r.bodies {
        let k = k.get(&b.id).copied().unwrap_or(USUAL);
        let soft = soft.get(&b.id).copied().unwrap_or(0.0);
        if k <= 0.0 && soft <= 0.0 || b.rect.len() != b.q.len() {
            continue;
        }
        let own: Vec<usize> = pins
            .iter()
            .filter(|p| p.0 == b.id)
            .filter_map(|p| p.1.checked_sub(raw.first))
            .collect();
        body(b, &own, k, soft, fps);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::super::blend::Track;
    use super::*;

    fn made(at: &dyn Fn(usize) -> (f32, f32)) -> Body {
        let n = 240;
        let t = Track {
            x: vec![1.0; n],
            y: vec![1.0; n],
            q: vec![1.0; n],
        };
        Body {
            id: 1,
            cells: vec![t],
            q: vec![1.0; n],
            rect: (0..n)
                .map(|i| {
                    let c = at(i);
                    [c.0 - 20.0, c.1 - 20.0, 40.0, 40.0]
                })
                .collect(),
            ..Body::default()
        }
    }

    #[test]
    fn jumps_go_and_strokes_stay() {
        // Three strokes a second, trembling, and gone off for a third of a second.
        let real = |i: usize| (100.0, 100.0 + 22.0 * (i as f32 * 0.628).sin());
        let noise = |i: usize| ((i as f32 * 12.9898).sin() * 43758.547).fract() * 2.5;
        let off = |i: usize| (120..130).contains(&i);
        let mut b = made(&|i| {
            let p = real(i);
            let j = if off(i) { 90.0 } else { 0.0 };
            (p.0 + noise(i) + j, p.1 + noise(i + 999))
        });
        let before = b.clone();
        body(&mut b, &[60], USUAL, 0.0, 30.0);
        let e = |b: &Body, i: usize| {
            let (r, p) = (b.rect[i], real(i));
            (r[0] + 20.0 - p.0).hypot(r[1] + 20.0 - p.1)
        };
        for i in 120..130 {
            assert!(e(&b, i) < 46.0, "{i} {}", e(&b, i));
            assert_eq!(b.cells[0].q[i], 0.0);
        }
        // Steadier, and the strokes keep their size.
        let mean = |b: &Body| (10..110).map(|i| e(b, i)).sum::<f32>() / 100.0;
        assert!(mean(&b) < mean(&before), "{} {}", mean(&b), mean(&before));
        let span = |b: &Body| {
            let v = (10..110).map(|i| b.rect[i][1] + b.rect[i][3] / 2.0);
            v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min)
        };
        assert!(span(&b) > 38.0, "{}", span(&b));
        // Placed by hand: exactly there.
        assert!((b.rect[60][0] - before.rect[60][0]).abs() < 0.05);
    }

    #[test]
    fn moving_on_for_good_is_no_jump() {
        let mut b = made(&|i| (if i < 100 { 50.0 } else { 300.0 }, 80.0));
        body(&mut b, &[], USUAL, 0.0, 30.0);
        assert!(b.rect[180][0] > 270.0 && b.cells[0].q[100] > 0.0);
        assert!(b.rect[99][0] < 31.0 && b.rect[100][0] > 279.0);
    }

    #[test]
    fn smoothing_calms_fast_movement_and_keeps_slow() {
        let span = |w: f32, soft: f32| {
            let mut b = made(&|i| (100.0, 100.0 + 20.0 * (i as f32 * w).sin()));
            body(&mut b, &[], USUAL, soft, 30.0);
            let v: Vec<f32> = (40..200).map(|i| b.rect[i][1]).collect();
            v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
        };
        // Four and a half strokes a second, and one every three seconds.
        assert!(
            span(0.94, 0.0) > 28.0 && span(0.94, 0.5) < 16.0,
            "{} {}",
            span(0.94, 0.0),
            span(0.94, 0.5)
        );
        assert!(
            span(0.07, 0.5) > 38.0 && span(0.07, 1.0) > 34.0,
            "{} {}",
            span(0.07, 0.5),
            span(0.07, 1.0)
        );
    }
}
