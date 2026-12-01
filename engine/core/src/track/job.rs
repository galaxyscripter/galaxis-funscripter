//! One video's tracking job: a background thread, its sections, and the cache on disk.

use super::blend::{rhythm, Track};
use super::cover::{patch_rect, ALL, PATCHES};
use super::cuts::{CutFinder, CH, CW};
use super::flow::{Pyramid, Rect};
use super::follow::{camera, disparity, Look, Step};
use super::follower::{follower, PartFollower, Seed, Seen};
use super::frames::{first_pass, Frames, VideoInfo, VrDecode};
use super::plan::{Dots, Doubt, LookAt, Moment, Why};
pub use super::plan::{
    Kind, Lock, PartBox, Pin, Presence, Saved, Section, Stage, Status, BASE, TIP,
};
use super::pose::{PoseFollower, View as PoseView};
use super::region::{Region, SPLIT};
use super::result::{build, signals, Body, BuildOptions, Built, Raw, Section as Part};
pub use super::result::{Depth, Driver, Drivers, Gen};
use super::{align, result};
use crate::engine::LogFn;
use crate::funscript::Script;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Working width of the frames motion is followed on.
const WIDTH: usize = 384;
/// Frames followed at a time.
const CHUNK: usize = 60;
/// A box found again after a cut must match at least this well.
const FOUND: f32 = 0.66;
/// A box that matches its pins worse than this, for a while, has lost what it was on.
const LOST: f32 = 0.3;
/// Followed forward from one pin and back from the next, a box may differ by this many box
/// sizes before that stretch is in doubt.
const APART: f32 = 0.6;
/// A beat this clear is movement worth having, whatever the box looks like.
const BEAT: f32 = 0.2;

/// Boxes in picture coordinates, 0–1.
pub type Boxes = Vec<[f32; 4]>;

pub const SAVED_VERSION: u32 = 2;

/// A section whose movement is less certain than this asks for a box.
const UNSURE: f32 = 0.3;

#[derive(Debug, Clone)]
pub struct Params {
    pub video: PathBuf,
    /// Where the result is kept; loaded first if it is there.
    pub cache: Option<PathBuf>,
    pub vr: Option<VrDecode>,
    /// Shape of the picture the boxes were drawn on (VR: the video area).
    pub aspect: f64,
    pub audio: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Cuts,
    Tracking,
    Done,
    Failed,
}

#[derive(Clone, PartialEq)]
enum Request {
    /// The whole video, starting in this section. Splits at cuts first if asked.
    All { from: u32, cuts: bool },
    /// One section, from its pins.
    One(u32),
    /// Only these parts of a section, from their pins.
    Parts { id: u32, parts: Vec<u32> },
    /// Only look for cuts.
    Cuts,
    /// Look through a section for the moments its parts are worth placing at.
    Look { id: u32, parts: Vec<u32> },
    /// Only frames `a`…`b` of a section; `hold` = it must arrive where it is at `b`. `parts`:
    /// only these are followed (none = all of them).
    Range {
        id: u32,
        a: usize,
        b: usize,
        hold: bool,
        parts: Vec<u32>,
    },
    /// On from a frame, no further than the player has got.
    Live {
        id: u32,
        from: usize,
        parts: Vec<u32>,
    },
}

struct State {
    phase: Phase,
    /// 0–1, of the current phase.
    progress: f64,
    /// Times faster than playback.
    speed: f64,
    saved: Saved,
    error: Option<String>,
    /// Goes up whenever there is something new to draw or build.
    version: u64,
    requests: VecDeque<Request>,
    live: bool,
    /// Up to which frame live tracking has got.
    live_at: usize,
    /// Earlier states, for undo.
    snaps: VecDeque<(u32, Vec<Section>)>,
    next_snap: u32,
}

struct Shared {
    state: Mutex<State>,
    pause: AtomicBool,
    cancel: AtomicBool,
    /// Live tracking: the frame it may go to, and whether it should end.
    limit: AtomicUsize,
    halt: AtomicBool,
    log: LogFn,
    /// Small copy of the video made while finding cuts; deleted with the job.
    proxy: Mutex<Proxy>,
    /// Frames read lately: correcting a stretch reads the same ones over and over.
    frames: Mutex<Kept>,
}

