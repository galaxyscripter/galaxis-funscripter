//! What the person set up: sections between markers, the parts to follow, and pins (where the
//! parts are at one moment). Pure data and edits; `job` does the following.

use super::result::{Drivers, Raw, Signals};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Waiting,
    Tracking,
    Tracked,
    Rest,
    /// Nobody to follow here until a box is drawn.
    Needs,
}

/// What a box is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Head,
    Left,
    Right,
    Hips,
    Chest,
    #[default]
    Custom,
    /// Not followed for motion: keeps what's in it out of everything else.
    Ignore,
    Base,
    Tip,
    /// His: help the base, and drive nothing.
    Belly,
    Legs,
}

impl Kind {
    /// Moves an axis (the rest only help).
    pub fn drives(self) -> bool {
        !matches!(
            self,
            Kind::Ignore | Kind::Base | Kind::Tip | Kind::Belly | Kind::Legs
        )
    }

    /// What is in front of what: hands before the head, the head before everything else.
    pub fn front(self) -> u8 {
        match self {
            Kind::Left | Kind::Right => 3,
            Kind::Head => 2,
            _ => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Head => "head",
            Kind::Left => "left",
            Kind::Right => "right",
            Kind::Hips => "hips",
            Kind::Chest => "chest",
            Kind::Custom => "custom",
            Kind::Ignore => "ignore",
            Kind::Base => "base",
            Kind::Tip => "tip",
            Kind::Belly => "belly",
            Kind::Legs => "legs",
        }
    }

    pub fn from_name(s: &str) -> Kind {
        match s {
            "head" => Kind::Head,
            "left" => Kind::Left,
            "right" => Kind::Right,
            "hips" => Kind::Hips,
            "chest" => Kind::Chest,
            "ignore" => Kind::Ignore,
            "base" => Kind::Base,
            "tip" => Kind::Tip,
            "belly" => Kind::Belly,
            "legs" => Kind::Legs,
            _ => Kind::Custom,
        }
    }
}

/// How tightly a box keeps to where it was put.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lock {
    /// Never moves.
    Fixed,
    /// Goes with what's in it, but stays around its pins.
    #[default]
    Follow,
    /// Goes wherever it goes.
    Loose,
}

/// Number of the base point's box, and the tip's.
pub const BASE: u32 = 1001;
pub const TIP: u32 = 1002;

/// One box at one moment, in picture coordinates 0–1.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PartBox {
    pub id: u32,
    pub kind: Kind,
    #[serde(default)]
    pub lock: Lock,
    pub rect: [f32; 4],
    /// Not in the picture: from here until it is pinned again.
    #[serde(default)]
    pub gone: bool,
    /// Something is in front of it at this very moment.
    #[serde(default)]
    pub covered: bool,
    /// Something is in front of some of it at this very moment.
    #[serde(default)]
    pub partly: bool,
    /// Dots that can't be seen at this very moment, as bits.
    #[serde(default)]
    pub hid: u16,
    /// How it looks here was deleted by hand.
    #[serde(default)]
    pub no_look: bool,
    /// How far it is tilted there, radians, clockwise on screen.
    #[serde(default)]
    pub rot: f32,
    #[serde(default)]
    pub dots: Dots,
    /// Its outline, like dots; fewer than three = the box.
    #[serde(default)]
    pub outline: Dots,
    /// Its first five dots are eyes, nose and the corners of the mouth.
    #[serde(default)]
    pub face: bool,
}

/// Dots on a part, 0–1 within its box (before tilting).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<[f32; 2]>", into = "Vec<[f32; 2]>")]
pub struct Dots {
    pub n: u8,
    pub at: [[f32; 2]; DOTS],
}

/// A part has at most this many dots.
pub const DOTS: usize = 16;

/// Whether a spot is within an outline (fewer than three points: anywhere).
pub fn inside(outline: &[(f32, f32)], p: (f32, f32)) -> bool {
    let n = outline.len();
    n < 3
        || (0..n).fold(false, |v, i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let cross =
                (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0;
            v != cross
        })
}

impl Dots {
    pub fn all(&self) -> &[[f32; 2]] {
        &self.at[..usize::from(self.n).min(DOTS)]
    }
}

impl From<Vec<[f32; 2]>> for Dots {
    fn from(v: Vec<[f32; 2]>) -> Dots {
        let mut d = Dots::default();
        for p in v.into_iter().take(DOTS) {
            d.at[usize::from(d.n)] = p.map(|x| {
                if x.is_finite() {
                    x.clamp(0.0, 1.0)
                } else {
                    0.5
                }
            });
            d.n += 1;
        }
        d
    }
}

impl From<Dots> for Vec<[f32; 2]> {
    fn from(d: Dots) -> Vec<[f32; 2]> {
        d.all().to_vec()
    }
}

/// A part as it looks at one moment: to be remembered, or never to be mistaken for it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LookAt {
    pub part: u32,
    pub frame: usize,
    pub rect: [f32; 4],
    #[serde(default)]
    pub rot: f32,
    #[serde(default)]
    pub dots: Dots,
    /// Not it: what is there while it is covered.
    #[serde(default)]
    pub covered: bool,
}

/// A moment worth placing the parts at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub frame: usize,
    /// The parts it is for; none = all.
    #[serde(default)]
    pub parts: Vec<u32>,
    pub guess: Vec<PartBox>,
}

/// Where a step of the work stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Open,
    Confirmed,
    /// Something it depends on changed since it was confirmed.
    Check,
}

/// Where everything is at one moment; tracking passes through every pin exactly.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub frame: usize,
    pub parts: Vec<PartBox>,
    #[serde(default)]
    pub background: Option<[f32; 4]>,
}

impl Pin {
    /// Plain boxes (A, B, …).
    pub fn boxes(b: &[[f32; 4]], background: Option<[f32; 4]>) -> Pin {
        Pin {
            frame: 0,
            parts: b
                .iter()
                .enumerate()
                .map(|(i, r)| PartBox {
                    id: i as u32 + 1,
                    kind: Kind::Custom,
                    lock: Lock::Follow,
                    rect: *r,
                    gone: false,
                    ..PartBox::default()
                })
                .collect(),
            background,
        }
    }

    pub fn has_driver(&self) -> bool {
        self.parts.iter().any(|p| p.kind.drives() && !p.gone)
    }
}

/// Why a stretch is in doubt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// It looks unlike its pins, and there is no clear beat.
    Lost,
    /// Followed from both sides, it ends up in two places.
    Apart,
}

/// Frames from `a` to `b` the boxes may be wrong in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "Vec<usize>", into = "Vec<usize>")]
pub struct Doubt {
    pub a: usize,
    pub b: usize,
    pub why: Why,
}

impl From<Vec<usize>> for Doubt {
    fn from(v: Vec<usize>) -> Doubt {
        let at = |i: usize| v.get(i).copied().unwrap_or(0);
        Doubt {
            a: at(0),
            b: at(1),
            why: if at(2) == 1 { Why::Apart } else { Why::Lost },
        }
    }
}

