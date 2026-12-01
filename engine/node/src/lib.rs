//! Galaxis Funscriptor engine, loaded into Electron as a native Node module (NAPI-RS).
//!
//! Exposes: the engine version, script loading/lookup, TCode formatting, a simulated
//! device, and (Phase 1) embedded video playback.

mod library_js;
mod motion_js;
mod mpv;
mod player;
mod track_js;
mod video_view;

use galaxy_core::{funscript, sim, tcode};
use napi::bindgen_prelude::*;
use napi_derive::napi;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[napi]
pub fn version() -> String {
    galaxy_core::VERSION.to_string()
}

/// Summary of a loaded script, for the UI.
#[napi(object)]
pub struct ScriptInfo {
    pub axis: String,
    pub actions: u32,
    pub duration_ms: i64,
}

/// A script loaded into the engine. Created from JS with `new LoadedScript(path)`.
#[napi]
pub struct LoadedScript {
    inner: funscript::Script,
    axis: String,
}

#[napi]
impl LoadedScript {
    #[napi(constructor)]
    pub fn new(path: String) -> Result<Self> {
        let text = std::fs::read_to_string(&path)
            .map_err(|e| Error::from_reason(format!("can't read {path}: {e}")))?;
        let inner =
            funscript::Script::parse(&text).map_err(|e| Error::from_reason(e.to_string()))?;
        let file = PathBuf::from(&path)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        let axis = funscript::axis_suffix(&file)
            .unwrap_or("stroke")
            .to_string();
        Ok(LoadedScript { inner, axis })
    }

    #[napi]
    pub fn info(&self) -> ScriptInfo {
        ScriptInfo {
            axis: self.axis.clone(),
            actions: self.inner.actions.len() as u32,
            duration_ms: self.inner.duration_ms(),
        }
    }

    /// Position 0..100 at the given time in milliseconds.
    #[napi]
    pub fn position_at(&self, time_ms: f64) -> f64 {
        self.inner.position_at(time_ms)
    }
}

/// One TCode command, e.g. `tcodeCommand("stroke", 50)` → "L05000".
#[napi]
pub fn tcode_command(axis: String, position: f64, interval_ms: Option<u32>) -> Result<String> {
    let a = tcode::Axis::from_name(&axis)
        .ok_or_else(|| Error::from_reason(format!("unknown axis {axis}")))?;
    Ok(tcode::command(a, position, interval_ms))
}

/// Simulated device for testing without the SR6. Every line sent is appended to `logPath`.
#[napi]
pub struct SimulatedDevice {
    inner: sim::SimDevice,
}

#[napi]
impl SimulatedDevice {
    #[napi(constructor)]
    pub fn new(log_path: Option<String>) -> Result<Self> {
        let inner = sim::SimDevice::open(log_path.as_ref().map(PathBuf::from).as_deref())
            .map_err(|e| Error::from_reason(format!("can't open simulator log: {e}")))?;
        Ok(SimulatedDevice { inner })
    }

    #[napi]
    pub fn handshake(&self) -> Vec<String> {
        tcode::HANDSHAKE
            .iter()
            .filter_map(|r| self.inner.reply(r))
            .map(String::from)
            .collect()
    }

    #[napi]
    pub fn send(&mut self, time_ms: f64, line: String) -> Result<()> {
        self.inner
            .send(time_ms, &line)
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi]
    pub fn flush(&mut self) -> Result<()> {
        self.inner
            .flush()
            .map_err(|e| Error::from_reason(e.to_string()))
    }

    #[napi(getter)]
    pub fn lines_sent(&self) -> f64 {
        self.inner.lines_sent() as f64
    }
}

/// Whether libmpv can be loaded; returns the reason when it can't.
#[napi]
pub fn mpv_status() -> Option<String> {
    mpv::available().err()
}

#[napi(object)]
pub struct PlayerStateJs {
    pub path: Option<String>,
    pub loaded: bool,
    pub paused: bool,
    pub buffering: bool,
    pub seeking: bool,
    pub ended: bool,
    pub time: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub width: f64,
    pub height: f64,
    pub error: Option<String>,
}

#[napi(object)]
pub struct LogLine {
    pub level: String,
    pub message: String,
}

/// Video player drawing inside the app window, under the web page.
/// Created from the Electron main process with the window's native handle.
#[napi]
pub struct VideoPlayer {
    // Field order matters: the view stops rendering before mpv is destroyed.
    view: Option<video_view::VideoView>,
    pub(crate) player: Option<player::Player>,
    logs: Arc<Mutex<Vec<(String, String)>>>,
}

