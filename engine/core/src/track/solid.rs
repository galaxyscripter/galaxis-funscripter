//! A part as a simple body in space: its dots lie on the surface of an egg (head), a flat one
//! (hand) or a cylinder (shaft). From where the dots are in the picture follows how the body is
//! turned, also out of the picture's plane.

use super::plan::Kind;

type Pt = (f32, f32);

/// How a body lies: its middle, how large it is, and its turns: in the picture (clockwise), to
/// the right (its front moves right) and up (its front moves up). Radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lie {
    pub c: Pt,
    pub s: f32,
    pub rot: f32,
    pub yaw: f32,
    pub nod: f32,
}

/// How far it can be told to have turned: beyond, hardly any dots are left to see.
const FAR: f32 = 1.2;

/// Where on the body a spot of its box is, pixels: to the right, down and towards the camera.
pub fn on_body(kind: Kind, size: Pt, at: Pt) -> [f32; 3] {
    let round = |v: f32, r: f32| (1.0 - (v / r) * (v / r)).max(0.0).sqrt();
    let w = size.0.min(size.1);
    let z = match kind {
        Kind::Head => {
            0.5 * w
                * (1.0 - (at.0 / 0.6).powi(2) - (at.1 / 0.7).powi(2))
                    .max(0.0)
                    .sqrt()
        }
        Kind::Left | Kind::Right => 0.3 * w * (round(at.0, 0.6) * round(at.1, 0.8)),
        Kind::Base | Kind::Tip => 0.4 * w * round(at.0, 0.5),
        _ => 0.3 * w * round(at.0, 0.6),
    };
    [at.0 * size.0, at.1 * size.1, z]
}

impl Lie {
    pub fn put(&self, x: &[f32; 3]) -> Pt {
        let ((sn, cn), (sy, cy), (s, c)) =
            (self.nod.sin_cos(), self.yaw.sin_cos(), self.rot.sin_cos());
        // Nod, then to the side, then in the picture.
        let (y, z) = (x[1] * cn - x[2] * sn, x[1] * sn + x[2] * cn);
        let u = x[0] * cy + z * sy;
        (
            self.c.0 + self.s * (u * c - y * s),
            self.c.1 + self.s * (u * s + y * c),
        )
    }

    fn get(&self) -> [f32; 6] {
        [self.c.0, self.c.1, self.s, self.rot, self.yaw, self.nod]
    }

    fn of(v: [f32; 6]) -> Lie {
        Lie {
            c: (v[0], v[1]),
            s: v[2],
            rot: v[3],
            yaw: v[4],
            nod: v[5],
        }
    }
}

fn solve(mut a: [[f32; 7]; 6]) -> Option<[f32; 6]> {
    for i in 0..6 {
        let p = (i..6).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))?;
        a.swap(i, p);
        if a[i][i].abs() < 1e-9 {
            return None;
        }
        for r in 0..6 {
            if r != i {
                let k = a[r][i] / a[i][i];
                for c in i..7 {
                    a[r][c] -= k * a[i][c];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| a[i][6] / a[i][i]))
}

/// How the body lies when its `points` (on it, in the picture) are to be there, from how it lay
/// before. The ones that are more than `slack` off count less and less.
pub fn fit(points: &[([f32; 3], Pt)], was: &Lie, slack: f32) -> Option<Lie> {
    if points.len() < 4 {
        return None;
    }
    let mut v = was.get();
    let size = points
        .iter()
        .map(|p| p.0[0].hypot(p.0[1]))
        .fold(1.0f32, f32::max);
    // How strongly each stays as it was: what can hardly be seen doesn't change by itself.
    let hold = [0.0, 0.0, 0.2 * size, 0.1 * size, 0.12 * size, 0.12 * size];
    let step = [0.1, 0.1, 0.005, 0.005, 0.01, 0.01];
    for _ in 0..7 {
        let now = Lie::of(v);
        let mut a = [[0.0f32; 7]; 6];
        for (x, p) in points {
            let q = now.put(x);
            let e = (p.0 - q.0, p.1 - q.1);
            let w = 1.0 / (1.0 + (e.0 * e.0 + e.1 * e.1) / (slack * slack));
            let d: [Pt; 6] = std::array::from_fn(|k| {
                let mut u = v;
                u[k] += step[k];
                let r = Lie::of(u).put(x);
                ((r.0 - q.0) / step[k], (r.1 - q.1) / step[k])
            });
            for i in 0..6 {
                for j in 0..6 {
                    a[i][j] += w * (d[i].0 * d[j].0 + d[i].1 * d[j].1);
                }
                a[i][6] += w * (d[i].0 * e.0 + d[i].1 * e.1);
            }
        }
        let before = was.get();
        for i in 0..6 {
            let h = hold[i] * hold[i];
            a[i][i] += h + 1e-4;
            a[i][6] += h * (before[i] - v[i]);
        }
        let m = solve(a)?;
        for i in 0..6 {
            v[i] += m[i];
        }
        v[2] = v[2].clamp(was.s * 0.8, was.s * 1.25);
        v[4] = v[4].clamp(-FAR, FAR);
        v[5] = v[5].clamp(-FAR, FAR);
    }
    v.iter().all(|x| x.is_finite()).then(|| Lie::of(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: [Pt; 8] = [
        (-0.3, -0.2),
        (0.3, -0.2),
        (0.0, 0.0),
        (-0.2, 0.3),
        (0.2, 0.3),
        (0.0, -0.35),
        (-0.35, 0.1),
        (0.35, 0.1),
    ];

    #[test]
    fn a_turning_head_is_told_from_one_that_moves() {
        let x: Vec<[f32; 3]> = AT
            .iter()
            .map(|a| on_body(Kind::Head, (60.0, 80.0), *a))
            .collect();
        let mut was = Lie {
            c: (100.0, 100.0),
            s: 1.0,
            rot: 0.0,
            yaw: 0.0,
            nod: 0.0,
        };
        for k in 1..60 {
            let t = k as f32 * 0.1;
            let real = Lie {
                c: (100.0 + 10.0 * t.sin(), 100.0 + 5.0 * t),
                s: 1.0 + 0.1 * (t * 0.5).sin(),
                rot: 0.3 * (t * 0.7).sin(),
                yaw: 0.6 * (t * 0.9).sin(),
                nod: 0.4 * (t * 1.3).sin(),
            };
            // One of them slid off.
            let p: Vec<_> = x
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    let q = real.put(x);
                    (*x, if i == 6 { (q.0 + 14.0, q.1 - 9.0) } else { q })
                })
                .collect();
            was = fit(&p, &was, 3.0).unwrap();
            assert!(
                (was.yaw - real.yaw).abs() < 0.12,
                "{k}: {} {}",
                was.yaw,
                real.yaw
            );
            assert!(
                (was.nod - real.nod).abs() < 0.12,
                "{k}: {} {}",
                was.nod,
                real.nod
            );
            assert!((was.c.0 - real.c.0).hypot(was.c.1 - real.c.1) < 2.5, "{k}");
        }
    }
}