pub struct Job {
    shared: Arc<Shared>,
    params: Params,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

/// One part in a section: where it was followed, and its points.
#[derive(Debug, Clone)]
pub struct PartView {
    pub id: u32,
    pub kind: Kind,
    pub seen: Vec<[f64; 2]>,
    pub pins_ms: Vec<f64>,
    /// How well it was seen, 0–1.
    pub sure: f32,
    pub stage: Stage,
    /// Points placed since it was last followed there.
    pub fresh: Vec<f64>,
    pub looks: Vec<f64>,
    /// Points that give no look.
    pub bare: Vec<f64>,
    pub nots: Vec<f64>,
    /// Points where it is covered that are remembered.
    pub covers: Vec<f64>,
    /// Points from which it is out of the picture.
    pub away: Vec<f64>,
    /// Moments it is worth placing at, and whether the section was looked through for it.
    pub moments: Vec<f64>,
    pub looked: bool,
    /// How steady its box is and how much its motion is smoothed, 0–1.
    pub steady: f32,
    pub soft: f32,
}

#[derive(Debug, Clone)]
pub struct SectionView {
    pub id: u32,
    pub start_ms: f64,
    pub end_ms: f64,
    pub status: Status,
    pub confidence: f32,
    pub pins_ms: Vec<f64>,
    /// From, to (ms) and why.
    pub doubts: Vec<(f64, f64, Why)>,
    pub rests: Vec<[f64; 2]>,
    /// Up to where it has been followed, and from where (ms).
    pub seen: Vec<[f64; 2]>,
    pub rev: u32,
    pub parts: Vec<PartView>,
    pub length: f32,
    pub drivers: Drivers,
    pub flip: bool,
    pub stale: bool,
    pub queued: bool,
    pub scene: u32,
    pub action: String,
    pub camera: u8,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct View {
    pub phase: Phase,
    pub progress: f64,
    pub speed: f64,
    pub paused: bool,
    pub error: Option<String>,
    pub version: u64,
    pub sections: Vec<SectionView>,
    /// Suggested markers.
    pub cuts_ms: Vec<f64>,
    /// Frames a second; 0 = not known yet.
    pub fps: f64,
    pub scanned: bool,
    /// Following along with the player.
    pub live: bool,
    /// How far it has got.
    pub live_ms: f64,
}

impl Job {
    pub fn new(params: Params, log: LogFn) -> Job {
        let mut saved = Saved::default();
        if let Some(c) = &params.cache {
            if let Some(s) = std::fs::read(c)
                .ok()
                .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
            {
                if s.version == SAVED_VERSION {
                    saved = s;
                }
            }
        }
        for k in 0..saved.sections.len() {
            if saved.sections[k].id == 0 {
                // From before sections had numbers.
                saved.sections[k].id = saved.new_id();
                saved.scanned = true;
            }
            let s = &mut saved.sections[k];
            if s.status == Status::Tracking {
                s.status = Status::Waiting;
            }
            for (i, b) in s
                .raw
                .iter_mut()
                .flat_map(|r| &mut Arc::make_mut(r).bodies)
                .enumerate()
            {
                if b.id == 0 {
                    b.id = i as u32 + 1;
                }
            }
            if s.stages.is_none() {
                // From before parts were confirmed: what was followed wants a look.
                let ids: Vec<u32> = s
                    .raw
                    .iter()
                    .flat_map(|r| r.bodies.iter().map(|b| b.id))
                    .collect();
                s.stages = Some(ids.into_iter().map(|i| (i, Stage::Check)).collect());
            }
        }
        saved.apart();
        let phase = if saved.complete {
            Phase::Done
        } else {
            Phase::Idle
        };
        Job {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    phase,
                    progress: 0.0,
                    speed: 0.0,
                    saved,
                    error: None,
                    version: 1,
                    requests: VecDeque::new(),
                    live: false,
                    live_at: 0,
                    snaps: VecDeque::new(),
                    next_snap: 0,
                }),
                proxy: Mutex::new(Proxy(None)),
                frames: Mutex::new(Kept::default()),
                pause: AtomicBool::new(false),
                cancel: AtomicBool::new(false),
                limit: AtomicUsize::new(0),
                halt: AtomicBool::new(false),
                log,
            }),
            params,
            thread: Mutex::new(None),
        }
    }

    fn frame(&self, ms: f64) -> usize {
        let fps = self.shared.state.lock().unwrap().saved.fps;
        (ms / 1000.0 * fps).round().max(0.0) as usize
    }

    /// Edits the sections, then saves.
    fn edit<T>(&self, f: impl FnOnce(&mut Saved) -> T) -> T {
        let r = {
            let mut s = self.shared.state.lock().unwrap();
            let r = f(&mut s.saved);
            s.version += 1;
            r
        };
        save(&self.shared, &self.params);
        r
    }

    /// Makes the video ready for markers and pins: one section, from start to end. Quick.
    pub fn prepare(&self) -> Result<(), String> {
        if !self.shared.state.lock().unwrap().saved.sections.is_empty() {
            return Ok(());
        }
        let info = VideoInfo::probe(&self.params.video)?;
        let (w, h) = size(&self.params, &info);
        let n = (info.duration_ms / 1000.0 * info.fps).round() as usize;
        if n < 8 {
            return Err("couldn't read frames from this video".into());
        }
        let mut s = self.shared.state.lock().unwrap();
        if s.saved.sections.is_empty() {
            s.saved = Saved {
                version: SAVED_VERSION,
                fps: info.fps,
                w,
                h,
                duration_ms: info.duration_ms,
                onsets: std::mem::take(&mut s.saved.onsets),
                across: true,
                ..Saved::default()
            };
            let id = s.saved.new_id();
            s.saved.sections.push(Section::new(id, 0, n));
            s.version += 1;
        }
        Ok(())
    }

    /// Puts a marker at `ms`; the number of the section that starts there.
    pub fn add_marker(&self, ms: f64) -> Option<u32> {
        let f = self.frame(ms);
        self.edit(|s| s.split(f))
    }

    /// Takes away the marker section `id` starts at.
    pub fn remove_marker(&self, id: u32) -> bool {
        self.edit(|s| s.merge(id))
    }

    pub fn move_marker(&self, id: u32, ms: f64) -> bool {
        let f = self.frame(ms);
        self.edit(|s| s.move_marker(id, f))
    }

    /// Names and groups sections: what is done in a scene, and which camera view each is.
    pub fn scene(&self, id: u32, what: &str, value: &str) {
        self.edit(|s| match what {
            "action" => s.set_action(id, value),
            "camera" => s.set_camera(id, value.parse().unwrap_or(0)),
            "label" => s.name_camera(id, value),
            "new" => {
                s.new_scene(id);
            }
            "join" => {
                s.join_scene(id);
            }
            _ => {}
        });
    }

    /// Makes every suggested cut a marker.
    pub fn use_cuts(&self) {
        self.edit(Saved::split_at_cuts);
    }

    /// Pins where everything is at `ms`.
    pub fn pin(&self, ms: f64, parts: Vec<PartBox>, background: Option<[f32; 4]>) -> Option<u32> {
        let frame = self.frame(ms);
        self.edit(|s| {
            s.put_pin(Pin {
                frame,
                parts,
                background,
            })
        })
    }

    pub fn unpin(&self, ms: f64) {
        let f = self.frame(ms);
        self.edit(|s| s.remove_pin(f));
    }

    /// What a part is and how tightly it holds, in the whole section.
    pub fn set_part(&self, section: u32, part: u32, kind: Kind, lock: Lock) {
        self.edit(|s| s.set_part(section, part, kind, lock));
    }

    pub fn remove_part(&self, section: u32, part: u32) {
        self.edit(|s| s.remove_part(section, part));
    }

    /// When a part is in the picture.
    pub fn set_presence(&self, section: u32, part: PartBox, ms: f64, what: Presence) {
        let f = self.frame(ms);
        self.edit(|s| s.set_presence(section, part, f, what));
    }

    pub fn set_background(&self, section: u32, b: Option<[f32; 4]>) {
        self.edit(|s| s.set_background(section, b));
    }

    /// How a section's script is made from its parts.
    pub fn set_gen(&self, id: u32, g: Gen) {
        self.edit(|s| {
            if let Some(k) = s.index(id) {
                let x = &mut s.sections[k];
                if x.drivers.gen != g {
                    x.drivers.gen = g;
                    x.signals = None;
                    x.rev += 1;
                }
            }
        });
    }

    pub fn set_drivers(&self, id: u32, d: Drivers) {
        self.edit(|s| {
            if let Some(k) = s.index(id) {
                let gen = std::mem::take(&mut s.sections[k].drivers.gen);
                s.sections[k].drivers = Drivers { gen, ..d };
                s.sections[k].signals = None;
                s.sections[k].rev += 1;
            }
        });
    }

    /// The doubtful stretch at `ms` is fine after all.
    pub fn trust(&self, ms: f64) {
        let f = self.frame(ms);
        self.edit(|s| {
            for x in &mut s.sections {
                x.doubts.retain(|d| f + 2 < d.a || f > d.b + 2);
            }
        });
    }

    /// The device rests between two moments, or doesn't any more.
    pub fn rest(&self, from_ms: f64, to_ms: f64, on: bool) {
        let (a, b) = (self.frame(from_ms), self.frame(to_ms));
        self.edit(|s| s.set_rests(a, b, on));
    }

    pub fn move_pin(&self, from_ms: f64, to_ms: f64) -> bool {
        let (a, b) = (self.frame(from_ms), self.frame(to_ms));
        self.edit(|s| s.move_pin(a, b))
    }

    /// Tracks a stretch again, from where things are at its start, through the pins in it, to
    /// where they are at its end.
    pub fn retrack(&self, from_ms: f64, to_ms: f64) -> bool {
        self.retrack_parts(from_ms, to_ms, &[])
    }

    /// The same, only these parts.
    pub fn retrack_parts(&self, from_ms: f64, to_ms: f64, parts: &[u32]) -> bool {
        let (a, b) = (self.frame(from_ms), self.frame(to_ms));
        let id = {
            let s = self.shared.state.lock().unwrap();
            let Some(k) = s.saved.at((a + b) / 2) else {
                return false;
            };
            let x = &s.saved.sections[k];
            if b.min(x.end) < a.max(x.first) + 8 {
                return false;
            }
            (x.id, a.max(x.first), b.min(x.end))
        };
        self.ask(Request::Range {
            id: id.0,
            a: id.1,
            b: id.2,
            hold: true,
            parts: parts.to_vec(),
        });
        true
    }

    /// Carries a correction of one part at `ms` through, up to its next pin or the section's
    /// end. Nothing before it and no other part changes.
    pub fn carry(&self, ms: f64, part: u32) -> bool {
        let f = self.frame(ms);
        let r = {
            let s = self.shared.state.lock().unwrap();
            let Some(k) = s.saved.at(f) else { return false };
            let x = &s.saved.sections[k];
            // Where this very part was followed.
            let own = |i: usize| -> bool {
                x.raw.as_ref().is_some_and(|r| {
                    r.seen_at(i)
                        && r.bodies
                            .iter()
                            .any(|b| b.id == part && b.rect.get(i).is_some_and(|q| q[2] >= 0.0))
                })
            };
            let first = x.raw.as_ref().map_or(0, |r| r.first);
            let known = f >= first && own(f - first);
            if !known || x.status == Status::Tracking {
                return false;
            }
            let next = s.saved.next_pin(k, f, &[part]);
            // Only as far as it has been followed.
            let seen = (f..x.end).find(|k| !own(k - first)).unwrap_or(x.end);
            let b = next.map_or(x.end, |n| n + 1).min(seen);
            if b < f + 8 {
                return false;
            }
            Request::Range {
                id: x.id,
                a: f,
                b,
                hold: next.is_some_and(|n| n + 1 <= seen),
                parts: sorted(&[part]),
            }
        };
        self.ask(r);
        true
    }

    /// Follows parts again around their new points: each from its point before to its point
    /// after, from both sides, so nothing jumps. None = every part with new points.
    pub fn redo(&self, id: u32, parts: &[u32]) -> bool {
        let todo: Vec<(u32, usize, usize, bool)> = {
            let s = self.shared.state.lock().unwrap();
            let Some(x) = s.saved.index(id).map(|k| &s.saved.sections[k]) else {
                return false;
            };
            let mut out: Vec<(u32, usize, usize, bool)> = Vec::new();
            for (part, f) in &x.fresh {
                if !parts.is_empty() && !parts.contains(part) {
                    continue;
                }
                let new = |g: usize| x.fresh.iter().any(|y| y.0 == *part && y.1 == g);
                let own: Vec<usize> = x
                    .pins
                    .iter()
                    .filter(|p| p.parts.iter().any(|b| b.id == *part))
                    .map(|p| p.frame)
                    .filter(|g| !new(*g))
                    .collect();
                let a = own.iter().rev().find(|g| **g < *f).copied();
                let b = own.iter().find(|g| **g > *f).copied();
                let t = (
                    *part,
                    a.unwrap_or(x.first),
                    b.map_or(x.end, |b| b + 1),
                    b.is_some(),
                );
                if !out.contains(&t) {
                    out.push(t);
                }
            }
            out
        };
        for (part, a, b, hold) in &todo {
            self.ask(Request::Range {
                id,
                a: *a,
                b: *b,
                hold: *hold,
                parts: vec![*part],
            });
        }
        !todo.is_empty()
    }

    /// Follows on from `ms`, along with the player.
    pub fn live(&self, ms: f64) -> bool {
        self.live_parts(ms, &[])
    }

    /// The same, only these parts.
    pub fn live_parts(&self, ms: f64, parts: &[u32]) -> bool {
        let f = self.frame(ms);
        let id = {
            let s = self.shared.state.lock().unwrap();
            s.saved.at(f).map(|k| s.saved.sections[k].id)
        };
        let Some(id) = id else { return false };
        self.shared.halt.store(false, Ordering::Relaxed);
        self.shared.limit.store(f, Ordering::Relaxed);
        self.shared.state.lock().unwrap().live_at = f;
        self.ask(Request::Live {
            id,
            from: f,
            parts: sorted(parts),
        });
        true
    }

    /// Where the player is: live tracking keeps a little ahead of it.
    pub fn live_to(&self, ms: f64) {
        let f = self.frame(ms);
        self.shared.limit.store(f, Ordering::Relaxed);
    }

    /// Ends live tracking; what was followed stays.
    pub fn live_end(&self) {
        self.shared.halt.store(true, Ordering::Relaxed);
    }

    /// Keeps the sections as they are now, for undo. Cheap: motion is shared, not copied.
    pub fn snap(&self) -> u32 {
        let mut s = self.shared.state.lock().unwrap();
        s.next_snap += 1;
        let id = s.next_snap;
        let now = s.saved.sections.clone();
        s.snaps.push_back((id, now));
        if s.snaps.len() > 80 {
            s.snaps.pop_front();
        }
        id
    }

    /// Back (or forward) to how things were. False while tracking.
    pub fn restore(&self, id: u32) -> bool {
        {
            let mut s = self.shared.state.lock().unwrap();
            if s.phase == Phase::Tracking || s.phase == Phase::Cuts {
                return false;
            }
            let Some(old) = s.snaps.iter().find(|x| x.0 == id).map(|x| x.1.clone()) else {
                return false;
            };
            let next = old.iter().map(|x| x.id).max().unwrap_or(0);
            s.saved.next_id = s.saved.next_id.max(next);
            s.saved.sections = old;
            s.saved.complete = s.saved.sections.iter().any(|x| x.raw.is_some());
            s.phase = settled(&s.saved);
        }
        self.edit(|_| ());
        true
    }

    /// Forgets what was tracked in a section, and its pins.
    pub fn clear(&self, id: u32) {
        self.edit(|s| {
            let Some(k) = s.index(id) else { return };
            let x = &s.sections[k];
            if x.status == Status::Tracking {
                return;
            }
            s.sections[k] = Section::new(x.id, x.first, x.end);
        });
    }

    fn ask(&self, r: Request) {
        {
            let mut s = self.shared.state.lock().unwrap();
            if !s.requests.contains(&r) {
                s.requests.push_back(r);
            }
            s.version += 1;
        }
        self.wake();
    }

    /// Tracks one section from its pins.
    pub fn track(&self, id: u32) {
        self.ask(Request::One(id));
    }

    /// Follows only these parts through a section, from their pins. The others stay.
    pub fn track_parts(&self, id: u32, parts: &[u32]) {
        self.ask(Request::Parts {
            id,
            parts: sorted(parts),
        });
    }

    pub fn confirm(&self, id: u32, part: u32, on: bool) {
        self.edit(|s| s.confirm(id, part, on));
    }

    /// Remembers how a part looks at `ms` (`not`: that this isn't it).
    pub fn remember(&self, ms: f64, part: u32, rect: [f32; 4], rot: f32, dots: Dots, not: bool) {
        let frame = self.frame(ms);
        self.edit(|s| {
            s.remember(
                LookAt {
                    part,
                    frame,
                    rect,
                    rot,
                    dots,
                    covered: false,
                },
                not,
            )
        });
    }

    pub fn forget(&self, ms: f64, part: u32, not: bool) {
        let frame = self.frame(ms);
        self.edit(|s| s.forget(part, frame, not));
    }

    /// Distance from base to tip, in picture widths, when it isn't foreshortened.
    pub fn set_length(&self, id: u32, length: f32) {
        self.edit(|s| {
            if let Some(k) = s.index(id) {
                s.sections[k].length = length.clamp(0.0, 2.0);
            }
        });
    }

    /// How much these parts' motion is smoothed in a section, 0–1.
    pub fn set_soft(&self, id: u32, parts: &[u32], k: f32) {
        self.edit(|s| {
            if let Some(i) = s.index(id) {
                let x = &mut s.sections[i];
                x.soft.retain(|p| !parts.contains(&p.0));
                x.soft.extend(parts.iter().map(|p| (*p, k.clamp(0.0, 1.0))));
                x.signals = None;
                x.rev += 1;
            }
        });
    }

    /// How steady these parts' boxes are in a section, 0–1.
    pub fn set_steady(&self, id: u32, parts: &[u32], k: f32) {
        self.edit(|s| {
            if let Some(i) = s.index(id) {
                let x = &mut s.sections[i];
                x.steady.retain(|p| !parts.contains(&p.0));
                x.steady
                    .extend(parts.iter().map(|p| (*p, k.clamp(0.0, 1.0))));
                x.signals = None;
                x.rev += 1;
            }
        });
    }

    /// A small grey picture of a spot at `ms` (side by side pixels, `size` × `size`).
    pub fn look(&self, ms: f64, rect: [f32; 4], size: usize) -> Option<Vec<u8>> {
        let f = self.still(ms)?;
        let (w, h) = (f.w() as f32, f.h() as f32);
        let r = Rect {
            x: rect[0] * w,
            y: rect[1] * h,
            w: rect[2] * w,
            h: rect[3] * h,
        };
        let px = super::flow::patch(&f.levels[0], r, size, size);
        Some(px.into_iter().map(|v| v.clamp(0.0, 255.0) as u8).collect())
    }

    /// Good spots for dots within a box, 0–1 of it.
    pub fn suggest_dots(&self, ms: f64, rect: [f32; 4], n: usize) -> Vec<[f32; 2]> {
        let Some(f) = self.still(ms) else {
            return Vec::new();
        };
        let (w, h) = (f.w() as f32, f.h() as f32);
        let r = Rect {
            x: (rect[0] + rect[2] * 0.15) * w,
            y: (rect[1] + rect[3] * 0.15) * h,
            w: rect[2] * 0.7 * w,
            h: rect[3] * 0.7 * h,
        };
        super::flow::corners_at(&f, r, 3, &[], &[], 12.0)
            .into_iter()
            .take(n)
            .map(|p| [(p.0 / w - rect[0]) / rect[2], (p.1 / h - rect[1]) / rect[3]])
            .collect()
    }

    /// Frames that were decoded elsewhere already (tests that follow the same stretches again and
    /// again).
    #[doc(hidden)]
    pub fn preload(&self, first: usize, size: (usize, usize), frames: &[Arc<Vec<u8>>]) {
        let mut k = self.shared.frames.lock().unwrap();
        k.fit(size);
        for (i, b) in frames.iter().enumerate() {
            k.put(first + i, b);
        }
    }

    /// A look from anywhere in the video, for a section.
    #[doc(hidden)]
    pub fn look_for(&self, id: u32, frame: usize, b: &PartBox) {
        self.edit(|s| {
            if let Some(k) = s.index(id) {
                s.sections[k].album.push(LookAt {
                    part: b.id,
                    frame,
                    rect: b.rect,
                    rot: b.rot,
                    covered: b.covered,
                    dots: b.dots,
                });
            }
        });
    }

    fn still(&self, ms: f64) -> Option<Pyramid> {
        let frame = self.frame(ms);
        let info = VideoInfo::probe(&self.params.video).ok()?;
        let (w, h) = size(&self.params, &info);
        let kept = self.shared.frames.lock().unwrap().all.get(&frame).cloned();
        let b = match kept {
            Some(b) => b,
            None => {
                let vr = self.params.vr.as_ref();
                let mut f = Frames::open(&info, ms, w, h, vr, false).ok()?;
                Arc::new(f.next_frame()?)
            }
        };
        (b.len() >= w * h).then(|| Pyramid::new(w, h, &b[..w * h]))
    }

    /// Looks through a section for the moments its parts are worth placing at by hand.
    pub fn look_through(&self, id: u32, parts: &[u32]) {
        self.ask(Request::Look {
            id,
            parts: parts.to_vec(),
        });
    }

    /// These parts needn't be placed at a moment; `None` = at none of them.
    pub fn skip_moment(&self, id: u32, ms: Option<f64>, parts: &[u32]) {
        let frame = ms.map(|ms| self.frame(ms));
        self.edit(|s| {
            let Some(k) = s.index(id) else { return };
            let x = &mut s.sections[k];
            for m in &mut x.moments {
                if frame.is_none_or(|f| m.frame.abs_diff(f) <= 1) {
                    m.parts.retain(|p| !parts.contains(p));
                    m.guess.retain(|b| !parts.contains(&b.id));
                }
            }
            x.moments.retain(|m| !m.parts.is_empty());
        });
    }

    /// Looks for cuts, as suggested markers.
    pub fn find_cuts(&self) {
        self.ask(Request::Cuts);
    }

    /// Tracks everything that isn't yet, starting with the section at `ms`: sections with pins
    /// from those, the rest by finding the same parts again.
    pub fn track_all(&self, ms: f64, cuts: bool) -> Result<(), String> {
        self.prepare()?;
        let f = self.frame(ms);
        let from = {
            let s = self.shared.state.lock().unwrap();
            s.saved
                .at(f)
                .map(|k| s.saved.sections[k].id)
                .ok_or("no such moment")?
        };
        self.ask(Request::All { from, cuts });
        Ok(())
    }

    /// Tracks the whole video anew from plain boxes at `time_ms`.
    pub fn start(
        &self,
        time_ms: f64,
        boxes: Boxes,
        background: Option<[f32; 4]>,
    ) -> Result<(), String> {
        self.prepare()?;
        self.pin(time_ms, Pin::boxes(&boxes, None).parts, background);
        self.track_all(time_ms, true)
    }

    /// Marks a section as rest (nothing happens in it), or opens it up again.
    pub fn set_rest(&self, id: u32, rest: bool) {
        self.edit(|s| {
            if let Some(x) = s.index(id).map(|k| &mut s.sections[k]) {
                if x.status == Status::Tracking {
                    return;
                }
                x.status = if rest {
                    Status::Rest
                } else if x.raw.is_some() {
                    Status::Tracked
                } else {
                    Status::Waiting
                };
            }
        });
    }

    /// Turns a section's stroke over (it was tracked the wrong way up).
    pub fn flip(&self, id: u32) {
        self.edit(|s| {
            if let Some(x) = s.index(id).map(|k| &mut s.sections[k]) {
                x.flip = !x.flip;
            }
        });
    }

    fn wake(&self) {
        let mut t = self.thread.lock().unwrap();
        // A running thread takes new requests by itself.
        if t.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        self.shared.cancel.store(false, Ordering::Relaxed);
        self.shared.pause.store(false, Ordering::Relaxed);
        {
            let mut s = self.shared.state.lock().unwrap();
            s.phase = Phase::Tracking;
            s.progress = 0.0;
            s.speed = 0.0;
            s.error = None;
        }
        let (shared, params) = (self.shared.clone(), self.params.clone());
        *t = std::thread::Builder::new()
            .name("galaxy-track".into())
            .spawn(move || {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(&shared, &params)
                }));
                let error = match r {
                    Ok(Ok(())) => None,
                    Ok(Err(e)) => Some(e),
                    Err(_) => Some("tracking stopped unexpectedly".to_string()),
                };
                if let Some(e) = error {
                    (shared.log)("error", &format!("tracking: {e}"));
                    let mut s = shared.state.lock().unwrap_or_else(|p| p.into_inner());
                    s.phase = Phase::Failed;
                    s.error = Some(e);
                    s.version += 1;
                }
            })
            .ok();
    }

    pub fn pause(&self, on: bool) {
        self.shared.pause.store(on, Ordering::Relaxed);
    }

    /// Stops and waits for the thread to end. What was tracked so far stays.
    pub fn cancel(&self) {
        self.shared.halt.store(true, Ordering::Relaxed);
        self.shared.cancel.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.lock().unwrap().take() {
            let _ = t.join();
        }
        let mut s = self.shared.state.lock().unwrap();
        s.requests.clear();
        for x in &mut s.saved.sections {
            if x.status == Status::Tracking {
                x.status = if x.raw.is_some() {
                    Status::Tracked
                } else {
                    Status::Waiting
                };
            }
        }
        s.phase = settled(&s.saved);
        s.version += 1;
        drop(s);
        save(&self.shared, &self.params);
    }

    /// Forgets everything tracked, on disk too.
    pub fn discard(&self) {
        self.cancel();
        if let Some(c) = &self.params.cache {
            let _ = std::fs::remove_file(c);
        }
        let mut s = self.shared.state.lock().unwrap();
        s.saved = Saved::default();
        s.phase = Phase::Idle;
        s.version += 1;
    }

    pub fn view(&self) -> View {
        let s = self.shared.state.lock().unwrap();
        let ms = |f: usize| f as f64 * 1000.0 / s.saved.fps.max(1.0);
        View {
            phase: s.phase,
            progress: s.progress,
            speed: s.speed,
            paused: self.shared.pause.load(Ordering::Relaxed),
            error: s.error.clone(),
            version: s.version,
            sections: s
                .saved
                .sections
                .iter()
                .map(|x| SectionView {
                    id: x.id,
                    start_ms: ms(x.first),
                    end_ms: ms(x.end),
                    status: x.status,
                    confidence: x.confidence,
                    pins_ms: x.pins.iter().map(|p| ms(p.frame)).collect(),
                    doubts: x.doubts.iter().map(|d| (ms(d.a), ms(d.b), d.why)).collect(),
                    rests: x.rests.iter().map(|d| [ms(d[0]), ms(d[1])]).collect(),
                    seen: x
                        .raw
                        .as_ref()
                        .map(|r| followed(r))
                        .unwrap_or_default()
                        .iter()
                        .map(|d| [ms(d[0]), ms(d[1])])
                        .collect(),
                    rev: x.rev,
                    parts: part_views(x, &s.saved, &ms),
                    length: x.length,
                    drivers: x.drivers.clone(),
                    flip: x.flip,
                    stale: x.stale,
                    queued: s.requests.contains(&Request::One(x.id)),
                    scene: x.group(),
                    action: x.action.clone(),
                    camera: x.camera,
                    label: x.label.clone(),
                })
                .collect(),
            cuts_ms: s.saved.cuts.iter().map(|c| ms(*c)).collect(),
            fps: s.saved.fps,
            scanned: s.saved.scanned,
            live: s.live,
            live_ms: ms(s.live_at),
        }
    }

    /// Where everything is at `ms`: as tracked (true), or between the pins.
    pub fn layout_at(&self, ms: f64) -> (Vec<PartBox>, Option<[f32; 4]>, bool) {
        let s = self.shared.state.lock().unwrap();
        let f = (ms / 1000.0 * s.saved.fps).round().max(0.0) as usize;
        let (parts, tracked) = s.saved.layout_at(f);
        let bg = s.saved.at(f).and_then(|k| {
            let x = &s.saved.sections[k];
            x.background
                .or_else(|| x.pins.iter().find_map(|p| p.background))
        });
        (parts, bg, tracked)
    }

    /// Which dots of which parts can be seen at `ms`, as bits; only where that is known.
    pub fn dots_at(&self, ms: f64) -> Vec<(u32, u32)> {
        let s = self.shared.state.lock().unwrap();
        let f = (ms / 1000.0 * s.saved.fps).round().max(0.0) as usize;
        let Some(r) = s.saved.at(f).and_then(|k| s.saved.sections[k].raw.as_ref()) else {
            return Vec::new();
        };
        let Some(i) = f.checked_sub(r.first) else {
            return Vec::new();
        };
        r.bodies
            .iter()
            .filter_map(|b| Some((b.id, *b.dots.get(i)?)))
            .filter(|b| b.1 != 0)
            .map(|b| (b.0, b.1 & 0x3fff_ffff))
            .collect()
    }

    /// Parts with something in front of them at `ms`.
    pub fn covered_at(&self, ms: f64) -> Vec<u32> {
        let s = self.shared.state.lock().unwrap();
        let f = (ms / 1000.0 * s.saved.fps).round().max(0.0) as usize;
        let Some(r) = s.saved.at(f).and_then(|k| s.saved.sections[k].raw.as_ref()) else {
            return Vec::new();
        };
        let Some(i) = f.checked_sub(r.first) else {
            return Vec::new();
        };
        r.bodies
            .iter()
            .filter(|b| b.rect.get(i).is_some_and(|q| q[2] > 0.0))
            .filter(|b| {
                // A part that is measured: nothing to be measured of it.
                if b.cells.is_empty() {
                    return b.q.get(i).is_some_and(|q| *q <= 0.0);
                }
                b.cells
                    .iter()
                    .all(|c| c.q.get(i).is_some_and(|q| *q <= 0.0))
            })
            .map(|b| b.id)
            .collect()
    }

    /// The followed boxes at `ms`, if that moment is tracked.
    pub fn boxes_at(&self, ms: f64) -> Boxes {
        let (parts, _, tracked) = self.layout_at(ms);
        parts
            .into_iter()
            .filter(|p| tracked && p.kind.drives() && !p.gone)
            .map(|p| p.rect)
            .collect()
    }

    /// Works out the signals of sections that have none yet (those that touch a stretch, ms).
    fn ready_signals(&self, only: Option<[f64; 2]>) {
        let (todo, fps) = {
            let s = self.shared.state.lock().unwrap();
            let ms = |f: usize| f as f64 * 1000.0 / s.saved.fps.max(1.0);
            let todo: Vec<_> = s
                .saved
                .sections
                .iter()
                .filter(|x| x.signals.is_none())
                .filter(|x| only.is_none_or(|o| ms(x.first) < o[1] && ms(x.end) > o[0]))
                .filter_map(|x| {
                    let k = s.saved.index(x.id)?;
                    Some((x.id, x.raw.clone()?, s.saved.calm(k)?, x.drivers.clone()))
                })
                .collect();
            (todo, s.saved.fps as f32)
        };
        for (id, raw, calm, drivers) in todo {
            let g = signals(&calm, fps, &drivers);
            let mut s = self.shared.state.lock().unwrap();
            let Some(k) = s.saved.index(id) else { continue };
            let x = &mut s.saved.sections[k];
            if x.raw.as_ref().is_some_and(|r| Arc::ptr_eq(r, &raw)) && x.drivers == drivers {
                x.confidence = g.confidence[0];
                x.signals = Some(g);
            }
        }
    }

    /// Like `build`, only for the sections that touch a stretch (ms): quick in a long video.
    pub fn build_for(
        &self,
        stretch: [f64; 2],
        strength: f32,
        stroke: Option<&Script>,
        line_up: bool,
        use_audio: bool,
    ) -> Built {
        self.ready_signals(Some(stretch));
        self.make(Some(stretch), strength, stroke, line_up, use_audio)
    }

    pub fn build(
        &self,
        strength: f32,
        stroke: Option<&Script>,
        line_up: bool,
        use_audio: bool,
    ) -> Built {
        self.ready_signals(None);
        self.make(None, strength, stroke, line_up, use_audio)
    }

    fn make(
        &self,
        only: Option<[f64; 2]>,
        strength: f32,
        stroke: Option<&Script>,
        line_up: bool,
        use_audio: bool,
    ) -> Built {
        // Copy what's needed out, so building never holds up the tracker.
        let (sections, fps, onsets) = {
            let s = self.shared.state.lock().unwrap();
            (
                s.saved.sections.clone(),
                s.saved.fps,
                s.saved.onsets.clone(),
            )
        };
        let ms = |f: usize| f as f64 * 1000.0 / fps.max(1.0);
        let parts: Vec<Part> = sections
            .iter()
            .map(|x| {
                let on = x.status == Status::Tracked
                    && only.is_none_or(|o| ms(x.first) < o[1] && ms(x.end) > o[0]);
                Part {
                    start_ms: ms(x.first),
                    end_ms: ms(x.end),
                    raw: if on { x.raw.as_deref() } else { None },
                    signals: if on { x.signals.as_ref() } else { None },
                    flip: x.flip,
                    rests: x.rests.iter().map(|d| [ms(d[0]), ms(d[1])]).collect(),
                    sense: x.drivers.gen.sense,
                    // The highest and lowest moment can't be set any more; those set before have no effect.
                    range: (None, None),
                    even: x.drivers.gen.even,
                    detail: x.drivers.gen.detail,
                    settle: x.drivers.gen.settle,
                    touch: x.drivers.gen.touch,
                }
            })
            .collect();
        build(
            &parts,
            &BuildOptions {
                fps,
                strength,
                stroke,
                onsets: &onsets,
                line_up,
                use_audio,
            },
        )
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.lock().unwrap().take() {
            let _ = t.join();
        }
    }
}

