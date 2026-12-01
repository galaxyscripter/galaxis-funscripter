//! The dots of a part, each followed by itself. A dot that something is in front of is placed by
//! those that can be seen, and is taken up again once it looks like itself there.

use super::flow::{corners_at, follow_checked, Pyramid, Rect};
use super::plan::Kind;
use super::pose::{patch, Pose};
use super::solid::{fit, on_body, Lie};

type Pt = (f32, f32);

/// Looks of one dot that are kept: where it was placed, and the latest.
const LOOKS: usize = 4;
/// Of those the person placed it with, how many are known.
const KNOWN_LOOKS: usize = 10;
/// Alike enough to go on with, and to be taken up again.
const GOES_ON: f32 = 0.45;
const AGAIN: f32 = 0.72;
/// How much more that takes under the box of something in front.
const COVER: f32 = 0.15;
/// Alike enough to be shown as seen.
const THERE: f32 = 0.68;

/// In `bits`: it was looked at.
pub const KNOWN: u32 = 1 << 31;

#[derive(Debug, Clone)]
pub struct Dot {
    /// Within the box, −0.5…0.5.
    pub rest: Pt,
    pub p: Pt,
    pub seen: bool,
    /// Found while following: it only counts once it has gone along for a while.
    pub young: usize,
    /// When it was last seen.
    last: usize,
    looks: Vec<Vec<f32>>,
    /// Its looks at the person's other points.
    known: Vec<Vec<f32>>,
    /// It looks like itself where it is, whether or not it fits in with the others.
    pub there: bool,
    /// Where it is on the body in space.
    body: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct Dots {
    pub all: Vec<Dot>,
    /// The first ones are the person's, the rest were found.
    pub own: usize,
    size: Pt,
    kind: Kind,
    /// How it lies in space, against how it lay where it was placed.
    pub lie: Option<Lie>,
    count: usize,
}

fn place(p: &Pose, size: Pt, at: Pt) -> Pt {
    let (s, c) = p.rot.sin_cos();
    let (x, y) = (at.0 * size.0 * p.sx, at.1 * size.1 * p.sy);
    (p.c.0 + x * c - y * s, p.c.1 + x * s + y * c)
}

fn best(looks: impl Iterator<Item = impl std::ops::Deref<Target = Vec<f32>>>, v: &[f32]) -> f32 {
    looks
        .map(|t| t.iter().zip(v).map(|(a, b)| a * b).sum::<f32>())
        .fold(-1.0, f32::max)
}

/// As it looked where it was placed, and lately.
fn alike(d: &Dot, f: &Pyramid, p: &Pose, at: Pt) -> f32 {
    patch(f, &Pose { c: at, ..*p }).map_or(-1.0, |v| best(d.looks.iter(), &v))
}

/// As it looked at any of the person's points. (Only to tell whether it can be seen: placing the
/// part by those as well was worse.)
fn alike_any(d: &Dot, f: &Pyramid, p: &Pose, at: Pt) -> f32 {
    patch(f, &Pose { c: at, ..*p }).map_or(-1.0, |v| best(d.looks.iter().chain(&d.known), &v))
}

/// The looks of all dots of a part where it was placed, in order.
pub fn looks_of(f: &Pyramid, r: &Rect, rot: f32, dots: &[Pt]) -> Vec<Option<Vec<f32>>> {
    let p = Pose {
        c: r.centre(),
        rot,
        sx: 1.0,
        sy: 1.0,
    };
    dots.iter()
        .map(|d| {
            patch(
                f,
                &Pose {
                    c: place(&p, (r.w, r.h), *d),
                    ..p
                },
            )
        })
        .collect()
}

impl Dots {
    /// `given`: the person's own. More are found on it, up to `most`.
    pub fn new(f: &Pyramid, p: &Pose, size: Pt, given: &[Pt], most: usize, kind: Kind) -> Dots {
        let mut rest: Vec<Pt> = given.to_vec();
        let own = rest.len();
        if rest.len() < most {
            let l = 0.8 * size.0.hypot(size.1);
            let area = Rect {
                x: p.c.0 - l / 2.0,
                y: p.c.1 - l / 2.0,
                w: l,
                h: l,
            };
            let (s, c) = p.rot.sin_cos();
            let have: Vec<Pt> = rest.iter().map(|d| place(p, size, *d)).collect();
            for q in corners_at(f, area, 6, &[], &have, 20.0) {
                let (x, y) = (q.0 - p.c.0, q.1 - p.c.1);
                let r = (
                    (x * c + y * s) / (size.0 * p.sx),
                    (-x * s + y * c) / (size.1 * p.sy),
                );
                // The corners of the box are mostly what is behind.
                if r.0.hypot(r.1) < 0.38 && rest.len() < most {
                    rest.push(r);
                }
            }
        }
        let all = rest
            .into_iter()
            .map(|r| {
                let at = place(p, size, r);
                let t = patch(f, &Pose { c: at, ..*p });
                Dot {
                    rest: r,
                    p: at,
                    seen: t.is_some(),
                    young: 0,
                    last: 0,
                    looks: t.into_iter().collect(),
                    known: Vec::new(),
                    there: true,
                    body: on_body(kind, size, r),
                }
            })
            .enumerate()
            .filter(|(i, d)| *i < own || !d.looks.is_empty())
            .map(|x| x.1)
            .collect();
        Dots {
            all,
            own,
            size,
            kind,
            lie: None,
            count: 0,
        }
    }

