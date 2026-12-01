//! Lining things up in time: tracked motion, the stroke script, and sharp sounds.

use super::signal::{gaussian, percentile};
use crate::funscript::{Action, Script};
use crate::media::tool;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Offsets are looked for this far either way.
pub const REACH_MS: f64 = 1500.0;
/// Sound onset samples per second.
pub const ONSET_HZ: f64 = 100.0;

/// How late the script runs: positive = its strokes come after the picture's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lag {
    pub ms: f64,
    /// 0–1.
    pub confidence: f32,
    /// The tracked stroke matches the script upside down.
    pub flipped: bool,
}

/// Sharp sounds over the whole video, ONSET_HZ per second, 0–1. Empty without audio.
pub fn onsets(video: &Path, cancelled: &dyn Fn() -> bool) -> Vec<f32> {
    let child = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-vn", "-sn", "-i"])
        .arg(video)
        .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return Vec::new();
    };
    let Some(mut out) = child.stdout.take() else {
        return Vec::new();
    };
    let hop = (8000.0 / ONSET_HZ) as usize;
    let mut buf = vec![0u8; hop * 2];
    let mut energy: Vec<f32> = Vec::new();
    while out.read_exact(&mut buf).is_ok() {
        // Differences first: sharp sounds are high-frequency, music and hum are not.
        let mut prev = 0.0f32;
        let mut e = 0.0f32;
        for s in buf.chunks_exact(2) {
            let v = f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.0;
            e += (v - prev) * (v - prev);
            prev = v;
        }
        energy.push((e / hop as f32).sqrt());
        if energy.len() % 500 == 0 && cancelled() {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    onset_strength(&energy)
}

fn onset_strength(energy: &[f32]) -> Vec<f32> {
    if energy.len() < 20 || percentile(energy, 0.95) < 1e-4 {
        return Vec::new();
    }
    let slow = gaussian(energy, 12.0);
    let rise: Vec<f32> = energy
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let before = if i >= 2 {
                energy[i - 1].min(energy[i - 2])
            } else {
                *e
            };
            // Against what is usual nearby, so loud scenes don't drown quiet ones.
            ((e - before).max(0.0) / (slow[i] + 1e-4)).min(4.0)
        })
        .collect();
    let top = percentile(&rise, 0.995).max(1e-6);
    rise.iter().map(|r| (r / top).min(1.0)).collect()
}

/// Clear sharp sounds, in ms.
pub fn onset_times(on: &[f32]) -> Vec<f64> {
    let mut v = Vec::new();
    for i in 1..on.len().saturating_sub(1) {
        if on[i] > 0.45 && on[i] >= on[i - 1] && on[i] > on[i + 1] {
            v.push((i as f64 + 0.5) * 1000.0 / ONSET_HZ);
        }
    }
    v
}

/// One tracked section's stroke, `fps` samples a second from `start_ms`.
pub struct Piece<'a> {
    pub start_ms: f64,
    pub stroke: &'a [f32],
    /// How far to trust it.
    pub weight: f32,
}

fn corr(a: &[f32], b: &[f32]) -> (f64, f64, f64) {
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (f64::from(*x), f64::from(*y));
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    (ab, aa, bb)
}

const STEP_MS: f64 = 10.0;

/// The tracked stroke runs opposite to the script. Only near the script's own timing (±200 ms):
/// with an even rhythm, half a stroke away everything looks upside down.
pub fn upside_down(script: &Script, stroke: &[f32], start_ms: f64, fps: f64) -> bool {
    if script.actions.len() < 4 || stroke.len() < 10 {
        return false;
    }
    let s = gaussian(stroke, 1.0);
    let v: Vec<f32> = (0..s.len())
        .map(|i| s[(i + 1).min(s.len() - 1)] - s[i.saturating_sub(1)])
        .collect();
    let (mut up, mut down) = (0.0f64, 0.0f64);
    for k in -10..=10 {
        let lag = f64::from(k) * 20.0;
        let w: Vec<f32> = (0..v.len())
            .map(|j| {
                let t = start_ms + j as f64 * 1000.0 / fps + lag;
                (script.position_at(t + 25.0) - script.position_at(t - 25.0)) as f32
            })
            .collect();
        let (ab, aa, bb) = corr(&v, &w);
        let c = ab / (aa * bb).sqrt().max(1e-9) * (1.0 - 0.25 * lag.abs() / 200.0);
        up = up.max(c);
        down = down.max(-c);
    }
    down > up * 1.1 + 0.03
}

