//! Motion tracking from end to end on a made-up video: handheld camera, two people-sized
//! objects, cuts, a shot with nobody in it, and sound on every stroke.
//! Slow, so only on request: GALAXY_TRACK_TEST=1 cargo test --release --test track_video
//! GALAXY_TRACK_OUT=/dir keeps the video and its true script.

use galaxy_core::funscript::{Action, Script};
use galaxy_core::media::tool;
use galaxy_core::track::frames::VrDecode;
use galaxy_core::track::job::{
    Drivers, Job, Kind, Lock, Params, PartBox, Phase, Pin, Presence, Stage, Status, BASE, TIP,
};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const W: usize = 480;
const H: usize = 270;
const FPS: f64 = 30.0;

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let octave = |size: f32, salt: u32| -> f32 {
        let (u, v) = (x / size + 1000.0, y / size + 1000.0);
        let (ui, vi) = (u.floor(), v.floor());
        let (fu, fv) = (u - ui, v - vi);
        let h = |a: f32, b: f32| -> f32 {
            let mut n = (a as u32).wrapping_mul(374_761_393)
                ^ (b as u32).wrapping_mul(668_265_263)
                ^ (seed * 131 + salt).wrapping_mul(2_246_822_519);
            n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
            ((n ^ (n >> 16)) & 1023) as f32 / 1023.0
        };
        let top = h(ui, vi) + (h(ui + 1.0, vi) - h(ui, vi)) * fu;
        let bot = h(ui, vi + 1.0) + (h(ui + 1.0, vi + 1.0) - h(ui, vi + 1.0)) * fu;
        top + (bot - top) * fv
    };
    20.0 + 110.0 * octave(30.0, 1) + 70.0 * octave(13.0, 2) + 45.0 * octave(6.0, 3)
}

/// Turning points of the true stroke: uneven, like a person.
fn turns() -> Vec<f64> {
    let mut t = 0.3;
    let mut v = vec![t];
    let mut i = 0;
    while t < 40.0 {
        t += 0.40 + 0.07 * ((i as f64 * 1.7).sin() + (i as f64 * 0.61).cos());
        v.push(t);
        i += 1;
    }
    v
}

/// 0 (close) – 1 (apart).
fn stroke(t: f64, turns: &[f64]) -> f64 {
    let i = turns.partition_point(|x| *x <= t);
    if i == 0 || i >= turns.len() {
        return 0.5;
    }
    let u = (t - turns[i - 1]) / (turns[i] - turns[i - 1]);
    let s = 0.5 - 0.5 * (std::f64::consts::PI * u).cos();
    if i % 2 == 0 {
        s
    } else {
        1.0 - s
    }
}

struct Shot {
    from: f64,
    to: f64,
    /// Positions of the two objects; None = an empty room.
    place: Option<((f64, f64), (f64, f64))>,
    /// Which object moves.
    a_moves: bool,
    room: u32,
}

fn shots() -> Vec<Shot> {
    vec![
        Shot {
            from: 0.0,
            to: 12.0,
            place: Some(((170.0, 110.0), (290.0, 160.0))),
            a_moves: false,
            room: 1,
        },
        Shot {
            from: 12.0,
            to: 20.0,
            place: Some(((140.0, 140.0), (250.0, 185.0))),
            a_moves: true,
            room: 2,
        },
        Shot {
            from: 20.0,
            to: 24.0,
            place: None,
            a_moves: false,
            room: 9,
        },
        Shot {
            from: 24.0,
            to: 32.0,
            place: Some(((200.0, 100.0), (320.0, 150.0))),
            a_moves: false,
            room: 1,
        },
    ]
}

