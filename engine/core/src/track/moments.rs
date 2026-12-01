//! The moments of a section worth placing the parts at by hand: those that differ most from each
//! other, so that between them everything that happens has been seen once.

use super::flow::{Pyramid, Rect};

/// Samples across and down a part.
const G: usize = 12;

/// How parts look at a moment, brightness evened out and upright, with how sharp the picture is
/// there. Where they are followed badly counts as looking different.
pub fn sign(f: &Pyramid, parts: &[(Rect, f32, f32)]) -> (Vec<f32>, f32) {
    let l = &f.levels[1];
    let mut out = Vec::with_capacity(parts.len() * (G * G + 1));
    let mut sharp = 0.0;
    for (r, rot, sure) in parts {
        let (s, c) = rot.sin_cos();
        let m = r.centre();
        let mut v = Vec::with_capacity(G * G);
        for j in 0..G {
            for i in 0..G {
                let (x, y) = (
                    ((i as f32 + 0.5) / G as f32 - 0.5) * r.w,
                    ((j as f32 + 0.5) / G as f32 - 0.5) * r.h,
                );
                let (x, y) = (m.0 + x * c - y * s, m.1 + x * s + y * c);
                let x = ((x * 0.5) as usize).min(l.w - 1);
                let y = ((y * 0.5) as usize).min(l.h - 1);
                v.push(l.px[y * l.w + x]);
            }
        }
        sharp += v.windows(2).map(|w| (w[0] - w[1]).abs()).sum::<f32>();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        v.iter_mut().for_each(|x| *x -= mean);
        let len = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-3);
        out.extend(v.into_iter().map(|x| x / len));
        out.push((1.0 - sure.clamp(0.0, 1.0)) * 0.4);
    }
    (out, sharp)
}

fn apart(a: &[f32], b: &[f32]) -> f32 {
    // A part that is there at one and not at the other.
    let gone = a.len().abs_diff(b.len()) as f32 / (G * G + 1) as f32;
    gone + a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f32>()
}

/// Up to `most` of them, besides those in `have`, at least `gap` apart: each time whichever is
/// least like all that were chosen. Ones that are nearly the same as another aren't needed.
pub fn choose(all: &[(Vec<f32>, f32)], have: &[usize], most: usize, gap: usize) -> Vec<usize> {
    if all.is_empty() {
        return Vec::new();
    }
    let mut near = vec![f32::INFINITY; all.len()];
    let mut free = vec![true; all.len()];
    let mut out = Vec::new();
    let take = |k: usize, near: &mut Vec<f32>, free: &mut Vec<bool>| {
        for (i, d) in near.iter_mut().enumerate() {
            *d = d.min(apart(&all[i].0, &all[k].0));
            free[i] &= i.abs_diff(k) >= gap;
        }
    };
    for k in have.iter().filter(|k| **k < all.len()) {
        take(*k, &mut near, &mut free);
    }
    if have.is_empty() {
        take(0, &mut near, &mut free);
        out.push(0);
    }
    let mut first = None;
    while out.len() < most {
        let Some(k) = (0..all.len())
            .filter(|i| free[*i])
            .max_by(|a, b| near[*a].total_cmp(&near[*b]))
        else {
            break;
        };
        let d = near[k];
        if d < 0.12 * *first.get_or_insert(d) || d < 0.01 {
            break;
        }
        // The sharpest around there: a blurred one is hard to place anything on.
        let k = (k.saturating_sub(2)..(k + 3).min(all.len()))
            .filter(|i| free[*i] && near[*i] > d * 0.7)
            .max_by(|a, b| all[*a].1.total_cmp(&all[*b].1))
            .unwrap_or(k);
        take(k, &mut near, &mut free);
        out.push(k);
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(k: usize) -> Vec<f32> {
        (0..20).map(|i| if i == k { 1.0 } else { 0.0 }).collect()
    }

    #[test]
    fn one_of_everything_that_happens() {
        // Three things one after the other, the last one blurred at first.
        let all: Vec<(Vec<f32>, f32)> = (0..60)
            .map(|i| (look(i / 20), if i == 45 { 9.0 } else { 1.0 }))
            .collect();
        let got = choose(&all, &[2], 8, 4);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!((20..40).contains(&got[0]) && (40..60).contains(&got[1]));
        // Nothing new: nothing to place.
        assert!(choose(&all, &[2, 25, 45], 8, 4).is_empty());
    }
}
