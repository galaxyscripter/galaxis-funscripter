//! The library: folders the user adds, every video in them, which scripts each has,
//! metadata, thumbnails and where playback stopped. Stored in one SQLite file.
//!
//! - Scans run on background threads, one at a time.
//! - A worker thread fills in duration, resolution and a thumbnail for new videos (ffprobe/ffmpeg).
//! - A file watcher rescans a folder ~1.5 s after files in it change.
//! - `version()` goes up whenever anything changes, so the UI knows when to refetch.

use crate::engine::LogFn;
use crate::funscript::Script;
use crate::heat;
use crate::media;
use crate::scripts::{bundled_axes, find_scripts, match_in_listing};
use crate::tcode::Axis;
use notify::{RecursiveMode, Watcher};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mkv", "m4v", "mov", "webm", "avi", "wmv", "ts"];

/// Rescan this long after the last change in a watched folder.
const WATCH_SETTLE: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq)]
pub struct VideoRow {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub size: u64,
    /// File modified time, Unix seconds.
    pub modified: i64,
    /// When it was first found, Unix seconds.
    pub added: i64,
    /// 0 until probed.
    pub duration_ms: f64,
    pub width: u32,
    pub height: u32,
    pub vr: bool,
    /// Axis names with a script, e.g. ["stroke", "twist"].
    pub axes: Vec<String>,
    /// Script speed over the video, HEAT_BINS hex digits (empty without a script).
    pub heat: String,
    /// Thumbnail file name inside the thumbnails folder.
    pub thumb: Option<String>,
    pub resume_ms: f64,
    /// Unix seconds, 0 = never played.
    pub last_played: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FolderRow {
    pub path: String,
    pub videos: u32,
    /// The folder no longer exists (unplugged drive, moved).
    pub missing: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LibraryStatus {
    pub scanning: bool,
    /// Videos still waiting for duration / thumbnail.
    pub pending: u32,
    pub version: u64,
}

struct Shared {
    db: Mutex<Connection>,
    thumbs: PathBuf,
    version: AtomicU64,
    scanning: AtomicBool,
    scan_lock: Mutex<()>,
    /// Wakes the metadata worker.
    work: (Mutex<bool>, Condvar),
    stop: AtomicBool,
    log: LogFn,
}

pub struct Library {
    shared: Arc<Shared>,
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
    watch_tx: Sender<PathBuf>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn mtime(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn is_video(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.as_str()))
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with(".app")
        || name == "@eaDir"
        || name == "$RECYCLE.BIN"
        || name == "System Volume Information"
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS folders (
  id INTEGER PRIMARY KEY,
  path TEXT NOT NULL UNIQUE,
  added INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS videos (
  id INTEGER PRIMARY KEY,
  folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  path TEXT NOT NULL UNIQUE,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  mtime INTEGER NOT NULL,
  added INTEGER NOT NULL,
  axes TEXT NOT NULL DEFAULT '',
  vr INTEGER NOT NULL DEFAULT 0,
  -- 0 = not probed yet, 1 = done, 2 = failed (not retried until the file changes)
  probed INTEGER NOT NULL DEFAULT 0,
  duration_ms REAL NOT NULL DEFAULT 0,
  width INTEGER NOT NULL DEFAULT 0,
  height INTEGER NOT NULL DEFAULT 0,
  thumb TEXT
);
CREATE INDEX IF NOT EXISTS videos_folder ON videos(folder_id);
CREATE INDEX IF NOT EXISTS videos_probed ON videos(probed);
-- Kept by path, so it also works for videos opened from outside the library.
CREATE TABLE IF NOT EXISTS history (
  path TEXT PRIMARY KEY,
  resume_ms REAL NOT NULL DEFAULT 0,
  last_played INTEGER NOT NULL DEFAULT 0
);
";

/// Columns added after the first release of the library (Phase 5b).
const ADDED_COLUMNS: &[&str] = &[
    // Fingerprint of the script files as last seen, and as last read.
    "ALTER TABLE videos ADD COLUMN sig INTEGER NOT NULL DEFAULT 0",
    "ALTER TABLE videos ADD COLUMN read_sig INTEGER NOT NULL DEFAULT 0",
    "ALTER TABLE videos ADD COLUMN heat TEXT NOT NULL DEFAULT ''",
    // Axes kept inside the main script file.
    "ALTER TABLE videos ADD COLUMN bundled TEXT NOT NULL DEFAULT ''",
];

/// Bars in a card's mini heatmap.
pub const HEAT_BINS: usize = 48;

impl Library {
    /// Opens (or creates) the library at `db_path`; thumbnails go in `thumbs`.
    /// `background`: start the metadata worker and file watcher (off in tests).
    pub fn open(
        db_path: &Path,
        thumbs: &Path,
        log: LogFn,
        background: bool,
    ) -> Result<Library, String> {
        if let Some(d) = db_path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let db = Connection::open(db_path).map_err(|e| format!("can't open library: {e}"))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")
            .map_err(|e| e.to_string())?;
        db.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
        for sql in ADDED_COLUMNS {
            // Fails when the column is already there, which is fine.
            let _ = db.execute_batch(sql);
        }
        let shared = Arc::new(Shared {
            db: Mutex::new(db),
            thumbs: thumbs.to_path_buf(),
            version: AtomicU64::new(1),
            scanning: AtomicBool::new(false),
            scan_lock: Mutex::new(()),
            work: (Mutex::new(true), Condvar::new()),
            stop: AtomicBool::new(false),
            log,
        });
        let (watch_tx, watch_rx) = channel::<PathBuf>();
        let mut lib = Library {
            shared,
            watcher: Mutex::new(None),
            watch_tx,
            threads: Vec::new(),
        };
        if background {
            let s = lib.shared.clone();
            lib.threads.push(
                std::thread::Builder::new()
                    .name("galaxy-library-meta".into())
                    .spawn(move || meta_worker(s))
                    .unwrap(),
            );
            let s = lib.shared.clone();
            lib.threads.push(
                std::thread::Builder::new()
                    .name("galaxy-library-watch".into())
                    .spawn(move || watch_worker(s, watch_rx))
                    .unwrap(),
            );
            lib.rewatch();
        }
        Ok(lib)
    }

    pub fn version(&self) -> u64 {
        self.shared.version.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> LibraryStatus {
        let pending = self
            .shared
            .db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM videos WHERE probed = 0", [], |r| {
                r.get::<_, u32>(0)
            })
            .unwrap_or(0);
        LibraryStatus {
            scanning: self.shared.scanning.load(Ordering::Relaxed),
            pending,
            version: self.version(),
        }
    }

    pub fn folders(&self) -> Vec<FolderRow> {
        let db = self.shared.db.lock().unwrap();
        let mut st = db
            .prepare("SELECT f.path, (SELECT COUNT(*) FROM videos v WHERE v.folder_id = f.id) FROM folders f ORDER BY f.path")
            .unwrap();
        st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))
            .unwrap()
            .flatten()
            .map(|(path, videos)| FolderRow {
                missing: !Path::new(&path).is_dir(),
                path,
                videos,
            })
            .collect()
    }

    /// Adds a folder and scans it. Returns once the scan is done (call from a worker thread).
    pub fn add_folder(&self, path: &Path) -> Result<(), String> {
        if !path.is_dir() {
            return Err(format!("{} isn't a folder", path.display()));
        }
        // Store the real path (no symlinks), so it matches what the file watcher reports.
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let p = real
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
            .to_string();
        // Windows canonical paths start with \\?\ ; keep the familiar form.
        let p = p.strip_prefix(r"\\?\").map(String::from).unwrap_or(p);
        {
            let db = self.shared.db.lock().unwrap();
            db.execute(
                "INSERT OR IGNORE INTO folders (path, added) VALUES (?1, ?2)",
                params![p, now()],
            )
            .map_err(|e| e.to_string())?;
        }
        (self.shared.log)("info", &format!("library: added folder {p}"));
        self.rewatch();
        scan_folder(&self.shared, &p);
        Ok(())
    }

    pub fn remove_folder(&self, path: &str) {
        let thumbs: Vec<String> = {
            let db = self.shared.db.lock().unwrap();
            let thumbs = db
                .prepare("SELECT thumb FROM videos WHERE thumb IS NOT NULL AND folder_id = (SELECT id FROM folders WHERE path = ?1)")
                .and_then(|mut st| st.query_map([path], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect()))
                .unwrap_or_default();
            let _ = db.execute("DELETE FROM folders WHERE path = ?1", [path]);
            thumbs
        };
        for t in thumbs {
            let _ = std::fs::remove_file(self.shared.thumbs.join(t));
        }
        (self.shared.log)("info", &format!("library: removed folder {path}"));
        self.shared.version.fetch_add(1, Ordering::Relaxed);
        self.rewatch();
    }

    /// Rescans every folder (blocking; call from a worker thread).
    pub fn rescan_all(&self) {
        for f in self.folders() {
            scan_folder(&self.shared, &f.path);
        }
    }

    /// Every video is probed again and gets a new thumbnail.
    pub fn rebuild_thumbs(&self) {
        let _ = self
            .shared
            .db
            .lock()
            .unwrap()
            .execute("UPDATE videos SET probed = 0, thumb = NULL", []);
        self.shared.version.fetch_add(1, Ordering::Relaxed);
        let (lock, cv) = &self.shared.work;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }

    pub fn list(&self) -> Vec<VideoRow> {
        let db = self.shared.db.lock().unwrap();
        let mut st = db
            .prepare(
                "SELECT v.id, v.path, v.name, v.size, v.mtime, v.added, v.duration_ms, v.width, v.height, v.vr, v.axes, v.thumb,
                        COALESCE(h.resume_ms, 0), COALESCE(h.last_played, 0), v.heat, v.bundled
                 FROM videos v LEFT JOIN history h ON h.path = v.path",
            )
            .unwrap();
        st.query_map([], |r| {
            let axes: String = r.get(10)?;
            let bundled: String = r.get(15)?;
            let has = |n: &str| axes.split(',').chain(bundled.split(',')).any(|a| a == n);
            Ok(VideoRow {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                size: r.get::<_, i64>(3)? as u64,
                modified: r.get(4)?,
                added: r.get(5)?,
                duration_ms: r.get(6)?,
                width: r.get(7)?,
                height: r.get(8)?,
                vr: r.get::<_, i64>(9)? != 0,
                axes: Axis::ALL
                    .iter()
                    .map(|a| a.name())
                    .filter(|n| has(n))
                    .map(String::from)
                    .collect(),
                heat: r.get(14)?,
                thumb: r.get(11)?,
                resume_ms: r.get(12)?,
                last_played: r.get(13)?,
            })
        })
        .unwrap()
        .flatten()
        .collect()
    }

    /// Remembers where playback of `path` stopped. Near the end counts as finished (resume from 0).
    pub fn set_resume(&self, path: &str, ms: f64, duration_ms: f64) {
        let ms =
            if !ms.is_finite() || ms < 0.0 || (duration_ms > 0.0 && ms > duration_ms - 15_000.0) {
                0.0
            } else {
                ms
            };
        let db = self.shared.db.lock().unwrap();
        let _ = db.execute(
            "INSERT INTO history (path, resume_ms, last_played) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET resume_ms = excluded.resume_ms, last_played = excluded.last_played",
            params![path, ms, now()],
        );
        drop(db);
        self.shared.version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn resume(&self, path: &str) -> f64 {
        let db = self.shared.db.lock().unwrap();
        db.query_row(
            "SELECT resume_ms FROM history WHERE path = ?1",
            [path],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(0.0)
    }

    pub fn thumbs_dir(&self) -> &Path {
        &self.shared.thumbs
    }

    /// Fills in metadata for every unprobed video now (tests; the worker does this in the app).
    pub fn probe_pending_now(&self) {
        while probe_one(&self.shared) {}
        while read_scripts_one(&self.shared) {}
    }

    /// Watches every folder for changes (call after folders change).
    fn rewatch(&self) {
        let tx = self.watch_tx.clone();
        let mut guard = self.watcher.lock().unwrap();
        *guard = None;
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
        });
        match watcher {
            Ok(mut w) => {
                for f in self.folders().into_iter().filter(|f| !f.missing) {
                    if let Err(e) = w.watch(Path::new(&f.path), RecursiveMode::Recursive) {
                        (self.shared.log)("warn", &format!("library: can't watch {}: {e}", f.path));
                    }
                }
                *guard = Some(w);
            }
            Err(e) => {
                (self.shared.log)("warn", &format!("library: file watching unavailable: {e}"))
            }
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        *self.watcher.lock().unwrap() = None;
        let (lock, cv) = &self.shared.work;
        *lock.lock().unwrap() = true;
        cv.notify_all();
        // The watch worker ends when its channel closes (watcher dropped above, sender below).
        let (dead_tx, _) = channel();
        self.watch_tx = dead_tx;
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// Walks `root` and brings its rows in line with what's on disk.
fn scan_folder(shared: &Shared, root: &str) {
    let _one_at_a_time = shared.scan_lock.lock().unwrap();
    shared.scanning.store(true, Ordering::Relaxed);
    let started = std::time::Instant::now();

    // Every file, grouped by folder, so scripts are matched against their own folder's listing.
    let mut dirs: BTreeMap<PathBuf, Vec<(String, Option<std::fs::Metadata>)>> = BTreeMap::new();
    if Path::new(root).is_dir() {
        let walk = walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !is_hidden(&e.file_name().to_string_lossy()));
        for entry in walk.flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = if is_video(entry.path()) {
                entry.metadata().ok()
            } else {
                None
            };
            if let Some(parent) = entry.path().parent() {
                dirs.entry(parent.to_path_buf())
                    .or_default()
                    .push((name, meta));
            }
        }
    } else {
        // Missing folder (e.g. unplugged drive): keep its videos until it comes back or is removed.
        shared.scanning.store(false, Ordering::Relaxed);
        (shared.log)("warn", &format!("library: folder missing, skipped: {root}"));
        return;
    }

    struct Found {
        path: String,
        name: String,
        size: i64,
        mtime: i64,
        axes: String,
        vr: bool,
        sig: i64,
    }
    let mut found: Vec<Found> = Vec::new();
    for (dir, files) in &dirs {
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        for (name, meta) in files {
            let Some(meta) = meta else { continue };
            let path = dir.join(name);
            let scripts = match_in_listing(&path, names.iter().copied());
            let sig = scripts.iter().fold(0i64, |h, (_, n)| {
                let (m, z) = std::fs::metadata(dir.join(n))
                    .map(|m| (mtime(&m), m.len() as i64))
                    .unwrap_or_default();
                h.wrapping_mul(31)
                    .wrapping_add(m)
                    .wrapping_mul(31)
                    .wrapping_add(z + 1)
            });
            let axes = scripts
                .into_iter()
                .map(|(a, _)| a.name())
                .collect::<Vec<_>>()
                .join(",");
            found.push(Found {
                path: path.to_string_lossy().into_owned(),
                name: name.clone(),
                size: meta.len() as i64,
                mtime: mtime(meta),
                axes,
                vr: media::looks_vr(name),
                sig,
            });
        }
    }

    let mut db = shared.db.lock().unwrap();
    let Ok(folder_id) = db.query_row("SELECT id FROM folders WHERE path = ?1", [root], |r| {
        r.get::<_, i64>(0)
    }) else {
        shared.scanning.store(false, Ordering::Relaxed);
        return; // removed while scanning
    };
    let existing: HashMap<String, (i64, i64, String, Option<String>)> = db
        .prepare("SELECT path, size, mtime, axes, thumb FROM videos WHERE folder_id = ?1")
        .and_then(|mut st| {
            st.query_map([folder_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?),
                ))
            })
            .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    let (mut added, mut changed, mut removed) = (0, 0, 0);
    let mut stale_thumbs: Vec<String> = Vec::new();
    let tx = db.transaction().unwrap();
    let seen: HashSet<&str> = found.iter().map(|f| f.path.as_str()).collect();
    for f in &found {
        match existing.get(&f.path) {
            None => {
                // A video may already belong to another (overlapping) folder: move it here.
                let r = tx.execute(
                    "INSERT INTO videos (folder_id, path, name, size, mtime, added, axes, vr) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(path) DO UPDATE SET folder_id = excluded.folder_id, axes = excluded.axes",
                    params![folder_id, f.path, f.name, f.size, f.mtime, now(), f.axes, f.vr],
                );
                if r.is_ok() {
                    added += 1;
                }
            }
            Some((size, mt, axes, thumb)) => {
                if *size != f.size || *mt != f.mtime {
                    // The file itself changed: redo metadata and thumbnail.
                    if let Some(t) = thumb {
                        stale_thumbs.push(t.clone());
                    }
                    let _ = tx.execute(
                        "UPDATE videos SET size = ?2, mtime = ?3, axes = ?4, vr = ?5, probed = 0, thumb = NULL WHERE path = ?1",
                        params![f.path, f.size, f.mtime, f.axes, f.vr],
                    );
                    changed += 1;
                } else if *axes != f.axes {
                    let _ = tx.execute(
                        "UPDATE videos SET axes = ?2 WHERE path = ?1",
                        params![f.path, f.axes],
                    );
                    changed += 1;
                }
            }
        }
    }
    let mut scripts_changed = 0;
    for f in &found {
        scripts_changed += tx
            .execute(
                "UPDATE videos SET sig = ?2 WHERE path = ?1 AND sig <> ?2",
                params![f.path, f.sig],
            )
            .unwrap_or(0);
    }
    for (path, (_, _, _, thumb)) in &existing {
        if !seen.contains(path.as_str()) {
            let _ = tx.execute("DELETE FROM videos WHERE path = ?1", [path]);
            if let Some(t) = thumb {
                stale_thumbs.push(t.clone());
            }
            removed += 1;
        }
    }
    let _ = tx.commit();
    drop(db);
    for t in stale_thumbs {
        let _ = std::fs::remove_file(shared.thumbs.join(t));
    }

    shared.scanning.store(false, Ordering::Relaxed);
    shared.version.fetch_add(1, Ordering::Relaxed);
    (shared.log)(
        "info",
        &format!(
            "library: scanned {root} in {} ms: {} videos ({added} new, {changed} changed, {removed} gone)",
            started.elapsed().as_millis(),
            found.len()
        ),
    );
    if added + changed + scripts_changed > 0 {
        let (lock, cv) = &shared.work;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
}

/// Probes one unprobed video and makes its thumbnail. Returns false when none are left.
fn probe_one(shared: &Shared) -> bool {
    let next: Option<(i64, String, i64)> = shared
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT id, path, mtime FROM videos WHERE probed = 0 ORDER BY added DESC, id LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((id, path, mt)) = next else {
        return false;
    };
    let p = Path::new(&path);
    let result = media::probe(p);
    let db_update = match &result {
        Ok(info) => {
            // Thumbnail from 10% in (past intros and black frames), at least 3 s.
            let at = (info.duration_ms * 0.1)
                .max(3000.0)
                .min((info.duration_ms - 500.0).max(0.0));
            let name = format!("{id}-{mt}.jpg");
            let thumb = match media::thumbnail(p, at, &shared.thumbs.join(&name)) {
                Ok(()) => Some(name),
                Err(e) => {
                    (shared.log)("warn", &format!("library: no thumbnail for {path}: {e}"));
                    None
                }
            };
            // Side-by-side VR is usually 2:1 or wider and very high resolution.
            let wide_vr = info.height > 0
                && info.width >= 2880
                && info.width as f64 / info.height as f64 >= 1.95;
            Some((1, info.duration_ms, info.width, info.height, thumb, wide_vr))
        }
        Err(e) => {
            (shared.log)("warn", &format!("library: can't read {path}: {e}"));
            Some((2, 0.0, 0, 0, None, false))
        }
    };
    if let Some((probed, dur, w, h, thumb, wide_vr)) = db_update {
        let db = shared.db.lock().unwrap();
        // Only if the file wasn't changed (or removed) while we worked.
        let _ = db.execute(
            "UPDATE videos SET probed = ?2, duration_ms = ?3, width = ?4, height = ?5, thumb = ?6, vr = (vr OR ?7)
             WHERE id = ?1 AND mtime = ?8",
            params![id, probed, dur, w, h, thumb, wide_vr, mt],
        );
    }
    shared.version.fetch_add(1, Ordering::Relaxed);
    true
}

/// Reads the scripts of one video whose script files are new or changed: the card's heatmap
/// and the axes bundled inside its main script. Returns false when none are left.
fn read_scripts_one(shared: &Shared) -> bool {
    let next: Option<(i64, String, f64, i64, String)> = shared
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT id, path, duration_ms, sig, axes FROM videos WHERE sig <> read_sig AND probed <> 0 LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((id, path, duration, sig, axes)) = next else {
        return false;
    };
    let mut heat_text = String::new();
    let mut bundled = String::new();
    if let Some((axis, file)) = find_scripts(Path::new(&path)).into_iter().next() {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if axis == Axis::Stroke {
            bundled = bundled_axes(&text)
                .into_iter()
                .map(|(a, _)| a.name())
                .filter(|n| !axes.split(',').any(|x| x == *n))
                .collect::<Vec<_>>()
                .join(",");
        }
        // A combined file may keep its stroke among the axes.
        let main = Script::parse(&text).ok().or_else(|| {
            let mut all = bundled_axes(&text);
            let at = all
                .iter()
                .position(|(a, _)| *a == Axis::Stroke)
                .unwrap_or(0);
            (!all.is_empty()).then(|| all.swap_remove(at).1)
        });
        if let Some(s) = main {
            let ms = if duration > 0.0 {
                duration
            } else {
                s.duration_ms() as f64
            };
            heat_text = heat::heat(&s.actions, ms, HEAT_BINS)
                .into_iter()
                .map(|v| char::from_digit((v * 15.0).round() as u32, 16).unwrap_or('0'))
                .collect();
        }
    }
    let _ = shared.db.lock().unwrap().execute(
        "UPDATE videos SET read_sig = ?2, heat = ?3, bundled = ?4 WHERE id = ?1",
        params![id, sig, heat_text, bundled],
    );
    shared.version.fetch_add(1, Ordering::Relaxed);
    true
}

fn meta_worker(shared: Arc<Shared>) {
    loop {
        {
            let (lock, cv) = &shared.work;
            let mut ready = lock.lock().unwrap();
            while !*ready && !shared.stop.load(Ordering::Relaxed) {
                ready = cv.wait(ready).unwrap();
            }
            *ready = false;
        }
        if shared.stop.load(Ordering::Relaxed) {
            return;
        }
        while !shared.stop.load(Ordering::Relaxed) && probe_one(&shared) {}
        while !shared.stop.load(Ordering::Relaxed) && read_scripts_one(&shared) {}
    }
}

/// Collects changed paths and rescans their folders once things settle.
fn watch_worker(shared: Arc<Shared>, rx: std::sync::mpsc::Receiver<PathBuf>) {
    let mut pending: HashSet<PathBuf> = HashSet::new();
    loop {
        match rx.recv_timeout(if pending.is_empty() {
            Duration::from_secs(3600)
        } else {
            WATCH_SETTLE
        }) {
            Ok(p) => {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                // Only videos and scripts matter; folders count (a whole folder moved in or out).
                if is_video(&p) || name.ends_with(".funscript") || p.extension().is_none() {
                    pending.insert(p);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                if pending.is_empty() {
                    continue;
                }
                let roots: Vec<String> = {
                    let db = shared.db.lock().unwrap();
                    db.prepare("SELECT path FROM folders")
                        .and_then(|mut st| {
                            st.query_map([], |r| r.get::<_, String>(0))
                                .map(|r| r.flatten().collect())
                        })
                        .unwrap_or_default()
                };
                // The OS reports real paths (e.g. /private/var/… for /var/…): compare with each root's real path.
                let mut to_scan: Vec<&String> = roots
                    .iter()
                    .filter(|root| {
                        let real = std::fs::canonicalize(root.as_str())
                            .unwrap_or_else(|_| PathBuf::from(root.as_str()));
                        pending
                            .iter()
                            .any(|p| p.starts_with(&real) || p.starts_with(root.as_str()))
                    })
                    .collect();
                to_scan.dedup();
                pending.clear();
                for root in to_scan {
                    scan_folder(&shared, root);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn quiet() -> LogFn {
        Arc::new(|_, _| {})
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("galaxy-lib-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(p: &Path) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"not really a video").unwrap();
    }

    fn open(dir: &Path) -> Library {
        Library::open(&dir.join("lib.sqlite"), &dir.join("thumbs"), quiet(), false).unwrap()
    }

    #[test]
    fn cards_get_a_heatmap_and_bundled_axes_and_notice_script_changes() {
        let d = temp("heat");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        let script = media.join("A.funscript");
        let acts: Vec<String> = (0..100)
            .map(|k| format!("{{\"at\":{},\"pos\":{}}}", k * 300, (k % 2) * 100))
            .collect();
        let body = |axes: &str| format!("{{\"actions\":[{}]{axes}}}", acts.join(","));
        fs::write(
            &script,
            body(",\"axes\":[{\"id\":\"R0\",\"actions\":[{\"at\":0,\"pos\":5}]}]"),
        )
        .unwrap();
        touch(&media.join("A.roll.funscript"));
        touch(&media.join("B.mp4"));
        let lib = open(&d);
        lib.add_folder(&media).unwrap();
        lib.probe_pending_now();
        let mut rows = lib.list();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(rows[0].axes, vec!["stroke", "twist", "roll"]);
        assert_eq!(rows[0].heat.len(), HEAT_BINS);
        assert!(rows[0].heat.chars().any(|c| c != '0'));
        assert_eq!(rows[1].heat, "");
        fs::write(&script, body("")).unwrap();
        lib.rescan_all();
        lib.probe_pending_now();
        let a = lib.list().into_iter().find(|r| r.name == "A.mp4").unwrap();
        assert_eq!(a.axes, vec!["stroke", "roll"]);
    }

    #[test]
    fn scans_folders_and_matches_scripts() {
        let d = temp("scan");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        touch(&media.join("A.funscript"));
        touch(&media.join("A.twist.funscript"));
        touch(&media.join("sub/B Clip_180_LR.mkv"));
        touch(&media.join("sub/notes.txt"));
        touch(&media.join(".hidden/C.mp4"));
        touch(&media.join("D.mp4"));
        let lib = open(&d);
        lib.add_folder(&media).unwrap();
        let mut rows = lib.list();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["A.mp4", "B Clip_180_LR.mkv", "D.mp4"]);
        assert_eq!(rows[0].axes, vec!["stroke", "twist"]);
        assert!(rows[1].vr);
        assert!(rows[2].axes.is_empty());
        assert_eq!(lib.folders()[0].videos, 3);
    }

    #[test]
    fn rescan_picks_up_added_removed_and_new_scripts() {
        let d = temp("rescan");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        touch(&media.join("B.mp4"));
        let lib = open(&d);
        lib.add_folder(&media).unwrap();
        let v1 = lib.version();
        fs::remove_file(media.join("B.mp4")).unwrap();
        touch(&media.join("C.mp4"));
        touch(&media.join("A.funscript"));
        lib.rescan_all();
        assert!(lib.version() > v1);
        let mut rows = lib.list();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(
            rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            vec!["A.mp4", "C.mp4"]
        );
        assert_eq!(rows[0].axes, vec!["stroke"]);
    }

    #[test]
    fn removing_a_folder_removes_its_videos() {
        let d = temp("remove");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        let lib = open(&d);
        lib.add_folder(&media).unwrap();
        let stored = lib.folders()[0].path.clone();
        lib.remove_folder(&stored);
        assert!(lib.list().is_empty());
        assert!(lib.folders().is_empty());
    }

    #[test]
    fn resume_is_kept_and_finished_videos_start_over() {
        let d = temp("resume");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        let lib = open(&d);
        lib.add_folder(&media).unwrap();
        let path = lib.list()[0].path.clone();
        lib.set_resume(&path, 120_000.0, 600_000.0);
        assert_eq!(lib.resume(&path), 120_000.0);
        assert_eq!(lib.list()[0].resume_ms, 120_000.0);
        assert!(lib.list()[0].last_played > 0);
        lib.set_resume(&path, 595_000.0, 600_000.0);
        assert_eq!(lib.resume(&path), 0.0);
        // Works for files outside the library too.
        lib.set_resume("/elsewhere/x.mp4", 5000.0, 60_000.0);
        assert_eq!(lib.resume("/elsewhere/x.mp4"), 5000.0);
    }

    #[test]
    fn unreadable_videos_are_marked_not_retried() {
        let d = temp("probe");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        let lib = open(&d);
        lib.add_folder(&media).unwrap();
        assert_eq!(lib.status().pending, 1);
        lib.probe_pending_now();
        assert_eq!(lib.status().pending, 0);
        assert!(lib.list()[0].thumb.is_none());
    }

    #[test]
    fn library_survives_reopen() {
        let d = temp("reopen");
        let media = d.join("media");
        touch(&media.join("A.mp4"));
        {
            let lib = open(&d);
            lib.add_folder(&media).unwrap();
        }
        let lib = open(&d);
        assert_eq!(lib.list().len(), 1);
        assert_eq!(lib.folders().len(), 1);
    }

    #[test]
    fn rejects_non_folders() {
        let d = temp("bad");
        let lib = open(&d);
        assert!(lib.add_folder(&d.join("nope")).is_err());
    }

    /// Real media: set GALAXY_TEST_SCRIPTS to the test folder.
    #[test]
    fn scans_the_real_test_folder() {
        let Ok(dir) = std::env::var("GALAXY_TEST_SCRIPTS") else {
            return;
        };
        let d = temp("real");
        let lib = open(&d);
        lib.add_folder(Path::new(&dir)).unwrap();
        let rows = lib.list();
        assert!(rows.len() >= 4, "{} videos", rows.len());
        assert!(
            rows.iter().any(|r| r.axes.len() >= 6),
            "multi-axis video found"
        );
        assert!(
            rows.iter().any(|r| r.axes.is_empty()),
            "no-script video found"
        );
        assert!(rows.iter().any(|r| r.vr), "VR video found");
        if media::tool("ffprobe").exists() {
            lib.probe_pending_now();
            let rows = lib.list();
            assert!(
                rows.iter()
                    .all(|r| r.duration_ms > 0.0 && r.thumb.is_some()),
                "probed with thumbnails"
            );
        }
    }
}

#[cfg(test)]
mod watch_tests {
    use super::*;
    use std::fs;

    #[test]
    fn watcher_rescans_after_changes() {
        let d = std::env::temp_dir().join(format!("galaxy-watch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let media = d.join("media");
        fs::create_dir_all(&media).unwrap();
        fs::write(media.join("A.mp4"), b"x").unwrap();
        let log: LogFn = Arc::new(|l, m| eprintln!("{l}: {m}"));
        let lib = Library::open(&d.join("lib.sqlite"), &d.join("thumbs"), log, true).unwrap();
        lib.add_folder(&media).unwrap();
        assert_eq!(lib.list().len(), 1);
        std::thread::sleep(Duration::from_millis(300));
        fs::write(media.join("B.mp4"), b"x").unwrap();
        let start = std::time::Instant::now();
        while lib.list().len() < 2 && start.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(lib.list().len(), 2, "new file picked up by the watcher");
    }
}