// ── The worker ──────────────────────────────────────────────────────────────

fn part_views(x: &Section, saved: &Saved, ms: &dyn Fn(usize) -> f64) -> Vec<PartView> {
    let mut ids: BTreeMap<u32, Kind> = BTreeMap::new();
    let k = saved.index(x.id).unwrap_or(0);
    for p in saved.parts_of(k) {
        ids.insert(p.id, p.kind);
    }
    for b in x.raw.iter().flat_map(|r| &r.bodies) {
        ids.entry(b.id).or_insert(b.kind);
    }
    ids.into_iter()
        .map(|(id, kind)| {
            let body = x
                .raw
                .as_ref()
                .and_then(|r| r.bodies.iter().find(|b| b.id == id));
            let mut seen: Vec<[usize; 2]> = Vec::new();
            let (mut sum, mut n) = (0.0, 0);
            if let (Some(r), Some(b)) = (&x.raw, body) {
                for (i, q) in b.rect.iter().enumerate() {
                    if q[2] < 0.0 || !r.seen_at(i) {
                        continue;
                    }
                    let f = r.first + i;
                    match seen.last_mut() {
                        Some(d) if d[1] == f => d[1] = f + 1,
                        _ => seen.push([f, f + 1]),
                    }
                    sum += b.q[i];
                    n += 1;
                }
            }
            let list = |l: &[LookAt]| -> Vec<f64> {
                l.iter()
                    .filter(|l| l.part == id)
                    .map(|l| ms(l.frame))
                    .collect()
            };
            PartView {
                id,
                kind,
                seen: seen.iter().map(|d| [ms(d[0]), ms(d[1])]).collect(),
                pins_ms: x
                    .pins
                    .iter()
                    .filter(|p| p.parts.iter().any(|b| b.id == id))
                    .map(|p| ms(p.frame))
                    .collect(),
                sure: if n > 0 { sum / n as f32 } else { 0.0 },
                stage: x.stage(id),
                fresh: x
                    .fresh
                    .iter()
                    .filter(|f| f.0 == id)
                    .map(|f| ms(f.1))
                    .collect(),
                bare: x
                    .pins
                    .iter()
                    .filter(|p| {
                        p.parts
                            .iter()
                            .any(|b| b.id == id && (b.gone || b.covered || b.no_look))
                    })
                    .map(|p| ms(p.frame))
                    .collect(),
                looks: list(&x.album),
                nots: list(&x.nots),
                moments: x
                    .moments
                    .iter()
                    .filter(|m| m.parts.is_empty() || m.parts.contains(&id))
                    .map(|m| ms(m.frame))
                    .collect(),
                looked: x.looked.contains(&id),
                soft: x.soft.iter().find(|p| p.0 == id).map_or(0.0, |p| p.1),
                steady: x
                    .steady
                    .iter()
                    .find(|p| p.0 == id)
                    .map_or(super::steady::USUAL, |p| p.1),
                away: x
                    .pins
                    .iter()
                    .filter(|p| p.parts.iter().any(|b| b.id == id && b.gone))
                    .map(|p| ms(p.frame))
                    .collect(),
                covers: x
                    .pins
                    .iter()
                    .filter(|p| {
                        p.parts
                            .iter()
                            .any(|b| b.id == id && b.covered && !b.gone && !b.no_look)
                    })
                    .map(|p| ms(p.frame))
                    .collect(),
            }
        })
        .collect()
}

fn sorted(parts: &[u32]) -> Vec<u32> {
    let mut v = parts.to_vec();
    v.sort_unstable();
    v.dedup();
    v
}

/// Frames kept in memory, small enough not to matter.
#[derive(Default)]
struct Kept {
    size: (usize, usize),
    bytes: usize,
    all: BTreeMap<usize, Arc<Vec<u8>>>,
}

const KEEP_BYTES: usize = 360 << 20;

impl Kept {
    fn fit(&mut self, size: (usize, usize)) {
        if self.size != size {
            *self = Kept {
                size,
                ..Kept::default()
            };
        }
    }

    fn put(&mut self, at: usize, b: &Arc<Vec<u8>>) {
        if self.all.insert(at, b.clone()).is_none() {
            self.bytes += b.len();
        }
        while self.bytes > KEEP_BYTES {
            // Whichever end is further away goes.
            let (lo, hi) = (
                self.all.keys().next().copied().unwrap_or(at),
                self.all.keys().next_back().copied().unwrap_or(at),
            );
            let far = if at.abs_diff(lo) > at.abs_diff(hi) {
                lo
            } else {
                hi
            };
            match self.all.remove(&far) {
                Some(b) => self.bytes -= b.len(),
                None => break,
            }
        }
    }
}

/// Frames one after the other: from memory, else from the video.
struct Source {
    pos: usize,
    open: Option<(Frames, usize)>,
}

impl Source {
    fn new(pos: usize) -> Source {
        Source { pos, open: None }
    }

    fn next(&mut self, c: &Ctx) -> Result<Option<Arc<Vec<u8>>>, String> {
        let have = c.sh.frames.lock().unwrap().all.get(&self.pos).cloned();
        if let Some(b) = have {
            self.pos += 1;
            return Ok(Some(b));
        }
        if self.open.as_ref().is_none_or(|o| o.1 != self.pos) {
            // A few frames further on: reading over them is quicker than opening it again.
            let skip = self
                .open
                .as_ref()
                .filter(|o| o.1 < self.pos && self.pos - o.1 < 240)
                .map(|o| self.pos - o.1);
            match (skip, &mut self.open) {
                (Some(n), Some((f, at))) => {
                    for _ in 0..n {
                        f.next_frame();
                        *at += 1;
                    }
                }
                _ => self.open = Some((open_at(c, self.pos)?, self.pos)),
            }
        }
        let Some((f, at)) = &mut self.open else {
            return Ok(None);
        };
        let Some(b) = f.next_frame().map(Arc::new) else {
            return Ok(None);
        };
        *at += 1;
        c.sh.frames.lock().unwrap().put(self.pos, &b);
        self.pos += 1;
        Ok(Some(b))
    }
}

/// A part that is already followed: in front of, or carrying, what is followed now.
struct Known {
    id: u32,
    kind: Kind,
    first: usize,
    rect: Vec<[f32; 4]>,
}

impl Known {
    fn at(&self, frame: usize) -> Option<Rect> {
        let q = self.rect.get(frame.checked_sub(self.first)?)?;
        (q[2] > 0.0).then_some(Rect {
            x: q[0],
            y: q[1],
            w: q[2],
            h: q[3],
        })
    }
}

/// Only these parts of the pins (none = all), and what keeps others out of them.
fn focus(pins: &[Pin], parts: &[u32]) -> Vec<Pin> {
    if parts.is_empty() {
        return pins.to_vec();
    }
    pins.iter()
        .map(|p| Pin {
            parts: p
                .parts
                .iter()
                .filter(|b| parts.contains(&b.id) || b.kind == Kind::Ignore)
                .copied()
                .collect(),
            ..p.clone()
        })
        .filter(|p| !p.parts.is_empty())
        .collect()
}

/// The parts of a section that are followed already and aren't followed now.
fn known(x: &Section, pins: &[Pin], parts: &[u32]) -> Vec<Known> {
    if parts.is_empty() {
        return Vec::new();
    }
    let now = |id: u32| pins.iter().any(|p| p.parts.iter().any(|b| b.id == id));
    x.raw
        .iter()
        .flat_map(|r| r.bodies.iter().map(move |b| (r.first, b)))
        .filter(|(_, b)| !now(b.id))
        .map(|(first, b)| Known {
            id: b.id,
            kind: b.kind,
            first,
            rect: b.rect.clone(),
        })
        .collect()
}

fn settled(s: &Saved) -> Phase {
    if s.complete || s.sections.iter().any(|x| x.raw.is_some()) {
        Phase::Done
    } else {
        Phase::Idle
    }
}

fn size(p: &Params, info: &VideoInfo) -> (usize, usize) {
    let aspect = if p.vr.is_some() {
        p.aspect
    } else {
        info.w as f64 / info.h as f64
    };
    info.size_for(WIDTH, aspect.clamp(0.4, 4.0))
}

/// Waits while paused; true = stop.
fn stopping(sh: &Shared) -> bool {
    while sh.pause.load(Ordering::Relaxed) && !sh.cancel.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
    }
    sh.cancel.load(Ordering::Relaxed)
}

fn save(sh: &Shared, p: &Params) {
    let Some(path) = &p.cache else { return };
    let saved = sh.state.lock().unwrap().saved.clone();
    if saved.sections.is_empty() {
        return;
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("tmp");
    let ok = serde_json::to_vec(&saved)
        .ok()
        .and_then(|b| std::fs::write(&tmp, b).ok())
        .and_then(|_| std::fs::rename(&tmp, path).ok());
    if ok.is_none() {
        (sh.log)("warn", "tracking: couldn't save the result");
    }
}

struct Ctx<'a> {
    sh: &'a Shared,
    p: &'a Params,
    info: VideoInfo,
    w: usize,
    h: usize,
    /// Parts as they looked in sections followed so far, and their layout there.
    looks: Vec<Vec<(PartBox, Look)>>,
    /// Where the parts last were, for a shot they can't be recognised in.
    last: Vec<PartBox>,
    background: Option<Rect>,
    known: Vec<Known>,
    album: Vec<LookAt>,
    /// Where each part's dots are at its first point, and how large it is there.
    models: BTreeMap<u32, (Vec<(f32, f32)>, (f32, f32))>,
    nots: Vec<LookAt>,
    /// Base to tip when it isn't foreshortened, pixels (0 = as pinned).
    length: f32,
    both_eyes: bool,
    frames_done: usize,
    frames_all: usize,
    started: Instant,
}

impl Ctx<'_> {
    fn rect(&self, b: &[f32; 4]) -> Rect {
        Rect {
            x: b[0] * self.w as f32,
            y: b[1] * self.h as f32,
            w: (b[2] * self.w as f32).max(12.0),
            h: (b[3] * self.h as f32).max(12.0),
        }
    }

    fn unit(&self, r: &Rect) -> [f32; 4] {
        let (w, h) = (self.w as f32, self.h as f32);
        [r.x / w, r.y / h, r.w / w, r.h / h]
    }

    fn pins(&self, id: u32) -> Vec<Pin> {
        let s = self.sh.state.lock().unwrap();
        s.saved
            .index(id)
            .map(|k| s.saved.sections[k].pins.clone())
            .filter(|p: &Vec<Pin>| p.iter().any(Pin::has_driver))
            .unwrap_or_default()
    }

    fn status(&self, id: u32) -> Option<Status> {
        let s = self.sh.state.lock().unwrap();
        s.saved.index(id).map(|k| s.saved.sections[k].status)
    }
}

fn run(sh: &Shared, p: &Params) -> Result<(), String> {
    let info = VideoInfo::probe(&p.video)?;
    let (w, h) = size(p, &info);
    {
        let mut s = sh.state.lock().unwrap();
        sh.frames.lock().unwrap().fit((w, h));
        if s.saved.w != w || s.saved.h != h {
            // Another view of the video: what was followed in the old one doesn't fit.
            (s.saved.w, s.saved.h) = (w, h);
            for x in &mut s.saved.sections {
                x.raw = None;
                x.signals = None;
            }
        }
    }
    let both_eyes = p.vr.as_ref().is_some_and(|v| v.stereo != "mono");
    let mut c = Ctx {
        sh,
        p,
        info,
        w,
        h,
        looks: Vec::new(),
        last: Vec::new(),
        background: None,
        known: Vec::new(),
        album: Vec::new(),
        models: BTreeMap::new(),
        nots: Vec::new(),
        length: 0.0,
        both_eyes,
        frames_done: 0,
        frames_all: 1,
        started: Instant::now(),
    };
    let audio = p.audio && sh.state.lock().unwrap().saved.onsets.is_empty();
    std::thread::scope(|scope| {
        if audio {
            // Alongside: reading the sound takes a few seconds.
            let path: &Path = &p.video;
            scope.spawn(move || {
                let on = align::onsets(path, &|| sh.cancel.load(Ordering::Relaxed));
                let mut s = sh.state.lock().unwrap();
                // Rounded: this goes into the cache file.
                s.saved.onsets = on.iter().map(|v| (v * 100.0).round() / 100.0).collect();
                s.version += 1;
            });
        }
        loop {
            let Some(r) = sh.state.lock().unwrap().requests.pop_front() else {
                break;
            };
            if stopping(sh) {
                break;
            }
            handle(&mut c, r)?;
            save(sh, p);
        }
        Ok::<(), String>(())
    })?;
    if !sh.cancel.load(Ordering::Relaxed) {
        let mut s = sh.state.lock().unwrap();
        s.saved.complete |= s.saved.sections.iter().any(|x| x.raw.is_some());
        s.phase = settled(&s.saved);
        s.progress = 1.0;
        s.version += 1;
        drop(s);
        save(sh, p);
    }
    Ok(())
}

/// Deleted when the worker ends.
struct Proxy(Option<PathBuf>);

