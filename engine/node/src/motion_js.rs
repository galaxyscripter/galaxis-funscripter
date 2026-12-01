//! The motion engine as seen from Electron: device connection, scripts, limits, status.

use crate::player::PlayerMedia;
use crate::VideoPlayer;
use galaxy_core::device::{self, SerialDevice, SimOutput};
use galaxy_core::engine::{Engine, LogFn, MediaSource, MediaStatus, Source};
use galaxy_core::generate::{self, Rule};
use galaxy_core::motion::{AxisLimits, FeelAxis, Nudge, AXES};
use galaxy_core::scripts;
use galaxy_core::shaping::{AxisFix, Curve, Shaping};
use galaxy_core::tcode::Axis;
use napi::bindgen_prelude::*;
use napi::{Env, Task};
use napi_derive::napi;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[napi(object)]
pub struct PortJs {
    pub name: String,
    pub label: String,
    pub usb: bool,
}

/// Serial ports that could be the SR6, USB ports first.
#[napi]
pub fn list_ports() -> Vec<PortJs> {
    device::list_ports()
        .into_iter()
        .map(|p| PortJs {
            name: p.name,
            label: p.label,
            usb: p.usb,
        })
        .collect()
}

#[napi(object)]
pub struct DeviceInfoJs {
    pub name: String,
    pub tcode: String,
    pub axes: Vec<String>,
    pub raw: Vec<String>,
}

fn info_js(i: &device::DeviceInfo) -> DeviceInfoJs {
    DeviceInfoJs {
        name: i.name.clone(),
        tcode: i.tcode.clone(),
        axes: i.axes.iter().map(|a| a.name().to_string()).collect(),
        raw: i.raw.clone(),
    }
}

#[napi(object)]
pub struct AxisLimitsJs {
    pub axis: String,
    pub min: f64,
    pub max: f64,
    pub speed_cap: f64,
    pub invert: bool,
}

#[napi(object)]
pub struct ShapingJs {
    /// "linear" | "smooth" | "ease"
    pub curve: String,
    /// Smoothing window per axis, AXES order, ms.
    pub windows: Vec<f64>,
    pub turn_ms: f64,
    pub micro: f64,
    pub human_ms: f64,
    pub human_depth: f64,
    pub soft: bool,
    /// Speed cap, %/s; 0 = the device's own.
    pub max_speed: f64,
    /// Acceleration limit, %/s²; 0 = none.
    pub accel: f64,
}

#[napi(object)]
pub struct FeelAxisJs {
    pub lo: f64,
    pub hi: f64,
    pub gain: f64,
    /// %/s; 0 = the device's own.
    pub speed: f64,
    pub invert: bool,
}

#[napi(object)]
pub struct AxisFixJs {
    pub sensitivity: f64,
    pub lo: f64,
    pub hi: f64,
    pub invert: bool,
    pub offset_ms: f64,
}

#[napi(object)]
pub struct NudgeJs {
    pub length: f64,
    pub depth: f64,
    pub extra: f64,
    pub speed: f64,
    pub window_ms: f64,
}

#[napi(object)]
pub struct CompareJs {
    pub written: Vec<f64>,
    pub played: Vec<f64>,
    /// Presets and ranges applied, device units.
    pub asked: Vec<f64>,
    /// What the device really does: speed and acceleration limits too.
    pub sent: Vec<f64>,
}

#[napi(object)]
pub struct RangeJs {
    pub min: f64,
    pub max: f64,
}

#[napi(object)]
pub struct PreviewJs {
    pub axis: String,
    /// Device position (0–100) at evenly spaced times.
    pub positions: Vec<f64>,
}

#[napi(object)]
pub struct GenRuleJs {
    pub axis: String,
    pub intensity: f64,
    pub smoothing: f64,
}

#[napi(object)]
pub struct GenAxisJs {
    pub axis: String,
    pub points: u32,
    /// Where Export would write it.
    pub path: String,
    /// That file already exists (Export replaces it).
    pub exists: bool,
}

#[napi(object)]
pub struct GapJs {
    pub axis: String,
    pub count: u32,
    pub ms: f64,
}

