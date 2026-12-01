//! From what was followed to script points and confidence, per axis.

use super::align::{self, Lag, Piece};
use super::blend::{blend, rhythm, rhythm_over, wide, without, Blended, Track};
use super::plan::{Kind, BASE, TIP};
use super::signal::{actions, adaptive_smooth, detrend, gaussian, peaks, percentile, period};
use crate::funscript::{Action, Script};
use crate::tcode::Axis;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What one box did, frame by frame.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Body {
    /// Which part this is (1, 2 … ; see `plan`).
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub kind: Kind,
    /// Parts of the box, each with its own motion: bodies bend, and one part may move against
    /// another.
    pub cells: Vec<Track>,
    /// Of the box as a whole.
    pub rot: Vec<f32>,
    pub scale: Vec<f32>,
    pub stretch: Vec<f32>,
    pub shear: Vec<f32>,
    pub q: Vec<f32>,
    /// x, y, w, h per frame; w = 0: not in the picture, below 0: not followed there.
    pub rect: Vec<[f32; 4]>,
    /// Tilt per frame, radians. Empty = never tilted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tilt: Vec<f32>,
    /// Which dots can be seen, per frame (see `dots`). Empty = not known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dots: Vec<u32>,
    /// How it is turned out of the picture, per frame: to the right and up, radians. Empty = not
    /// known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turn: Vec<[f32; 2]>,
    /// Where its dots are within its box per frame, thousandths from its middle. Empty = where they
    /// were placed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<Vec<i16>>,
}

/// A part's place in frames it wasn't followed in.
pub const OFF: [f32; 4] = [0.0, 0.0, -1.0, 0.0];

/// Motion of one section. This is what the cache holds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Raw {
    /// First frame number in the video.
    pub first: usize,
    pub bodies: Vec<Body>,
    pub cam: Track,
    /// Depth from the two eyes of a VR video (B against A), pixels of shift.
    #[serde(default)]
    pub depth: Vec<f32>,
}

impl Raw {
    /// Frames `from`…`to` (video frame numbers) of it.
    pub fn slice(&self, from: usize, to: usize) -> Option<Raw> {
        let a = from.max(self.first);
        let b = to.min(self.first + self.len());
        if b < a + 8 {
            return None;
        }
        let (i, j) = (a - self.first, b - self.first);
        fn cut<T: Clone>(v: &[T], i: usize, j: usize) -> Vec<T> {
            v.get(i..j).map(<[T]>::to_vec).unwrap_or_default()
        }
        let track = |t: &Track| Track {
            x: cut(&t.x, i, j),
            y: cut(&t.y, i, j),
            q: cut(&t.q, i, j),
        };
        Some(Raw {
            first: a,
            bodies: self
                .bodies
                .iter()
                .map(|b| Body {
                    id: b.id,
                    kind: b.kind,
                    cells: b.cells.iter().map(track).collect(),
                    rot: cut(&b.rot, i, j),
                    scale: cut(&b.scale, i, j),
                    stretch: cut(&b.stretch, i, j),
                    shear: cut(&b.shear, i, j),
                    q: cut(&b.q, i, j),
                    rect: cut(&b.rect, i, j),
                    tilt: cut(&b.tilt, i, j),
                    dots: cut(&b.dots, i, j),
                    turn: cut(&b.turn, i, j),
                    at: cut(&b.at, i, j),
                })
                .collect(),
            cam: track(&self.cam),
            depth: cut(&self.depth, i, j),
        })
    }

    /// Whether anything was followed at its frame `i`.
    pub fn seen_at(&self, i: usize) -> bool {
        self.cam.q.get(i).is_some_and(|q| *q >= 0.0)
    }

    /// Stretches it to cover frames `a`…`b` (video frame numbers); new frames weren't followed.
    fn reach_to(&mut self, a: usize, b: usize) {
        fn grow<T: Clone>(v: &mut Vec<T>, front: usize, back: usize, x: T) {
            v.splice(0..0, std::iter::repeat_n(x.clone(), front));
            v.extend(std::iter::repeat_n(x, back));
        }
        let front = self.first.saturating_sub(a);
        let back = b.saturating_sub(self.first + self.len());
        if front + back == 0 {
            return;
        }
        self.first -= front;
        let track = |t: &mut Track, q: f32| {
            grow(&mut t.x, front, back, 0.0);
            grow(&mut t.y, front, back, 0.0);
            grow(&mut t.q, front, back, q);
        };
        track(&mut self.cam, -1.0);
        if !self.depth.is_empty() {
            let (x, y) = (self.depth[0], self.depth[self.depth.len() - 1]);
            self.depth.splice(0..0, std::iter::repeat_n(x, front));
            self.depth.extend(std::iter::repeat_n(y, back));
        }
        for b in &mut self.bodies {
            for c in &mut b.cells {
                track(c, 0.0);
            }
            for v in [
                &mut b.rot,
                &mut b.scale,
                &mut b.stretch,
                &mut b.shear,
                &mut b.q,
            ] {
                grow(v, front, back, 0.0);
            }
            grow(&mut b.rect, front, back, OFF);
            if !b.tilt.is_empty() {
                grow(&mut b.tilt, front, back, 0.0);
            }
            if !b.dots.is_empty() {
                grow(&mut b.dots, front, back, 0);
            }
            if !b.turn.is_empty() {
                grow(&mut b.turn, front, back, [0.0; 2]);
            }
            if !b.at.is_empty() {
                grow(&mut b.at, front, back, Vec::new());
            }
        }
    }

    /// With `piece` in place of its own frames; `only` these parts, or all and the camera too.
    pub fn with(&self, piece: &Raw, only: Option<&[u32]>) -> Raw {
        let mut r = self.clone();
        r.reach_to(piece.first, piece.first + piece.len());
        let (n, a) = (r.len(), piece.first - r.first);
        let z = a + piece.len();
        let fits = |id: u32| only.is_none_or(|o| o.contains(&id));
        for p in piece.bodies.iter().filter(|p| fits(p.id)) {
            let k = r
                .bodies
                .iter()
                .position(|b| b.id == p.id)
                .unwrap_or_else(|| {
                    let blank = || Track {
                        x: vec![0.0; n],
                        y: vec![0.0; n],
                        q: vec![0.0; n],
                    };
                    r.bodies.push(Body {
                        id: p.id,
                        kind: p.kind,
                        cells: vec![blank(); p.cells.len()],
                        rot: vec![0.0; n],
                        scale: vec![0.0; n],
                        stretch: vec![0.0; n],
                        shear: vec![0.0; n],
                        q: vec![0.0; n],
                        rect: vec![OFF; n],
                        tilt: Vec::new(),
                        dots: Vec::new(),
                        turn: Vec::new(),
                        at: Vec::new(),
                    });
                    r.bodies.len() - 1
                });
            let b = &mut r.bodies[k];
            if b.cells.len() != p.cells.len() {
                b.cells = vec![
                    Track {
                        x: vec![0.0; n],
                        y: vec![0.0; n],
                        q: vec![0.0; n],
                    };
                    p.cells.len()
                ];
            }
            b.kind = p.kind;
            let skip = usize::from(b.rect[a][2] >= 0.0);
            b.rect[a..z].copy_from_slice(&p.rect);
            if p.tilt.len() == p.rect.len() || !b.tilt.is_empty() {
                b.tilt.resize(n, 0.0);
                match p.tilt.len() == z - a {
                    true => b.tilt[a..z].copy_from_slice(&p.tilt),
                    false => b.tilt[a..z].fill(0.0),
                }
            }
            if p.dots.len() == p.rect.len() || !b.dots.is_empty() {
                b.dots.resize(n, 0);
                match p.dots.len() == z - a {
                    true => b.dots[a..z].copy_from_slice(&p.dots),
                    false => b.dots[a..z].fill(0),
                }
            }
            if p.turn.len() == p.rect.len() || !b.turn.is_empty() {
                b.turn.resize(n, [0.0; 2]);
                match p.turn.len() == z - a {
                    true => b.turn[a..z].copy_from_slice(&p.turn),
                    false => b.turn[a..z].fill([0.0; 2]),
                }
            }
            if p.at.len() == p.rect.len() || !b.at.is_empty() {
                b.at.resize(n, Vec::new());
                match p.at.len() == z - a {
                    true => b.at[a..z].clone_from_slice(&p.at),
                    false => b.at[a..z].fill(Vec::new()),
                }
            }
            // The step into its first frame is still the old one: it has none of its own.
            let put = |to: &mut Vec<f32>, from: &Vec<f32>| {
                to[a + skip..z].copy_from_slice(&from[skip..]);
            };
            for (c, d) in b.cells.iter_mut().zip(&p.cells) {
                put(&mut c.x, &d.x);
                put(&mut c.y, &d.y);
                put(&mut c.q, &d.q);
            }
            put(&mut b.rot, &p.rot);
            put(&mut b.scale, &p.scale);
            put(&mut b.stretch, &p.stretch);
            put(&mut b.shear, &p.shear);
            put(&mut b.q, &p.q);
        }
        if only.is_none() {
            // Parts the new piece no longer has aren't there in it.
            for b in r.bodies.iter_mut() {
                if piece.bodies.iter().all(|p| p.id != b.id) {
                    b.rect[a..z].fill([0.0; 4]);
                    b.q[a..z].fill(0.0);
                    for c in &mut b.cells {
                        c.q[a..z].fill(0.0);
                    }
                }
            }
        }
        if only.is_none() || !r.seen_at(a) {
            for (to, from) in [
                (&mut r.cam.x, &piece.cam.x),
                (&mut r.cam.y, &piece.cam.y),
                (&mut r.cam.q, &piece.cam.q),
            ] {
                to[a..z].copy_from_slice(from);
            }
            if r.depth.len() == n && piece.depth.len() == piece.len() {
                r.depth[a..z].copy_from_slice(&piece.depth);
            } else if r.depth.len() != n {
                r.depth.clear();
            }
        } else {
            for q in &mut r.cam.q[a..z] {
                *q = q.max(0.0);
            }
        }
        r
    }

    /// This and, straight after it, `next`; only when both followed the same parts.
    pub fn joined(&self, next: &Raw) -> Option<Raw> {
        let same =
            next.first == self.first + self.len()
                && self.depth.is_empty() == next.depth.is_empty()
                && self.bodies.len() == next.bodies.len()
                && self.bodies.iter().zip(&next.bodies).all(|(a, b)| {
                    a.id == b.id && a.kind == b.kind && a.cells.len() == b.cells.len()
                });
        if !same {
            return None;
        }
        let mut r = self.clone();
        let add = |t: &mut Track, n: &Track| {
            t.x.extend(&n.x);
            t.y.extend(&n.y);
            t.q.extend(&n.q);
        };
        add(&mut r.cam, &next.cam);
        r.depth.extend(&next.depth);
        for (a, b) in r.bodies.iter_mut().zip(&next.bodies) {
            for (x, y) in a.cells.iter_mut().zip(&b.cells) {
                add(x, y);
            }
            a.rot.extend(&b.rot);
            a.scale.extend(&b.scale);
            a.stretch.extend(&b.stretch);
            a.shear.extend(&b.shear);
            a.q.extend(&b.q);
            if !a.tilt.is_empty() || !b.tilt.is_empty() {
                a.tilt.resize(a.rect.len(), 0.0);
                let mut t = b.tilt.clone();
                t.resize(b.rect.len(), 0.0);
                a.tilt.extend(t);
            }
            if !a.dots.is_empty() || !b.dots.is_empty() {
                a.dots.resize(a.rect.len(), 0);
                let mut t = b.dots.clone();
                t.resize(b.rect.len(), 0);
                a.dots.extend(t);
            }
            if !a.turn.is_empty() || !b.turn.is_empty() {
                a.turn.resize(a.rect.len(), [0.0; 2]);
                let mut t = b.turn.clone();
                t.resize(b.rect.len(), [0.0; 2]);
                a.turn.extend(t);
            }
            if !a.at.is_empty() || !b.at.is_empty() {
                a.at.resize(a.rect.len(), Vec::new());
                let mut t = b.at.clone();
                t.resize(b.rect.len(), Vec::new());
                a.at.extend(t);
            }
            a.rect.extend(&b.rect);
        }
        Some(r)
    }

    pub fn len(&self) -> usize {
        self.cam.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cam.is_empty()
    }
}

/// Which parts drive one axis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Driver {
    /// Numbers of the parts; empty = automatic.
    #[serde(default)]
    pub parts: Vec<u32>,
    /// Whichever of them moves most at the moment, instead of all together.
    #[serde(default)]
    pub strongest: bool,
}

/// Where the stroke's position comes from when base and tip are there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Depth {
    /// Exactly where the part is between them.
    Exact,
    /// The same, made to fit where it would leave the range or hardly use it.
    #[default]
    Fit,
    /// Only how it moves.
    Movement,
}

/// How a script is made from what was followed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gen {
    pub depth: Depth,
    /// How far a part reaches beyond its middle towards the base, in halves of its box.
    pub pad: f32,
    /// How much a small movement counts; 1 = as it is.
    pub sense: f32,
    /// How much each part counts for the stroke; 1 unless said.
    pub weights: Vec<(u32, f32)>,
    /// Roll is how the line from base to tip leans, and sway keeps the base in place.
    pub lean: bool,
    /// How far sway goes along; 1 = the base stays where it is.
    pub along: f32,
    /// Twist and pitch are how the parts are turned in space, as their dots say; surge goes along.
    pub solid: bool,
    /// Towards the camera is away from it.
    pub other: bool,
    /// What is at the tip counts most.
    pub tip: bool,
    /// The stroke's highest and lowest moment, as the person says: when (ms) and what it is there.
    pub top: Option<(f64, f32)>,
    pub bottom: Option<(f64, f32)>,
    /// How far strokes are brought to the same reach, 0–1.
    pub even: f32,
    /// How much of the shape between the turns is kept, 0–1.
    pub detail: f32,
    /// How far roll and pitch are straightened towards the base: 1 = straight at the bottom of the stroke.
    pub settle: f32,
    /// The stroke's range comes from what touches the shaft, 0–1; how far the other parts add to the
    /// leading one's; how much that takes their own movement; and how far the mouth is preferred.
    pub touch: f32,
    pub reach: f32,
    pub moving: f32,
    pub mouth: f32,
}

impl Default for Gen {
    fn default() -> Self {
        Gen {
            depth: Depth::Fit,
            pad: 0.0,
            sense: 1.0,
            weights: Vec::new(),
            lean: true,
            along: 1.0,
            solid: true,
            other: false,
            tip: true,
            top: None,
            bottom: None,
            even: 0.0,
            detail: 0.0,
            settle: 0.8,
            touch: 1.0,
            reach: 1.0,
            moving: 0.7,
            mouth: 0.6,
        }
    }
}

impl Gen {
    fn weight(&self, id: u32) -> f32 {
        self.weights
            .iter()
            .find(|w| w.0 == id)
            .map_or(1.0, |w| w.1.clamp(0.0, 4.0))
    }