impl From<Doubt> for Vec<usize> {
    fn from(d: Doubt) -> Vec<usize> {
        vec![d.a, d.b, usize::from(d.why == Why::Apart)]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    #[serde(default)]
    pub id: u32,
    pub first: usize,
    pub end: usize,
    pub status: Status,
    pub confidence: f32,
    pub raw: Option<Arc<Raw>>,
    /// Turned over by hand.
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub pins: Vec<Pin>,
    #[serde(default)]
    pub drivers: Drivers,
    /// The part of the picture that shows the camera's movement; none = everything else.
    #[serde(default)]
    pub background: Option<[f32; 4]>,
    /// Frame ranges where the boxes no longer look like any pin, or the pins disagree.
    #[serde(default)]
    pub doubts: Vec<Doubt>,
    /// Frame ranges the device rests in.
    #[serde(default)]
    pub rests: Vec<[usize; 2]>,
    /// Pins or markers changed after it was tracked.
    #[serde(default)]
    pub stale: bool,
    /// Where each part stands: only the confirmed ones and those to be checked.
    #[serde(default)]
    pub stages: Option<Vec<(u32, Stage)>>,
    /// Points placed since their part was last followed there.
    #[serde(default)]
    pub fresh: Vec<(u32, usize)>,
    /// Goes up when what was followed changes: what was made from it is then out of date.
    #[serde(default)]
    pub rev: u32,
    /// Looks to remember, and never to take for the part.
    #[serde(default)]
    pub album: Vec<LookAt>,
    #[serde(default)]
    pub nots: Vec<LookAt>,
    /// Distance from base to tip when it isn't foreshortened, in picture widths; 0 = the longest
    /// it was pinned at.
    #[serde(default)]
    pub length: f32,
    /// Where it is worth placing the parts by hand, and where they seem to be then.
    #[serde(default)]
    pub moments: Vec<Moment>,
    /// The parts it was looked through for.
    #[serde(default)]
    pub looked: Vec<u32>,
    /// How steady each part's box is, 0–1; `steady::USUAL` unless said.
    #[serde(default)]
    pub steady: Vec<(u32, f32)>,
    /// How much each part's motion is smoothed on top, 0–1; none unless said.
    #[serde(default)]
    pub soft: Vec<(u32, f32)>,
    /// The scene it belongs to: neighbours with the same number are one, with one action. 0 = its
    /// own (kept before there were scenes).
    #[serde(default)]
    pub scene: u32,
    /// What is done in the scene.
    #[serde(default)]
    pub action: String,
    /// Which camera view it is: 0 = A, 1 = B, … The same one can come back anywhere in the video.
    #[serde(default)]
    pub camera: u8,
    /// What can be seen in that view.
    #[serde(default)]
    pub label: String,
    #[serde(skip)]
    pub signals: Option<Signals>,
}

/// So many looks of a part are taken over from the other sections.
pub const SHARED: usize = 24;

impl Section {
    /// The scene it belongs to.
    pub fn group(&self) -> u32 {
        if self.scene == 0 {
            self.id
        } else {
            self.scene
        }
    }

    pub fn stage(&self, part: u32) -> Stage {
        self.stages
            .iter()
            .flatten()
            .find(|s| s.0 == part)
            .map_or(Stage::Open, |s| s.1)
    }

    pub fn set_stage(&mut self, part: u32, to: Stage) {
        let all = self.stages.get_or_insert_with(Vec::new);
        all.retain(|s| s.0 != part);
        if to != Stage::Open {
            all.push((part, to));
        }
    }

    /// These parts were followed anew between two frames: they are open again, and the confirmed
    /// ones behind them are to be checked.
    pub fn touched(&mut self, parts: &[(u32, Kind)], a: usize, b: usize) {
        self.rev += 1;
        self.fresh
            .retain(|(id, f)| !(parts.iter().any(|p| p.0 == *id) && *f >= a && *f <= b));
        let front = parts.iter().map(|p| p.1.front()).max().unwrap_or(0);
        let behind: Vec<u32> = self
            .raw
            .iter()
            .flat_map(|r| &r.bodies)
            .filter(|x| x.kind.front() < front && parts.iter().all(|p| p.0 != x.id))
            .map(|x| x.id)
            .collect();
        for id in behind {
            if self.stage(id) == Stage::Confirmed {
                self.set_stage(id, Stage::Check);
            }
        }
        for p in parts {
            self.set_stage(p.0, Stage::Open);
        }
    }

    pub fn new(id: u32, first: usize, end: usize) -> Section {
        Section {
            id,
            first,
            end,
            status: Status::Waiting,
            confidence: 0.0,
            raw: None,
            flip: false,
            pins: Vec::new(),
            drivers: Drivers::default(),
            background: None,
            doubts: Vec::new(),
            rests: Vec::new(),
            stale: false,
            stages: Some(Vec::new()),
            fresh: Vec::new(),
            rev: 0,
            album: Vec::new(),
            nots: Vec::new(),
            moments: Vec::new(),
            looked: Vec::new(),
            steady: Vec::new(),
            soft: Vec::new(),
            length: 0.0,
            scene: 0,
            action: String::new(),
            camera: 0,
            label: String::new(),
            signals: None,
        }
    }
}

/// What is kept on disk per video.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Saved {
    pub version: u32,
    pub fps: f64,
    pub w: usize,
    pub h: usize,
    pub duration_ms: f64,
    pub sections: Vec<Section>,
    #[serde(default)]
    pub onsets: Vec<f32>,
    /// Frames where the picture changes: suggested markers.
    #[serde(default)]
    pub cuts: Vec<usize>,
    /// Cuts were looked for over the whole video.
    #[serde(default)]
    pub scanned: bool,
    /// Something was tracked.
    pub complete: bool,
    #[serde(default)]
    pub next_id: u32,
    /// Letters of views count for the whole video. Kept from before: each scene had its own.
    #[serde(default)]
    pub across: bool,
    #[serde(skip)]
    pub calm: Calm,
}

/// What steadier boxes come to, per section, for as long as nothing it comes from changes.
#[derive(Debug, Clone, Default)]
pub struct Calm(Arc<std::sync::Mutex<BTreeMap<u32, (u64, Arc<Raw>)>>>);

/// The pin at a frame, or else the nearest one right next to it.
fn nearest(pins: &[Pin], frame: usize) -> Option<usize> {
    (0..pins.len())
        .filter(|i| pins[*i].frame.abs_diff(frame) <= 2)
        .min_by_key(|i| pins[*i].frame.abs_diff(frame))
}

impl Saved {
    /// A section as it was followed, with its boxes made steadier.
    pub fn calm(&self, k: usize) -> Option<Arc<Raw>> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let x = &self.sections[k];
        let raw = x.raw.as_ref()?;
        let mut h = DefaultHasher::new();
        (Arc::as_ptr(raw) as usize, raw.len(), raw.first).hash(&mut h);
        let mut pins = Vec::new();
        for p in &x.pins {
            for b in p.parts.iter().filter(|b| !b.gone) {
                (b.id, p.frame).hash(&mut h);
                b.rect.map(f32::to_bits).hash(&mut h);
                // Not tracked again yet: the box isn't there, so it can't be drawn to it.
                if !x.fresh.contains(&(b.id, p.frame)) {
                    pins.push((b.id, p.frame));
                }
            }
        }
        for (id, k) in x.steady.iter().chain(&x.soft) {
            (id, k.to_bits()).hash(&mut h);
        }
        x.steady.len().hash(&mut h);
        x.fresh.hash(&mut h);
        let key = h.finish();
        let mut all = self.calm.0.lock().unwrap();
        if let Some((was, r)) = all.get(&x.id) {
            if *was == key {
                return Some(r.clone());
            }
        }
        let k: BTreeMap<u32, f32> = x.steady.iter().copied().collect();
        let soft: BTreeMap<u32, f32> = x.soft.iter().copied().collect();
        let r = Arc::new(super::steady::steady(
            raw,
            &pins,
            &k,
            &soft,
            self.fps.max(1.0) as f32,
        ));
        all.insert(x.id, (key, r.clone()));
        Some(r)
    }
}

/// Sections are at least this long.
const SHORTEST: usize = 10;

fn short(s: &str) -> String {
    s.trim().chars().take(40).collect()
}

impl Saved {
    pub fn index(&self, id: u32) -> Option<usize> {
        self.sections.iter().position(|s| s.id == id)
    }

    pub fn at(&self, frame: usize) -> Option<usize> {
        self.sections
            .iter()
            .position(|s| frame >= s.first && frame < s.end)
            .or(match self.sections.last() {
                Some(l) if frame >= l.end => Some(self.sections.len() - 1),
                _ => None,
            })
    }

    pub fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// Confirms a part of a section, or opens it again.
    pub fn confirm(&mut self, id: u32, part: u32, on: bool) {
        if let Some(s) = self.editable(id) {
            s.set_stage(part, if on { Stage::Confirmed } else { Stage::Open });
        }
    }

