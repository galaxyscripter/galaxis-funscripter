//! Video playback with embedded mpv.
//!
//! One engine thread owns every mpv call that could wait on the video output. The Electron
//! main thread only queues commands and reads cached state: on Mac, mpv's video output
//! sometimes waits for the main thread, so a main thread waiting on mpv would deadlock.

use crate::mpv::{self, Mpv};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Debug, Clone, Default)]
pub struct PlayerState {
    pub path: Option<String>,
    pub loaded: bool,
    pub paused: bool,
    /// True while mpv is waiting for data (time is not advancing on purpose).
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
    /// Incremented on every seek and file load, so the motion side can tell a jump from playback.
    pub seek_count: u64,
    /// Playback speed (1.0 = normal).
    pub speed: f64,
}

pub enum Cmd {
    /// Path and start position in seconds (0 = from the beginning).
    Load(String, f64),
    Play,
    Pause,
    SeekAbsolute(f64),
    SeekRelative(f64),
    Volume(f64),
    Mute(bool),
    /// Any mpv property, as a string (VR shader options, keepaspect, …).
    SetProperty(String, String),
    Stop,
    Quit,
}

const OBSERVED: &[(&str, i32)] = &[
    ("pause", mpv::FORMAT_FLAG),
    ("time-pos", mpv::FORMAT_DOUBLE),
    ("duration", mpv::FORMAT_DOUBLE),
    ("volume", mpv::FORMAT_DOUBLE),
    ("mute", mpv::FORMAT_FLAG),
    ("paused-for-cache", mpv::FORMAT_FLAG),
    ("seeking", mpv::FORMAT_FLAG),
    ("eof-reached", mpv::FORMAT_FLAG),
    ("width", mpv::FORMAT_DOUBLE),
    ("height", mpv::FORMAT_DOUBLE),
    ("speed", mpv::FORMAT_DOUBLE),
];