fn render(dir: &Path) -> PathBuf {
    let out = dir.join("Track.mp4");
    let tr = turns();
    // Sound: a click each time they meet.
    let mut pcm = vec![0i16; 32 * 16000];
    for (i, t) in tr.iter().enumerate() {
        if i % 2 == 1 {
            for k in 0..400 {
                let n = (t * 16000.0) as usize + k;
                if n < pcm.len() {
                    pcm[n] = ((1.0 - k as f64 / 400.0)
                        * 12000.0
                        * ((k * 7919 % 100) as f64 / 50.0 - 1.0))
                        as i16;
                }
            }
        }
    }
    let wav = dir.join("clicks.raw");
    std::fs::write(
        &wav,
        pcm.iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    let silent = dir.join("silent.mp4");
    let mut ff = Command::new(tool("ffmpeg"))
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "gray",
            "-s",
            &format!("{W}x{H}"),
            "-r",
            "30",
            "-i",
            "pipe:0",
        ])
        .args(["-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p"])
        .arg(&silent)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = ff.stdin.as_mut().unwrap();
    for shot in shots() {
        for f in (shot.from * FPS) as usize..(shot.to * FPS) as usize {
            let t = f as f64 / FPS;
            let cam = (
                4.0 * (t * 3.1).sin() + 2.0 * (t * 7.3).sin(),
                3.0 * (t * 2.3).cos() + 1.5 * (t * 8.9).sin(),
            );
            let s = stroke(t, &tr) - 0.5;
            let roll = 0.14 * (t * 2.0).sin();
            let rows: Vec<Vec<u8>> = std::thread::scope(|sc| {
                let shot = &shot;
                let hs: Vec<_> = (0..H)
                    .collect::<Vec<_>>()
                    .chunks(H.div_ceil(8))
                    .map(|ys| {
                        let ys = ys.to_vec();
                        sc.spawn(move || {
                            let mut v = Vec::with_capacity(ys.len() * W);
                            for y in ys {
                                for x in 0..W {
                                    let (px, py) = (x as f64 - cam.0, y as f64 - cam.1);
                                    let mut g = noise(px as f32, py as f32, shot.room) * 0.75;
                                    if let Some((a, b)) = shot.place {
                                        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                                        let l = dx.hypot(dy);
                                        let m = (dx / l * s * 26.0, dy / l * s * 26.0);
                                        let objects = [
                                            (
                                                if shot.a_moves {
                                                    (a.0 - m.0, a.1 - m.1)
                                                } else {
                                                    a
                                                },
                                                5u32,
                                                0.0,
                                            ),
                                            (
                                                if shot.a_moves {
                                                    b
                                                } else {
                                                    (b.0 + m.0, b.1 + m.1)
                                                },
                                                7,
                                                roll,
                                            ),
                                        ];
                                        for (c, seed, r) in objects {
                                            let (ox, oy) = (px - c.0, py - c.1);
                                            let (u, w) = (
                                                ox * f64::cos(r) + oy * f64::sin(r),
                                                -ox * f64::sin(r) + oy * f64::cos(r),
                                            );
                                            if (u / 46.0).powi(2) + (w / 40.0).powi(2) < 1.0 {
                                                g = noise(u as f32 + 500.0, w as f32 + 500.0, seed);
                                            }
                                        }
                                    }
                                    v.push(g.clamp(0.0, 255.0) as u8);
                                }
                            }
                            v
                        })
                    })
                    .collect();
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for r in rows {
                pipe.write_all(&r).unwrap();
            }
        }
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    let ok = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(&silent)
        .args(["-f", "s16le", "-ar", "16000", "-ac", "1", "-i"])
        .arg(&wav)
        .args(["-c:v", "copy", "-c:a", "alac"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(ok.success());
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&silent);
    out
}

fn true_script(late_ms: f64) -> Script {
    Script {
        actions: turns()
            .iter()
            .enumerate()
            .filter(|(_, t)| **t < 32.0)
            .map(|(i, t)| Action {
                at: (t * 1000.0 + late_ms) as i64,
                pos: if i % 2 == 0 { 95.0 } else { 5.0 },
            })
            .collect(),
    }
}

fn boxes() -> Vec<[f32; 4]> {
    let b = |x: f32, y: f32| {
        [
            (x - 32.0) / W as f32,
            (y - 28.0) / H as f32,
            64.0 / W as f32,
            56.0 / H as f32,
        ]
    };
    let t = turns();
    let s = stroke(2.0, &t) - 0.5;
    let cam = (
        4.0 * (2.0f64 * 3.1).sin() + 2.0 * (2.0f64 * 7.3).sin(),
        3.0 * (2.0f64 * 2.3).cos() + 1.5 * (2.0f64 * 8.9).sin(),
    );
    let m = (120.0 / 130.0 * s * 26.0, 50.0 / 130.0 * s * 26.0);
    vec![
        b((170.0 + cam.0) as f32, (110.0 + cam.1) as f32),
        b((290.0 + m.0 + cam.0) as f32, (160.0 + m.1 + cam.1) as f32),
    ]
}

fn wait(job: &Job) {
    let t = Instant::now();
    while !matches!(job.view().phase, Phase::Done | Phase::Failed) {
        assert!(t.elapsed() < Duration::from_secs(120), "{:?}", job.view());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(job.view().phase, Phase::Done, "{:?}", job.view().error);
}

#[test]
fn tracks_a_video_with_cuts_and_a_moving_camera() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        eprintln!("skipped: set GALAXY_TRACK_TEST=1");
        return;
    }
    let dir = std::env::var("GALAXY_TRACK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("galaxy-track"));
    std::fs::create_dir_all(&dir).unwrap();
    let video = render(&dir);
    std::fs::write(
        dir.join("Track.funscript"),
        galaxy_core::generate::to_funscript(&true_script(120.0).actions),
    )
    .unwrap();
    let cache = dir.join("cache.json");
    let _ = std::fs::remove_file(&cache);
    let params = Params {
        video,
        cache: Some(cache.clone()),
        vr: None,
        aspect: W as f64 / H as f64,
        audio: true,
    };
    let log = Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}"));
    let job = Job::new(params.clone(), log.clone());
    let started = Instant::now();
    job.start(2000.0, boxes(), None).unwrap();
    wait(&job);
    let v = job.view();
    eprintln!(
        "took {:.1} s for 32 s of video",
        started.elapsed().as_secs_f64()
    );
    let starts: Vec<f64> = v
        .sections
        .iter()
        .map(|s| (s.start_ms / 100.0).round() / 10.0)
        .collect();
    assert_eq!(starts, vec![0.0, 12.0, 20.0, 24.0]);
    let st: Vec<Status> = v.sections.iter().map(|s| s.status).collect();
    assert_eq!(
        st,
        vec![
            Status::Tracked,
            Status::Tracked,
            Status::Needs,
            Status::Tracked
        ],
        "{:?}",
        v.sections
    );

    // Every true turn in a tracked section has a point of the right kind close by.
    // Without a script nothing says which way is up in a shot: then only each shot's timing
    // and that it is the same way round throughout count.
    let check = |points: &[Action], shift: f64, what: &str, any_way: bool| {
        let (mut hit, mut all, mut off) = (0, 0, Vec::new());
        let mut ways = [[0i32; 2]; 3];
        for (i, t) in turns().iter().enumerate() {
            if *t < 0.8 || (*t > 11.5 && *t < 12.5) || (*t > 19.5 && *t < 24.5) || *t > 31.3 {
                continue;
            }
            all += 1;
            let want = t * 1000.0 + shift;
            if let Some(p) = points
                .iter()
                .min_by_key(|p| (p.at as f64 - want).abs() as i64)
            {
                let d = p.at as f64 - want;
                let right = (p.pos > 50.0) == (i % 2 == 0);
                let shot = if *t < 12.0 {
                    0
                } else if *t < 20.0 {
                    1
                } else {
                    2
                };
                if d.abs() < 60.0 {
                    ways[shot][usize::from(right)] += 1;
                    off.push(d);
                }
            }
        }
        for w in ways {
            hit += if any_way { w[0].max(w[1]) } else { w[1] };
        }
        let mean = off.iter().sum::<f64>() / off.len().max(1) as f64;
        eprintln!(
            "{what}: {hit}/{all} turns, mean error {mean:.0} ms, {} points",
            points.len()
        );
        assert!(hit * 100 >= all * 92, "{what}: {hit} of {all}");
        assert!(mean.abs() < 25.0);
    };
    let free = job.build(28.0, None, false, false);
    eprintln!("confidence {:?}", free.confidence);
    check(&free.points[0], 0.0, "no script", true);
    assert!(free.confidence[0] > 0.65);
    // The stroke's sound and picture agree on a deliberately late or early script.
    for late in [-180.0, 120.0, 300.0] {
        for audio in [false, true] {
            let s = true_script(late);
            let b = job.build(28.0, Some(&s), true, audio);
            let l = b.lag.unwrap();
            eprintln!("script {late} ms late, audio {audio}: {l:?}");
            assert!(
                (l.ms - late).abs() < 50.0 && l.confidence > 0.5 && !l.flipped,
                "{late}: {l:?}"
            );
            if !audio {
                check(&b.points[0], l.ms, "on the script's clock", false);
            }
        }
    }
    // Boxes can be shown back, and the cache alone gives the same result.
    let at = job.boxes_at(15_000.0);
    assert_eq!(at.len(), 2);
    assert!(
        (at[0][0] + at[0][2] / 2.0 - 140.0 / W as f32).abs() < 0.06,
        "{at:?}"
    );
    let again = Job::new(params, log);
    assert_eq!(again.view().phase, Phase::Done);
    let b2 = again.build(28.0, None, false, false);
    assert_eq!(b2.points[0], free.points[0]);
    // The empty room can be called rest, and a section tracked again.
    let (a, c) = (again.view().sections[0].id, again.view().sections[2].id);
    again.set_rest(c, true);
    assert_eq!(again.view().sections[2].status, Status::Rest);
    again.pin(2000.0, Pin::boxes(&boxes(), None).parts, None);
    again.track(a);
    let t = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(100));
        if again.view().phase == Phase::Done && again.view().sections[0].status != Status::Tracking
        {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60));
    }
    assert_eq!(again.view().sections[0].status, Status::Tracked);
    again.discard();
    assert!(!cache.exists());

    // One box, following B only: camera shake is taken out.
    let params1 = Params {
        video: dir.join("Track.mp4"),
        cache: None,
        vr: None,
        aspect: W as f64 / H as f64,
        audio: false,
    };
    let one = Job::new(params1, Arc::new(|_: &str, _: &str| {}));
    one.start(2000.0, vec![boxes()[1]], Some([0.02, 0.6, 0.2, 0.35]))
        .unwrap();
    wait(&one);
    let b = one.build(28.0, Some(&true_script(0.0)), true, false);
    let n = b.points[0]
        .iter()
        .filter(|p| p.at > 1000 && p.at < 11_500 && (p.pos - 50.0).abs() > 25.0)
        .count();
    eprintln!("one box: {n} points in the first section, lag {:?}", b.lag);
    assert!((22..=30).contains(&n));
    // B alone goes down the screen as they part: noticed and turned over.
    let l = b.lag.unwrap();
    assert!(l.ms.abs() < 50.0, "{l:?}");
}