    /// Adds a look of a part, to remember (or to tell apart from it).
    pub fn remember(&mut self, l: LookAt, not: bool) {
        let Some(k) = self.at(l.frame) else { return };
        let s = &mut self.sections[k];
        let list = if not { &mut s.nots } else { &mut s.album };
        list.retain(|x| !(x.part == l.part && x.frame.abs_diff(l.frame) <= 2));
        list.push(l);
        // Twelve a part: the oldest goes.
        while list.iter().filter(|x| x.part == l.part).count() > 12 {
            if let Some(i) = list.iter().position(|x| x.part == l.part) {
                list.remove(i);
            }
        }
    }

    pub fn forget(&mut self, part: u32, frame: usize, not: bool) {
        let Some(k) = self.at(frame) else { return };
        let s = &mut self.sections[k];
        let list = if not { &mut s.nots } else { &mut s.album };
        let had = list.len();
        list.retain(|x| !(x.part == part && x.frame.abs_diff(frame) <= 2));
        // Otherwise it is the look of a point: the point stays.
        if list.len() == had && !not {
            for p in s.pins.iter_mut().filter(|p| p.frame.abs_diff(frame) <= 2) {
                for b in p.parts.iter_mut().filter(|b| b.id == part) {
                    b.no_look = true;
                }
            }
        }
    }

    /// Puts a marker at `frame`: the section there becomes two, each keeping its part of the
    /// pins and of what was tracked. Returns the second one's id.
    pub fn split(&mut self, frame: usize) -> Option<u32> {
        let k = self.at(frame)?;
        let s = &self.sections[k];
        if frame < s.first + SHORTEST || frame + SHORTEST > s.end || s.status == Status::Tracking {
            return None;
        }
        let id = self.new_id();
        // Both stay in the scene they are in.
        self.sections[k].scene = self.sections[k].group();
        let mut b = self.sections[k].clone();
        let a = &mut self.sections[k];
        b.id = id;
        b.first = frame;
        a.end = frame;
        b.pins.retain(|p| p.frame >= frame);
        a.pins.retain(|p| p.frame < frame);
        if let Some(r) = a.raw.take() {
            b.raw = r.slice(frame, usize::MAX).map(Arc::new);
            a.raw = r.slice(0, frame).map(Arc::new);
        }
        for s in [&mut *a, &mut b] {
            trim(s);
        }
        self.sections.insert(k + 1, b);
        Some(id)
    }

    /// The sections of the scene `id` is in.
    fn scene_of(&self, id: u32) -> Vec<usize> {
        let Some(k) = self.index(id) else {
            return Vec::new();
        };
        let g = self.sections[k].group();
        let same = |i: &usize| self.sections[*i].group() == g;
        let mut out: Vec<usize> = (0..=k).rev().take_while(same).collect();
        out.reverse();
        out.extend((k + 1..self.sections.len()).take_while(same));
        out
    }

    /// Looks given in the other sections with the same camera view, anywhere in the video, as if they had been given in this
    /// one. Only of heads and hands: for base and tip more looks didn't help. At most `SHARED` of a part, from the
    /// sections nearest first.
    pub fn shared(&self, k: usize) -> Vec<LookAt> {
        let me = &self.sections[k];
        let kinds = |x: &Section| {
            let mut v: Vec<(u32, Kind)> = Vec::new();
            for b in x.pins.iter().flat_map(|p| &p.parts) {
                if !v.iter().any(|q| q.0 == b.id) {
                    v.push((b.id, b.kind));
                }
            }
            v
        };
        let mine = kinds(me);
        // The same part there has the same kind, and the same place among those of that kind.
        let here = |of: &[(u32, Kind)], id: u32| {
            let kind = of.iter().find(|q| q.0 == id)?.1;
            if !matches!(kind, Kind::Head | Kind::Left | Kind::Right) {
                return None;
            }
            let at = of.iter().filter(|q| q.1 == kind).position(|q| q.0 == id)?;
            Some(mine.iter().filter(|q| q.1 == kind).nth(at)?.0)
        };
        let mut near: Vec<usize> = (0..self.sections.len())
            .filter(|i| *i != k && self.sections[*i].camera == me.camera)
            .collect();
        near.sort_by_key(|i| i.abs_diff(k));
        let mut out: Vec<LookAt> = Vec::new();
        for x in near.iter().map(|i| &self.sections[*i]) {
            let theirs = kinds(x);
            let points = x.pins.iter().flat_map(|p| {
                p.parts
                    .iter()
                    .filter(|b| !b.gone && !b.no_look && !b.partly && !b.covered)
                    .filter(|b| !x.fresh.contains(&(b.id, p.frame)))
                    .map(|b| LookAt {
                        part: b.id,
                        frame: p.frame,
                        rect: b.rect,
                        rot: b.rot,
                        dots: b.dots,
                        covered: false,
                    })
            });
            let asked = x.album.iter().filter(|l| !l.covered).cloned();
            for mut l in points.chain(asked) {
                let Some(part) = here(&theirs, l.part) else {
                    continue;
                };
                l.part = part;
                if out.iter().filter(|q| q.part == part).count() < SHARED {
                    out.push(l);
                }
            }
        }
        out
    }

    /// What is done in the scene section `id` is in.
    pub fn set_action(&mut self, id: u32, action: &str) {
        for i in self.scene_of(id) {
            self.sections[i].action = short(action);
        }
    }

    /// The first letter no section has; none when all 26 are taken.
    fn free_camera(&self) -> Option<u8> {
        (0..26).find(|c| self.sections.iter().all(|x| x.camera != *c))
    }

    /// Letters used to count for one scene only. Every scene gets its own, so looks that were never shared aren't now.
    pub fn apart(&mut self) {
        if self.across {
            return;
        }
        self.across = true;
        let mut seen: Vec<(u32, u8)> = Vec::new();
        for x in &mut self.sections {
            let key = (x.group(), x.camera);
            let at = seen.iter().position(|q| *q == key).unwrap_or_else(|| {
                seen.push(key);
                seen.len() - 1
            });
            x.camera = u8::try_from(at).unwrap_or(u8::MAX);
        }
    }

    /// Which view section `id` is; it is called what that view is called elsewhere.
    pub fn set_camera(&mut self, id: u32, camera: u8) {
        let Some(k) = self.index(id) else { return };
        let camera = camera.min(25);
        let label = (0..self.sections.len())
            .filter(|i| *i != k && self.sections[*i].camera == camera)
            .map(|i| self.sections[i].label.clone())
            .next();
        let x = &mut self.sections[k];
        if x.camera != camera {
            x.camera = camera;
            x.label = label.unwrap_or_default();
        }
    }

    /// What can be seen in the view section `id` is, everywhere it comes back.
    pub fn name_camera(&mut self, id: u32, label: &str) {
        let Some(c) = self.index(id).map(|k| self.sections[k].camera) else {
            return;
        };
        for x in self.sections.iter_mut().filter(|x| x.camera == c) {
            x.label = short(label);
        }
    }

    /// A new scene begins at section `id` and takes what follows in the old one along. Its views get letters of their
    /// own as long as there are any: sharing is for the person to say.
    pub fn new_scene(&mut self, id: u32) -> bool {
        let Some(k) = self.index(id) else {
            return false;
        };
        let all = self.scene_of(id);
        if all.first() == Some(&k) {
            return false;
        }
        let moved: Vec<usize> = all.into_iter().filter(|i| *i >= k).collect();
        let mut done: Vec<(u8, u8)> = Vec::new();
        for i in moved {
            let was = self.sections[i].camera;
            let to = match done.iter().find(|q| q.0 == was) {
                Some(q) => q.1,
                None => {
                    let to = self.free_camera().unwrap_or(was);
                    done.push((was, to));
                    to
                }
            };
            let x = &mut self.sections[i];
            x.scene = id;
            x.action.clear();
            if x.camera != to {
                x.camera = to;
                x.label.clear();
            }
        }
        true
    }

