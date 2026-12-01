//! Motion tracking (Studio): follow what moves in the video and turn it into axes.
//!
//! cuts → sections → follow the boxes in each (forward and back, minus the camera) →
//! signals → script points. Runs on its own threads; nothing here touches the device.

pub mod align;
pub mod blend;
pub mod cover;
pub mod cuts;
mod dots;
pub mod fit;
pub mod flow;
pub mod follow;
pub mod follower;
pub mod frames;
pub mod job;
mod moments;
pub mod net;
pub mod plan;
pub mod pose;
pub mod region;
pub mod result;
pub mod signal;
pub mod solid;
mod steady;