    pub fn sanitised(self) -> Gen {
        let num = |v: f32, a: f32, b: f32, d: f32| if v.is_finite() { v.clamp(a, b) } else { d };
        Gen {
            pad: num(self.pad, 0.0, 3.0, 0.0),
            sense: num(self.sense, 0.2, 4.0, 1.0),
            along: num(self.along, 0.0, 3.0, 1.0),
            even: num(self.even, 0.0, 1.0, 0.0),
            detail: num(self.detail, 0.0, 1.0, 0.0),
            settle: num(self.settle, 0.0, 1.0, 0.8),
            touch: num(self.touch, 0.0, 1.0, 1.0),
            reach: num(self.reach, 0.0, 2.0, 1.0),
            moving: num(self.moving, 0.0, 1.0, 0.7),
            mouth: num(self.mouth, 0.0, 1.0, 0.6),
            top: self.top.filter(|t| t.0.is_finite() && t.1.is_finite()),
            bottom: self.bottom.filter(|t| t.0.is_finite() && t.1.is_finite()),
            weights: self
                .weights
                .into_iter()
                .filter(|w| w.1.is_finite())
                .collect(),
            ..self
        }
    }
}

/// Per axis, TRACK_AXES order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Drivers {
    #[serde(default)]
    pub axes: [Driver; 6],
    #[serde(default)]
    pub gen: Gen,
}

impl Drivers {
    /// The shaft was chosen for an axis.
    fn shaft(&self, k: usize) -> bool {
        self.axes[k].parts.iter().any(|p| *p == BASE || *p == TIP)
    }

    /// Other parts were chosen for it.
    fn others(&self, k: usize) -> bool {
        self.axes[k].parts.iter().any(|p| *p != BASE && *p != TIP)
    }

    /// The bodies that drive axis `k`. Automatic: everything for stroke, surge and sway; hands
    /// for twist and the head for roll and pitch, where there are any.
    fn bodies<'a>(&self, raw: &'a Raw, k: usize) -> Vec<&'a Body> {
        let mut all: Vec<&Body> = raw.bodies.iter().filter(|b| b.kind.drives()).collect();
        // The shaft itself: for the stroke how it moves, or when nothing else was followed.
        let shaft = raw
            .bodies
            .iter()
            .find(|b| b.kind == Kind::Base && !b.cells.is_empty());
        if all.is_empty() {
            all.extend(shaft);
        }
        if k == 0 && self.shaft(0) {
            let mut v: Vec<&Body> = all
                .iter()
                .copied()
                .filter(|b| self.axes[0].parts.contains(&b.id) && b.kind.drives())
                .collect();
            v.extend(shaft);
            if !v.is_empty() {
                return v;
            }
        }
        let d = &self.axes[k];
        let chosen: Vec<&Body> = if d.parts.is_empty() {
            let like = |kinds: &[Kind]| -> Vec<&Body> {
                all.iter()
                    .copied()
                    .filter(|b| kinds.contains(&b.kind))
                    .collect()
            };
            match k {
                3 => like(&[Kind::Left, Kind::Right]),
                4 | 5 => like(&[Kind::Head]),
                _ => Vec::new(),
            }
        } else {
            all.iter()
                .copied()
                .filter(|b| d.parts.contains(&b.id))
                .collect()
        };
        // A part that isn't in this section: better everything than nothing.
        if chosen.is_empty() {
            all
        } else {
            chosen
        }
    }
}

/// Order of the signals below: the SR6's six axes.
pub const TRACK_AXES: [Axis; 6] = [
    Axis::Stroke,
    Axis::Surge,
    Axis::Sway,
    Axis::Twist,
    Axis::Roll,
    Axis::Pitch,
];

#[derive(Debug, Clone)]
pub struct Signals {
    /// Smoothed, drift removed, native units (pixels, radians, log scale…).
    pub v: [Vec<f32>; 6],
    pub confidence: [f32; 6],
    pub period: Option<f32>,
    pub rest: bool,
    pub quality: f32,
    /// Where between base (0) and tip (100) it is, when those were placed.
    pub place: Option<Vec<f32>>,
    /// How far it leans to the right, degrees, and how far sway goes along with that (none: sway
    /// has its own source).
    pub lean: Option<(Vec<f32>, Option<f32>)>,
    /// The same for pitch and surge.
    pub nod: Option<(Vec<f32>, Option<f32>)>,
    /// Which way up the stroke is is known from base and tip.
    pub way: bool,
    /// Between where the stroke is to go at every moment, 0–100: what touches the shaft.
    pub span: Option<Vec<(f32, f32)>>,
    /// The shaft drives an axis, and other parts as well.
    pub by: [bool; 6],
    pub with: [bool; 6],
}

/// Smallest movement worth scripting, per axis: pixels, log scale, pixels, shear, radians, stretch.
const FLOOR: [f32; 6] = [0.35, 0.006, 0.5, 0.008, 0.012, 0.008];

fn cumulate(v: impl Iterator<Item = f32>) -> Vec<f32> {
    let mut s = 0.0;
    v.map(|x| {
        s += x;
        s
    })
    .collect()
}

/// The stroke in the boxes' motion: all of them together, their direction judged by speed.
/// (Measured against hand-made scripts, this beats each box alone and judging by position.)
struct Stroke {
    g: Blended,
    v: Vec<f32>,
    period: Option<f32>,
    beat: f32,
}

fn stroke_of(bodies: &[&Body], cam: &Track, fps: f32, gen: &Gen) -> Stroke {
    let second = bodies.first().map_or(0, |b| b.cells.len());
    let parts: Vec<Track> = bodies
        .iter()
        .flat_map(|b| {
            let k = gen.weight(b.id);
            b.cells.iter().map(move |c| {
                let mut t = without(c, cam, fps);
                if k != 1.0 {
                    t.x.iter_mut().chain(&mut t.y).for_each(|v| *v *= k);
                }
                t
            })
        })
        .collect();
    let first = blend(&parts, second, fps, (fps * 2.5) as usize, true);
    let p = period(&first.stroke, (fps * 0.2) as usize, (fps * 3.5) as usize).map(|p| p.0);
    let w = p.map_or((fps * 2.5) as usize, |p| {
        ((p * 3.0) as usize).clamp((fps * 1.2) as usize, (fps * 5.0) as usize)
    });
    let g = blend(&parts, second, fps, w, true);
    let v = adaptive_smooth(&g.stroke, fps, p);
    let beat = rhythm(&v, fps);
    Stroke {
        g,
        v,
        period: p,
        beat,
    }
}

/// How much each of several signals counts at each moment when the strongest leads.
fn lead(vs: &[&[f32]], fps: f32) -> Vec<Vec<f32>> {
    let n = vs.first().map_or(0, |v| v.len());
    let e: Vec<Vec<f32>> = vs
        .iter()
        .map(|v| {
            wide(&v.iter().map(|x| x * x).collect::<Vec<_>>(), fps * 0.6)
                .into_iter()
                // To the 6th power of the size: a clear winner takes it all.
                .map(|x| x.max(0.0).powi(3))
                .collect()
        })
        .collect();
    let sum: Vec<f32> = (0..n)
        .map(|i| e.iter().map(|x| x[i]).sum::<f32>() + 1e-12)
        .collect();
    e.into_iter()
        .map(|x| x.iter().zip(&sum).map(|(a, b)| a / b).collect())
        .collect()
}

fn strongest(bodies: &[&Body], cam: &Track, fps: f32, gen: &Gen) -> Stroke {
    let mut each: Vec<Stroke> = bodies
        .iter()
        .map(|b| stroke_of(&[b], cam, fps, gen))
        .collect();
    let w = lead(
        &each.iter().map(|s| s.v.as_slice()).collect::<Vec<_>>(),
        fps,
    );
    let n = each[0].v.len();
    let mix = |of: &dyn Fn(&Stroke) -> &Vec<f32>| -> Vec<f32> {
        (0..n)
            .map(|i| each.iter().zip(&w).map(|(s, w)| of(s)[i] * w[i]).sum())
            .collect()
    };
    let (v, stroke, side) = (mix(&|s| &s.v), mix(&|s| &s.g.stroke), mix(&|s| &s.g.side));
    let share: Vec<f32> = w
        .iter()
        .map(|w| w.iter().sum::<f32>() / n.max(1) as f32)
        .collect();
    let mean = |of: &dyn Fn(&Stroke) -> f32| -> f32 {
        each.iter().zip(&share).map(|(s, k)| of(s) * k).sum()
    };
    let (pure, beat) = (mean(&|s| s.g.pure), rhythm(&v, fps));
    let top = (0..each.len())
        .max_by(|a, b| share[*a].total_cmp(&share[*b]))
        .unwrap_or(0);
    let top = each.swap_remove(top);
    Stroke {
        g: Blended {
            stroke,
            side,
            pure,
            ..top.g
        },
        v,
        period: top.period,
        beat,
    }
}

/// Which way round a movement is at every moment: 1 as it is, -1 turned over, judged by where the
/// part is along the shaft over some two seconds; where that can't be told, as before.
fn ways(v: &[f32], along: &[f32], fps: f32) -> Vec<f32> {
    let n = v.len();
    let quick = |v: &[f32]| -> Vec<f32> {
        let s = gaussian(v, fps * 0.7);
        v.iter().zip(s).map(|(a, b)| a - b).collect()
    };
    let (a, b) = (quick(v), quick(along));
    let sum = |f: &dyn Fn(usize) -> f32| gaussian(&(0..n).map(f).collect::<Vec<_>>(), fps * 0.7);
    let (ab, aa, bb) = (
        sum(&|i| a[i] * b[i]),
        sum(&|i| a[i] * a[i]),
        sum(&|i| b[i] * b[i]),
    );
    let like: Vec<f32> = (0..n)
        .map(|i| {
            // Moves less than a hundredth of the shaft: nothing to tell it by.
            if bb[i] < 1e-4 {
                return 0.0;
            }
            ab[i] / (aa[i] * bb[i]).sqrt().max(1e-9)
        })
        .collect();
    let sure = |x: f32| x.abs() > 0.2;
    let mut now = like
        .iter()
        .copied()
        .find(|x| sure(*x))
        .map_or(1.0, f32::signum);
    let way: Vec<f32> = like
        .iter()
        .map(|x| {
            if sure(*x) {
                now = x.signum();
            }
            now
        })
        .collect();
    gaussian(&way, fps * 0.12)
}

/// Where the driving parts are between the base (0) and the tip (1), frame by frame.
fn place(
    raw: &Raw,
    bodies: &[&Body],
    lead_by: bool,
    fps: f32,
    gen: &Gen,
    near: Option<&BTreeMap<u32, Vec<f32>>>,
) -> Option<Vec<f32>> {
    let n = raw.len();
    let find = |id: u32| raw.bodies.iter().find(|b| b.id == id && b.rect.len() == n);
    let (base, tip) = (find(BASE)?, find(TIP)?);
    if !base.rect.iter().any(|r| r[2] > 0.0) || !tip.rect.iter().any(|r| r[2] > 0.0) {
        return None;
    }
    let sigma = fps * 0.8;
    // While it's out of the picture: where it last was.
    let there = |b: &Body| -> Vec<[f32; 4]> {
        let mut last = b
            .rect
            .iter()
            .copied()
            .find(|r| r[2] > 0.0)
            .unwrap_or_default();
        b.rect
            .iter()
            .map(|r| {
                if r[2] > 0.0 {
                    last = *r;
                }
                last
            })
            .collect()
    };
    let mid = |b: &[[f32; 4]], i: usize| (b[i][0] + b[i][2] / 2.0, b[i][1] + b[i][3] / 2.0);
    let calm = |f: &dyn Fn(usize) -> f32| gaussian(&(0..n).map(f).collect::<Vec<_>>(), fps * 0.25);
    let (base_at, tip_at) = (there(base), there(tip));
    let (bx, by) = (calm(&|i| mid(&base_at, i).0), calm(&|i| mid(&base_at, i).1));
    let (tx, ty) = (calm(&|i| mid(&tip_at, i).0), calm(&|i| mid(&tip_at, i).1));
    let along: Vec<(f32, f32, f32)> = (0..n)
        .map(|i| {
            let (x, y) = (tx[i] - bx[i], ty[i] - by[i]);
            let l = x.hypot(y).max(6.0);
            (x / l, y / l, l)
        })
        .collect();
    let floor = base.cells.first().map(|c| without(c, &raw.cam, fps));
    let each: Vec<Vec<f32>> = bodies
        .iter()
        .filter(|b| b.rect.len() == n)
        .map(|b| {
            // How each bit of the part moved along the line, against the base.
            let moved: Vec<Vec<f32>> = b
                .cells
                .iter()
                .map(|c| {
                    let c = without(c, &raw.cam, fps);
                    let c = floor.as_ref().map_or(c.clone(), |f| without(&c, f, fps));
                    let sum = cumulate((0..n).map(|i| {
                        let (ux, uy, l) = along[i];
                        (c.x[i] * ux + c.y[i] * uy) / l * (c.q[i] * 4.0).min(1.0)
                    }));
                    let slow = gaussian(&sum, sigma);
                    sum.iter().zip(slow).map(|(a, b)| a - b).collect()
                })
                .collect();
            let w: Vec<Vec<f32>> = moved
                .iter()
                .map(|m| wide(&m.iter().map(|x| x * x).collect::<Vec<_>>(), fps * 1.5))
                .collect();
            let quick: Vec<f32> = (0..n)
                .map(|i| {
                    let t: f32 = w.iter().map(|w| w[i].max(0.0)).sum::<f32>() + 1e-9;
                    moved
                        .iter()
                        .zip(&w)
                        .map(|(m, w)| m[i] * w[i].max(0.0))
                        .sum::<f32>()
                        / t
                })
                .collect();
            // Where the box itself is says how deep on the whole; its parts say the strokes.
            let spots = there(b);
            let at: Vec<f32> = (0..n)
                .map(|i| {
                    let (x, y) = mid(&spots, i);
                    let (ux, uy, l) = along[i];
                    // The part touches with its near edge, not with its middle.
                    let r = gen.pad * (ux.abs() * spots[i][2] + uy.abs() * spots[i][3]) / 2.0;
                    let (x, y) = (x - ux * r, y - uy * r);
                    ((x - bx[i]) * ux + (y - by[i]) * uy) / l
                })
                .collect();
            gaussian(&at, sigma)
                .iter()
                .zip(quick)
                .map(|(a, q)| a + q)
                .collect()
        })
        .collect();
    let first = each.first()?;
    if each.len() == 1 {
        return Some(first.clone());
    }
    let quick: Vec<Vec<f32>> = each
        .iter()
        .map(|v| {
            let s = gaussian(v, sigma);
            v.iter().zip(s).map(|(a, b)| a - b).collect()
        })
        .collect();
    let w = if lead_by {
        lead(&quick.iter().map(Vec::as_slice).collect::<Vec<_>>(), fps)
    } else {
        vec![vec![1.0 / each.len() as f32; n]; each.len()]
    };
    // A part that isn't in the picture doesn't count.
    let here: Vec<Vec<f32>> = bodies
        .iter()
        .filter(|b| b.rect.len() == n)
        .map(|b| {
            let v: Vec<f32> = b
                .rect
                .iter()
                .map(|r| f32::from(u8::from(r[2] > 0.0)))
                .collect();
            wide(&v, fps * 0.2)
        })
        .collect();
    let heavy: Vec<f32> = bodies
        .iter()
        .filter(|b| b.rect.len() == n)
        .map(|b| gen.weight(b.id))
        .collect();
    let by_tip: Vec<Option<&Vec<f32>>> = bodies
        .iter()
        .filter(|b| b.rect.len() == n)
        .map(|b| near.and_then(|m| m.get(&b.id)))
        .collect();
    let w: Vec<Vec<f32>> = (0..each.len())
        .map(|k| {
            (0..n)
                .map(|i| {
                    let tip = |k: usize| by_tip[k].map_or(1.0, |v| v[i]);
                    let of = |k: usize| {
                        (w[k][i] + 1e-4) * (here[k][i] + 1e-4) * (heavy[k] + 1e-4) * tip(k)
                    };
                    of(k) / (0..each.len()).map(of).sum::<f32>()
                })
                .collect()
        })
        .collect();
    Some(
        (0..n)
            .map(|i| each.iter().zip(&w).map(|(v, w)| v[i] * w[i]).sum())
            .collect(),
    )
}

