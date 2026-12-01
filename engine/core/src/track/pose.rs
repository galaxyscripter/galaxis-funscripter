//! Follows a part that tilts, turns away and gets covered. Its place, tilt and size go with the
//! motion from frame to frame, and are put right against its looks: each look is a set of small
//! patches, compared at the place, tilt and size it would have now. The better part of the
//! patches decides, so a hand over half of it does no harm.

use super::dots::Dots;
use super::fit::Motion;
use super::flow::{corners_at, follow_checked, Level, Pt, Pyramid, Rect};
use super::follow::{Look, Step};
use super::follower::{PartFollower, Seed};
use super::net::Net;
use super::plan::{inside, Kind};
use super::region::{dominant, Region, SPLIT};
use std::collections::VecDeque;

/// Patches across a look, and samples across a patch.
const G: usize = 5;
const T: usize = 9;
const N: usize = T * T;
/// Share of the patches that decides.
const BEST: f32 = 0.6;
/// A look must match at least this well to be believed.
const GOOD: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub c: Pt,
    pub rot: f32,
    /// Size against the box it was drawn with.
    pub sx: f32,
    pub sy: f32,
}

/// How far base and tip may turn from the line between them, as they are followed. Held tighter,
/// a tip that slips aside turns with the line it bends, and then fits there.
const LIES: f32 = 0.35;

/// How much the dots say about where it is, when all of them can be seen.
const DOTS_SAY: f32 = 0.6;

/// Any tilt.
const ANY: (f32, f32) = (f32::NEG_INFINITY, f32::INFINITY);

/// Sizes it can have.
#[derive(Debug, Clone, Copy)]
struct Limits {
    x: (f32, f32),
    y: (f32, f32),
    /// Tilts allowed.
    rot: (f32, f32),
}

impl Limits {
    fn fits(&self, p: &Pose) -> bool {
        (self.x.0..=self.x.1).contains(&p.sx)
            && (self.y.0..=self.y.1).contains(&p.sy)
            && (self.rot.0..=self.rot.1).contains(&p.rot)
    }

    fn keep(&self, p: Pose) -> Pose {
        Pose {
            sx: p.sx.clamp(self.x.0, self.x.1),
            sy: p.sy.clamp(self.y.0, self.y.1),
            rot: p.rot.clamp(self.rot.0, self.rot.1),
            ..p
        }
    }
}

#[derive(Debug, Clone)]
struct Cell {
    /// Within the box, −0.5…0.5.
    at: Pt,
    /// Zero mean, length one; none = nothing to see there.
    t: Option<Vec<f32>>,
    weight: f32,
}

/// One look of a part.
#[derive(Debug, Clone)]
pub struct View {
    pose: Pose,
    size: (f32, f32),
    cells: Vec<Cell>,
    /// Share of the patches that decides.
    best: f32,
    /// Samples this far apart (pixels).
    step: f32,
}

fn sample(l: &Level, x: f32, y: f32) -> f32 {
    let x = x.clamp(0.0, l.w as f32 - 1.01);
    let y = y.clamp(0.0, l.h as f32 - 1.01);
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = (x - i as f32, y - j as f32);
    let k = j * l.w + i;
    let a = l.px[k] + (l.px[k + 1] - l.px[k]) * fx;
    let b = l.px[k + l.w] + (l.px[k + l.w + 1] - l.px[k + l.w]) * fx;
    a + (b - a) * fy
}

/// A patch of the picture under a pose. None = outside the picture.
fn take(f: &Pyramid, p: &Pose, size: (f32, f32), at: Pt, step: f32) -> Option<[f32; N]> {
    let level = usize::from(step >= 1.6);
    let l = &f.levels[level];
    let k = 1.0 / (1 << level) as f32;
    let off = (k - 1.0) * 0.5;
    let (s, c) = p.rot.sin_cos();
    let place = |x: f32, y: f32| (p.c.0 + x * c - y * s, p.c.1 + x * s + y * c);
    let (mx, my) = (at.0 * size.0 * p.sx, at.1 * size.1 * p.sy);
    let m = place(mx, my);
    if m.0 < 2.0 || m.1 < 2.0 || m.0 > f.w() as f32 - 3.0 || m.1 > f.h() as f32 - 3.0 {
        return None;
    }
    let mut v = [0.0f32; N];
    let mut sum = 0.0;
    for j in 0..T {
        for i in 0..T {
            let q = place(
                mx + (i as f32 - 4.0) * step * p.sx,
                my + (j as f32 - 4.0) * step * p.sy,
            );
            let x = sample(l, q.0 * k + off, q.1 * k + off);
            v[j * T + i] = x;
            sum += x;
        }
    }
    let mean = sum / N as f32;
    let mut len = 0.0;
    for x in &mut v {
        *x -= mean;
        len += *x * *x;
    }
    let len = len.sqrt();
    // Flat: nothing to compare.
    if len < 3.0 * T as f32 {
        return None;
    }
    for x in &mut v {
        *x /= len;
    }
    Some(v)
}

/// The small patch of the picture around a spot, as it lies.
pub(super) fn patch(f: &Pyramid, p: &Pose) -> Option<Vec<f32>> {
    take(f, p, (1.0, 1.0), (0.0, 0.0), 1.2).map(|v| v.to_vec())
}

impl View {
    /// A line from base to tip, `full` long when it isn't foreshortened: patches all along it.
    pub fn line(f: &Pyramid, base: Pt, tip: Pt, full: f32) -> View {
        let (x, y) = (tip.0 - base.0, tip.1 - base.1);
        let l = x.hypot(y).max(6.0);
        let pose = Pose {
            c: base,
            rot: y.atan2(x),
            sx: 1.0,
            sy: 1.0,
        };
        let mut spots = Vec::new();
        for i in 0..11 {
            for j in -1..=1 {
                spots.push(((0.02 + 0.096 * i as f32, 0.07 * j as f32), 1.0));
            }
        }
        let mut v = View::of(f, pose, (l, full), spots, (full * 0.028).clamp(1.0, 2.4));
        // A hand covers a good half of it: less has to be seen.
        v.best = 0.42;
        v
    }

