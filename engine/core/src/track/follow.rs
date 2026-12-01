//! Following the boxes (and the background) through a run of frames.

use super::fit::{fit, Motion};
use super::flow::{corners, edge_match, follow_checked, ncc, patch, Pt, Pyramid, Rect};

/// Motion of one target between a frame and the next, with how far to trust it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Step {
    pub m: Motion,
    pub q: f32,
    /// Where the target is after the step.
    pub rect: Option<Rect>,
    /// Patches of it with something in front, as bits (see `cover`).
    pub hide: u16,
    /// How far it is tilted, radians.
    pub rot: f32,
    /// Which of its dots can be seen (see `dots`); 0 = not known.
    pub dots: u32,
    /// How it is turned out of the picture: to the right and up, radians; 0, 0 = not known.
    pub turn: [f32; 2],
    /// Where its dots are within its box, thousandths; all zero = where they were placed.
    pub at: [[i16; 2]; super::plan::DOTS],
}

const WANT: usize = 24;

/// Camera movement: what everything outside the boxes does. Step k is the move from frame k
/// to k + 1.
pub fn camera(frames: &[Pyramid], boxes: &[Rect]) -> Vec<Step> {
    let mut out = Vec::with_capacity(frames.len());
    let (w, h) = (frames[0].w() as f32, frames[0].h() as f32);
    let full = Rect {
        x: 0.0,
        y: 0.0,
        w,
        h,
    };
    // A margin around the boxes: what is in them swings about.
    let avoid: Vec<Rect> = boxes
        .iter()
        .map(|b| Rect {
            x: b.x - b.w * 0.3,
            y: b.y - b.h * 0.3,
            w: b.w * 1.6,
            h: b.h * 1.6,
        })
        .collect();
    let mut pts: Vec<Pt> = Vec::new();
    for k in 1..frames.len() {
        let (a, b) = (&frames[k - 1], &frames[k]);
        pts.retain(|p| !avoid.iter().any(|r| r.contains(*p, 2.0)));
        if pts.len() < WANT || k % 12 == 0 {
            pts.extend(corners(a, full, 8, &avoid, &pts));
        }
        let pairs: Vec<(Pt, Pt)> = pts
            .iter()
            .filter_map(|p| follow_checked(a, b, *p).map(|q| (*p, q)))
            .collect();
        let c = full.centre();
        match fit(&pairs, c, false) {
            Some(m) if m.agree > 0.3 => {
                pts = pairs
                    .iter()
                    .filter(|(p, q)| {
                        let d = m.at(c, *p);
                        (q.0 - p.0 - d.0).hypot(q.1 - p.1 - d.1) < 2.5
                    })
                    .map(|(_, q)| *q)
                    .collect();
                out.push(Step {
                    m,
                    q: m.agree * (m.points as f32 / 14.0).min(1.0),
                    rect: None,
                    hide: 0,
                    dots: 0,
                    turn: [0.0; 2],
                    at: Default::default(),
                    rot: 0.0,
                });
            }
            _ => {
                pts.clear();
                out.push(Step::default());
            }
        }
    }
    out
}

/// A look at a box, to find it again after a cut.
#[derive(Debug, Clone)]
pub struct Look {
    rect: Rect,
    coarse: (Vec<f32>, usize, usize),
    fine: (Vec<f32>, usize, usize),
}

impl Look {
    pub fn new(f: &Pyramid, rect: Rect) -> Look {
        let make = |level: usize| {
            let s = (1 << level) as f32;
            let r = Rect {
                x: rect.x / s,
                y: rect.y / s,
                w: rect.w / s,
                h: rect.h / s,
            };
            let (tw, th) = ((r.w as usize).clamp(6, 48), (r.h as usize).clamp(6, 48));
            (patch(&f.levels[level], r, tw, th), tw, th)
        };
        Look {
            rect,
            coarse: make(2),
            fine: make(1),
        }
    }