/// A part on the shaft, frame by frame: from where to where it touches (0 = base, 1 = tip), how much
/// it moves along it, and whether it is on it at all.
struct OnShaft {
    lo: Vec<f32>,
    hi: Vec<f32>,
    moves: Vec<f32>,
    on: Vec<f32>,
}

fn along_shaft(base: &Body, tip: &Body, b: &Body, fps: f32) -> OnShaft {
    let n = b.rect.len();
    let mid = |q: &[f32; 4]| (q[0] + q[2] / 2.0, q[1] + q[3] / 2.0);
    let (mut c, mut half, mut on) = (vec![0.5; n], vec![0.0; n], vec![0.0; n]);
    let mut last = (0.5, 0.0);
    for i in 0..n {
        let (t, f, r) = (tip.rect[i], base.rect[i], b.rect[i]);
        if t[2] > 0.0 && f[2] > 0.0 && r[2] > 0.0 {
            let (p, q, m) = (mid(&f), mid(&t), mid(&r));
            let (x, y) = (q.0 - p.0, q.1 - p.1);
            let l = x.hypot(y).max(6.0);
            let u = (x / l, y / l);
            let d = (m.0 - p.0, m.1 - p.1);
            // Its size along the shaft; a hand or mouth touches with about half of its box.
            let size = (u.0.abs() * r[2] + u.1.abs() * r[3]) / l;
            last = ((d.0 * u.0 + d.1 * u.1) / l, 0.25 * size);
            let across = (d.0 * u.1 - d.1 * u.0).abs() / l;
            let wide = (u.1.abs() * r[2] + u.0.abs() * r[3]) / l / 2.0;
            let off = (last.0 - last.1 * 2.0 - 1.0)
                .max(-last.0 - last.1 * 2.0)
                .max(0.0);
            on[i] = f32::from(u8::from(across < wide + 0.25 && off < 0.15));
        }
        (c[i], half[i]) = last;
    }
    let c = gaussian(&c, fps * 0.04);
    let slow = gaussian(&c, fps * 0.9);
    let moves = gaussian(
        &c.iter()
            .zip(&slow)
            .map(|(a, b)| (a - b) * (a - b))
            .collect::<Vec<_>>(),
        fps * 0.8,
    )
    .iter()
    .map(|v| v.max(0.0).sqrt())
    .collect();
    let w = (fps * 1.0) as usize;
    let edge = |top: bool| -> Vec<f32> {
        let v: Vec<f32> = (0..n)
            .map(|i| {
                let (a, z) = (i.saturating_sub(w), (i + w + 1).min(n));
                (a..z)
                    .map(|j| if top { c[j] + half[j] } else { c[j] - half[j] })
                    .fold(
                        if top { f32::MIN } else { f32::MAX },
                        if top { f32::max } else { f32::min },
                    )
            })
            .collect();
        gaussian(&v, fps * 0.6)
    };
    OnShaft {
        lo: edge(false),
        hi: edge(true),
        moves,
        on: gaussian(&on, fps * 0.6),
    }
}

/// Between where the stroke goes at every moment: as far as the leading part reaches, and as much
/// further as the others do for how much they move.
fn touched(
    raw: &Raw,
    fps: f32,
    who: &[u32],
    lead: Option<&BTreeMap<u32, Vec<f32>>>,
    gen: &Gen,
) -> Option<Vec<(f32, f32)>> {
    let n = raw.len();
    let find = |k: Kind| raw.bodies.iter().find(|b| b.kind == k && b.rect.len() == n);
    let (base, tip) = (find(Kind::Base)?, find(Kind::Tip)?);
    let all: Vec<(u32, OnShaft)> = raw
        .bodies
        .iter()
        .filter(|b| b.kind.drives() && b.rect.len() == n && who.contains(&b.id))
        .map(|b| (b.id, along_shaft(base, tip, b, fps)))
        .collect();
    if all.is_empty() {
        return None;
    }
    let mut out: Vec<Option<(f32, f32)>> = Vec::with_capacity(n);
    for i in 0..n {
        let score = |k: usize| {
            let (id, p) = &all[k];
            let near = lead.and_then(|m| m.get(id)).map_or(1.0, |v| v[i]);
            near * p.on[i] * (p.moves[i] + 0.002)
        };
        let Some(first) = (0..all.len())
            .filter(|k| all[*k].1.on[i] > 0.3)
            .max_by(|a, b| score(*a).total_cmp(&score(*b)))
        else {
            out.push(None);
            continue;
        };
        // Every part that could lead has its say, so it changes over smoothly.
        let top = score(first).max(1e-9);
        let (mut lo, mut hi, mut sum, mut pace) = (0.0, 0.0, 0.0, 0.0);
        for (k, (_, p)) in all.iter().enumerate() {
            let w = (score(k) / top).powi(6);
            lo += w * p.lo[i];
            hi += w * p.hi[i];
            pace += w * p.moves[i];
            sum += w;
        }
        let (mut lo, mut hi, pace) = (lo / sum, hi / sum, pace / sum);
        for (_, p) in &all {
            let share = (p.moves[i] / pace.max(0.01)).min(1.0);
            // Moving 0: just by being there; 1: only as much as it moves.
            let w = gen.reach * p.on[i] * (1.0 - gen.moving + gen.moving * share * share.sqrt());
            lo -= w.min(1.5) * (lo - p.lo[i]).max(0.0);
            hi += w.min(1.5) * (p.hi[i] - hi).max(0.0);
        }
        let (a, b) = (lo.clamp(0.0, 0.95), hi.clamp(0.05, 1.0));
        out.push(Some((a.min(b - 0.05).max(0.0) * 100.0, b * 100.0)));
    }
    let first = out.iter().flatten().next().copied()?;
    let mut last = first;
    let v: Vec<(f32, f32)> = out
        .into_iter()
        .map(|s| {
            last = s.unwrap_or(last);
            last
        })
        .collect();
    let a = gaussian(&v.iter().map(|s| s.0).collect::<Vec<_>>(), fps * 0.5);
    let b = gaussian(&v.iter().map(|s| s.1).collect::<Vec<_>>(), fps * 0.5);
    Some(a.into_iter().zip(b).collect())
}

/// Strokes brought into that range, moment by moment; ones shorter than their neighbours stay so.
fn into_span(v: &[f32], span: &[(f32, f32)], fps: f32, k: f32) -> Vec<f32> {
    let n = v.len();
    let half = (fps * 1.5) as usize;
    let edge = |top: bool| -> Vec<f32> {
        let e: Vec<f32> = (0..n)
            .map(|i| {
                let w = &v[i.saturating_sub(half)..(i + half + 1).min(n)];
                w.iter()
                    .copied()
                    .fold(w[0], if top { f32::max } else { f32::min })
            })
            .collect();
        gaussian(&e, fps * 0.6)
    };
    let (lo, hi) = (edge(false), edge(true));
    (0..n)
        .map(|i| {
            let (a, b) = span[i];
            let own = hi[i] - lo[i];
            let t = (v[i] - lo[i]) / own.max(1.0);
            // Hardly any movement isn't blown up, it stays in the middle of the range.
            let real = ((own - 2.0) / 8.0).clamp(0.0, 1.0);
            let to = (a + b) / 2.0 + (a + t * (b - a) - (a + b) / 2.0) * real;
            (v[i] + (to - v[i]) * k).clamp(0.0, 100.0)
        })
        .collect()
}

/// How much each driving part has to do with the tip at each moment, 0–1; the nearest counts in
/// full. None where that isn't known or makes no difference.
fn at_tip(raw: &Raw, fps: f32, mouth: f32) -> Option<BTreeMap<u32, Vec<f32>>> {
    let n = raw.len();
    let find = |k: Kind| raw.bodies.iter().find(|b| b.kind == k && b.rect.len() == n);
    let (base, tip) = (find(Kind::Base)?, find(Kind::Tip)?);
    let who: Vec<&Body> = raw
        .bodies
        .iter()
        .filter(|b| b.kind.drives() && b.rect.len() == n)
        .collect();
    if who.len() < 2 {
        return None;
    }
    let mid = |q: &[f32; 4]| (q[0] + q[2] / 2.0, q[1] + q[3] / 2.0);
    let mut near: Vec<Vec<f32>> = who
        .iter()
        .map(|b| {
            let mut last = 1.0;
            let v: Vec<f32> = (0..n)
                .map(|i| {
                    let (t, f, r) = (tip.rect[i], base.rect[i], b.rect[i]);
                    if t[2] > 0.0 && f[2] > 0.0 {
                        let (p, q) = (mid(&t), mid(&f));
                        let l = (p.0 - q.0).hypot(p.1 - q.1).max(t[2].max(t[3]));
                        last = if r[2] > 0.0 {
                            // From the tip to the box; inside it is at the tip.
                            let dx = (r[0] - p.0).max(p.0 - r[0] - r[2]).max(0.0);
                            let dy = (r[1] - p.1).max(p.1 - r[1] - r[3]).max(0.0);
                            (-(dx.hypot(dy) / (0.4 * l)).powi(2)).exp()
                        } else {
                            0.0
                        };
                    }
                    last
                })
                .collect();
            // Over about a stroke: who is at it, not who happens to be there this very moment.
            gaussian(&v, fps * 0.5)
        })
        .collect();
    // The mouth comes first, as long as it does something; whoever hardly moves doesn't lead.
    let there: Vec<OnShaft> = who.iter().map(|b| along_shaft(base, tip, b, fps)).collect();
    let busy: Vec<&Vec<f32>> = there.iter().map(|s| &s.moves).collect();
    for i in 0..n {
        let most = busy.iter().map(|v| v[i]).fold(0.0, f32::max);
        for (k, v) in near.iter_mut().enumerate() {
            if most > 0.01 {
                v[i] *= 0.2 + 0.8 * (busy[k][i] / most / 0.4).min(1.0);
            }
            // Beside the shaft, however near the tip, it has nothing to do with it.
            v[i] *= 0.08 + 0.92 * there[k].on[i];
            if who[k].kind == Kind::Head {
                v[i] *= 1.0 + mouth;
            }
        }
        let top = near.iter().map(|v| v[i]).fold(0.0, f32::max);
        for v in &mut near {
            // Nobody near: all alike.
            v[i] = if top > 0.02 {
                (v[i] / top).powi(2).max(0.06)
            } else {
                1.0
            };
        }
    }
    Some(who.iter().map(|b| b.id).zip(near).collect())
}

pub fn signals(raw: &Raw, fps: f32, drivers: &Drivers) -> Signals {
    let near = if drivers.gen.tip {
        at_tip(raw, fps, drivers.gen.mouth)
    } else {
        None
    };
    let Some(near) = near else {
        return signals_of(raw, fps, drivers, None);
    };
    let mut r = raw.clone();
    for b in &mut r.bodies {
        let Some(w) = near.get(&b.id) else { continue };
        for (q, w) in b.q.iter_mut().zip(w) {
            *q *= w;
        }
        for c in &mut b.cells {
            for (i, w) in w.iter().enumerate() {
                c.x[i] *= w;
                c.y[i] *= w;
                c.q[i] *= w.max(0.3);
            }
        }
    }
    signals_of(&r, fps, drivers, Some((raw, &near)))
}