    pub fn new(f: &Pyramid, r: Rect, rot: f32, dots: &[Pt], outline: &[Pt]) -> View {
        View::at(
            f,
            Pose {
                c: r.centre(),
                rot,
                sx: 1.0,
                sy: 1.0,
            },
            (r.w, r.h),
            dots,
            outline,
        )
    }

    fn at(f: &Pyramid, pose: Pose, size: (f32, f32), dots: &[Pt], outline: &[Pt]) -> View {
        let step = (size.0.min(size.1) / (G * T) as f32 * 1.8).clamp(1.0, 2.6);
        let mut spots: Vec<(Pt, f32)> = (0..G * G)
            .map(|k| {
                let g = |i: usize| (i as f32 - 2.0) * 0.2;
                ((g(k % G), g(k / G)), 1.0)
            })
            // The corners of the box are mostly what is behind.
            .filter(|(p, _)| p.0.hypot(p.1) < 0.5 || outline.len() > 2)
            .filter(|(p, _)| inside(outline, *p))
            .collect();
        spots.extend(dots.iter().map(|d| (*d, 2.0)));
        View::of(f, pose, size, spots, step)
    }

    fn of(f: &Pyramid, pose: Pose, size: (f32, f32), spots: Vec<(Pt, f32)>, step: f32) -> View {
        View {
            pose,
            size,
            step,
            best: BEST,
            cells: spots
                .into_iter()
                .map(|(at, weight)| Cell {
                    at,
                    t: take(f, &pose, size, at, step).map(|v| v.to_vec()),
                    weight,
                })
                .collect(),
        }
    }

    /// Forgets what of it can't be seen: what is nearest to a hidden dot, and what is under other
    /// parts. Something always stays.
    pub fn without(&mut self, r: Rect, rot: f32, dots: &[Pt], hid: u16, over: &[Rect]) {
        let (s, c) = rot.sin_cos();
        let m = r.centre();
        let gone: Vec<bool> = self
            .cells
            .iter()
            .map(|x| {
                let near = dots
                    .iter()
                    .enumerate()
                    .min_by(|a, b| {
                        let d = |p: &Pt| (p.0 - x.at.0).hypot(p.1 - x.at.1);
                        d(a.1).total_cmp(&d(b.1))
                    })
                    .is_some_and(|(i, _)| hid >> i.min(15) & 1 == 1);
                let (u, v) = (x.at.0 * r.w, x.at.1 * r.h);
                let q = (m.0 + u * c - v * s, m.1 + u * s + v * c);
                near || hid == 0 && over.iter().any(|r| r.contains(q, 0.0))
            })
            .collect();
        if gone.iter().filter(|g| !**g).count() < 4 {
            return;
        }
        for (x, g) in self.cells.iter_mut().zip(gone) {
            if g {
                x.t = None;
            }
        }
    }

    /// How well every patch matches under a pose of this look's own box.
    fn each(&self, f: &Pyramid, p: &Pose, avoid: &[Rect], every: usize) -> Vec<(Option<f32>, f32)> {
        let (s, c) = p.rot.sin_cos();
        self.cells
            .iter()
            .step_by(every)
            .map(|x| {
                let Some(t) = &x.t else { return (None, 0.0) };
                let (u, v) = (x.at.0 * self.size.0 * p.sx, x.at.1 * self.size.1 * p.sy);
                let q = (p.c.0 + u * c - v * s, p.c.1 + u * s + v * c);
                if avoid.iter().any(|r| r.contains(q, 1.0)) {
                    return (None, 0.0);
                }
                let m = take(f, p, self.size, x.at, self.step)
                    .map(|v| v.iter().zip(t).map(|(a, b)| a * b).sum::<f32>());
                (Some(m.unwrap_or(0.0)), x.weight)
            })
            .collect()
    }

    /// The better part of the patches.
    fn score(&self, f: &Pyramid, p: &Pose, avoid: &[Rect], every: usize) -> f32 {
        let mut v: Vec<(f32, f32)> = self
            .each(f, p, avoid, every)
            .into_iter()
            .filter_map(|(s, w)| Some((s?, w)))
            .collect();
        if v.len() < 4 {
            return -1.0;
        }
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        let all: f32 = v.iter().map(|x| x.1).sum();
        let (mut sum, mut w) = (0.0, 0.0);
        for (s, k) in v {
            if w >= all * self.best {
                break;
            }
            sum += s * k;
            w += k;
        }
        sum / w.max(1e-3)
    }

    /// The best pose near `p`, by trying a little of everything, ever finer.
    fn align(
        &self,
        f: &Pyramid,
        p: Pose,
        avoid: &[Rect],
        mut step: f32,
        lim: &Limits,
    ) -> (Pose, f32) {
        let p = lim.keep(p);
        let mut best = (p, self.score(f, &p, avoid, 1));
        let size = self.size.0.max(self.size.1).max(16.0);
        while step > 0.3 {
            let turn = step / size * 1.6;
            let mut moved = true;
            let mut rounds = 0;
            while moved && rounds < 4 {
                moved = false;
                rounds += 1;
                for k in 0..10 {
                    let mut q = best.0;
                    match k {
                        0 => q.c.0 += step,
                        1 => q.c.0 -= step,
                        2 => q.c.1 += step,
                        3 => q.c.1 -= step,
                        4 => q.rot += turn,
                        5 => q.rot -= turn,
                        6 => q.sx *= 1.0 + turn,
                        7 => q.sx /= 1.0 + turn,
                        8 => q.sy *= 1.0 + turn,
                        _ => q.sy /= 1.0 + turn,
                    }
                    if !lim.fits(&q) {
                        continue;
                    }
                    let s = self.score(f, &q, avoid, 1);
                    if s > best.1 + 0.002 {
                        best = (q, s);
                        moved = true;
                    }
                }
            }
            step *= 0.5;
        }
        best
    }

