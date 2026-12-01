//! Noticing that something moved in front of a followed part. A box is watched as nine patches.
//! Each remembers how it looked lately while it could be seen; a patch that suddenly stops
//! looking like itself is hidden. The memory isn't refreshed while hidden, so whatever is in
//! front never becomes what is followed. Scores are judged against the patch's own usual score:
//! skin has little texture, and what counts as a good match differs from box to box.

use super::flow::{ncc, patch, Pyramid, Rect};
use super::region::SPLIT;
use std::collections::VecDeque;

pub const PATCHES: usize = SPLIT * SPLIT;
/// Every patch hidden.
pub const ALL: u16 = (1 << PATCHES) - 1;
/// Size of a patch's template.
const T: usize = 11;
/// A patch needs this usual score to say anything.
const TELLS: f32 = 0.45;

#[derive(Debug, Clone, Default)]
struct Patch {
    /// (frame, template), oldest first.
    looks: VecDeque<(usize, Vec<f32>)>,
    usual: f32,
    /// How far its score usually is from that.
    dev: f32,
    /// Frames it has been hidden for.
    hidden: usize,
}

#[derive(Debug, Clone)]
pub struct Watch {
    patches: Vec<Patch>,
    /// Frames seen so far.
    now: usize,
    fps: f32,
    /// Checks in a row that most of it was hidden.
    doubts: u32,
    /// Since when it is covered, and where it is waited for.
    pub covered: Option<(usize, Rect)>,
    pub mask: u16,
    /// The same, only those where there is no doubt.
    pub hard: u16,
    /// Covered beyond doubt: nothing seen there counts. Otherwise the box only stays put.
    pub sure: bool,
    /// Checks that mostly matched, in a row, before any of this counts.
    calm: u32,
    /// Since when parts of it have been hidden.
    partly: Option<usize>,
    /// What can be seen of it says it is this far from where it's thought to be.
    pub shift: (f32, f32),
    checks: usize,
}

fn part(r: Rect, i: usize) -> Rect {
    let (w, h) = (r.w / SPLIT as f32, r.h / SPLIT as f32);
    Rect {
        x: r.x + (i % SPLIT) as f32 * w,
        y: r.y + (i / SPLIT) as f32 * h,
        w,
        h,
    }
}

/// Where patch `i` of a box is.
pub fn patch_rect(r: Rect, i: usize) -> Rect {
    part(r, i)
}

/// The patch's middle on the half-size picture, as the top left of its template.
fn corner(r: Rect) -> (i32, i32) {
    let c = r.centre();
    (
        (c.0 / 2.0).round() as i32 - (T / 2) as i32,
        (c.1 / 2.0).round() as i32 - (T / 2) as i32,
    )
}

impl Watch {
    pub fn new(fps: f32) -> Watch {
        Watch {
            patches: vec![Patch::default(); PATCHES],
            now: 0,
            fps,
            doubts: 0,
            covered: None,
            mask: 0,
            hard: 0,
            sure: false,
            calm: 0,
            partly: None,
            shift: (0.0, 0.0),
            checks: 0,
        }
    }

    /// Frames between two checks.
    pub fn every(fps: f32) -> usize {
        ((fps * 0.07) as usize).max(2)
    }

    pub fn tick(&mut self) {
        self.now += 1;
    }

    fn inside(f: &Pyramid, r: Rect) -> bool {
        let l = &f.levels[1];
        let (x, y) = corner(r);
        x >= 0 && y >= 0 && x as usize + T <= l.w && y as usize + T <= l.h
    }

    /// How well every patch looks like it lately did. They are compared together, a little off
    /// their places if need be: alone, a small patch finds something alike almost anywhere.
    /// None = nothing to compare with.
    fn scores(&self, f: &Pyramid, r: Rect, fresh: usize) -> (Vec<Option<f32>>, (i32, i32)) {
        let l = &f.levels[1];
        let looks: Vec<Vec<&Vec<f32>>> = self
            .patches
            .iter()
            .map(|p| {
                // Not the last moments: something slid in since would look like itself.
                let old: Vec<&Vec<f32>> = p
                    .looks
                    .iter()
                    .rev()
                    .filter(|(at, _)| at + fresh <= self.now)
                    .map(|(_, t)| t)
                    .collect();
                let step = old.len().div_ceil(4).max(1);
                // The latest, and some from before.
                old.into_iter().step_by(step).collect()
            })
            .collect();
        let at = |i: usize, dx: i32, dy: i32| -> Option<f32> {
            let q = part(r, i);
            if looks[i].is_empty() || !Watch::inside(f, q) {
                return None;
            }
            let (x, y) = corner(q);
            Some(
                looks[i]
                    .iter()
                    .map(|t| ncc(l, t, T, T, x + dx, y + dy))
                    .fold(-1.0, f32::max),
            )
        };
        let all = |dx: i32, dy: i32| (0..PATCHES).map(|i| at(i, dx, dy)).collect::<Vec<_>>();
        let mut best = (f32::MIN, 0, 0);
        for dy in -3..=3 {
            for dx in -3..=3 {
                let mut v: Vec<f32> = all(dx, dy).into_iter().flatten().collect();
                v.sort_by(|a, b| b.total_cmp(a));
                let s = v.iter().take(5).sum::<f32>();
                if s > best.0 {
                    best = (s, dx, dy);
                }
            }
        }
        // Each may be one off the others: the thing bends.
        let mut out = vec![None; PATCHES];
        for dy in best.2 - 1..=best.2 + 1 {
            for dx in best.1 - 1..=best.1 + 1 {
                for (o, v) in out.iter_mut().zip(all(dx, dy)) {
                    *o = match (*o, v) {
                        (Some(a), Some(b)) => Some(f32::max(a, b)),
                        (a, b) => a.or(b),
                    };
                }
            }
        }
        (out, (best.1, best.2))
    }