fn signals_of(
    raw: &Raw,
    fps: f32,
    drivers: &Drivers,
    tip: Option<(&Raw, &BTreeMap<u32, Vec<f32>>)>,
) -> Signals {
    let n = raw.len();
    let whole = tip.map_or(raw, |t| t.0);
    let pick = |d: fn(Kind) -> bool| -> Vec<&Track> {
        let who = whole.bodies.iter().filter(|b| d(b.kind));
        who.flat_map(|b| &b.cells).collect()
    };
    let mut cells = pick(Kind::drives);
    if cells.is_empty() {
        cells = pick(|k| k == Kind::Base);
    }
    let quality = if n == 0 || cells.is_empty() {
        0.0
    } else {
        // The better half of the parts: some always show nothing useful.
        let mut q: Vec<f32> = cells
            .iter()
            .map(|c| {
                // Only while it is in the picture.
                let here = c.q.iter().filter(|q| **q > 0.0).count().max(n / 8).max(1);
                c.q.iter().sum::<f32>() / here as f32
            })
            .collect();
        q.sort_by(f32::total_cmp);
        let half = &q[q.len() / 2..];
        half.iter().sum::<f32>() / half.len() as f32
    };
    let empty = || Signals {
        v: std::array::from_fn(|_| vec![0.0; n]),
        confidence: [0.0; 6],
        period: None,
        rest: true,
        quality,
        place: None,
        lean: None,
        nod: None,
        way: false,
        span: None,
        by: [false; 6],
        with: [false; 6],
    };
    if n < 12 || cells.is_empty() || cells.iter().any(|c| c.len() != n) {
        return empty();
    }
    let on = drivers.bodies(raw, 0);
    let lead_by = drivers.axes[0].strongest && on.len() > 1;
    let stroke = |b: &[&Body], lead_by: bool| {
        if lead_by {
            strongest(b, &raw.cam, fps, &drivers.gen)
        } else {
            stroke_of(b, &raw.cam, fps, &drivers.gen)
        }
    };
    let Stroke {
        g,
        v: main,
        period: p,
        beat,
    } = stroke(&on, lead_by);
    let window = p.map_or((fps * 3.0) as usize, |p| {
        ((p * 3.0) as usize).clamp((fps * 1.5) as usize, (fps * 6.0) as usize)
    });
    let depth_ok = raw.depth.len() == n && raw.depth.iter().any(|d| *d != 0.0);
    // The rest of the axes come from whichever box moves (B turning right = A turning left).
    let of = |k: usize, pick: fn(&Body) -> &Vec<f32>| -> Vec<f32> {
        let bodies = drivers.bodies(raw, k);
        let at =
            |b: &Body, i: usize| pick(b).get(i).copied().unwrap_or(0.0) * (b.q[i] * 3.0).min(1.0);
        if drivers.axes[k].strongest && bodies.len() > 1 {
            let each: Vec<Vec<f32>> = bodies
                .iter()
                .map(|b| detrend(&cumulate((0..n).map(|i| at(b, i))), window))
                .collect();
            let w = lead(&each.iter().map(Vec::as_slice).collect::<Vec<_>>(), fps);
            return (0..n)
                .map(|i| each.iter().zip(&w).map(|(v, w)| v[i] * w[i]).sum())
                .collect();
        }
        match bodies.as_slice() {
            [a, b] if (a.kind, b.kind) == (Kind::Custom, Kind::Custom) => {
                let same = on.len() == 2 && on[0].id == a.id && on[1].id == b.id && !lead_by;
                let other =
                    (!same).then(|| stroke_of(&bodies, &raw.cam, fps, &drivers.gen).g.share_b);
                let share = other.as_ref().unwrap_or(&g.share_b);
                cumulate((0..n).map(|i| share[i] * at(b, i) - (1.0 - share[i]) * at(a, i)))
            }
            // Named parts turn the same way; the ones that move most count most.
            many => {
                let size: Vec<f32> = many
                    .iter()
                    .map(|b| {
                        pick(b)
                            .iter()
                            .zip(&b.q)
                            .map(|(v, q)| v * v * q)
                            .sum::<f32>()
                            + 1e-9
                    })
                    .collect();
                let all: f32 = size.iter().sum();
                cumulate((0..n).map(|i| {
                    many.iter()
                        .zip(&size)
                        .map(|(b, s)| at(b, i) * s / all)
                        .sum()
                }))
            }
        }
    };
    let side = {
        let bodies = drivers.bodies(raw, 2);
        let lead_too = drivers.axes[2].strongest && bodies.len() > 1;
        if drivers.axes[2] == drivers.axes[0] {
            g.side.clone()
        } else {
            stroke(&bodies, lead_too).g.side
        }
    };
    let series: [Vec<f32>; 6] = [
        main,
        if depth_ok {
            raw.depth.clone()
        } else {
            of(1, |b| &b.scale)
        },
        side,
        of(3, |b| &b.shear),
        of(4, |b| &b.rot),
        of(5, |b| &b.stretch),
    ];
    let mut out = empty();
    out.period = p;
    let mut amps = [0.0f32; 6];
    for (k, s) in series.into_iter().enumerate() {
        let (d, smooth) = if k == 0 {
            (g.stroke.clone(), s)
        } else {
            let d = detrend(&s, window);
            let m = adaptive_smooth(&d, fps, p);
            (d, m)
        };
        let amp = (percentile(&smooth, 0.95) - percentile(&smooth, 0.05)) / 2.0;
        let noise = (d
            .iter()
            .zip(gaussian(&d, 0.8))
            .map(|(a, b)| (a - b) * (a - b))
            .sum::<f32>()
            / n as f32)
            .sqrt();
        let floor = if k == 1 && depth_ok { 0.35 } else { FLOOR[k] };
        let clear = amp / (amp + 2.5 * noise + floor * 0.6);
        // Roll and sway are often slower than the stroke.
        let steady = 0.5 + 0.5 * rhythm(&smooth, fps).max(rhythm_over(&smooth, fps, 12.0, 5.0));
        // Looser evidence for what can only be inferred from a flat picture.
        let trust = match k {
            0 | 4 => 1.0,
            1 if depth_ok => 1.0,
            1 | 2 => 0.9,
            _ => 0.75,
        };
        out.confidence[k] = if k == 0 {
            // How well the stroke matched hand-made scripts went with a steady beat and with
            // everything moving as one; fitted on real footage.
            (0.2 + 0.45 * beat + 0.4 * g.pure).min(0.98) * quality.powf(0.15)
        } else {
            (clear * steady.min(1.0) * trust * quality.powf(0.35)).min(1.0)
        };
        if amp < floor {
            out.confidence[k] *= 0.4;
        }
        amps[k] = amp / floor;
        out.v[k] = smooth;
    }
    for k in 0..6 {
        let bodies = drivers.bodies(raw, k);
        let gone = unseen(&bodies, n);
        if let (true, Some(p)) = (gone.contains(&true), p) {
            bridge(&mut out.v[k], &gone, p, fps);
        }
    }
    out.rest = amps[0] < 1.0 && amps[2] < 1.2;
    // Left to itself, whichever part is busiest on the line: two parts' average is neither.
    let busiest = lead_by || drivers.axes[0].parts.is_empty();
    let gen = &drivers.gen;
    let parts: Vec<&Body> = on
        .iter()
        .filter(|b| b.kind.drives())
        // As they were followed: nearness only says whose place counts.
        .filter_map(|b| whole.bodies.iter().find(|w| w.id == b.id))
        .collect();
    let along = if parts.is_empty() {
        None
    } else {
        place(whole, &parts, busiest, fps, gen, tip.map(|t| t.1))
    };
    if gen.depth != Depth::Exact && gen.touch > 0.0 && !parts.is_empty() {
        let who: Vec<u32> = parts.iter().map(|b| b.id).collect();
        out.span = touched(whole, fps, &who, tip.map(|t| t.1), gen);
    }
    let placed = match gen.depth {
        Depth::Movement => {
            // Base and tip say which way is up; the picture alone only which way it moves.
            if let Some(t) = &along {
                let way = ways(&out.v[0], t, fps);
                for v in [0, 2] {
                    out.v[v].iter_mut().zip(&way).for_each(|(v, w)| *v *= w);
                }
                out.way = true;
            }
            None
        }
        _ => along,
    };
    if let Some(t) = placed {
        let t = adaptive_smooth(&t, fps, p);
        let mut t = t;
        if let Some(p) = p {
            // The strokes only: how deep on the whole is known from before and after.
            let slow = gaussian(&t, fps * 0.8);
            let mut quick: Vec<f32> = t.iter().zip(&slow).map(|(a, b)| a - b).collect();
            bridge(&mut quick, &unseen(&on, n), p, fps);
            t = quick.iter().zip(&slow).map(|(a, b)| a + b).collect();
        }
        if gen.sense != 1.0 {
            let slow = gaussian(&t, fps * 1.2);
            t = t
                .iter()
                .zip(&slow)
                .map(|(a, b)| b + (a - b) * gen.sense)
                .collect();
        }
        if gen.depth == Depth::Fit {
            t = fitted(&t, fps);
        }
        let pos: Vec<f32> = t.iter().map(|x| (x * 100.0).clamp(0.0, 100.0)).collect();
        let span = percentile(&pos, 0.95) - percentile(&pos, 0.05);
        out.rest = span < 3.0;
        out.v[0] = detrend(&t.iter().map(|x| x * 100.0).collect::<Vec<_>>(), window);
        // Its direction is known, so only the beat and the picture are left to doubt.
        out.confidence[0] = (0.45 + 0.5 * rhythm(&out.v[0], fps)).min(0.98) * quality.powf(0.15);
        out.place = Some(pos);
    }
    let shaft = |k: usize, auto: bool| drivers.shaft(k) || auto && drivers.axes[k].parts.is_empty();
    let (roll, sway) = (shaft(4, gen.lean), shaft(2, gen.lean));
    if let Some((deg, sure)) = (roll || sway).then(|| lean(raw, fps)).flatten() {
        (out.by[4], out.by[2]) = (roll, sway);
        if roll {
            out.confidence[4] = sure * 0.95;
            if !drivers.others(4) {
                out.v[4] = detrend(&deg, window);
            }
        }
        if sway {
            out.confidence[2] = sure * 0.9;
        }
        out.lean = Some((deg, sway.then_some(gen.along)));
    }
    if gen.solid {
        if let Some((t, sure)) = twist(raw, fps, &drivers.bodies(raw, 3)) {
            let d = detrend(&t, (fps * 6.0) as usize);
            out.v[3] = adaptive_smooth(&d, fps, p);
            out.confidence[3] = sure * 0.75;
        }
    }
    let (pitch, surge) = (shaft(5, gen.solid), shaft(1, gen.solid && !depth_ok));
    if let Some((deg, sure)) = (pitch || surge).then(|| nod(raw, fps)).flatten() {
        let way = if gen.other { -1.0 } else { 1.0 };
        let deg: Vec<f32> = detrend(&deg, (fps * 8.0) as usize)
            .iter()
            .map(|d| d * way)
            .collect();
        (out.by[5], out.by[1]) = (pitch, surge);
        if pitch {
            out.confidence[5] = sure * 0.7;
            if !drivers.others(5) {
                out.v[5].clone_from(&deg);
            }
        }
        if surge {
            out.confidence[1] = sure * 0.65;
        }
        out.nod = Some((deg, surge.then_some(gen.along)));
    }
    out.with = std::array::from_fn(|k| out.by[k] && drivers.others(k));
    out
}

/// A part's turns in space over time, unknown frames filled from before; and how much is known.
fn turns(b: &Body) -> Option<(Vec<[f32; 2]>, f32)> {
    let known = b.turn.iter().filter(|t| **t != [0.0; 2]).count();
    if known * 2 < b.rect.len() || b.turn.len() != b.rect.len() {
        return None;
    }
    let mut last = *b.turn.iter().find(|t| **t != [0.0; 2])?;
    let v = b
        .turn
        .iter()
        .map(|t| {
            if *t != [0.0; 2] {
                last = *t;
            }
            last
        })
        .collect();
    Some((v, (known as f32 / b.rect.len() as f32).sqrt()))
}

/// Which way the line from base to tip points in every frame, radians, 0 = up.
fn axis_of(raw: &Raw) -> Option<Vec<f32>> {
    let n = raw.len();
    let find = |k: Kind| raw.bodies.iter().find(|b| b.kind == k && b.rect.len() == n);
    let (b, t) = (find(Kind::Base)?, find(Kind::Tip)?);
    let mut last = 0.0;
    Some(
        (0..n)
            .map(|i| {
                let (p, q) = (b.rect[i], t.rect[i]);
                let (x, y) = (
                    q[0] + q[2] / 2.0 - p[0] - p[2] / 2.0,
                    q[1] + q[3] / 2.0 - p[1] - p[3] / 2.0,
                );
                if p[2] > 0.0 && q[2] > 0.0 && x.hypot(y) > q[2] * 0.5 {
                    last = x.atan2(-y);
                }
                last
            })
            .collect(),
    )
}

/// How the parts turn about the shaft, degrees. Those that turn most count most.
fn twist(raw: &Raw, fps: f32, bodies: &[&Body]) -> Option<(Vec<f32>, f32)> {
    let axis = axis_of(raw);
    let mut all: Vec<(Vec<f32>, f32, f32)> = Vec::new();
    // (Measured on real footage: a head's turning is told by its net, 0.69 with the real one; a
    // hand's isn't, and neither is nodding. Those go by movement.)
    for b in bodies.iter().filter(|b| b.kind == Kind::Head) {
        let Some((t, sure)) = turns(b) else { continue };
        let v: Vec<f32> = t
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let lies = b.tilt.get(i).copied().unwrap_or(0.0);
                let d = axis.as_ref().map_or(0.0, |a| a[i] - lies);
                (t[0] * d.cos() + t[1] * d.sin()).to_degrees()
            })
            .collect();
        let v = detrend(&gaussian(&v, fps * 0.06), (fps * 6.0) as usize);
        let size = percentile(&v, 0.95) - percentile(&v, 0.05);
        all.push((v, size, sure));
    }
    let sum: f32 = all.iter().map(|a| a.1 + 1e-3).sum();
    let sure = all.iter().map(|a| a.2).fold(0.0, f32::max);
    (!all.is_empty()).then(|| {
        let v = (0..raw.len())
            .map(|i| all.iter().map(|a| a.0[i] * (a.1 + 1e-3) / sum).sum())
            .collect();
        (v, sure)
    })
}

/// How much of the shaft's shortening is taken for trembling rather than leaning.
const SOFT: f32 = 0.08;

/// How far it leans back, degrees: how much shorter the shaft looks than it is, which can't say
/// whether it is towards the camera or away.
fn nod(raw: &Raw, fps: f32) -> Option<(Vec<f32>, f32)> {
    let n = raw.len();
    let find = |k: Kind| raw.bodies.iter().find(|b| b.kind == k && b.rect.len() == n);
    let (b, t) = (find(Kind::Base)?, find(Kind::Tip)?);
    // A box that is out of the picture is nowhere, not in the corner: between what is known before
    // and after it goes evenly.
    let known: Vec<(usize, f32)> = (0..n)
        .filter(|i| b.rect[*i][2] > 0.0 && t.rect[*i][2] > 0.0)
        .map(|i| {
            let (p, q) = (b.rect[i], t.rect[i]);
            let l = (q[0] + q[2] / 2.0 - p[0] - p[2] / 2.0)
                .hypot(q[1] + q[3] / 2.0 - p[1] - p[3] / 2.0);
            (i, l)
        })
        .collect();
    if known.len() * 2 < n {
        return None;
    }
    let l: Vec<f32> = (0..n)
        .map(|i| {
            let k = known.partition_point(|x| x.0 < i);
            match (k.checked_sub(1).and_then(|j| known.get(j)), known.get(k)) {
                (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (i - a.0) as f32 / (b.0 - a.0) as f32,
                (a, b) => a.or(b).map_or(0.0, |x| x.1),
            }
        })
        .collect();
    let l = gaussian(&l, fps * 0.15);
    let full = percentile(&l, 0.98).max(1.0);
    let v: Vec<f32> = l
        .iter()
        .map(|x| (x / full).clamp(0.2, 1.0))
        // Not the arccosine itself: near its full length a pixel of trembling would be 10 degrees.
        .map(|x| ((2.0 * (1.0 - x) + SOFT).sqrt() - SOFT.sqrt()).to_degrees())
        .collect();
    // Hardly any change: that is the boxes trembling.
    (percentile(&v, 0.9) - percentile(&v, 0.1) > 12.0).then_some((v, 0.5))
}

/// How far the line from base to tip leans to the right in the picture, degrees, and for how much
/// of the time that is known. With his stomach followed it is how it leans from his body, however
/// the camera or he is turned; without, from how it lies most of the time.
fn lean(raw: &Raw, fps: f32) -> Option<(Vec<f32>, f32)> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let n = raw.len();
    let find = |k: Kind| raw.bodies.iter().find(|b| b.kind == k && b.rect.len() == n);
    let (base, tip) = (find(Kind::Base)?, find(Kind::Tip)?);
    let mid = |b: &Body, i: usize| {
        let r = b.rect[i];
        (r[2] > 0.0).then_some((r[0] + r[2] / 2.0, r[1] + r[3] / 2.0))
    };
    // Going on from the frame before, and over what isn't known.
    let series = |a: &Body, b: &Body, least: &dyn Fn(usize) -> f32| -> Option<(Vec<f32>, usize)> {
        let known: Vec<Option<f32>> = (0..n)
            .map(|i| {
                let (p, q) = (mid(a, i)?, mid(b, i)?);
                let (x, y) = (q.0 - p.0, q.1 - p.1);
                (x.hypot(y) >= least(i)).then(|| x.atan2(-y))
            })
            .collect();
        let mut last = known.iter().flatten().next().copied()?;
        let v = known
            .iter()
            .map(|a| {
                if let Some(a) = a {
                    last += (a - last + PI).rem_euclid(2.0 * PI) - PI;
                }
                last
            })
            .collect();
        Some((v, known.iter().flatten().count()))
    };
    let (line, seen) = series(base, tip, &|i| {
        0.5 * tip.rect[i][2].min(tip.rect[i][3]).max(1.0)
    })?;
    if seen * 2 < n {
        return None;
    }
    let mut v = gaussian(&line, fps * 0.08);
    let body = find(Kind::Belly).and_then(|b| series(base, b, &|_| 2.0));
    match body.filter(|b| b.1 * 2 >= n) {
        Some((b, _)) => {
            // His breathing and the boxes' trembling aren't his turning.
            let b = gaussian(&b, fps * 0.8);
            for (v, b) in v.iter_mut().zip(&b) {
                *v -= b;
            }
            // Straight up from him, along him, or seen from the side.
            let mid = (percentile(&v, 0.5) / FRAC_PI_2).round() * FRAC_PI_2;
            v.iter_mut().for_each(|v| *v -= mid);
        }
        None => {
            let slow = gaussian(&v, fps * 8.0);
            let mid = percentile(&slow, 0.5);
            v.iter_mut().for_each(|v| *v -= mid);
        }
    }
    let deg = v.iter().map(|v| v.to_degrees()).collect();
    Some((deg, (seen as f32 / n as f32).sqrt()))
}