/// Finds how late `script` is against the tracked strokes and, if given, the sounds.
pub fn find_lag(script: &Script, pieces: &[Piece], fps: f64, onsets: &[f32]) -> Option<Lag> {
    let k = (REACH_MS / STEP_MS) as i32;
    let n = (2 * k + 1) as usize;
    let a = &script.actions;
    if a.len() < 8 {
        return None;
    }
    // The script's speed, sampled like the tracked stroke.
    let speed_at = |t: f64| (script.position_at(t + 20.0) - script.position_at(t - 20.0)) as f32;
    let (mut ab, mut aa, mut bb) = (vec![0.0f64; n], vec![0.0f64; n], vec![0.0f64; n]);
    let mut total = 0.0f64;
    for p in pieces {
        if p.stroke.len() < (fps * 2.0) as usize {
            continue;
        }
        let v: Vec<f32> = {
            let s = gaussian(p.stroke, 1.0);
            (0..s.len())
                .map(|i| s[(i + 1).min(s.len() - 1)] - s[i.saturating_sub(1)])
                .collect()
        };
        // Each section on an equal footing, whatever its size on screen.
        let norm = percentile(&v.iter().map(|x| x.abs()).collect::<Vec<_>>(), 0.9).max(1e-6);
        let v: Vec<f32> = v
            .iter()
            .map(|x| (x / norm).clamp(-2.0, 2.0) * p.weight)
            .collect();
        total += v.len() as f64 * f64::from(p.weight);
        for i in 0..n {
            let lag = (i as i32 - k) as f64 * STEP_MS;
            let s: Vec<f32> = (0..v.len())
                .map(|j| {
                    (speed_at(p.start_ms + j as f64 * 1000.0 / fps + lag) / 20.0).clamp(-2.0, 2.0)
                })
                .collect();
            let (x, y, z) = corr(&v, &s);
            ab[i] += x;
            aa[i] += y;
            bb[i] += z;
        }
    }
    let motion: Vec<f32> = (0..n)
        .map(|i| {
            if aa[i] > 0.0 && bb[i] > 0.0 {
                (ab[i] / (aa[i] * bb[i]).sqrt()) as f32
            } else {
                0.0
            }
        })
        .collect();
    // Sounds mark the bottom of a stroke: correlate with where the script turns upwards.
    let sound: Vec<f32> = if onsets.len() > 200 {
        let bottoms: Vec<f64> = a
            .windows(3)
            .filter(|w| w[1].pos < w[0].pos && w[1].pos <= w[2].pos && w[0].pos - w[1].pos > 15.0)
            .map(|w| w[1].at as f64)
            .collect();
        let on = gaussian(onsets, 1.5);
        let raw: Vec<f32> = (0..n)
            .map(|i| {
                let lag = (i as i32 - k) as f64 * STEP_MS;
                bottoms
                    .iter()
                    .filter_map(|b| on.get(((b - lag) / 1000.0 * ONSET_HZ) as usize))
                    .sum::<f32>()
                    / bottoms.len().max(1) as f32
            })
            .collect();
        let (lo, hi) = (percentile(&raw, 0.5), percentile(&raw, 1.0));
        // Only counts when some offset really stands out.
        let clear = if lo > 0.0 {
            ((hi / lo - 1.15) / 0.6).clamp(0.0, 1.0)
        } else {
            0.0
        };
        raw.iter()
            .map(|r| ((r - lo) / (hi - lo + 1e-6)).max(0.0) * clear)
            .collect()
    } else {
        vec![0.0; n]
    };
    let has_motion = total > fps * 4.0;
    let has_sound = sound.iter().any(|v| *v > 0.3);
    if !has_motion && !has_sound {
        return None;
    }
    let score = |i: usize, sign: f32| {
        let lag = (i as i32 - k) as f64 * STEP_MS;
        // With a perfectly even rhythm every period fits equally: prefer the small offset.
        let m = if has_motion { motion[i] * sign } else { 0.0 };
        let w = if has_motion { 0.35 } else { 0.8 };
        (m + w * sound[i]) * (1.0 - 0.12 * (lag.abs() / REACH_MS) as f32)
    };
    let best_of = |sign: f32| {
        (0..n)
            .map(|i| (score(i, sign), i))
            .fold((f32::MIN, 0), |a, b| if b.0 > a.0 { b } else { a })
    };
    let up = best_of(1.0);
    let down = best_of(-1.0);
    // Upside down only when it clearly fits better: an even rhythm fits both ways.
    let flipped = has_motion && down.0 > up.0 * 1.1 + 0.03;
    let sign = if flipped { -1.0 } else { 1.0 };
    let (peak, i) = if flipped { down } else { up };
    if peak < 0.12 {
        return None;
    }
    // The next best peak that is a different answer.
    let rival = (1..n - 1)
        .filter(|j| j.abs_diff(i) > 15)
        .filter(|j| score(*j, sign) >= score(j - 1, sign) && score(*j, sign) >= score(j + 1, sign))
        .map(|j| score(j, sign))
        .fold(0.0, f32::max);
    let distinct = ((1.0 - rival / peak) / 0.25).clamp(0.0, 1.0);
    let f = if i > 0 && i + 1 < n {
        let (x, y, z) = (score(i - 1, sign), peak, score(i + 1, sign));
        let d = x - 2.0 * y + z;
        if d.abs() > 1e-9 {
            (0.5 * (x - z) / d).clamp(-0.5, 0.5)
        } else {
            0.0
        }
    } else {
        0.0
    };
    Some(Lag {
        ms: ((i as i32 - k) as f64 + f64::from(f)) * STEP_MS,
        confidence: (peak / 0.6).min(1.0) * (0.35 + 0.65 * distinct),
        flipped,
    })
}