    /// Looks for it around `p`: anywhere within reach, at a few tilts and sizes.
    fn search(
        &self,
        f: &Pyramid,
        p: Pose,
        reach: f32,
        avoid: &[Rect],
        lim: &Limits,
    ) -> (Pose, f32) {
        let grid = (self.step * 3.0).max(3.0);
        let n = ((reach / grid).ceil() as i32).min(28);
        let mut top: Vec<(Pose, f32)> = Vec::new();
        for rot in [0.0, -0.3, 0.3, -0.6, 0.6] {
            for j in -n..=n {
                for i in -n..=n {
                    let q = Pose {
                        c: (p.c.0 + i as f32 * grid, p.c.1 + j as f32 * grid),
                        rot: p.rot + rot,
                        ..p
                    };
                    let s = self.score(f, &q, avoid, 3);
                    if top.len() < 5 || s > top[top.len() - 1].1 {
                        top.push((q, s));
                        top.sort_by(|a, b| b.1.total_cmp(&a.1));
                        top.truncate(5);
                    }
                }
            }
        }
        top.into_iter()
            .map(|(q, _)| self.align(f, q, avoid, grid, lim))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((p, -1.0))
    }
}

pub struct PoseFollower {
    /// Measures the motion: soft and forgiving, where the pose is exact. (On real skin the motion
    /// of a box that stays about where it was drawn matches hand-made scripts best.)
    soft: Region,
    pose: Pose,
    size: (f32, f32),
    dots: Vec<Pt>,
    outline: Vec<Pt>,
    /// Its dots at the person's points.
    marks: Vec<Vec<Option<Vec<f32>>>>,
    net: Option<Net>,
    hid: u16,
    model: Option<(Vec<Pt>, Pt)>,
    face: bool,
    /// How it was last told to be turned.
    turn: [f32; 2],
    kind: Kind,
    spots: Option<Dots>,
    /// With dots found on it as well, up to this many.
    extra: usize,
    /// It is a line from base to tip: the pose's place is the base, its width the length.
    line: bool,
    /// How much larger the picture has become since it was placed.
    zoom: f32,
    moved: Pt,
    /// Every pose of the last run.
    pub poses: Vec<Pose>,
    views: Vec<View>,
    /// Looks of its own, the rest were picked up on the way.
    own: usize,
    nots: Vec<View>,
    /// How its place looks while something is in front of it.
    covers: Vec<View>,
    /// It is known to be covered: the person said so, or it looks like then.
    told: bool,
    looks: Vec<Look>,
    home: Pt,
    /// Where it was placed by hand.
    put: Pt,
    /// It is away once less than this of it is in the picture; below 0 = not told yet.
    shown_at: f32,
    stays: bool,
    /// Which way it lies, when that is known from elsewhere.
    lies: Option<f32>,
    away: bool,
    /// Since how many frames it is covered.
    covered: Option<usize>,
    /// Covered beyond doubt: otherwise it is only held in place, and motion still counts.
    sure: bool,
    doubts: u32,
    seen: f32,
    /// How well it usually matches.
    usual: f32,
    hide: u16,
    /// How it moved lately, pixels a frame, and for how long it has only been guessed.
    speed: Pt,
    guess: usize,
    /// Frames since a look was picked up.
    since: usize,
    /// Where it has been on the whole, lately.
    usually: Pose,
    /// Poses that were believed, lately.
    trail: VecDeque<Pose>,
    now: usize,
}

impl PoseFollower {
    pub fn new(s: &Seed) -> PoseFollower {
        let mut x = PoseFollower {
            soft: Region::seeded(s),
            pose: Pose {
                c: s.rect.centre(),
                rot: s.rot,
                sx: 1.0,
                sy: 1.0,
            },
            size: (s.rect.w, s.rect.h),
            dots: s.dots.clone(),
            outline: s.outline.clone(),
            marks: Vec::new(),
            net: None,
            hid: s.hid,
            model: s.model.clone(),
            face: s.face,
            turn: [0.0; 2],
            kind: s.kind,
            spots: None,
            // (Others got worse with dots they weren't given.)
            extra: if s.kind == Kind::Base { 12 } else { 0 },
            line: false,
            zoom: 1.0,
            moved: (0.0, 0.0),
            poses: Vec::new(),
            views: Vec::new(),
            own: 0,
            nots: Vec::new(),
            covers: Vec::new(),
            told: s.covered,
            looks: Vec::new(),
            home: s.rect.centre(),
            put: s.rect.centre(),
            shown_at: -1.0,
            stays: s.stays,
            lies: None,
            away: false,
            covered: s.covered.then_some(0),
            sure: false,
            doubts: 0,
            seen: 0.8,
            usual: 0.8,
            hide: 0,
            speed: (0.0, 0.0),
            guess: 0,
            since: 0,
            usually: Pose {
                c: s.rect.centre(),
                rot: s.rot,
                sx: 1.0,
                sy: 1.0,
            },
            trail: VecDeque::new(),
            now: 0,
        };
        x.learn(s);
        x
    }

    /// Base and tip as one thing. `full`: how long it is when it isn't foreshortened.
    pub fn line(base: Pt, tip: Pt, full: f32, views: Vec<View>) -> PoseFollower {
        let (x, y) = (tip.0 - base.0, tip.1 - base.1);
        let full = full.max(x.hypot(y)).max(6.0);
        let r = Rect {
            x: base.0 - full / 2.0,
            y: base.1 - full / 2.0,
            w: full,
            h: full,
        };
        let mut f = PoseFollower::new(&Seed::bare(r));
        f.pose.rot = y.atan2(x);
        f.pose.sx = x.hypot(y) / full;
        f.line = true;
        f.usually = f.pose;
        f.stays = true;
        f.own = views.len();
        f.views = views;
        f
    }