    fn remember(&mut self, f: &Pyramid, r: Rect, i: usize) {
        let gap = (self.fps * 0.2) as usize;
        let p = &mut self.patches[i];
        if p.looks.back().is_some_and(|(at, _)| at + gap > self.now) {
            return;
        }
        let (x, y) = corner(part(r, i));
        let at = Rect {
            x: x as f32,
            y: y as f32,
            w: T as f32,
            h: T as f32,
        };
        p.looks.push_back((self.now, patch(&f.levels[1], at, T, T)));
        // Some five seconds' worth: a stroke comes round to the same look again.
        if p.looks.len() > 24 {
            p.looks.pop_front();
        }
    }

    /// Looks at the box in `f`. True: it has just been covered.
    pub fn check(&mut self, f: &Pyramid, r: Rect) -> bool {
        self.checks += 1;
        let fresh = (self.fps * 0.3) as usize;
        let (mut tell, mut hid) = (0, 0);
        self.mask = 0;
        self.hard = 0;
        let (scores, shift) = self.scores(f, r, fresh);
        let mut kept = 0.0f32;
        let scores_of = scores.clone();
        for (i, s) in scores.into_iter().enumerate() {
            if !Watch::inside(f, part(r, i)) {
                continue;
            }
            let Some(s) = s else {
                // Nothing to compare with yet.
                self.remember(f, r, i);
                continue;
            };
            let p = &mut self.patches[i];
            if p.usual == 0.0 {
                p.usual = s.max(0.0);
                p.dev = 0.1;
            }
            if p.usual >= TELLS {
                tell += 1;
                // What it loses beyond its usual ups and downs.
                kept += ((s + 1.5 * p.dev) / p.usual).clamp(0.0, 1.0);
            }
            let fall = p.usual - s;
            if p.usual >= TELLS && fall > (3.5 * p.dev).max(p.usual * 0.28) {
                if p.usual > 0.65 && fall > (5.0 * p.dev).max(p.usual * 0.4) {
                    self.hard |= 1 << i;
                }
                hid += 1;
                self.mask |= 1 << i;
                p.hidden += 1;
                // So long without the rest of the box being covered: it simply looks different.
                if p.hidden as f32 > 8.0 / 0.07 {
                    *p = Patch::default();
                }
            } else {
                p.hidden = 0;
            }
        }
        // With something in front of part of it, only what surely is still itself is learnt from.
        let clear = self.mask == 0;
        let scores: Vec<Option<f32>> = self
            .patches
            .iter()
            .zip(&scores_of)
            .map(|(_, s)| *s)
            .collect();
        for (i, s) in scores.into_iter().enumerate() {
            let Some(s) = s else { continue };
            let usual = self.patches[i].usual;
            if self.mask >> i & 1 == 1 || !clear && s < usual - 0.08 {
                continue;
            }
            if clear {
                let p = &mut self.patches[i];
                p.dev += ((s.max(0.0) - p.usual).abs() - p.dev) * 0.05;
                p.usual += (s.max(0.0) - p.usual) * 0.08;
            }
            self.remember(f, r, i);
        }
        self.partly = (!clear).then(|| self.partly.unwrap_or(self.now));
        self.shift = if clear {
            (0.0, 0.0)
        } else {
            (shift.0 as f32 * 2.0, shift.1 as f32 * 2.0)
        };
        let most = tell >= 3 && (hid * 2 >= tell || kept < tell as f32 * 0.68);
        self.doubts = if most { self.doubts + 1 } else { 0 };
        self.calm = if clear {
            (self.calm + 1).min(99)
        } else {
            self.calm
        };
        if self.doubts >= 2 {
            self.sure = tell >= 5
                && kept < tell as f32 * 0.55
                && self.hard.count_ones() as usize * 2 >= tell
                && self.calm >= 12;
            self.doubts = 0;
            self.mask = ALL;
            self.hard = if self.sure { ALL } else { 0 };
            self.covered = Some((self.now, r));
            // What was taken up in the moments before may already be the thing in front.
            let cut = self.now.saturating_sub((self.fps * 0.35) as usize);
            for p in &mut self.patches {
                while p.looks.len() > 1 && p.looks.back().is_some_and(|(at, _)| *at > cut) {
                    p.looks.pop_back();
                }
            }
            return true;
        }
        false
    }

