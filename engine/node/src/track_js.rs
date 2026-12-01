//! Motion tracking as seen from Electron (Studio).

use crate::motion_js::MotionEngine;
use galaxy_core::engine::LogFn;
use galaxy_core::funscript::{Action, Script};
use galaxy_core::scripts::AxisScript;
use galaxy_core::tcode::Axis;
use galaxy_core::track::align;
use galaxy_core::track::frames::VrDecode;
use galaxy_core::track::job::{
    Depth, Driver, Drivers, Gen, Job, Kind, Lock, Params, PartBox, Phase, Presence, Stage, Status,
    TRACK_AXES,
};
use galaxy_core::track::plan::Why;
use napi::bindgen_prelude::*;
use napi::{Env, Task};
use napi_derive::napi;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[napi(object)]
pub struct VrDecodeJs {
    pub projection: String,
    pub stereo: String,
    pub lens_fov: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub fov: f64,
}

/// Box in picture coordinates, 0–1.
#[napi(object)]
pub struct BoxJs {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A part at one moment, in picture coordinates 0–1.
#[napi(object)]
pub struct PartJs {
    pub id: u32,
    /// head | left | right | hips | chest | custom | ignore | base | tip
    pub kind: String,
    /// fixed | follow | loose
    pub lock: String,
    /// Not in the picture at that moment.
    pub gone: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub covered: Option<bool>,
    pub no_look: Option<bool>,
    pub partly: Option<bool>,
    /// Dots that can't be seen there, as bits.
    pub hid: Option<u32>,
    /// Tilt, radians.
    pub rot: Option<f64>,
    /// x, y, x, y, … 0–1 within the box.
    pub dots: Option<Vec<f64>>,
    /// The outline, like dots.
    pub outline: Option<Vec<f64>>,
    /// The first five dots are eyes, nose and the corners of the mouth.
    pub face: Option<bool>,
}

#[napi(object)]
pub struct TrackPartJs {
    pub id: u32,
    pub kind: String,
    pub seen: Vec<f64>,
    pub pins: Vec<f64>,
    pub sure: f64,
    /// open | confirmed | check
    pub stage: String,
    pub fresh: Vec<f64>,
    pub looks: Vec<f64>,
    /// Points that give no look.
    pub bare: Vec<f64>,
    /// Points where it is covered that are remembered.
    /// Moments it is worth placing at, and whether the section was looked through for it.
    pub moments: Vec<f64>,
    pub looked: bool,
    /// How steady its box is, 0–1.
    pub steady: f64,
    /// How much its motion is smoothed, 0–1.
    pub soft: f64,
    pub covers: Vec<f64>,
    pub away: Vec<f64>,
    pub nots: Vec<f64>,
}

#[napi(object)]
pub struct LayoutJs {
    pub parts: Vec<PartJs>,
    pub background: Option<BoxJs>,
    /// From tracking; otherwise from the pins around.
    pub tracked: bool,
    /// Parts with something in front of them.
    pub covered: Vec<u32>,
    /// Part, its dots that can be seen as bits, part, …
    pub dots_seen: Vec<u32>,
}

/// Which parts drive an axis; none = automatic.
#[napi(object)]
pub struct DriverJs {
    pub parts: Vec<u32>,
    pub strongest: bool,
}

#[napi(object)]
pub struct GenJs {
    /// exact | fit | movement
    pub depth: String,
    pub pad: f64,
    pub sense: f64,
    pub lean: bool,
    pub along: f64,
    pub solid: bool,
    pub other: bool,
    pub tip: bool,
    /// The stroke's highest and lowest moment: ms, value; empty = not said.
    pub top: Vec<f64>,
    pub bottom: Vec<f64>,
    pub even: f64,
    pub detail: f64,
    pub settle: f64,
    pub touch: f64,
    pub reach: f64,
    pub moving: f64,
    pub mouth: f64,
    pub weights: Vec<WeightJs>,
}

#[napi(object)]
pub struct WeightJs {
    pub part: u32,
    pub w: f64,
}

#[napi(object)]
pub struct DoubtJs {
    pub from: f64,
    pub to: f64,
    /// lost | apart
    pub why: String,
}

#[napi(object)]
pub struct TrackSectionJs {
    pub id: u32,
    pub start_ms: f64,
    pub end_ms: f64,
    /// waiting | tracking | tracked | rest | needs
    pub status: String,
    pub confidence: f64,
    pub pins: Vec<f64>,
    pub doubts: Vec<DoubtJs>,
    /// The device rests: from, to, from, to, …
    pub rests: Vec<f64>,
    /// Followed: from, to, …
    pub seen: Vec<f64>,
    /// Stroke, surge, sway, twist, roll, pitch.
    pub drivers: Vec<DriverJs>,
    pub gen: GenJs,
    /// Goes up when what was followed changes.
    pub rev: u32,
    pub parts: Vec<TrackPartJs>,
    /// Base to tip, not foreshortened, in picture widths; 0 = the longest it was placed.
    pub length: f64,
    pub flip: bool,
    pub stale: bool,
    pub queued: bool,
    /// Neighbours with the same number are one scene.
    pub scene: u32,
    pub action: String,
    /// 0 = view A.
    pub camera: u32,
    pub label: String,
}

#[napi(object)]
pub struct TrackViewJs {
    /// idle | cuts | tracking | done | failed
    pub phase: String,
    pub progress: f64,
    pub speed: f64,
    pub paused: bool,
    pub error: Option<String>,
    pub version: f64,
    pub sections: Vec<TrackSectionJs>,
    /// Suggested markers.
    pub cuts: Vec<f64>,
    pub scanned: bool,
    /// Frames a second; 0 = not known yet.
    pub fps: f64,
    /// Following along with the player.
    pub live: bool,
    /// How far live tracking has got, ms.
    pub live_at: f64,
}

#[napi(object)]
pub struct TrackedAxisJs {
    pub axis: String,
    pub confidence: f64,
    /// at, pos, at, pos, …
    pub points: Vec<f64>,
}

#[napi(object)]
pub struct LagJs {
    /// How late the script is, ms.
    pub ms: f64,
    pub confidence: f64,
    pub flipped: bool,
}

#[napi(object)]
pub struct BuiltJs {
    pub axes: Vec<TrackedAxisJs>,
    pub lag: Option<LagJs>,
}

fn script_of(points: &[f64]) -> Option<Script> {
    let actions: Vec<Action> = points
        .chunks_exact(2)
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| Action {
            at: p[0] as i64,
            pos: p[1].clamp(0.0, 100.0),
        })
        .collect();
    (!actions.is_empty()).then_some(Script { actions })
}

