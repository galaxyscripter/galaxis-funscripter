//! Finding and following points between frames: image pyramids, corners, and Lucas–Kanade
//! optical flow with a forward–backward check. Plain Rust, no OpenCV: small enough to own,
//! nothing to bundle, and the same on Mac and Windows.

/// Greyscale image with its gradients.
#[derive(Debug, Clone)]
pub struct Level {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
    gx: Vec<f32>,
    gy: Vec<f32>,
}

impl Level {
    fn new(w: usize, h: usize, px: Vec<f32>) -> Level {
        let mut gx = vec![0.0; w * h];
        let mut gy = vec![0.0; w * h];
        for y in 1..h.saturating_sub(1) {
            for x in 1..w - 1 {
                let i = y * w + x;
                gx[i] = (px[i + 1] - px[i - 1]) * 0.5;
                gy[i] = (px[i + w] - px[i - w]) * 0.5;
            }
        }
        Level { w, h, px, gx, gy }
    }

    fn half(&self) -> Level {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut out = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * 2 * self.w + x * 2;
                out[y * w + x] =
                    (self.px[i] + self.px[i + 1] + self.px[i + self.w] + self.px[i + self.w + 1])
                        * 0.25;
            }
        }
        Level::new(w, h, out)
    }

    #[inline]
    fn weights(&self, x: f32, y: f32) -> (usize, f32, f32) {
        let (xi, yi) = (x as usize, y as usize);
        (yi * self.w + xi, x - xi as f32, y - yi as f32)
    }

    #[inline]
    fn inside(&self, x: f32, y: f32, m: f32) -> bool {
        x >= m && y >= m && x < self.w as f32 - 1.0 - m && y < self.h as f32 - 1.0 - m
    }
}

#[inline]
fn bilinear(v: &[f32], i: usize, w: usize, fx: f32, fy: f32) -> f32 {
    let a = v[i] + (v[i + 1] - v[i]) * fx;
    let b = v[i + w] + (v[i + w + 1] - v[i + w]) * fx;
    a + (b - a) * fy
}

/// Evens out brightness and contrast locally, so faint texture (skin, dark scenes) can be
/// followed as well as bold texture.
fn normalise(w: usize, h: usize, px: &mut [f32]) {
    const R: usize = 12;
    let mut sum = vec![0.0f64; (w + 1) * (h + 1)];
    let mut sq = vec![0.0f64; (w + 1) * (h + 1)];
    for y in 0..h {
        let (mut a, mut b) = (0.0, 0.0);
        for x in 0..w {
            let v = f64::from(px[y * w + x]);
            a += v;
            b += v * v;
            let i = (y + 1) * (w + 1) + x + 1;
            sum[i] = sum[i - w - 1] + a;
            sq[i] = sq[i - w - 1] + b;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let (x0, x1, y0, y1) = (
                x.saturating_sub(R),
                (x + R + 1).min(w),
                y.saturating_sub(R),
                (y + R + 1).min(h),
            );
            let area = |t: &[f64]| {
                t[y1 * (w + 1) + x1] - t[y0 * (w + 1) + x1] - t[y1 * (w + 1) + x0]
                    + t[y0 * (w + 1) + x0]
            };
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            let mean = area(&sum) / n;
            let sd = (area(&sq) / n - mean * mean).max(0.0).sqrt();
            // Never amplifies noise without limit.
            px[y * w + x] = (128.0 + (f64::from(px[y * w + x]) - mean) * 40.0 / (sd + 6.0)) as f32;
        }
    }
}

/// A frame at full, half and quarter size.
#[derive(Debug, Clone)]
pub struct Pyramid {
    pub levels: Vec<Level>,
}

pub const LEVELS: usize = 3;

impl Pyramid {
    pub fn new(w: usize, h: usize, grey: &[u8]) -> Pyramid {
        let px: Vec<f32> = grey.iter().take(w * h).map(|v| f32::from(*v)).collect();
        let mut levels = vec![Level::new(w, h, px)];
        for _ in 1..LEVELS {
            let next = levels[levels.len() - 1].half();
            levels.push(next);
        }
        Pyramid { levels }
    }

    /// With contrast evened out (see `normalise`).
    pub fn even(w: usize, h: usize, grey: &[u8]) -> Pyramid {
        let mut px: Vec<f32> = grey.iter().take(w * h).map(|v| f32::from(*v)).collect();
        normalise(w, h, &mut px);
        let mut levels = vec![Level::new(w, h, px)];
        for _ in 1..LEVELS {
            let next = levels[levels.len() - 1].half();
            levels.push(next);
        }
        Pyramid { levels }
    }