    /// Which of the person's own can be seen, as bits; the highest says that it is known.
    pub fn bits(&self) -> u32 {
        let own = self.all.iter().take(self.own.min(30)).enumerate();
        own.fold(KNOWN, |v, (i, d)| v | (u32::from(d.there) << i))
    }

    /// Those the person said can't be seen there.
    pub fn hide(&mut self, hid: u16) {
        for (i, d) in self.all.iter_mut().take(self.own.min(16)).enumerate() {
            if hid >> i & 1 == 1 {
                d.seen = false;
                d.there = false;
                d.looks.clear();
            }
        }
    }

    /// What its own dots look like at the person's other points, those with as many dots.
    pub fn know(&mut self, all: &[&Vec<Option<Vec<f32>>>]) {
        for l in all.iter().filter(|l| l.len() == self.own) {
            for (d, t) in self.all.iter_mut().zip(l.iter()) {
                if let Some(t) = t.as_ref().filter(|_| d.known.len() < KNOWN_LOOKS) {
                    d.known.push(t.clone());
                }
            }
        }
    }

    /// Where its own dots are when it faces the camera (as at the part's first point): how it is
    /// turned is told against that. `face`: the third of them is the tip of the nose.
    pub fn against(&mut self, at: &[Pt], size: Pt, face: bool, p: &Pose) {
        if at.len() != self.own || self.own < 4 {
            return;
        }
        for (i, (d, a)) in self.all.iter_mut().zip(at).enumerate() {
            d.body = on_body(self.kind, size, *a);
            if face && i == 2 {
                d.body[2] += 0.14 * size.0.min(size.1);
            }
        }
        let k = ((self.size.0 * self.size.1) / (size.0 * size.1).max(1.0)).sqrt();
        let start = Lie {
            c: p.c,
            s: k.clamp(0.4, 2.5),
            rot: p.rot,
            yaw: 0.0,
            nod: 0.0,
        };
        // Placed by hand: freely, from as it faces the camera.
        let pts: Vec<([f32; 3], Pt)> = self
            .all
            .iter()
            .take(self.own)
            .map(|d| (d.body, d.p))
            .collect();
        let mut l = start;
        for _ in 0..4 {
            match fit(&pts, &l, 3.0) {
                Some(x) => l = x,
                None => return,
            }
        }
        self.lie = Some(l);
        // Those found on it as it lies now belong further round.
        for d in self.all.iter_mut().skip(self.own) {
            d.body = on_body(self.kind, self.size, d.rest);
        }
    }

    pub fn seen(&self) -> usize {
        self.all.iter().filter(|d| d.seen).count()
    }

    /// Everything where it belongs at a pose, to be looked for there.
    pub fn back_at(&mut self, p: &Pose) {
        for d in &mut self.all {
            d.p = place(p, self.size, d.rest);
            d.seen = false;
            d.there = false;
        }
        self.lie = None;
    }

