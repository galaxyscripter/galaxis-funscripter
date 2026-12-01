//! Galaxis Funscriptor engine logic. Pure Rust, no Node or Electron dependencies, so it can be
//! tested on its own with `cargo test`. The `node` crate exposes it to Electron.

pub mod clock;
pub mod device;
pub mod engine;
pub mod funscript;
pub mod gain;
pub mod generate;
pub mod heat;
pub mod library;
pub mod media;
pub mod motion;
pub mod scripts;
pub mod shaping;
pub mod sim;
pub mod tcode;
pub mod track;
pub mod vr;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
