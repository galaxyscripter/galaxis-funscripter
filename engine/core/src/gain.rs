//! Intensity: strokes grow or shrink around their own middle, so both ends move by the same
//! amount. Small movements inside a stroke keep their size, nothing leaves 0–100, and no move
//! becomes faster than `cap` that wasn't already. (Scaling everything around 50 instead made
//! every twitch bigger and pushed strokes flat against the ends.)

use crate::funscript::Action;

/// Movements smaller than this aren't strokes and are never made larger.
pub const SMALL: f64 = 5.0;

/// Indices of the turning points: the first and last point, and every change of direction that
/// is followed by a move of at least `SMALL`.
fn turns(a: &[Action]) -> Vec<usize> {
    let n = a.len();
    let mut out = vec![0];
    let (mut lo, mut hi) = (0, 0);
    let mut dir = 0.0;
    for i in 1..n {
        if a[i].pos >= a[hi].pos {
            hi = i;
        }
        if a[i].pos <= a[lo].pos {
            lo = i;
        }
        let fell = a[hi].pos - a[i].pos >= SMALL;
        let rose = a[i].pos - a[lo].pos >= SMALL;
        if dir >= 0.0 && fell {
            if hi != *out.last().unwrap() {
                out.push(hi);
            }
            dir = -1.0;
            lo = i;
            hi = i;
        } else if dir <= 0.0 && rose {
            if lo != *out.last().unwrap() {
                out.push(lo);
            }
            dir = 1.0;
            lo = i;
            hi = i;
        }
    }
    if dir != 0.0 {
        let end = if dir > 0.0 { hi } else { lo };
        if end != *out.last().unwrap() {
            out.push(end);
        }
    }
    if n - 1 != *out.last().unwrap() {
        out.push(n - 1);
    }
    out
}

/// The points with every stroke's length times `k`. `cap` in % per second.
pub fn grow(a: &[Action], k: f64, cap: f64) -> Vec<Action> {
    let n = a.len();
    if n < 2 || (k - 1.0).abs() < 1e-9 || !k.is_finite() {
        return a.to_vec();
    }
    let t = turns(a);
    let m = t.len();
    let at = |j: usize| a[t[j]].pos;
    // The middle around each turning point, and how far it is from it.
    let mid: Vec<f64> = (0..m)
        .map(|j| {
            let prev = if j > 0 { at(j - 1) } else { at(1) };
            let next = if j + 1 < m { at(j + 1) } else { at(j - 1) };
            (prev + 2.0 * at(j) + next) / 4.0
        })
        .collect();
    let mut ks = vec![k; m];
    if k > 1.0 {
        // Room: both ends of a stroke stop together where the first one meets the edge.
        let room: Vec<f64> = (0..m)
            .map(|j| {
                let d = at(j) - mid[j];
                if d.abs() < SMALL / 2.0 {
                    1.0
                } else {
                    (if d > 0.0 { 100.0 - mid[j] } else { mid[j] } / d.abs()).clamp(1.0, k)
                }
            })
            .collect();
        for j in 0..m {
            let next = if j + 1 < m { room[j + 1] } else { k };
            let prev = if j > 0 { room[j - 1] } else { k };
            ks[j] = room[j].min(prev.max(1.0)).min(next.max(1.0));
        }
    }
    let mut out = apply(a, &t, &mid, &ks);
    if k > 1.0 {
        for round in 0..12 {
            let mut over = false;
            for j in 0..m - 1 {
                let mut need: f64 = 1.0;
                for i in t[j]..t[j + 1] {
                    let dt = (a[i + 1].at - a[i].at).max(1) as f64 / 1000.0;
                    let was = (a[i + 1].pos - a[i].pos).abs();
                    let now = (out[i + 1].pos - out[i].pos).abs();
                    let most = (cap * dt).max(was);
                    if now > most + 1e-6 && now > was {
                        need = need.min((most - was) / (now - was));
                    }
                }
                if need < 1.0 {
                    over = true;
                    // The stroke as a whole gets shorter, not just its fast part.
                    let f = if round < 10 { need * 0.98 } else { 0.0 };
                    for x in [j, j + 1] {
                        ks[x] = 1.0 + (ks[x] - 1.0) * f;
                    }
                }
            }
            if !over {
                break;
            }
            out = apply(a, &t, &mid, &ks);
        }
        // Whatever is left over: as written, stroke by stroke, until nothing is.
        loop {
            let over = (0..m - 1).find(|&j| {
                (ks[j] > 1.0 || ks[j + 1] > 1.0)
                    && (t[j]..t[j + 1]).any(|i| {
                        let dt = (a[i + 1].at - a[i].at).max(1) as f64 / 1000.0;
                        let was = (a[i + 1].pos - a[i].pos).abs();
                        (out[i + 1].pos - out[i].pos).abs() > (cap * dt).max(was) + 1e-6
                    })
            });
            let Some(j) = over else { break };
            // Both ends, and everything that also failed shares this pass through `apply`.
            ks[j] = 1.0;
            ks[j + 1] = 1.0;
            let (from, to) = (j.saturating_sub(1), (j + 2).min(m - 1));
            let part = apply_range(a, &t, &mid, &ks, from, to);
            out[t[from]..=t[to]].copy_from_slice(&part);
        }
    }
    out
}

