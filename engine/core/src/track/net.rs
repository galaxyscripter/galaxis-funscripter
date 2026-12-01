//! A stretchy net over a part: many small spots, each looking for itself, held together by their
//! neighbours. What is hidden is carried by what can be seen next to it.

use super::flow::{corners_at, follow_checked, Pyramid, Rect};
use super::plan::{inside, Kind, DOTS};
use super::pose::{patch, Pose};
use super::solid::{fit, on_body, Lie};

type Pt = (f32, f32);

const COLS: usize = 7;
const ROWS: usize = 8;
/// How strongly neighbours hold on to each other, and everything to its place.
const PULL: f32 = 0.9;
const HOME: f32 = 0.03;

#[derive(Debug, Clone)]
struct Node {
    rest: Pt,
    p: Pt,
    seen: bool,
    /// Its looks: where it was placed, and lately.
    looks: Vec<Vec<f32>>,
    /// Off its place, along the box, pixels.
    d: Pt,
    body: [f32; 3],
    near: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Net {
    nodes: Vec<Node>,
    /// The first ones are the person's dots.
    own: usize,
    size: Pt,
    kind: Kind,
    pub lie: Option<Lie>,
    count: usize,
}

fn turn(p: Pt, rot: f32) -> Pt {
    let (s, c) = rot.sin_cos();
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

fn place(p: &Pose, size: Pt, at: Pt) -> Pt {
    let q = turn((at.0 * size.0 * p.sx, at.1 * size.1 * p.sy), p.rot);
    (p.c.0 + q.0, p.c.1 + q.1)
}

impl Net {
    pub fn new(f: &Pyramid, p: &Pose, size: Pt, dots: &[Pt], outline: &[Pt], kind: Kind) -> Net {
        let cell = (0.92 / COLS as f32, 0.92 / ROWS as f32);
        let mut at: Vec<Pt> = dots.to_vec();
        let own = at.len();
        for j in 0..ROWS {
            for i in 0..COLS {
                let r = (
                    (i as f32 + 0.5 - COLS as f32 / 2.0) * cell.0,
                    (j as f32 + 0.5 - ROWS as f32 / 2.0) * cell.1,
                );
                let ok = if outline.len() > 2 {
                    inside(outline, r)
                } else {
                    r.0.hypot(r.1) < 0.44
                };
                if !ok
                    || at
                        .iter()
                        .any(|a| (a.0 - r.0).hypot(a.1 - r.1) < cell.0 * 0.6)
                {
                    continue;
                }
                // Onto something that can be told from its surroundings, if there is any.
                let q = place(p, size, r);
                let w = cell.0 * size.0 * p.sx;
                let a = Rect {
                    x: q.0 - w / 2.0,
                    y: q.1 - w / 2.0,
                    w,
                    h: w,
                };
                let q = corners_at(f, a, 1, &[], &[], 10.0)
                    .first()
                    .copied()
                    .unwrap_or(q);
                let l = turn((q.0 - p.c.0, q.1 - p.c.1), -p.rot);
                at.push((l.0 / (size.0 * p.sx), l.1 / (size.1 * p.sy)));
            }
        }
        let far = 1.7 * cell.0.max(cell.1);
        let near: Vec<Vec<usize>> = at
            .iter()
            .enumerate()
            .map(|(i, a)| {
                (0..at.len())
                    .filter(|j| *j != i && (at[*j].0 - a.0).hypot(at[*j].1 - a.1) < far)
                    .collect()
            })
            .collect();
        let nodes = at
            .into_iter()
            .zip(near)
            .map(|(r, near)| {
                let q = place(p, size, r);
                let t = patch(f, &Pose { c: q, ..*p });
                Node {
                    rest: r,
                    p: q,
                    seen: t.is_some(),
                    looks: t.into_iter().collect(),
                    d: (0.0, 0.0),
                    body: on_body(kind, size, r),
                    near,
                }
            })
            .collect();
        Net {
            nodes,
            own,
            size,
            kind,
            lie: None,
            count: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Where the person's own dots are, and whether they can be seen.
    pub fn dots(&self) -> Vec<(Pt, bool)> {
        self.nodes[..self.own]
            .iter()
            .map(|n| (n.p, n.seen))
            .collect()
    }

    /// The same within the box, −0.5…0.5, as thousandths.
    pub fn spots(&self, p: &Pose) -> [[i16; 2]; DOTS] {
        let mut v = [[0; 2]; DOTS];
        for (v, n) in v.iter_mut().zip(&self.nodes[..self.own]) {
            let q = turn((n.p.0 - p.c.0, n.p.1 - p.c.1), -p.rot);
            let k = |x: f32, l: f32| ((x / l.max(1.0)) * 1000.0).clamp(-900.0, 900.0) as i16;
            *v = [k(q.0, self.size.0 * p.sx), k(q.1, self.size.1 * p.sy)];
        }
        v
    }

    /// Which of the person's dots can be seen (see `dots`).
    pub fn bits(&self) -> u32 {
        let own = self.nodes[..self.own].iter().take(30).enumerate();
        own.fold(super::dots::KNOWN, |v, (i, n)| v | (u32::from(n.seen) << i))
    }

    /// It was covered: nothing is where it was.
    pub fn lost(&mut self) {
        for n in &mut self.nodes {
            n.seen = false;
            n.d = (0.0, 0.0);
        }
    }

    /// The share of it that can be seen.
    pub fn share(&self) -> f32 {
        self.nodes.iter().filter(|n| n.seen).count() as f32 / self.nodes.len().max(1) as f32
    }

    pub fn start(&mut self, l: Lie) {
        // Where on the body each of them is, as it lies now.
        for n in &mut self.nodes {
            let mut at = n.rest;
            for _ in 0..12 {
                let q = l.put(&on_body(self.kind, self.size, at));
                let e = turn((n.p.0 - q.0, n.p.1 - q.1), -l.rot);
                at.0 = (at.0 + 0.8 * e.0 / (l.s * self.size.0)).clamp(-0.6, 0.6);
                at.1 = (at.1 + 0.8 * e.1 / (l.s * self.size.1)).clamp(-0.7, 0.7);
            }
            n.body = on_body(self.kind, self.size, at);
        }
        self.lie = Some(l);
    }

    /// From one frame to the next; `p` is where the part as a whole is in the second.
    pub fn step(&mut self, a: &Pyramid, b: &Pyramid, p: &Pose, avoid: &[Rect]) {
        self.count += 1;
        let like = |n: &Node, at: Pt| {
            patch(b, &Pose { c: at, ..*p }).map_or(-1.0, |v| {
                n.looks
                    .iter()
                    .map(|t| t.iter().zip(&v).map(|(a, b)| a * b).sum::<f32>())
                    .fold(-1.0, f32::max)
            })
        };
        let covered = |q: Pt| avoid.iter().any(|r| r.contains(q, 0.0));
        let mut found: Vec<Option<(Pt, f32)>> = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let base = place(p, self.size, n.rest);
            let d = turn(n.d, p.rot);
            let guess = (base.0 + d.0, base.1 + d.1);
            let mut best: Option<(Pt, f32)> = None;
            if n.seen {
                if let Some(q) = follow_checked(a, b, n.p) {
                    let s = like(n, q);
                    if s > if covered(q) { 0.65 } else { 0.5 } {
                        best = Some((q, s));
                    }
                }
            }
            if best.is_none() {
                let need = if covered(guess) { 0.8 } else { 0.68 };
                for y in -2..=2 {
                    for x in -2..=2 {
                        let q = (guess.0 + x as f32 * 1.4, guess.1 + y as f32 * 1.4);
                        let s = like(n, q);
                        if s > need && best.is_none_or(|b| s > b.1) {
                            best = Some((q, s));
                        }
                    }
                }
            }
            found.push(best.map(|(q, s)| {
                let l = turn((q.0 - base.0, q.1 - base.1), -p.rot);
                (l, s)
            }));
        }
        // What is far from where its neighbours have it isn't it.
        let slack = (0.1 * self.size.0.min(self.size.1)).clamp(2.0, 6.0);
        for i in 0..found.len() {
            let Some((q, _)) = found[i] else { continue };
            let mut xs: Vec<f32> = Vec::new();
            let mut ys: Vec<f32> = Vec::new();
            for j in &self.nodes[i].near {
                if let Some((o, _)) = found[*j] {
                    xs.push(o.0);
                    ys.push(o.1);
                }
            }
            if xs.len() < 3 {
                continue;
            }
            xs.sort_by(f32::total_cmp);
            ys.sort_by(f32::total_cmp);
            let m = (xs[xs.len() / 2], ys[ys.len() / 2]);
            if (q.0 - m.0).hypot(q.1 - m.1) > slack {
                found[i] = None;
            }
        }
        for _ in 0..24 {
            for i in 0..self.nodes.len() {
                let (mut x, mut y, mut w) = (0.0, 0.0, HOME);
                for j in &self.nodes[i].near {
                    let o = self.nodes[*j].d;
                    let k = PULL / self.nodes[i].near.len() as f32;
                    x += k * o.0;
                    y += k * o.1;
                    w += k;
                }
                if let Some((q, s)) = found[i] {
                    let k = 2.0 * s * s;
                    x += k * q.0;
                    y += k * q.1;
                    w += k;
                }
                self.nodes[i].d = (x / w, y / w);
            }
        }
        for (n, f) in self.nodes.iter_mut().zip(&found) {
            let base = place(p, self.size, n.rest);
            let d = turn(n.d, p.rot);
            n.p = (base.0 + d.0, base.1 + d.1);
            n.seen = f.is_some();
        }
        if self.count % 10 == 0 {
            for n in self.nodes.iter_mut().filter(|n| n.seen) {
                let Some(v) = patch(b, &Pose { c: n.p, ..*p }) else {
                    continue;
                };
                let s = n
                    .looks
                    .iter()
                    .map(|t| t.iter().zip(&v).map(|(a, b)| a * b).sum::<f32>())
                    .fold(-1.0, f32::max);
                if (0.6..0.88).contains(&s) {
                    if n.looks.len() >= 4 {
                        n.looks.remove(1);
                    }
                    n.looks.push(v);
                }
            }
        }
        let was = self.lie.unwrap_or(Lie {
            c: p.c,
            s: (p.sx * p.sy).sqrt(),
            rot: p.rot,
            yaw: 0.0,
            nod: 0.0,
        });
        let pts: Vec<([f32; 3], Pt)> = self
            .nodes
            .iter()
            .filter(|n| n.seen)
            .map(|n| (n.body, n.p))
            .collect();
        if pts.len() >= 6 {
            let slack = (0.06 * self.size.0.min(self.size.1)).clamp(1.2, 4.0);
            self.lie = fit(&pts, &Lie { c: p.c, ..was }, slack).or(self.lie);
        }
    }
}