/// VR: A stays put, B moves straight towards and away from the viewer. The picture hardly
/// changes; only the difference between the eyes shows it.
#[test]
fn vr_depth_gives_a_real_surge() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        eprintln!("skipped: set GALAXY_TRACK_TEST=1");
        return;
    }
    let dir = std::env::var("GALAXY_TRACK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("galaxy-track"));
    std::fs::create_dir_all(&dir).unwrap();
    const N: usize = 384;
    let depth = |t: f64| 10.0 + 4.0 * (t * std::f64::consts::TAU / 1.1).sin();
    let mut eyes = Vec::new();
    for eye in [0.5f64, -0.5] {
        let out = dir.join(format!("eye{}.mp4", if eye > 0.0 { "L" } else { "R" }));
        let mut ff = Command::new(tool("ffmpeg"))
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "gray",
                "-s",
                &format!("{N}x{N}"),
                "-r",
                "30",
                "-i",
                "pipe:0",
            ])
            .args([
                "-vf",
                "v360=input=flat:output=hequirect:ih_fov=100:iv_fov=100:w=1024:h=1024",
                "-c:v",
                "libx264",
                "-crf",
                "16",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&out)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let pipe = ff.stdin.as_mut().unwrap();
        for f in 0..360 {
            let t = f as f64 / FPS;
            let bob = 5.0 * (t * std::f64::consts::TAU / 1.1).cos();
            let mut img = vec![0u8; N * N];
            for (i, p) in img.iter_mut().enumerate() {
                let (x, y) = ((i % N) as f64, (i / N) as f64);
                let mut g = noise((x - eye * 3.0) as f32, y as f32, 3) * 0.7;
                for (c, seed, d) in [
                    ((140.0, 150.0), 5u32, 8.0),
                    ((240.0, 230.0 + bob), 7, depth(t)),
                ] {
                    let (ox, oy) = (x - c.0 - eye * d, y - c.1);
                    if (ox / 46.0f64).powi(2) + (oy / 42.0f64).powi(2) < 1.0 {
                        g = noise(ox as f32 + 500.0, oy as f32 + 500.0, seed);
                    }
                }
                *p = g.clamp(0.0, 255.0) as u8;
            }
            pipe.write_all(&img).unwrap();
        }
        drop(ff.stdin.take());
        assert!(ff.wait().unwrap().success());
        eyes.push(out);
    }
    let video = dir.join("Depth_180_LR.mp4");
    let ok = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(&eyes[0])
        .arg("-i")
        .arg(&eyes[1])
        .args(["-filter_complex", "hstack", "-c:v", "libx264", "-crf", "16"])
        .arg(&video)
        .status()
        .unwrap();
    assert!(ok.success());
    for e in eyes {
        let _ = std::fs::remove_file(e);
    }
    let vr = VrDecode {
        projection: "180".into(),
        stereo: "sbs".into(),
        lens_fov: 180.0,
        yaw: 0.0,
        pitch: 0.0,
        fov: 100.0,
    };
    let job = Job::new(
        Params {
            video,
            cache: None,
            vr: Some(vr),
            aspect: 1.0,
            audio: false,
        },
        Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}")),
    );
    let n = N as f32;
    job.start(
        1000.0,
        vec![
            [110.0 / n, 122.0 / n, 60.0 / n, 56.0 / n],
            [210.0 / n, 202.0 / n, 60.0 / n, 56.0 / n],
        ],
        None,
    )
    .unwrap();
    wait(&job);
    let b = job.build(28.0, None, false, false);
    eprintln!("{:?} confidence {:?}", job.view().sections, b.confidence);
    assert!(b.confidence[1] > 0.6, "surge confidence {:?}", b.confidence);
    // Closest (largest shift) = top of surge.
    let tops: Vec<f64> = b.points[1]
        .iter()
        .filter(|p| p.pos > 60.0 && p.at > 1500 && p.at < 10_500)
        .map(|p| p.at as f64 / 1000.0)
        .collect();
    assert!((7..=9).contains(&tops.len()), "{tops:?}");
    for t in tops {
        let phase = (t / 1.1 - 0.25).rem_euclid(1.0);
        assert!(phase.min(1.0 - phase) < 0.1, "top at {t}, phase {phase}");
    }
}