/// Pulls points onto the nearest turning point (or middle) of the script's strokes when one
/// is close, so extra axes move with the real strokes.
pub fn snap_to_strokes(points: &mut Vec<Action>, stroke: &Script, reach_ms: f64) {
    let a = &stroke.actions;
    let mut grid: Vec<f64> = Vec::with_capacity(a.len() * 2);
    for w in a.windows(2) {
        grid.push(w[0].at as f64);
        if w[1].at - w[0].at < 2000 {
            grid.push((w[0].at + w[1].at) as f64 / 2.0);
        }
    }
    if let Some(l) = a.last() {
        grid.push(l.at as f64);
    }
    snap(points, &grid, reach_ms);
}

pub fn snap(points: &mut Vec<Action>, grid: &[f64], reach_ms: f64) {
    if grid.is_empty() {
        return;
    }
    for p in points.iter_mut() {
        let t = p.at as f64;
        let i = grid.partition_point(|g| *g < t);
        let near = [i.checked_sub(1), Some(i)]
            .into_iter()
            .flatten()
            .filter_map(|k| grid.get(k))
            .min_by(|x, y| (*x - t).abs().total_cmp(&(*y - t).abs()));
        if let Some(g) = near {
            if (g - t).abs() <= reach_ms {
                p.at = g.round() as i64;
            }
        }
    }
    points.dedup_by(|b, a| b.at <= a.at);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strokes of varying length, as real ones are.
    fn stroke_times(n: usize) -> Vec<f64> {
        let mut t = 1000.0;
        (0..n)
            .map(|i| {
                t += 380.0 + 90.0 * ((i as f64 * 1.7).sin() + (i as f64 * 0.61).cos());
                t
            })
            .collect()
    }

    fn script(late: f64) -> Script {
        Script {
            actions: stroke_times(80)
                .iter()
                .enumerate()
                .map(|(i, t)| Action {
                    at: (t + late) as i64,
                    pos: if i % 2 == 0 { 90.0 } else { 10.0 },
                })
                .collect(),
        }
    }

    fn piece(sign: f32) -> Vec<f32> {
        let s = script(0.0);
        (0..1100)
            .map(|i| {
                sign * (s.position_at(i as f64 * 1000.0 / 30.0) as f32 - 50.0) * 0.2
                    + (((i * 7919) % 23) as f32 - 11.0) * 0.12
            })
            .collect()
    }

    #[test]
    fn finds_a_late_or_early_script_within_a_frame_or_two() {
        let v = piece(1.0);
        for late in [-260.0, -120.0, 0.0, 120.0, 430.0] {
            let l = find_lag(
                &script(late),
                &[Piece {
                    start_ms: 0.0,
                    stroke: &v,
                    weight: 0.8,
                }],
                30.0,
                &[],
            )
            .unwrap();
            assert!((l.ms - late).abs() < 30.0, "{late}: {l:?}");
            assert!(l.confidence > 0.6 && !l.flipped, "{late}: {l:?}");
        }
    }

    #[test]
    fn notices_an_upside_down_track() {
        let v = piece(-1.0);
        let l = find_lag(
            &script(150.0),
            &[Piece {
                start_ms: 0.0,
                stroke: &v,
                weight: 0.8,
            }],
            30.0,
            &[],
        )
        .unwrap();
        assert!(l.flipped && (l.ms - 150.0).abs() < 30.0, "{l:?}");
    }

    #[test]
    fn sounds_alone_can_do_it() {
        let mut on = vec![0.02f32; 3600];
        for (i, t) in stroke_times(80).iter().enumerate() {
            if i % 2 == 1 {
                on[(t / 10.0) as usize] = 1.0;
            }
        }
        let l = find_lag(&script(-200.0), &[], 30.0, &on).unwrap();
        assert!((l.ms + 200.0).abs() < 30.0, "{l:?}");
        assert!(find_lag(&script(0.0), &[], 30.0, &[]).is_none());
    }

    #[test]
    fn unrelated_motion_is_not_trusted() {
        let v: Vec<f32> = (0..1100)
            .map(|i| ((i as f32 * 0.21).sin() + (i as f32 * 0.057).sin()) * 5.0)
            .collect();
        let l = find_lag(
            &script(0.0),
            &[Piece {
                start_ms: 0.0,
                stroke: &v,
                weight: 0.8,
            }],
            30.0,
            &[],
        );
        assert!(l.is_none_or(|l| l.confidence < 0.55), "{l:?}");
    }

    #[test]
    fn onsets_stand_out_from_a_steady_sound() {
        let mut e = vec![0.02f32; 1000];
        for i in (50..1000).step_by(60) {
            e[i] = 0.3;
            e[i + 1] = 0.15;
        }
        let t = onset_times(&onset_strength(&e));
        assert_eq!(t.len(), 16);
        assert!((t[0] - 505.0).abs() < 11.0);
        assert!(onset_strength(&vec![0.0; 1000]).is_empty());
    }

    #[test]
    fn snaps_only_what_is_close() {
        let s = script(0.0);
        let g = s.actions[10].at;
        let mut p = vec![
            Action {
                at: g + 40,
                pos: 1.0,
            },
            Action {
                at: s.actions[20].at + 9,
                pos: 2.0,
            },
            Action {
                at: 900_000,
                pos: 3.0,
            },
        ];
        snap_to_strokes(&mut p, &s, 60.0);
        assert_eq!((p[0].at, p[1].at, p[2].at), (g, s.actions[20].at, 900_000));
    }
}