    /// The whole of it, as the dots that can be seen say; none when too few agree.
    pub fn step(&mut self, a: &Pyramid, b: &Pyramid, p: &Pose, avoid: &[Rect]) -> Option<Pose> {
        self.count += 1;
        let free = |q: Pt| !avoid.iter().any(|r| r.contains(q, 1.0));
        for d in self.all.iter_mut().filter(|d| d.seen) {
            match follow_checked(a, b, d.p).filter(|q| free(*q)) {
                Some(q) if alike(d, b, p, q) >= GOES_ON => d.p = q,
                _ => d.seen = false,
            }
        }
        // (Placing it by the body in space was worse: that only says how it is turned.)
        self.body(p);
        let fit = self.agree(p);
        let q = fit.unwrap_or(*p);
        if fit.is_some() {
            self.try_young(&q);
        }
        let now = self.count;
        for d in self.all.iter_mut().filter(|d| d.seen) {
            d.last = now;
        }
        // Those that were hidden: are they to be seen where they should be?
        let near = fit.is_some();
        if near || self.count % 3 == 0 {
            // Where the others say it is there is little to look for.
            let (reach, hop) = if near { (2, 1.1) } else { (5, 1.5) };
            for d in self.all.iter_mut().filter(|d| !d.seen) {
                d.p = place(&q, self.size, d.rest);
                if !free(d.p) {
                    continue;
                }
                let mut best = (d.p, AGAIN);
                for y in -reach..=reach {
                    for x in -reach..=reach {
                        let at = (d.p.0 + x as f32 * hop, d.p.1 + y as f32 * hop);
                        let s = alike(d, b, &q, at);
                        if s > best.1 {
                            best = (at, s);
                            d.seen = true;
                        }
                    }
                }
                if d.seen {
                    d.p = best.0;
                }
            }
        }
        // Shown as seen: what looks like itself, also where it doesn't fit in with the rest (a part
        // that turns isn't flat). Where the body has it, or where the box has it.
        let lie = self.lie;
        for d in self.all.iter_mut() {
            d.there = d.seen;
            if d.seen {
                continue;
            }
            let mut spots = vec![place(&q, self.size, d.rest)];
            spots.extend(lie.map(|l| l.put(&d.body)));
            d.there = spots.into_iter().any(|c| {
                // Within the box of something in front: that box is larger than the thing.
                let need = THERE + if free(c) { 0.0 } else { COVER };
                (-2..=2).any(|y| {
                    (-2..=2).any(|x| {
                        alike_any(d, b, &q, (c.0 + x as f32 * 1.5, c.1 + y as f32 * 1.5)) > need
                    })
                })
            });
        }
        // How it looks now, while it is clear that this is it.
        if self.count % 8 == 0 && fit.is_some() {
            for d in self.all.iter_mut().filter(|d| d.seen) {
                let s = alike(d, b, &q, d.p);
                if (0.55..0.85).contains(&s) {
                    if let Some(t) = patch(b, &Pose { c: d.p, ..q }) {
                        if d.looks.len() >= LOOKS {
                            d.looks.remove(1);
                        }
                        d.looks.push(t);
                    }
                }
            }
        }
        fit
    }

    /// As a body in space: which of the dots fit together on it.
    fn body(&mut self, p: &Pose) -> bool {
        let was = self.lie.unwrap_or(Lie {
            c: p.c,
            s: (p.sx * p.sy).sqrt(),
            rot: p.rot,
            yaw: 0.0,
            nod: 0.0,
        });
        // Where it is, the dots together say; how it is turned changes from there.
        let was = Lie { c: p.c, ..was };
        let pts: Vec<([f32; 3], Pt)> = self
            .all
            .iter()
            .filter(|d| d.seen && d.young == 0)
            .map(|d| (d.body, d.p))
            .collect();
        let slack = (0.06 * self.size.0.min(self.size.1)).clamp(1.2, 4.0);
        let Some(l) = fit(&pts, &was, slack) else {
            return false;
        };
        let good = pts
            .iter()
            .filter(|(x, p)| {
                let q = l.put(x);
                (q.0 - p.0).hypot(q.1 - p.1) < slack * 1.5
            })
            .count();
        if good < 4 || good * 2 < pts.len() {
            return false;
        }
        self.lie = Some(l);
        true
    }