fn apply(a: &[Action], t: &[usize], mid: &[f64], ks: &[f64]) -> Vec<Action> {
    apply_range(a, t, mid, ks, 0, t.len() - 1)
}

fn apply_range(
    a: &[Action],
    t: &[usize],
    mid: &[f64],
    ks: &[f64],
    from: usize,
    to: usize,
) -> Vec<Action> {
    let end = |j: usize| (mid[j] + (a[t[j]].pos - mid[j]) * ks[j]).clamp(0.0, 100.0);
    let mut out = Vec::with_capacity(t[to] - t[from] + 1);
    for j in from..to {
        let (p, q) = (a[t[j]].pos, a[t[j + 1]].pos);
        let (p2, q2) = (end(j), end(j + 1));
        let up = q >= p;
        let r = if (q - p).abs() > 1e-9 {
            (q2 - p2) / (q - p)
        } else {
            1.0
        };
        // Shrinking shrinks the wiggles too; growing leaves them.
        let small = r.clamp(0.0, 1.0);
        let mut hull = p;
        for x in &a[t[j]..t[j + 1]] {
            hull = if up { hull.max(x.pos) } else { hull.min(x.pos) };
            let pos = p2 + (hull - p) * r + (x.pos - hull) * small;
            out.push(Action {
                at: x.at,
                pos: pos.clamp(0.0, 100.0),
            });
        }
    }
    out.push(Action {
        at: a[t[to]].at,
        pos: end(to),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acts(p: &[(i64, f64)]) -> Vec<Action> {
        p.iter().map(|&(at, pos)| Action { at, pos }).collect()
    }

    fn pos(a: &[Action]) -> Vec<f64> {
        a.iter().map(|x| x.pos.round()).collect()
    }

    #[test]
    fn both_ends_move_by_the_same_amount() {
        // A beat low in the range: around 30, not around 50.
        let a = acts(&[(0, 20.0), (500, 40.0), (1000, 20.0), (1500, 40.0)]);
        assert_eq!(pos(&grow(&a, 1.5, 500.0)), [15.0, 45.0, 15.0, 45.0]);
        assert_eq!(pos(&grow(&a, 0.5, 500.0)), [25.0, 35.0, 25.0, 35.0]);
        // At the edge both ends stop together.
        assert_eq!(pos(&grow(&a, 9.0, 5000.0)), [0.0, 60.0, 0.0, 60.0]);
    }

    #[test]
    fn small_movements_keep_their_size() {
        let a = acts(&[
            (0, 20.0),
            (200, 35.0),
            (300, 32.0),
            (500, 60.0),
            (900, 20.0),
            (1000, 22.0),
            (1100, 20.0),
        ]);
        let g = grow(&a, 1.5, 5000.0);
        assert!((g[1].pos - g[2].pos - 3.0).abs() < 0.1, "{g:?}");
        assert!((g[5].pos - g[4].pos).abs() < 2.6, "{g:?}");
        let hold = acts(&[(0, 50.0), (100, 52.0), (200, 49.0), (300, 51.0)]);
        let h = grow(&hold, 2.0, 5000.0);
        assert!(h
            .iter()
            .zip(&hold)
            .all(|(x, y)| (x.pos - y.pos).abs() < 1.01));
    }

    #[test]
    fn nothing_becomes_too_fast() {
        // 40 % in 100 ms = 400 %/s: at 150 % it would be 600.
        let a = acts(&[
            (0, 30.0),
            (100, 70.0),
            (200, 30.0),
            (900, 70.0),
            (1600, 30.0),
        ]);
        let g = grow(&a, 1.5, 500.0);
        for (x, y) in g.windows(2).map(|w| (w[0], w[1])) {
            assert!(
                (y.pos - x.pos).abs() / (y.at - x.at) as f64 * 1000.0 < 500.1,
                "{g:?}"
            );
        }
        assert!(g[1].pos - g[0].pos > 41.0, "{g:?}");
        assert!(g[3].pos - g[4].pos > 50.0, "{g:?}");
    }
}