    /// A point of it: exactly there from now on, with what was learnt on the way kept.
    pub fn line_at(&mut self, base: Pt, tip: Pt) {
        let (x, y) = (tip.0 - base.0, tip.1 - base.1);
        let l = x.hypot(y);
        if l > self.size.0 * self.zoom {
            self.zoom = l / self.size.0;
        }
        self.pose = Pose {
            c: base,
            rot: y.atan2(x),
            sx: l / self.size.0,
            sy: self.zoom,
        };
        self.usually = self.pose;
        self.covered = None;
        self.doubts = 0;
        self.trail.clear();
    }

    /// Where its tip is at a pose.
    pub fn tip(&self, p: &Pose) -> Pt {
        let (s, c) = p.rot.sin_cos();
        let l = self.size.0 * p.sx;
        (p.c.0 + l * c, p.c.1 + l * s)
    }

    pub fn net(&self) -> Option<&Net> {
        self.net.as_ref()
    }

    /// Where each dot is by itself, and whether it can be seen.
    pub fn dots_now(&self) -> Vec<(Pt, bool)> {
        self.spots
            .iter()
            .flat_map(|d| d.all.iter().take(d.own).map(|d| (d.p, d.there)))
            .collect()
    }

    pub fn lie_now(&self) -> Option<super::solid::Lie> {
        self.spots.as_ref().and_then(|d| d.lie)
    }

    pub fn pose(&self) -> Pose {
        self.pose
    }

    pub fn is_covered(&self) -> bool {
        self.covered.is_some()
    }

    /// The picture got larger by this factor, and everything moved by this much.
    pub fn carry(&mut self, zoom: f32, d: Pt) {
        self.zoom = (self.zoom * zoom).clamp(0.3, 3.0);
        self.moved = d;
        self.usually.c.0 += d.0;
        self.usually.c.1 += d.1;
        if self.covered.is_some() {
            self.pose.c.0 += d.0;
            self.pose.c.1 += d.1;
        }
    }

    /// What a head can do: from one frame to the next it turns and grows only so much, and it is
    /// never upside down.
    fn possible(&self, was: &Pose, fps: f32) -> Pose {
        // (Hands, the tip and the base were followed worse with limits like these.)
        let (turn, grow, most) = (3.0f32, 1.2f32, 1.9f32);
        let k = 1.0 / fps.max(5.0);
        let (t, g) = (turn * k, (grow * k).exp());
        Pose {
            rot: self
                .pose
                .rot
                .clamp(was.rot - t, was.rot + t)
                .clamp(-most, most),
            sx: self.pose.sx.clamp(was.sx / g, was.sx * g),
            sy: self.pose.sy.clamp(was.sy / g, was.sy * g),
            ..self.pose
        }
    }

    fn limits(&self) -> Limits {
        if self.line {
            // Its width only changes with the zoom, and it never looks longer than it is.
            Limits {
                x: (0.12, self.zoom * 1.04),
                y: (self.zoom * 0.94, self.zoom * 1.06),
                rot: ANY,
            }
        } else {
            Limits {
                x: (0.4, 2.2),
                y: (0.4, 2.2),
                rot: self.lies.map_or(ANY, |a| (a - LIES, a + LIES)),
            }
        }
    }

    fn limits_for(&self, v: &View) -> Limits {
        let l = self.limits();
        let (a, b) = (self.size.0 / v.size.0, self.size.1 / v.size.1);
        Limits {
            x: (l.x.0 * a, l.x.1 * a),
            y: (l.y.0 * b, l.y.1 * b),
            rot: l.rot,
        }
    }

    fn learn(&mut self, s: &Seed) {
        self.views = s.looks.iter().map(|l| l.view.clone()).collect();
        self.own = self.views.len();
        self.nots = s.nots.iter().map(|l| l.view.clone()).collect();
        self.covers = s.covers.iter().map(|l| l.view.clone()).collect();
        self.looks = s.looks.iter().map(|l| l.look.clone()).collect();
        self.dots.clone_from(&s.dots);
        self.outline.clone_from(&s.outline);
        self.marks = s
            .looks
            .iter()
            .map(|l| l.dots.clone())
            .filter(|d| !d.is_empty())
            .collect();
        self.model.clone_from(&s.model);
        self.hid = s.hid;
        self.face = s.face;
    }

    /// A pose of mine as a look's own box has it: the two may have been drawn differently.
    fn as_view(&self, v: &View, p: &Pose) -> Pose {
        Pose {
            sx: p.sx * self.size.0 / v.size.0,
            sy: p.sy * self.size.1 / v.size.1,
            ..*p
        }
    }

    fn from_view(&self, v: &View, p: &Pose) -> Pose {
        Pose {
            sx: p.sx * v.size.0 / self.size.0,
            sy: p.sy * v.size.1 / self.size.1,
            ..*p
        }
    }

    /// The two looks most like this pose, and the first.
    fn likely(&self, f: &Pyramid, avoid: &[Rect]) -> Vec<usize> {
        let far = |v: &View| {
            let p = self.as_view(v, &self.pose);
            (p.rot - v.pose.rot).abs() * 1.5
                + (p.sx / v.pose.sx).ln().abs()
                + (p.sy / v.pose.sy).ln().abs()
        };
        let mut k: Vec<usize> = (0..self.views.len()).collect();
        k.sort_by(|a, b| far(&self.views[*a]).total_cmp(&far(&self.views[*b])));
        // Those nearest in tilt and size, and of all the others whichever look most like what is
        // there now.
        // (Base and tip were followed less well so: most of their looks are half covered.)
        if self.stays {
            k.truncate(3);
        } else if k.len() > 3 {
            let rest = k.split_off(2);
            let mut rest: Vec<(usize, f32)> = rest
                .into_iter()
                .map(|i| {
                    let v = &self.views[i];
                    (i, v.score(f, &self.as_view(v, &self.pose), avoid, 2))
                })
                .collect();
            rest.sort_by(|a, b| b.1.total_cmp(&a.1));
            k.extend(rest.into_iter().take(2).map(|x| x.0));
        }
        k
    }