fn flat(a: &[Action]) -> Vec<f64> {
    a.iter().flat_map(|a| [a.at as f64, a.pos]).collect()
}

#[napi]
pub struct MotionTracker {
    job: Arc<Job>,
    logs: Arc<Mutex<Vec<(String, String)>>>,
}

#[napi]
impl MotionTracker {
    /// `cache`: where the result is kept (loaded first if it's there).
    #[napi(constructor)]
    pub fn new(
        video: String,
        cache: Option<String>,
        vr: Option<VrDecodeJs>,
        aspect: f64,
        audio: bool,
    ) -> Self {
        let logs: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let sink = logs.clone();
        let log: LogFn = Arc::new(move |level: &str, msg: &str| {
            let mut l = sink.lock().unwrap();
            if l.len() < 1000 {
                l.push((level.to_string(), msg.to_string()));
            }
        });
        let params = Params {
            video: PathBuf::from(video),
            cache: cache.map(PathBuf::from),
            vr: vr.map(|v| VrDecode {
                projection: v.projection,
                stereo: v.stereo,
                lens_fov: v.lens_fov,
                yaw: v.yaw,
                pitch: v.pitch,
                fov: v.fov,
            }),
            aspect: if aspect.is_finite() && aspect > 0.1 {
                aspect
            } else {
                16.0 / 9.0
            },
            audio,
        };
        MotionTracker {
            job: Arc::new(Job::new(params, log)),
            logs,
        }
    }

