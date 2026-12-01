//! What follows one part through the video. Everything else (sections, points, steps, scripts,
//! saved files, Studio) only knows this contract, so another way of following can be put in for
//! a kind of part without touching any of it.

use super::flow::{Pyramid, Rect};
use super::follow::{Look, Step};
use super::plan::{Kind, Lock};
use super::pose::PoseFollower;
use super::region::Region;

/// A part as the person placed it, and what is known about its looks.
#[derive(Debug, Clone)]
pub struct Seed {
    pub kind: Kind,
    pub lock: Lock,
    pub rect: Rect,
    pub rot: f32,
    /// Within the box, −0.5…0.5.
    pub dots: Vec<(f32, f32)>,
    pub outline: Vec<(f32, f32)>,
    /// Where the dots are when it faces the camera, in a box of this size.
    pub model: Option<(Vec<(f32, f32)>, (f32, f32))>,
    pub face: bool,
    /// Where the next point has it.
    pub next: Rect,
    /// Something is in front of it right there.
    pub covered: bool,
    /// Dots that can't be seen right there, as bits.
    pub hid: u16,
    pub looks: Vec<Seen>,
    /// What it must not be taken for.
    pub nots: Vec<Seen>,
    /// How its place looks while something is in front of it.
    pub covers: Vec<Seen>,
    /// It never leaves the picture: it is only ever covered.
    pub stays: bool,
}

impl Seed {
    pub fn bare(rect: Rect) -> Seed {
        Seed {
            kind: Kind::Custom,
            lock: Lock::Follow,
            rect,
            rot: 0.0,
            dots: Vec::new(),
            outline: Vec::new(),
            model: None,
            face: false,
            next: rect,
            covered: false,
            hid: 0,
            looks: Vec::new(),
            nots: Vec::new(),
            covers: Vec::new(),
            stays: false,
        }
    }
}

/// How it looks somewhere, in both forms followers use.
#[derive(Debug, Clone)]
pub struct Seen {
    pub look: Look,
    pub view: super::pose::View,
    /// At a point of its own, at one of the two ends of this stretch.
    pub near: bool,
    /// Its dots there, in order.
    pub dots: Vec<Option<Vec<f32>>>,
}

/// Follows one part, a run of frames at a time, in either direction.
pub trait PartFollower: Send {
    /// At the first frame of a run.
    fn settle(&mut self, f: &Pyramid);
    /// One step per frame after the first. `avoid`: boxes per frame that are in front of it.
    fn run(&mut self, frames: &[Pyramid], fps: f32, avoid: &[Vec<Rect>]) -> Vec<Step>;
    /// A point close to where it is: exactly there from now on. False = start anew instead.
    fn put_right(&mut self, s: &Seed) -> bool;
    /// Put somewhere from outside.
    fn place(&mut self, r: Rect);
    /// Everything there moved by this much, and got this much larger: the camera's doing.
    fn carry(&mut self, _zoom: f32, _d: (f32, f32)) {}
    /// Which way it lies is known from elsewhere: it doesn't turn by itself.
    fn turn(&mut self, _rot: f32) {}
    fn rect(&self) -> Rect;
    /// Where its motion is measured (what the camera's movement must not be taken from).
    fn measured(&self) -> Rect {
        self.rect()
    }
    /// The bits of it whose motion is measured.
    fn parts(&self) -> Vec<Rect>;
    /// Little or nothing of it can be seen at the moment.
    fn hidden(&self) -> bool {
        false
    }
    /// Not in the picture.
    fn away(&self) -> bool;
    /// How well it was recognised lately, 0–1.
    fn seen(&self) -> f32;
}

/// The follower for a part. The only place that decides which.
pub fn follower(s: &Seed) -> Box<dyn PartFollower> {
    let pose = matches!(
        s.kind,
        Kind::Head | Kind::Left | Kind::Right | Kind::Base | Kind::Tip
    ) && s.lock == Lock::Follow;
    if pose {
        Box::new(PoseFollower::new(s))
    } else {
        Box::new(Region::seeded(s))
    }
}