    /// What a place costs that is far from where it has been: something alike can be anywhere.
    fn odd(&self, p: &Pose) -> f32 {
        let far = |a: Pt, b: Pt| (a.0 - b.0).hypot(a.1 - b.1);
        if self.line {
            let q = &self.usually;
            let l = self.size.0.max(8.0);
            0.9 * far(p.c, q.c) / l + 0.2 * far(self.tip(p), self.tip(q)) / l
        } else {
            let k = if self.stays { 0.5 } else { 0.13 };
            k * far(p.c, self.usually.c) / self.size.0.max(self.size.1)
        }
    }

    /// How much the place looks like it does while it is covered.
    fn covering(&self, f: &Pyramid, p: &Pose) -> f32 {
        self.covers
            .iter()
            .map(|v| v.score(f, &self.as_view(v, p), &[], 1))
            .fold(-1.0, f32::max)
    }

    fn mistaken(&self, f: &Pyramid, p: &Pose, score: f32) -> bool {
        self.nots.iter().any(|v| {
            let q = self.as_view(v, p);
            v.score(f, &q, &[], 1) > score + 0.04
        })
    }

    /// Puts the pose right against the looks. How well the best one matches, and whether it was
    /// believed.
    fn correct(&mut self, f: &Pyramid, avoid: &[Rect], step: f32) -> (f32, bool) {
        let mut best: Option<(usize, Pose, f32)> = None;
        for k in self.likely(f, avoid) {
            let v = &self.views[k];
            let (q, s) = v.align(
                f,
                self.as_view(v, &self.pose),
                avoid,
                step,
                &self.limits_for(v),
            );
            // One of its own is worth a little more than one picked up on the way.
            let worth = s + if k < self.own { 0.03 } else { 0.0 };
            if best.is_none_or(|b| worth > b.2 + if b.0 < self.own { 0.03 } else { 0.0 }) {
                best = Some((k, self.from_view(v, &q), s));
            }
        }
        let Some((k, q, s)) = best else {
            return (1.0, true);
        };
        // A line stays as it is unless another place clearly explains the picture better: with
        // half of it covered, many places explain the rest about as well.
        let stay = if self.stays {
            let v = &self.views[k];
            v.score(f, &self.as_view(v, &self.pose), avoid, 1)
        } else {
            -1.0
        };
        let (q, s) = if self.stays && s - self.odd(&q) < stay - self.odd(&self.pose) + 0.04 {
            (self.pose, stay)
        } else {
            (q, s)
        };
        let need = GOOD.max(self.usual - 0.24);
        let ok =
            s - if self.stays { self.odd(&q) } else { 0.0 } >= need && !self.mistaken(f, &q, s);
        if !ok {
            return (s, false);
        }
        let v = &self.views[k];
        let each = v.each(f, &self.as_view(v, &q), avoid, 1);
        // What of it can't be seen, on the 3×3 grid the rest of the tracker uses.
        let mut sum = [(0.0f32, 0.0f32); SPLIT * SPLIT];
        let mut hidden = 0.0;
        let mut all = 0.0;
        for (c, (x, _)) in v.cells.iter().zip(&each) {
            let g = |a: f32| ((a + 0.5) * SPLIT as f32).clamp(0.0, SPLIT as f32 - 1.0) as usize;
            let i = g(c.at.1) * SPLIT + g(c.at.0);
            let gone = match x {
                Some(s) => f32::from(u8::from(*s < s.max(0.0).min(0.25)))
                    .max(f32::from(u8::from(*s < 0.25))),
                None if c.t.is_some() => 1.0,
                None => continue,
            };
            sum[i].0 += gone;
            sum[i].1 += 1.0;
            hidden += gone;
            all += 1.0;
        }
        self.hide = 0;
        for (i, s) in sum.iter().enumerate() {
            if s.1 > 0.0 && s.0 / s.1 > 0.6 {
                self.hide |= 1 << i;
            }
        }
        // It moves slowly by itself (the camera is in already): what slides up and down it pulls
        // at every stroke, and that isn't it.
        let o = self.pose;
        let q = if self.line {
            let ease = |a: f32, b: f32| a + (b - a) * 0.3;
            Pose {
                c: (ease(o.c.0, q.c.0), ease(o.c.1, q.c.1)),
                rot: ease(o.rot, q.rot),
                sx: ease(o.sx, q.sx),
                sy: ease(o.sy, q.sy),
            }
        } else {
            q
        };
        self.pose = q;
        let rate = if self.stays { 0.02 } else { 0.06 };
        let (u, k) = (&mut self.usually, rate);
        u.c.0 += (q.c.0 - u.c.0) * k;
        u.c.1 += (q.c.1 - u.c.1) * k;
        u.rot += (q.rot - u.rot) * k;
        u.sx += (q.sx - u.sx) * k;
        u.sy += (q.sy - u.sy) * k;
        if hidden < all * 0.25 {
            self.usual += (s - self.usual) * 0.08;
            self.usual = self.usual.clamp(0.55, 0.92);
        }
        // It has turned: remember how it looks now, while it is certain that this is it.
        let fresh = self.views.len() < self.own + 8;
        let own = || {
            self.views[..self.own.min(self.views.len())]
                .iter()
                .map(|v| v.score(f, &self.as_view(v, &q), avoid, 1))
                .fold(-1.0, f32::max)
        };
        // Never far from a look of its own: what is picked up can't lead on to something else.
        if !self.line
            && hidden < all * 0.08
            && s < 0.78
            && s > 0.6
            && self.since > 10
            && own() > 0.5
        {
            let v = match self.line {
                true => {
                    let spots = v.cells.iter().map(|c| (c.at, c.weight)).collect();
                    View {
                        best: v.best,
                        ..View::of(
                            f,
                            Pose {
                                sx: 1.0,
                                sy: 1.0,
                                ..q
                            },
                            (self.size.0 * q.sx, self.size.1 * q.sy),
                            spots,
                            v.step,
                        )
                    }
                }
                false => View::at(f, q, self.size, &self.dots, &self.outline),
            };
            if fresh {
                self.views.push(v);
            } else {
                self.views.remove(self.own);
                self.views.push(v);
            }
            self.since = 0;
        }
        (s, true)
    }