    /// The scene section `id` is in becomes part of the one before.
    pub fn join_scene(&mut self, id: u32) -> bool {
        let all = self.scene_of(id);
        let Some(k) = all.first().copied().filter(|k| *k > 0) else {
            return false;
        };
        let g = self.sections[k - 1].group();
        let action = self.sections[k - 1].action.clone();
        self.sections[k - 1].scene = g;
        for i in all {
            self.sections[i].scene = g;
            self.sections[i].action.clone_from(&action);
        }
        true
    }

    /// Takes away the marker in front of section `id`: it joins the one before.
    pub fn merge(&mut self, id: u32) -> bool {
        let Some(k) = self.index(id).filter(|k| *k > 0) else {
            return false;
        };
        if [k - 1, k]
            .iter()
            .any(|i| self.sections[*i].status == Status::Tracking)
        {
            return false;
        }
        let b = self.sections.remove(k);
        let a = &mut self.sections[k - 1];
        a.end = b.end;
        a.pins.extend(b.pins);
        a.doubts.extend(b.doubts);
        a.rests.extend(b.rests);
        a.album.extend(b.album);
        a.nots.extend(b.nots);
        a.rev = a.rev.max(b.rev) + 1;
        a.length = a.length.max(b.length);
        a.fresh.extend(b.fresh);
        for (id, st) in b.stages.iter().flatten() {
            let both =
                a.stage(*id) == *st || !a.pins.iter().any(|p| p.parts.iter().any(|x| x.id == *id));
            a.set_stage(*id, if both { *st } else { Stage::Check });
        }
        let conf = a.confidence.min(b.confidence);
        a.confidence = match (&a.raw, &b.raw) {
            (Some(_), Some(_)) => conf,
            (None, Some(_)) => b.confidence,
            _ => a.confidence,
        };
        if a.raw.is_none() {
            a.flip = b.flip;
        }
        a.stale |= b.stale;
        a.raw = united(a.raw.take(), b.raw);
        a.signals = None;
        a.status = match (a.raw.is_some(), a.status == b.status) {
            (true, _) => Status::Tracked,
            (_, true) => a.status,
            _ => Status::Waiting,
        };
        trim(a);
        true
    }

