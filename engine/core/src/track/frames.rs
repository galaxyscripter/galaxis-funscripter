//! Small greyscale frames from a video, decoded by ffmpeg (hardware decoding on Mac).

use crate::media::tool;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

/// Flattening a VR video to the view the boxes were drawn on.
#[derive(Debug, Clone, PartialEq)]
pub struct VrDecode {
    /// "180" | "360" | "fisheye"
    pub projection: String,
    /// "sbs" | "tb" | "mono"
    pub stereo: String,
    pub lens_fov: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub fov: f64,
}

#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub path: PathBuf,
    pub duration_ms: f64,
    pub fps: f64,
    pub w: usize,
    pub h: usize,
    ten_bit: bool,
    hardware: bool,
    /// Dropping frames nothing else depends on still leaves about 30 a second (50/60 fps video).
    thin: bool,
}

impl VideoInfo {
    pub fn probe(path: &Path) -> Result<VideoInfo, String> {
        let out = Command::new(tool("ffprobe"))
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height,avg_frame_rate,pix_fmt:format=duration",
                "-of",
                "json",
            ])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("couldn't run ffprobe: {e}"))?;
        let v: serde_json::Value =
            serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
        let s = &v["streams"][0];
        let rate = s["avg_frame_rate"].as_str().unwrap_or("30/1");
        let (a, b) = rate.split_once('/').unwrap_or((rate, "1"));
        let fps = a.parse::<f64>().unwrap_or(30.0) / b.parse::<f64>().unwrap_or(1.0).max(1.0);
        let mut info = VideoInfo {
            path: path.to_path_buf(),
            duration_ms: v["format"]["duration"]
                .as_str()
                .and_then(|d| d.parse::<f64>().ok())
                .unwrap_or(0.0)
                * 1000.0,
            // 30 fps is plenty to follow; more only costs time.
            fps: if fps.is_finite() && fps >= 5.0 {
                fps.min(30.0)
            } else {
                30.0
            },
            w: s["width"].as_u64().unwrap_or(0) as usize,
            h: s["height"].as_u64().unwrap_or(0) as usize,
            ten_bit: s["pix_fmt"].as_str().unwrap_or("").contains("10"),
            hardware: cfg!(target_os = "macos"),
            thin: false,
        };
        if info.w == 0 || info.h == 0 || info.duration_ms <= 0.0 {
            return Err("no video in this file".into());
        }
        // Hardware decoding where it works; some files and filters don't take it.
        if info.hardware
            && Frames::open(&info, 0.0, 64, 36, None, false)
                .ok()
                .and_then(|mut f| f.next_frame())
                .is_none()
        {
            info.hardware = false;
        }
        if fps > 45.0 {
            let at = (info.duration_ms * 0.4 / 1000.0).max(0.0);
            let out = Command::new(tool("ffmpeg"))
                .args(["-v", "error", "-nostdin", "-skip_frame", "noref"])
                .args(if info.hardware {
                    &["-hwaccel", "videotoolbox"][..]
                } else {
                    &[]
                })
                .args(["-ss", &format!("{at:.2}"), "-t", "3", "-i"])
                .arg(path)
                .args([
                    "-vf",
                    "scale=16:16",
                    "-an",
                    "-fps_mode",
                    "passthrough",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "gray",
                    "pipe:1",
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output();
            info.thin = out.is_ok_and(|o| o.stdout.len() / 256 >= 80);
        }
        Ok(info)
    }

    /// Working size for `width` pixels across.
    pub fn size_for(&self, width: usize, aspect: f64) -> (usize, usize) {
        let h = (width as f64 / aspect / 2.0).round() as usize * 2;
        (width, h.clamp(64, 480))
    }
}

/// ffmpeg reading `info` from `start_ms`, hardware-decoded where that works.
fn input(info: &VideoInfo, start_ms: f64) -> Command {
    let mut cmd = Command::new(tool("ffmpeg"));
    cmd.args(["-v", "error", "-nostdin"]);
    if info.thin {
        cmd.args(["-skip_frame", "noref"]);
    }
    if info.hardware {
        cmd.args([
            "-hwaccel",
            "videotoolbox",
            "-hwaccel_output_format",
            "videotoolbox_vld",
        ]);
    }
    cmd.args(["-ss", &format!("{:.3}", (start_ms / 1000.0).max(0.0))]);
    cmd.arg("-i").arg(&info.path);
    cmd
}

