//! The library as seen from Electron.

use galaxy_core::engine::LogFn;
use galaxy_core::library;
use napi::bindgen_prelude::*;
use napi::{Env, Task};
use napi_derive::napi;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[napi(object)]
pub struct VideoJs {
    pub id: f64,
    pub path: String,
    pub name: String,
    pub size: f64,
    pub modified: f64,
    pub added: f64,
    pub duration_ms: f64,
    pub width: u32,
    pub height: u32,
    pub vr: bool,
    pub axes: Vec<String>,
    pub heat: String,
    pub thumb: Option<String>,
    pub resume_ms: f64,
    pub last_played: f64,
}

#[napi(object)]
pub struct FolderJs {
    pub path: String,
    pub videos: u32,
    pub missing: bool,
}

#[napi(object)]
pub struct LibraryStatusJs {
    pub scanning: bool,
    pub pending: u32,
    pub version: f64,
}

#[napi]
pub struct Library {
    inner: Arc<library::Library>,
    logs: Arc<Mutex<Vec<(String, String)>>>,
}

#[napi]
impl Library {
    /// Opens the library database at `dbPath`; thumbnails are written to `thumbsDir`.
    #[napi(constructor)]
    pub fn new(db_path: String, thumbs_dir: String) -> Result<Self> {
        let logs: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let sink = logs.clone();
        let log: LogFn = Arc::new(move |level: &str, msg: &str| {
            let mut l = sink.lock().unwrap();
            if l.len() < 1000 {
                l.push((level.to_string(), msg.to_string()));
            }
        });
        let inner = library::Library::open(
            &PathBuf::from(db_path),
            &PathBuf::from(thumbs_dir),
            log,
            true,
        )
        .map_err(Error::from_reason)?;
        Ok(Library {
            inner: Arc::new(inner),
            logs,
        })
    }

    /// Adds a folder and scans it (in the background; resolves when the scan is done).
    #[napi(ts_return_type = "Promise<void>")]
    pub fn add_folder(&self, path: String) -> AsyncTask<LibraryJob> {
        AsyncTask::new(LibraryJob {
            lib: self.inner.clone(),
            add: Some(path),
        })
    }

    #[napi]
    pub fn remove_folder(&self, path: String) {
        self.inner.remove_folder(&path);
    }

    /// Every thumbnail is made again, in the background.
    #[napi]
    pub fn rebuild_thumbs(&self) {
        self.inner.rebuild_thumbs();
    }

    /// Rescans every folder (in the background).
    #[napi(ts_return_type = "Promise<void>")]
    pub fn rescan(&self) -> AsyncTask<LibraryJob> {
        AsyncTask::new(LibraryJob {
            lib: self.inner.clone(),
            add: None,
        })
    }

    #[napi]
    pub fn folders(&self) -> Vec<FolderJs> {
        self.inner
            .folders()
            .into_iter()
            .map(|f| FolderJs {
                path: f.path,
                videos: f.videos,
                missing: f.missing,
            })
            .collect()
    }

    #[napi]
    pub fn list(&self) -> Vec<VideoJs> {
        self.inner
            .list()
            .into_iter()
            .map(|v| VideoJs {
                id: v.id as f64,
                path: v.path,
                name: v.name,
                size: v.size as f64,
                modified: v.modified as f64,
                added: v.added as f64,
                duration_ms: v.duration_ms,
                width: v.width,
                height: v.height,
                vr: v.vr,
                axes: v.axes,
                heat: v.heat,
                thumb: v.thumb,
                resume_ms: v.resume_ms,
                last_played: v.last_played as f64,
            })
            .collect()
    }

    #[napi]
    pub fn set_resume(&self, path: String, ms: f64, duration_ms: f64) {
        self.inner.set_resume(&path, ms, duration_ms);
    }

    #[napi]
    pub fn resume(&self, path: String) -> f64 {
        self.inner.resume(&path)
    }

    #[napi]
    pub fn status(&self) -> LibraryStatusJs {
        let s = self.inner.status();
        LibraryStatusJs {
            scanning: s.scanning,
            pending: s.pending,
            version: s.version as f64,
        }
    }

    /// Cheap change counter: refetch `list()` when it moves.
    #[napi]
    pub fn version(&self) -> f64 {
        self.inner.version() as f64
    }

    #[napi]
    pub fn drain_log(&self) -> Vec<crate::LogLine> {
        std::mem::take(&mut *self.logs.lock().unwrap())
            .into_iter()
            .map(|(level, message)| crate::LogLine { level, message })
            .collect()
    }
}

pub struct LibraryJob {
    lib: Arc<library::Library>,
    add: Option<String>,
}

impl Task for LibraryJob {
    type Output = ();
    type JsValue = ();

    fn compute(&mut self) -> Result<()> {
        match &self.add {
            Some(p) => self
                .lib
                .add_folder(&PathBuf::from(p))
                .map_err(Error::from_reason),
            None => {
                self.lib.rescan_all();
                Ok(())
            }
        }
    }

    fn resolve(&mut self, _env: Env, _output: ()) -> Result<()> {
        Ok(())
    }
}