    fn box_of(&self, p: &Pose) -> Rect {
        let (w, h) = (self.size.0 * p.sx, self.size.1 * p.sy);
        Rect {
            x: p.c.0 - w / 2.0,
            y: p.c.1 - h / 2.0,
            w,
            h,
        }
    }

    /// The box as it was drawn, at a pose.
    fn shown(&self, p: &Pose) -> Rect {
        self.box_of(p)
    }

    /// A point has none.
    fn tilt(&self) -> f32 {
        if self.line {
            0.0
        } else {
            self.pose.rot
        }
    }

    /// Where its motion is measured.
    fn area(&self) -> Rect {
        if !self.line {
            return self.box_of(&self.pose);
        }
        let p = &self.pose;
        let (s, c) = p.rot.sin_cos();
        let q = (
            p.c.0 + self.size.0 * p.sx * c,
            p.c.1 + self.size.0 * p.sx * s,
        );
        let m = self.size.1 * 0.09 * p.sy;
        let (x, y) = (p.c.0.min(q.0) - m, p.c.1.min(q.1) - m);
        Rect {
            x,
            y,
            w: (p.c.0 - q.0).abs() + 2.0 * m,
            h: (p.c.1 - q.1).abs() + 2.0 * m,
        }
    }

    fn inside(&self, w: f32, h: f32) -> f32 {
        let r = self.box_of(&self.pose);
        let span = |a: f32, l: f32, m: f32| ((a + l).min(m) - a.max(0.0)).max(0.0) / l;
        span(r.x, r.w, w) * span(r.y, r.h, h)
    }