/// Filters from the video's frames to `w`×`h` grey ones.
fn graph(info: &VideoInfo, w: usize, h: usize, vr: Option<&VrDecode>, both_eyes: bool) -> String {
    // VR keeps more pixels before flattening, so the view isn't blurred.
    let (sw, sh) = match vr {
        None => (w, h),
        Some(_) => {
            let k = (2560.0 / info.w as f64).min(1.0);
            (
                ((info.w as f64 * k) / 2.0) as usize * 2,
                ((info.h as f64 * k) / 2.0) as usize * 2,
            )
        }
    };
    let download = if info.ten_bit { "p010le" } else { "nv12" };
    let mut f = format!("fps={:.4}", info.fps);
    if info.hardware {
        f += &format!(",scale_vt=w={sw}:h={sh},hwdownload,format={download}");
    } else {
        f += &format!(",scale={sw}:{sh}:flags=area");
    }
    f += ",format=gray";
    let Some(v) = vr else { return f };
    let input = match v.projection.as_str() {
        "360" => "e".to_string(),
        "fisheye" => format!("fisheye:ih_fov={0}:iv_fov={0}", v.lens_fov),
        _ => "hequirect".to_string(),
    };
    let aspect = w as f64 / h as f64;
    let vfov = 2.0
        * ((v.fov.to_radians() / 2.0).tan() / aspect)
            .atan()
            .to_degrees();
    let flat = format!(
        "v360=input={input}:output=flat:yaw={:.3}:pitch={:.3}:h_fov={:.3}:v_fov={vfov:.3}:w={w}:h={h}:interp=linear,format=gray",
        v.yaw, v.pitch, v.fov
    );
    let (left, right) = match v.stereo.as_str() {
        "sbs" => ("crop=iw/2:ih:0:0,", "crop=iw/2:ih:iw/2:0,"),
        "tb" => ("crop=iw:ih/2:0:0,", "crop=iw:ih/2:0:ih/2,"),
        _ => ("", ""),
    };
    if both_eyes {
        format!("{f},split[a][b];[a]{left}{flat}[l];[b]{right}{flat}[r];[l][r]vstack")
    } else {
        format!("{f},{left}{flat}")
    }
}

/// Reads the whole video once: small frames for finding cuts come back here, and the frames
/// motion is followed on go to `proxy`, so heavy videos are only decoded once.
pub fn first_pass(
    info: &VideoInfo,
    proxy: &Path,
    (w, h): (usize, usize),
    (cw, ch): (usize, usize),
    vr: Option<&VrDecode>,
    both_eyes: bool,
) -> Result<Frames, String> {
    let top = if vr.is_some() && both_eyes {
        "crop=iw:ih/2:0:0,"
    } else {
        ""
    };
    let g = format!(
        "[0:v]{},split[p][q];[p]{top}scale={cw}:{ch}:flags=area,format=gray[small];[q]format=yuv420p[big]",
        graph(info, w, h, vr, both_eyes)
    );
    let mut cmd = input(info, 0.0);
    cmd.args(["-filter_complex", &g, "-an", "-sn"])
        .args([
            "-map", "[small]", "-f", "rawvideo", "-pix_fmt", "gray", "pipe:1",
        ])
        .args([
            "-map",
            "[big]",
            "-c:v",
            // ffmpeg's own, so it is everywhere; at its best it is as true to the picture as what was used before (x264).
            "mpeg4",
            "-q:v",
            "1",
            "-qmin",
            "1",
            "-g",
            "30",
            "-bf",
            "0",
            "-y",
        ])
        .arg(proxy);
    Frames::spawn(cmd, cw * ch)
}

/// Frames from one position onwards, at `info.fps`.
pub struct Frames {
    child: Child,
    out: ChildStdout,
    size: usize,
}

impl Frames {
    /// `both_eyes`: VR only; each frame is the left eye's view above the right eye's.
    pub fn open(
        info: &VideoInfo,
        start_ms: f64,
        w: usize,
        h: usize,
        vr: Option<&VrDecode>,
        both_eyes: bool,
    ) -> Result<Frames, String> {
        let mut cmd = input(info, start_ms);
        cmd.args(["-vf", &graph(info, w, h, vr, both_eyes)])
            .args(["-an", "-sn", "-f", "rawvideo", "-pix_fmt", "gray", "pipe:1"]);
        let eyes = if vr.is_some() && both_eyes { 2 } else { 1 };
        Frames::spawn(cmd, w * h * eyes)
    }

    /// Ready-made frames from the first pass.
    pub fn from_proxy(
        proxy: &Path,
        fps: f64,
        start_frame: usize,
        size: usize,
    ) -> Result<Frames, String> {
        let mut cmd = Command::new(tool("ffmpeg"));
        cmd.args(["-v", "error", "-nostdin"])
            // Half a frame early: rounding can't skip the frame that is wanted.
            .args([
                "-ss",
                &format!("{:.4}", ((start_frame as f64 - 0.5) / fps).max(0.0)),
                "-i",
            ])
            .arg(proxy)
            .args([
                "-fps_mode",
                "passthrough",
                "-an",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "gray",
                "pipe:1",
            ]);
        Frames::spawn(cmd, size)
    }

    fn spawn(mut cmd: Command, size: usize) -> Result<Frames, String> {
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("couldn't run ffmpeg: {e}"))?;
        let out = child.stdout.take().ok_or("no output from ffmpeg")?;
        Ok(Frames { child, out, size })
    }

    /// Reads to the end; true when ffmpeg finished without trouble.
    pub fn finished(&mut self) -> bool {
        self.child.wait().is_ok_and(|s| s.success())
    }

    pub fn next_frame(&mut self) -> Option<Vec<u8>> {
        let mut buf = vec![0; self.size];
        self.out.read_exact(&mut buf).ok()?;
        Some(buf)
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
