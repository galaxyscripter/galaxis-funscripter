//! From the regions' motion to one set of movements: what the two boxes do together, with the
//! camera removed only where it really shows in them.

use super::signal::detrend;
use serde::{Deserialize, Serialize};

/// Motion of one region, frame by frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub q: Vec<f32>,
}

impl Track {
    pub fn len(&self) -> usize {
        self.x.len()
    }

    pub fn is_empty(&self) -> bool {
        self.x.is_empty()
    }
}

/// Window the direction of the stroke is judged over, seconds (standard deviation).
const SIGMA_S: f32 = 2.5;

/// How much of `by` shows up in `v` around each moment, 0–1 (1 = fully).
fn share(v: &[f32], by: &[f32], fps: f32) -> Vec<f32> {
    let cross: Vec<f32> = v.iter().zip(by).map(|(a, b)| a * b).collect();
    let own: Vec<f32> = by.iter().map(|b| b * b).collect();
    let (c, o) = (wide(&cross, fps * 2.0), wide(&own, fps * 2.0));
    let floor = 0.002 + 0.02 * o.iter().copied().fold(0.0, f32::max);
    c.iter()
        .zip(o)
        .map(|(c, o)| (c / (o + floor)).clamp(0.0, 1.0))
        .collect()
}

/// Quick wide smoothing (three box passes).
pub fn wide(v: &[f32], sigma: f32) -> Vec<f32> {
    let r = (sigma * 0.9).round().max(1.0) as usize;
    let pass = |v: &[f32]| -> Vec<f32> {
        let n = v.len();
        let mut s = vec![0.0f64; n + 1];
        for i in 0..n {
            s[i + 1] = s[i] + f64::from(v[i]);
        }
        (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
                ((s[b] - s[a]) / (b - a) as f64) as f32
            })
            .collect()
    };
    pass(&pass(&pass(v)))
}

/// Takes the camera out of a region's motion, as far as it is in there.
pub fn without(t: &Track, cam: &Track, fps: f32) -> Track {
    if cam.len() != t.len() || cam.is_empty() {
        return t.clone();
    }
    let trust: Vec<f32> = cam.q.iter().map(|q| (q * 2.0).clamp(0.0, 1.0)).collect();
    let (cx, cy): (Vec<f32>, Vec<f32>) = (
        cam.x.iter().zip(&trust).map(|(v, q)| v * q).collect(),
        cam.y.iter().zip(&trust).map(|(v, q)| v * q).collect(),
    );
    let (gx, gy) = (share(&t.x, &cx, fps), share(&t.y, &cy, fps));
    Track {
        x: (0..t.len()).map(|i| t.x[i] - gx[i] * cx[i]).collect(),
        y: (0..t.len()).map(|i| t.y[i] - gy[i] * cy[i]).collect(),
        q: t.q.clone(),
    }
}

pub struct Blended {
    /// Along the stroke; up on the screen is positive.
    pub stroke: Vec<f32>,
    /// Across it; right is positive.
    pub side: Vec<f32>,
    /// How much of the stroke is the second region's (0–1).
    pub share_b: Vec<f32>,
    /// How one-directional the motion is (0–1).
    pub pure: f32,
}

fn cumulate(v: &[f32], q: &[f32]) -> Vec<f32> {
    let mut s = 0.0;
    v.iter()
        .zip(q)
        .map(|(x, q)| {
            s += x * (q * 4.0).min(1.0);
            s
        })
        .collect()
}