    pub fn w(&self) -> usize {
        self.levels[0].w
    }

    pub fn h(&self) -> usize {
        self.levels[0].h
    }
}

pub type Pt = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn centre(&self) -> Pt {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, p: Pt, margin: f32) -> bool {
        p.0 >= self.x - margin
            && p.0 <= self.x + self.w + margin
            && p.1 >= self.y - margin
            && p.1 <= self.y + self.h + margin
    }
}

const R: i32 = 5;
const N: usize = ((2 * R + 1) * (2 * R + 1)) as usize;
const ITERS: usize = 8;

/// Follows `p` from `a` to `b`. `None` when it can't (no texture, left the picture, mismatch).
pub fn follow(a: &Pyramid, b: &Pyramid, p: Pt) -> Option<Pt> {
    let mut d = (0.0f32, 0.0f32);
    for l in (0..LEVELS).rev() {
        let (la, lb) = (&a.levels[l], &b.levels[l]);
        let s = 1.0 / (1 << l) as f32;
        // Pixel centres: level 1's pixel 0 covers level 0's pixels 0 and 1.
        let off = (s - 1.0) * 0.5;
        let (px, py) = (p.0 * s + off, p.1 * s + off);
        let m = R as f32 + 1.0;
        if !la.inside(px, py, m) {
            if l == 0 {
                return None;
            }
            d = (d.0 * 2.0, d.1 * 2.0);
            continue;
        }
        let mut t = [0.0f32; N];
        let mut gx = [0.0f32; N];
        let mut gy = [0.0f32; N];
        let (mut a11, mut a12, mut a22) = (0.0f32, 0.0f32, 0.0f32);
        let mut k = 0;
        for dy in -R..=R {
            let (i, fx, fy) = la.weights(px - R as f32, py + dy as f32);
            for c in 0..(2 * R + 1) as usize {
                t[k] = bilinear(&la.px, i + c, la.w, fx, fy);
                gx[k] = bilinear(&la.gx, i + c, la.w, fx, fy);
                gy[k] = bilinear(&la.gy, i + c, la.w, fx, fy);
                a11 += gx[k] * gx[k];
                a12 += gx[k] * gy[k];
                a22 += gy[k] * gy[k];
                k += 1;
            }
        }
        let det = a11 * a22 - a12 * a12;
        let tr = a11 + a22;
        let min_eig = (tr - ((a11 - a22) * (a11 - a22) + 4.0 * a12 * a12).sqrt()) * 0.5;
        if min_eig < 40.0 || det <= 1e-6 {
            if l == 0 {
                return None;
            }
            d = (d.0 * 2.0, d.1 * 2.0);
            continue;
        }
        for _ in 0..ITERS {
            let (qx, qy) = (px + d.0, py + d.1);
            if !lb.inside(qx, qy, m) {
                if l == 0 {
                    return None;
                }
                break;
            }
            let (mut b1, mut b2) = (0.0f32, 0.0f32);
            let mut k = 0;
            for dy in -R..=R {
                let (i, fx, fy) = lb.weights(qx - R as f32, qy + dy as f32);
                for c in 0..(2 * R + 1) as usize {
                    let e = t[k] - bilinear(&lb.px, i + c, lb.w, fx, fy);
                    b1 += e * gx[k];
                    b2 += e * gy[k];
                    k += 1;
                }
            }
            let ux = (a22 * b1 - a12 * b2) / det;
            let uy = (a11 * b2 - a12 * b1) / det;
            d.0 += ux;
            d.1 += uy;
            if ux * ux + uy * uy < 4e-4 {
                break;
            }
        }
        if l > 0 {
            d = (d.0 * 2.0, d.1 * 2.0);
        }
    }
    let q = (p.0 + d.0, p.1 + d.1);
    if !q.0.is_finite() || !q.1.is_finite() || !b.levels[0].inside(q.0, q.1, R as f32 + 1.0) {
        return None;
    }
    Some(q)
}

/// Follows `p` forward and back again; only kept when it returns to where it started.
pub fn follow_checked(a: &Pyramid, b: &Pyramid, p: Pt) -> Option<Pt> {
    let q = follow(a, b, p)?;
    let back = follow(b, a, q)?;
    ((back.0 - p.0).hypot(back.1 - p.1) < 0.8).then_some(q)
}

