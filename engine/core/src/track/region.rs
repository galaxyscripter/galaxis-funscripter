//! Motion of a region of the picture: what most of it does, softly weighted, without needing
//! the thing inside to be rigid or to stay in one piece. Skin has little texture and bodies
//! bend, so a strict rigid fit loses them; the region's typical movement doesn't.

use super::cover::{patch_rect, Watch, ALL, PATCHES};
use super::fit::Motion;
use super::flow::{corners_at, follow_checked, Pt, Pyramid, Rect};
use super::follow::{Look, Step};
use super::follower::{PartFollower, Seed};
use super::plan::Lock;
use std::collections::VecDeque;

/// Points looked for across a box's width and height, and across a part of one.
const GRID: usize = 8;
const CELL_GRID: usize = 5;
/// A box is cut into this many parts each way.
pub const SPLIT: usize = 3;
/// Corner strength needed: low, because frames are contrast-normalised.
const TEXTURE: f32 = 12.0;
/// A part that went away must match this well to be taken up again.
const BACK: f32 = 0.7;
/// A covered part is waited for this long (s), then whatever is there is taken for it.
const GIVE_UP: f32 = 4.0;
/// The region goes with the motion but is pulled back to its place over about this long (s),
/// so it can't wander off.
const PULL_S: f32 = 1.6;

impl PartFollower for Region {
    fn settle(&mut self, f: &Pyramid) {
        Region::settle(self, f);
    }
    fn run(&mut self, frames: &[Pyramid], fps: f32, avoid: &[Vec<Rect>]) -> Vec<Step> {
        self.advance(frames, fps, false, avoid)
    }
    fn put_right(&mut self, s: &Seed) -> bool {
        if !self.near(s.rect) {
            return false;
        }
        Region::put_right(self, s.rect, s.next, Region::looks_of(s));
        true
    }
    fn place(&mut self, r: Rect) {
        Region::place(self, r);
    }
    fn rect(&self) -> Rect {
        Region::rect(self)
    }
    fn parts(&self) -> Vec<Rect> {
        Region::parts(self)
    }
    fn away(&self) -> bool {
        self.away
    }
    fn seen(&self) -> f32 {
        self.seen
    }
}

/// Weighted fit of translation + similarity + stretch + shear around `c`.
pub fn dominant(pairs: &[(Pt, Pt)], c: Pt, size: Pt) -> Option<Motion> {
    let n = pairs.len();
    if n < 5 {
        return None;
    }
    let med = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let dx = med(pairs.iter().map(|(p, q)| q.0 - p.0).collect());
    let dy = med(pairs.iter().map(|(p, q)| q.1 - p.1).collect());
    let spread = med(pairs
        .iter()
        .map(|(p, q)| (q.0 - p.0 - dx).hypot(q.1 - p.1 - dy))
        .collect());
    let sigma = (1.5 * spread).clamp(0.35, 3.0);
    let mut m = Motion {
        dx,
        dy,
        ..Motion::default()
    };
    let mut agree = 0.0;
    for _ in 0..4 {
        let (mut w0, mut sx, mut sy, mut su, mut sv) = (1e-6f32, 0.0, 0.0, 0.0, 0.0);
        let ws: Vec<f32> = pairs
            .iter()
            .map(|(p, q)| {
                let d = m.at(c, *p);
                let e = (q.0 - p.0 - d.0).hypot(q.1 - p.1 - d.1) / sigma;
                // The middle of the box says more than its edges, which may be background.
                let r = ((p.0 - c.0) / (size.0 * 0.5)).hypot((p.1 - c.1) / (size.1 * 0.5));
                (1.0 / (1.0 + e * e).powi(2)) * (1.15 - 0.5 * r.min(1.4))
            })
            .collect();
        for ((p, q), w) in pairs.iter().zip(&ws) {
            w0 += w;
            sx += w * p.0;
            sy += w * p.1;
            su += w * (q.0 - p.0);
            sv += w * (q.1 - p.1);
        }
        let (mx, my, mu, mv) = (sx / w0, sy / w0, su / w0, sv / w0);
        // A little ridge: few points must not invent rotation or zoom.
        let mut l = 0.02 * w0 * (size.0 * size.0 + size.1 * size.1);
        let (mut s, mut r, mut a, mut b) = (0.0f32, 0.0, 0.0, 0.0);
        for ((p, q), w) in pairs.iter().zip(&ws) {
            let (x, y, u, v) = (p.0 - mx, p.1 - my, q.0 - p.0 - mu, q.1 - p.1 - mv);
            l += w * (x * x + y * y);
            s += w * (x * u + y * v);
            r += w * (x * v - y * u);
            a += w * (y * v - x * u);
            b += w * (y * u + x * v);
        }
        let (s, r) = (s / l, r / l);
        m = Motion {
            dx: mu - (mx - c.0) * s + (my - c.1) * r,
            dy: mv - (my - c.1) * s - (mx - c.0) * r,
            rot: r.clamp(-0.2, 0.2),
            scale: s.clamp(-0.1, 0.1),
            stretch: (a / l).clamp(-0.1, 0.1),
            shear: (b / l).clamp(-0.1, 0.1),
            ..Motion::default()
        };
        agree = ws.iter().sum::<f32>() / n as f32;
    }
    m.agree = agree.min(1.0);
    m.points = n;
    Some(m)
}

