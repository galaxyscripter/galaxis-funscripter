//! Robust motion of a group of points between two frames.

use super::flow::Pt;

/// How a group moved: translation of its centre, and the small linear change around it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    pub dx: f32,
    pub dy: f32,
    /// Rotation, radians (clockwise on screen).
    pub rot: f32,
    /// Log scale.
    pub scale: f32,
    /// Log stretch of height against width.
    pub stretch: f32,
    /// Shear.
    pub shear: f32,
    /// Share of the points that agree, 0–1.
    pub agree: f32,
    pub points: usize,
}

impl Motion {
    /// Where this motion takes `p`, for a group centred at `c`.
    pub fn at(&self, c: Pt, p: Pt) -> Pt {
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        (
            self.dx + x * self.scale - y * self.rot,
            self.dy + y * self.scale + x * self.rot,
        )
    }
}

const TOLERANCE: f32 = 1.2;
const TRIES: usize = 48;

/// Fits `pairs` (from, to), around centre `c`. `full` also fits stretch and shear.
pub fn fit(pairs: &[(Pt, Pt)], c: Pt, full: bool) -> Option<Motion> {
    let n = pairs.len();
    if n < 4 {
        return None;
    }
    // Centred coordinates and displacements.
    let d: Vec<[f32; 4]> = pairs
        .iter()
        .map(|(p, q)| [p.0 - c.0, p.1 - c.1, q.0 - p.0, q.1 - p.1])
        .collect();
    let mut seed = 0x9E37_79B9u32;
    let mut rand = |m: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % m
    };
    let model = |a: &[f32; 4], b: &[f32; 4]| -> Option<[f32; 4]> {
        // Similarity from two points: displacement = t + s·p + r·perp(p).
        let (px, py) = (b[0] - a[0], b[1] - a[1]);
        let l = px * px + py * py;
        if l < 16.0 {
            return None;
        }
        let (ex, ey) = (b[2] - a[2], b[3] - a[3]);
        let s = (ex * px + ey * py) / l;
        let r = (ey * px - ex * py) / l;
        Some([a[2] - a[0] * s + a[1] * r, a[3] - a[1] * s - a[0] * r, s, r])
    };
    let err = |m: &[f32; 4], p: &[f32; 4]| {
        (m[0] + p[0] * m[2] - p[1] * m[3] - p[2]).hypot(m[1] + p[1] * m[2] + p[0] * m[3] - p[3])
    };
    let mut best: (usize, [f32; 4]) = (0, [0.0; 4]);
    for _ in 0..TRIES {
        let (i, j) = (rand(n), rand(n));
        let Some(m) = model(&d[i], &d[j]) else {
            continue;
        };
        if m[2].abs() > 0.35 || m[3].abs() > 0.5 {
            continue;
        }
        let k = d.iter().filter(|p| err(&m, p) < TOLERANCE).count();
        if k > best.0 {
            best = (k, m);
        }
    }
    if best.0 < 4 {
        return None;
    }
    let mut m = best.1;
    let mut inl: Vec<&[f32; 4]> = Vec::new();
    for _ in 0..2 {
        inl = d.iter().filter(|p| err(&m, p) < TOLERANCE).collect();
        if inl.len() < 4 {
            return None;
        }
        let k = inl.len() as f32;
        let mean = |i: usize| inl.iter().map(|p| p[i]).sum::<f32>() / k;
        let (mx, my, ex, ey) = (mean(0), mean(1), mean(2), mean(3));
        let (mut l, mut s, mut r) = (1e-6, 0.0, 0.0);
        for p in &inl {
            let (x, y, u, v) = (p[0] - mx, p[1] - my, p[2] - ex, p[3] - ey);
            l += x * x + y * y;
            s += x * u + y * v;
            r += x * v - y * u;
        }
        let (s, r) = (s / l, r / l);
        m = [ex - mx * s + my * r, ey - my * s - mx * r, s, r];
    }
    let mut out = Motion {
        dx: m[0],
        dy: m[1],
        rot: m[3],
        scale: m[2],
        agree: inl.len() as f32 / n as f32,
        points: inl.len(),
        ..Motion::default()
    };
    if full && inl.len() >= 8 {
        // What the similarity leaves over, explained by stretch (a, −a) and shear (b, b).
        let (mut h11, mut h12, mut h22, mut g1, mut g2) = (4.0f32, 0.0f32, 4.0f32, 0.0f32, 0.0f32);
        for p in &inl {
            let u = p[2] - (m[0] + p[0] * m[2] - p[1] * m[3]);
            let v = p[3] - (m[1] + p[1] * m[2] + p[0] * m[3]);
            // u = −a·x + b·y ; v = a·y + b·x
            h11 += p[0] * p[0] + p[1] * p[1];
            h22 += p[0] * p[0] + p[1] * p[1];
            h12 += -p[0] * p[1] + p[1] * p[0];
            g1 += -p[0] * u + p[1] * v;
            g2 += p[1] * u + p[0] * v;
        }
        let det = h11 * h22 - h12 * h12;
        if det > 1.0 {
            out.stretch = (g1 * h22 - g2 * h12) / det;
            out.shear = (g2 * h11 - g1 * h12) / det;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(outliers: usize) -> Vec<(Pt, Pt)> {
        let mut v = Vec::new();
        for i in 0..36 {
            let p = (40.0 + (i % 6) as f32 * 9.0, 30.0 + (i / 6) as f32 * 8.0);
            let (x, y) = (p.0 - 60.0, p.1 - 50.0);
            // translation (2, −1), scale 2 %, rotation 0.03, stretch 0.01, shear 0.015
            let u = 2.0 + x * 0.02 - y * 0.03 - 0.01 * x + 0.015 * y;
            let w = -1.0 + y * 0.02 + x * 0.03 + 0.01 * y + 0.015 * x;
            v.push((p, (p.0 + u, p.1 + w)));
        }
        for i in 0..outliers {
            v[i * 2 % 36].1 = (200.0 - i as f32 * 7.0, 10.0 + i as f32 * 5.0);
        }
        v
    }

    #[test]
    fn recovers_motion_despite_outliers() {
        for k in [0, 5, 12] {
            let m = fit(&pairs(k), (60.0, 50.0), true).unwrap();
            assert!(
                (m.dx - 2.0).abs() < 0.2 && (m.dy + 1.0).abs() < 0.2,
                "{k} {m:?}"
            );
            assert!(
                (m.rot - 0.03).abs() < 0.004 && (m.scale - 0.02).abs() < 0.004,
                "{k} {m:?}"
            );
            assert!(
                (m.stretch - 0.01).abs() < 0.004 && (m.shear - 0.015).abs() < 0.004,
                "{k} {m:?}"
            );
        }
    }

    #[test]
    fn refuses_chaos() {
        let mess: Vec<(Pt, Pt)> = (0..20)
            .map(|i| {
                (
                    (i as f32 * 7.0, (i * i % 13) as f32 * 5.0),
                    ((i * 37 % 91) as f32, (i * 53 % 67) as f32),
                )
            })
            .collect();
        assert!(fit(&mess, (50.0, 30.0), true).is_none_or(|m| m.agree < 0.4));
        assert!(fit(&[], (0.0, 0.0), true).is_none());
    }
}