    fn go(&mut self, frames: &[Pyramid], fps: f32, avoid: &[Vec<Rect>]) -> Vec<Step> {
        let (w, h) = (frames[0].w() as f32, frames[0].h() as f32);
        let check = if self.line {
            1
        } else {
            ((fps * 0.1) as usize).max(2)
        };
        let every = ((fps * 0.1) as usize).max(2);
        if self.shown_at < 0.0 {
            // Placed half outside, that is how it is: it isn't gone because of that.
            self.shown_at = (self.inside(w, h) * 0.7).min(0.4);
        }
        let none: Vec<Rect> = Vec::new();
        let mut out: Vec<Step> = Vec::with_capacity(frames.len());
        self.poses.clear();
        for k in 1..frames.len() {
            self.now += 1;
            self.since += 1;
            let (a, b) = (&frames[k - 1], &frames[k]);
            let out_of = avoid.get(k).unwrap_or(&none);
            if !self.away && !self.stays && self.inside(w, h) < self.shown_at {
                self.away = true;
                self.covered = None;
            }
            if self.away {
                if self.now % (check * 3) == 0 {
                    let found = self
                        .looks
                        .iter()
                        .filter_map(|l| l.find(b))
                        .max_by(|x, y| x.1.total_cmp(&y.1));
                    if let Some((r, _)) = found.filter(|x| x.1 >= 0.68) {
                        self.pose = Pose {
                            c: r.centre(),
                            ..self.pose
                        };
                        let was = self.pose;
                        let (s, ok) = self.correct(b, out_of, 5.0);
                        self.away = !(ok && s > 0.6);
                        if self.away {
                            self.pose = was;
                        }
                    }
                }
                out.push(Step::default());
                continue;
            }
            if let Some(since) = self.covered {
                let late = self.now - since;
                if late % every == 0 {
                    let size = self.size.0.max(self.size.1);
                    let reach = size * (0.35 + 0.5 * late as f32 / fps).min(1.1);
                    let p = self.pose;
                    let mut best: Option<(Pose, f32)> = None;
                    for k in self
                        .likely(b, out_of)
                        .into_iter()
                        .filter(|k| *k < self.own.max(1))
                        .take(2)
                    {
                        let v = &self.views[k];
                        let (q, s) =
                            v.search(b, self.as_view(v, &p), reach, out_of, &self.limits_for(v));
                        let q = self.from_view(v, &q);
                        let s = s - self.odd(&q);
                        if best.is_none_or(|b| s > b.1) {
                            best = Some((q, s));
                        }
                    }
                    if let Some((q, s)) = best {
                        let need = (self.usual - 0.17).clamp(0.54, 0.72);
                        if s >= need && !self.mistaken(b, &q, s) && self.covering(b, &q) < s + 0.04
                        {
                            self.pose = q;
                            self.covered = None;
                            self.told = false;
                            self.doubts = 0;
                            self.hide = 0;
                            if let Some(n) = self.net.as_mut() {
                                n.lost();
                            }
                            if let Some(d) = self.spots.as_mut().filter(|_| !self.line) {
                                d.back_at(&q);
                            }
                            self.trail.clear();
                            self.seen = s;
                        }
                    }
                }
                if self.covered.is_some() {
                    self.poses.push(self.pose);
                    out.push(Step {
                        rect: Some(self.shown(&self.pose)),
                        rot: self.tilt(),
                        hide: if self.sure { super::cover::ALL } else { 0 },
                        // Covered: none of them.
                        dots: super::dots::KNOWN,
                        turn: self.turn,
                        ..Step::default()
                    });
                    continue;
                }
            }
            // With the motion.
            let r = self.area();
            let mut skip: Vec<Rect> = avoid.get(k - 1).unwrap_or(&none).clone();
            skip.extend(
                (0..super::cover::PATCHES)
                    .filter(|i| self.hide >> i & 1 == 1)
                    .map(|i| super::cover::patch_rect(r, i)),
            );
            // A line goes by its looks alone: what slides along it would take it along.
            let pts = if self.line {
                Vec::new()
            } else {
                let (s, c) = self.pose.rot.sin_cos();
                let (p, size) = (self.pose, self.size);
                corners_at(a, r, 8, &skip, &[], 12.0)
                    .into_iter()
                    .filter(|q| {
                        let (x, y) = (q.0 - p.c.0, q.1 - p.c.1);
                        let u = (x * c + y * s) / (size.0 * p.sx);
                        inside(&self.outline, (u, (-x * s + y * c) / (size.1 * p.sy)))
                    })
                    .collect()
            };
            let pairs: Vec<(Pt, Pt)> = pts
                .iter()
                .filter_map(|p| follow_checked(a, b, *p).map(|q| (*p, q)))
                .collect();
            // A point that stays is easily carried off by what slides over it: only looks move it.
            let pairs = if self.stays && !self.line {
                Vec::new()
            } else {
                pairs
            };
            let m = dominant(&pairs, r.centre(), (r.w, r.h)).map(|m| {
                // As it moves the point itself, which isn't the middle of what was measured.
                let d = m.at(r.centre(), self.pose.c);
                Motion {
                    dx: d.0,
                    dy: d.1,
                    ..m
                }
            });
            if self.stays {
                self.pose.c.0 += self.moved.0;
                self.pose.c.1 += self.moved.1;
            }
            // What seems hidden isn't trusted to move the box; what it does is still measured.
            let mut step = Step::default();
            let before_move = self.pose.c;
            let started = self.pose;
            // Too fast or too blurred to follow from frame to frame: it goes on as it was going,
            // and its looks say at once where it really is.
            let lost = !self.stays && (m.is_none() || m.is_some_and(|m| m.agree < 0.25));
            let fast = self.speed.0.hypot(self.speed.1) > 0.06 * self.size.0.min(self.size.1);
            if lost {
                self.pose.c.0 += self.speed.0;
                self.pose.c.1 += self.speed.1;
                self.guess += 1;
            } else {
                self.guess = 0;
            }
            let m = if lost { None } else { m };
            if let Some(m) = m {
                let found = pairs.len() as f32 / pts.len().max(1) as f32;
                step.q =
                    (m.agree / 0.6).min(1.0) * (pairs.len() as f32 / 12.0).min(1.0) * found.sqrt();
                step.m = m;
                self.pose.c.0 += m.dx;
                self.pose.c.1 += m.dy;
                if m.agree > 0.45 && pairs.len() >= 10 {
                    self.pose.rot += m.rot;
                    self.pose.sx *= (m.scale - m.stretch).clamp(-0.06, 0.06).exp();
                    self.pose.sy *= (m.scale + m.stretch).clamp(-0.06, 0.06).exp();
                }
                self.pose = self.limits().keep(self.pose);
            }
            let look_now = self.now % check == 0 || !self.stays && (lost || fast);
            if look_now && !self.views.is_empty() {
                let before = self.pose;
                let before_seen = self.seen;
                let (s, ok) = self.correct(
                    b,
                    out_of,
                    if lost {
                        8.0
                    } else if fast {
                        4.0
                    } else {
                        2.5
                    },
                );
                // It looks as it did when the person said it was covered: that is quicker than
                // waiting for it not to look like itself.
                let over = self.covering(b, &before);
                let ok = ok && !(over > 0.55 && over > s + 0.06);
                if !ok && over > 0.5 && over > s {
                    self.told = true;
                    self.doubts += 1;
                } else if ok {
                    self.told = false;
                }
                self.seen += (s.max(0.0) - self.seen) * 0.4;
                if ok {
                    self.doubts = 0;
                    let k = (fps * 0.6 / check as f32) as usize;
                    self.trail.push_back(self.pose);
                    while self.trail.len() > k.max(3) {
                        self.trail.pop_front();
                    }
                } else {
                    self.pose = before;
                    // Blurred for a moment isn't covered.
                    let blurred = lost && self.guess < (fps * 0.3) as usize;
                    if !blurred && self.now % check == 0 {
                        self.doubts += 1;
                    }
                    if self.doubts >= 2 && (self.told || s < self.usual - 0.2) {
                        // Covered. What took it along in the last moments doesn't count.
                        self.covered = Some(self.now);
                        self.sure = self.line
                            || self.usual > 0.72 && s < self.usual * 0.45 && before_seen > 0.65;
                        if let Some(p) = self.trail.front() {
                            self.pose = *p;
                        }
                        let late = (check * 3).min(out.len());
                        let rect = Some(self.shown(&self.pose));
                        let hide = if self.sure { super::cover::ALL } else { 0 };
                        for s in out.iter_mut().rev().take(late) {
                            if !self.sure {
                                (s.rect, s.rot) = (rect, self.tilt());
                                continue;
                            }
                            *s = Step {
                                rect,
                                rot: self.tilt(),
                                hide: super::cover::ALL,
                                ..Step::default()
                            };
                        }
                        step = Step {
                            hide,
                            m: Motion::default(),
                            ..Step::default()
                        };
                    }
                }
            }
            // (Covered in this very frame: they stay as they are.)
            let spots = match (self.line, self.covered) {
                (false, None) => self.spots.take(),
                // (Base and tip did better starting anew.)
                _ => {
                    if self.stays {
                        self.spots = None;
                    }
                    None
                }
            };
            if let Some(mut spots) = spots {
                if self.now % 12 == 0 && self.seen > 0.6 && spots.seen() >= 3 {
                    spots.grow(a, &self.pose, out_of, 14, |r| {
                        r.0.hypot(r.1) < 0.4 && inside(&self.outline, r)
                    });
                }
                let found = spots.step(a, b, &self.pose, out_of);
                if let Some(q) = found {
                    let share = spots.seen() as f32 / spots.all.len().max(1) as f32;
                    let k = (share * DOTS_SAY).min(DOTS_SAY);
                    let l = |a: f32, b: f32| a + (b - a) * k;
                    self.pose.c = (l(self.pose.c.0, q.c.0), l(self.pose.c.1, q.c.1));
                    if self.lies.is_none() {
                        self.pose.rot = l(self.pose.rot, q.rot);
                    }
                    self.pose = self.limits().keep(self.pose);
                    if share > 0.4 {
                        self.doubts = 0;
                    }
                }
                self.spots = Some(spots);
            }
            if !self.line && self.kind == Kind::Head {
                self.pose = self.possible(&started, fps);
            }
            let d = (self.pose.c.0 - before_move.0, self.pose.c.1 - before_move.1);
            let most = 0.35 * self.size.0.max(self.size.1);
            let l = d.0.hypot(d.1).max(1e-3);
            let k = (most / l).min(1.0);
            self.speed = (
                (self.speed.0 * 0.5 + d.0 * k * 0.5) * if lost { 0.92 } else { 1.0 },
                (self.speed.1 * 0.5 + d.1 * k * 0.5) * if lost { 0.92 } else { 1.0 },
            );
            if self.stays {
                // Past the edge only where it was put there by hand.
                let (x, y) = self.put;
                self.pose.c.0 = self.pose.c.0.clamp(x.min(2.0), x.max(w - 3.0));
                self.pose.c.1 = self.pose.c.1.clamp(y.min(2.0), y.max(h - 3.0));
            }
            if let Some(n) = self.net.as_mut() {
                n.step(a, b, &self.pose, out_of);
            }
            step.rect = Some(self.shown(&self.pose));
            step.rot = self.tilt();
            step.dots = self.spots.as_ref().map_or(0, Dots::bits);
            if let Some(l) = self
                .spots
                .as_ref()
                .filter(|_| !self.line)
                .and_then(|d| d.lie)
            {
                self.turn = [l.yaw, l.nod];
            }
            if let Some(n) = &self.net {
                // The net tells turning to the side far better than single dots.
                if let Some(l) = n.lie {
                    self.turn[0] = l.yaw;
                }
                step.at = n.spots(&self.pose);
                step.dots = n.bits();
            }
            step.turn = self.turn;
            self.poses.push(self.pose);
            out.push(step);
        }
        out
    }
}