    /// Moves the marker in front of section `id` to `frame`.
    pub fn move_marker(&mut self, id: u32, frame: usize) -> bool {
        let Some(k) = self.index(id).filter(|k| *k > 0) else {
            return false;
        };
        if [k - 1, k]
            .iter()
            .any(|i| self.sections[*i].status == Status::Tracking)
        {
            return false;
        }
        let lo = self.sections[k - 1].first + SHORTEST;
        let hi = self.sections[k].end.saturating_sub(SHORTEST);
        if lo > hi {
            return false;
        }
        let frame = frame.clamp(lo, hi);
        let (left, right) = self.sections.split_at_mut(k);
        let (a, b) = (&mut left[k - 1], &mut right[0]);
        let old = b.first;
        if frame == old {
            return true;
        }
        a.end = frame;
        b.first = frame;
        let (from, to) = if frame > old { (b, a) } else { (a, b) };
        let inside = |f: usize| f >= old.min(frame) && f < old.max(frame);
        let (gone, kept): (Vec<Pin>, Vec<Pin>) = std::mem::take(&mut from.pins)
            .into_iter()
            .partition(|p| inside(p.frame));
        from.pins = kept;
        to.pins.extend(gone);
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut from.fresh)
            .into_iter()
            .partition(|p| inside(p.1));
        from.fresh = kept;
        to.fresh.extend(gone);
        for (id, st) in from.stages.clone().into_iter().flatten() {
            if to.stage(id) == Stage::Open && st != Stage::Open {
                to.set_stage(id, Stage::Check);
            }
        }
        if let Some(r) = from.raw.take() {
            let moved = r.slice(old.min(frame), old.max(frame));
            from.raw = r.slice(from.first, from.end).map(Arc::new);
            to.raw = united(to.raw.take(), moved.map(Arc::new));
            to.rev += 1;
            from.rev += 1;
            (to.signals, from.signals) = (None, None);
            if to.raw.is_some() && to.status == Status::Waiting {
                to.status = Status::Tracked;
            }
        }
        trim(from);
        trim(to);
        true
    }

    /// Sections split at every cut that isn't next to a marker already.
    pub fn split_at_cuts(&mut self) {
        for f in self.cuts.clone() {
            self.split(f);
        }
    }

    /// Pins parts at a frame. What else is pinned there stays, and other parts are left to
    /// tracking. The first pin of a section that was tracked by itself takes everything along.
    pub fn put_pin(&mut self, pin: Pin) -> Option<u32> {
        let k = self.at(pin.frame)?;
        if self.sections[k].status == Status::Tracking {
            return None;
        }
        let (w, h) = (self.w.max(1) as f32, self.h.max(1) as f32);
        let s = &mut self.sections[k];
        let frame = pin.frame.clamp(s.first, s.end - 1);
        let mut parts = pin.parts;
        if let (true, Some(r)) = (s.pins.is_empty(), &s.raw) {
            for b in &r.bodies {
                let at = frame.checked_sub(r.first).and_then(|i| b.rect.get(i));
                if let Some(q) = at.filter(|q| q[2] > 0.0) {
                    if parts.iter().all(|p| p.id != b.id) {
                        parts.push(PartBox {
                            id: b.id,
                            kind: b.kind,
                            lock: Lock::Follow,
                            rect: [q[0] / w, q[1] / h, q[2] / w, q[3] / h],
                            gone: false,
                            ..PartBox::default()
                        });
                    }
                }
            }
        }
        let ids: Vec<u32> = parts.iter().map(|p| p.id).collect();
        s.fresh.retain(|f| !(ids.contains(&f.0) && f.1 == frame));
        s.fresh.extend(ids.iter().map(|id| (*id, frame)));
        // Exactly at this frame: the one next to it is another point, and stays as it is.
        match s.pins.iter_mut().find(|p| p.frame == frame) {
            Some(p) => {
                p.parts.retain(|a| parts.iter().all(|b| a.id != b.id));
                p.parts.extend(parts);
                p.parts.sort_by_key(|p| p.id);
            }
            None => {
                parts.sort_by_key(|p| p.id);
                s.pins.push(Pin {
                    frame,
                    parts,
                    background: None,
                });
            }
        }
        if pin.background.is_some() {
            s.background = pin.background;
        }
        s.pins.sort_by_key(|p| p.frame);
        s.stale |= s.raw.is_some();
        Some(s.id)
    }

    /// Everything known about a section's parts: from its pins, else from what was tracked.
    pub fn parts_of(&self, k: usize) -> Vec<PartBox> {
        let s = &self.sections[k];
        let mut out: Vec<PartBox> = Vec::new();
        for p in s.pins.iter().flat_map(|p| &p.parts) {
            if out.iter().all(|o| o.id != p.id) {
                out.push(*p);
            }
        }
        out
    }

    /// Where the next pin of any of these parts is after `frame` (none = the section's end).
    pub fn next_pin(&self, k: usize, frame: usize, parts: &[u32]) -> Option<usize> {
        self.sections[k]
            .pins
            .iter()
            .filter(|p| p.frame > frame + 2)
            .find(|p| p.parts.iter().any(|b| parts.contains(&b.id)))
            .map(|p| p.frame)
    }

    /// Moves a pin in time, inside its section.
    pub fn move_pin(&mut self, from: usize, to: usize) -> bool {
        let Some(k) = self.at(from) else { return false };
        let s = &mut self.sections[k];
        if s.status == Status::Tracking {
            return false;
        }
        let to = to.clamp(s.first, s.end - 1);
        let Some(i) = nearest(&s.pins, from) else {
            return false;
        };
        let mut p = s.pins.remove(i);
        p.frame = to;
        s.pins.retain(|q| q.frame != to);
        s.pins.push(p);
        s.pins.sort_by_key(|p| p.frame);
        s.stale |= s.raw.is_some();
        true
    }

    /// The device rests, or doesn't any more, between two frames.
    pub fn set_rests(&mut self, a: usize, b: usize, on: bool) {
        for s in &mut self.sections {
            let (a, b) = (a.max(s.first), b.min(s.end));
            if a >= b {
                continue;
            }
            let mut out: Vec<[usize; 2]> = Vec::new();
            for r in &s.rests {
                for q in [[r[0], r[1].min(a)], [r[0].max(b), r[1]]] {
                    if q[0] < q[1] {
                        out.push(q);
                    }
                }
            }
            if on {
                out.push([a, b]);
                s.doubts.retain(|d| d.b <= a || d.a >= b);
            }
            out.sort_unstable();
            s.rests = out;
        }
    }

    /// Changes what a part is, or how tightly it holds, in the whole section.
    pub fn set_part(&mut self, id: u32, part: u32, kind: Kind, lock: Lock) {
        let Some(s) = self.editable(id) else { return };
        for p in s.pins.iter_mut().flat_map(|p| &mut p.parts) {
            if p.id == part {
                (p.kind, p.lock) = (kind, lock);
            }
        }
        for b in s.raw.iter_mut().flat_map(|r| &mut Arc::make_mut(r).bodies) {
            if b.id == part {
                // Something ignored was never measured, and the other way round.
                s.stale |= b.kind.drives() != kind.drives();
                b.kind = kind;
            }
        }
        s.signals = None;
    }

    /// Takes a part out of the whole section.
    pub fn remove_part(&mut self, id: u32, part: u32) {
        let Some(s) = self.editable(id) else { return };
        for p in &mut s.pins {
            p.parts.retain(|p| p.id != part);
        }
        s.pins.retain(|p| !p.parts.is_empty());
        if let Some(r) = s.raw.as_mut().map(Arc::make_mut) {
            r.bodies.retain(|b| b.id != part);
            if !r.bodies.iter().any(|b| b.kind.drives()) {
                s.raw = None;
            }
        }
        for d in &mut s.drivers.axes {
            d.parts.retain(|p| *p != part);
        }
        trim(s);
    }

    /// Says that a part leaves the picture at `frame`, comes in there, or is there throughout.
    pub fn set_presence(&mut self, id: u32, part: PartBox, frame: usize, what: Presence) {
        let Some(s) = self.editable(id) else { return };
        let frame = frame.clamp(s.first, s.end - 1);
        let put = |s: &mut Section, frame: usize, gone: bool| {
            let p = PartBox { gone, ..part };
            match s.pins.iter_mut().find(|p| p.frame == frame) {
                Some(x) => {
                    x.parts.retain(|q| q.id != part.id);
                    x.parts.push(p);
                }
                None => s.pins.push(Pin {
                    frame,
                    parts: vec![p],
                    background: None,
                }),
            }
        };
        match what {
            Presence::Leaves => {
                // Where it was placed stays: it leaves a moment after.
                let placed = s.pins.iter().find(|p| {
                    p.frame.abs_diff(frame) <= 2
                        && p.parts.iter().any(|q| q.id == part.id && !q.gone)
                });
                match placed.map(|p| p.frame + 3) {
                    Some(f) => put(s, f.min(s.end - 1), true),
                    None => put(s, frame, true),
                }
            }
            Presence::Comes => {
                if frame > s.first + 3 {
                    put(s, frame - 3, true);
                }
                put(s, frame, false);
            }
            Presence::Throughout => {
                let placed = s
                    .pins
                    .iter()
                    .any(|p| p.parts.iter().any(|q| q.id == part.id && !q.gone));
                if !placed {
                    put(s, frame, false);
                }
                for p in &mut s.pins {
                    p.parts.retain(|q| !(q.id == part.id && q.gone));
                }
                s.pins.retain(|p| !p.parts.is_empty());
            }
        }
        s.pins.sort_by_key(|p| p.frame);
        s.stale |= s.raw.is_some();
    }

    pub fn set_background(&mut self, id: u32, b: Option<[f32; 4]>) {
        if let Some(s) = self.editable(id) {
            s.background = b;
            for p in &mut s.pins {
                p.background = None;
            }
            s.stale |= s.raw.is_some();
        }
    }

    fn editable(&mut self, id: u32) -> Option<&mut Section> {
        let k = self.index(id)?;
        Some(&mut self.sections[k]).filter(|s| s.status != Status::Tracking)
    }

    pub fn remove_pin(&mut self, frame: usize) {
        let Some(k) = self.at(frame) else { return };
        let s = &mut self.sections[k];
        if s.status == Status::Tracking {
            return;
        }
        let n = s.pins.len();
        // Only that one: another may be right next to it.
        let Some(i) = nearest(&s.pins, frame) else {
            return;
        };
        let frame = s.pins[i].frame;
        let ids: Vec<u32> = s.pins.remove(i).parts.iter().map(|b| b.id).collect();
        s.fresh.retain(|f| f.1 != frame);
        // What was tracked through it is to be done again.
        s.fresh.extend(ids.into_iter().map(|id| (id, frame)));
        s.stale |= s.raw.is_some() && s.pins.len() != n;
    }

    /// Where every part of the section is at `frame`: as tracked, else between its pins. Parts
    /// added since it was tracked are there too. `gone` = not in the picture.
    /// Which way the line from base to tip points, 0 = up. From so near its end that it can't be
    /// told (it points at the camera): as it last was.
    fn lean_at(&self, k: usize, frame: usize, at: &[PartBox]) -> Option<f32> {
        let (w, h) = (self.w.max(1) as f32, self.h.max(1) as f32);
        let get = |kind: Kind| at.iter().find(|p| p.kind == kind && !p.gone);
        let (b, t) = (get(Kind::Base)?, get(Kind::Tip)?);
        let mid = |r: &[f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (p, q) = (mid(&b.rect), mid(&t.rect));
        let least = 0.5 * (t.rect[2] * w).min(t.rect[3] * h);
        let angle = |x: f32, y: f32| (x.hypot(y) >= least).then(|| x.atan2(-y));
        if let Some(a) = angle((q.0 - p.0) * w, (q.1 - p.1) * h) {
            return Some(a);
        }
        let raw = self.sections[k].raw.as_ref()?;
        let body = |id: u32| raw.bodies.iter().find(|b| b.id == id);
        let (b, t) = (body(b.id)?, body(t.id)?);
        let i = frame.checked_sub(raw.first)?;
        (i.saturating_sub(150)..i).rev().find_map(|i| {
            let (b, t) = (b.rect.get(i)?, t.rect.get(i)?);
            if b[2] <= 0.0 || t[2] <= 0.0 {
                return None;
            }
            let (p, q) = (mid(b), mid(t));
            angle(q.0 - p.0, q.1 - p.1)
        })
    }

    /// Pins as they are followed from: base and tip along their line.
    pub fn straight(&self, pins: &mut [Pin]) {
        for p in pins {
            let all = self.layout_at(p.frame).0;
            for b in p
                .parts
                .iter_mut()
                .filter(|b| matches!(b.kind, Kind::Base | Kind::Tip))
            {
                if let Some(x) = all.iter().find(|x| x.id == b.id) {
                    b.rot = x.rot;
                }
            }
        }
    }

    pub fn layout_at(&self, frame: usize) -> (Vec<PartBox>, bool) {
        let Some(k) = self.at(frame) else {
            return (Vec::new(), false);
        };
        let s = &self.sections[k];
        // Past its end there is nothing: the last frame counts.
        let frame = frame.clamp(s.first, s.end.max(s.first + 1) - 1);
        let calm = self.calm(k);
        let (w, h) = (self.w.max(1) as f32, self.h.max(1) as f32);
        // Where it was followed only that very frame is the pin's; the next ones have moved on.
        let seen = s
            .raw
            .as_ref()
            .is_some_and(|r| frame.checked_sub(r.first).is_some_and(|i| r.seen_at(i)));
        let near = if seen { 0 } else { 2 };
        let mut out = Vec::new();
        for first in self.parts_of(k) {
            let own: Vec<(usize, &PartBox)> = s
                .pins
                .iter()
                .flat_map(|p| p.parts.iter().map(move |b| (p.frame, b)))
                .filter(|(_, b)| b.id == first.id)
                .collect();
            // Exactly on a pin: the pin itself, also when it was put there after tracking.
            let at = own.iter().min_by_key(|(f, _)| f.abs_diff(frame));
            if let Some((_, p)) = at.filter(|(f, _)| f.abs_diff(frame) <= near) {
                out.push(**p);
                continue;
            }
            // Nothing followed there yet: where it seemed to be when the section was looked through.
            let here = s.raw.as_ref().is_some_and(|r| {
                let b = r.bodies.iter().find(|b| b.id == first.id);
                let i = frame.checked_sub(r.first);
                b.zip(i)
                    .and_then(|(b, i)| b.rect.get(i))
                    .is_some_and(|q| q[2] >= 0.0)
            });
            let guess = s
                .moments
                .iter()
                .filter(|m| m.frame.abs_diff(frame) <= 1)
                .find(|m| m.guess.iter().any(|b| b.id == first.id));
            if let (false, Some(g)) = (
                here,
                guess.and_then(|m| m.guess.iter().find(|b| b.id == first.id)),
            ) {
                out.push(*g);
                continue;
            }
            let before = own.iter().rev().find(|(f, _)| *f <= frame);
            let after = own.iter().find(|(f, _)| *f > frame);
            let raw = calm.as_ref().and_then(|r| {
                let b = r.bodies.iter().find(|b| b.id == first.id)?;
                // Not followed at all there: the pins say.
                let i = frame.checked_sub(r.first).filter(|i| r.seen_at(*i))?;
                b.rect.get(i).filter(|q| q[2] >= 0.0)
            });
            let tilt = calm
                .as_ref()
                .and_then(|r| {
                    let b = r.bodies.iter().find(|b| b.id == first.id)?;
                    b.tilt.get(frame.checked_sub(r.first)?).copied()
                })
                .unwrap_or(0.0);
            // Marked as gone since it was tracked counts already.
            let left = before.is_some_and(|(_, p)| p.gone)
                || (before.is_none() && after.is_some_and(|(_, p)| p.gone));
            match (raw, before, after) {
                (Some(r), ..) if r[2] > 0.0 => out.push(PartBox {
                    rect: [r[0] / w, r[1] / h, r[2] / w, r[3] / h],
                    gone: left,
                    rot: tilt,
                    ..before.or(after).map_or(first, |(_, p)| **p)
                }),
                (Some(_), b, a) => out.push(PartBox {
                    gone: true,
                    ..b.or(a).map_or(first, |(_, p)| **p)
                }),
                (None, Some((f0, a)), Some((f1, b))) if !a.gone && !b.gone => {
                    let t = (frame - f0) as f32 / (f1 - f0) as f32;
                    out.push(PartBox {
                        rect: std::array::from_fn(|i| a.rect[i] + (b.rect[i] - a.rect[i]) * t),
                        rot: a.rot + (b.rot - a.rot) * t,
                        ..**a
                    });
                }
                (None, b, a) => out.push(PartBox {
                    gone: left,
                    ..b.or(a).map_or(first, |(_, p)| **p)
                }),
            }
        }
        // Base and tip are one thing: their boxes lie along the line between them.
        if let Some(rot) = self.lean_at(k, frame, &out) {
            for p in out
                .iter_mut()
                .filter(|p| matches!(p.kind, Kind::Base | Kind::Tip))
            {
                p.rot = rot;
            }
        }
        // Where the dots have gone since they were placed.
        if let Some(r) = &calm {
            for p in out.iter_mut().filter(|p| p.dots.n > 0) {
                let pinned = s.pins.iter().any(|q| {
                    q.frame.abs_diff(frame) <= near && q.parts.iter().any(|b| b.id == p.id)
                });
                let at = r
                    .bodies
                    .iter()
                    .find(|b| b.id == p.id)
                    .zip(frame.checked_sub(r.first))
                    .and_then(|(b, i)| b.at.get(i));
                if let Some(at) = at.filter(|a| !pinned && a.len() == usize::from(p.dots.n) * 2) {
                    let now: Vec<[f32; 2]> = at
                        .chunks_exact(2)
                        .map(|a| [a[0], a[1]].map(|v| f32::from(v) / 1000.0 + 0.5))
                        .collect();
                    p.dots = now.into();
                }
            }
        }
        // Those belong to the pin's own moment.
        for p in out.iter_mut() {
            let on = s
                .pins
                .iter()
                .any(|q| q.frame.abs_diff(frame) <= near && q.parts.iter().any(|b| b.id == p.id));
            if !on {
                p.covered = false;
                p.partly = false;
                p.hid = 0;
                p.no_look = false;
            }
        }
        // Tracked by itself after a cut: no pins of its own.
        if let Some(r) = &s.raw {
            for b in &r.bodies {
                if out.iter().any(|p| p.id == b.id) {
                    continue;
                }
                let here = frame
                    .checked_sub(r.first)
                    .filter(|i| r.seen_at(*i))
                    .and_then(|i| b.rect.get(i));
                let any = here
                    .filter(|r| r[2] > 0.0)
                    .or_else(|| b.rect.iter().find(|r| r[2] > 0.0));
                if let Some(q) = any {
                    out.push(PartBox {
                        id: b.id,
                        kind: b.kind,
                        lock: Lock::Follow,
                        rect: [q[0] / w, q[1] / h, q[2] / w, q[3] / h],
                        gone: here.is_none_or(|r| r[2] <= 0.0),
                        ..PartBox::default()
                    });
                }
            }
        }
        out.sort_by_key(|p| p.id);
        let tracked = s
            .raw
            .as_ref()
            .is_some_and(|r| frame.checked_sub(r.first).is_some_and(|i| r.seen_at(i)));
        (out, tracked)
    }
}