/// Degrees the device rolls and pitches each way (an SR6's own measurements, see shared/sr6.ts).
const ROLL: f32 = 22.4;
const PITCH: f32 = 25.0;
/// How far below the point it turns about the sleeve's lower end is, mm: that end is to stay where
/// it is, with the shaft in its middle. Sway and surge are 60 mm from end to end.
const DOWN: f32 = 27.0;

#[derive(Debug, Clone)]
pub struct BuildOptions<'a> {
    pub fps: f64,
    /// Half-range of extra axes, % of travel.
    pub strength: f32,
    /// The video's own stroke script, to line up with.
    pub stroke: Option<&'a Script>,
    pub onsets: &'a [f32],
    pub line_up: bool,
    pub use_audio: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Built {
    /// Points per axis, TRACK_AXES order.
    pub points: [Vec<Action>; 6],
    /// Per axis, over all tracked sections.
    pub confidence: [f32; 6],
    pub lag: Option<Lag>,
}

pub struct Section<'a> {
    pub start_ms: f64,
    pub end_ms: f64,
    /// None: rest, lost or not tracked yet.
    pub raw: Option<&'a Raw>,
    pub signals: Option<&'a Signals>,
    /// Turned over by hand.
    pub flip: bool,
    /// Stretches (ms) the device rests in.
    pub rests: Vec<[f64; 2]>,
    /// How much small movements count (see `Gen`).
    pub sense: f32,
    /// The stroke's highest and lowest moment, how even it is made, and how much of every axis's shape
    /// is kept (see `Gen`).
    pub range: (Option<(f64, f32)>, Option<(f64, f32)>),
    pub even: f32,
    pub detail: f32,
    pub settle: f32,
    pub touch: f32,
}

/// How much of its lean is left at each depth: all of it at the top of the strokes, less and less
/// the lower it gets. Judged by the reach the stroke really has here.
fn settled(depth: &[f32], k: f32) -> Vec<f32> {
    let (lo, hi) = (percentile(depth, 0.04), percentile(depth, 0.96));
    // Hardly any stroke: nothing to tell deep from shallow by.
    if hi - lo < 4.0 {
        return vec![1.0; depth.len()];
    }
    depth
        .iter()
        .map(|p| {
            let t = ((p - lo) / (hi - lo)).clamp(0.0, 1.0);
            // Evenly on the way, without a corner at either end.
            1.0 - k * (1.0 - t * t * (3.0 - 2.0 * t))
        })
        .collect()
}

/// Brings strokes of different length closer to the same reach, judged over some four seconds.
fn evened(v: &[f32], fps: f32, k: f32, to: (f32, f32)) -> Vec<f32> {
    let n = v.len();
    let half = (fps * 2.0) as usize;
    let edge = |top: bool| -> Vec<f32> {
        let e: Vec<f32> = (0..n)
            .map(|i| {
                let w = &v[i.saturating_sub(half)..(i + half + 1).min(n)];
                w.iter()
                    .copied()
                    .fold(w[0], if top { f32::max } else { f32::min })
            })
            .collect();
        gaussian(&e, fps * 0.8)
    };
    let (lo, hi) = (edge(false), edge(true));
    (0..n)
        .map(|i| {
            let span = hi[i] - lo[i];
            // Hardly any movement isn't blown up into strokes.
            let k = k * ((span - 3.0) / 9.0).clamp(0.0, 1.0);
            let even = to.0 + (v[i] - lo[i]) / span.max(1.0) * (to.1 - to.0);
            (v[i] + (even - v[i]) * k).clamp(0.0, 100.0)
        })
        .collect()
}

/// Moved and stretched so that the highest and the lowest moment are what the person says. `at`:
/// the frame and value of each; a little around it the actual turn is looked for.
fn ranged(v: &[f32], fps: f32, top: Option<(f32, f32)>, low: Option<(f32, f32)>) -> Vec<f32> {
    let near = |f: f32, high: bool| -> Option<f32> {
        let i = f.round();
        if i < 0.0 || i as usize >= v.len() {
            return None;
        }
        let (i, r) = (i as usize, (fps * 0.2) as usize);
        let w = &v[i.saturating_sub(r)..(i + r + 1).min(v.len())];
        Some(
            w.iter()
                .copied()
                .fold(v[i], if high { f32::max } else { f32::min }),
        )
    };
    let top = top.and_then(|(f, to)| Some((near(f, true)?, to)));
    let low = low.and_then(|(f, to)| Some((near(f, false)?, to)));
    let (k, d) = match (top, low) {
        (Some(a), Some(b)) if (a.0 - b.0).abs() > 2.0 => {
            let k = (a.1 - b.1) / (a.0 - b.0);
            (k, b.1 - b.0 * k)
        }
        (Some(a), None) | (None, Some(a)) => (1.0, a.1 - a.0),
        _ => return v.to_vec(),
    };
    v.iter().map(|x| (x * k + d).clamp(0.0, 100.0)).collect()
}

/// Between every two turns, the points at which the line bends most, as far as `detail` asks.
fn shaped(pk: &[(f32, f32)], v: &[f32], fps: f32, detail: f32) -> Vec<(f32, f32)> {
    if detail <= 0.0 {
        return pk.to_vec();
    }
    let off = 16.0 * (1.0 - detail).powi(2) + 1.2;
    let gap = (fps * 0.06).max(2.0);
    fn split(
        a: (f32, f32),
        b: (f32, f32),
        v: &[f32],
        off: f32,
        gap: f32,
        out: &mut Vec<(f32, f32)>,
    ) {
        let (i, j) = (
            (a.0 + gap).ceil() as usize,
            (b.0 - gap).floor().max(0.0) as usize,
        );
        let line = |x: f32| a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(1e-3);
        let far = (i..=j.min(v.len().saturating_sub(1)))
            .filter(|_| i <= j)
            .map(|x| (x, (v[x] - line(x as f32)).abs()))
            .max_by(|p, q| p.1.total_cmp(&q.1));
        if let Some((x, _)) = far.filter(|f| f.1 > off) {
            let m = (x as f32, v[x]);
            split(a, m, v, off, gap, out);
            out.push(m);
            split(m, b, v, off, gap, out);
        }
    }
    let mut out = Vec::new();
    for w in pk.windows(2) {
        out.push(w[0]);
        split(w[0], w[1], v, off, gap, &mut out);
    }
    out.extend(pk.last());
    out
}

/// Where the movement would leave the line (the boxes don't overlap with it) or hardly use it, it
/// is moved and stretched to fit, a stretch of some 20 s at a time. Where it fits, nothing changes.
fn fitted(t: &[f32], fps: f32) -> Vec<f32> {
    let (hop, half) = (((fps * 5.0) as usize).max(1), (fps * 10.0) as usize);
    let n = t.len();
    let marks: Vec<(f32, f32)> = (0..n.div_ceil(hop) + 1)
        .map(|k| {
            let c = (k * hop).min(n.saturating_sub(1));
            let v = &t[c.saturating_sub(half)..(c + half).min(n)];
            let (lo, hi) = (percentile(v, 0.04), percentile(v, 0.96));
            let span = (hi - lo).max(0.01);
            // Used like this it would be: kept when inside and not tiny.
            let want = span.clamp(0.45, 0.94);
            let a = lo.clamp(0.03, (0.97 - want).max(0.03));
            (a - lo * (want / span), want / span)
        })
        .collect();
    (0..n)
        .map(|i| {
            let (k, u) = (i / hop, (i % hop) as f32 / hop as f32);
            let (p, q) = (marks[k], marks[(k + 1).min(marks.len() - 1)]);
            let l = |a: f32, b: f32| a + (b - a) * u;
            l(p.0, q.0) + t[i] * l(p.1, q.1)
        })
        .collect()
}

/// Moments when every driving part is covered: where nothing was seen, frame by frame.
fn unseen(bodies: &[&Body], n: usize) -> Vec<bool> {
    (0..n)
        .map(|i| {
            bodies.iter().all(|b| {
                b.rect.get(i).is_some_and(|r| r[2] > 0.0) && b.cells.iter().all(|c| c.q[i] <= 0.0)
            })
        })
        .collect()
}

/// Carries the rhythm through short gaps: what came before goes on, and what comes after is
/// already there, one fading into the other.
fn bridge(v: &mut [f32], gone: &[bool], period: f32, fps: f32) {
    let n = v.len();
    let p = period.round().max(2.0) as usize;
    let mut i = 0;
    while i < n {
        if !gone[i] {
            i += 1;
            continue;
        }
        let a = i;
        while i < n && gone[i] {
            i += 1;
        }
        let b = i;
        let len = b - a;
        if len as f32 > fps * 3.0 || a < p + 2 || b + p + 2 > n {
            continue;
        }
        let src = v.to_vec();
        for k in a..b {
            let t = (k - a + 1) as f32 / (len + 1) as f32;
            // Whole periods back, and ahead, to where it was seen.
            let back = k - ((k - a) / p + 1) * p;
            let on = k + ((b - 1 - k) / p + 1) * p;
            let on = src.get(on).copied().unwrap_or(0.0);
            v[k] = src[back] * (1.0 - t) + on * t;
        }
    }
}

/// How far `v` usually goes around each moment, so quiet stretches get their own range.
fn reach(v: &[f32], fps: f32) -> Vec<f32> {
    let all = percentile(&v.iter().map(|x| x.abs()).collect::<Vec<_>>(), 0.95);
    wide(&v.iter().map(|x| x * x).collect::<Vec<_>>(), fps * 3.0)
        .into_iter()
        // 1.75 × the typical size: about where strokes turn. Never less than a share of the
        // section's own, so a pause stays a pause.
        .map(|m| (m.max(0.0).sqrt() * 1.75).max(all * 0.4))
        .collect()
}