    /// Best place for it in `f`, and how well it matches (0–1).
    pub fn find(&self, f: &Pyramid) -> Option<(Rect, f32)> {
        let l2 = &f.levels[2];
        let (t, tw, th) = (&self.coarse.0, self.coarse.1, self.coarse.2);
        let mut best = (-1.0f32, 0, 0);
        for y in 0..=(l2.h.checked_sub(th)? as i32) {
            for x in 0..=(l2.w.checked_sub(tw)? as i32) {
                let s = ncc(l2, t, tw, th, x, y);
                if s > best.0 {
                    best = (s, x, y);
                }
            }
        }
        if best.0 < 0.55 {
            return None;
        }
        let l1 = &f.levels[1];
        let (t, tw, th) = (&self.fine.0, self.fine.1, self.fine.2);
        let mut fine = (-1.0f32, 0, 0);
        for y in best.2 * 2 - 3..=best.2 * 2 + 3 {
            for x in best.1 * 2 - 3..=best.1 * 2 + 3 {
                let s = 0.4 * ncc(l1, t, tw, th, x, y) + 0.6 * edge_match(l1, t, tw, th, x, y);
                if s > fine.0 {
                    fine = (s, x, y);
                }
            }
        }
        (fine.0 > 0.0).then(|| {
            let r = Rect {
                x: fine.1 as f32 * 2.0,
                y: fine.2 as f32 * 2.0,
                w: self.rect.w,
                h: self.rect.h,
            };
            (r, fine.0)
        })
    }
}

impl Look {
    /// The same, only within `reach` pixels of where `at` is.
    pub fn find_near(&self, f: &Pyramid, at: Rect, reach: f32) -> Option<(Rect, f32)> {
        let l1 = &f.levels[1];
        let (t, tw, th) = (&self.fine.0, self.fine.1, self.fine.2);
        let (cx, cy) = ((at.x / 2.0) as i32, (at.y / 2.0) as i32);
        let r = (reach / 2.0) as i32;
        let score =
            |x: i32, y: i32| 0.4 * ncc(l1, t, tw, th, x, y) + 0.6 * edge_match(l1, t, tw, th, x, y);
        let mut best = (-1.0f32, 0, 0);
        for y in (cy - r..=cy + r).step_by(2) {
            for x in (cx - r..=cx + r).step_by(2) {
                let s = score(x, y);
                if s > best.0 {
                    best = (s, x, y);
                }
            }
        }
        let (bx, by) = (best.1, best.2);
        for y in by - 1..=by + 1 {
            for x in bx - 1..=bx + 1 {
                let s = score(x, y);
                if s > best.0 {
                    best = (s, x, y);
                }
            }
        }
        (best.0 > 0.0).then_some((
            Rect {
                x: best.1 as f32 * 2.0,
                y: best.2 as f32 * 2.0,
                w: self.rect.w,
                h: self.rect.h,
            },
            best.0,
        ))
    }
}

