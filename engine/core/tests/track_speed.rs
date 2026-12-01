//! Tracking speed on a real file, numbers only. Reads the video and writes nothing.
//! GALAXY_TRACK_FILE=/path.mp4 cargo test --release --test track_speed -- --nocapture

use galaxy_core::track::frames::VrDecode;
use galaxy_core::track::job::{Job, Params, Phase};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn speed_on_a_real_file() {
    let Ok(path) = std::env::var("GALAXY_TRACK_FILE") else {
        return;
    };
    let secs: u64 = std::env::var("GALAXY_TRACK_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let vr = path.contains("_180").then(|| VrDecode {
        projection: "180".into(),
        stereo: "sbs".into(),
        lens_fov: 180.0,
        yaw: 0.0,
        pitch: -20.0,
        fov: 100.0,
    });
    let job = Job::new(
        Params {
            video: path.into(),
            cache: None,
            vr,
            aspect: 16.0 / 9.0,
            audio: true,
        },
        Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}")),
    );
    job.start(
        300_000.0,
        vec![[0.3, 0.2, 0.2, 0.3], [0.5, 0.5, 0.2, 0.3]],
        None,
    )
    .unwrap();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs)
        && !matches!(job.view().phase, Phase::Done | Phase::Failed)
    {
        std::thread::sleep(Duration::from_millis(200));
    }
    let v = job.view();
    eprintln!(
        "{:?} {:.0}% {:.1}x error {:?}, {} sections",
        v.phase,
        v.progress * 100.0,
        v.speed,
        v.error,
        v.sections.len()
    );
    eprintln!(
        "confidence {:?}",
        job.build(28.0, None, false, true).confidence
    );
    job.cancel();
}