pub struct Player {
    pub mpv: Arc<Mpv>,
    pub state: Arc<Mutex<PlayerState>>,
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

pub use galaxy_core::engine::LogFn;

/// Lets the motion engine read playback state without touching mpv.
pub struct PlayerMedia(pub Arc<Mutex<PlayerState>>);

impl galaxy_core::engine::MediaSource for PlayerMedia {
    fn status(&self) -> galaxy_core::engine::MediaStatus {
        let s = self.0.lock().unwrap();
        galaxy_core::engine::MediaStatus {
            loaded: s.loaded && s.error.is_none(),
            playing: !s.paused,
            buffering: s.buffering,
            seeking: s.seeking,
            ended: s.ended,
            time_ms: s.time * 1000.0,
            seek_count: s.seek_count,
            speed: s.speed,
        }
    }
}

impl Player {
    /// Creates mpv. Frames are drawn through the render API (see video_view.rs).
    /// `log` receives (level, message).
    pub fn start(log: LogFn) -> Result<Player, String> {
        let mpv = Mpv::create()?;
        for (k, v) in [
            ("vo", "libmpv"),
            ("hwdec", "auto-safe"),
            ("keep-open", "yes"),
            // Start paused: nothing plays (or moves) until the user presses play.
            ("pause", "yes"),
            ("idle", "yes"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("cursor-autohide", "no"),
            ("terminal", "no"),
            ("background-color", "#000000"),
            ("volume-max", "100"),
            // Time used for sync must be accurate; precise seeks keep it exact after a jump.
            ("hr-seek", "yes"),
        ] {
            // A missing option on an older mpv should not stop playback.
            if let Err(e) = mpv.set_option(k, v) {
                log("warn", &e);
            }
        }
        let level = std::env::var("GALAXY_MPV_LOG").unwrap_or_else(|_| "warn".into());
        mpv.request_log(&level)?;
        mpv.initialize()?;
        for (i, (name, fmt)) in OBSERVED.iter().enumerate() {
            mpv.observe(i as u64 + 1, name, *fmt)?;
        }

        let mpv = Arc::new(mpv);
        let state = Arc::new(Mutex::new(PlayerState {
            paused: true,
            volume: 100.0,
            ..Default::default()
        }));
        let (tx, rx) = channel();
        let thread = {
            let (mpv, state) = (mpv.clone(), state.clone());
            std::thread::Builder::new()
                .name("galaxy-mpv".into())
                .spawn(move || run(mpv, state, rx, log))
                .map_err(|e| e.to_string())?
        };
        Ok(Player {
            mpv,
            state,
            tx,
            thread: Some(thread),
        })
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
        self.mpv.wakeup();
    }

    pub fn snapshot(&self) -> PlayerState {
        self.state.lock().unwrap().clone()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(mpv: Arc<Mpv>, state: Arc<Mutex<PlayerState>>, rx: Receiver<Cmd>, log: LogFn) {
    loop {
        // Commands first, so the UI feels immediate.
        while let Ok(cmd) = rx.try_recv() {
            let result = match cmd {
                Cmd::Quit => return,
                Cmd::Load(path, start) => {
                    {
                        let mut s = state.lock().unwrap();
                        s.path = Some(path.clone());
                        s.loaded = false;
                        s.ended = false;
                        s.error = None;
                        s.time = 0.0;
                        s.duration = 0.0;
                        s.seek_count += 1;
                    }
                    // Load paused: nothing moves until the user presses play (safe start).
                    let mut args = vec!["loadfile".to_string(), path.clone(), "replace".into()];
                    if start > 0.0 {
                        // loadfile <url> <flags> <index> <options>; index -1 = not used.
                        args.push("-1".into());
                        args.push(format!("start={start:.3}"));
                    }
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    mpv.set_flag("pause", true).and_then(|_| mpv.command(&args))
                }
                Cmd::Play => {
                    let ended = state.lock().unwrap().ended;
                    if ended {
                        let _ = mpv.command(&["seek", "0", "absolute+exact"]);
                    }
                    mpv.set_flag("pause", false)
                }
                Cmd::Pause => mpv.set_flag("pause", true),
                Cmd::SeekAbsolute(t) => {
                    mpv.command(&["seek", &format!("{t:.3}"), "absolute+exact"])
                }
                Cmd::SeekRelative(d) => {
                    mpv.command(&["seek", &format!("{d:.3}"), "relative+exact"])
                }
                Cmd::Volume(v) => mpv.set_double("volume", v.clamp(0.0, 100.0)),
                Cmd::Mute(m) => mpv.set_flag("mute", m),
                Cmd::SetProperty(name, value) => mpv.set_string(&name, &value),
                Cmd::Stop => {
                    let mut s = state.lock().unwrap();
                    s.path = None;
                    s.loaded = false;
                    drop(s);
                    mpv.command(&["stop"])
                }
            };
            if let Err(e) = result {
                log("warn", &format!("mpv: {e}"));
            }
        }

        let ev = mpv.wait_event(0.05);
        match ev.event_id {
            mpv::EVENT_NONE => {}
            mpv::EVENT_SHUTDOWN => return,
            mpv::EVENT_PROPERTY_CHANGE => {
                let p = unsafe { &*(ev.data as *const mpv::EventProperty) };
                let name = mpv::read_cstr(p.name);
                let mut s = state.lock().unwrap();
                let flag = || (!p.data.is_null()).then(|| unsafe { *(p.data as *const i32) } != 0);
                let num = || (!p.data.is_null()).then(|| unsafe { *(p.data as *const f64) });
                match name.as_str() {
                    "pause" => s.paused = flag().unwrap_or(true),
                    "time-pos" => s.time = num().unwrap_or(0.0),
                    "duration" => s.duration = num().unwrap_or(0.0),
                    "volume" => s.volume = num().unwrap_or(100.0),
                    "mute" => s.muted = flag().unwrap_or(false),
                    "paused-for-cache" => s.buffering = flag().unwrap_or(false),
                    "seeking" => s.seeking = flag().unwrap_or(false),
                    "eof-reached" => s.ended = flag().unwrap_or(false),
                    "width" => s.width = num().unwrap_or(0.0),
                    "height" => s.height = num().unwrap_or(0.0),
                    "speed" => s.speed = num().unwrap_or(1.0),
                    _ => {}
                }
            }
            mpv::EVENT_FILE_LOADED => {
                let mut s = state.lock().unwrap();
                s.loaded = true;
                s.seek_count += 1;
            }
            mpv::EVENT_SEEK => state.lock().unwrap().seek_count += 1,
            mpv::EVENT_END_FILE => {
                let e = unsafe { &*(ev.data as *const mpv::EventEndFile) };
                // reason 4 = error
                if e.reason == 4 {
                    let msg = format!("couldn't play this file (mpv error {})", e.error);
                    log("error", &msg);
                    let mut s = state.lock().unwrap();
                    s.error = Some(msg);
                    s.loaded = false;
                }
            }
            mpv::EVENT_LOG_MESSAGE => {
                let m = unsafe { &*(ev.data as *const mpv::EventLogMessage) };
                let text = format!(
                    "mpv [{}] {}",
                    mpv::read_cstr(m.prefix),
                    mpv::read_cstr(m.text).trim_end()
                );
                log(&mpv::read_cstr(m.level), &text);
            }
            _ => {}
        }
    }
}
