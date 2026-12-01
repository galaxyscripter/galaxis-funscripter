//! Cuts between shots: a frame unlike the one before it, more sharply than the motion around
//! it, that doesn't go straight back (a flash).

/// Size of the thumbnails cuts are found on.
pub const CW: usize = 64;
pub const CH: usize = 36;
/// Sections shorter than this join the one before.
const MIN_SECTION_MS: f64 = 700.0;

fn mad(a: &[u8], b: &[u8]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| f32::from(x.abs_diff(*y)))
        .sum::<f32>()
        / a.len() as f32
}

/// Feed frames in order; `finish` gives the first frame number of each section.
#[derive(Default)]
pub struct CutFinder {
    recent: std::collections::VecDeque<Vec<u8>>,
    /// Difference of each frame from the one before.
    diff: Vec<f32>,
    /// Difference between the frames before and two after each one.
    across: Vec<f32>,
}

impl CutFinder {
    pub fn push(&mut self, f: Vec<u8>) {
        let d = self.recent.back().map_or(0.0, |p| mad(p, &f));
        self.diff.push(d);
        self.recent.push_back(f);
        if self.recent.len() > 4 {
            self.recent.pop_front();
        }
        if self.recent.len() == 4 {
            // Frames n−3 … n: whether the change at n−2 was still there at n.
            self.across.push(mad(&self.recent[0], &self.recent[3]));
        }
    }

    pub fn frames(&self) -> usize {
        self.diff.len()
    }

    pub fn finish(&self, fps: f64) -> Vec<usize> {
        let n = self.diff.len();
        let mut starts = vec![0usize];
        let min = ((MIN_SECTION_MS / 1000.0) * fps) as usize;
        for i in 1..n {
            let d = self.diff[i];
            if d < 11.0 {
                continue;
            }
            let (lo, hi) = (i.saturating_sub(9).max(1), (i + 9).min(n));
            let mut around: Vec<f32> = (lo..hi).filter(|k| *k != i).map(|k| self.diff[k]).collect();
            around.sort_by(f32::total_cmp);
            let typical = around.get(around.len() * 3 / 4).copied().unwrap_or(0.0);
            // Still different two frames on, and already different from two frames back:
            // neither side of a flash.
            let differs = |k: usize| self.across.get(k).is_none_or(|a| *a > d * 0.5);
            let stays = differs(i - 1) && (i < 2 || differs(i - 2));
            if d > typical * 2.6 + 4.0
                && stays
                && i - starts[starts.len() - 1] >= min
                && n - i >= min.min(6)
            {
                starts.push(i);
            }
        }
        starts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seed: f32, shift: f32) -> Vec<u8> {
        (0..CW * CH)
            .map(|i| {
                crate::track::flow::tests::texture(
                    (i % CW) as f32 * 1.5 + shift,
                    (i / CW) as f32 * 1.5,
                    seed,
                ) as u8
            })
            .collect()
    }

    #[test]
    fn finds_cuts_not_motion_or_flashes() {
        let mut c = CutFinder::default();
        for i in 0..240 {
            let shift = (i as f32 * 0.35).sin() * 3.0;
            c.push(match i {
                // A one-frame flash is not a cut.
                50 => vec![250; CW * CH],
                _ if i < 100 => frame(1.0, shift),
                _ if i < 180 => frame(5.0, shift),
                _ => frame(9.0, shift),
            });
        }
        assert_eq!(c.finish(30.0), vec![0, 100, 180]);
        assert_eq!(c.frames(), 240);
    }
}