/// When a part is in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Leaves,
    Comes,
    Throughout,
}

/// Two pieces of motion as one, whatever parts each has.
fn united(a: Option<Arc<Raw>>, b: Option<Arc<Raw>>) -> Option<Arc<Raw>> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let ids: Vec<u32> = b.bodies.iter().map(|x| x.id).collect();
            Some(Arc::new(a.with(&b, Some(&ids))))
        }
        (a, b) => a.or(b),
    }
}

/// After its ends moved: nothing may lie outside, and a section without motion isn't tracked.
fn trim(s: &mut Section) {
    let (a, b) = (s.first, s.end);
    s.doubts = s
        .doubts
        .iter()
        .map(|d| Doubt {
            a: d.a.max(a),
            b: d.b.min(b),
            ..*d
        })
        .filter(|d| d.a < d.b)
        .collect();
    s.rests = s
        .rests
        .iter()
        .map(|d| [d[0].max(a), d[1].min(b)])
        .filter(|d| d[0] < d[1])
        .collect();
    s.pins.sort_by_key(|p| p.frame);
    s.doubts.sort_unstable();
    s.doubts.dedup_by(|b, a| {
        let touch = b.a <= a.b + 2 && b.why == a.why;
        if touch {
            a.b = a.b.max(b.b);
        }
        touch
    });
    if s.raw.is_none() && matches!(s.status, Status::Tracked | Status::Needs) {
        s.status = Status::Waiting;
        s.stale = false;
    }
    s.signals = None;
}

#[cfg(test)]
mod tests {
    use super::super::blend::Track;
    use super::super::result::Body;
    use super::*;

    fn saved() -> Saved {
        let mut s = Saved {
            fps: 30.0,
            w: 100,
            h: 100,
            ..Saved::default()
        };
        let id = s.new_id();
        s.sections.push(Section::new(id, 0, 300));
        s
    }

    fn raw(first: usize, n: usize) -> Raw {
        let t = || Track {
            x: (0..n).map(|i| (first + i) as f32).collect(),
            y: vec![0.0; n],
            q: vec![1.0; n],
        };
        Raw {
            first,
            bodies: vec![Body {
                id: 1,
                cells: vec![t(); 9],
                rot: vec![0.0; n],
                scale: vec![0.0; n],
                stretch: vec![0.0; n],
                shear: vec![0.0; n],
                q: vec![1.0; n],
                rect: vec![[10.0, 10.0, 20.0, 20.0]; n],
                ..Body::default()
            }],
            cam: t(),
            depth: vec![],
        }
    }