impl Drop for Proxy {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Goes through the whole video once, for its cuts (and a small copy to follow things on).
fn find_cuts(c: &Ctx) -> Result<(), String> {
    let (sh, p, info) = (c.sh, c.p, &c.info);
    if sh.state.lock().unwrap().saved.scanned {
        return Ok(());
    }
    let started = Instant::now();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut proxy = Proxy(Some(
        std::env::temp_dir().join(format!("galaxy-track-{}-{stamp}.mkv", std::process::id())),
    ));
    let path = proxy.0.clone().unwrap_or_default();
    let mut f = first_pass(
        info,
        &path,
        (c.w, c.h),
        (CW, CH),
        p.vr.as_ref(),
        c.both_eyes,
    )?;
    let mut cuts = CutFinder::default();
    let total = (info.duration_ms / 1000.0 * info.fps).max(1.0);
    while let Some(x) = f.next_frame() {
        cuts.push(x);
        if cuts.frames() % 60 == 0 {
            if stopping(sh) {
                return Ok(());
            }
            let mut s = sh.state.lock().unwrap();
            s.phase = Phase::Cuts;
            s.progress = (cuts.frames() as f64 / total).min(1.0);
            s.speed = cuts.frames() as f64 / info.fps / started.elapsed().as_secs_f64().max(0.01);
        }
    }
    if !f.finished() || cuts.frames() < 8 {
        // No encoder for the copy, or a filter it can't do: read the video directly instead.
        proxy.0.take().map(std::fs::remove_file);
        cuts = CutFinder::default();
        let mut f = Frames::open(info, 0.0, CW, CH, None, false)?;
        while let Some(x) = f.next_frame() {
            cuts.push(x);
            if cuts.frames() % 60 == 0 && stopping(sh) {
                return Ok(());
            }
        }
    }
    let n = cuts.frames();
    if n < 8 {
        return Err("couldn't read frames from this video".into());
    }
    let starts = cuts.finish(info.fps);
    let mut s = sh.state.lock().unwrap();
    s.saved.cuts = starts.iter().skip(1).copied().collect();
    s.saved.scanned = true;
    // Now the true number of frames is known.
    if let Some(l) = s.saved.sections.last_mut() {
        if n > l.first + 8 {
            l.end = n;
        }
    }
    s.phase = Phase::Tracking;
    s.progress = 0.0;
    s.version += 1;
    (sh.log)(
        "info",
        &format!(
            "tracking: {} cuts in {n} frames, {:.1} s",
            starts.len() - 1,
            started.elapsed().as_secs_f64()
        ),
    );
    drop(s);
    std::mem::swap(&mut *sh.proxy.lock().unwrap(), &mut proxy);
    Ok(())
}

/// Looks through a section for some of its parts: follows them once without keeping it, and finds
/// the moments at which they look least like at any other. Where they seemed to be then is where
/// their boxes wait to be put right.
fn look_through(c: &mut Ctx, id: u32, parts: &[u32]) -> Result<(), String> {
    let (pins, background, known, first, end) = {
        let mut s = c.sh.state.lock().unwrap();
        let Some(k) = s.saved.index(id) else {
            return Ok(());
        };
        let x = &s.saved.sections[k];
        let mut pins = focus(&x.pins, parts);
        if !pins
            .iter()
            .any(|p| p.parts.iter().any(|b| parts.contains(&b.id) && !b.gone))
        {
            return Ok(());
        }
        s.saved.straight(&mut pins);
        let known = known(x, &pins, parts);
        let r = (pins, x.background, known, x.first, x.end);
        s.phase = Phase::Cuts;
        s.progress = 0.0;
        s.version += 1;
        r
    };
    let started = Instant::now();
    c.frames_done = 0;
    c.frames_all = (end - first) * 2;
    c.started = started;
    c.known = known;
    let found = follow_pins(c, first, end, &pins, background);
    c.known.clear();
    let Some((raw, ..)) = found? else {
        return Ok(());
    };
    let hop = ((c.info.fps * 0.2) as usize).max(1);
    let mut signs = Vec::new();
    let mut f = Source::new(first);
    for i in 0..end - first {
        let Some(b) = f.next(c)? else { break };
        if i % hop != 0 {
            continue;
        }
        if signs.len() % 20 == 0 && stopping(c.sh) {
            return Ok(());
        }
        let p = Pyramid::new(c.w, c.h, &b[..c.w * c.h]);
        let spots: Vec<(Rect, f32, f32)> = raw
            .bodies
            .iter()
            .filter(|b| parts.contains(&b.id))
            .filter_map(|b| {
                let q = b.rect.get(i).filter(|q| q[2] > 0.0)?;
                let r = Rect {
                    x: q[0],
                    y: q[1],
                    w: q[2],
                    h: q[3],
                };
                let sure = b.q.get(i).copied().unwrap_or(0.0);
                Some((r, b.tilt.get(i).copied().unwrap_or(0.0), sure))
            })
            .collect();
        signs.push(super::moments::sign(&p, &spots));
    }
    let own = |p: &Pin| p.parts.iter().any(|b| parts.contains(&b.id));
    let have: Vec<usize> = pins
        .iter()
        .filter(|p| own(p) && p.frame >= first)
        .map(|p| (p.frame - first) / hop)
        .collect();
    let secs = (end - first) as f64 / c.info.fps;
    let most = ((secs / 6.0) as usize).clamp(3, 8);
    let at = super::moments::choose(&signs, &have, most, (c.info.fps as usize / hop).max(1));
    let mut s = c.sh.state.lock().unwrap();
    let mut new = Vec::new();
    for k in at {
        let frame = first + k * hop;
        let mut guess = s.saved.layout_at(frame).0;
        guess.retain(|b| parts.contains(&b.id));
        for b in &mut guess {
            let i = frame - raw.first.min(frame);
            let body = raw.bodies.iter().find(|x| x.id == b.id);
            if let Some(q) = body.and_then(|x| x.rect.get(i)).filter(|q| q[2] > 0.0) {
                b.rect = c.unit(&Rect {
                    x: q[0],
                    y: q[1],
                    w: q[2],
                    h: q[3],
                });
                b.rot = body.and_then(|x| x.tilt.get(i)).copied().unwrap_or(0.0);
            }
            b.gone = false;
        }
        new.push(Moment {
            frame,
            parts: parts.to_vec(),
            guess,
        });
    }
    (c.sh.log)(
        "info",
        &format!(
            "tracking: looked through {secs:.0} s for parts {parts:?}, {} moments, {:.1} s",
            new.len(),
            started.elapsed().as_secs_f64()
        ),
    );
    if let Some(k) = s.saved.index(id) {
        let x = &mut s.saved.sections[k];
        for m in &mut x.moments {
            m.parts.retain(|p| !parts.contains(p));
            m.guess.retain(|b| !parts.contains(&b.id));
        }
        x.moments.retain(|m| !m.parts.is_empty());
        x.moments.extend(new);
        x.moments.sort_by_key(|m| m.frame);
        for p in parts {
            if !x.looked.contains(p) {
                x.looked.push(*p);
            }
        }
    }
    s.version += 1;
    Ok(())
}

fn begin(c: &mut Ctx, ids: &[u32]) {
    let mut s = c.sh.state.lock().unwrap();
    s.phase = Phase::Tracking;
    s.progress = 0.0;
    c.frames_done = 0;
    c.started = Instant::now();
    c.frames_all = s
        .saved
        .sections
        .iter()
        .filter(|x| ids.contains(&x.id))
        .map(work)
        .sum::<usize>()
        .max(1);
}

/// Frames to follow in a section: those between two pins are followed from both sides.
fn work(x: &Section) -> usize {
    match (x.pins.first(), x.pins.last()) {
        (Some(a), Some(b)) => (x.end - a.frame) + (b.frame - x.first),
        _ => x.end - x.first,
    }
}

fn handle(c: &mut Ctx, r: Request) -> Result<(), String> {
    match r {
        Request::Cuts => find_cuts(c),
        Request::Look { id, parts } => look_through(c, id, &parts),
        Request::One(id) => {
            begin(c, &[id]);
            one(c, id)
        }
        Request::All { from, cuts } => all(c, from, cuts),
        Request::Range {
            id,
            a,
            b,
            hold,
            parts,
        } => range(c, id, a, b, hold, &parts),
        Request::Parts { id, parts } => some(c, id, &parts),
        Request::Live { id, from, parts } => live(c, id, from, &parts),
    }
}

/// Stretches of it that were followed, as frame numbers.
fn followed(r: &Raw) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = Vec::new();
    for i in (0..r.len()).filter(|i| r.seen_at(*i)) {
        let f = r.first + i;
        match out.last_mut() {
            Some(d) if d[1] == f => d[1] = f + 1,
            _ => out.push([f, f + 1]),
        }
    }
    out
}

/// Takes a piece of motion into a section, and judges it anew.
fn take_in(c: &Ctx, x: &mut Section, piece: Raw, runs: &[Line], only: Option<&[u32]>, judge: bool) {
    let fps = c.info.fps as f32;
    let raw = match &x.raw {
        Some(r) => r.with(&piece, only),
        None => piece.clone(),
    };
    let (a, b) = (piece.first, piece.first + piece.len());
    if judge {
        // Only what is new is judged: the script comes later, when it is asked for.
        let own = Raw {
            bodies: piece
                .bodies
                .iter()
                .filter(|b| only.is_none_or(|o| o.contains(&b.id)))
                .cloned()
                .collect(),
            ..piece.clone()
        };
        let sig = signals(&own, fps, &x.drivers);
        x.doubts.retain(|d| d.b <= a || d.a >= b);
        x.doubts.extend(doubtful(&own, runs, &sig.v[0], fps));
        x.doubts.sort_unstable();
        if own.bodies.iter().any(|b| b.kind.drives()) {
            x.confidence = sig.confidence[0];
        }
        x.signals = None;
        let parts: Vec<(u32, Kind)> = own.bodies.iter().map(|b| (b.id, b.kind)).collect();
        x.touched(&parts, a, b);
    }
    x.signals = None;
    x.raw = Some(Arc::new(raw));
}

/// What was known about the section before and after a stretch, as pins at its ends.
fn ends(s: &Saved, x: &Section, a: usize, b: usize, hold: bool) -> Vec<Pin> {
    let at = |f: usize| Pin {
        frame: f,
        parts: s.layout_at(f).0,
        background: None,
    };
    let mut pins = vec![at(a)];
    pins.extend(
        x.pins
            .iter()
            .filter(|p| p.frame > a && p.frame + 1 < b)
            .cloned(),
    );
    if hold {
        pins.push(at(b - 1));
    }
    pins
}

/// Frames `a`…`b` of a section again.
fn range(
    c: &mut Ctx,
    id: u32,
    a: usize,
    b: usize,
    hold: bool,
    parts: &[u32],
) -> Result<(), String> {
    let (pins, background, was, known, a, b) = {
        let mut s = c.sh.state.lock().unwrap();
        let Some(k) = s.saved.index(id) else {
            return Ok(());
        };
        let x = &s.saved.sections[k];
        let (mut a, mut b, mut hold) = (a.max(x.first), b.min(x.end), hold);
        if b < a + 12 {
            // Between points right next to each other: a little further out on both sides.
            a = a.saturating_sub(8).max(x.first);
            b = (b + 8).min(x.end);
            hold |= b < x.end;
        }
        if b < a + 8 {
            return Ok(());
        }
        let mut pins = focus(&ends(&s.saved, x, a, b, hold), parts);
        // At the section's start there may be no point: then its first one leads back there.
        let own = |p: &Pin| {
            p.frame != a
                || x.pins.iter().any(|q| {
                    q.frame == a && q.parts.iter().any(|b| p.parts.iter().any(|c| c.id == b.id))
                })
        };
        if !parts.is_empty() && a == x.first && pins.len() > 1 {
            pins.retain(own);
        }
        if pins.is_empty() {
            return Ok(());
        }
        s.saved.straight(&mut pins);
        let known = known(x, &pins, parts);
        let r = (pins, x.background, x.status, known, a, b);
        s.saved.sections[k].status = Status::Tracking;
        s.phase = Phase::Tracking;
        s.progress = 0.0;
        s.version += 1;
        r
    };
    c.frames_done = 0;
    c.frames_all = (b - a) * (1 + usize::from(pins.len() > 1));
    c.started = Instant::now();
    c.known = known;
    let found = follow_pins(c, a, b, &pins, background);
    c.known.clear();
    back(c, id, was);
    let Some((piece, runs, _)) = found? else {
        return Ok(());
    };
    let mut s = c.sh.state.lock().unwrap();
    let Some(k) = s.saved.index(id) else {
        return Ok(());
    };
    let x = &mut s.saved.sections[k];
    take_in(
        c,
        x,
        piece,
        &runs,
        (!parts.is_empty()).then_some(parts),
        true,
    );
    if matches!(x.status, Status::Waiting | Status::Needs) {
        x.status = Status::Tracked;
    }
    x.stale = false;
    (c.sh.log)(
        "info",
        &format!(
            "tracking: {:.1}–{:.1} s again{}, {} pin(s), {:.1} s",
            a as f64 / c.info.fps,
            b as f64 / c.info.fps,
            if parts.is_empty() {
                ""
            } else {
                " (some parts)"
            },
            pins.len(),
            c.started.elapsed().as_secs_f64(),
        ),
    );
    s.version += 1;
    Ok(())
}

/// Only some parts of a section, from their own pins, start to end.
fn some(c: &mut Ctx, id: u32, parts: &[u32]) -> Result<(), String> {
    let (pins, background, was, known, first, end) = {
        let mut s = c.sh.state.lock().unwrap();
        let Some(k) = s.saved.index(id) else {
            return Ok(());
        };
        let x = &s.saved.sections[k];
        let mut pins = focus(&x.pins, parts);
        if !pins
            .iter()
            .any(|p| p.parts.iter().any(|b| parts.contains(&b.id)))
        {
            return Ok(());
        }
        s.saved.straight(&mut pins);
        let known = known(x, &pins, parts);
        let r = (pins, x.background, x.status, known, x.first, x.end);
        s.saved.sections[k].status = Status::Tracking;
        s.phase = Phase::Tracking;
        s.progress = 0.0;
        s.version += 1;
        r
    };
    c.frames_done = 0;
    c.frames_all = (end - first) * 2;
    c.started = Instant::now();
    c.known = known;
    let found = follow_pins(c, first, end, &pins, background);
    c.known.clear();
    back(c, id, was);
    let Some((piece, runs, _)) = found? else {
        return Ok(());
    };
    let mut s = c.sh.state.lock().unwrap();
    let Some(k) = s.saved.index(id) else {
        return Ok(());
    };
    let x = &mut s.saved.sections[k];
    take_in(c, x, piece, &runs, Some(parts), true);
    x.status = Status::Tracked;
    x.stale = false;
    (c.sh.log)(
        "info",
        &format!(
            "tracking: {:.1}–{:.1} s, parts {parts:?}, {} pin(s), {:.1} s",
            first as f64 / c.info.fps,
            end as f64 / c.info.fps,
            pins.len(),
            c.started.elapsed().as_secs_f64(),
        ),
    );
    s.version += 1;
    Ok(())
}

/// Follows on from a frame while the player plays, keeping a little ahead of it.
fn live(c: &mut Ctx, id: u32, from: usize, parts: &[u32]) -> Result<(), String> {
    let (pins, end, was, known) = {
        let mut s = c.sh.state.lock().unwrap();
        let Some(k) = s.saved.index(id) else {
            return Ok(());
        };
        let x = &s.saved.sections[k];
        let end = x.end;
        let mut pins = focus(&ends(&s.saved, x, from, end, false), parts);
        if let Some(p) = pins.first_mut() {
            p.parts.retain(|p| !p.gone);
        }
        if pins
            .first()
            .is_none_or(|p| p.frame != from || p.parts.iter().all(|b| b.kind == Kind::Ignore))
        {
            return Ok(());
        }
        s.saved.straight(&mut pins);
        let known = known(x, &pins, parts);
        let was = x.status;
        s.saved.sections[k].status = Status::Tracking;
        s.phase = Phase::Tracking;
        s.progress = 0.0;
        s.live = true;
        s.version += 1;
        (pins, end, was, known)
    };
    c.known = known;
    let r = live_run(c, id, from, end, &pins, parts);
    c.known.clear();
    let mut s = c.sh.state.lock().unwrap();
    s.live = false;
    if let Some(k) = s.saved.index(id) {
        let x = &mut s.saved.sections[k];
        x.status = match (x.raw.is_some(), was) {
            (true, Status::Waiting | Status::Needs | Status::Tracking) => Status::Tracked,
            _ => was,
        };
    }
    s.version += 1;
    r
}