/// A head that wanders across the picture while it strokes a line from base to tip, a hand
/// that does its own thing beside it, and a busy hand that should be ignored.
#[test]
fn pins_parts_and_a_line() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        eprintln!("skipped: set GALAXY_TRACK_TEST=1");
        return;
    }
    let dir = std::env::var("GALAXY_TRACK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("galaxy-track"));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("Parts.mp4");
    const N: usize = 720;
    let tr = turns();
    // Everything moves slowly to the right, over 24 s.
    let drift = |t: f64| 60.0 + 9.0 * t;
    // 0 = at the base, 1 = at the tip: the head only uses the upper 60 %.
    let depth = |t: f64| 0.35 + 0.55 * stroke(t, &tr);
    let head = |t: f64| (drift(t), 190.0 - 120.0 * depth(t));
    let hand = |t: f64| (drift(t) + 110.0, 150.0 + 16.0 * (t * 9.0).sin());
    let busy = |t: f64| {
        (
            drift(t) + 14.0 + 10.0 * (t * 13.0).sin(),
            190.0 - 12.0 * (t * 11.0).cos(),
        )
    };
    let mut ff = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gray"])
        .args(["-s", &format!("{W}x{H}"), "-r", "30", "-i", "pipe:0"])
        .args(["-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = ff.stdin.as_mut().unwrap();
    for f in 0..N {
        let t = f as f64 / FPS;
        let things = [
            // Centre, half size, texture.
            (head(t), (34.0, 26.0), 5u32),
            (hand(t), (26.0, 22.0), 7),
            (busy(t), (9.0, 8.0), 11),
            ((drift(t), 130.0), (9.0, 62.0), 13),
            ((drift(t), 210.0), (40.0, 22.0), 15),
        ];
        let img: Vec<u8> = (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f64, (i / W) as f64);
                for (c, r, seed) in things {
                    let (u, v) = (x - c.0, y - c.1);
                    if (u / r.0).powi(2) + (v / r.1).powi(2) < 1.0 {
                        return noise(u as f32 + 500.0, v as f32 + 500.0, seed) as u8;
                    }
                }
                (noise(x as f32, y as f32, 1) * 0.7) as u8
            })
            .collect();
        pipe.write_all(&img).unwrap();
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());

    let part = |id, kind, lock, c: (f64, f64), w: f64, h: f64| PartBox {
        id,
        kind,
        lock,
        gone: false,
        rect: [
            ((c.0 - w / 2.0) / W as f64) as f32,
            ((c.1 - h / 2.0) / H as f64) as f32,
            (w / W as f64) as f32,
            (h / H as f64) as f32,
        ],
        ..Default::default()
    };
    let layout = |t: f64| {
        vec![
            part(1, Kind::Head, Lock::Follow, head(t), 56.0, 42.0),
            part(2, Kind::Right, Lock::Follow, hand(t), 44.0, 38.0),
            part(3, Kind::Ignore, Lock::Loose, busy(t), 26.0, 24.0),
            part(
                BASE,
                Kind::Base,
                Lock::Follow,
                (drift(t), 190.0),
                60.0,
                40.0,
            ),
            part(TIP, Kind::Tip, Lock::Follow, (drift(t), 70.0), 60.0, 40.0),
        ]
    };
    let job = Job::new(
        Params {
            video,
            cache: None,
            vr: None,
            aspect: W as f64 / H as f64,
            audio: false,
        },
        Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}")),
    );
    job.prepare().unwrap();
    assert_eq!(job.view().sections.len(), 1);
    // Only the first 20 s, as a section of its own.
    job.add_marker(20_000.0).unwrap();
    let id = job.view().sections[0].id;
    job.pin(1_000.0, layout(1.0), None).unwrap();
    job.pin(18_000.0, layout(18.0), None).unwrap();
    job.track(id);
    wait(&job);
    let v = job.view();
    assert_eq!(v.sections[0].status, Status::Tracked);
    assert_eq!(v.sections[1].status, Status::Waiting);
    assert!(
        v.sections[0].doubts.is_empty(),
        "{:?}",
        v.sections[0].doubts
    );
    // It passes through both pins and stays on the head all along.
    let mut worst = 0.0f64;
    for k in 0..38 {
        let t = 0.5 + k as f64 * 0.5;
        let b = job.layout_at(t * 1000.0).0;
        let r = b.iter().find(|p| p.id == 1).unwrap().rect;
        let c = (
            f64::from(r[0] + r[2] / 2.0) * W as f64,
            f64::from(r[1] + r[3] / 2.0) * H as f64,
        );
        worst = worst.max((c.0 - head(t).0).abs());
    }
    eprintln!("worst distance from the head: {worst:.0} px");
    assert!(worst < 28.0, "{worst}");
    let b = job.build(28.0, None, false, false);
    let check = |pts: &[Action], what: &str| -> (usize, usize) {
        let (mut hit, mut all) = (0, 0);
        for (i, t) in tr
            .iter()
            .enumerate()
            .filter(|(_, t)| **t > 1.0 && **t < 19.0)
        {
            all += 1;
            let want = if i % 2 == 0 { 90.0 } else { 35.0 };
            let near = pts
                .iter()
                .min_by_key(|p| (p.at as f64 - t * 1000.0).abs() as i64)
                .unwrap();
            if (near.at as f64 - t * 1000.0).abs() < 70.0 && (near.pos - want).abs() < 20.0 {
                hit += 1;
            } else {
                eprintln!("{what} at {t:.2}: wanted {want}, {near:?}");
            }
        }
        (hit, all)
    };
    // Automatic: head and hand together. Only the head: the true place between base and tip.
    let mut d = Drivers::default();
    d.axes[0].parts = vec![1];
    job.set_drivers(id, d);
    let h = job.build(28.0, None, false, false);
    let (hit, all) = check(&h.points[0], "head");
    eprintln!("head between base and tip: {hit}/{all}");
    assert!(hit * 100 >= all * 88);
    assert_ne!(b.points[0], h.points[0]);
    // The other hand, at its own pace (9 rad/s).
    let mut d = Drivers::default();
    d.axes[0].parts = vec![2];
    job.set_drivers(id, d);
    let h = job.build(28.0, None, false, false);
    let n = h.points[0]
        .iter()
        .filter(|p| p.at > 2000 && p.at < 18_000)
        .count() as f64;
    let want = 16.0 * 9.0 / std::f64::consts::PI;
    eprintln!("hand: {n} turns, {want:.0} true");
    assert!((n - want).abs() < want * 0.15);
    // A pin somewhere wrong: the two directions disagree, and that stretch is in doubt.
    let mut wrong = layout(10.0);
    wrong[0].rect[0] -= 0.1;
    wrong[0].rect[1] = 0.65;
    job.pin(10_000.0, wrong, None).unwrap();
    assert!(job.view().sections[0].stale);
    job.track(id);
    wait(&job);
    let v = job.view();
    eprintln!("doubts {:?}", v.sections[0].doubts);
    assert!(!v.sections[0].doubts.is_empty() && !v.sections[0].stale);
    let m = v.sections[0].doubts[0];
    job.trust((m.0 + m.1) / 2.0);
    assert!(job.view().sections[0].doubts.len() < v.sections[0].doubts.len());
    job.clear(id);
    assert_eq!(job.view().sections[0].status, Status::Waiting);
}

/// A hand that leaves the picture and comes back, and a head that comes in from the side halfway.
#[test]
fn parts_that_leave_and_come_in() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        return;
    }
    let dir = std::env::var("GALAXY_TRACK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("galaxy-track"));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("Leave.mp4");
    let wave = |t: f64, w: f64| (t * w).sin();
    // Out from 6 s, back by 11 s.
    let hand = |t: f64| {
        let out = ((t - 6.0) / 1.0).clamp(0.0, 1.0) - ((t - 10.0) / 1.0).clamp(0.0, 1.0);
        (110.0 - 190.0 * out, 130.0 + 16.0 * wave(t, 9.0))
    };
    // In from the right at 8 s, to stay.
    let head = |t: f64| {
        let come = 1.0 - ((t - 8.0) / 1.5).clamp(0.0, 1.0);
        (340.0 + 220.0 * come, 140.0 + 18.0 * wave(t, 7.0))
    };
    let mut ff = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gray"])
        .args(["-s", &format!("{W}x{H}"), "-r", "30", "-i", "pipe:0"])
        .args(["-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = ff.stdin.as_mut().unwrap();
    for f in 0..540 {
        let t = f as f64 / FPS;
        let things = [(hand(t), 32.0, 5u32), (head(t), 38.0, 7)];
        let img: Vec<u8> = (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f64, (i / W) as f64);
                for (c, r, seed) in things {
                    let (u, v) = (x - c.0, y - c.1);
                    if u * u + v * v < r * r {
                        return noise(u as f32 + 500.0, v as f32 + 500.0, seed) as u8;
                    }
                }
                (noise(x as f32, y as f32, 1) * 0.7) as u8
            })
            .collect();
        pipe.write_all(&img).unwrap();
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    let part = |id, kind, c: (f64, f64), r: f64| PartBox {
        id,
        kind,
        lock: Lock::Follow,
        gone: false,
        rect: [
            ((c.0 - r) / W as f64) as f32,
            ((c.1 - r) / H as f64) as f32,
            (2.0 * r / W as f64) as f32,
            (2.0 * r / H as f64) as f32,
        ],
        ..Default::default()
    };
    let job = Job::new(
        Params {
            video,
            cache: None,
            vr: None,
            aspect: W as f64 / H as f64,
            audio: false,
        },
        Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}")),
    );
    job.prepare().unwrap();
    let id = job.view().sections[0].id;
    // The hand pinned early, the head only late: neither knows about the other.
    job.pin(2000.0, vec![part(1, Kind::Right, hand(2.0), 26.0)], None);
    job.track(id);
    wait(&job);
    job.pin(14_000.0, vec![part(2, Kind::Head, head(14.0), 30.0)], None);
    assert_eq!(
        job.layout_at(1000.0).0.len(),
        2,
        "there at once, all through"
    );
    job.track(id);
    wait(&job);
    let mut wrong = Vec::new();
    for k in 0..34 {
        let t = 0.4 + k as f64 * 0.5;
        let l = job.layout_at(t * 1000.0).0;
        for (id, at, r) in [(1, hand(t), 32.0), (2, head(t), 38.0)] {
            let p = l.iter().find(|p| p.id == id).unwrap();
            let x = f64::from(p.rect[0] + p.rect[2] / 2.0) * W as f64;
            // In between it may be either way.
            let (inside, outside) = (
                at.0 > r && at.0 < W as f64 - r,
                at.0 < -r || at.0 > W as f64 + r,
            );
            // A moment to notice it is back.
            let settling = id == 1 && (10.5..12.0).contains(&t);
            if (outside && !p.gone) || (inside && !settling && (p.gone || (x - at.0).abs() > 25.0))
            {
                wrong.push((t, id, p.gone, x as i32, at.0 as i32));
            }
        }
    }
    eprintln!("wrong {wrong:?}");
    assert!(wrong.len() <= 2, "{wrong:?}");
    // Said by hand: it counts before tracking again, and after.
    let p = job.layout_at(16_000.0).0[0];
    job.set_presence(id, p, 15_000.0, Presence::Leaves);
    let gone = |t: f64| job.layout_at(t).0[0].gone;
    assert!(gone(17_000.0) && !gone(14_000.0));
    job.track(id);
    wait(&job);
    assert!(gone(17_000.0) && !gone(14_000.0));
    let b = job.build(28.0, None, false, false);
    assert!(!b.points[0].is_empty());
}