    /// Makes the video ready for markers and pins.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn prepare(&self) -> AsyncTask<StopTask> {
        AsyncTask::new(StopTask {
            job: self.job.clone(),
            what: Then::Prepare,
        })
    }

    /// The new section's number, unless a marker is too close.
    #[napi]
    pub fn add_marker(&self, ms: f64) -> Option<u32> {
        self.job.add_marker(ms)
    }

    /// Takes away the marker a section starts at.
    #[napi]
    pub fn remove_marker(&self, section: u32) -> bool {
        self.job.remove_marker(section)
    }

    #[napi]
    pub fn move_marker(&self, section: u32, ms: f64) -> bool {
        self.job.move_marker(section, ms)
    }

    /// Looks for cuts in the background: suggested markers.
    #[napi]
    pub fn find_cuts(&self) {
        self.job.find_cuts();
    }

    /// Makes every suggested cut a marker.
    #[napi]
    pub fn use_cuts(&self) {
        self.job.use_cuts();
    }

    /// Pins where everything is at `ms`.
    #[napi]
    pub fn pin(&self, ms: f64, parts: Vec<PartJs>, background: Option<BoxJs>) -> Option<u32> {
        let parts: Vec<PartBox> = parts.into_iter().filter_map(to_part).collect();
        self.job
            .pin(ms, parts, background.and_then(|b| to_boxes(vec![b]).pop()))
    }

    #[napi]
    pub fn unpin(&self, ms: f64) {
        self.job.unpin(ms);
    }

    /// What a part is and how tightly it holds, in the whole section.
    #[napi]
    pub fn set_part(&self, section: u32, part: u32, kind: String, lock: String) {
        self.job
            .set_part(section, part, Kind::from_name(&kind), to_lock(&lock));
    }

    #[napi]
    pub fn remove_part(&self, section: u32, part: u32) {
        self.job.remove_part(section, part);
    }

    /// `what`: leaves | comes | throughout.
    #[napi]
    pub fn set_presence(&self, section: u32, part: PartJs, ms: f64, what: String) {
        let Some(p) = to_part(part) else { return };
        let what = match what.as_str() {
            "leaves" => Presence::Leaves,
            "comes" => Presence::Comes,
            _ => Presence::Throughout,
        };
        self.job.set_presence(section, p, ms, what);
    }

    #[napi]
    pub fn set_background(&self, section: u32, background: Option<BoxJs>) {
        self.job
            .set_background(section, background.and_then(|b| to_boxes(vec![b]).pop()));
    }

    #[napi]
    pub fn set_drivers(&self, section: u32, drivers: Vec<DriverJs>) {
        let mut d = Drivers::default();
        for (a, b) in d.axes.iter_mut().zip(drivers) {
            *a = Driver {
                parts: b.parts,
                strongest: b.strongest,
            };
        }
        self.job.set_drivers(section, d);
    }

    /// The doubtful stretch at `ms` is right after all.
    #[napi]
    pub fn trust(&self, ms: f64) {
        self.job.trust(ms);
    }

    /// The device rests between two moments, or doesn't any more.
    #[napi]
    pub fn rest(&self, from_ms: f64, to_ms: f64, on: bool) {
        self.job.rest(from_ms, to_ms, on);
    }

    #[napi]
    pub fn move_pin(&self, from_ms: f64, to_ms: f64) -> bool {
        self.job.move_pin(from_ms, to_ms)
    }

    /// Tracks a stretch of a section again; `parts`: only these (none = all).
    #[napi]
    pub fn retrack(&self, from_ms: f64, to_ms: f64, parts: Option<Vec<u32>>) -> bool {
        self.job
            .retrack_parts(from_ms, to_ms, &parts.unwrap_or_default())
    }

    /// Follows only these parts through a section.
    #[napi]
    pub fn track_parts(&self, section: u32, parts: Vec<u32>) {
        self.job.track_parts(section, &parts);
    }

    #[napi]
    pub fn confirm(&self, section: u32, part: u32, on: bool) {
        self.job.confirm(section, part, on);
    }

    /// Follows parts again around their new points (none = all that have any).
    #[napi]
    pub fn redo(&self, section: u32, parts: Vec<u32>) -> bool {
        self.job.redo(section, &parts)
    }

    /// How a section's script is made.
    #[napi]
    pub fn set_gen(&self, section: u32, gen: GenJs) {
        self.job.set_gen(
            section,
            Gen {
                depth: match gen.depth.as_str() {
                    "exact" => Depth::Exact,
                    "movement" => Depth::Movement,
                    _ => Depth::Fit,
                },
                pad: gen.pad as f32,
                sense: gen.sense as f32,
                lean: gen.lean,
                along: gen.along as f32,
                solid: gen.solid,
                other: gen.other,
                tip: gen.tip,
                top: moment(&gen.top),
                bottom: moment(&gen.bottom),
                even: gen.even as f32,
                detail: gen.detail as f32,
                settle: gen.settle as f32,
                touch: gen.touch as f32,
                reach: gen.reach as f32,
                moving: gen.moving as f32,
                mouth: gen.mouth as f32,
                weights: gen.weights.iter().map(|w| (w.part, w.w as f32)).collect(),
            }
            .sanitised(),
        );
    }

    /// Looks through a section for the moments these parts are worth placing at.
    #[napi]
    pub fn look_through(&self, section: u32, parts: Vec<u32>) {
        self.job.look_through(section, &parts);
    }

    /// How much these parts' motion is smoothed, 0–1.
    #[napi]
    pub fn set_soft(&self, section: u32, parts: Vec<u32>, k: f64) {
        self.job.set_soft(section, &parts, k as f32);
    }

    /// How steady these parts' boxes are, 0–1.
    #[napi]
    pub fn set_steady(&self, section: u32, parts: Vec<u32>, k: f64) {
        self.job.set_steady(section, &parts, k as f32);
    }

    /// They needn't be placed at `ms`; none = at no moment.
    #[napi]
    pub fn skip_moment(&self, section: u32, ms: Option<f64>, parts: Vec<u32>) {
        self.job.skip_moment(section, ms, &parts);
    }

    /// Remembers how a part looks at `ms`; `not`: that this isn't it.
    #[napi]
    pub fn remember(&self, ms: f64, part: u32, at: BoxJs, rot: f64, dots: Vec<f64>, not: bool) {
        if let Some(r) = to_boxes(vec![at]).pop() {
            let dots = dots
                .chunks_exact(2)
                .map(|d| [d[0] as f32, d[1] as f32])
                .collect::<Vec<_>>();
            self.job.remember(ms, part, r, rot as f32, dots.into(), not);
        }
    }

    #[napi]
    pub fn forget(&self, ms: f64, part: u32, not: bool) {
        self.job.forget(ms, part, not);
    }

    #[napi]
    pub fn set_length(&self, section: u32, length: f64) {
        self.job.set_length(section, length as f32);
    }

    /// A small grey picture, `size` × `size` bytes.
    #[napi(ts_return_type = "Promise<Buffer | null>")]
    pub fn look(&self, ms: f64, at: BoxJs, size: u32) -> AsyncTask<LookTask> {
        AsyncTask::new(LookTask {
            job: self.job.clone(),
            ms,
            rect: to_boxes(vec![at]).pop().unwrap_or([0.0, 0.0, 0.1, 0.1]),
            size: size.clamp(8, 160) as usize,
        })
    }

    /// Good spots for dots within a box: x, y, … 0–1.
    #[napi(ts_return_type = "Promise<number[]>")]
    pub fn suggest_dots(&self, ms: f64, at: BoxJs, n: u32) -> AsyncTask<DotsTask> {
        AsyncTask::new(DotsTask {
            job: self.job.clone(),
            ms,
            rect: to_boxes(vec![at]).pop().unwrap_or([0.0, 0.0, 0.1, 0.1]),
            n: n.clamp(1, 8) as usize,
        })
    }

    /// Carries a correction of one part on, up to its next pin or the section's end.
    #[napi]
    pub fn carry(&self, ms: f64, part: u32) -> bool {
        self.job.carry(ms, part)
    }

    /// Follows on from `ms`, along with the player.
    #[napi]
    pub fn live(&self, ms: f64, parts: Option<Vec<u32>>) -> bool {
        self.job.live_parts(ms, &parts.unwrap_or_default())
    }

    #[napi]
    pub fn live_to(&self, ms: f64) {
        self.job.live_to(ms);
    }

    #[napi]
    pub fn live_end(&self) {
        self.job.live_end();
    }

    /// Keeps everything as it is now, for undo.
    #[napi]
    pub fn snap(&self) -> u32 {
        self.job.snap()
    }

    #[napi]
    pub fn restore(&self, id: u32) -> bool {
        self.job.restore(id)
    }

    /// Forgets a section's tracking and pins.
    #[napi]
    pub fn clear(&self, section: u32) {
        self.job.clear(section);
    }

    /// Tracks one section from its pins.
    #[napi]
    pub fn track(&self, section: u32) {
        self.job.track(section);
    }

    /// Tracks everything that isn't yet, starting at `ms`; splits at cuts first if asked.
    #[napi]
    pub fn track_all(&self, ms: f64, cuts: bool) -> Result<()> {
        self.job.track_all(ms, cuts).map_err(Error::from_reason)
    }

    #[napi]
    pub fn set_rest(&self, section: u32, rest: bool) {
        self.job.set_rest(section, rest);
    }

    /// Names and groups sections: action | camera | label | new | join.
    #[napi]
    pub fn scene(&self, section: u32, what: String, value: String) {
        self.job.scene(section, &what, &value);
    }

    /// Turns a section's stroke over.
    #[napi]
    pub fn flip(&self, section: u32) {
        self.job.flip(section);
    }

    #[napi]
    pub fn pause(&self, on: bool) {
        self.job.pause(on);
    }

    /// Stops; what was tracked stays. Resolves when the worker has ended.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn cancel(&self) -> AsyncTask<StopTask> {
        AsyncTask::new(StopTask {
            job: self.job.clone(),
            what: Then::Stop,
        })
    }

    /// Stops and forgets everything, on disk too.
    #[napi(ts_return_type = "Promise<void>")]
    pub fn discard(&self) -> AsyncTask<StopTask> {
        AsyncTask::new(StopTask {
            job: self.job.clone(),
            what: Then::Discard,
        })
    }

    #[napi]
    pub fn view(&self) -> TrackViewJs {
        let v = self.job.view();
        TrackViewJs {
            phase: match v.phase {
                Phase::Idle => "idle",
                Phase::Cuts => "cuts",
                Phase::Tracking => "tracking",
                Phase::Done => "done",
                Phase::Failed => "failed",
            }
            .into(),
            progress: v.progress,
            speed: v.speed,
            paused: v.paused,
            error: v.error,
            version: v.version as f64,
            sections: v
                .sections
                .into_iter()
                .map(|s| TrackSectionJs {
                    id: s.id,
                    start_ms: s.start_ms,
                    end_ms: s.end_ms,
                    status: match s.status {
                        Status::Waiting => "waiting",
                        Status::Tracking => "tracking",
                        Status::Tracked => "tracked",
                        Status::Rest => "rest",
                        Status::Needs => "needs",
                    }
                    .into(),
                    confidence: f64::from(s.confidence),
                    pins: s.pins_ms,
                    doubts: s
                        .doubts
                        .into_iter()
                        .map(|(from, to, why)| DoubtJs {
                            from,
                            to,
                            why: match why {
                                Why::Lost => "lost",
                                Why::Apart => "apart",
                            }
                            .into(),
                        })
                        .collect(),
                    rests: s.rests.into_iter().flatten().collect(),
                    seen: s.seen.into_iter().flatten().collect(),
                    drivers: s
                        .drivers
                        .axes
                        .into_iter()
                        .map(|d| DriverJs {
                            parts: d.parts,
                            strongest: d.strongest,
                        })
                        .collect(),
                    gen: GenJs {
                        depth: match s.drivers.gen.depth {
                            Depth::Exact => "exact",
                            Depth::Fit => "fit",
                            Depth::Movement => "movement",
                        }
                        .into(),
                        pad: f64::from(s.drivers.gen.pad),
                        sense: f64::from(s.drivers.gen.sense),
                        lean: s.drivers.gen.lean,
                        along: f64::from(s.drivers.gen.along),
                        solid: s.drivers.gen.solid,
                        other: s.drivers.gen.other,
                        tip: s.drivers.gen.tip,
                        top: s
                            .drivers
                            .gen
                            .top
                            .map_or(Vec::new(), |t| vec![t.0, f64::from(t.1)]),
                        bottom: s
                            .drivers
                            .gen
                            .bottom
                            .map_or(Vec::new(), |t| vec![t.0, f64::from(t.1)]),
                        even: f64::from(s.drivers.gen.even),
                        detail: f64::from(s.drivers.gen.detail),
                        settle: f64::from(s.drivers.gen.settle),
                        touch: f64::from(s.drivers.gen.touch),
                        reach: f64::from(s.drivers.gen.reach),
                        moving: f64::from(s.drivers.gen.moving),
                        mouth: f64::from(s.drivers.gen.mouth),
                        weights: s
                            .drivers
                            .gen
                            .weights
                            .iter()
                            .map(|w| WeightJs {
                                part: w.0,
                                w: f64::from(w.1),
                            })
                            .collect(),
                    },
                    rev: s.rev,
                    parts: s
                        .parts
                        .into_iter()
                        .map(|p| TrackPartJs {
                            id: p.id,
                            kind: p.kind.name().into(),
                            seen: p.seen.into_iter().flatten().collect(),
                            pins: p.pins_ms,
                            sure: f64::from(p.sure),
                            stage: match p.stage {
                                Stage::Open => "open",
                                Stage::Confirmed => "confirmed",
                                Stage::Check => "check",
                            }
                            .into(),
                            fresh: p.fresh,
                            looks: p.looks,
                            bare: p.bare,
                            covers: p.covers,
                            away: p.away,
                            moments: p.moments,
                            looked: p.looked,
                            steady: f64::from(p.steady),
                            soft: f64::from(p.soft),
                            nots: p.nots,
                        })
                        .collect(),
                    length: f64::from(s.length),
                    flip: s.flip,
                    stale: s.stale,
                    queued: s.queued,
                    scene: s.scene,
                    action: s.action,
                    camera: u32::from(s.camera),
                    label: s.label,
                })
                .collect(),
            cuts: v.cuts_ms,
            scanned: v.scanned,
            fps: v.fps,
            live: v.live,
            live_at: v.live_ms,
        }
    }

    /// Where everything is at `ms`.
    #[napi]
    pub fn layout_at(&self, ms: f64) -> LayoutJs {
        let (parts, background, tracked) = self.job.layout_at(ms);
        let f = f64::from;
        LayoutJs {
            parts: parts
                .into_iter()
                .map(|p| PartJs {
                    id: p.id,
                    kind: p.kind.name().into(),
                    lock: match p.lock {
                        Lock::Fixed => "fixed",
                        Lock::Follow => "follow",
                        Lock::Loose => "loose",
                    }
                    .into(),
                    gone: p.gone,
                    x: f(p.rect[0]),
                    y: f(p.rect[1]),
                    w: f(p.rect[2]),
                    h: f(p.rect[3]),
                    covered: Some(p.covered),
                    no_look: Some(p.no_look),
                    partly: Some(p.partly),
                    hid: Some(u32::from(p.hid)),
                    rot: Some(f(p.rot)),
                    dots: Some(p.dots.all().iter().flatten().map(|v| f(*v)).collect()),
                    outline: Some(p.outline.all().iter().flatten().map(|v| f(*v)).collect()),
                    face: Some(p.face),
                })
                .collect(),
            background: background.map(|b| BoxJs {
                x: f(b[0]),
                y: f(b[1]),
                w: f(b[2]),
                h: f(b[3]),
            }),
            tracked,
            covered: self.job.covered_at(ms),
            dots_seen: self
                .job
                .dots_at(ms)
                .into_iter()
                .flat_map(|d| [d.0, d.1])
                .collect(),
        }
    }

    /// Script points from what's tracked so far. `stroke`: the script to line up with, flat.
    #[napi(ts_return_type = "Promise<BuiltJs>")]
    pub fn build(
        &self,
        strength: f64,
        stroke: Vec<f64>,
        line_up: bool,
        use_audio: bool,
        from: Option<f64>,
        to: Option<f64>,
    ) -> AsyncTask<BuildTask> {
        AsyncTask::new(BuildTask {
            job: self.job.clone(),
            strength: strength as f32,
            stroke: script_of(&stroke),
            line_up,
            use_audio,
            only: from.zip(to).map(|(a, b)| [a, b]),
        })
    }

    #[napi]
    pub fn drain_log(&self) -> Vec<crate::LogLine> {
        std::mem::take(&mut *self.logs.lock().unwrap())
            .into_iter()
            .map(|(level, message)| crate::LogLine { level, message })
            .collect()
    }
}