fn live_run(
    c: &mut Ctx,
    id: u32,
    from: usize,
    end: usize,
    pins: &[Pin],
    parts: &[u32],
) -> Result<(), String> {
    context(c, from);
    let looks = look_at(c, pins)?;
    let c: &Ctx = c;
    let (mut line, mut told) = (Line::default(), 0);
    let mut t = Follower::new(pins, from, end, &looks);
    // Short runs, so a correction never waits long.
    let chunk = ((c.info.fps * 0.4) as usize).max(8);
    loop {
        loop {
            if c.sh.halt.load(Ordering::Relaxed) || stopping(c.sh) {
                return Ok(());
            }
            let ahead = (c.info.fps * 1.2) as usize;
            if t.pos < c.sh.limit.load(Ordering::Relaxed) + ahead {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let more = t.run(c, chunk, &mut line, None)?;
        if line.cam.is_empty() {
            if more {
                continue;
            }
            return Ok(());
        }
        let runs = [meet(
            clone_line(&line),
            Line::default(),
            0,
            from,
            pins,
            c.info.fps as f32,
        )];
        let piece = assemble(c, from, pins, &runs);
        let judge = !more || line.cam.len() >= told + (c.info.fps * 2.0) as usize;
        if judge {
            told = line.cam.len();
        }
        let mut s = c.sh.state.lock().unwrap();
        s.progress = (t.pos - from) as f64 / (end - from).max(1) as f64;
        let Some(k) = s.saved.index(id) else {
            return Ok(());
        };
        s.live_at = t.pos;
        let only = (!parts.is_empty()).then_some(parts);
        take_in(c, &mut s.saved.sections[k], piece, &runs, only, judge);
        if judge {
            s.version += 1;
        }
        if !more {
            return Ok(());
        }
    }
}

fn clone_line(l: &Line) -> Line {
    Line {
        bodies: l.bodies.clone(),
        cam: l.cam.clone(),
        depth: l.depth.clone(),
    }
}

/// How every part looks at each of its pins, and as it was asked to be remembered.
fn look_at(c: &Ctx, pins: &[Pin]) -> Result<Vec<Shot>, String> {
    type Want = (u32, [f32; 4], f32, Vec<(f32, f32)>, Vec<(f32, f32)>, What);
    let mut want: BTreeMap<usize, Vec<Want>> = BTreeMap::new();
    // What of a partly covered part can't be seen: its hidden dots, and what is under others.
    let mut partly: BTreeMap<(usize, u32), (u16, Vec<Rect>)> = BTreeMap::new();
    // Where the line is at each point of it.
    let mut lines: BTreeMap<usize, ((f32, f32), (f32, f32))> = BTreeMap::new();
    {
        let s = c.sh.state.lock().unwrap();
        for p in pins {
            for b in p.parts.iter().filter(|b| b.partly) {
                let all = s.saved.layout_at(p.frame).0;
                let over = all
                    .iter()
                    .filter(|q| q.id != b.id && !q.gone && q.kind.front() > b.kind.front())
                    .map(|q| c.rect(&q.rect))
                    .collect();
                partly.insert((p.frame, b.id), (b.hid, over));
            }
            if !p.parts.iter().any(|b| {
                matches!(b.kind, Kind::Base | Kind::Tip) && !b.gone && !b.covered && !b.no_look
            }) {
                continue;
            }
            let all = s.saved.layout_at(p.frame).0;
            let mid = |k: Kind| {
                let b = p.parts.iter().chain(&all).find(|b| b.kind == k)?;
                Some(c.rect(&b.rect).centre())
            };
            if let (Some(b), Some(t)) = (mid(Kind::Base), mid(Kind::Tip)) {
                lines.insert(p.frame, (b, t));
            }
        }
    }
    let dots = |d: &Dots| -> Vec<(f32, f32)> {
        d.all().iter().map(|p| (p[0] - 0.5, p[1] - 0.5)).collect()
    };
    for p in pins {
        for b in p.parts.iter().filter(|b| !b.gone && !b.no_look) {
            let what = if b.covered { What::Cover } else { What::Pin };
            let x = (b.id, b.rect, b.rot, dots(&b.dots), dots(&b.outline), what);
            want.entry(p.frame).or_default().push(x);
        }
    }
    for (l, what) in c
        .album
        .iter()
        .map(|l| (l, if l.covered { What::Cover } else { What::Album }))
        .chain(c.nots.iter().map(|l| (l, What::Not)))
    {
        if pins.iter().any(|p| p.parts.iter().any(|b| b.id == l.part)) {
            let x = (l.part, l.rect, l.rot, dots(&l.dots), Vec::new(), what);
            want.entry(l.frame).or_default().push(x);
        }
    }
    let mut out = Vec::new();
    for f in lines.keys() {
        want.entry(*f).or_default();
    }
    for (frame, all) in want {
        let Some(f) = read(c, frame, 1)?.into_iter().next() else {
            continue;
        };
        if let Some((b, t)) = lines.get(&frame) {
            out.push(Shot {
                id: BASE,
                frame,
                what: What::Pin,
                line: Some((*b, *t)),
                seen: Seen {
                    look: Look::new(&f.0, c.rect(&[0.4, 0.4, 0.1, 0.1])),
                    view: PoseView::line(&f.0, *b, *t, c.length.max(6.0)),
                    near: false,
                    dots: Vec::new(),
                },
            });
        }
        for (id, rect, rot, dots, outline, what) in all {
            let r = c.rect(&rect);
            out.push(Shot {
                id,
                frame,
                what,
                line: None,
                seen: Seen {
                    look: Look::new(&f.0, r),
                    view: {
                        let mut v = PoseView::new(&f.0, r, rot, &dots, &outline);
                        if let Some((hid, over)) = partly.get(&(frame, id)) {
                            v.without(r, rot, &dots, *hid, over);
                        }
                        v
                    },
                    near: false,
                    dots: {
                        let mut d = super::dots::looks_of(&f.0, &r, rot, &dots);
                        if let Some((hid, _)) = partly.get(&(frame, id)) {
                            for (i, d) in d.iter_mut().enumerate() {
                                if hid >> i.min(15) & 1 == 1 {
                                    *d = None;
                                }
                            }
                        }
                        d
                    },
                },
            });
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Pin,
    Album,
    Not,
    /// What is there while it is covered.
    Cover,
}

/// What a part looks like at a frame.
struct Shot {
    id: u32,
    frame: usize,
    what: What,
    line: Option<((f32, f32), (f32, f32))>,
    seen: Seen,
}

/// One section, from its pins.
fn one(c: &mut Ctx, id: u32) -> Result<(), String> {
    let pins = c.pins(id);
    if pins.is_empty() {
        return Ok(());
    }
    track_section(c, id, pins, How::Drawn)
}

fn all(c: &mut Ctx, from: u32, cuts: bool) -> Result<(), String> {
    if cuts {
        find_cuts(c)?;
        if stopping(c.sh) {
            return Ok(());
        }
        let mut s = c.sh.state.lock().unwrap();
        s.saved.split_at_cuts();
        s.version += 1;
    }
    let (todo, here) = {
        let s = c.sh.state.lock().unwrap();
        // The first section may have been split in front of its pin.
        let first = s.saved.index(from).unwrap_or(0);
        let here = (first..s.saved.sections.len())
            .find(|k| !s.saved.sections[*k].pins.is_empty())
            .unwrap_or(first);
        let todo: Vec<u32> = s
            .saved
            .sections
            .iter()
            .filter(|x| {
                matches!(x.status, Status::Waiting | Status::Needs)
                    || (x.stale && !x.pins.is_empty())
            })
            .map(|x| x.id)
            .collect();
        let at = s.saved.sections.get(here).map_or(0, |x| x.id);
        (todo, at)
    };
    begin(c, &todo);
    // Pinned sections first, the one at hand before the others: the rest learn from them.
    let mut order: Vec<u32> = todo.clone();
    let place = |id: u32| todo.iter().position(|t| *t == id).unwrap_or(0);
    let start = place(here);
    order.sort_by_key(|id| {
        let k = place(*id);
        let far = if k >= start {
            k - start
        } else {
            todo.len() + start - k
        };
        (c.pins(*id).is_empty(), far)
    });
    c.looks.clear();
    c.last.clear();
    for id in order {
        if stopping(c.sh) {
            return Ok(());
        }
        // Sections asked for meanwhile come first, so the next ones can learn from them.
        loop {
            let next = {
                let mut s = c.sh.state.lock().unwrap();
                match s.requests.front() {
                    Some(Request::One(_)) => s.requests.pop_front(),
                    _ => None,
                }
            };
            let Some(Request::One(q)) = next else { break };
            one(c, q)?;
        }
        if !todo.contains(&id) {
            continue;
        }
        if c.pins(id).is_empty() {
            if matches!(c.status(id), Some(Status::Waiting | Status::Needs)) {
                recognise(c, id)?;
            }
        } else if c.status(id) != Some(Status::Rest) {
            one(c, id)?;
        }
        save(c.sh, c.p);
    }
    Ok(())
}

/// After a cut: looks for the boxes in the section's first frames and tracks it if they're there.
fn recognise(c: &mut Ctx, id: u32) -> Result<(), String> {
    let bounds = {
        let s = c.sh.state.lock().unwrap();
        s.saved
            .index(id)
            .map(|k| (s.saved.sections[k].first, s.saved.sections[k].end))
    };
    let Some((first, end)) = bounds else {
        return Ok(());
    };
    if c.looks.is_empty() {
        return Ok(());
    }
    // A moment in, past any fade; then further in, in case someone walks into view.
    let len = end - first;
    let tries = [first + len.min(6) / 2, first + len / 4, first + len / 2];
    let mut best: Option<(usize, Vec<PartBox>, f32)> = None;
    for t in tries {
        if stopping(c.sh) {
            return Ok(());
        }
        let Some(f) = read(c, t, 1)?.into_iter().next() else {
            continue;
        };
        for look in c.looks.iter().rev().take(8) {
            let found: Vec<(PartBox, Rect, f32)> = look
                .iter()
                .filter_map(|(p, l)| l.find(&f.0).map(|(r, s)| (*p, r, s)))
                .collect();
            // Not everyone need be in this shot, but then whoever is must be unmistakable.
            let all = found.len() == look.len();
            let found: Vec<_> = found
                .into_iter()
                .filter(|x| all || x.2 >= FOUND + 0.18)
                .collect();
            if found.is_empty() {
                continue;
            }
            let score =
                found.iter().map(|x| x.2).fold(1.0, f32::min) - if all { 0.0 } else { 0.08 };
            // Boxes that land on the same spot were not really told apart.
            let apart = found.iter().enumerate().all(|(i, a)| {
                found[..i].iter().all(|b| {
                    let (p, q) = (a.1.centre(), b.1.centre());
                    (p.0 - q.0).hypot(p.1 - q.1) > a.1.w.min(a.1.h) * 0.3
                })
            });
            if apart && best.as_ref().is_none_or(|b| score > b.2) {
                let parts = found
                    .into_iter()
                    .map(|(p, r, _)| PartBox {
                        rect: c.unit(&r),
                        ..p
                    })
                    .collect();
                best = Some((t, parts, score));
            }
        }
        if best.as_ref().is_some_and(|b| b.2 >= FOUND) {
            break;
        }
    }
    let pin = |frame: usize, parts: Vec<PartBox>| Pin {
        frame,
        parts,
        background: None,
    };
    match best {
        Some((t, parts, score)) if score >= FOUND => {
            track_section(c, id, vec![pin(t, parts)], How::Recognised)
        }
        // Not recognised: most cuts come back to a similar framing, so try the same places. It
        // only counts if a clear rhythm shows up there.
        _ if !c.last.is_empty() => {
            let t = first + (end - first) / 2;
            let parts = c.last.clone();
            track_section(c, id, vec![pin(t, parts)], How::Guessed)
        }
        _ => Ok(()),
    }
}

fn open_at(c: &Ctx, frame: usize) -> Result<Frames, String> {
    if let Some(p) = &c.sh.proxy.lock().unwrap().0 {
        let eyes = if c.both_eyes && c.p.vr.is_some() {
            2
        } else {
            1
        };
        return Frames::from_proxy(p, c.info.fps, frame, c.w * c.h * eyes);
    }
    Frames::open(
        &c.info,
        frame as f64 * 1000.0 / c.info.fps,
        c.w,
        c.h,
        c.p.vr.as_ref(),
        c.both_eyes,
    )
}

/// `n` frames from `first`: what the boxes are followed on, and the other eye for VR.
fn read(c: &Ctx, first: usize, n: usize) -> Result<Vec<(Pyramid, Option<Pyramid>)>, String> {
    let mut f = Source::new(first);
    let mut bytes = Vec::with_capacity(n);
    for _ in 0..n {
        let Some(b) = f.next(c)? else { break };
        bytes.push(b);
    }
    Ok(pyramids(c, &bytes))
}

fn pyramids(c: &Ctx, bytes: &[Arc<Vec<u8>>]) -> Vec<(Pyramid, Option<Pyramid>)> {
    let (w, h, both) = (c.w, c.h, c.both_eyes && c.p.vr.is_some());
    let make = |b: &Arc<Vec<u8>>| {
        (
            Pyramid::even(w, h, &b[..w * h]),
            both.then(|| Pyramid::even(w, h, &b[w * h..])),
        )
    };
    std::thread::scope(|s| {
        let hs: Vec<_> = bytes
            .chunks(bytes.len().div_ceil(4).max(1))
            .map(|part| s.spawn(move || part.iter().map(make).collect::<Vec<_>>()))
            .collect();
        hs.into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

/// One box, frame by frame. Steps lead into each frame.
#[derive(Default, Clone)]
struct Path1 {
    steps: Vec<Step>,
    cells: Vec<Vec<Step>>,
    /// How well it matched its pins.
    seen: Vec<f32>,
    /// How far the two directions put it apart, box sizes.
    apart: Vec<f32>,
}

/// What was followed over a run of frames.
#[derive(Default)]
struct Line {
    bodies: BTreeMap<u32, Path1>,
    cam: Vec<Step>,
    depth: Vec<f32>,
}

type Frame = (Pyramid, Option<Pyramid>);

/// A box being followed.
struct Going {
    part: PartBox,
    region: Box<dyn PartFollower>,
    /// The tip's: how long the line to it was and which way it lay, while it could be seen.
    shaft: Option<(f32, f32)>,
    /// Where what is around it has carried a base or tip.
    skin: Option<(f32, f32)>,
}

/// Follows the boxes through `frames` (already in the direction wanted).
fn advance(
    frames: &[Frame],
    idx: &[usize],
    c: &Ctx,
    going: &mut [Going],
    stick: &mut Option<PoseFollower>,
    line: &mut Line,
) {
    let (background, fps) = (c.background, c.info.fps as f32);
    let only: Vec<Pyramid> = frames.iter().map(|f| f.0.clone()).collect();
    for g in going.iter_mut() {
        g.region.settle(&only[0]);
    }
    let n = frames.len() - 1;
    // What to keep out, first: where it is in every frame.
    let mut avoid: Vec<Vec<Rect>> = vec![Vec::new(); frames.len()];
    let mut early: BTreeMap<u32, Vec<Step>> = BTreeMap::new();
    for g in going.iter_mut().filter(|g| g.part.kind == Kind::Ignore) {
        let begin = g.region.rect();
        let mut at = vec![begin];
        let steps = g.region.run(&only, fps, &[]);
        let gone = Rect {
            x: -99.0,
            y: -99.0,
            w: 1.0,
            h: 1.0,
        };
        at.extend(steps.iter().map(|s| s.rect.unwrap_or(gone)));
        for (a, r) in avoid.iter_mut().zip(at) {
            a.push(r);
        }
        early.insert(g.part.id, steps);
    }
    let drives = |g: &Going| g.part.kind.drives();
    // What a base locked to the body goes with: hips before chest before anything else.
    let mut body_ids: Vec<(u8, u32)> = going
        .iter()
        .filter_map(|g| match g.part.kind {
            Kind::Belly => Some((0, g.part.id)),
            Kind::Legs => Some((1, g.part.id)),
            Kind::Hips => Some((2, g.part.id)),
            Kind::Chest => Some((3, g.part.id)),
            Kind::Custom => Some((4, g.part.id)),
            _ => None,
        })
        .collect();
    // Followed before, they are known frame by frame.
    for k in &c.known {
        let rank = match k.kind {
            Kind::Belly => 0,
            Kind::Legs => 1,
            Kind::Hips => 2,
            Kind::Chest => 3,
            Kind::Custom => 4,
            _ => continue,
        };
        body_ids.push((rank, k.id));
        early.insert(
            k.id,
            idx[1..]
                .iter()
                .map(|f| Step {
                    rect: k.at(*f),
                    ..Step::default()
                })
                .collect(),
        );
    }
    body_ids.sort_unstable();
    let here = |g: &Going| !g.region.away();
    let places: Vec<Rect> = going
        .iter()
        .filter(|g| here(g) && !matches!(g.part.kind, Kind::Tip | Kind::Base))
        .map(|g| g.region.measured())
        .chain(c.known.iter().filter_map(|k| k.at(idx[0])))
        .collect();
    let people_ids: Vec<u32> = going
        .iter()
        .filter(|g| drives(g) && here(g))
        .map(|g| g.part.id)
        .collect();
    let people: Vec<Rect> = going
        .iter()
        .filter(|g| drives(g) && here(g))
        .map(|g| g.region.rect())
        .collect();
    let parts: Vec<(u32, Rect)> = going
        .iter()
        .filter(|g| drives(g) && here(g))
        .flat_map(|g| g.region.parts().into_iter().map(|p| (g.part.id, p)))
        .collect();
    // A base is never followed by its looks: hands and heads cover it all the time.
    let follows = |g: &Going| !matches!(g.part.kind, Kind::Ignore | Kind::Base | Kind::Tip);
    let mut bodies: BTreeMap<u32, Vec<Step>> = BTreeMap::new();
    let mut cells: Vec<(u32, Vec<Step>)> = Vec::new();
    // The middle of the box: its rim is often what is behind.
    let inner = |r: Rect| Rect {
        x: r.x + r.w * 0.15,
        y: r.y + r.h * 0.15,
        w: r.w * 0.7,
        h: r.h * 0.7,
    };
    let cam = std::thread::scope(|s| {
        let only = &only;
        let keep = avoid.clone();
        let cam = s.spawn(move || match background {
            Some(b) => Region::new(b).advance(only, fps, true, &keep),
            None => camera(only, &places),
        });
        // Front to back. What is in front isn't part of what is behind it.
        for rank in (1..=3u8).rev() {
            let mine: Vec<(u32, Rect)> = parts
                .iter()
                .filter(|(id, _)| {
                    going
                        .iter()
                        .any(|g| g.part.id == *id && g.part.kind.front() == rank)
                })
                .copied()
                .collect();
            let (found, small) = std::thread::scope(|s| {
                let avoid = &avoid;
                let hs: Vec<_> = mine
                    .chunks(mine.len().div_ceil(6).max(1))
                    .map(|p| {
                        s.spawn(move || {
                            p.iter()
                                .map(|(id, r)| {
                                    (*id, Region::part(*r).advance(only, fps, true, avoid))
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                let bs: Vec<_> = going
                    .iter_mut()
                    .filter(|g| follows(g) && g.part.kind.front() == rank)
                    .map(|g| {
                        let (id, region) = (g.part.id, &mut g.region);
                        s.spawn(move || (id, region.rect(), region.run(only, fps, avoid)))
                    })
                    .collect();
                let small: Vec<(u32, Vec<Step>)> = hs
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_default())
                    .collect();
                let found: Vec<(u32, Rect, Vec<Step>)> =
                    bs.into_iter().filter_map(|h| h.join().ok()).collect();
                (found, small)
            });
            cells.extend(small);
            for (id, begin, steps) in found {
                if rank > 1 {
                    let mut at = begin;
                    for (k, a) in avoid.iter_mut().enumerate() {
                        match (k, k.checked_sub(1).and_then(|k| steps.get(k))) {
                            (0, _) => a.push(inner(at)),
                            (_, Some(s)) => {
                                if let Some(r) = s.rect {
                                    at = r;
                                    a.push(inner(at));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                bodies.insert(id, steps);
            }
            // So are the parts in front that were followed before.
            if rank > 1 {
                for (a, f) in avoid.iter_mut().zip(idx) {
                    a.extend(
                        c.known
                            .iter()
                            .filter(|k| k.kind.front() == rank && k.kind.drives())
                            .filter_map(|k| k.at(*f))
                            .map(inner),
                    );
                }
            }
        }
        cam.join().unwrap_or_default()
    });
    bodies.extend(early);
    {
        line_points(
            &only,
            idx,
            c,
            going,
            stick,
            &avoid,
            &cam,
            &mut bodies,
            &body_ids,
        );
    }
    if frames[0].1.is_some() {
        let of: Vec<&Vec<Step>> = people_ids.iter().filter_map(|id| bodies.get(id)).collect();
        line.depth.extend(
            if (1..=2).contains(&people.len()) && of.len() == people.len() {
                depth(frames, &of, &people)
            } else {
                vec![f32::NAN; n]
            },
        );
    }
    let before = line.cam.len();
    let mut at: BTreeMap<u32, Vec<Vec<Step>>> = BTreeMap::new();
    for (id, steps) in cells {
        at.entry(id).or_default().push(steps);
    }
    let mut places_of: BTreeMap<u32, Vec<Rect>> = BTreeMap::new();
    for (id, r) in &parts {
        places_of.entry(*id).or_default().push(*r);
    }
    // More than just touching.
    let meets = |a: Rect, b: Rect| {
        (a.x + a.w).min(b.x + b.w) - a.x.max(b.x) > a.w * 0.2
            && (a.y + a.h).min(b.y + b.h) - a.y.max(b.y) > a.h * 0.2
    };
    let blank = |k: usize| std::iter::repeat_n(Step::default(), k);
    for g in going.iter() {
        let p = line.bodies.entry(g.part.id).or_default();
        // It may have come in later than the others.
        let missing = before - p.steps.len();
        p.steps.extend(blank(missing));
        p.seen.extend(std::iter::repeat_n(0.0, missing));
        let steps = bodies.remove(&g.part.id).unwrap_or_default();
        if drives(g) {
            p.cells.resize(SPLIT * SPLIT, Vec::new());
            let mut own = at.remove(&g.part.id).unwrap_or_default();
            own.resize(SPLIT * SPLIT, vec![Step::default(); n]);
            let spots = places_of.remove(&g.part.id).unwrap_or_default();
            for (j, (c, mut v)) in p.cells.iter_mut().zip(own).enumerate() {
                let spot = spots.get(j).copied().unwrap_or_default();
                // Nothing there while the part is away.
                for (x, b) in v.iter_mut().zip(&steps) {
                    let hidden = b.rect.is_none()
                        || b.hide == ALL
                        || b.rect.is_some_and(|r| {
                            (0..PATCHES)
                                .filter(|i| b.hide >> i & 1 == 1)
                                .any(|i| meets(spot, patch_rect(r, i)))
                        });
                    if hidden {
                        // Something is in front of this bit: it goes with the rest of the box.
                        // All of it covered: nothing is known.
                        *x = match b.rect {
                            Some(_) if b.hide != ALL => Step { q: b.q * 0.6, ..*b },
                            _ => Step::default(),
                        };
                    }
                }
                let missing = before - c.len();
                c.extend(blank(missing));
                c.extend(v);
            }
        }
        let seen = steps.iter().map(|s| match s.rect {
            Some(_) if s.hide != ALL => g.region.seen(),
            _ => 0.0,
        });
        p.seen.extend(seen);
        p.steps.extend(steps);
    }
    line.cam.extend(cam.into_iter().take(n));
}

/// How the surroundings of a spot move from one frame to the next, without what is in front.
fn around(
    a: &Pyramid,
    b: &Pyramid,
    at: (f32, f32),
    reach: f32,
    front: &[Rect],
) -> Option<super::fit::Motion> {
    let r = Rect {
        x: at.0 - reach,
        y: at.1 - reach,
        w: 2.0 * reach,
        h: 2.0 * reach,
    };
    let p: Vec<((f32, f32), (f32, f32))> = super::flow::corners_at(a, r, 9, front, &[], 10.0)
        .into_iter()
        .filter_map(|p| Some((p, super::flow::follow_checked(a, b, p)?)))
        .collect();
    super::region::dominant(&p, at, (2.0 * reach, 2.0 * reach))
}

/// How the hand or head that is over a spot moves into the next frame.
fn over(fronts: &[Vec<Option<Rect>>], j: usize, at: (f32, f32), reach: f32) -> Option<(f32, f32)> {
    fronts
        .iter()
        .filter_map(|v| {
            let (p, q) = (v.get(j).copied()??, v.get(j + 1).copied()??);
            let dx = (p.x - at.0).max(at.0 - p.x - p.w).max(0.0);
            let dy = (p.y - at.1).max(at.1 - p.y - p.h).max(0.0);
            let (c, d) = (p.centre(), q.centre());
            let m = (d.0 - c.0, d.1 - c.1);
            // Further than that in one frame is a jump of its box.
            let ok = dx.hypot(dy) < reach && m.0.hypot(m.1) < 0.4 * p.w.max(p.h);
            ok.then_some((dx.hypot(dy), m))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// Where the tip is when it can't be seen: whatever covers it has it inside, and the shaft passes
/// through there at the length it has.
fn under<'a, I: Iterator<Item = &'a Rect>>(
    b: (f32, f32),
    to: (f32, f32),
    g: &mut Going,
    front: impl Fn() -> I,
    size: (f32, f32),
) -> (f32, f32) {
    let (x, y) = (to.0 - b.0, to.1 - b.1);
    let now = (x.hypot(y), x.atan2(-y));
    let wrap = |a: f32| {
        use std::f32::consts::PI;
        (a + PI).rem_euclid(2.0 * PI) - PI
    };
    if !g.region.hidden() {
        let (l, a) = g.shaft.unwrap_or(now);
        g.shaft = Some((l + (now.0 - l) * 0.15, a + wrap(now.1 - a) * 0.3));
        return to;
    }
    let (l, a) = *g.shaft.get_or_insert(now);
    let m = size.0.min(size.1) * 0.3;
    let at = |a: f32, l: f32| (b.0 + a.sin() * l, b.1 - a.cos() * l);
    let guess = at(a, l);
    let inside = |r: &Rect, p: (f32, f32)| {
        p.0 > r.x - m && p.0 < r.x + r.w + m && p.1 > r.y - m && p.1 < r.y + r.h + m
    };
    let Some(r) = front()
        .filter(|r| inside(r, to) || inside(r, guess))
        .min_by(|p, q| {
            let d = |r: &Rect| (r.centre().0 - guess.0).hypot(r.centre().1 - guess.1);
            d(p).total_cmp(&d(q))
        })
    else {
        return to;
    };
    // Through the middle half of what covers it.
    let c = r.centre();
    let half = 0.25 * r.w.min(r.h) / ((c.0 - b.0).hypot(c.1 - b.1)).max(8.0);
    let toward = (c.0 - b.0).atan2(b.1 - c.1);
    let off = wrap(a - toward);
    let way = if off.abs() > std::f32::consts::FRAC_PI_2 {
        a
    } else {
        toward + off.clamp(-half, half)
    };
    let p = at(way, l);
    let p = (p.0.clamp(r.x, r.x + r.w), p.1.clamp(r.y, r.y + r.h));
    let was = g.region.rect().centre();
    let k = 0.3;
    let p = (was.0 + (p.0 - was.0) * k, was.1 + (p.1 - was.1) * k);
    g.shaft = Some((l, a + wrap(way - a) * 0.1));
    g.region.place(Rect {
        x: p.0 - size.0 / 2.0,
        y: p.1 - size.1 / 2.0,
        w: size.0,
        h: size.1,
    });
    p
}

/// Base and tip: one thing with a length that stays what it is. Any bit of it that can be seen
/// says where both ends are.

fn line_points(
    only: &[Pyramid],
    idx: &[usize],
    c: &Ctx,
    going: &mut [Going],
    stick: &mut Option<PoseFollower>,
    avoid: &[Vec<Rect>],
    cam: &[Step],
    bodies: &mut BTreeMap<u32, Vec<Step>>,
    body_ids: &[(u8, u32)],
) {
    if !going
        .iter()
        .any(|g| matches!(g.part.kind, Kind::Base | Kind::Tip))
    {
        return;
    }
    let n = only.len() - 1;
    let fps = c.info.fps as f32;
    let hands: Vec<Vec<Rect>> = idx
        .iter()
        .zip(avoid)
        .map(|(f, a)| {
            let mut v = a.clone();
            v.extend(
                c.known
                    .iter()
                    .filter(|k| k.kind.front() > 1 && k.kind.drives())
                    .filter_map(|k| k.at(*f)),
            );
            v
        })
        .collect();
    let body = body_ids
        .iter()
        .find(|b| b.0 < 2)
        .and_then(|(_, id)| bodies.get(id))
        .cloned()
        .unwrap_or_default();
    // Each follows its own spot. The line between them, when both are there, is one more
    // opinion: how the whole length of it lies says where its ends are, also when one is covered.
    let size = |g: &Going| {
        let r = c.rect(&g.part.rect);
        (r.w, r.h)
    };
    let known = |kind: Kind, f: usize| {
        c.known
            .iter()
            .find(|k| k.kind == kind)
            .and_then(|k| k.at(f))
            .map(|r| r.centre())
    };
    // Where hands and head are in every frame of this run.
    let fronts: Vec<Vec<Option<Rect>>> = c
        .known
        .iter()
        .filter(|k| k.kind.front() > 1 && k.kind.drives())
        .map(|k| idx.iter().map(|f| k.at(*f)).collect())
        .chain(
            going
                .iter()
                .filter(|g| g.part.kind.front() > 1 && g.part.kind.drives())
                .filter_map(|g| {
                    let s = bodies.get(&g.part.id)?;
                    let mut v: Vec<Option<Rect>> = s.iter().map(|s| s.rect).collect();
                    // The run's first frame isn't in its steps: as in the second.
                    v.insert(0, *v.first()?);
                    Some(v)
                }),
        )
        .collect();
    let mut got: BTreeMap<u32, Vec<Step>> = BTreeMap::new();
    for j in 0..n {
        let step = cam.get(j);
        // They lie along the line between them, so the tip doesn't turn by itself.
        let mid = |kind: Kind| {
            going
                .iter()
                .find(|g| g.part.kind == kind)
                .map(|g| g.region.rect().centre())
                .or_else(|| known(kind, idx[j]))
        };
        if let (Some(b), Some(t)) = (mid(Kind::Base), mid(Kind::Tip)) {
            let (x, y) = (t.0 - b.0, t.1 - b.1);
            // (Holding the base to it as well made strokes between them less exact.)
            for g in going.iter_mut().filter(|g| g.part.kind == Kind::Tip) {
                let (w, h) = size(g);
                if x.hypot(y) >= 0.5 * w.min(h) {
                    g.region.turn(x.atan2(-y));
                }
            }
        }
        let zoom = step
            .filter(|s| s.q > 0.3)
            .map_or(1.0, |s| s.m.scale.clamp(-0.04, 0.04).exp());
        let moved = match (
            j.checked_sub(1)
                .and_then(|j| body.get(j))
                .and_then(|s| s.rect),
            body.get(j).and_then(|s| s.rect),
        ) {
            (Some(a), Some(b)) => (b.x - a.x, b.y - a.y),
            _ => step
                .filter(|s| s.q > 0.2)
                .map_or((0.0, 0.0), |s| (s.m.dx, s.m.dy)),
        };
        let two = &only[j..=j + 1];
        let hint = stick.as_mut().map(|line| {
            line.carry(zoom, moved);
            line.run(two, fps, &hands[j..=j + 1]);
            let p = line.pose();
            let (mut b, mut t) = (p.c, line.tip(&p));
            // One of them was followed before and stays: the other goes by that.
            if let Some(q) = known(Kind::Base, idx[j]) {
                t = (t.0 + q.0 - b.0, t.1 + q.1 - b.1);
                b = q;
            } else if let Some(q) = known(Kind::Tip, idx[j]) {
                b = (b.0 + q.0 - t.0, b.1 + q.1 - t.1);
                t = q;
            }
            (b, t, line.is_covered())
        });
        for g in going
            .iter_mut()
            .filter(|g| matches!(g.part.kind, Kind::Base | Kind::Tip))
        {
            let was = g.region.rect().centre();
            g.region.carry(zoom, moved);
            let mut s = g
                .region
                .run(two, fps, &hands[j..=j + 1])
                .pop()
                .unwrap_or_default();
            let at = s.rect.map_or(was, |r| r.centre());
            let mut to = at;
            if let Some((b, t, covered)) = hint {
                let k = if covered {
                    0.0
                } else if g.part.kind == Kind::Tip {
                    1.0
                } else {
                    0.3
                };
                let l = if g.part.kind == Kind::Tip { t } else { b };
                // Its own opinion counts for what it is sure of.
                let own = if s.hide == ALL {
                    0.15
                } else {
                    g.region.seen().clamp(0.0, 1.0)
                };
                let k = (k * (1.6 - own)).clamp(0.0, 1.0);
                to = (at.0 + (l.0 - at.0) * k, at.1 + (l.1 - at.1) * k);
            }
            let (w, h) = size(g);
            if g.part.kind == Kind::Tip {
                let base = got
                    .get(&BASE)
                    .and_then(|v| v.last())
                    .and_then(|s| s.rect)
                    .map(|r| r.centre())
                    .or_else(|| known(Kind::Base, idx[j + 1]));
                if let Some(b) = base {
                    let front = || hands[j + 1].iter().filter(|r| r.w > 2.0);
                    to = under(b, to, g, front, (w, h));
                }
            }
            // What is around it carries it: the skin there, without what is in front of it. Measured on
            // points hidden and predicted from those around: base 0.232 -> 0.135 of its box.
            let here = g.skin.unwrap_or(was);
            let mut skin = around(&two[0], &two[1], here, 1.5 * w.max(h), &hands[j])
                .map_or((here.0 + moved.0, here.1 + moved.1), |m| {
                    (here.0 + m.dx, here.1 + m.dy)
                });
            let base = g.part.kind == Kind::Base;
            if !base {
                // Whatever is over the tip takes it along, across the shaft, by half.
                let root = got
                    .get(&BASE)
                    .and_then(|v| v.last())
                    .and_then(|s| s.rect)
                    .map(|r| r.centre())
                    .or_else(|| known(Kind::Base, idx[j + 1]));
                if let (Some(b), Some(m)) = (root, over(&fronts, j, here, 0.8 * w.max(h))) {
                    let u = (here.0 - b.0, here.1 - b.1);
                    let l = u.0.hypot(u.1).max(1.0);
                    let u = (u.0 / l, u.1 / l);
                    let d = (m.0 - (skin.0 - here.0), m.1 - (skin.1 - here.1));
                    let along = d.0 * u.0 + d.1 * u.1;
                    skin.0 += 0.5 * (d.0 - along * u.0);
                    skin.1 += 0.5 * (d.1 - along * u.1);
                }
            }
            g.skin = Some(skin);
            let k = if base { 0.0 } else { 0.5 };
            to = (skin.0 + (to.0 - skin.0) * k, skin.1 + (to.1 - skin.1) * k);
            s.m.dx = to.0 - was.0;
            s.m.dy = to.1 - was.1;
            s.q = s.q.max(0.5);
            s.rect = Some(Rect {
                x: to.0 - w / 2.0,
                y: to.1 - h / 2.0,
                w,
                h,
            });
            got.entry(g.part.id).or_default().push(s);
        }
    }
    bodies.extend(got);
}

/// Distance between the boxes (or of the one), from the two eyes, per frame after the first.
fn depth(frames: &[Frame], bodies: &[&Vec<Step>], places: &[Rect]) -> Vec<f32> {
    let n = frames.len() - 1;
    let at = |k: usize| -> Vec<Rect> {
        bodies
            .iter()
            .zip(places)
            .map(|(b, r)| {
                if k == 0 {
                    *r
                } else {
                    b[k - 1].rect.unwrap_or(*r)
                }
            })
            .collect()
    };
    let where_: Vec<Vec<Rect>> = (0..=n).map(at).collect();
    // Every other frame is enough; the rest is filled in between.
    let every: Vec<Option<f32>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..=n)
            .step_by(2)
            .collect::<Vec<_>>()
            .chunks(8)
            .map(|ks| {
                let (ks, where_) = (ks.to_vec(), &where_);
                s.spawn(move || {
                    ks.into_iter()
                        .map(|k| {
                            let right = frames[k].1.as_ref()?;
                            let d: Vec<f32> = where_[k]
                                .iter()
                                .filter_map(|r| disparity(&frames[k].0, right, *r))
                                .collect();
                            match d.as_slice() {
                                [a, b] => Some(b - a),
                                [a] if where_[k].len() == 1 => Some(*a),
                                _ => None,
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        hs.into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    (1..=n)
        .map(|k| {
            let (a, b) = (
                every.get(k / 2).copied().flatten(),
                every.get(k.div_ceil(2)).copied().flatten(),
            );
            match (a, b) {
                (Some(a), Some(b)) => (a + b) / 2.0,
                (Some(a), None) | (None, Some(a)) => a,
                _ => f32::NAN,
            }
        })
        .collect()
}

fn progress(c: &Ctx, frames: usize) {
    let mut s = c.sh.state.lock().unwrap();
    let done = c.frames_done + frames;
    s.progress = (done as f64 / c.frames_all as f64).min(1.0);
    s.speed = done as f64 / c.info.fps / c.started.elapsed().as_secs_f64().max(0.05);
}

fn undo(s: &Step) -> Step {
    let m = &s.m;
    Step {
        m: super::fit::Motion {
            dx: -m.dx,
            dy: -m.dy,
            rot: -m.rot,
            scale: -m.scale,
            stretch: -m.stretch,
            shear: -m.shear,
            ..*m
        },
        ..*s
    }
}

/// A run followed backwards, turned round: every step undone and leading the other way.
fn turned(line: Line) -> Line {
    let back = |v: Vec<Step>| v.iter().rev().map(undo).collect::<Vec<_>>();
    let bodies = line
        .bodies
        .into_iter()
        .map(|(id, p)| {
            // The step into a frame ends where the box was then: one place further on.
            type At = [[i16; 2]; super::plan::DOTS];
            let mut at: Vec<(Option<Rect>, f32, u32, [f32; 2], At)> = p
                .steps
                .iter()
                .rev()
                .skip(1)
                .map(|s| (s.rect, s.rot, s.dots, s.turn, s.at))
                .collect();
            at.push((None, 0.0, 0, [0.0; 2], At::default()));
            let mut steps = back(p.steps);
            at.resize(steps.len(), (None, 0.0, 0, [0.0; 2], At::default()));
            for (s, (r, rot, dots, turn, spots)) in steps.iter_mut().zip(at) {
                s.rect = r;
                s.rot = rot;
                s.dots = dots;
                s.turn = turn;
                s.at = spots;
            }
            let path = Path1 {
                steps,
                cells: p.cells.into_iter().map(back).collect(),
                seen: p.seen.into_iter().rev().collect(),
                apart: Vec::new(),
            };
            (id, path)
        })
        .collect();
    let mut depth: Vec<f32> = line.depth.into_iter().rev().skip(1).collect();
    depth.push(f32::NAN);
    Line {
        bodies,
        cam: back(line.cam),
        depth: if depth.len() > 1 { depth } else { Vec::new() },
    }
}

/// Somewhere between two steps into the same frame: `w` = 0 the first, 1 the second.
fn between(p: &Step, q: &Step, w: f32) -> Step {
    let l = |a: f32, b: f32| a + (b - a) * w;
    // Motion counts by how well it was seen, too.
    let wq = if p.q + q.q > 1e-4 {
        w * q.q / ((1.0 - w) * p.q + w * q.q).max(1e-4)
    } else {
        w
    };
    let m = |a: f32, b: f32| a + (b - a) * wq;
    let rect = match (p.rect, q.rect) {
        (Some(r), Some(s)) => Some(Rect {
            x: l(r.x, s.x),
            y: l(r.y, s.y),
            w: l(r.w, s.w),
            h: l(r.h, s.h),
        }),
        (r, s) => r.or(s),
    };
    Step {
        m: super::fit::Motion {
            dx: m(p.m.dx, q.m.dx),
            dy: m(p.m.dy, q.m.dy),
            rot: m(p.m.rot, q.m.rot),
            scale: m(p.m.scale, q.m.scale),
            stretch: m(p.m.stretch, q.m.stretch),
            shear: m(p.m.shear, q.m.shear),
            ..p.m
        },
        q: l(p.q, q.q),
        rect,
        hide: if w < 0.5 { p.hide } else { q.hide },
        dots: if w < 0.5 { p.dots } else { q.dots },
        at: {
            let none = |s: &Step| s.at.iter().all(|a| *a == [0; 2]);
            match (none(p), none(q)) {
                (true, _) => q.at,
                (_, true) => p.at,
                _ => std::array::from_fn(|i| {
                    std::array::from_fn(|k| l(f32::from(p.at[i][k]), f32::from(q.at[i][k])) as i16)
                }),
            }
        },
        turn: match (p.turn == [0.0; 2], q.turn == [0.0; 2]) {
            (false, false) => [l(p.turn[0], q.turn[0]), l(p.turn[1], q.turn[1])],
            (true, _) => q.turn,
            _ => p.turn,
        },
        rot: match (p.rect.is_some(), q.rect.is_some()) {
            (true, true) => l(p.rot, q.rot),
            (true, false) => p.rot,
            _ => q.rot,
        },
    }
}

/// One section out of following forward from its first pin and back from its last. Every part
/// keeps to its own pins: between two of them both directions count, each most near its own pin
/// and more where the box looks more like its pins. Far apart, only the better one counts:
/// halfway between two places is neither. How far apart they were is kept, where nothing says
/// which is right. `pad`: frames before the forward run begins.
fn meet(f: Line, b: Line, pad: usize, first: usize, pins: &[Pin], fps: f32) -> Line {
    let n = pad + f.cam.len();
    let at = |v: &[Step], i: usize, from: usize| -> Step {
        i.checked_sub(from)
            .and_then(|k| v.get(k))
            .copied()
            .unwrap_or_default()
    };
    let mut ids: Vec<u32> = pins
        .iter()
        .flat_map(|p| p.parts.iter().map(|p| p.id))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let none = Path1::default();
    let mut bodies = BTreeMap::new();
    for id in ids {
        let own: Vec<(usize, bool)> = pins
            .iter()
            .flat_map(|p| {
                p.parts
                    .iter()
                    .filter(|b| b.id == id)
                    .map(|b| (p.frame, b.gone))
            })
            .collect();
        let (x, y) = (
            f.bodies.get(&id).unwrap_or(&none),
            b.bodies.get(&id).unwrap_or(&none),
        );
        let count = x.cells.len().max(y.cells.len());
        let mut out = Path1 {
            cells: vec![Vec::with_capacity(n); count],
            ..Path1::default()
        };
        // Which pins it lies between, frame by frame.
        let mut k = 0;
        let mut ws: Vec<Option<f32>> = Vec::with_capacity(n);
        for i in 0..n {
            let frame = first + 1 + i;
            while k < own.len() && own[k].0 < frame {
                k += 1;
            }
            let before = k.checked_sub(1).map(|j| own[j]);
            let after = own.get(k).copied();
            let (p, q) = (at(&x.steps, i, pad), at(&y.steps, i, 0));
            let seen =
                |v: &[f32], i: Option<usize>| i.and_then(|i| v.get(i)).copied().unwrap_or(0.0);
            // Base and tip come from what carries them: the further from a point, the less it knows.
            let line = id == BASE || id == TIP;
            let (sp, sq) = if line {
                (0.8, 0.8)
            } else {
                (seen(&x.seen, i.checked_sub(pad)), seen(&y.seen, Some(i)))
            };
            let mut far = 0.0;
            // How much the backward run counts; none = it isn't there.
            let w = match (before, after) {
                (Some((_, true)), _) | (None, Some((_, true))) | (None, None) => None,
                (Some(_), None) | (Some(_), Some((_, true))) => Some(0.0),
                (None, Some(_)) => Some(1.0),
                (Some((fa, _)), Some((fb, _))) => {
                    let t = (frame - fa) as f32 / (fb - fa + 1) as f32;
                    // At the pin itself the backward run has no place yet.
                    if frame == fb {
                        Some(0.0)
                    } else if p.rect.is_none() && q.rect.is_none() {
                        None
                    } else {
                        let (a, b) = (
                            if p.rect.is_some() {
                                sp.max(0.05).powi(6) * (1.0 - t)
                            } else {
                                0.0
                            },
                            if q.rect.is_some() {
                                sq.max(0.05).powi(6) * t
                            } else {
                                0.0
                            },
                        );
                        let w = b / (a + b).max(1e-12);
                        if let (Some(r), Some(s)) = (p.rect, q.rect) {
                            let (u, v) = (r.centre(), s.centre());
                            let d = ((u.0 - v.0) / r.w.max(1.0)).hypot((u.1 - v.1) / r.h.max(1.0));
                            let clear = p.hide != ALL && q.hide != ALL;
                            if clear && !line && (sp - sq).abs() < 0.15 {
                                far = d;
                            }
                            Some(if d > APART && !line { w.round() } else { w })
                        } else {
                            Some(w)
                        }
                    }
                }
            };
            ws.push(w);
            out.steps
                .push(w.map_or(Step::default(), |w| between(&p, &q, w)));
            for (j, c) in out.cells.iter_mut().enumerate() {
                let get = |p: &Path1, from: usize| {
                    p.cells.get(j).map_or(Step::default(), |v| at(v, i, from))
                };
                c.push(w.map_or(Step::default(), |w| between(&get(x, pad), &get(y, 0), w)));
            }
            out.seen.push(match w {
                // Covered is not lost: nothing is taken from it meanwhile.
                Some(w) if w > 0.5 => {
                    if q.hide == ALL {
                        1.0
                    } else {
                        sq
                    }
                }
                Some(_) => {
                    if p.hide == ALL {
                        1.0
                    } else {
                        sp
                    }
                }
                None => 1.0,
            });
            out.apart.push(far);
        }
        // Where one run hands over to the other, over half a second: never from one frame to the
        // next. At a point itself it stays exactly there.
        let r = (fps * 0.3) as usize;
        for i in 0..n {
            let Some(w) = ws[i] else { continue };
            let frame = first + 1 + i;
            // As far as the points on both sides allow.
            let room = own
                .iter()
                .map(|o| o.0.abs_diff(frame))
                .min()
                .unwrap_or(r)
                .min(r);
            let near = &ws[i.saturating_sub(room)..(i + room + 1).min(n)];
            let all: Vec<f32> = near.iter().flatten().copied().collect();
            let mean = all.iter().sum::<f32>() / all.len().max(1) as f32;
            if (mean - w).abs() > 0.02 {
                let (p, q) = (at(&x.steps, i, pad), at(&y.steps, i, 0));
                if p.rect.is_some() && q.rect.is_some() {
                    let s = between(&p, &q, mean);
                    (out.steps[i].rect, out.steps[i].rot) = (s.rect, s.rot);
                }
            }
        }
        bodies.insert(id, out);
    }
    let z = pins.last().map_or(first, |p| p.frame) - first;
    let cam = (0..n)
        .map(|i| {
            let (p, q) = (at(&f.cam, i, pad), at(&b.cam, i, 0));
            let w = match (i < pad, i < z) {
                (true, _) => 1.0,
                (_, false) => 0.0,
                _ => (i + 1 - pad) as f32 / (z - pad + 1) as f32,
            };
            between(&p, &q, w)
        })
        .collect();
    let depth = if f.depth.is_empty() && b.depth.is_empty() {
        Vec::new()
    } else {
        (0..n)
            .map(|i| {
                let p = i.checked_sub(pad).and_then(|k| f.depth.get(k)).copied();
                let q = b.depth.get(i).copied();
                match (p.filter(|v| v.is_finite()), q.filter(|v| v.is_finite())) {
                    (Some(p), Some(q)) => (p + q) / 2.0,
                    (Some(v), None) | (None, Some(v)) => v,
                    _ => f32::NAN,
                }
            })
            .collect()
    };
    Line { bodies, cam, depth }
}

/// Takes up a pin's parts, knowing how each looks at all its pins. Parts it doesn't mention go
/// on as they were; parts it says are gone stop. `rest`: the pins still to come.
fn take_up(
    c: &Ctx,
    pin: &Pin,
    rest: &[&Pin],
    looks: &[Shot],
    going: &mut Vec<Going>,
    stick: &mut Option<PoseFollower>,
) {
    for p in &pin.parts {
        let old = going
            .iter()
            .position(|g| g.part.id == p.id)
            .map(|i| going.remove(i));
        if p.gone {
            continue;
        }
        let r = c.rect(&p.rect);
        let next = rest
            .iter()
            .find_map(|n| n.parts.iter().find(|q| q.id == p.id))
            .filter(|q| !q.gone);
        let to = next.map_or(r, |q| c.rect(&q.rect));
        let line = matches!(p.kind, Kind::Tip | Kind::Base);
        // The pins at the two ends of this stretch count most.
        let until = rest
            .iter()
            .find(|n| n.parts.iter().any(|q| q.id == p.id))
            .map(|n| n.frame);
        let shots = |want: fn(What) -> bool| -> Vec<Seen> {
            looks
                .iter()
                .filter(|s| s.id == p.id && want(s.what))
                .map(|s| Seen {
                    near: s.what == What::Pin && (s.frame == pin.frame || Some(s.frame) == until),
                    ..s.seen.clone()
                })
                .collect()
        };
        let seed = Seed {
            kind: p.kind,
            lock: if line { Lock::Follow } else { p.lock },
            rect: r,
            rot: p.rot,
            dots: p
                .dots
                .all()
                .iter()
                .map(|d| (d[0] - 0.5, d[1] - 0.5))
                .collect(),
            outline: p
                .outline
                .all()
                .iter()
                .map(|d| (d[0] - 0.5, d[1] - 0.5))
                .collect(),
            model: c.models.get(&p.id).cloned(),
            face: p.face,
            next: to,
            hid: p.hid,
            covered: p.covered,
            looks: shots(|w| matches!(w, What::Pin | What::Album)),
            nots: shots(|w| w == What::Not),
            // (The base was followed less well knowing them.)
            covers: match p.kind {
                Kind::Base => Vec::new(),
                _ => shots(|w| w == What::Cover),
            },
            stays: line,
        };
        let region = match old.filter(|g| g.part.lock == p.lock && g.part.kind == p.kind) {
            // It was there already: only put right, so it keeps what it has learnt.
            Some(mut g) => {
                if g.region.put_right(&seed) {
                    g.region
                } else {
                    follower(&seed)
                }
            }
            None => follower(&seed),
        };
        going.push(Going {
            part: *p,
            region,
            shaft: None,
            skin: None,
        });
    }
    // Base and tip are followed as one.
    let shots: Vec<&Shot> = looks.iter().filter(|s| s.line.is_some()).collect();
    if let Some((b, t)) = shots
        .iter()
        .find(|s| s.frame == pin.frame)
        .and_then(|s| s.line)
    {
        match stick {
            Some(l) => l.line_at(b, t),
            None => {
                let views = shots.iter().map(|s| s.seen.view.clone()).collect();
                *stick = Some(PoseFollower::line(b, t, c.length, views));
            }
        }
    }
}

/// Follows the parts forward from the first pin, a run of frames at a time, taking up every
/// pin on the way.
struct Follower<'a> {
    going: Vec<Going>,
    stick: Option<PoseFollower>,
    todo: VecDeque<&'a Pin>,
    looks: &'a [Shot],
    src: Source,
    carry: Option<Arc<Vec<u8>>>,
    pos: usize,
    to: usize,
}

impl<'a> Follower<'a> {
    fn new(pins: &'a [Pin], from: usize, to: usize, looks: &'a [Shot]) -> Self {
        Follower {
            going: Vec::new(),
            stick: None,
            todo: pins.iter().collect(),
            looks,
            src: Source::new(from),
            carry: None,
            pos: from,
            to,
        }
    }

    /// The next run of at most `chunk` frames. False = that was all.
    fn run(
        &mut self,
        c: &Ctx,
        chunk: usize,
        line: &mut Line,
        learn: Option<&mut Vec<Vec<(PartBox, Look)>>>,
    ) -> Result<bool, String> {
        if self.pos >= self.to {
            return Ok(false);
        }
        // `at`: the frame in hand that the next steps lead on from.
        let carried = usize::from(self.carry.is_some());
        let at = self.pos - carried;
        while self.todo.front().is_some_and(|p| p.frame <= at) {
            if let Some(p) = self.todo.pop_front() {
                let rest: Vec<&Pin> = self.todo.iter().copied().collect();
                take_up(c, p, &rest, self.looks, &mut self.going, &mut self.stick);
            }
        }
        // As far as the next pin, which is then the last frame of this run.
        let stop = self
            .todo
            .front()
            .map_or(self.to, |p| (p.frame + 1).min(self.to));
        let mut bytes: Vec<Arc<Vec<u8>>> = self.carry.take().into_iter().collect();
        let want = chunk.min(stop.max(self.pos + 1) - self.pos) + carried;
        while bytes.len() < want {
            let Some(b) = self.src.next(c)? else {
                break;
            };
            bytes.push(b);
        }
        if bytes.len() < 2 {
            if bytes.len() < want || self.pos + 1 >= self.to {
                return Ok(false);
            }
            // Two pins next to each other, or a lone first frame.
            self.pos += bytes.len() - carried;
            self.carry = bytes.pop();
            return Ok(true);
        }
        let ps = pyramids(c, &bytes);
        if let Some(learn) = learn.filter(|l| l.len() < 3) {
            let set: Vec<_> = self
                .going
                .iter()
                .filter(|g| g.part.kind.drives() && !g.region.away())
                .map(|g| {
                    let r = g.region.rect();
                    let p = PartBox {
                        rect: c.unit(&r),
                        ..g.part
                    };
                    (p, Look::new(&ps[0].0, r))
                })
                .collect();
            if !set.is_empty() {
                learn.push(set);
            }
        }
        let idx: Vec<usize> = (at..at + ps.len()).collect();
        advance(&ps, &idx, c, &mut self.going, &mut self.stick, line);
        self.pos += bytes.len() - carried;
        if bytes.len() < want {
            return Ok(false);
        }
        self.carry = bytes.pop();
        Ok(true)
    }
}

/// Forward from the first pin to frame `to` (not included). None = stopped.
fn forward(
    c: &Ctx,
    pins: &[Pin],
    to: usize,
    looks: &[Shot],
    done: &AtomicUsize,
    learn: &mut Vec<Vec<(PartBox, Look)>>,
) -> Result<Option<Line>, String> {
    let mut line = Line::default();
    let mut t = Follower::new(pins, pins[0].frame, to, looks);
    loop {
        if stopping(c.sh) {
            return Ok(None);
        }
        let n = line.cam.len();
        let more = t.run(c, CHUNK, &mut line, Some(&mut *learn))?;
        progress(c, done.fetch_add(line.cam.len() - n, Ordering::Relaxed));
        if !more {
            return Ok(Some(line));
        }
    }
}

/// Follows the parts backward from the last pin to frame `to`, turned round. None = stopped.
fn backward(
    c: &Ctx,
    pins: &[Pin],
    to: usize,
    looks: &[Shot],
    done: &AtomicUsize,
) -> Result<Option<Line>, String> {
    let mut line = Line::default();
    let mut going: Vec<Going> = Vec::new();
    let mut stick = None;
    let mut todo: VecDeque<&Pin> = pins.iter().rev().collect();
    let mut hi = pins[pins.len() - 1].frame;
    while hi > to {
        if stopping(c.sh) {
            return Ok(None);
        }
        while todo.front().is_some_and(|p| p.frame >= hi) {
            if let Some(p) = todo.pop_front() {
                let rest: Vec<&Pin> = todo.iter().copied().collect();
                take_up(c, p, &rest, looks, &mut going, &mut stick);
            }
        }
        let stop = todo.front().map_or(to, |p| p.frame.max(to));
        let lo = hi.saturating_sub(CHUNK).max(stop);
        let mut ps = read(c, lo, hi - lo + 1)?;
        if ps.len() < 2 {
            break;
        }
        ps.reverse();
        let idx: Vec<usize> = (0..ps.len()).map(|k| hi - k).collect();
        advance(&ps, &idx, c, &mut going, &mut stick, &mut line);
        hi = lo;
        progress(c, done.fetch_add(ps.len() - 1, Ordering::Relaxed));
    }
    Ok(Some(turned(line)))
}

/// How a section got its boxes.
#[derive(Clone, Copy, PartialEq)]
enum How {
    Drawn,
    Recognised,
    /// Same places as before, though nothing there looked familiar.
    Guessed,
}

fn track_section(c: &mut Ctx, id: u32, mut pins: Vec<Pin>, how: How) -> Result<(), String> {
    let (first, end, was, background) = {
        let mut s = c.sh.state.lock().unwrap();
        let Some(k) = s.saved.index(id) else {
            return Ok(());
        };
        s.saved.straight(&mut pins);
        let x = &mut s.saved.sections[k];
        let r = (x.first, x.end, x.status, x.background);
        x.status = Status::Tracking;
        s.version += 1;
        r
    };
    let whole = follow_pins(c, first, end, &pins, background);
    let Some((raw, runs, learn)) = whole.inspect_err(|_| back(c, id, was))? else {
        back(c, id, was);
        return Ok(());
    };
    let fps = c.info.fps as f32;
    let drivers = {
        let s = c.sh.state.lock().unwrap();
        s.saved
            .index(id)
            .map(|k| s.saved.sections[k].drivers.clone())
            .unwrap_or_default()
    };
    let sig = signals(&raw, fps, &drivers);
    let doubts = doubtful(&raw, &runs, &sig.v[0], fps);
    let conf = sig.confidence[0];
    let sure = how == How::Drawn;
    if sure || conf > 0.5 {
        c.looks.extend(learn);
        let extra = c.looks.len().saturating_sub(24);
        c.looks.drain(..extra);
        c.last = raw
            .bodies
            .iter()
            .filter(|b| b.kind.drives())
            .filter_map(|b| {
                let r = b.rect.iter().rev().find(|r| r[2] > 0.0)?;
                Some(PartBox {
                    covered: false,
                    partly: false,
                    hid: 0,
                    outline: Dots::default(),
                    face: false,
                    no_look: false,
                    rot: 0.0,
                    dots: Dots::default(),
                    gone: false,
                    id: b.id,
                    kind: b.kind,
                    lock: pins
                        .iter()
                        .flat_map(|p| &p.parts)
                        .find(|p| p.id == b.id)
                        .map_or(Lock::Follow, |p| p.lock),
                    rect: [
                        r[0] / c.w as f32,
                        r[1] / c.h as f32,
                        r[2] / c.w as f32,
                        r[3] / c.h as f32,
                    ],
                })
            })
            .collect();
    }
    let mut s = c.sh.state.lock().unwrap();
    let Some(k) = s.saved.index(id) else {
        return Ok(());
    };
    c.frames_done += work(&s.saved.sections[k]);
    let x = &mut s.saved.sections[k];
    x.confidence = conf;
    // A guess must show a clearer rhythm than a box someone drew.
    let need = if sure { UNSURE } else { UNSURE + 0.25 };
    // Stillness in a guessed place says nothing: whoever it is may be elsewhere.
    x.status = if sig.rest && how != How::Guessed && sig.place.is_none() {
        Status::Rest
    } else if conf < need {
        Status::Needs
    } else {
        Status::Tracked
    };
    (c.sh.log)(
        "info",
        &format!(
            "tracking: {:.1}–{:.1} s: {:?}, {} pin(s){}, quality {:.2}, confidence {:.2}, {} doubtful",
            first as f64 / c.info.fps,
            end as f64 / c.info.fps,
            x.status,
            pins.len(),
            if sure { "" } else { ", found again" },
            sig.quality,
            conf,
            doubts.len(),
        ),
    );
    x.doubts = doubts;
    x.stale = false;
    let parts: Vec<(u32, Kind)> = raw.bodies.iter().map(|b| (b.id, b.kind)).collect();
    let (a, b) = (x.first, x.end);
    x.touched(&parts, a, b);
    x.raw = Some(Arc::new(raw));
    x.signals = Some(sig);
    s.version += 1;
    Ok(())
}

/// What a section remembers about its parts.
fn context(c: &mut Ctx, frame: usize) {
    let s = c.sh.state.lock().unwrap();
    let Some(x) = s.saved.at(frame).map(|k| &s.saved.sections[k]) else {
        return;
    };
    c.album.clone_from(&x.album);
    if let Some(k) = s.saved.at(frame) {
        c.album.extend(s.saved.shared(k));
    }
    c.nots.clone_from(&x.nots);
    c.models.clear();
    for p in &x.pins {
        for b in p
            .parts
            .iter()
            .filter(|b| !b.gone && !b.covered && b.dots.all().len() >= 4)
        {
            let r = c.rect(&b.rect);
            c.models.entry(b.id).or_insert_with(|| {
                let at = b
                    .dots
                    .all()
                    .iter()
                    .map(|d| (d[0] - 0.5, d[1] - 0.5))
                    .collect();
                (at, (r.w, r.h))
            });
        }
    }
    let (w, h) = (c.w as f32, c.h as f32);
    let pinned = x
        .pins
        .iter()
        .filter_map(|p| {
            let at = |k: Kind| {
                let b = p.parts.iter().find(|b| b.kind == k && !b.gone)?;
                Some((
                    (b.rect[0] + b.rect[2] / 2.0) * w,
                    (b.rect[1] + b.rect[3] / 2.0) * h,
                ))
            };
            let (b, t) = (at(Kind::Base)?, at(Kind::Tip)?);
            Some((t.0 - b.0).hypot(t.1 - b.1))
        })
        .fold(0.0, f32::max);
    c.length = if x.length > 0.0 { x.length * w } else { pinned };
}

/// Stopped or failed part way: the section is as it was.
fn back(c: &Ctx, id: u32, was: Status) {
    let mut s = c.sh.state.lock().unwrap();
    if let Some(k) = s.saved.index(id) {
        s.saved.sections[k].status = was;
        s.version += 1;
    }
}

type Followed = (Raw, Vec<Line>, Vec<Vec<(PartBox, Look)>>);

/// Follows a section's pins: back from the first, between each two from both sides, on from
/// the last. None = stopped.
fn follow_pins(
    c: &mut Ctx,
    first: usize,
    end: usize,
    pins: &[Pin],
    background: Option<[f32; 4]>,
) -> Result<Option<Followed>, String> {
    c.background = background
        .or_else(|| pins.iter().find_map(|p| p.background))
        .map(|b| c.rect(&b));
    context(c, first);
    let looks = look_at(c, pins)?;
    let c: &Ctx = c;
    let mut learn = Vec::new();
    let done = AtomicUsize::new(0);
    let (f, b) = std::thread::scope(|s| {
        let (looks, done) = (&looks, &done);
        let back = s.spawn(move || backward(c, pins, first, looks, done));
        (forward(c, pins, end, looks, done, &mut learn), back.join())
    });
    let b = b.map_err(|_| "tracking stopped unexpectedly".to_string())?;
    let (Some(f), Some(b)) = (f?, b?) else {
        return Ok(None);
    };
    let runs = vec![meet(
        f,
        b,
        pins[0].frame - first,
        first,
        pins,
        c.info.fps as f32,
    )];
    let raw = assemble(c, first, pins, &runs);
    Ok(Some((raw, runs, learn)))
}

/// Stretches where a box is probably not on what it was put on: the two directions put it in
/// different places, or it looks unlike its pins and there is no clear beat either. (On real
/// footage looks alone say little: bodies turn, hands cover things. Where there was a beat,
/// what came out matched hand-made scripts 26 times in 27.)
fn doubtful(raw: &Raw, runs: &[Line], stroke: &[f32], fps: f32) -> Vec<Doubt> {
    let n = raw.len();
    let half = (fps * 4.0) as usize;
    let hop = (fps as usize).max(1);
    let beat: Vec<f32> = (0..n.div_ceil(hop))
        .map(|k| {
            let i = k * hop;
            let (a, b) = (i.saturating_sub(half), (i + half).min(n));
            // At the ends the window stays whole.
            let (a, b) = (
                a.min(b.saturating_sub(2 * half)),
                b.max((a + 2 * half).min(n)),
            );
            stroke.get(a..b).map_or(0.0, |v| rhythm(v, fps))
        })
        .collect();
    let mut bad: Vec<Option<Why>> = vec![None; n];
    for b in raw.bodies.iter().filter(|b| b.kind.drives()) {
        let mut at = 1;
        for l in runs {
            if let Some(p) = l.bodies.get(&b.id) {
                for i in 0..p.steps.len() {
                    let lost = p.seen.get(i).is_some_and(|s| *s < LOST)
                        && beat.get((at + i) / hop).is_some_and(|b| *b < BEAT);
                    let apart = p.apart.get(i).is_some_and(|a| *a > APART);
                    if let Some(x) = bad.get_mut(at + i) {
                        if apart {
                            *x = Some(Why::Apart);
                        } else if lost {
                            *x = x.or(Some(Why::Lost));
                        }
                    }
                }
            }
            at += l.cam.len();
        }
    }
    let (least, gap) = ((fps * 3.0) as usize, (fps * 3.0) as usize);
    let mut out: Vec<Doubt> = Vec::new();
    for (i, why) in bad.iter().enumerate().filter_map(|(i, w)| Some((i, (*w)?))) {
        let f = raw.first + i;
        match out.last_mut() {
            Some(d) if f - d.b <= gap => {
                d.b = f + 1;
                d.why = d.why.max(why);
            }
            _ => out.push(Doubt {
                a: f,
                b: f + 1,
                why,
            }),
        }
    }
    out.retain(|d| d.b - d.a >= least);
    out
}

fn assemble(c: &Ctx, start: usize, pins: &[Pin], runs: &[Line]) -> Raw {
    // Two decimals are plenty for pixels, five for angles: this goes into a file.
    let r2 = |v: f32| (v * 100.0).round() / 100.0;
    let r5 = |v: f32| (v * 1e5).round() / 1e5;
    let n: usize = 1 + runs.iter().map(|l| l.cam.len()).sum::<usize>();
    // All runs one after the other; nothing moves into the very first frame.
    let chain = |get: &dyn Fn(&Line) -> Option<&Vec<Step>>| -> Vec<Step> {
        let mut v = Vec::with_capacity(n);
        v.push(Step::default());
        for l in runs {
            let have = get(l);
            v.extend(
                (0..l.cam.len()).map(|i| have.and_then(|s| s.get(i)).copied().unwrap_or_default()),
            );
        }
        // A frame that moved nowhere is as good as its neighbour.
        if n > 1 {
            v[0].q = v[1].q;
        }
        v
    };
    let track = |s: &[Step]| Track {
        x: s.iter().map(|s| r2(s.m.dx)).collect(),
        y: s.iter().map(|s| r2(s.m.dy)).collect(),
        q: s.iter().map(|s| r2(s.q)).collect(),
    };
    let mut ids: BTreeMap<u32, PartBox> = BTreeMap::new();
    for p in pins.iter().flat_map(|p| &p.parts) {
        ids.entry(p.id).or_insert(*p);
    }
    let bodies = ids
        .into_iter()
        .map(|(id, part)| {
            let s = chain(&|l: &Line| l.bodies.get(&id).map(|p| &p.steps));
            let value =
                |pick: fn(&Step) -> f32| -> Vec<f32> { s.iter().map(|s| r5(pick(s))).collect() };
            let mut rect: Vec<[f32; 4]> = s
                .iter()
                .map(|s| {
                    s.rect
                        .map_or([0.0; 4], |r| [r2(r.x), r2(r.y), r2(r.w), r2(r.h)])
                })
                .collect();
            if rect.len() > 1 && rect[0][2] == 0.0 {
                rect[0] = rect[1];
            }
            // Exactly where it was pinned.
            for p in pins {
                if let (Some(b), Some(r)) = (
                    p.parts.iter().find(|b| b.id == id && !b.gone),
                    p.frame.checked_sub(start).and_then(|i| rect.get_mut(i)),
                ) {
                    let q = c.rect(&b.rect);
                    *r = [r2(q.x), r2(q.y), r2(q.w), r2(q.h)];
                }
            }
            // Covered, as said by hand: nothing it seems to do at that moment counts.
            let mut hidden = vec![false; n];
            for p in pins
                .iter()
                .filter(|p| p.parts.iter().any(|b| b.id == id && b.covered && !b.gone))
            {
                if let Some(h) = p.frame.checked_sub(start).and_then(|i| hidden.get_mut(i)) {
                    *h = true;
                }
            }
            let blank = |mut t: Track| {
                for (q, h) in t.q.iter_mut().zip(&hidden) {
                    if *h {
                        *q = 0.0;
                    }
                }
                t
            };
            let cells: Vec<Track> = match part.kind {
                k if k.drives() => (0..SPLIT * SPLIT)
                    .map(|i| {
                        blank(track(&chain(&|l: &Line| {
                            l.bodies.get(&id).and_then(|p| p.cells.get(i))
                        })))
                    })
                    .collect(),
                // The base's own movement, to measure against.
                Kind::Base => vec![track(&s)],
                _ => Vec::new(),
            };
            Body {
                id,
                kind: part.kind,
                cells,
                rot: value(|s| s.m.rot),
                scale: value(|s| s.m.scale),
                stretch: value(|s| s.m.stretch),
                shear: value(|s| s.m.shear),
                q: s.iter()
                    .zip(&hidden)
                    .map(|(s, h)| if *h { 0.0 } else { r2(s.q) })
                    .collect(),
                tilt: if s.iter().any(|s| s.rot != 0.0) {
                    s.iter().map(|s| (s.rot * 1e3).round() / 1e3).collect()
                } else {
                    Vec::new()
                },
                dots: if s.iter().any(|s| s.dots != 0) {
                    s.iter().map(|s| s.dots).collect()
                } else {
                    Vec::new()
                },
                at: if part.dots.all().is_empty()
                    || s.iter().all(|s| s.at.iter().all(|a| *a == [0; 2]))
                {
                    Vec::new()
                } else {
                    let n = part.dots.all().len();
                    s.iter()
                        .map(|s| s.at[..n].iter().flatten().copied().collect())
                        .collect()
                },
                turn: if s.iter().any(|s| s.turn != [0.0; 2]) {
                    s.iter()
                        .map(|s| s.turn.map(|v| (v * 1e3).round() / 1e3))
                        .collect()
                } else {
                    Vec::new()
                },
                rect,
            }
        })
        .collect();
    let mut raw = Raw {
        first: start,
        bodies,
        cam: track(&chain(&|l: &Line| Some(&l.cam))),
        depth: Vec::new(),
    };
    if c.both_eyes && c.p.vr.is_some() && runs.iter().all(|l| l.depth.len() == l.cam.len()) {
        let mut d = vec![f32::NAN];
        d.extend(runs.iter().flat_map(|l| &l.depth));
        raw.depth = fill(&d);
    }
    raw
}

/// Fills unmeasured samples from their neighbours; all unmeasured = nothing.
fn fill(d: &[f32]) -> Vec<f32> {
    let known = d.iter().filter(|v| v.is_finite()).count();
    if known * 2 < d.len() {
        return Vec::new();
    }
    let mut out = d.to_vec();
    let mut last = d.iter().copied().find(|v| v.is_finite()).unwrap_or(0.0);
    for i in 0..out.len() {
        if out[i].is_finite() {
            last = out[i];
            continue;
        }
        let next = (i..out.len()).find(|j| d[*j].is_finite());
        out[i] = match next {
            Some(j) => last + (d[j] - last) / (j - i + 1) as f32,
            None => last,
        };
        last = out[i];
    }
    out.iter().map(|v| (v * 100.0).round() / 100.0).collect()
}

pub use result::TRACK_AXES;