/// Follows one region through the video, a run of frames at a time.
#[derive(Debug, Clone)]
pub struct Region {
    /// Where the user put it (moves only when its contents clearly moved).
    home: Rect,
    /// How far it has gone with the motion.
    off: Pt,
    /// What it looked like at its pins; the first is where it started.
    looks: Vec<Look>,
    grid: usize,
    lock: Lock,
    /// Where it was put, and where the next pin has it: a box that follows stays around
    /// there and in between.
    start: Rect,
    next: Rect,
    /// Sum of `off` since `settle`, and over how many frames.
    swing: (f32, f32, f32),
    /// Out of the picture, or lost at its edge: waiting for it to come back.
    pub away: bool,
    /// How surely it was recognised lately: only what clearly was there can be seen to leave.
    sure: f32,
    /// Whether something is in front of it.
    watch: Option<Watch>,
    /// Where it was, frame by frame, lately (home and swing).
    trail: VecDeque<(Pt, Pt)>,
    /// A base never leaves: it is only ever covered.
    pub stays: bool,
    /// How well what's in it matches its looks (0–1), last time it was checked.
    pub seen: f32,
}

impl Region {
    pub fn new(rect: Rect) -> Region {
        Region {
            home: rect,
            off: (0.0, 0.0),
            looks: Vec::new(),
            grid: GRID,
            lock: Lock::Follow,
            start: rect,
            next: rect,
            swing: (0.0, 0.0, 0.0),
            away: false,
            sure: 0.0,
            watch: None,
            trail: VecDeque::new(),
            stays: false,
            seen: 1.0,
        }
    }

    /// A box with its looks at the pins around.
    pub fn pinned(rect: Rect, next: Rect, lock: Lock, looks: Vec<Look>) -> Region {
        Region {
            lock,
            looks,
            next,
            ..Region::new(rect)
        }
    }

    /// Only the looks at the ends of this stretch: one from elsewhere would pull it away.
    fn looks_of(s: &Seed) -> Vec<Look> {
        s.looks
            .iter()
            .filter(|l| l.near)
            .map(|l| l.look.clone())
            .collect()
    }

    pub fn seeded(s: &Seed) -> Region {
        Region {
            stays: s.stays,
            ..Region::pinned(s.rect, s.next, s.lock, Region::looks_of(s))
        }
    }