#[napi(object)]
pub struct ScriptJs {
    pub axis: String,
    pub file: String,
    pub actions: u32,
    pub duration_ms: f64,
}

#[napi(object)]
pub struct ScriptsJs {
    pub scripts: Vec<ScriptJs>,
    pub errors: Vec<String>,
}

#[napi(object)]
pub struct MotionStatusJs {
    /// disconnected | homing | waiting | playing | resting | stalled | testing | stopped
    pub phase: String,
    pub device: Option<String>,
    pub info: DeviceInfoJs,
    pub armed: bool,
    /// Device position per axis (0–100), keyed by axis name order: stroke surge sway twist roll pitch vibe suction.
    pub positions: Vec<f64>,
    pub lines_sent: f64,
    pub last_line: String,
    pub error: Option<String>,
    pub stalls: f64,
    pub delay_ms: f64,
    pub limits: Vec<AxisLimitsJs>,
    pub motion_paused: bool,
    pub count_in_left: f64,
    pub script_axes: Vec<String>,
}

fn axis(name: &str) -> Result<Axis> {
    Axis::from_name(name).ok_or_else(|| Error::from_reason(format!("unknown axis {name}")))
}

/// Media source used when there is no video player (engine tests, simulated-only runs).
struct NoMedia;
impl MediaSource for NoMedia {
    fn status(&self) -> MediaStatus {
        MediaStatus::default()
    }
}

#[napi]
pub struct MotionEngine {
    pub(crate) engine: Arc<Engine>,
    logs: Arc<Mutex<Vec<(String, String)>>>,
}

#[napi]
impl MotionEngine {
    /// Follows `player`'s video. Without a player the engine still runs (test sliders only).
    #[napi(constructor)]
    pub fn new(player: Option<&VideoPlayer>) -> Self {
        let logs: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let sink = logs.clone();
        let log: LogFn = Arc::new(move |level: &str, msg: &str| {
            let mut l = sink.lock().unwrap();
            if l.len() < 1000 {
                l.push((level.to_string(), msg.to_string()));
            }
        });
        let media: Arc<dyn MediaSource> = match player.and_then(|p| p.player.as_ref()) {
            Some(p) => Arc::new(PlayerMedia(p.state.clone())),
            None => Arc::new(NoMedia),
        };
        MotionEngine {
            engine: Arc::new(Engine::start(media, log)),
            logs,
        }
    }

    /// Connects the simulated SR6; every command is appended to `logPath`.
    #[napi]
    pub fn connect_simulated(&self, log_path: Option<String>) -> Result<DeviceInfoJs> {
        let (dev, info) = SimOutput::open(log_path.as_deref().map(Path::new))
            .map_err(|e| Error::from_reason(format!("simulator: {e}")))?;
        let js = info_js(&info);
        self.engine.connect(Box::new(dev), info);
        Ok(js)
    }

    /// Opens `port` and runs the TCode handshake (takes 1–3 s: the SR6 restarts when opened).
    #[napi(ts_return_type = "Promise<DeviceInfoJs>")]
    pub fn connect_serial(&self, port: String, log_path: Option<String>) -> AsyncTask<ConnectTask> {
        AsyncTask::new(ConnectTask {
            port,
            log_path,
            engine: self.engine.clone(),
        })
    }

    #[napi]
    pub fn disconnect(&self) {
        self.engine.with(|s| s.disconnect(None));
    }

    /// Emergency stop: DSTOP to the device, then disconnect.
    #[napi]
    pub fn estop(&self) {
        self.engine.with(|s| s.estop());
    }