/// Corners spread over `area`, at most one per cell of an `n`×`n` grid, skipping `avoid`.
pub fn corners(f: &Pyramid, area: Rect, n: usize, avoid: &[Rect], have: &[Pt]) -> Vec<Pt> {
    corners_at(f, area, n, avoid, have, 60.0)
}

/// The same, with the corner strength needed.
pub fn corners_at(
    f: &Pyramid,
    area: Rect,
    n: usize,
    avoid: &[Rect],
    have: &[Pt],
    need: f32,
) -> Vec<Pt> {
    let l = &f.levels[0];
    let m = R as f32 + 2.0;
    let mut best: Vec<(f32, Pt)> = vec![(0.0, (0.0, 0.0)); n * n];
    let cell = |p: Pt| {
        let cx = (((p.0 - area.x) / area.w) * n as f32) as usize;
        let cy = (((p.1 - area.y) / area.h) * n as f32) as usize;
        cy.min(n - 1) * n + cx.min(n - 1)
    };
    let taken: Vec<bool> = {
        let mut t = vec![false; n * n];
        for p in have {
            if area.contains(*p, 0.0) {
                t[cell(*p)] = true;
            }
        }
        t
    };
    let step = ((area.w / n as f32) / 6.0).clamp(1.0, 4.0) as usize;
    let (x0, y0) = (area.x.max(m) as usize, area.y.max(m) as usize);
    let x1 = (area.x + area.w).min(l.w as f32 - 1.0 - m).max(0.0) as usize;
    let y1 = (area.y + area.h).min(l.h as f32 - 1.0 - m).max(0.0) as usize;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let p = (x as f32, y as f32);
            let c = cell(p);
            if !taken[c] && !avoid.iter().any(|r| r.contains(p, 4.0)) {
                let (mut a11, mut a12, mut a22) = (0.0f32, 0.0f32, 0.0f32);
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let i = (y as i32 + dy) as usize * l.w + (x as i32 + dx) as usize;
                        let (gx, gy) = (l.gx[i], l.gy[i]);
                        a11 += gx * gx;
                        a12 += gx * gy;
                        a22 += gy * gy;
                    }
                }
                let e = (a11 + a22 - ((a11 - a22).powi(2) + 4.0 * a12 * a12).sqrt()) * 0.5;
                if e > best[c].0 {
                    best[c] = (e, p);
                }
            }
            x += step;
        }
        y += step;
    }
    best.into_iter()
        .filter(|(e, _)| *e > need)
        .map(|(_, p)| p)
        .collect()
}

/// Normalised cross-correlation of the `tw`×`th` template against `l` with its top left at
/// (x, y). −1…1; −1 when it doesn't fit.
pub fn ncc(l: &Level, t: &[f32], tw: usize, th: usize, x: i32, y: i32) -> f32 {
    if x < 0 || y < 0 || x as usize + tw > l.w || y as usize + th > l.h {
        return -1.0;
    }
    let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for r in 0..th {
        let i = (y as usize + r) * l.w + x as usize;
        for (a, b) in l.px[i..i + tw].iter().zip(&t[r * tw..(r + 1) * tw]) {
            let (a, b) = (f64::from(*a), f64::from(*b));
            sa += a;
            sb += b;
            saa += a * a;
            sbb += b * b;
            sab += a * b;
        }
    }
    let n = (tw * th) as f64;
    let va = saa - sa * sa / n;
    let vb = sbb - sb * sb / n;
    if va < n * 4.0 || vb < n * 4.0 {
        return -1.0;
    }
    ((sab - sa * sb / n) / (va * vb).sqrt()) as f32
}

/// How well the template's edges line up with the picture's at (x, y): much harder to fool
/// than brightness, which any two soft shapes can share. −1…1.
pub fn edge_match(l: &Level, t: &[f32], tw: usize, th: usize, x: i32, y: i32) -> f32 {
    if x < 1 || y < 1 || x as usize + tw + 1 > l.w || y as usize + th + 1 > l.h {
        return -1.0;
    }
    let (mut ab, mut aa, mut bb) = (0.0f64, 1e-6f64, 1e-6f64);
    for r in 1..th - 1 {
        for c in 1..tw - 1 {
            let i = (y as usize + r) * l.w + x as usize + c;
            let k = r * tw + c;
            let (bx, by) = (
                f64::from(t[k + 1] - t[k - 1]) * 0.5,
                f64::from(t[k + tw] - t[k - tw]) * 0.5,
            );
            let (ax, ay) = (f64::from(l.gx[i]), f64::from(l.gy[i]));
            ab += ax * bx + ay * by;
            aa += ax * ax + ay * ay;
            bb += bx * bx + by * by;
        }
    }
    (ab / (aa * bb).sqrt()) as f32
}