/// A stroking head and a still chest. Arms pass over the head, one stops on it and then moves
/// off, one covers half of it; something covers the chest and drifts away with it.
#[test]
fn parts_that_get_covered() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        return;
    }
    let dir = std::env::var("GALAXY_TRACK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("galaxy-track"));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("Cover.mp4");
    let tr = turns();
    let head = |t: f64| (150.0, 130.0 + 40.0 * (stroke(t, &tr) - 0.5));
    let chest = (350.0, 140.0);
    let ramp = |t: f64, a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
    // Arms (bars): centre x, centre y, half width, half height.
    let arms = |t: f64| -> Vec<(f64, f64, f64, f64, u32)> {
        let mut v = Vec::new();
        // Sweeps across in 1.2 s.
        if (4.0..6.0).contains(&t) {
            v.push((-60.0 + 420.0 * ramp(t, 4.0, 5.6), 135.0, 42.0, 90.0, 21));
        }
        // Comes in from above, stays on it for 1.5 s moving about, leaves to the right.
        if (9.0..13.5).contains(&t) {
            let x = 150.0 + 12.0 * (t * 5.0).sin() + 260.0 * ramp(t, 11.5, 13.0);
            v.push((x, -90.0 + 220.0 * ramp(t, 9.0, 10.0), 55.0, 85.0, 23));
        }
        // Lies over the left half of the head and slides up and down.
        if (16.0..20.0).contains(&t) {
            v.push((110.0, 135.0 + 30.0 * (t * 4.0).sin(), 38.0, 110.0, 25));
        }
        // Covers the chest, then drifts down and left.
        if (6.0..12.0).contains(&t) {
            let d = ramp(t, 8.0, 11.0);
            let x = 560.0 - 210.0 * ramp(t, 6.0, 7.0) - 40.0 * d;
            v.push((x, 140.0 + 240.0 * d, 60.0, 60.0, 27));
        }
        v
    };
    let mut ff = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gray"])
        .args(["-s", &format!("{W}x{H}"), "-r", "30", "-i", "pipe:0"])
        .args(["-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = ff.stdin.as_mut().unwrap();
    for f in 0..720 {
        let t = f as f64 / FPS;
        let (h, arms) = (head(t), arms(t));
        // The light changes slowly: looks are never quite the same.
        let light = 0.85 + 0.12 * (t * 0.7).sin();
        let img: Vec<u8> = (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f64, (i / W) as f64);
                for a in &arms {
                    if (x - a.0).abs() < a.2 && (y - a.1).abs() < a.3 {
                        return (noise((x - a.0) as f32 + 500.0, (y - a.1) as f32 + 500.0, a.4)
                            * light as f32) as u8;
                    }
                }
                for (c, r, seed) in [(h, 40.0, 5u32), (chest, 42.0, 7)] {
                    let (u, v) = (x - c.0, y - c.1);
                    if u * u + v * v < r * r {
                        // Skin turns and bends a little.
                        let k = 1.0 + 0.05 * (t * 1.3).sin();
                        return (noise((u * k) as f32 + 500.0, v as f32 + 500.0, seed)
                            * light as f32) as u8;
                    }
                }
                (noise(x as f32, y as f32, 1) * 0.7 * light as f32) as u8
            })
            .collect();
        pipe.write_all(&img).unwrap();
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    let part = |id, kind, lock, c: (f64, f64), r: f64| PartBox {
        id,
        kind,
        lock,
        gone: false,
        rect: [
            ((c.0 - r) / W as f64) as f32,
            ((c.1 - r) / H as f64) as f32,
            (2.0 * r / W as f64) as f32,
            (2.0 * r / H as f64) as f32,
        ],
        ..Default::default()
    };
    for lock in [Lock::Follow, Lock::Loose] {
        let job = Job::new(
            Params {
                video: video.clone(),
                cache: None,
                vr: None,
                aspect: W as f64 / H as f64,
                audio: false,
            },
            Arc::new(|_: &str, _: &str| {}),
        );
        job.prepare().unwrap();
        let id = job.view().sections[0].id;
        job.pin(
            2000.0,
            vec![
                part(1, Kind::Head, lock, head(2.0), 32.0),
                part(2, Kind::Chest, lock, chest, 32.0),
            ],
            None,
        );
        job.track(id);
        wait(&job);
        let mut off = [Vec::new(), Vec::new()];
        for k in 0..230 {
            let t = 0.5 + k as f64 * 0.1;
            let l = job.layout_at(t * 1000.0).0;
            for (i, at) in [head(t), chest].into_iter().enumerate() {
                let p = l.iter().find(|p| p.id == i as u32 + 1).unwrap();
                let c = (
                    f64::from(p.rect[0] + p.rect[2] / 2.0) * W as f64,
                    f64::from(p.rect[1] + p.rect[3] / 2.0) * H as f64,
                );
                let d = (c.0 - at.0).hypot(c.1 - at.1);
                // Covered, it can only be about right; seen, it must be right.
                let hidden = arms(t)
                    .iter()
                    .any(|a| (a.0 - at.0).abs() < a.2 + 44.0 && (a.1 - at.1).abs() < a.3 + 44.0);
                let after = [6.0, 13.5, 20.5]
                    .iter()
                    .any(|e| (0.0..0.6).contains(&(t - e)));
                let most = if hidden || after { 45.0 } else { 14.0 };
                if d > most || p.gone {
                    off[i].push((t, d as i32, p.gone));
                }
            }
        }
        eprintln!("{lock:?}: head off {:?}\n   chest off {:?}", off[0], off[1]);
        let b = job.build(28.0, None, false, false);
        let mut d = Drivers::default();
        d.axes[0].parts = vec![1];
        job.set_drivers(id, d);
        let h = job.build(28.0, None, false, false);
        let hit = |pts: &[Action], a: f64, b: f64| {
            let want: Vec<f64> = tr.iter().copied().filter(|t| *t > a && *t < b).collect();
            let n = want
                .iter()
                .filter(|t| {
                    pts.iter().any(|p| {
                        (p.at as f64 - **t * 1000.0).abs() < 110.0 && (p.pos - 50.0).abs() > 15.0
                    })
                })
                .count();
            (n, want.len())
        };
        let all = hit(&h.points[0], 0.8, 23.0);
        let missed: Vec<i32> = tr
            .iter()
            .filter(|t| **t > 0.8 && **t < 23.0)
            .filter(|t| {
                !h.points[0].iter().any(|p| {
                    (p.at as f64 - **t * 1000.0).abs() < 110.0 && (p.pos - 50.0).abs() > 15.0
                })
            })
            .map(|t| (t * 10.0) as i32)
            .collect();
        eprintln!("missed {missed:?}");
        eprintln!(
            "{lock:?}: strokes {all:?}, under the sweep {:?}, under the arm {:?}, both parts {:?}",
            hit(&h.points[0], 4.0, 6.0),
            hit(&h.points[0], 9.0, 13.0),
            hit(&b.points[0], 0.8, 23.0)
        );
        assert!(off[0].len() <= 3 && off[1].len() <= 3, "{lock:?}");
        assert!(all.0 * 100 >= all.1 * 80, "{lock:?}: {all:?}");
    }
}

/// The workflow: a handheld camera, a head stroking over the tip, a hand over the base, and a
/// second head that looks much the same close by for the tracker to go astray on.
#[test]
fn steering_the_tracker() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        return;
    }
    let dir = std::env::var("GALAXY_TRACK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("galaxy-track"));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("Steer.mp4");
    let tr = turns();
    let cam = |t: f64| {
        (
            9.0 * (t * 0.7).sin() + 2.0 * (t * 4.1).sin(),
            6.0 * (t * 0.5).cos(),
        )
    };
    let head = |t: f64| {
        let c = cam(t);
        (190.0 + c.0, 95.0 + 34.0 * (stroke(t, &tr) - 0.5) + c.1)
    };
    let tip = |t: f64| (190.0 + cam(t).0, 88.0 + cam(t).1);
    let base = |t: f64| (190.0 + cam(t).0, 205.0 + cam(t).1);
    let hand = |t: f64| (196.0 + cam(t).0, 180.0 + 22.0 * (t * 5.0).sin() + cam(t).1);
    let mut ff = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gray"])
        .args(["-s", &format!("{W}x{H}"), "-r", "30", "-i", "pipe:0"])
        .args(["-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = ff.stdin.as_mut().unwrap();
    for f in 0..720 {
        let t = f as f64 / FPS;
        let c = cam(t);
        let things = [
            (head(t), (34.0, 27.0), 5u32),
            (hand(t), (30.0, 20.0), 7),
            ((190.0 + c.0, 146.0 + c.1), (12.0, 64.0), 13),
            ((340.0 + c.0, 120.0 + c.1), (36.0, 30.0), 17),
        ];
        let img: Vec<u8> = (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f64, (i / W) as f64);
                for (m, r, seed) in things {
                    let (u, v) = (x - m.0, y - m.1);
                    if (u / r.0).powi(2) + (v / r.1).powi(2) < 1.0 {
                        return noise(u as f32 + 500.0, v as f32 + 500.0, seed) as u8;
                    }
                }
                (noise((x - c.0) as f32, (y - c.1) as f32, 1) * 0.7) as u8
            })
            .collect();
        pipe.write_all(&img).unwrap();
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    let part = |id, kind, lock, c: (f64, f64), w: f64, h: f64| PartBox {
        id,
        kind,
        lock,
        gone: false,
        rect: [
            ((c.0 - w / 2.0) / W as f64) as f32,
            ((c.1 - h / 2.0) / H as f64) as f32,
            (w / W as f64) as f32,
            (h / H as f64) as f32,
        ],
        ..Default::default()
    };
    let h_at = |t: f64| part(1, Kind::Head, Lock::Follow, head(t), 54.0, 44.0);
    let line = |t: f64| {
        vec![
            part(BASE, Kind::Base, Lock::Fixed, base(t), 40.0, 40.0),
            part(TIP, Kind::Tip, Lock::Fixed, tip(t), 40.0, 40.0),
        ]
    };
    let job = Job::new(
        Params {
            video,
            cache: None,
            vr: None,
            aspect: W as f64 / H as f64,
            audio: false,
        },
        Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}")),
    );
    job.prepare().unwrap();
    let id = job.view().sections[0].id;
    let place = |t: f64, part: u32| {
        let l = job.layout_at(t * 1000.0).0;
        let p = l.iter().find(|p| p.id == part).unwrap();
        (
            f64::from(p.rect[0] + p.rect[2] / 2.0) * W as f64,
            f64::from(p.rect[1] + p.rect[3] / 2.0) * H as f64,
        )
    };
    let off = |a: f64, b: f64, part: u32, at: &dyn Fn(f64) -> (f64, f64)| {
        let mut worst = 0.0f64;
        let mut t = a;
        while t < b {
            let (p, q) = (place(t, part), at(t));
            worst = worst.max((p.0 - q.0).hypot(p.1 - q.1));
            t += 0.1;
        }
        worst
    };
    // 1. Started on the wrong head, on purpose, and all of it tracked.
    let wrong = |t: f64| (340.0 + cam(t).0, 120.0 + cam(t).1);
    let mut first = line(1.0);
    first.push(part(1, Kind::Head, Lock::Follow, wrong(1.0), 54.0, 44.0));
    job.pin(1000.0, first, None);
    job.track(id);
    wait(&job);
    assert!(off(0.5, 23.5, 1, &wrong) < 12.0);
    let tips = off(0.5, 23.5, TIP, &tip).max(off(0.5, 23.5, BASE, &base));
    eprintln!("tip and base wander {tips:.1} px");
    // Two thirds of it are covered the whole time, and it isn't locked to the picture any more:
    // a little give, but it neither drifts nor goes along with the head or the hand.
    let mean = |part: u32, at: &dyn Fn(f64) -> (f64, f64)| {
        let all: Vec<f64> = (5..235)
            .map(|k| {
                let t = f64::from(k) * 0.1;
                let (p, q) = (place(t, part), at(t));
                (p.0 - q.0).hypot(p.1 - q.1)
            })
            .collect();
        all.iter().sum::<f64>() / all.len() as f64
    };
    let usual = mean(TIP, &tip).max(mean(BASE, &base));
    eprintln!("on the whole {usual:.1} px");
    assert!(usual < 9.0 && tips < 26.0, "{usual} {tips}");
    // Steps: following the head again by itself leaves base and tip exactly alone.
    let (b0, t0) = (place(7.3, BASE), place(15.2, TIP));
    job.confirm(id, BASE, true);
    job.confirm(id, 1, true);
    job.track_parts(id, &[1]);
    wait(&job);
    assert_eq!((b0, t0), (place(7.3, BASE), place(15.2, TIP)));
    // It is in front of the base, so that wants a look again.
    let stage = |p: u32| {
        let v = job.view();
        v.sections[0]
            .parts
            .iter()
            .find(|x| x.id == p)
            .unwrap()
            .stage
    };
    assert_eq!((stage(BASE), stage(1)), (Stage::Check, Stage::Open));
    let rev = job.view().sections[0].rev;
    job.track_parts(id, &[BASE, TIP]);
    wait(&job);
    let v = &job.view().sections[0];
    assert!(v.rev > rev && stage(BASE) == Stage::Open);
    job.remember(8000.0, 1, h_at(8.0).rect, 0.0, Vec::new().into(), false);
    assert_eq!(
        job.view().sections[0]
            .parts
            .iter()
            .find(|p| p.id == 1)
            .unwrap()
            .looks,
        [8000.0]
    );
    job.forget(8000.0, 1, false);
    // 2. One correction at 8 s: right from there to the end, untouched before.
    let before = place(5.0, 1);
    let undo = job.snap();
    job.pin(8000.0, vec![h_at(8.0)], None);
    assert!(job.carry(8000.0, 1));
    wait_idle(&job);
    let w = off(8.0, 23.5, 1, &head);
    eprintln!("after one correction: {w:.1} px");
    assert!(w < 16.0, "{w}");
    assert_eq!(before, place(5.0, 1));
    // 3. Another, in the middle, holds only as far as the next one.
    job.pin(16_000.0, vec![h_at(16.0)], None);
    job.pin(
        12_000.0,
        vec![part(1, Kind::Head, Lock::Follow, wrong(12.0), 54.0, 44.0)],
        None,
    );
    assert!(job.carry(12_000.0, 1));
    wait_idle(&job);
    assert!(off(16.1, 23.5, 1, &head) < 16.0 && off(8.0, 11.8, 1, &head) < 16.0);
    assert!(off(12.0, 13.5, 1, &wrong) < 16.0);
    // 4. A highlighted stretch again, after taking that away.
    job.unpin(12_000.0);
    assert!(job.retrack(10_000.0, 16_500.0));
    wait_idle(&job);
    let w = off(8.0, 23.5, 1, &head);
    eprintln!("after retracking a stretch: {w:.1} px");
    assert!(w < 16.0, "{w}");
    assert_eq!(job.view().sections.len(), 1, "a highlight is no section");
    // 5. Many good pins never make it worse.
    for k in 0..9 {
        let t = 8.7 + 1.55 * f64::from(k);
        job.pin(t * 1000.0, vec![h_at(t)], None);
    }
    job.retrack(8000.0, 23_900.0);
    wait_idle(&job);
    let more = off(8.0, 23.0, 1, &head);
    eprintln!("with nine more pins: {more:.1} px");
    assert!(more < w + 5.0, "{more} {w}");
    // 6. Undo all of it.
    let now = job.snap();
    assert!(job.restore(undo) && off(8.0, 23.5, 1, &wrong) < 12.0);
    assert!(job.restore(now) && off(8.0, 23.0, 1, &head) < 20.0);
    // 7. Live: it keeps just ahead of the player, stops, takes a correction and goes on.
    job.clear(id);
    let mut first = line(2.0);
    first.push(h_at(2.0));
    job.pin(2000.0, first, None);
    assert!(job.live(2000.0));
    std::thread::sleep(Duration::from_millis(1500));
    let v = job.view();
    let seen = v.sections[0].seen.last().copied().unwrap();
    assert!(v.live && seen[1] < 5000.0 && seen[1] > 2500.0, "{seen:?}");
    job.live_to(6000.0);
    std::thread::sleep(Duration::from_millis(1500));
    job.live_end();
    wait_idle(&job);
    let v = job.view();
    let seen = v.sections[0].seen.clone();
    assert!(
        !v.live && seen.len() == 1 && seen[0][1] > 5500.0 && seen[0][1] < 9000.0,
        "{seen:?}"
    );
    assert!(off(2.0, 6.0, 1, &head) < 16.0);
    job.pin(
        5000.0,
        vec![part(1, Kind::Head, Lock::Follow, wrong(5.0), 54.0, 44.0)],
        None,
    );
    job.live(5000.0);
    job.live_to(30_000.0);
    wait_idle(&job);
    assert!(off(2.0, 4.8, 1, &head) < 16.0 && off(5.1, 23.0, 1, &wrong) < 16.0);
    assert!(!job.build(28.0, None, false, false).points[0].is_empty());
    // 8. Doubts stay in the script; a rest doesn't.
    let n = |a: i64, b: i64| {
        job.build(28.0, None, false, false).points[0]
            .iter()
            .filter(|p| p.at > a && p.at < b && p.pos != 50.0)
            .count()
    };
    job.rest(2500.0, 4500.0, true);
    assert_eq!(n(2700, 4300), 0);
    job.rest(2500.0, 4500.0, false);
    assert!(n(2700, 4300) > 1);
}