fn to_lock(s: &str) -> Lock {
    match s {
        "fixed" => Lock::Fixed,
        "loose" => Lock::Loose,
        _ => Lock::Follow,
    }
}

fn to_part(p: PartJs) -> Option<PartBox> {
    let rect = to_boxes(vec![BoxJs {
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
    }])
    .pop()?;
    Some(PartBox {
        id: p.id,
        kind: Kind::from_name(&p.kind),
        lock: to_lock(&p.lock),
        rect,
        gone: p.gone,
        covered: p.covered.unwrap_or(false),
        no_look: p.no_look.unwrap_or(false),
        partly: p.partly.unwrap_or(false),
        hid: p.hid.unwrap_or(0) as u16,
        rot: p.rot.filter(|r| r.is_finite()).unwrap_or(0.0) as f32,
        dots: p
            .dots
            .unwrap_or_default()
            .chunks_exact(2)
            .map(|d| [d[0] as f32, d[1] as f32])
            .collect::<Vec<_>>()
            .into(),
        outline: p
            .outline
            .unwrap_or_default()
            .chunks_exact(2)
            .map(|d| [d[0] as f32, d[1] as f32])
            .collect::<Vec<_>>()
            .into(),
        face: p.face.unwrap_or(false),
    })
}

fn moment(v: &[f64]) -> Option<(f64, f32)> {
    Some((*v.first()?, (*v.get(1)? as f32).clamp(0.0, 100.0)))
}