    fn pin(frame: usize, x: f32) -> Pin {
        Pin {
            frame,
            ..Pin::boxes(&[[x, 0.1, 0.2, 0.2]], None)
        }
    }

    /// Wherever it is moved, on every single frame: it stays there, and no other point changes.
    #[test]
    fn a_box_can_be_moved_on_every_frame() {
        for tracked in [false, true] {
            let mut s = saved();
            let end = s.sections[0].end;
            s.put_pin(pin(50, 0.1));
            s.put_pin(pin(52, 0.12));
            s.put_pin(pin(200, 0.5));
            if tracked {
                s.sections[0].raw = Some(Arc::new(raw(0, end)));
                s.sections[0].status = Status::Tracked;
            }
            let at = |s: &Saved, f: usize| {
                s.layout_at(f)
                    .0
                    .iter()
                    .find(|p| p.id == 1)
                    .map(|p| p.rect[0])
            };
            for f in (0..end).chain([end, end + 3]) {
                let mut c = s.clone();
                c.calm = Calm::default();
                let before: Vec<(usize, f32)> = c.sections[0]
                    .pins
                    .iter()
                    .filter(|p| p.frame != f.min(end - 1))
                    .map(|p| (p.frame, p.parts[0].rect[0]))
                    .collect();
                c.put_pin(pin(f, 0.77));
                assert_eq!(at(&c, f), Some(0.77), "{tracked} {f}");
                for (g, x) in before {
                    assert_eq!(at(&c, g), Some(x), "{tracked} {f}: the point at {g}");
                }
                // Moved again, as one does.
                c.put_pin(pin(f, 0.33));
                assert_eq!(at(&c, f), Some(0.33), "{tracked} {f}");
            }
            s.remove_pin(52);
            assert_eq!(
                s.sections[0]
                    .pins
                    .iter()
                    .map(|p| p.frame)
                    .collect::<Vec<_>>(),
                [50, 200]
            );
        }
    }

    #[test]
    fn the_same_view_shares_its_looks() {
        let mut s = Saved {
            fps: 30.0,
            ..Saved::default()
        };
        s.sections = vec![Section::new(1, 0, 300)];
        s.next_id = 1;
        let b = s.split(100).unwrap();
        let c = s.split(200).unwrap();
        s.set_camera(b, 1);
        let part = |id, kind| PartBox {
            id,
            kind,
            rect: [0.1, 0.1, 0.2, 0.2],
            ..PartBox::default()
        };
        let pin = |frame, parts: Vec<PartBox>| Pin {
            frame,
            parts,
            ..Pin::default()
        };
        s.sections[0].pins = vec![pin(10, vec![part(1, Kind::Head), part(TIP, Kind::Tip)])];
        s.sections[1].pins = vec![pin(150, vec![part(1, Kind::Head)])];
        s.sections[2].pins = vec![pin(210, vec![part(5, Kind::Head), part(TIP, Kind::Tip)])];
        let got = |s: &Saved, k| -> Vec<(u32, usize)> {
            s.shared(k).iter().map(|l| (l.part, l.frame)).collect()
        };
        // Its own number there; not from view B, and not the tip.
        assert_eq!(got(&s, 2), vec![(5, 10)]);
        assert_eq!(got(&s, 0), vec![(1, 210)]);
        assert!(got(&s, 1).is_empty());
        // Not yet tracked or confirmed, covered, or deleted: no look.
        s.sections[0].fresh = vec![(1, 10)];
        assert!(got(&s, 2).is_empty());
        s.sections[0].fresh.clear();
        s.sections[0].pins[0].parts[0].covered = true;
        assert!(got(&s, 2).is_empty());
        // Another scene.
        s.sections[0].pins[0].parts[0].covered = false;
        assert!(s.new_scene(c));
        assert_eq!(s.sections[2].camera, 2);
        assert!(got(&s, 2).is_empty());
        // Given the same letter, it shares across scenes as well.
        s.set_camera(c, 0);
        assert_eq!(got(&s, 2), vec![(5, 10)]);
    }

    #[test]
    fn letters_from_before_are_kept_apart() {
        let mut s = Saved::default();
        s.sections = vec![
            Section::new(1, 0, 100),
            Section::new(2, 100, 200),
            Section::new(3, 200, 300),
            Section::new(4, 300, 400),
        ];
        s.sections[0].scene = 1;
        s.sections[1].scene = 1;
        s.sections[1].camera = 1;
        s.sections[2].scene = 1;
        s.apart();
        let of = |s: &Saved| s.sections.iter().map(|x| x.camera).collect::<Vec<_>>();
        assert_eq!(of(&s), vec![0, 1, 0, 2]);
        // Only once.
        s.set_camera(4, 0);
        s.apart();
        assert_eq!(of(&s), vec![0, 1, 0, 0]);
    }

    #[test]
    fn scenes_hold_views_that_come_back() {
        let mut s = Saved {
            fps: 30.0,
            ..Saved::default()
        };
        s.sections = vec![Section::new(1, 0, 300), Section::new(2, 300, 600)];
        s.next_id = 2;
        // Kept before there were scenes: each is its own.
        assert_ne!(s.sections[0].group(), s.sections[1].group());
        s.set_action(1, "  Blowjob ");
        let b = s.split(100).unwrap();
        let c = s.split(200).unwrap();
        s.set_camera(b, 1);
        s.name_camera(1, "Hands");
        s.name_camera(b, "Mouth");
        let of = |s: &Saved| -> Vec<(u32, String, u8, String)> {
            s.sections
                .iter()
                .map(|x| (x.group(), x.action.clone(), x.camera, x.label.clone()))
                .collect()
        };
        let want = |g, a: &str, c, l: &str| (g, a.to_string(), c, l.to_string());
        assert_eq!(
            of(&s),
            vec![
                want(1, "Blowjob", 0, "Hands"),
                want(1, "Blowjob", 1, "Mouth"),
                want(1, "Blowjob", 0, "Hands"),
                want(2, "", 0, "Hands"),
            ]
        );
        // A view is called what it is called elsewhere.
        s.set_camera(c, 1);
        assert_eq!(s.sections[2].label, "Mouth");
        // A new scene takes what follows along, and can become part of the one before again.
        assert!(s.new_scene(b) && !s.new_scene(b));
        assert_eq!(s.sections[1].group(), s.sections[2].group());
        assert_ne!(s.sections[0].group(), s.sections[1].group());
        assert_eq!(s.sections[1].action, "");
        assert!(s.join_scene(c) && !s.join_scene(1));
        assert!(s.sections[..3]
            .iter()
            .all(|x| x.group() == 1 && x.action == "Blowjob"));
        // Joining two views keeps the first one's names.
        assert!(s.merge(b));
        assert_eq!(s.sections[0].label, "Hands");
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(of(&serde_json::from_str(&json).unwrap()), of(&s));
    }

    #[test]
    fn markers_split_merge_and_move() {
        let mut s = saved();
        s.put_pin(pin(50, 0.1));
        s.put_pin(pin(200, 0.5));
        s.sections[0].raw = Some(Arc::new(raw(0, 300)));
        s.sections[0].status = Status::Tracked;
        let b = s.split(120).unwrap();
        assert!(s.split(121).is_none(), "too close");
        assert_eq!((s.sections[0].end, s.sections[1].first), (120, 120));
        assert_eq!((s.sections[0].pins.len(), s.sections[1].pins.len()), (1, 1));
        let r = s.sections[1].raw.as_ref().unwrap();
        assert_eq!((r.first, r.len(), r.cam.x[0]), (120, 180, 120.0));
        assert!(s.sections.iter().all(|x| x.status == Status::Tracked));

        assert!(s.move_marker(b, 60));
        assert_eq!(s.sections[0].end, 60);
        let r = s.sections[1].raw.as_ref().unwrap();
        assert_eq!((r.first, r.len(), r.cam.x[0]), (60, 240, 60.0));
        assert!(!s.sections[1].stale);
        s.move_marker(b, 30);
        assert_eq!((s.sections[0].pins.len(), s.sections[1].pins.len()), (0, 2));

        assert!(s.merge(b) && s.sections.len() == 1);
        assert_eq!(s.sections[0].raw.as_ref().unwrap().len(), 300);
        assert!(!s.merge(s.sections[0].id));
    }