/// Horizontal shift of the box between the left and right eye's views, in pixels (closer =
/// larger). Both are flattened the same way, so the match is along the row.
pub fn disparity(left: &Pyramid, right: &Pyramid, r: Rect) -> Option<f32> {
    let (l, rr) = (&left.levels[0], &right.levels[0]);
    // The middle of the box: less background, less curvature.
    let (tw, th) = (
        (r.w * 0.6).clamp(16.0, 56.0) as usize,
        (r.h * 0.6).clamp(12.0, 48.0) as usize,
    );
    let c = r.centre();
    let (x0, y0) = (
        (c.0 - tw as f32 / 2.0) as i32,
        (c.1 - th as f32 / 2.0) as i32,
    );
    if x0 < 0 || y0 < 0 || x0 as usize + tw > l.w || y0 as usize + th > l.h {
        return None;
    }
    let t = patch(
        l,
        Rect {
            x: x0 as f32,
            y: y0 as f32,
            w: tw as f32,
            h: th as f32,
        },
        tw,
        th,
    );
    const REACH: i32 = 40;
    let score: Vec<f32> = (-REACH..=REACH)
        .map(|d| ncc(rr, &t, tw, th, x0 - d, y0))
        .collect();
    let (k, best) = score.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    if *best < 0.6 || k == 0 || k + 1 == score.len() {
        return None;
    }
    let (a, b, c) = (score[k - 1], score[k], score[k + 1]);
    let den = a - 2.0 * b + c;
    let f = if den.abs() > 1e-6 {
        (0.5 * (a - c) / den).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    Some(k as f32 - REACH as f32 + f)
}

#[cfg(test)]
mod tests {
    use super::super::flow::tests::texture;
    use super::*;

    const W: usize = 320;
    const H: usize = 180;

    /// A background and a box-shaped object, each moving on its own.
    pub(super) fn scene(cam: (f32, f32), obj: (f32, f32)) -> Vec<u8> {
        (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f32, (i / W) as f32);
                let (ox, oy) = (x - obj.0, y - obj.1);
                let v = if (120.0..190.0).contains(&ox) && (60.0..120.0).contains(&oy) {
                    texture(ox, oy, 5.0)
                } else {
                    texture(x - cam.0, y - cam.1, 1.0) * 0.8
                };
                v.clamp(0.0, 255.0) as u8
            })
            .collect()
    }

    #[test]
    fn separates_the_object_from_the_camera() {
        use super::super::region::Region;
        let at = |k: f32| {
            let cam = (2.0 * (k * 0.9).sin(), 1.5 * (k * 0.7).cos());
            (cam, (cam.0, cam.1 + 14.0 * (k * 0.35).sin()))
        };
        let frames: Vec<Pyramid> = (0..40)
            .map(|k| {
                let (c, o) = at(k as f32);
                Pyramid::even(W, H, &scene(c, o))
            })
            .collect();
        let (c0, o0) = at(0.0);
        let r = Rect {
            x: 125.0 + o0.0,
            y: 65.0 + o0.1,
            w: 60.0,
            h: 50.0,
        };
        let b = Region::new(r).advance(&frames, 30.0, false, &[]);
        let cam = camera(&frames, &[r]);
        let wall = Region::new(Rect {
            x: 10.0,
            y: 20.0,
            w: 70.0,
            h: 60.0,
        })
        .advance(&frames, 30.0, true, &[]);
        let (mut y, mut cx, mut wx) = (0.0f32, 0.0f32, 0.0f32);
        for k in 0..39 {
            y += b[k].m.dy - cam[k].m.dy;
            cx += cam[k].m.dx;
            wx += wall[k].m.dx;
            let (c, o) = at(k as f32 + 1.0);
            assert!(
                (y - ((o.1 - c.1) - (o0.1 - c0.1))).abs() < 2.5,
                "frame {k}: {y}"
            );
            assert!((cx - (c.0 - c0.0)).abs() < 1.5, "camera {k}: {cx}");
            assert!((wx - (c.0 - c0.0)).abs() < 1.5, "background box {k}: {wx}");
        }
        assert!(b.iter().map(|s| s.q).sum::<f32>() / 39.0 > 0.6);
    }

    #[test]
    fn finds_a_box_again_and_says_no_when_it_is_gone() {
        let f = Pyramid::new(W, H, &scene((0.0, 0.0), (0.0, 0.0)));
        let look = Look::new(
            &f,
            Rect {
                x: 125.0,
                y: 65.0,
                w: 60.0,
                h: 50.0,
            },
        );
        let moved = Pyramid::new(W, H, &scene((40.0, 9.0), (64.0, -30.0)));
        let (r, s) = look.find(&moved).unwrap();
        assert!(
            (r.x - 189.0).abs() < 3.0 && (r.y - 35.0).abs() < 3.0 && s > 0.8,
            "{r:?} {s}"
        );
        let other: Vec<u8> = (0..W * H)
            .map(|i| texture((i % W) as f32 * 1.4, (i / W) as f32 * 0.7, 11.0) as u8)
            .collect();
        assert!(look
            .find(&Pyramid::new(W, H, &other))
            .is_none_or(|(_, s)| s < 0.7));
    }

    #[test]
    fn measures_the_shift_between_eyes() {
        let l = Pyramid::new(W, H, &scene((0.0, 0.0), (0.0, 0.0)));
        for d in [3.0f32, 7.5, 18.0] {
            let r = Pyramid::new(W, H, &scene((-1.0, 0.0), (-d, 0.0)));
            let m = disparity(
                &l,
                &r,
                Rect {
                    x: 125.0,
                    y: 65.0,
                    w: 60.0,
                    h: 50.0,
                },
            )
            .unwrap();
            assert!((m - d).abs() < 0.4, "{m} for {d}");
        }
    }
}