    pub fn covered(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| w.covered.is_some())
    }

    pub fn fixed(&self) -> bool {
        self.lock == Lock::Fixed
    }

    /// Whether it is about where a pin has it, and the same size.
    pub fn near(&self, r: Rect) -> bool {
        let (a, b) = (self.rect().centre(), r.centre());
        let size = |x: f32, y: f32| (x / y.max(1.0) - 1.0).abs() < 0.1;
        !self.away
            && !self.covered()
            && size(r.w, self.home.w)
            && size(r.h, self.home.h)
            && (a.0 - b.0).abs() < r.w * 0.25
            && (a.1 - b.1).abs() < r.h * 0.25
    }

    /// A pin close by: exactly there from now on, going on as before.
    pub fn put_right(&mut self, r: Rect, next: Rect, looks: Vec<Look>) {
        let now = self.rect();
        self.off.0 += r.x - now.x;
        self.off.1 += r.y - now.y;
        (self.start, self.next, self.looks) = (r, next, looks);
        self.swing = (0.0, 0.0, 0.0);
    }

    /// Puts it somewhere outright.
    pub fn place(&mut self, rect: Rect) {
        self.home = rect;
        self.off = (0.0, 0.0);
    }

    /// A part of a box: stays where it is.
    pub fn part(rect: Rect) -> Region {
        Region {
            grid: CELL_GRID,
            ..Region::new(rect)
        }
    }

    /// The box's parts where it is now (without its swing: they watch the motion go by).
    pub fn parts(&self) -> Vec<Rect> {
        let (w, h) = (self.home.w / SPLIT as f32, self.home.h / SPLIT as f32);
        (0..SPLIT * SPLIT)
            .map(|c| Rect {
                x: self.home.x + (c % SPLIT) as f32 * w,
                y: self.home.y + (c / SPLIT) as f32 * h,
                w,
                h,
            })
            .collect()
    }

    /// Looks for its contents near where they were, and moves its place if they clearly moved.
    pub fn settle(&mut self, f: &Pyramid) {
        if self.away {
            self.look_out(f);
            return;
        }
        if self.covered() {
            // What's there isn't it: nothing to learn from.
            return;
        }
        let r = self.rect();
        if self.looks.is_empty() {
            self.looks.push(Look::new(f, r));
            return;
        }
        // Its place is the middle of its swing.
        if self.swing.2 > 0.0 && !self.fixed() {
            let (x, y) = (self.swing.0 / self.swing.2, self.swing.1 / self.swing.2);
            self.home.x += x * 0.7;
            self.home.y += y * 0.7;
            self.off = (self.off.0 - x * 0.7, self.off.1 - y * 0.7);
        }
        self.swing = (0.0, 0.0, 0.0);
        let loose = self.lock == Lock::Loose;
        let reach = r.w.max(r.h) * if loose { 1.0 } else { 0.6 };
        let best = self
            .looks
            .iter()
            .filter_map(|l| l.find_near(f, r, reach))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((g, s)) = best else {
            self.seen = 0.0;
            return;
        };
        self.seen = s.max(0.0);
        if s > 0.55 && !self.fixed() {
            // Never far at once: a lookalike nearby must win several times to lead it astray.
            let most = if loose { 1.0 } else { 0.3 };
            let step = |d: f32, size: f32| (d * 0.5).clamp(-size * most, size * most);
            self.home.x += step(g.x - r.x, r.w);
            self.home.y += step(g.y - r.y, r.h);
        }
        // Something that clearly is it may go further than usual.
        if !loose && s < 0.6 {
            let (w, h) = (self.start.w * 1.5, self.start.h * 1.5);
            let (p, q) = (self.start, self.next);
            self.home.x = self.home.x.clamp(p.x.min(q.x) - w, p.x.max(q.x) + w);
            self.home.y = self.home.y.clamp(p.y.min(q.y) - h, p.y.max(q.y) + h);
        } else if loose && s > 0.5 && self.looks.len() < 6 {
            // It turns and changes as it goes: remember how.
            let now = Look::new(f, self.rect());
            self.looks.push(now);
        }
    }

    fn home_at(&self) -> Pt {
        (self.home.x, self.home.y)
    }

    /// Covered: what is in front may have taken it along for a moment already. Back to where it
    /// was before, to the middle of its swing, and that moment's motion doesn't count.
    fn step_back(&mut self, late: usize, sure: bool, out: &mut [Step]) {
        let late = late.min(self.trail.len());
        let before = self.trail.len() - late;
        if before > 0 {
            let (home, _) = self.trail[before - 1];
            let n = before as f32;
            let sum = self
                .trail
                .iter()
                .take(before)
                .fold((0.0, 0.0), |s, (h, o)| (s.0 + h.0 + o.0, s.1 + h.1 + o.1));
            (self.home.x, self.home.y) = home;
            self.off = (sum.0 / n - home.0, sum.1 / n - home.1);
        }
        self.swing = (0.0, 0.0, 0.0);
        self.trail.clear();
        let rect = Some(self.rect());
        for s in out.iter_mut().rev().take(late) {
            if !sure {
                s.rect = rect;
                continue;
            }
            *s = Step {
                rect,
                hide: ALL,
                ..Step::default()
            };
        }
    }

    /// Whether it has gone: mostly outside the picture, or unlike its pins right at the edge of
    /// it (or of where it may go).
    fn gone(&self, w: f32, h: f32) -> bool {
        if self.fixed() || self.stays || self.looks.is_empty() {
            return false;
        }
        let r = self.rect();
        let span = |a: f32, l: f32, m: f32| ((a + l).min(m) - a.max(0.0)).max(0.0) / l;
        let shown = |r: Rect| span(r.x, r.w, w) * span(r.y, r.h, h);
        // Put half outside the picture, it hasn't gone because of that.
        if shown(r) < 0.4f32.min(0.6 * shown(self.start).min(shown(self.next))) {
            return true;
        }
        if self.seen >= 0.2 || self.sure < 0.5 {
            return false;
        }
        // At the edge, and it wasn't put there.
        let m = w * 0.02;
        let edge = |r: Rect| [r.x < m, r.y < m, r.x + r.w > w - m, r.y + r.h > h - m];
        if edge(r)
            .iter()
            .zip(edge(self.start))
            .any(|(now, then)| *now && !then)
        {
            return true;
        }
        let (p, q) = (self.start, self.next);
        let far = |v: f32, a: f32, b: f32, l: f32| v < a.min(b) - 1.4 * l || v > a.max(b) + 1.4 * l;
        far(self.home.x, p.x, q.x, r.w) || far(self.home.y, p.y, q.y, r.h)
    }

    /// Away: is it back anywhere in the picture?
    fn look_out(&mut self, f: &Pyramid) {
        let best = self
            .looks
            .iter()
            .filter_map(|l| l.find(f))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((r, s)) = best.filter(|b| b.1 >= BACK) {
            self.place(r);
            self.seen = s;
            self.swing = (0.0, 0.0, 0.0);
            self.away = false;
        }
    }

    /// A small correction on the way, from what it looked like at its pins.
    fn correct(&mut self, f: &Pyramid) {
        let r = self.rect();
        let reach = r.w.max(r.h) * 0.2;
        let best = self
            .looks
            .iter()
            .filter_map(|l| l.find_near(f, r, reach))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((g, s)) = best {
            self.seen += (s.max(0.0) - self.seen) * 0.3;
            if s > 0.5 {
                self.off.0 += (g.x - r.x) * 0.6;
                self.off.1 += (g.y - r.y) * 0.6;
            }
        } else {
            // Not even room to look: part of it is outside the picture.
            self.seen *= 0.7;
        }
    }

    pub fn rect(&self) -> Rect {
        Rect {
            x: self.home.x + self.off.0,
            y: self.home.y + self.off.1,
            ..self.home
        }
    }

    /// One step per frame after the first. `still`: the region stays put (background).
    /// `avoid`: boxes per frame to leave out.
    pub fn advance(
        &mut self,
        frames: &[Pyramid],
        fps: f32,
        still: bool,
        avoid: &[Vec<Rect>],
    ) -> Vec<Step> {
        let still = still || self.fixed();
        let mut out = Vec::with_capacity(frames.len());
        let (w, h) = (frames[0].w() as f32, frames[0].h() as f32);
        // Compared with its pins this often, so small errors don't add up.
        let check = ((fps * 0.2) as usize).max(4);
        if self.watch.is_none() && !still && !self.looks.is_empty() {
            self.watch = Some(Watch::new(fps));
        }
        let every = Watch::every(fps);
        let lately = ((fps * 2.2) as usize).max(8);
        let pull = (-1.0 / (PULL_S * fps)).exp();
        for k in 1..frames.len() {
            let (a, b) = (&frames[k - 1], &frames[k]);
            let mut held = false;
            if let Some(mut w) = self.watch.take().filter(|_| !self.away) {
                w.tick();
                if w.covered.is_none() && k % every == 0 && w.check(a, self.rect()) {
                    self.step_back(w.late(), w.sure, &mut out);
                } else if w.covered.is_none() && k % every == 0 {
                    // Partly covered: held where what can still be seen says it is.
                    self.off.0 += w.shift.0 * 0.5;
                    self.off.1 += w.shift.1 * 0.5;
                }
                if w.covered.is_some() && k % every == 0 {
                    if let Some(r) = w.search(a, self.rect()) {
                        self.off = (r.x - self.home.x, r.y - self.home.y);
                        self.swing = (0.0, 0.0, 0.0);
                        self.trail.clear();
                    } else if w.waited() > GIVE_UP && !self.stays {
                        w.forget();
                    }
                }
                let covered = w.covered.is_some();
                let sure = w.sure;
                held = covered;
                self.watch = Some(w);
                if covered && sure {
                    out.push(Step {
                        rect: Some(self.rect()),
                        hide: ALL,
                        ..Step::default()
                    });
                    continue;
                }
                if !held {
                    self.trail.push_back((self.home_at(), self.off));
                }
                if self.trail.len() > lately {
                    self.trail.pop_front();
                }
            }
            if !still && !held && !self.away && k % check == 0 {
                self.correct(a);
                // Forgotten over some 15 s.
                self.sure = self.seen.max(self.sure * 0.99);
                self.away = self.gone(w, h);
            } else if self.away && k % (check * 2) == 0 {
                self.look_out(a);
            }
            if self.away {
                self.watch = None;
                self.trail.clear();
                out.push(Step::default());
                continue;
            }
            let r = self.rect();
            // Points on whatever is in front say nothing about the part.
            let hide = self.watch.as_ref().map_or(0, |w| w.hard);
            let mut out_of: Vec<Rect> = avoid.get(k - 1).cloned().unwrap_or_default();
            out_of.extend(
                (0..PATCHES)
                    .filter(|i| hide >> i & 1 == 1)
                    .map(|i| patch_rect(r, i)),
            );
            let pts = corners_at(a, r, self.grid, &out_of, &[], TEXTURE);
            let pairs: Vec<(Pt, Pt)> = pts
                .iter()
                .filter_map(|p| follow_checked(a, b, *p).map(|q| (*p, q)))
                .collect();
            let tried = pts.len().max(1) as f32;
            let m = dominant(&pairs, r.centre(), (r.w, r.h));
            let step = match m {
                Some(m) => {
                    let found = pairs.len() as f32 / tried;
                    let q = (m.agree / 0.6).min(1.0)
                        * (pairs.len() as f32 / 12.0).min(1.0)
                        * found.sqrt();
                    if !still && !held {
                        // What clearly is it may go where it likes.
                        let keep = if self.seen > 0.65 { 1.0 } else { pull };
                        self.off = ((self.off.0 + m.dx) * keep, (self.off.1 + m.dy) * keep);
                        // Part of it stays in the picture.
                        let keep_in = |off: f32, home: f32, l: f32, m: f32| {
                            off.clamp(-home - l * 0.7, m - home - l * 0.3)
                        };
                        self.off.0 = keep_in(self.off.0, self.home.x, r.w, w);
                        self.off.1 = keep_in(self.off.1, self.home.y, r.h, h);
                        self.swing.0 += self.off.0;
                        self.swing.1 += self.off.1;
                        self.swing.2 += 1.0;
                    }
                    Step {
                        m,
                        q,
                        rect: Some(self.rect()),
                        hide,
                        ..Step::default()
                    }
                }
                None => Step {
                    rect: Some(r),
                    hide,
                    ..Step::default()
                },
            };
            out.push(step);
        }
        out
    }
}