fn wait_idle(job: &Job) {
    let t = Instant::now();
    std::thread::sleep(Duration::from_millis(60));
    while matches!(job.view().phase, Phase::Tracking | Phase::Cuts) {
        assert!(t.elapsed() < Duration::from_secs(90), "{:?}", job.view());
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// A head that turns and nods while it moves: what its dots say about that.
#[test]
fn a_head_turning_in_space() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        eprintln!("skipped: set GALAXY_TRACK_TEST=1");
        return;
    }
    let dir = std::env::temp_dir().join("galaxy-track");
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("Turn.mp4");
    const N: usize = 480;
    let yaw = |t: f64| 0.45 * (t * 2.1).sin();
    let nod = |t: f64| 0.3 * (t * 3.3).sin();
    let at = |t: f64| {
        (
            240.0 + 30.0 * (t * 1.1).sin(),
            135.0 + 14.0 * (t * 1.7).sin(),
        )
    };
    let (a, b, c) = (42.0f64, 58.0f64, 42.0f64);
    let mut ff = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "gray"])
        .args(["-s", &format!("{W}x{H}"), "-r", "30", "-i", "pipe:0"])
        .args(["-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p"])
        .arg(&video)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = ff.stdin.as_mut().unwrap();
    for f in 0..N {
        let t = f as f64 / FPS;
        let ((sy, cy), (sn, cn), m) = (yaw(t).sin_cos(), nod(t).sin_cos(), at(t));
        let img: Vec<u8> = (0..W * H)
            .map(|i| {
                let (u, v) = ((i % W) as f64 - m.0, (i / W) as f64 - m.1);
                // On the body, a point at depth z: p + z q.
                let on = |z: f64| {
                    let (x, w) = (u * cy - z * sy, u * sy + z * cy);
                    [x, v * cn + w * sn, -v * sn + w * cn]
                };
                let (p, q) = (on(0.0), on(1.0));
                let k = [a, b, c];
                let d: Vec<f64> = (0..3).map(|i| q[i] - p[i]).collect();
                let (mut x, mut y, mut z) = (0.0, 0.0, -1.0);
                for i in 0..3 {
                    let s = k[i] * k[i];
                    x += d[i] * d[i] / s;
                    y += 2.0 * p[i] * d[i] / s;
                    z += p[i] * p[i] / s;
                }
                let e = y * y - 4.0 * x * z;
                if e <= 0.0 {
                    return (noise((i % W) as f32, (i / W) as f32, 1) * 0.5) as u8;
                }
                let s = on((-y + e.sqrt()) / (2.0 * x));
                noise(s[0] as f32 * 1.6 + 300.0, s[1] as f32 * 1.6 + 300.0, 9) as u8
            })
            .collect();
        pipe.write_all(&img).unwrap();
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    let cache = dir.join("Turn.json");
    let _ = std::fs::remove_file(&cache);
    let job = Job::new(
        Params {
            video,
            cache: Some(cache.clone()),
            vr: None,
            aspect: W as f64 / H as f64,
            audio: false,
        },
        Arc::new(|l: &str, m: &str| eprintln!("{l}: {m}")),
    );
    job.prepare().unwrap();
    let id = job.view().sections[0].id;
    let m = at(0.0);
    let spots: Vec<[f32; 2]> = vec![
        [0.3, 0.35],
        [0.7, 0.35],
        [0.5, 0.5],
        [0.35, 0.7],
        [0.65, 0.7],
        [0.5, 0.25],
        [0.25, 0.5],
        [0.75, 0.5],
    ];
    let (w, h) = (2.0 * a, 2.0 * b);
    let head = PartBox {
        id: 1,
        kind: Kind::Head,
        lock: Lock::Follow,
        rect: [
            ((m.0 - a) / W as f64) as f32,
            ((m.1 - b) / H as f64) as f32,
            (w / W as f64) as f32,
            (h / H as f64) as f32,
        ],
        dots: spots.into(),
        ..Default::default()
    };
    job.pin(0.0, vec![head], None).unwrap();
    job.track(id);
    wait(&job);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    let body = &saved["sections"][0]["raw"]["bodies"][0];
    let turn = body["turn"].as_array().expect("its turns are known");
    let pairs = |k: usize, real: &dyn Fn(f64) -> f64| -> f64 {
        let v: Vec<(f64, f64)> = turn
            .iter()
            .enumerate()
            .skip(10)
            .map(|(i, t)| (t[k].as_f64().unwrap(), real(i as f64 / FPS)))
            .collect();
        let n = v.len() as f64;
        let (x, y) = (
            v.iter().map(|p| p.0).sum::<f64>() / n,
            v.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
        for p in &v {
            xy += (p.0 - x) * (p.1 - y);
            xx += (p.0 - x).powi(2);
            yy += (p.1 - y).powi(2);
        }
        eprintln!("turn {k}: as large as real x{:.2}", (xx / yy).sqrt());
        xy / (xx * yy).sqrt()
    };
    let (y, n) = (pairs(0, &yaw), pairs(1, &nod));
    eprintln!("in space: to the side {y:.2}, up and down {n:.2}");
    assert!(y > 0.6 && n > 0.6, "{y} {n}");
}

/// Boxes over the edges of the picture and quite past them: nothing breaks, and they stay there.
#[test]
fn boxes_past_the_edges() {
    if std::env::var("GALAXY_TRACK_TEST").is_err() {
        eprintln!("skipped: set GALAXY_TRACK_TEST=1");
        return;
    }
    let dir = std::env::temp_dir().join("galaxy-track");
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("Edges.mp4");
    let ok = Command::new(tool("ffmpeg"))
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("mandelbrot=size=480x270:rate=30:end_scale=2.5,format=yuv420p")
        .args(["-t", "4", "-c:v", "libx264"])
        .arg(&video)
        .status();
    assert!(ok.unwrap().success());
    let kinds = [
        (1, Kind::Head),
        (2, Kind::Right),
        (3, Kind::Hips),
        (4, Kind::Custom),
        (5, Kind::Belly),
        (BASE, Kind::Base),
        (TIP, Kind::Tip),
    ];
    for (x, y) in [
        (-0.1f32, 0.4f32),
        (0.92, 0.9),
        (0.4, 1.2),
        (-0.45, -0.4),
        (1.3, 0.2),
    ] {
        let job = Job::new(
            Params {
                video: video.clone(),
                cache: None,
                vr: None,
                aspect: 16.0 / 9.0,
                audio: false,
            },
            Arc::new(|_: &str, _: &str| {}),
        );
        job.prepare().unwrap();
        let id = job.view().sections[0].id;
        let parts: Vec<PartBox> = kinds
            .iter()
            .enumerate()
            .map(|(i, (id, kind))| PartBox {
                id: *id,
                kind: *kind,
                rect: [x + i as f32 * 0.01, y - i as f32 * 0.03, 0.2, 0.25],
                dots: vec![[0.3, 0.3], [0.7, 0.3], [0.5, 0.6], [0.4, 0.8]].into(),
                ..Default::default()
            })
            .collect();
        job.pin(0.0, parts.clone(), None).unwrap();
        job.pin(3000.0, parts.clone(), None).unwrap();
        job.track(id);
        wait(&job);
        for p in job.layout_at(0.0).0 {
            let want = parts.iter().find(|q| q.id == p.id).unwrap();
            assert!((p.rect[0] - want.rect[0]).abs() < 0.01 && !p.gone, "{p:?}");
        }
        if x == -0.1 {
            let base = job
                .layout_at(1500.0)
                .0
                .into_iter()
                .find(|p| p.id == BASE)
                .unwrap();
            assert!(!base.gone && base.rect[0] < 0.1, "{base:?}");
        }
    }
    // Points on frames right next to each other: each holds, and tracking again takes them up.
    let job = Job::new(
        Params {
            video,
            cache: None,
            vr: None,
            aspect: 16.0 / 9.0,
            audio: false,
        },
        Arc::new(|_: &str, _: &str| {}),
    );
    job.prepare().unwrap();
    let id = job.view().sections[0].id;
    let at = |x: f32| PartBox {
        id: 1,
        kind: Kind::Head,
        rect: [x, 0.3, 0.2, 0.25],
        ..Default::default()
    };
    job.pin(0.0, vec![at(0.3)], None).unwrap();
    job.track(id);
    wait(&job);
    let ms = |f: usize| f as f64 * 1000.0 / 30.0;
    for (f, x) in [(40, 0.35), (41, 0.36), (42, 0.37), (44, 0.4)] {
        job.pin(ms(f), vec![at(x)], None).unwrap();
        let r = job.layout_at(ms(f)).0[0].rect[0];
        assert!((r - x).abs() < 1e-4, "{f}: {r}");
    }
    assert!(job.redo(id, &[1]));
    wait_idle(&job);
    // One between two that are tracked already.
    job.pin(ms(43), vec![at(0.39)], None).unwrap();
    assert!(job.redo(id, &[1]));
    wait_idle(&job);
    let part = job.view().sections[0].parts[0].clone();
    assert!(part.fresh.is_empty(), "{:?}", part.fresh);
    for (f, x) in [(40, 0.35), (41, 0.36), (42, 0.37), (43, 0.39), (44, 0.4)] {
        let r = job.layout_at(ms(f)).0[0].rect[0];
        assert!((r - x).abs() < 1e-3, "{f}: {r}");
    }
}