fn to_boxes(b: Vec<BoxJs>) -> Vec<[f32; 4]> {
    b.into_iter()
        .filter(|b| [b.x, b.y, b.w, b.h].iter().all(|v| v.is_finite()) && b.w > 0.0 && b.h > 0.0)
        .map(|b| [b.x as f32, b.y as f32, b.w as f32, b.h as f32])
        .collect()
}

#[derive(Clone, Copy)]
enum Then {
    Prepare,
    Stop,
    Discard,
}

pub struct StopTask {
    job: Arc<Job>,
    what: Then,
}

impl Task for StopTask {
    type Output = ();
    type JsValue = ();
    fn compute(&mut self) -> Result<()> {
        match self.what {
            Then::Prepare => self.job.prepare().map_err(Error::from_reason)?,
            Then::Stop => self.job.cancel(),
            Then::Discard => self.job.discard(),
        }
        Ok(())
    }
    fn resolve(&mut self, _env: Env, _o: ()) -> Result<()> {
        Ok(())
    }
}

pub struct LookTask {
    job: Arc<Job>,
    ms: f64,
    rect: [f32; 4],
    size: usize,
}

impl Task for LookTask {
    type Output = Option<Vec<u8>>;
    type JsValue = Option<Buffer>;
    fn compute(&mut self) -> Result<Self::Output> {
        Ok(self.job.look(self.ms, self.rect, self.size))
    }
    fn resolve(&mut self, _env: Env, b: Self::Output) -> Result<Self::JsValue> {
        Ok(b.map(Buffer::from))
    }
}