    /// New dots count once they have gone along with the rest for a while; those that don't, go.
    fn try_young(&mut self, q: &Pose) {
        let size = self.size;
        let slack = (0.07 * size.0.min(size.1)).clamp(1.5, 4.0);
        let (own, now) = (self.own, self.count);
        let mut i = 0;
        self.all.retain_mut(|d| {
            i += 1;
            if i <= own {
                return true;
            }
            if d.young > 0 {
                let e = place(q, size, d.rest);
                if !d.seen || (e.0 - d.p.0).hypot(e.1 - d.p.1) > slack {
                    return false;
                }
                d.young -= 1;
            }
            d.seen || now - d.last < 45
        });
    }

    /// Takes up new ones on what can be seen of it now.
    pub fn grow(
        &mut self,
        f: &Pyramid,
        p: &Pose,
        avoid: &[Rect],
        most: usize,
        inside: impl Fn(Pt) -> bool,
    ) {
        if self.seen() >= most || self.all.len() >= most + 6 {
            return;
        }
        let l = 0.9 * (self.size.0 * p.sx).hypot(self.size.1 * p.sy);
        let area = Rect {
            x: p.c.0 - l / 2.0,
            y: p.c.1 - l / 2.0,
            w: l,
            h: l,
        };
        let have: Vec<Pt> = self.all.iter().map(|d| d.p).collect();
        let (s, c) = p.rot.sin_cos();
        for q in corners_at(f, area, 6, avoid, &have, 20.0) {
            let (x, y) = (q.0 - p.c.0, q.1 - p.c.1);
            let r = (
                (x * c + y * s) / (self.size.0 * p.sx),
                (-x * s + y * c) / (self.size.1 * p.sy),
            );
            if !inside(r) || self.all.len() >= most + 6 {
                continue;
            }
            if let Some(t) = patch(f, &Pose { c: q, ..*p }) {
                self.all.push(Dot {
                    rest: r,
                    p: q,
                    seen: true,
                    young: 12,
                    last: self.count,
                    looks: vec![t],
                    known: Vec::new(),
                    there: true,
                    body: on_body(self.kind, self.size, r),
                });
            }
        }
    }