impl PartFollower for PoseFollower {
    fn settle(&mut self, f: &Pyramid) {
        if !self.line {
            PartFollower::settle(&mut self.soft, f);
        }
        if self.away || self.covered.is_some() {
            return;
        }
        if self.views.is_empty() {
            let v = View::at(f, self.pose, self.size, &self.dots, &self.outline);
            self.views.push(v);
            self.own = 1;
        }
        if self.spots.is_none() && !self.line {
            let mut d = Dots::new(f, &self.pose, self.size, &self.dots, self.extra, self.kind);
            d.hide(std::mem::take(&mut self.hid));
            let l: Vec<_> = self.marks.iter().collect();
            d.know(&l);
            if let Some((at, size)) = &self.model {
                d.against(at, *size, self.face, &self.pose);
            }
            // (Hands were followed no better with one.)
            if self.kind == Kind::Head && self.dots.len() >= 3 {
                let mut n = Net::new(
                    f,
                    &self.pose,
                    self.size,
                    &self.dots,
                    &self.outline,
                    self.kind,
                );
                if let Some(l) = d.lie {
                    n.start(l);
                }
                self.net = Some(n);
            }
            self.spots = Some(d);
        }
        self.home.0 += (self.pose.c.0 - self.home.0) * 0.5;
        self.home.1 += (self.pose.c.1 - self.home.1) * 0.5;
    }

    fn run(&mut self, frames: &[Pyramid], fps: f32, avoid: &[Vec<Rect>]) -> Vec<Step> {
        let mut steps = self.go(frames, fps, avoid);
        if self.line {
            return steps;
        }
        let soft = PartFollower::run(&mut self.soft, frames, fps, avoid);
        for (s, m) in steps.iter_mut().zip(soft) {
            (s.m, s.q, s.hide) = (m.m, m.q, m.hide);
            s.rect = s.rect.or(m.rect);
        }
        steps
    }

    fn put_right(&mut self, s: &Seed) -> bool {
        let (a, b) = (self.pose.c, s.rect.centre());
        if self.away
            || self.covered.is_some()
            || s.covered
            || (a.0 - b.0).abs() > s.rect.w * 0.25
            || (a.1 - b.1).abs() > s.rect.h * 0.25
        {
            return false;
        }
        if !PartFollower::put_right(&mut self.soft, s) {
            self.soft = Region::seeded(s);
        }
        self.size = (s.rect.w, s.rect.h);
        self.pose = Pose {
            c: b,
            rot: s.rot,
            sx: 1.0,
            sy: 1.0,
        };
        self.usually = self.pose;
        self.put = b;
        self.shown_at = -1.0;
        let picked = self.views.split_off(self.own.min(self.views.len()));
        self.learn(s);
        self.views.extend(picked);
        self.trail.clear();
        self.spots = None;
        true
    }

    fn place(&mut self, r: Rect) {
        let c = r.centre();
        self.pose.c = c;
    }

    fn carry(&mut self, zoom: f32, d: Pt) {
        PoseFollower::carry(self, zoom, d);
    }

    fn turn(&mut self, rot: f32) {
        self.lies = Some(rot);
        self.pose.rot = self.pose.rot.clamp(rot - LIES, rot + LIES);
    }

    fn hidden(&self) -> bool {
        self.covered.is_some() && self.told
    }

    fn rect(&self) -> Rect {
        self.shown(&self.pose)
    }

    fn measured(&self) -> Rect {
        if self.line {
            self.area()
        } else {
            self.soft.rect()
        }
    }

    fn parts(&self) -> Vec<Rect> {
        self.soft.parts()
    }

    fn away(&self) -> bool {
        self.away && (self.line || self.soft.away)
    }

    fn seen(&self) -> f32 {
        self.seen
    }
}