pub struct DotsTask {
    job: Arc<Job>,
    ms: f64,
    rect: [f32; 4],
    n: usize,
}

impl Task for DotsTask {
    type Output = Vec<f64>;
    type JsValue = Vec<f64>;
    fn compute(&mut self) -> Result<Self::Output> {
        let d = self.job.suggest_dots(self.ms, self.rect, self.n);
        Ok(d.into_iter().flatten().map(f64::from).collect())
    }
    fn resolve(&mut self, _env: Env, v: Self::Output) -> Result<Self::JsValue> {
        Ok(v)
    }
}

pub struct BuildTask {
    job: Arc<Job>,
    strength: f32,
    stroke: Option<Script>,
    line_up: bool,
    use_audio: bool,
    only: Option<[f64; 2]>,
}

impl Task for BuildTask {
    type Output = galaxy_core::track::result::Built;
    type JsValue = BuiltJs;
    fn compute(&mut self) -> Result<Self::Output> {
        let (s, k, l, a) = (
            self.strength,
            self.stroke.as_ref(),
            self.line_up,
            self.use_audio,
        );
        Ok(match self.only {
            Some(o) => self.job.build_for(o, s, k, l, a),
            None => self.job.build(s, k, l, a),
        })
    }
    fn resolve(&mut self, _env: Env, b: Self::Output) -> Result<BuiltJs> {
        Ok(BuiltJs {
            axes: TRACK_AXES
                .iter()
                .zip(b.points.iter().zip(b.confidence))
                .map(|(a, (p, c))| TrackedAxisJs {
                    axis: a.name().into(),
                    confidence: f64::from(c),
                    points: flat(p),
                })
                .collect(),
            lag: b.lag.map(lag_js),
        })
    }
}