pub fn build(sections: &[Section], o: &BuildOptions) -> Built {
    let fps = o.fps as f32;
    let tracked: Vec<(usize, &Section, &Raw, &Signals)> = sections
        .iter()
        .enumerate()
        .filter_map(|(i, s)| Some((i, s, s.raw?, s.signals?)))
        .filter(|(_, _, _, g)| !g.rest)
        .collect();
    let on: &[f32] = if o.use_audio { o.onsets } else { &[] };
    let start_of = |r: &Raw| r.first as f64 * 1000.0 / o.fps;
    // Which way is up can differ from shot to shot: the script says, once it is known how far
    // off the script is. So: a first lag, every shot's direction at that lag, the lag again.
    let mut upside: Vec<usize> = Vec::new();
    let mut lag: Option<Lag> = None;
    for pass in 0..3 {
        let turned: Vec<Vec<f32>> = tracked
            .iter()
            .map(|(i, _, _, g)| {
                let k = if upside.contains(i) { -1.0 } else { 1.0 };
                g.v[0].iter().map(|x| x * k).collect()
            })
            .collect();
        let pieces: Vec<Piece> = tracked
            .iter()
            .zip(&turned)
            .map(|((_, _, r, g), v)| Piece {
                start_ms: start_of(r),
                stroke: v,
                weight: g.confidence[0].max(0.05),
            })
            .collect();
        lag = o
            .stroke
            .and_then(|s| align::find_lag(s, &pieces, o.fps, on));
        let Some(s) = o.stroke else { break };
        if pass == 2 {
            break;
        }
        // Pass 0 only trusts timing that is sure; otherwise the script is taken as in time.
        let near = lag.filter(|l| l.confidence >= 0.6).map_or(0.0, |l| l.ms);
        upside = tracked
            .iter()
            .filter(|(_, _, r, g)| {
                g.place.is_none()
                    && !g.way
                    && align::upside_down(s, &g.v[0], start_of(r) + near, o.fps)
            })
            .map(|(i, ..)| *i)
            .collect();
    }
    let sure = lag.filter(|l| l.confidence >= 0.4);
    // Points are kept on the script's clock, so the video's timing offset moves both alike.
    let shift = if o.line_up {
        sure.map_or(0.0, |l| l.ms)
    } else {
        0.0
    };
    let sounds = if o.use_audio {
        align::onset_times(o.onsets)
    } else {
        Vec::new()
    };

    let mut out = Built {
        lag,
        ..Built::default()
    };
    // Nobody in the picture: nothing to make of that either.
    let empty = |r: &Raw| -> Vec<[f64; 2]> {
        let who: Vec<&Body> = r.bodies.iter().filter(|b| b.kind.drives()).collect();
        let mut out: Vec<[usize; 2]> = Vec::new();
        if who.is_empty() {
            return Vec::new();
        }
        for i in 0..r.len() {
            if who
                .iter()
                .all(|b| b.rect.get(i).is_some_and(|q| q[2] <= 0.0))
            {
                match out.last_mut() {
                    Some(d) if d[1] == i => d[1] = i + 1,
                    _ => out.push([i, i + 1]),
                }
            }
        }
        out.retain(|d| (d[1] - d[0]) as f32 > fps * 1.5);
        out.iter()
            .map(|d| d.map(|i| (r.first + i) as f64 * 1000.0 / o.fps))
            .collect()
    };
    let mut weight = 0.0f32;
    let mut conf = [0.0f32; 6];
    let centre = |t: f64| Action {
        at: (t + shift).round() as i64,
        pos: 50.0,
    };
    for (i, s) in sections.iter().enumerate() {
        let (Some(raw), Some(g)) = (s.raw, s.signals) else {
            // Not tracked: ease to the middle and stay there.
            for p in &mut out.points {
                if !p.is_empty() {
                    p.push(centre(s.start_ms + 400.0));
                }
            }
            continue;
        };
        if g.rest {
            for p in &mut out.points {
                p.push(centre(s.start_ms + 300.0));
                p.push(centre(s.end_ms - 100.0));
            }
            continue;
        }
        let nobody = empty(raw);
        let secs = raw.len() as f32 / fps;
        weight += secs;
        let flip = if upside.contains(&i) != s.flip {
            -1.0
        } else {
            1.0
        };
        let mut depth: Vec<f32> = Vec::new();
        let mut left: Vec<f32> = Vec::new();
        for (k, v) in g.v.iter().enumerate() {
            conf[k] += g.confidence[k] * secs;
            let floor = FLOOR[k]
                * if k == 1 && raw.depth.len() == v.len() {
                    60.0
                } else {
                    1.0
                };
            let half = if k == 0 { 47.0 } else { o.strength };
            let env = reach(v, fps);
            // Tiny movement is left small rather than blown up into noise.
            let scaled: Vec<f32> = v
                .iter()
                .zip(&env)
                .map(|(x, e)| {
                    let x =
                        x * half / e.max(floor * 1.5 / s.sense) * if k == 0 { flip } else { 1.0 };
                    50.0 + x.clamp(-half.max(45.0), half.max(45.0))
                })
                .collect();
            let mut least = (half * 0.3 / s.sense).max(2.0);
            let scaled = match &g.place {
                // Placed between base and tip: that is the position, not just the movement.
                Some(p) if k == 0 => {
                    least = (7.0 / s.sense).max(2.0);
                    if s.flip {
                        p.iter().map(|x| 100.0 - x).collect()
                    } else {
                        p.clone()
                    }
                }
                _ => scaled,
            };
            let plain = scaled.clone();
            let scaled = match &g.lean {
                Some((deg, _)) if k == 4 && g.by[4] => {
                    least = (1.5 / s.sense).max(0.8);
                    deg.iter()
                        .map(|d| (50.0 + d / ROLL * 50.0).clamp(0.0, 100.0))
                        .collect()
                }
                // It turns above its lower end, which swings the other way: sway takes that back. On an
                // SR6 sway above 50 is the other way than roll above 50 leans.
                Some((deg, Some(along))) if k == 2 && g.by[2] => {
                    least = (1.5 / s.sense).max(0.8);
                    deg.iter()
                        .zip(&left)
                        .map(|(d, l)| {
                            let d = d * l;
                            let mm = d.clamp(-ROLL, ROLL).to_radians().sin() * DOWN;
                            (50.0 - mm / 0.6 * along).clamp(0.0, 100.0)
                        })
                        .collect()
                }
                _ => scaled,
            };
            let scaled = match &g.nod {
                Some((deg, _)) if k == 5 && g.by[5] => {
                    least = (1.5 / s.sense).max(0.8);
                    deg.iter()
                        .map(|d| (50.0 + d / PITCH * 50.0).clamp(0.0, 100.0))
                        .collect()
                }
                // As with roll, but surge goes the way pitch leans.
                Some((deg, Some(along))) if k == 1 && g.by[1] => {
                    least = (1.5 / s.sense).max(0.8);
                    deg.iter()
                        .zip(&left)
                        .map(|(d, l)| {
                            let d = d * l;
                            let mm = d.clamp(-PITCH, PITCH).to_radians().sin() * DOWN;
                            (50.0 + mm / 0.6 * along).clamp(0.0, 100.0)
                        })
                        .collect()
                }
                _ => scaled,
            };
            // The shaft and other parts: both, the parts' movement on top at half its size.
            let scaled = if g.with[k] && k > 0 {
                scaled
                    .iter()
                    .zip(&plain)
                    .map(|(a, b)| (a + (b - 50.0) * 0.5).clamp(0.0, 100.0))
                    .collect()
            } else {
                scaled
            };
            let scaled = if k == 0 {
                let (top, low) = s.range;
                let at = |m: Option<(f64, f32)>| {
                    m.map(|m| (((m.0 - start_of(raw)) / 1000.0 * o.fps) as f32, m.1))
                };
                let in_it =
                    |m: &Option<(f64, f32)>| m.is_some_and(|m| m.0 >= s.start_ms && m.0 < s.end_ms);
                let (top, low) = (
                    Some(top).filter(in_it).flatten(),
                    Some(low).filter(in_it).flatten(),
                );
                let scaled = match &g.span {
                    Some(span) => into_span(&scaled, span, fps, s.touch),
                    None => scaled,
                };
                let v = ranged(&scaled, fps, at(top), at(low));
                if s.even > 0.0 {
                    let to = (low.map_or(5.0, |m| m.1), top.map_or(95.0, |m| m.1));
                    evened(&v, fps, s.even, (to.0.min(to.1), to.0.max(to.1)))
                } else {
                    v
                }
            } else {
                scaled
            };
            // Deep down there is no room to lean.
            let scaled: Vec<f32> = if k == 4 || k == 5 {
                scaled
                    .iter()
                    .zip(&left)
                    .map(|(v, l)| 50.0 + (v - 50.0) * l)
                    .collect()
            } else {
                scaled
            };
            if k == 0 {
                depth.clone_from(&scaled);
                left = settled(&depth, s.settle);
            }
            let gap = g.period.unwrap_or(fps * 0.5) * 0.22;
            let pk = peaks(&scaled, least, gap.max(2.0));
            let pk = shaped(&pk, &scaled, fps, s.detail);
            let mut pts = actions(&pk, start_of(raw), o.fps);
            if k == 0 && g.quality < 0.5 && !sounds.is_empty() {
                // Dark or blurry: let sharp sounds decide exactly when a stroke lands.
                align::snap(&mut pts, &sounds, 70.0);
            }
            for p in &mut pts {
                p.at += shift.round() as i64;
            }
            if let (true, Some(stroke)) = (o.line_up && k > 0 && sure.is_some(), o.stroke) {
                align::snap_to_strokes(&mut pts, stroke, 70.0);
            }
            for d in s.rests.iter().chain(&nobody) {
                let (a, b) = ((d[0] + shift) as i64, (d[1] + shift) as i64);
                pts.retain(|p| p.at < a || p.at >= b);
                // Ease to the middle and wait there.
                for at in [a + 400, b - 200] {
                    if at > a && at < b {
                        pts.push(Action { at, pos: 50.0 });
                    }
                }
                pts.sort_by_key(|p| p.at);
                pts.dedup_by_key(|p| p.at);
            }
            let all = &mut out.points[k];
            let end = (s.end_ms + shift) as i64;
            pts.retain(|p| p.at < end);
            match (pts.first().copied(), pts.last().copied()) {
                (Some(f), Some(_)) => {
                    // Come in from wherever the last section ended, over this one's first moments.
                    let begin = (s.start_ms + shift) as i64;
                    if all.last().is_none_or(|l| l.at < begin) && f.at - begin > 250 {
                        all.push(Action {
                            at: begin.max(all.last().map_or(0, |l| l.at + 1)),
                            pos: 50.0,
                        });
                    }
                    let after = all.last().map_or(i64::MIN, |l| l.at);
                    all.extend(pts.into_iter().filter(|p| p.at > after));
                }
                _ => all.push(centre(s.start_ms + 300.0)),
            }
        }
    }
    for (k, p) in out.points.iter_mut().enumerate() {
        p.retain(|a| a.at >= 0);
        p.sort_by_key(|a| a.at);
        p.dedup_by_key(|a| a.at);
        out.confidence[k] = if weight > 0.0 { conf[k] / weight } else { 0.0 };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jitter(i: usize, s: usize) -> f32 {
        (((i * 7919 + s * 104_729) % 101) as f32 / 50.0 - 1.0) * 0.08
    }

    fn body(n: usize, share: f32, seed: usize, pos: &dyn Fn(usize) -> f32) -> Body {
        let d = |f: &dyn Fn(usize) -> f32, i: usize| if i == 0 { 0.0 } else { f(i) - f(i - 1) };
        let roll = |i: usize| share * 0.12 * (std::f32::consts::TAU * i as f32 / 48.0).sin();
        Body {
            id: if seed == 100 { 1 } else { 2 },
            kind: Kind::Custom,
            cells: (0..9)
                .map(|c| Track {
                    // Parts move by different amounts, one of them the other way.
                    x: (0..n)
                        .map(|i| {
                            share
                                * d(pos, i)
                                * 0.6
                                * [1.0, 0.8, 0.5, 1.1, 1.0, 0.7, -0.6, 0.9, 1.0][c]
                                + jitter(i, seed + c)
                        })
                        .collect(),
                    y: (0..n)
                        .map(|i| {
                            -share
                                * d(pos, i)
                                * 0.8
                                * [1.0, 0.8, 0.5, 1.1, 1.0, 0.7, -0.6, 0.9, 1.0][c]
                                + jitter(i, seed + 20 + c)
                        })
                        .collect(),
                    q: vec![0.9; n],
                })
                .collect(),
            rot: (0..n)
                .map(|i| d(&roll, i) + jitter(i, seed + 40) * 0.01)
                .collect(),
            scale: (0..n).map(|i| jitter(i, seed + 41) * 0.005).collect(),
            stretch: (0..n).map(|i| jitter(i, seed + 42) * 0.005).collect(),
            shear: (0..n).map(|i| jitter(i, seed + 43) * 0.005).collect(),
            q: vec![0.9; n],
            rect: vec![[100.0, 60.0, 60.0, 60.0]; n],
            tilt: Vec::new(),
            dots: Vec::new(),
            turn: Vec::new(),
            at: Vec::new(),
        }
    }

    /// A stays still, B strokes every 24 frames.
    fn raw(n: usize) -> Raw {
        let pos = |i: usize| 14.0 * (std::f32::consts::TAU * i as f32 / 24.0).sin();
        raw_with(n, &pos)
    }

    fn raw_with(n: usize, pos: &dyn Fn(usize) -> f32) -> Raw {
        Raw {
            first: 300,
            bodies: vec![body(n, 0.0, 100, pos), body(n, 1.0, 1, pos)],
            cam: Track {
                x: vec![0.0; n],
                y: vec![0.0; n],
                q: vec![0.9; n],
            },
            depth: vec![],
        }
    }

    fn opts<'a>(stroke: Option<&'a Script>) -> BuildOptions<'a> {
        BuildOptions {
            fps: 30.0,
            strength: 28.0,
            stroke,
            onsets: &[],
            line_up: true,
            use_audio: false,
        }
    }

    fn one<'a>(r: &'a Raw, g: &'a Signals) -> [Section<'a>; 1] {
        [Section {
            start_ms: 10_000.0,
            end_ms: 10_000.0 + r.len() as f64 * 1000.0 / 30.0,
            raw: Some(r),
            signals: Some(g),
            flip: false,
            rests: vec![],
            sense: 1.0,
            range: (None, None),
            even: 0.0,
            detail: 0.0,
            settle: 0.0,
            touch: 1.0,
        }]
    }

    #[test]
    fn recovers_stroke_and_roll_and_doubts_the_rest() {
        let r = raw(600);
        let g = signals(&r, 30.0, &Drivers::default());
        assert!((g.period.unwrap() - 24.0).abs() < 0.5 && !g.rest);
        assert!(
            g.confidence[0] > 0.75 && g.confidence[4] > 0.6,
            "{:?}",
            g.confidence
        );
        assert!(
            g.confidence[1] < 0.5 && g.confidence[3] < 0.5 && g.confidence[5] < 0.5,
            "{:?}",
            g.confidence
        );
        let b = build(&one(&r, &g), &opts(None));
        let pts = &b.points[0];
        // 25 strokes: a top and a bottom each, full range, on the beat.
        assert!((46..=54).contains(&pts.len()), "{}", pts.len());
        let mid: Vec<_> = pts
            .iter()
            .filter(|p| p.at > 12_000 && p.at < 28_000)
            .collect();
        assert!(mid.iter().all(|p| p.pos > 85.0 || p.pos < 15.0));
        for p in mid.iter().filter(|p| p.pos > 85.0) {
            let frame = (p.at as f64 - 10_000.0) * 0.03;
            let phase = (frame - 6.0).rem_euclid(24.0);
            assert!(phase.min(24.0 - phase) < 1.0, "top at phase {phase}");
        }
        let roll: Vec<_> = b.points[4]
            .iter()
            .filter(|p| p.at > 12_000 && p.at < 28_000)
            .collect();
        assert!((18..=23).contains(&roll.len()), "{}", roll.len());
    }

    #[test]
    fn whoever_moves_and_a_shaking_camera_make_no_difference() {
        let pos = |i: usize| 14.0 * (std::f32::consts::TAU * i as f32 / 24.0).sin();
        let mut r = raw_with(600, &pos);
        r.bodies.swap(0, 1);
        let shake = |i: usize| (4.0 * (i as f32 * 0.9).sin(), 3.0 * (i as f32 * 0.47).cos());
        for i in 1..600 {
            let (a, b) = (shake(i), shake(i - 1));
            for c in r.bodies.iter_mut().flat_map(|b| &mut b.cells) {
                c.x[i] += a.0 - b.0;
                c.y[i] += a.1 - b.1;
            }
            r.cam.x[i] = a.0 - b.0;
            r.cam.y[i] = a.1 - b.1;
        }
        let g = signals(&r, 30.0, &Drivers::default());
        assert!((g.period.unwrap() - 24.0).abs() < 0.5, "{:?}", g.period);
        let want: Vec<f32> = (0..600).map(pos).collect();
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        let c = dot(&g.v[0], &want) / (dot(&g.v[0], &g.v[0]) * dot(&want, &want)).sqrt();
        assert!(c > 0.95, "{c}");
    }

    #[test]
    fn stillness_is_rest() {
        let r = raw_with(300, &|_| 0.0);
        let g = signals(&r, 30.0, &Drivers::default());
        assert!(g.rest, "{:?}", g.confidence);
        assert!(build(&one(&r, &g), &opts(None)).points[0]
            .iter()
            .all(|p| p.pos == 50.0));
    }

    #[test]
    fn a_quieter_stretch_keeps_its_strokes() {
        let pos = |i: usize| if i < 450 { 14.0 } else { 6.0 } * (std::f32::consts::TAU * i as f32 / 24.0).sin();
        let r = raw_with(900, &pos);
        let g = signals(&r, 30.0, &Drivers::default());
        let b = build(&one(&r, &g), &opts(None));
        let late: Vec<_> = b.points[0]
            .iter()
            .filter(|p| p.at > 30_000 && p.at < 38_000)
            .collect();
        assert!((18..=22).contains(&late.len()), "{}", late.len());
        assert!(late.iter().all(|p| (p.pos - 50.0).abs() > 25.0));
    }

    #[test]
    fn measured_depth_replaces_zoom_for_surge() {
        let mut r = raw(600);
        r.depth = (0..600)
            .map(|i| 6.0 + 2.0 * (std::f32::consts::TAU * i as f32 / 24.0).cos())
            .collect();
        let g = signals(&r, 30.0, &Drivers::default());
        assert!(g.confidence[1] > 0.75, "{:?}", g.confidence);
        assert!(percentile(&g.v[1], 0.95) > 1.5);
    }

    #[test]
    fn an_upside_down_shot_is_turned_over() {
        // Uneven strokes, so up and down can't be confused; the second shot is upside down.
        let mut t = 10_000.0f64;
        let script = Script {
            actions: (0..120)
                .map(|k| {
                    t += 330.0 + 110.0 * ((k as f64 * 1.3).sin() + (k as f64 * 0.37).cos());
                    Action {
                        at: t as i64,
                        pos: if k % 2 == 0 { 95.0 } else { 5.0 },
                    }
                })
                .collect(),
        };
        let at = |first: usize, sign: f32| {
            let s = script.clone();
            move |i: usize| {
                sign * (s.position_at((first + i) as f64 * 1000.0 / 30.0) as f32 - 50.0) * 0.3
            }
        };
        let a = raw_with(450, &at(300, 1.0));
        let mut b = raw_with(450, &at(750, -1.0));
        b.first = 750;
        let (ga, gb) = (
            signals(&a, 30.0, &Drivers::default()),
            signals(&b, 30.0, &Drivers::default()),
        );
        let s = [
            Section {
                start_ms: 10_000.0,
                end_ms: 25_000.0,
                raw: Some(&a),
                signals: Some(&ga),
                flip: false,
                rests: vec![],
                sense: 1.0,
                range: (None, None),
                even: 0.0,
                detail: 0.0,
                settle: 0.0,
                touch: 1.0,
            },
            Section {
                start_ms: 25_000.0,
                end_ms: 40_000.0,
                raw: Some(&b),
                signals: Some(&gb),
                flip: false,
                rests: vec![],
                sense: 1.0,
                range: (None, None),
                even: 0.0,
                detail: 0.0,
                settle: 0.0,
                touch: 1.0,
            },
        ];
        let built = build(&s, &opts(Some(&script)));
        let l = built.lag.unwrap();
        assert!(l.ms.abs() < 40.0 && !l.flipped, "{l:?}");
        for range in [(11_000, 24_000), (26_000, 39_000)] {
            let tops: Vec<f64> = built.points[0]
                .iter()
                .filter(|p| p.pos > 80.0 && p.at > range.0 && p.at < range.1)
                .map(|p| script.position_at(p.at as f64))
                .collect();
            let mean = tops.iter().sum::<f64>() / tops.len().max(1) as f64;
            assert!(mean > 80.0, "{range:?}: {mean} over {}", tops.len());
        }
    }

    /// Two parts: one strokes in the first half, the other in the second.
    fn taking_turns() -> Raw {
        let p = |i: usize| 14.0 * (std::f32::consts::TAU * i as f32 / 24.0).sin();
        let a = |i: usize| if i < 300 { p(i) } else { 0.0 };
        let b = |i: usize| if i < 300 { 0.0 } else { p(i) };
        let mut r = raw_with(600, &a);
        r.bodies[0] = Body {
            id: 1,
            kind: Kind::Head,
            ..body(600, 1.0, 1, &a)
        };
        r.bodies[1] = Body {
            id: 2,
            kind: Kind::Left,
            ..body(600, 1.0, 100, &b)
        };
        r
    }

    fn size(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn drivers_choose_the_part() {
        let r = taking_turns();
        let mut d = Drivers::default();
        d.axes[0].parts = vec![1];
        let head = signals(&r, 30.0, &d);
        assert!(size(&head.v[0][40..260]) > 6.0 * size(&head.v[0][340..560]));
        d.axes[0].parts = vec![2];
        let hand = signals(&r, 30.0, &d);
        assert!(size(&hand.v[0][340..560]) > 6.0 * size(&hand.v[0][40..260]));
        d.axes[0] = Driver {
            parts: vec![1, 2],
            strongest: true,
        };
        let both = signals(&r, 30.0, &d);
        let (x, y) = (size(&both.v[0][40..260]), size(&both.v[0][340..560]));
        assert!(x / y > 0.8 && x / y < 1.25, "{x} {y}");
        // The automatic choice: roll from the head only.
        let auto = Drivers::default();
        assert_eq!(auto.bodies(&r, 4)[0].id, 1);
        assert_eq!(auto.bodies(&r, 3)[0].id, 2);
        assert_eq!(auto.bodies(&r, 0).len(), 2);
    }

    #[test]
    fn something_to_ignore_drives_nothing() {
        let mut r = taking_turns();
        r.bodies[1].kind = Kind::Ignore;
        let g = signals(&r, 30.0, &Drivers::default());
        assert!(size(&g.v[0][40..260]) > 6.0 * size(&g.v[0][340..560]));
    }

    #[test]
    fn between_base_and_tip_is_the_position() {
        // Line straight up the picture, 60 px; the part goes from 20 % to 80 % of it.
        let pos = |i: usize| 18.0 * (std::f32::consts::TAU * i as f32 / 24.0).sin();
        let n = 600;
        let mut r = raw_with(n, &pos);
        let still = |id, kind, y: f32| Body {
            id,
            kind,
            rect: vec![[90.0, y - 10.0, 20.0, 20.0]; n],
            tilt: Vec::new(),
            q: vec![1.0; n],
            ..Body::default()
        };
        let mut part = body(n, 1.0, 1, &pos);
        for c in &mut part.cells {
            for i in 0..n {
                c.x[i] = 0.0;
                c.y[i] = -(pos(i) - pos(i.saturating_sub(1)));
            }
        }
        part.rect = (0..n)
            .map(|i| [80.0, 130.0 - pos(i) - 20.0, 40.0, 40.0])
            .collect();
        r.bodies = vec![
            part,
            still(BASE, Kind::Base, 160.0),
            still(TIP, Kind::Tip, 100.0),
        ];
        let exact = Drivers {
            gen: Gen {
                touch: 0.0,
                ..Gen::default()
            },
            ..Drivers::default()
        };
        let g = signals(&r, 30.0, &exact);
        let b = build(&one(&r, &g), &opts(None));
        let mid: Vec<_> = b.points[0]
            .iter()
            .filter(|p| p.at > 12_000 && p.at < 28_000)
            .collect();
        assert!((36..=42).contains(&mid.len()), "{}", mid.len());
        for p in &mid {
            let want = if p.pos > 50.0 { 80.0 } else { 20.0 };
            assert!((p.pos - want).abs() < 7.0, "{}", p.pos);
        }
        // Towards the tip is up, whichever way the line lies on screen.
        for x in &mut r.bodies[1..] {
            for q in &mut x.rect {
                q[1] = 250.0 - q[1];
            }
        }
        let g2 = signals(&r, 30.0, &exact);
        let (a, c) = (g.place.unwrap(), g2.place.unwrap());
        let t = 294;
        assert!(a[t] > 70.0 && c[t] < 30.0, "{} {}", a[t], c[t]);
    }

    #[test]
    fn the_device_rests_where_told() {
        let r = raw(600);
        let g = signals(&r, 30.0, &Drivers::default());
        let mut s = one(&r, &g);
        s[0].rests = vec![[15_000.0, 20_000.0]];
        let b = build(&s, &opts(None));
        let inside: Vec<_> = b.points[0]
            .iter()
            .filter(|p| p.at > 15_100 && p.at < 19_900)
            .collect();
        assert!(
            inside.iter().all(|p| p.pos == 50.0) && inside.len() == 2,
            "{inside:?}"
        );
    }

    /// Base and tip 100 px apart, leaning by `deg`; everything turned by `cam`.
    fn leaning(deg: &dyn Fn(usize) -> f32, cam: &dyn Fn(usize) -> f32, belly: bool) -> Raw {
        let mut r = raw(900);
        let spot = |id: u32, kind: Kind, p: &dyn Fn(usize) -> (f32, f32)| Body {
            id,
            kind,
            rect: (0..900)
                .map(|i| {
                    let (x, y) = p(i);
                    [x - 10.0, y - 10.0, 20.0, 20.0]
                })
                .collect(),
            ..Body::default()
        };
        let at = |a: f32, l: f32| {
            (
                200.0 + l * a.to_radians().sin(),
                200.0 - l * a.to_radians().cos(),
            )
        };
        r.bodies.push(spot(BASE, Kind::Base, &|_| (200.0, 200.0)));
        r.bodies
            .push(spot(TIP, Kind::Tip, &|i| at(deg(i) + cam(i), 100.0)));
        if belly {
            // From his eyes: the stomach is below.
            r.bodies
                .push(spot(77, Kind::Belly, &|i| at(180.0 + cam(i), 60.0)));
        }
        r
    }

    #[test]
    fn pitch_takes_no_part_that_is_away_for_a_place() {
        let mut r = leaning(&|_| 0.0, &|_| 0.0, false);
        let n = r.len();
        // The shaft gets shorter and longer: that is pitch.
        let base = r.bodies.iter().position(|b| b.kind == Kind::Base).unwrap();
        let tip = r.bodies.iter().position(|b| b.kind == Kind::Tip).unwrap();
        for i in 0..n {
            let l = 60.0 + 18.0 * (i as f32 / 30.0).sin();
            r.bodies[base].rect[i] = [190.0, 190.0, 20.0, 20.0];
            r.bodies[tip].rect[i] = [190.0, 190.0 - l, 20.0, 20.0];
        }
        let (whole, _) = nod(&r, 24.0).expect("pitch");
        for i in n / 2..n / 2 + 11 {
            r.bodies[base].rect[i] = [0.0; 4];
        }
        let (gap, _) = nod(&r, 24.0).expect("pitch");
        for (a, b) in whole.iter().zip(&gap) {
            assert!((a - b).abs() < 6.0, "{a} {b}");
        }
        // At its full length a trembling box is no leaning: two pixels, not ten degrees.
        let deg = |x: f32| ((2.0 * (1.0 - x) + SOFT).sqrt() - SOFT.sqrt()).to_degrees();
        assert!(deg(0.975) < 6.0 && deg(0.6) > 30.0);
    }

    #[test]
    fn roll_is_how_the_line_leans() {
        let swing = |i: usize| 12.0 * (i as f32 * 0.05).sin();
        let (deg, sure) = lean(&leaning(&swing, &|_| 0.0, false), 30.0).unwrap();
        assert!(sure > 0.95);
        assert!(
            (deg[31] - swing(31)).abs() < 1.5,
            "{} {}",
            deg[31],
            swing(31)
        );
        // Leaning right all the time: only the stomach can say so.
        let r = leaning(&|_| 15.0, &|_| 0.0, true);
        assert!((lean(&r, 30.0).unwrap().0[400] - 15.0).abs() < 1.0);
        // The camera turns: with his stomach that makes no difference.
        let turn = |i: usize| i as f32 * 0.05 - 20.0;
        let (deg, _) = lean(&leaning(&|_| 10.0, &turn, true), 30.0).unwrap();
        assert!(deg[100..800].iter().all(|d| (d - 10.0).abs() < 1.5));
        // Round past upside down without a jump.
        let (deg, _) = lean(&leaning(&swing, &|_| 180.0, false), 30.0).unwrap();
        assert!(deg.windows(2).all(|w| (w[0] - w[1]).abs() < 2.0));
    }

    #[test]
    fn sway_goes_along_so_the_base_stays() {
        let swing = |i: usize| 12.0 * (i as f32 * 0.05).sin();
        let r = leaning(&swing, &|_| 0.0, false);
        let go = |gen: Gen| {
            let g = signals(
                &r,
                30.0,
                &Drivers {
                    gen,
                    ..Drivers::default()
                },
            );
            build(&one(&r, &g), &opts(None)).points
        };
        let p = go(Gen::default());
        let span = |v: &[Action]| {
            let s = |f: fn(f32, f32) -> f32, a| v.iter().map(|p| p.pos as f32).fold(a, f);
            (s(f32::min, 100.0), s(f32::max, 0.0))
        };
        let (roll, sway) = (span(&p[4]), span(&p[2]));
        assert!(roll.1 > 63.0 && roll.0 < 37.0, "{roll:?}");
        assert!(sway.1 > 58.0 && sway.0 < 42.0, "{sway:?}");
        // The other way at the same time: that is how the axes lie on an SR6.
        let top = p[4].iter().max_by(|a, b| a.pos.total_cmp(&b.pos)).unwrap();
        let near = p[2].iter().min_by_key(|a| (a.at - top.at).abs()).unwrap();
        assert!(near.pos < 48.0);
        let still = go(Gen {
            along: 0.0,
            ..Gen::default()
        });
        assert!(still[2].iter().all(|a| (a.pos - 50.0).abs() < 1.0));
    }

    #[test]
    fn turning_in_space_makes_pitch_and_surge() {
        // The shaft leans towards the camera and back: it looks shorter.
        let l = |i: usize| 80.0 + 20.0 * (i as f32 * 0.05).cos();
        let mut r = leaning(&|_| 0.0, &|_| 0.0, false);
        let tip = r.bodies.iter_mut().find(|b| b.kind == Kind::Tip).unwrap();
        for (i, q) in tip.rect.iter_mut().enumerate() {
            q[1] = 200.0 - l(i) - 10.0;
        }
        r.bodies[0].kind = Kind::Head;
        r.bodies[0].turn = (0..900)
            .map(|i| [0.5 * (i as f32 * 0.07).sin() + 1e-4, 0.0])
            .collect();
        let g = signals(&r, 30.0, &Drivers::default());
        let p = build(&one(&r, &g), &opts(None)).points;
        let top = p[5].iter().max_by(|a, b| a.pos.total_cmp(&b.pos)).unwrap();
        assert!(top.pos > 65.0, "{top:?}");
        let near = p[1].iter().min_by_key(|a| (a.at - top.at).abs()).unwrap();
        assert!(near.pos > 52.0, "{near:?}");
        assert!(p[3].len() > 10);
        // Not asked for: as before.
        let gen = Gen {
            solid: false,
            ..Gen::default()
        };
        let d = Drivers {
            gen,
            ..Drivers::default()
        };
        assert!(signals(&r, 30.0, &d).nod.is_none());
    }

    /// Two parts stroking at their own pace: one at the tip, the other far from it.
    #[test]
    fn what_is_at_the_tip_comes_first() {
        let mut r = leaning(&|_| 0.0, &|_| 0.0, false);
        r.bodies.retain(|b| !b.kind.drives());
        let part = |id: u32, seed: usize, w: f32, at: (f32, f32)| Body {
            id,
            kind: Kind::Right,
            rect: vec![[at.0 - 20.0, at.1 - 20.0, 40.0, 40.0]; 900],
            ..body(900, 1.0, seed, &|i| 12.0 * (i as f32 * w).sin())
        };
        r.bodies.push(part(5, 1, 0.2, (200.0, 100.0)));
        // Moves more, but far from it.
        let far = body(900, 1.0, 2, &|i| 22.0 * (i as f32 * 0.33).sin());
        r.bodies.push(Body {
            id: 6,
            kind: Kind::Left,
            rect: vec![[380.0, 180.0, 40.0, 40.0]; 900],
            ..far
        });
        let turns = |tip: bool| {
            let gen = Gen {
                tip,
                depth: Depth::Movement,
                ..Gen::default()
            };
            let g = signals(
                &r,
                30.0,
                &Drivers {
                    gen,
                    ..Drivers::default()
                },
            );
            peaks(&g.v[0], 4.0, 4.0).len() as f32
        };
        let want = 900.0 * 0.2 / std::f32::consts::PI;
        assert!(
            (turns(true) - want).abs() < want * 0.12,
            "{} {want}",
            turns(true)
        );
        assert!((turns(false) - want).abs() > want * 0.2, "{}", turns(false));
    }

    #[test]
    fn the_shaft_can_drive_by_itself_or_with_others() {
        let swing = |i: usize| 12.0 * (i as f32 * 0.05).sin();
        let mut r = leaning(&swing, &|_| 0.0, false);
        let mut d = Drivers::default();
        d.gen.lean = false;
        assert!(signals(&r, 30.0, &d).lean.is_none());
        d.axes[4].parts = vec![BASE];
        let g = signals(&r, 30.0, &d);
        assert!(g.by[4] && !g.by[2] && !g.with[4]);
        d.axes[4].parts = vec![BASE, 1];
        d.axes[2].parts = vec![TIP];
        let g = signals(&r, 30.0, &d);
        assert!(g.by[4] && g.with[4] && g.by[2] && !g.with[2]);
        assert!(build(&one(&r, &g), &opts(None)).points[4].len() > 10);
        // Nothing but the shaft was followed.
        r.bodies.retain(|b| !b.kind.drives());
        let base = r.bodies.iter_mut().find(|b| b.kind == Kind::Base).unwrap();
        base.cells = body(900, 1.0, 1, &|i| 10.0 * (i as f32 * 0.2).sin()).cells;
        base.q = vec![1.0; 900];
        let g = signals(&r, 30.0, &Drivers::default());
        let p = build(&one(&r, &g), &opts(None)).points;
        assert!(
            !g.rest && p[0].len() > 40 && p[4].len() > 10,
            "{} {}",
            p[0].len(),
            p[4].len()
        );
    }

    #[test]
    fn the_highest_and_lowest_moment_set_the_range() {
        let v: Vec<f32> = (0..300)
            .map(|i| 50.0 + 15.0 * (i as f32 * 0.2).sin())
            .collect();
        // Its tops are at 7.85 + 31.4 k, its bottoms halfway; said a little off.
        let r = ranged(&v, 30.0, Some((10.0, 100.0)), Some((24.0, 20.0)));
        assert!(
            (r[8] - 100.0).abs() < 1.0 && (r[24] - 20.0).abs() < 1.0,
            "{} {}",
            r[8],
            r[24]
        );
        // Only one: everything moves along with it.
        let r = ranged(&v, 30.0, Some((8.0, 90.0)), None);
        assert!((r[8] - 90.0).abs() < 0.6 && (r[24] - 60.0).abs() < 1.5);
        assert_eq!(ranged(&v, 30.0, Some((900.0, 90.0)), None), v);
    }

    #[test]
    fn strokes_can_be_made_even() {
        let v: Vec<f32> = (0..900)
            .map(|i| 50.0 + (if i < 450 { 8.0 } else { 40.0 }) * (i as f32 * 0.2).sin())
            .collect();
        let e = evened(&v, 30.0, 1.0, (5.0, 95.0));
        let span = |v: &[f32]| {
            v.iter().copied().fold(0.0, f32::max) - v.iter().copied().fold(100.0, f32::min)
        };
        assert!(span(&e[100..300]) > 80.0 && span(&e[600..800]) > 80.0);
        assert!((span(&evened(&v, 30.0, 0.5, (5.0, 95.0))[100..300]) - 50.0).abs() < 8.0);
        let still = vec![50.0; 300];
        assert_eq!(evened(&still, 30.0, 1.0, (5.0, 95.0)), still);
    }

    #[test]
    fn the_shape_between_the_turns_can_be_kept() {
        // Up in a third of the time, a halt halfway, then on.
        let v: Vec<f32> = (0..91)
            .map(|i| match i {
                0..=30 => i as f32 * 1.5,
                31..=60 => 45.0,
                _ => 45.0 + (i - 60) as f32 * 1.5,
            })
            .collect();
        let pk = [(0.0, 0.0), (90.0, 90.0)];
        assert_eq!(shaped(&pk, &v, 30.0, 0.0).len(), 2);
        let s = shaped(&pk, &v, 30.0, 0.7);
        assert!(
            s.len() >= 4 && s.windows(2).all(|w| w[1].0 > w[0].0),
            "{s:?}"
        );
        let at = |f: f32| {
            s.iter()
                .any(|p| (p.0 - f).abs() < 4.0 && (p.1 - 45.0).abs() < 5.0)
        };
        assert!(at(30.0) && at(60.0), "{s:?}");
        assert!(shaped(&pk, &v, 30.0, 0.1).len() <= s.len());
    }

    #[test]
    fn base_and_tip_say_which_way_is_up() {
        // The part goes up and down the shaft; halfway the movement's own direction turns over.
        let along: Vec<f32> = (0..900)
            .map(|i| 0.5 + 0.2 * (i as f32 * 0.3).sin())
            .collect();
        let v: Vec<f32> = (0..900)
            .map(|i| 20.0 * (i as f32 * 0.3 + 0.2).sin() * if i < 450 { -1.0 } else { 1.0 })
            .collect();
        let w = ways(&v, &along, 30.0);
        let right = (0..900)
            .filter(|i| !(405..495).contains(i))
            .all(|i| (v[i] * w[i]) * (20.0 * (i as f32 * 0.3 + 0.2).sin()) >= -1e-3);
        assert!(right);
        // Nothing to tell it by: as it is.
        assert!(ways(&v, &vec![0.5; 900], 30.0).iter().all(|w| *w == 1.0));
    }

    #[test]
    fn roll_straightens_towards_the_base() {
        let mut r = leaning(&|i| 14.0 + 2.0 * (i as f32 * 0.02).sin(), &|_| 0.0, true);
        let base = r.bodies.iter().position(|b| b.kind.drives()).unwrap();
        r.bodies[base] = body(900, 1.0, 3, &|i| 14.0 * (i as f32 * 0.16).sin());
        let go = |settle: f32| {
            let gen = Gen {
                depth: Depth::Movement,
                tip: false,
                ..Gen::default()
            };
            let g = signals(
                &r,
                30.0,
                &Drivers {
                    gen,
                    ..Drivers::default()
                },
            );
            let mut s = one(&r, &g);
            s[0].settle = settle;
            build(&s, &opts(None)).points
        };
        let at = |v: &[Action], ms: i64| {
            let k = v.partition_point(|p| p.at < ms).clamp(1, v.len() - 1);
            let (a, b) = (v[k - 1], v[k]);
            a.pos + (b.pos - a.pos) * (ms - a.at) as f64 / (b.at - a.at).max(1) as f64
        };
        let (free, held) = (go(0.0), go(1.0));
        let turns: Vec<Action> = held[0]
            .iter()
            .copied()
            .filter(|p| p.at > 4000 && p.at < 26000)
            .collect();
        let mean = |p: &[Vec<Action>; 6], high: bool| {
            let v: Vec<f64> = turns
                .iter()
                .filter(|t| if high { t.pos > 80.0 } else { t.pos < 20.0 })
                .map(|t| (at(&p[4], t.at) - 50.0).abs())
                .collect();
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        assert!(mean(&free, false) > 20.0, "{}", mean(&free, false));
        assert!(mean(&held, false) < 8.0, "{}", mean(&held, false));
        assert!(mean(&held, true) > 20.0, "{}", mean(&held, true));
    }

    #[test]
    fn pitch_straightens_too_and_surge_goes_with_it() {
        // The shaft looks short and long by turns, slowly; the part strokes faster.
        let l = |i: usize| 80.0 + 20.0 * (i as f32 * 0.03).cos();
        let mut r = leaning(&|_| 0.0, &|_| 0.0, false);
        for (i, q) in r
            .bodies
            .iter_mut()
            .find(|b| b.kind == Kind::Tip)
            .unwrap()
            .rect
            .iter_mut()
            .enumerate()
        {
            q[1] = 200.0 - l(i) - 10.0;
        }
        let k = r.bodies.iter().position(|b| b.kind.drives()).unwrap();
        r.bodies[k] = body(900, 1.0, 3, &|i| 14.0 * (i as f32 * 0.16).sin());
        let go = |settle: f32| {
            let gen = Gen {
                depth: Depth::Movement,
                tip: false,
                ..Gen::default()
            };
            let g = signals(
                &r,
                30.0,
                &Drivers {
                    gen,
                    ..Drivers::default()
                },
            );
            let mut s = one(&r, &g);
            s[0].settle = settle;
            build(&s, &opts(None)).points
        };
        let at = |v: &[Action], ms: i64| {
            let k = v.partition_point(|p| p.at < ms).clamp(1, v.len() - 1);
            let (a, b) = (v[k - 1], v[k]);
            a.pos + (b.pos - a.pos) * (ms - a.at) as f64 / (b.at - a.at).max(1) as f64
        };
        let (free, held) = (go(0.0), go(1.0));
        let low = |p: &[Vec<Action>; 6], axis: usize| {
            let v: Vec<f64> = held[0]
                .iter()
                .filter(|t| t.at > 4000 && t.at < 26000 && t.pos < 15.0)
                .map(|t| (at(&p[axis], t.at) - 50.0).abs())
                .collect();
            v.iter().sum::<f64>() / v.len().max(1) as f64
        };
        for axis in [5, 1] {
            assert!(
                low(&held, axis) < low(&free, axis) * 0.5,
                "{axis}: {} {}",
                low(&held, axis),
                low(&free, axis)
            );
        }
    }

    /// A mouth at the tip and a hand at the base, each with its own size of movement (shafts).
    fn mouth_and_hand(mouth: f32, hand: f32) -> Raw {
        let mut r = leaning(&|_| 0.0, &|_| 0.0, false);
        r.bodies.retain(|b| !b.kind.drives());
        let part = |id: u32, kind: Kind, at: f32, m: f32, w: f32| {
            let pos = move |i: usize| 200.0 - 100.0 * (at + m * (i as f32 * w).sin());
            Body {
                id,
                kind,
                rect: (0..900)
                    .map(|i| [185.0, pos(i) - 12.0, 30.0, 24.0])
                    .collect(),
                ..body(900, 1.0, id as usize, &move |i| pos(i))
            }
        };
        r.bodies.push(part(1, Kind::Head, 0.9, mouth, 0.22));
        r.bodies.push(part(2, Kind::Right, 0.25, hand, 0.31));
        r
    }

    #[test]
    fn the_range_is_what_touches_the_shaft() {
        let span = |r: &Raw, f: &dyn Fn(&mut Gen)| {
            let mut gen = Gen {
                depth: Depth::Movement,
                ..Gen::default()
            };
            f(&mut gen);
            let g = signals(
                r,
                30.0,
                &Drivers {
                    gen,
                    ..Drivers::default()
                },
            );
            g.span.expect("base and tip are known")[450]
        };
        // Both work: from the hand's lowest to the mouth's highest.
        let both = span(&mouth_and_hand(0.12, 0.15), &|_| {});
        assert!(both.0 < 18.0 && both.1 > 95.0, "{both:?}");
        // The hand hardly moves: the mouth's own range, about.
        let mouth = span(&mouth_and_hand(0.12, 0.01), &|_| {});
        assert!(mouth.0 > 45.0 && mouth.1 > 95.0, "{mouth:?}");
        // The mouth hardly moves and the hand strokes: the hand's.
        let hand = span(&mouth_and_hand(0.005, 0.15), &|_| {});
        assert!(hand.0 < 15.0 && hand.1 < 80.0, "{hand:?}");
        // The sliders: no reach, and simply being there is enough.
        let alone = span(&mouth_and_hand(0.12, 0.15), &|g| g.reach = 0.0);
        assert!(alone.0 > 60.0, "{alone:?}");
        let there = span(&mouth_and_hand(0.12, 0.01), &|g| g.moving = 0.0);
        assert!(there.0 < 30.0, "{there:?}");
    }

    #[test]
    fn the_mouth_sets_the_pace_and_the_stroke_fills_the_range() {
        let go = |r: &Raw, touch: f32| {
            let gen = Gen {
                depth: Depth::Movement,
                ..Gen::default()
            };
            let g = signals(
                r,
                30.0,
                &Drivers {
                    gen,
                    ..Drivers::default()
                },
            );
            let mut s = one(r, &g);
            s[0].touch = touch;
            let p = build(&s, &opts(None)).points[0].clone();
            let v: Vec<f64> = p
                .iter()
                .filter(|p| p.at > 5000 && p.at < 25000)
                .map(|p| p.pos)
                .collect();
            let turns = v.len() as f32 / 20.0;
            (
                v.iter().copied().fold(100.0, f64::min),
                v.iter().copied().fold(0.0, f64::max),
                turns,
            )
        };
        let (lo, hi, turns) = go(&mouth_and_hand(0.12, 0.15), 1.0);
        assert!(lo < 25.0 && hi > 85.0, "{lo} {hi}");
        // At the mouth's pace, whatever the hand does.
        let alone = go(&mouth_and_hand(0.12, 0.0), 1.0).2;
        assert!((turns - alone).abs() < 0.15, "{turns} {alone}");
        let (lo, hi, _) = go(&mouth_and_hand(0.12, 0.01), 1.0);
        assert!(lo > 40.0 && hi > 85.0, "{lo} {hi}");
        let (lo, hi, _) = go(&mouth_and_hand(0.005, 0.15), 1.0);
        assert!(lo < 25.0 && hi < 85.0, "{lo} {hi}");
    }
}