    /// Covered: is it back, somewhere around where it is waited for? Returns its place.
    pub fn search(&mut self, f: &Pyramid, hold: Rect) -> Option<Rect> {
        let (since, _) = self.covered?;
        self.checks += 1;
        // Half as often: this looks at many places.
        if self.checks % 2 == 0 {
            return None;
        }
        let secs = (self.now - since) as f32 / self.fps;
        let size = hold.w.max(hold.h);
        let reach = (size * (0.5 + 0.35 * secs).min(1.3) / 2.0) as i32;
        let l = &f.levels[1];
        let tells: Vec<usize> = (0..PATCHES)
            .filter(|i| self.patches[*i].usual >= TELLS && !self.patches[*i].looks.is_empty())
            .collect();
        if tells.len() < 3 {
            return None;
        }
        // A few looks per patch, spread over what it remembers.
        let looks: Vec<(i32, i32, Vec<&Vec<f32>>)> = tells
            .iter()
            .map(|i| {
                let (x, y) = corner(part(hold, *i));
                let all = &self.patches[*i].looks;
                let step = all.len().div_ceil(3).max(1);
                let some = all.iter().rev().step_by(step).map(|(_, t)| t).collect();
                (x, y, some)
            })
            .collect();
        let at = |dx: i32, dy: i32| -> Vec<f32> {
            looks
                .iter()
                .map(|(x, y, ts)| {
                    ts.iter()
                        .map(|t| ncc(l, t, T, T, x + dx, y + dy))
                        .fold(-1.0, f32::max)
                })
                .collect()
        };
        // The better part of the patches decides: some may still be covered.
        let keep = (tells.len() * 2).div_ceil(3).max(2);
        let sum = |mut v: Vec<f32>| -> f32 {
            v.sort_by(|a, b| b.total_cmp(a));
            v[..keep].iter().sum::<f32>() / keep as f32
        };
        let mut best = (-1.0f32, 0, 0);
        for dy in (-reach..=reach).step_by(2) {
            for dx in (-reach..=reach).step_by(2) {
                let s = sum(at(dx, dy));
                if s > best.0 {
                    best = (s, dx, dy);
                }
            }
        }
        let (bx, by) = (best.1, best.2);
        for dy in by - 1..=by + 1 {
            for dx in bx - 1..=bx + 1 {
                let s = sum(at(dx, dy));
                if s > best.0 {
                    best = (s, dx, dy);
                }
            }
        }
        let mut usual: Vec<f32> = tells.iter().map(|i| self.patches[*i].usual).collect();
        usual.sort_by(|a, b| b.total_cmp(a));
        let usual = usual[..keep].iter().sum::<f32>() / keep as f32;
        let need = (usual - 0.17).clamp(0.5, 0.75);
        if best.0 < need {
            return None;
        }
        self.covered = None;
        self.doubts = 0;
        self.mask = 0;
        self.hard = 0;
        self.partly = None;
        for p in &mut self.patches {
            p.hidden = 0;
        }
        Some(Rect {
            x: hold.x + best.1 as f32 * 2.0,
            y: hold.y + best.2 as f32 * 2.0,
            ..hold
        })
    }

    /// Frames before now that can't be trusted: since it began to be covered, within reason.
    pub fn late(&self) -> usize {
        let now = self.covered.map_or(self.now, |c| c.0);
        let began = self.partly.map_or(0, |p| now.saturating_sub(p));
        (began + (self.fps * 0.15) as usize)
            .clamp((self.fps * 0.25) as usize, (self.fps * 1.2) as usize)
    }

    /// Seconds it has been covered.
    pub fn waited(&self) -> f32 {
        self.covered
            .map_or(0.0, |(since, _)| (self.now - since) as f32 / self.fps)
    }

    /// It won't come back looking like that: start over with whatever is there.
    pub fn forget(&mut self) {
        let now = self.now;
        *self = Watch::new(self.fps);
        self.now = now;
    }
}