/// Cuts `r` out of `l`, resampled to `tw`×`th`.
pub fn patch(l: &Level, r: Rect, tw: usize, th: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(tw * th);
    for y in 0..th {
        for x in 0..tw {
            let px = (r.x + (x as f32 + 0.5) * r.w / tw as f32 - 0.5).clamp(0.0, l.w as f32 - 1.01);
            let py = (r.y + (y as f32 + 0.5) * r.h / th as f32 - 0.5).clamp(0.0, l.h as f32 - 1.01);
            let (i, fx, fy) = l.weights(px, py);
            out.push(bilinear(&l.px, i, l.w, fx, fy));
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Natural-looking texture: value noise at three sizes.
    pub fn texture(x: f32, y: f32, seed: f32) -> f32 {
        let octave = |size: f32, salt: u32| -> f32 {
            let (u, v) = (x / size + 1000.0, y / size + 1000.0);
            let (ui, vi) = (u.floor(), v.floor());
            let (fu, fv) = (u - ui, v - vi);
            let s = |t: f32| t * t * (3.0 - 2.0 * t);
            let h = |a: f32, b: f32| -> f32 {
                let mut n = (a as u32).wrapping_mul(374_761_393)
                    ^ (b as u32).wrapping_mul(668_265_263)
                    ^ ((seed * 131.0) as u32 + salt).wrapping_mul(2_246_822_519);
                n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
                ((n ^ (n >> 16)) & 1023) as f32 / 1023.0
            };
            let top = h(ui, vi) + (h(ui + 1.0, vi) - h(ui, vi)) * s(fu);
            let bot = h(ui, vi + 1.0) + (h(ui + 1.0, vi + 1.0) - h(ui, vi + 1.0)) * s(fu);
            top + (bot - top) * s(fv)
        };
        20.0 + 110.0 * octave(26.0, 1) + 70.0 * octave(11.0, 2) + 45.0 * octave(5.0, 3)
    }

    fn image(w: usize, h: usize, f: impl Fn(f32, f32) -> f32) -> Vec<u8> {
        (0..w * h)
            .map(|i| f((i % w) as f32, (i / w) as f32).clamp(0.0, 255.0) as u8)
            .collect()
    }

    #[test]
    fn follows_shifts_small_and_large() {
        for (dx, dy) in [(0.4f32, -0.3f32), (3.2, 1.7), (-7.5, 5.0)] {
            let a = Pyramid::new(160, 96, &image(160, 96, |x, y| texture(x, y, 1.0)));
            let b = Pyramid::new(
                160,
                96,
                &image(160, 96, |x, y| texture(x - dx, y - dy, 1.0)),
            );
            let pts = corners(
                &a,
                Rect {
                    x: 30.0,
                    y: 20.0,
                    w: 100.0,
                    h: 56.0,
                },
                5,
                &[],
                &[],
            );
            assert!(pts.len() > 12);
            let mut good = 0;
            for p in &pts {
                if let Some(q) = follow_checked(&a, &b, *p) {
                    if (q.0 - p.0 - dx).abs() < 0.15 && (q.1 - p.1 - dy).abs() < 0.15 {
                        good += 1;
                    }
                }
            }
            assert!(
                good * 10 >= pts.len() * 8,
                "{good} of {} for {dx},{dy}",
                pts.len()
            );
        }
    }

    #[test]
    fn flat_areas_are_refused() {
        let a = Pyramid::new(96, 64, &[128; 96 * 64]);
        assert_eq!(follow(&a, &a, (48.0, 32.0)), None);
        assert!(corners(
            &a,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 96.0,
                h: 64.0
            },
            6,
            &[],
            &[]
        )
        .is_empty());
    }

    #[test]
    fn ncc_finds_a_patch() {
        let a = Pyramid::new(160, 96, &image(160, 96, |x, y| texture(x, y, 2.0)));
        let l = &a.levels[1];
        let t = patch(
            l,
            Rect {
                x: 20.0,
                y: 15.0,
                w: 16.0,
                h: 12.0,
            },
            16,
            12,
        );
        assert!(ncc(l, &t, 16, 12, 20, 15) > 0.99);
        assert!(ncc(l, &t, 16, 12, 50, 30) < 0.7);
        assert_eq!(ncc(l, &t, 16, 12, 75, 40), -1.0);
    }
}