    /// Any two dots say where the rest must be; whichever two most others agree with are right.
    /// Those that don't agree aren't where they seem.
    fn agree(&mut self, p: &Pose) -> Option<Pose> {
        let here: Vec<usize> = (0..self.all.len())
            .filter(|i| self.all[*i].seen && self.all[*i].young == 0)
            .collect();
        if here.len() < 3 {
            return None;
        }
        let flat = Pose {
            c: (0.0, 0.0),
            rot: 0.0,
            ..*p
        };
        let r: Vec<Pt> = self
            .all
            .iter()
            .map(|d| place(&flat, self.size, d.rest))
            .collect();
        let slack = (0.09 * self.size.0.min(self.size.1)).clamp(1.5, 5.0);
        let put = |q: &(Pt, f32, f32), i: usize| {
            let (s, c) = q.1.sin_cos();
            let (x, y) = (r[i].0 * q.2, r[i].1 * q.2);
            (q.0 .0 + x * c - y * s, q.0 .1 + x * s + y * c)
        };
        let mut best: (usize, Option<(Pt, f32, f32)>) = (2, None);
        for (n, &i) in here.iter().enumerate() {
            for &j in &here[n + 1..] {
                let (u, v) = (
                    (r[j].0 - r[i].0, r[j].1 - r[i].1),
                    (
                        self.all[j].p.0 - self.all[i].p.0,
                        self.all[j].p.1 - self.all[i].p.1,
                    ),
                );
                let l = u.0.hypot(u.1);
                if l < 4.0 {
                    continue;
                }
                let k = v.0.hypot(v.1) / l;
                let turn = v.1.atan2(v.0) - u.1.atan2(u.0);
                let off = (turn - p.rot + std::f32::consts::PI)
                    .rem_euclid(2.0 * std::f32::consts::PI)
                    - std::f32::consts::PI;
                if !(0.75..1.33).contains(&k) || off.abs() > 0.5 {
                    continue;
                }
                let turn = p.rot + off;
                let mut q = ((0.0, 0.0), turn, k);
                let (a, b) = (put(&q, i), put(&q, j));
                let (pi, pj) = (self.all[i].p, self.all[j].p);
                q.0 = (
                    (pi.0 - a.0 + pj.0 - b.0) / 2.0,
                    (pi.1 - a.1 + pj.1 - b.1) / 2.0,
                );
                let n = here
                    .iter()
                    .filter(|m| {
                        let at = put(&q, **m);
                        (at.0 - self.all[**m].p.0).hypot(at.1 - self.all[**m].p.1) < slack
                    })
                    .count();
                if n > best.0 {
                    best = (n, Some(q));
                }
            }
        }
        let q = best.1?;
        // The middle of all that agree, not only of those two.
        let mut off = (0.0, 0.0, 0.0f32);
        for &m in &here {
            let at = put(&q, m);
            let d = &mut self.all[m];
            let e = (d.p.0 - at.0, d.p.1 - at.1);
            if e.0.hypot(e.1) < slack {
                off = (off.0 + e.0, off.1 + e.1, off.2 + 1.0);
            } else if e.0.hypot(e.1) > slack * 2.0 {
                d.seen = false;
            }
        }
        let n = off.2.max(1.0);
        Some(Pose {
            c: (q.0 .0 + off.0 / n, q.0 .1 + off.1 / n),
            rot: q.1,
            sx: p.sx * q.2,
            sy: p.sy * q.2,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spots on something that slides right, `cover`ed up to a column.
    fn frame(dx: f32, cover: f32) -> Pyramid {
        let (w, h) = (160usize, 120usize);
        let spot = |x: f32, y: f32| {
            let n = |i: f32, j: f32| ((i * 12.9898 + j * 78.233).sin() * 43758.547).fract().abs();
            let (i, j) = ((x / 5.0).floor(), (y / 5.0).floor());
            let (u, v) = (x / 5.0 - i, y / 5.0 - j);
            let a = n(i, j) * (1.0 - u) + n(i + 1.0, j) * u;
            let b = n(i, j + 1.0) * (1.0 - u) + n(i + 1.0, j + 1.0) * u;
            (a * (1.0 - v) + b * v) * 220.0
        };
        let px: Vec<u8> = (0..w * h)
            .map(|k| {
                let (x, y) = ((k % w) as f32, (k / w) as f32);
                if x < cover {
                    return 90;
                }
                spot(x - dx + 500.0, y + 500.0) as u8
            })
            .collect();
        Pyramid::new(w, h, &px)
    }

    #[test]
    fn covered_dots_go_along_and_are_taken_up_again() {
        let p = |x: f32| Pose {
            c: (70.0 + x, 60.0),
            rot: 0.0,
            sx: 1.0,
            sy: 1.0,
        };
        let given = [
            (-0.35, -0.3),
            (-0.35, 0.3),
            (0.1, -0.2),
            (0.1, 0.25),
            (0.35, 0.0),
        ];
        let mut d = Dots::new(
            &frame(0.0, 0.0),
            &p(0.0),
            (60.0, 50.0),
            &given,
            0,
            Kind::Custom,
        );
        assert_eq!(d.bits(), KNOWN | 0b11111);
        let cover = |k: usize| if (8..20).contains(&k) { 70.0 } else { 0.0 };
        for k in 1..28usize {
            let x = k as f32 * 0.8;
            let (a, b) = (frame(x - 0.8, cover(k - 1)), frame(x, cover(k)));
            let q = d
                .step(&a, &b, &p(x - 0.8), &[])
                .expect("enough can be seen");
            assert!((q.c.0 - 70.0 - x).abs() < 1.2, "{k}: {:?}", q.c);
            let e = (d.all[0].p.0 - (70.0 + x - 21.0)).abs();
            assert!(e < 2.6, "{k}: {e}");
            if (10..16).contains(&k) {
                assert_eq!(d.bits() & 0b11, 0, "{k}");
            }
        }
        assert_eq!(d.bits(), KNOWN | 0b11111);
    }
}