    #[test]
    fn joining_with_an_untracked_section_keeps_what_there_is() {
        let mut s = saved();
        let b = s.split(100).unwrap();
        s.sections[0].raw = Some(Arc::new(raw(0, 100)));
        s.sections[0].status = Status::Tracked;
        s.merge(b);
        let x = &s.sections[0];
        // What was followed stays, whatever it is joined with.
        assert!(x.status == Status::Tracked && x.raw.as_ref().unwrap().len() == 100);
        assert_eq!((x.first, x.end), (0, 300));
    }

    #[test]
    fn a_smaller_section_gives_what_it_had_to_the_next() {
        let mut s = saved();
        let b = s.split(200).unwrap();
        s.sections[0].raw = Some(Arc::new(raw(0, 200)));
        s.sections[0].status = Status::Tracked;
        s.sections[0].set_stage(1, Stage::Confirmed);
        assert!(s.move_marker(b, 120));
        let (x, y) = (&s.sections[0], &s.sections[1]);
        assert_eq!(
            (x.raw.as_ref().unwrap().len(), y.raw.as_ref().unwrap().len()),
            (120, 80)
        );
        assert_eq!((y.status, y.stage(1)), (Status::Tracked, Stage::Check));
        // And back, with other parts in it.
        let mut other = raw(120, 200);
        other.bodies[0].id = 7;
        s.sections[1].raw = Some(Arc::new(other));
        assert!(s.move_marker(b, 200));
        let r = s.sections[0].raw.as_ref().unwrap();
        assert_eq!((r.len(), r.bodies.len()), (200, 2));
    }

    #[test]
    fn layouts_come_from_pins_until_tracked() {
        let mut s = saved();
        s.put_pin(pin(100, 0.1));
        s.put_pin(pin(200, 0.5));
        s.put_pin(pin(201, 0.5));
        assert_eq!(s.sections[0].pins.len(), 3);
        let x = |s: &Saved, f: usize| s.layout_at(f).0[0].rect[0];
        assert!((x(&s, 0) - 0.1).abs() < 1e-6 && (x(&s, 250) - 0.5).abs() < 1e-6);
        assert!((x(&s, 150) - 0.298).abs() < 0.01);
        s.sections[0].raw = Some(Arc::new(raw(0, 300)));
        assert!((x(&s, 150) - 0.1).abs() < 1e-6 && s.layout_at(150).1);
        assert!(
            (x(&s, 200) - 0.5).abs() < 1e-6 || (x(&s, 201) - 0.5).abs() < 1e-6,
            "a pin is exact"
        );
        s.remove_pin(100);
        assert!(s.sections[0].stale && s.sections[0].pins.len() == 2);
    }

    #[test]
    fn a_part_added_after_tracking_is_in_the_whole_section() {
        let mut s = saved();
        s.put_pin(pin(100, 0.1));
        s.sections[0].raw = Some(Arc::new(raw(0, 300)));
        s.sections[0].status = Status::Tracked;
        let new = PartBox {
            id: 2,
            kind: Kind::Left,
            lock: Lock::Follow,
            rect: [0.6, 0.6, 0.1, 0.1],
            gone: false,
            ..PartBox::default()
        };
        s.put_pin(Pin {
            frame: 200,
            parts: vec![new],
            background: None,
        });
        // The pin there says nothing about the first part.
        assert_eq!(s.sections[0].pins[1].parts.len(), 1);
        for f in [0, 50, 199, 299] {
            let l = s.layout_at(f).0;
            assert_eq!(l.len(), 2, "{f}");
            assert!((l[1].rect[0] - 0.6).abs() < 1e-6 && !l[1].gone);
        }
        assert!(s.sections[0].stale);
        let id = s.sections[0].id;
        s.set_part(id, 2, Kind::Right, Lock::Loose);
        assert_eq!(s.layout_at(10).0[1].kind, Kind::Right);
        s.remove_part(id, 2);
        assert_eq!((s.layout_at(200).0.len(), s.sections[0].pins.len()), (1, 1));
        // A section tracked by itself: pinning one part keeps the others.
        s.sections[0].pins.clear();
        s.put_pin(Pin {
            frame: 50,
            parts: vec![new],
            background: None,
        });
        assert_eq!(s.sections[0].pins[0].parts.len(), 2);
    }

    #[test]
    fn parts_leave_and_come_in() {
        let mut s = saved();
        s.put_pin(pin(50, 0.1));
        let id = s.sections[0].id;
        let p = s.sections[0].pins[0].parts[0];
        s.set_presence(id, p, 120, Presence::Leaves);
        s.set_presence(id, p, 200, Presence::Comes);
        let gone = |s: &Saved, f: usize| s.layout_at(f).0[0].gone;
        assert!(!gone(&s, 60) && gone(&s, 150) && !gone(&s, 210));
        s.set_presence(id, p, 0, Presence::Throughout);
        assert!(!gone(&s, 150) && s.sections[0].pins.len() == 2);
        // Leaving right where it was placed keeps the place.
        let mut s = saved();
        s.put_pin(pin(50, 0.1));
        s.set_presence(id, p, 50, Presence::Leaves);
        assert!(!gone(&s, 50) && !gone(&s, 10) && gone(&s, 60));
        s.set_presence(id, p, 60, Presence::Throughout);
        assert!(!gone(&s, 60) && s.layout_at(60).0.len() == 1);
        // Comes in halfway: not there before.
        let mut s = saved();
        s.set_presence(id, p, 100, Presence::Comes);
        assert!(gone(&s, 10) && !gone(&s, 100) && !gone(&s, 299));
    }

    #[test]
    fn rests_and_pins_can_be_moved() {
        let mut s = saved();
        s.set_rests(50, 100, true);
        s.set_rests(70, 80, false);
        assert_eq!(s.sections[0].rests, vec![[50, 70], [80, 100]]);
        s.put_pin(pin(100, 0.1));
        assert_eq!(s.next_pin(0, 20, &[1]), Some(100));
        assert_eq!(
            (s.next_pin(0, 100, &[1]), s.next_pin(0, 20, &[7])),
            (None, None)
        );
        assert!(s.move_pin(101, 140) && s.sections[0].pins[0].frame == 140);
    }

    #[test]
    fn a_piece_replaces_only_its_stretch_and_parts() {
        let mut r = raw(0, 100);
        r.bodies.push(Body {
            id: 2,
            ..r.bodies[0].clone()
        });
        let mut piece = raw(40, 20);
        piece.bodies.push(Body {
            id: 2,
            ..piece.bodies[0].clone()
        });
        for b in &mut piece.bodies {
            b.rect = vec![[90.0, 90.0, 5.0, 5.0]; 20];
        }
        let out = r.with(&piece, Some(&[2]));
        assert_eq!((out.first, out.len()), (0, 100));
        assert_eq!(out.bodies[0].rect[50][0], 10.0);
        assert_eq!(
            (
                out.bodies[1].rect[50][0],
                out.bodies[1].rect[39][0],
                out.bodies[1].rect[60][0]
            ),
            (90.0, 10.0, 10.0)
        );
        // Beyond what there is: filled up, and the gap says it wasn't followed.
        let far = raw(150, 20);
        let out = r.with(&far, None);
        assert_eq!(out.len(), 170);
        assert!(out.seen_at(99) && !out.seen_at(120) && out.seen_at(160));
        let early = raw(200, 30).with(&raw(100, 20), None);
        assert_eq!((early.first, early.len()), (100, 130));
        assert!(early.seen_at(10) && !early.seen_at(60) && early.seen_at(110));
    }
}