/// Finds the movement the regions share: the direction, over all of them, in which they move
/// most, followed as it changes through the section. Parts that move against each other add
/// up instead of cancelling. `second`: regions from this index on belong to the second box.
///
/// `quick`: judge the direction by speed rather than position, which favours fast strokes
/// over slow swaying.
pub fn blend(parts: &[Track], second: usize, fps: f32, window: usize, quick: bool) -> Blended {
    let n = parts.first().map_or(0, Track::len);
    let k = parts.len() * 2;
    let d: Vec<Vec<f32>> = parts
        .iter()
        .flat_map(|p| {
            [
                detrend(&cumulate(&p.x, &p.q), window),
                detrend(&cumulate(&p.y, &p.q), window),
            ]
        })
        .collect();
    let seen: Vec<Vec<f32>> = if quick {
        d.iter()
            .map(|c| {
                let s = super::signal::gaussian(c, 1.0);
                (0..n)
                    .map(|i| s[(i + 1).min(n - 1)] - s[i.saturating_sub(1)])
                    .collect()
            })
            .collect()
    } else {
        d.clone()
    };
    let step = (fps * 0.25).max(1.0) as usize;
    // Local covariance of every pair of channels, gathered in steps.
    let m = n.div_ceil(step);
    let mut cov: Vec<Vec<f32>> = Vec::with_capacity(k * (k + 1) / 2);
    let idx = |i: usize, j: usize| {
        let (i, j) = if i <= j { (i, j) } else { (j, i) };
        i * k - i * (i + 1) / 2 + j
    };
    for i in 0..k {
        for j in i..k {
            let p: Vec<f32> = (0..m)
                .map(|b| {
                    let (lo, hi) = (b * step, ((b + 1) * step).min(n));
                    (lo..hi).map(|t| seen[i][t] * seen[j][t]).sum::<f32>()
                })
                .collect();
            cov.push(wide(&p, SIGMA_S * fps / step as f32));
        }
    }
    let mut dirs: Vec<Vec<f32>> = Vec::new();
    let (mut sum1, mut sum2) = (0.0f32, 0.0f32);
    for t in 0..m {
        // From the last direction on, so it turns with the pose instead of jumping.
        let mut u = match dirs.last() {
            Some(u) => u.clone(),
            // Start from the channel that moves most.
            None => {
                let top = (0..k)
                    .max_by(|a, b| cov[idx(*a, *a)][t].total_cmp(&cov[idx(*b, *b)][t]))
                    .unwrap_or(0);
                (0..k).map(|j| cov[idx(top, j)][t] + 1e-9).collect()
            }
        };
        let rounds = if dirs.is_empty() { 40 } else { 6 };
        let mut len = 0.0;
        for _ in 0..rounds {
            let v: Vec<f32> = (0..k)
                .map(|i| (0..k).map(|j| cov[idx(i, j)][t] * u[j]).sum::<f32>())
                .collect();
            len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            if len < 1e-9 {
                break;
            }
            u = v.iter().map(|x| x / len).collect();
        }
        sum1 += len;
        sum2 += (0..k).map(|i| cov[idx(i, i)][t]).sum::<f32>();
        dirs.push(u);
    }
    if dirs.is_empty() {
        return Blended {
            stroke: vec![],
            side: vec![],
            share_b: vec![],
            pure: 0.0,
        };
    }
    // The two ends can be named either way round: up on the screen is up, over the whole
    // section, the parts that move most counting most.
    let mut up = 0.0f32;
    for (t, u) in dirs.iter().enumerate() {
        for r in 0..parts.len() {
            let size = seen[r * 2 + 1]
                .get(t * step..((t + 1) * step).min(n))
                .map_or(0.0, |v| {
                    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
                });
            up += -u[r * 2 + 1] * size + 0.1 * u[r * 2] * size;
        }
    }
    let sign = if up < 0.0 { -1.0 } else { 1.0 };
    let root = (parts.len() as f32).sqrt();
    let mut out = Blended {
        stroke: Vec::with_capacity(n),
        side: Vec::with_capacity(n),
        share_b: Vec::with_capacity(n),
        pure: if sum2 > 1e-6 {
            (sum1 / sum2).min(1.0)
        } else {
            0.0
        },
    };
    for t in 0..n {
        let i = (t / step).min(dirs.len() - 1);
        let j = (i + 1).min(dirs.len() - 1);
        let w = ((t - i * step) as f32 / step as f32).min(1.0);
        let u: Vec<f32> = (0..k)
            .map(|c| sign * (dirs[i][c] + (dirs[j][c] - dirs[i][c]) * w))
            .collect();
        // Per part, so sizes mean the same however many there are.
        out.stroke
            .push((0..k).map(|c| u[c] * d[c][t]).sum::<f32>() / root);
        out.share_b.push((second * 2..k).map(|c| u[c] * u[c]).sum());
        // Across the stroke of whichever parts move, to the right.
        let mut side = 0.0;
        for r in 0..parts.len() {
            let (x, y) = (u[r * 2], u[r * 2 + 1]);
            let l = x.hypot(y);
            if l > 1e-4 {
                let (px, py) = if -y >= 0.0 {
                    (-y / l, x / l)
                } else {
                    (y / l, -x / l)
                };
                side += l * (px * d[r * 2][t] + py * d[r * 2 + 1][t]);
            }
        }
        out.side.push(side / root);
    }
    out
}

/// How steady the rhythm is, 0–1: the typical strength over stretches of about 6 s.
pub fn rhythm(v: &[f32], fps: f32) -> f32 {
    rhythm_over(v, fps, 6.0, 2.5)
}

/// The same for slower movement: stretches of `secs`, repeats of up to `slowest` seconds.
pub fn rhythm_over(v: &[f32], fps: f32, secs: f32, slowest: f32) -> f32 {
    let len = (fps * secs) as usize;
    if v.len() < len {
        return super::signal::period(v, (fps * 0.2) as usize, (fps * slowest) as usize)
            .map_or(0.0, |p| p.1);
    }
    let mut s: Vec<f32> = (0..=v.len() - len)
        .step_by(len / 2)
        .map(|i| {
            super::signal::period(
                &v[i..i + len],
                (fps * 0.2) as usize,
                (fps * slowest) as usize,
            )
            .map_or(0.0, |p| p.1)
        })
        .collect();
    s.sort_by(f32::total_cmp);
    s[s.len() / 2]
}