#[napi]
impl VideoPlayer {
    /// `windowHandle`: `BrowserWindow.getNativeWindowHandle()`.
    #[napi(constructor)]
    pub fn new(window_handle: Buffer) -> Result<Self> {
        let bytes: &[u8] = &window_handle;
        if bytes.len() < std::mem::size_of::<usize>() {
            return Err(Error::from_reason("window handle is too short"));
        }
        let mut raw = [0u8; std::mem::size_of::<usize>()];
        let n = raw.len();
        raw.copy_from_slice(&bytes[..n]);
        let ptr = usize::from_ne_bytes(raw);
        let logs: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let sink = logs.clone();
        let log: player::LogFn = Arc::new(move |level: &str, msg: &str| {
            let mut l = sink.lock().unwrap();
            if l.len() < 500 {
                l.push((level.to_string(), msg.to_string()));
            }
        });
        let player = player::Player::start(log).map_err(Error::from_reason)?;
        let view =
            video_view::VideoView::attach(ptr, player.mpv.clone()).map_err(Error::from_reason)?;
        Ok(VideoPlayer {
            player: Some(player),
            view: Some(view),
            logs,
        })
    }

    fn p(&self) -> Result<&player::Player> {
        self.player
            .as_ref()
            .ok_or_else(|| Error::from_reason("player was destroyed"))
    }

    /// Opens `path`, paused, starting at `startSeconds` (resume) or the beginning.
    #[napi]
    pub fn load(&self, path: String, start_seconds: Option<f64>) -> Result<()> {
        self.p()?.send(player::Cmd::Load(
            path,
            start_seconds.unwrap_or(0.0).max(0.0),
        ));
        Ok(())
    }

    #[napi]
    pub fn play(&self) -> Result<()> {
        self.p()?.send(player::Cmd::Play);
        Ok(())
    }

    #[napi]
    pub fn pause(&self) -> Result<()> {
        self.p()?.send(player::Cmd::Pause);
        Ok(())
    }

    /// Seek to `seconds` from the start.
    #[napi]
    pub fn seek(&self, seconds: f64) -> Result<()> {
        self.p()?.send(player::Cmd::SeekAbsolute(seconds));
        Ok(())
    }

    /// Seek by `seconds` (negative = back).
    #[napi]
    pub fn seek_by(&self, seconds: f64) -> Result<()> {
        self.p()?.send(player::Cmd::SeekRelative(seconds));
        Ok(())
    }

    #[napi]
    pub fn set_volume(&self, volume: f64) -> Result<()> {
        self.p()?.send(player::Cmd::Volume(volume));
        Ok(())
    }

    #[napi]
    pub fn set_muted(&self, muted: bool) -> Result<()> {
        self.p()?.send(player::Cmd::Mute(muted));
        Ok(())
    }

    /// Sets an mpv property (as text). Runs on the player thread like every other command.
    #[napi]
    pub fn set_property(&self, name: String, value: String) -> Result<()> {
        let moves = name.starts_with("video-") || name == "background-color";
        if let Some(v) = self.view.as_ref().filter(|_| name == "background-color") {
            v.set_background(&value);
        }
        self.p()?.send(player::Cmd::SetProperty(name, value));
        if let Some(v) = self.view.as_ref().filter(|_| moves) {
            v.nudge();
        }
        Ok(())
    }

    #[napi]
    pub fn stop(&self) -> Result<()> {
        self.p()?.send(player::Cmd::Stop);
        Ok(())
    }

    /// Where the video sits in the window, in CSS pixels from the page's top-left.
    #[napi]
    pub fn set_rect(&self, x: f64, y: f64, width: f64, height: f64, visible: bool) {
        if let Some(v) = &self.view {
            v.set_rect(video_view::Rect {
                x,
                y,
                width,
                height,
            });
            v.set_visible(visible);
        }
    }

    #[napi]
    pub fn state(&self) -> Result<PlayerStateJs> {
        let s = self.p()?.snapshot();
        Ok(PlayerStateJs {
            path: s.path,
            loaded: s.loaded,
            paused: s.paused,
            buffering: s.buffering,
            seeking: s.seeking,
            ended: s.ended,
            time: s.time,
            duration: s.duration,
            volume: s.volume,
            muted: s.muted,
            width: s.width,
            height: s.height,
            error: s.error,
        })
    }

    /// Log lines from mpv since the last call.
    #[napi]
    pub fn drain_log(&self) -> Vec<LogLine> {
        std::mem::take(&mut *self.logs.lock().unwrap())
            .into_iter()
            .map(|(level, message)| LogLine { level, message })
            .collect()
    }

    /// Stops mpv and removes the view. Call before the window closes.
    #[napi]
    pub fn destroy(&mut self) {
        if let Some(v) = &self.view {
            v.shutdown();
        }
        self.player = None;
        self.view = None;
    }
}

#[napi(object)]
pub struct VrFormatJs {
    /// "180" | "360" | "fisheye"
    pub projection: String,
    /// "mono" | "sbs" | "tb"
    pub stereo: String,
    pub lens_fov: f64,
}

/// VR layout guessed from a file name and picture size; null for a normal 2D video.
#[napi]
pub fn vr_format(file_name: String, width: u32, height: u32) -> Option<VrFormatJs> {
    galaxy_core::vr::detect(&file_name, width, height).map(|f| VrFormatJs {
        projection: f.projection.name().into(),
        stereo: f.stereo.name().into(),
        lens_fov: f.lens_fov,
    })
}