fn lag_js(l: align::Lag) -> LagJs {
    LagJs {
        ms: l.ms,
        confidence: f64::from(l.confidence),
        flipped: l.flipped,
    }
}

#[napi]
impl MotionEngine {
    /// Tracked axes for the current video (replaces the ones set before).
    #[napi]
    pub fn set_tracked(&self, axes: Vec<TrackedAxisJs>) {
        let list: Vec<AxisScript> = axes
            .iter()
            .filter_map(|a| {
                Some(AxisScript {
                    axis: Axis::from_name(&a.axis)?,
                    path: PathBuf::from("tracked.funscript"),
                    script: script_of(&a.points)?,
                })
            })
            .collect();
        self.engine.with(|s| s.set_tracked(list));
    }

    /// What an axis plays, point for point (at, pos, …), before any preset or smoothing.
    #[napi]
    pub fn raw_points(&self, axis: String) -> Vec<f64> {
        let Some(a) = Axis::from_name(&axis) else {
            return Vec::new();
        };
        self.engine.with(|s| {
            s.raw(a)
                .map(|x| flat(&x.script.actions))
                .unwrap_or_default()
        })
    }

    /// The video's own script for an axis, flat (at, pos, …); empty without one.
    #[napi]
    pub fn script_points(&self, axis: String) -> Vec<f64> {
        let Some(a) = Axis::from_name(&axis) else {
            return Vec::new();
        };
        self.engine.with(|s| {
            s.file_script(a)
                .map(|x| flat(&x.script.actions))
                .unwrap_or_default()
        })
    }

    /// The video's own stroke script, flat (at, pos, …); empty without one.
    #[napi]
    pub fn stroke_points(&self) -> Vec<f64> {
        self.engine.with(|s| {
            s.file_stroke()
                .map(|x| flat(&x.script.actions))
                .unwrap_or_default()
        })
    }
}