    /// Finds and loads the scripts beside `videoPath`.
    #[napi]
    pub fn load_scripts_for(&self, video_path: String) -> ScriptsJs {
        let set = scripts::load_for_video(&PathBuf::from(&video_path));
        let js = ScriptsJs {
            scripts: set
                .scripts
                .iter()
                .map(|s| ScriptJs {
                    axis: s.axis.name().into(),
                    file: s
                        .path
                        .file_name()
                        .map(|f| f.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    actions: s.script.actions.len() as u32,
                    duration_ms: s.script.duration_ms() as f64,
                })
                .collect(),
            errors: set.errors.clone(),
        };
        self.engine.with(|s| s.set_scripts(set));
        js
    }

    /// Where each axis comes from ("file" | "tracked" | "generated" | "off", AXES order), what
    /// to generate from the stroke, and how long a gap must be to be filled.
    #[napi]
    pub fn set_sources(
        &self,
        sources: Vec<String>,
        rules: Vec<GenRuleJs>,
        gap_ms: f64,
    ) -> Result<()> {
        let mut src = [Source::File; AXES];
        for (d, s) in src.iter_mut().zip(&sources) {
            *d = match s.as_str() {
                "tracked" => Source::Tracked,
                "generated" => Source::Generated,
                "off" => Source::Off,
                _ => Source::File,
            };
        }
        let mut r = [None; AXES];
        for g in &rules {
            r[axis(&g.axis)? as usize] = Some(Rule {
                intensity: g.intensity,
                smoothing: g.smoothing,
            });
        }
        self.engine.with(|s| s.set_sources(src, r, gap_ms));
        Ok(())
    }

    /// What Export would write: the axes that are generated or have filled gaps.
    #[napi]
    pub fn generated(&self) -> Vec<GenAxisJs> {
        self.engine
            .with(|s| s.generated())
            .into_iter()
            .map(|g| {
                let path = export_path(&g.path, g.axis);
                GenAxisJs {
                    axis: g.axis.name().into(),
                    points: g.script.actions.len() as u32,
                    exists: Path::new(&path).exists(),
                    path,
                }
            })
            .collect()
    }

    /// Long gaps per axis while the stroke carries on.
    #[napi]
    pub fn gaps(&self) -> Vec<GapJs> {
        self.engine
            .with(|s| s.gaps())
            .into_iter()
            .map(|(a, count, ms)| GapJs {
                axis: a.name().into(),
                count: count as u32,
                ms: ms as f64,
            })
            .collect()
    }

    /// Writes the generated axes as standard per-axis funscripts beside the video (replacing
    /// files of the same name), simplified to within `tolerance` % (0 = every point).
    /// Returns the files written.
    #[napi]
    pub fn export_generated(&self, tolerance: f64) -> Result<Vec<String>> {
        let jobs: Vec<(String, String)> = self.engine.with(|s| {
            s.generated()
                .iter()
                .map(|g| {
                    let actions = generate::simplify(&g.script.actions, tolerance);
                    (
                        export_path(&g.path, g.axis),
                        generate::to_funscript(&actions),
                    )
                })
                .collect()
        });
        let mut written = Vec::new();
        for (path, body) in jobs {
            // Write then rename: never a half-written script beside the video.
            let tmp = format!("{path}.tmp");
            std::fs::write(&tmp, body)
                .and_then(|_| std::fs::rename(&tmp, &path))
                .map_err(|e| {
                    let _ = std::fs::remove_file(&tmp);
                    Error::from_reason(format!("couldn't write {path}: {e}"))
                })?;
            written.push(path);
        }
        Ok(written)
    }

    #[napi]
    pub fn clear_scripts(&self) {
        self.engine.with(|s| s.set_scripts(Default::default()));
    }

    #[napi]
    pub fn set_limits(
        &self,
        axis_name: String,
        min: f64,
        max: f64,
        speed_cap: f64,
        invert: Option<bool>,
    ) -> Result<()> {
        let a = axis(&axis_name)?;
        self.engine.with(|s| {
            s.set_limits(
                a,
                AxisLimits {
                    min,
                    max,
                    speed_cap,
                    invert: invert.unwrap_or(false),
                },
            )
        });
        Ok(())
    }

    /// The device's safe range, all axes at once.
    #[napi]
    pub fn set_device(&self, limits: Vec<AxisLimitsJs>, blend_ms: f64) -> Result<()> {
        let mut next = self.engine.with(|s| s.status().limits);
        for l in &limits {
            next[axis(&l.axis)? as usize] = AxisLimits {
                min: l.min,
                max: l.max,
                speed_cap: l.speed_cap,
                invert: l.invert,
            };
        }
        self.engine.with(|s| s.set_device(next, blend_ms));
        Ok(())
    }

    /// Switches the feel preset (AXES order), blending over `blendMs`.
    #[napi]
    pub fn set_feel(&self, axes: Vec<FeelAxisJs>, blend_ms: f64) {
        let mut f = [FeelAxis::default(); AXES];
        for (d, s) in f.iter_mut().zip(axes) {
            *d = FeelAxis {
                lo: s.lo,
                hi: s.hi,
                gain: s.gain,
                speed: s.speed,
                invert: s.invert,
            };
        }
        self.engine.with(|s| s.set_feel(f, blend_ms));
    }

    /// Smoothing preset, crossfading over `blendMs`.
    #[napi]
    pub fn set_shaping(&self, shaping: ShapingJs, blend_ms: f64) {
        let mut window_ms = [0.0; AXES];
        for (d, v) in window_ms.iter_mut().zip(shaping.windows) {
            *d = v;
        }
        let s = Shaping {
            curve: match shaping.curve.as_str() {
                "smooth" => Curve::Smooth,
                "ease" => Curve::Ease,
                _ => Curve::Linear,
            },
            window_ms,
            turn_ms: shaping.turn_ms,
            micro: shaping.micro,
            human_ms: shaping.human_ms,
            human_depth: shaping.human_depth,
            soft: shaping.soft,
        };
        self.engine
            .with(|st| st.set_shaping(s, shaping.max_speed, shaping.accel, blend_ms));
    }

    /// Per-video script fixes (AXES order).
    #[napi]
    pub fn set_fixes(&self, fixes: Vec<AxisFixJs>) {
        let mut f = [AxisFix::default(); AXES];
        for (d, s) in f.iter_mut().zip(fixes) {
            *d = AxisFix {
                sensitivity: s.sensitivity,
                lo: s.lo,
                hi: s.hi,
                invert: s.invert,
                offset_ms: s.offset_ms,
            };
        }
        self.engine.with(|s| s.set_fixes(f));
    }

    /// Live nudges.
    #[napi]
    pub fn set_nudge(&self, n: NudgeJs) {
        self.engine.with(|s| {
            s.set_nudge(
                Nudge {
                    length: n.length,
                    depth: n.depth,
                    extra: n.extra,
                    speed: n.speed,
                },
                n.window_ms,
            )
        });
    }

    /// Safe-start speed (%/s), stall watchdog (ms) and output rate (Hz).
    #[napi]
    pub fn set_safety(&self, start_speed: f64, watchdog_ms: f64, rate_hz: f64) {
        self.engine.with(|s| {
            s.set_safety(start_speed, watchdog_ms);
            s.set_rate(rate_hz);
        });
    }

    /// The script as written and as played (0–100) between two script times.
    #[napi]
    pub fn compare(
        &self,
        axis_name: String,
        from_ms: f64,
        to_ms: f64,
        points: u32,
    ) -> Result<Option<CompareJs>> {
        let a = axis(&axis_name)?;
        Ok(self
            .engine
            .with(|s| {
                let n = points as usize;
                s.compare(a, from_ms, to_ms, n)
                    .map(|c| (c, s.trace(a, from_ms, to_ms, n).unwrap_or_default()))
            })
            .map(|((written, played), (asked, sent))| CompareJs {
                written,
                played,
                asked,
                sent,
            }))
    }

    /// The range the presets and nudges leave each axis (AXES order), in device units.
    #[napi]
    pub fn ranges(&self) -> Vec<RangeJs> {
        self.engine
            .with(|s| s.ranges())
            .into_iter()
            .map(|(min, max)| RangeJs { min, max })
            .collect()
    }

    /// Acceleration limit in %/s²; 0 turns it off.
    #[napi]
    pub fn set_accel(&self, accel: f64) {
        self.engine.with(|s| s.set_accel(accel));
    }

    /// What each scripted axis is asked to do between script times `fromMs` and `toMs`.
    #[napi]
    pub fn preview(&self, from_ms: f64, to_ms: f64, points: u32) -> Vec<PreviewJs> {
        self.engine
            .with(|s| s.preview(from_ms, to_ms, points as usize))
            .into_iter()
            .map(|(a, positions)| PreviewJs {
                axis: a.name().into(),
                positions,
            })
            .collect()
    }

    /// Global delay in ms; positive = the device acts later than the video.
    #[napi]
    pub fn set_delay(&self, ms: f64) {
        self.engine.with(|s| s.set_delay(ms));
    }

    /// Test slider: a position moves the axis there while paused; null releases it.
    #[napi]
    pub fn test_axis(&self, axis_name: String, position: Option<f64>) -> Result<()> {
        let a = axis(&axis_name)?;
        self.engine.with(|s| s.set_test(a, position));
        Ok(())
    }

    /// Pauses motion while the video plays on (the device eases to centre), or resumes it.
    #[napi]
    pub fn set_motion_paused(&self, on: bool) {
        self.engine.with(|s| s.set_motion_paused(on));
    }

    /// Hold position when the video is paused; wait `countInMs` after play before moving.
    #[napi]
    pub fn set_playback(&self, hold_when_paused: bool, count_in_ms: f64) {
        self.engine
            .with(|s| s.set_playback(hold_when_paused, count_in_ms));
    }

    /// Script speed over the video in `bins` slices, 0–1 each. Empty without a script.
    #[napi]
    pub fn heatmap(&self, duration_ms: f64, bins: u32) -> Vec<f64> {
        self.engine.with(|s| s.heatmap(duration_ms, bins as usize))
    }

    #[napi]
    pub fn status(&self) -> MotionStatusJs {
        let st = self.engine.with(|s| s.status());
        MotionStatusJs {
            phase: st.phase.name().into(),
            device: st.device,
            info: info_js(&st.info),
            armed: st.armed,
            positions: st.positions.to_vec(),
            lines_sent: st.lines_sent as f64,
            last_line: st.last_line,
            error: st.error,
            stalls: st.stalls as f64,
            delay_ms: st.delay_ms,
            limits: Axis::ALL
                .iter()
                .map(|a| {
                    let l = st.limits[*a as usize];
                    AxisLimitsJs {
                        axis: a.name().into(),
                        min: l.min,
                        max: l.max,
                        speed_cap: l.speed_cap,
                        invert: l.invert,
                    }
                })
                .collect(),
            motion_paused: st.motion_paused,
            count_in_left: st.count_in_left,
            script_axes: st
                .script_axes
                .iter()
                .map(|a| a.name().to_string())
                .collect(),
        }
    }

    #[napi]
    pub fn drain_log(&self) -> Vec<crate::LogLine> {
        std::mem::take(&mut *self.logs.lock().unwrap())
            .into_iter()
            .map(|(level, message)| crate::LogLine { level, message })
            .collect()
    }
}

pub struct ConnectTask {
    port: String,
    log_path: Option<String>,
    engine: Arc<Engine>,
}

impl Task for ConnectTask {
    type Output = device::DeviceInfo;
    type JsValue = DeviceInfoJs;

    fn compute(&mut self) -> Result<Self::Output> {
        // Release any current device first so the port isn't held twice.
        self.engine.with(|s| s.disconnect(None));
        let (mut dev, info) = SerialDevice::connect(&self.port).map_err(Error::from_reason)?;
        if let Some(p) = &self.log_path {
            dev.record(std::path::Path::new(p), &info);
        }
        self.engine.connect(Box::new(dev), info.clone());
        Ok(info)
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(info_js(&output))
    }
}

/// `…/Video.funscript` → `…/Video.twist.funscript`.
fn export_path(stroke: &Path, axis: Axis) -> String {
    let name = stroke
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name
        .strip_suffix(".funscript")
        .or_else(|| name.strip_suffix(".Funscript"))
        .unwrap_or(&name);
    let suffix = match axis {
        Axis::Vibe => "vib",
        a => a.name(),
    };
    stroke
        .with_file_name(format!("{stem}.{suffix}.funscript"))
        .to_string_lossy()
        .into_owned()
}
