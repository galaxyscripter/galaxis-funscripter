//! Video facts and thumbnails via ffprobe / ffmpeg (run as separate programs).
//!
//! Where the tools are found: `GALAXY_FFMPEG_DIR` (the packaged app points this at its bundled
//! copies), then Homebrew, then the PATH.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Full path to `tool` ("ffmpeg" or "ffprobe"), or just its name to let the PATH decide.
pub fn tool(tool: &str) -> PathBuf {
    let exe = if cfg!(windows) {
        format!("{tool}.exe")
    } else {
        tool.to_string()
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(d) = std::env::var("GALAXY_FFMPEG_DIR") {
        // The app's own and no other.
        if std::env::var("GALAXY_MEDIA_ONLY").is_ok() {
            return PathBuf::from(d).join(&exe);
        }
        dirs.push(d.into());
    }
    dirs.push("/opt/homebrew/bin".into());
    dirs.push("/usr/local/bin".into());
    dirs.into_iter()
        .map(|d| d.join(&exe))
        .find(|p| p.exists())
        .unwrap_or_else(|| exe.into())
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Probe {
    pub duration_ms: f64,
    pub width: u32,
    pub height: u32,
}

/// Duration and resolution of the first video stream.
pub fn probe(video: &Path) -> Result<Probe, String> {
    let out = Command::new(tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "json",
        ])
        .arg(video)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("couldn't run ffprobe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ffprobe failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_probe(&String::from_utf8_lossy(&out.stdout))
}

fn parse_probe(json: &str) -> Result<Probe, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let stream = v["streams"].get(0);
    let num = |x: &serde_json::Value| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
    };
    Ok(Probe {
        duration_ms: num(&v["format"]["duration"])
            .map(|s| s * 1000.0)
            .unwrap_or(0.0),
        width: stream.and_then(|s| num(&s["width"])).unwrap_or(0.0) as u32,
        height: stream.and_then(|s| num(&s["height"])).unwrap_or(0.0) as u32,
    })
}

/// Writes a JPEG thumbnail (480 px wide) of the frame at `at_ms` to `out`.
pub fn thumbnail(video: &Path, at_ms: f64, out: &Path) -> Result<(), String> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = out.with_extension("tmp.jpg");
    let status = Command::new(tool("ffmpeg"))
        // -ss before -i: fast seek to the nearest keyframe, fine for a thumbnail.
        .args([
            "-v",
            "error",
            "-y",
            "-ss",
            &format!("{:.2}", at_ms / 1000.0),
            "-i",
        ])
        .arg(video)
        .args(["-frames:v", "1", "-vf", "scale=480:-2", "-q:v", "5"])
        .arg(&tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("couldn't run ffmpeg: {e}"))?;
    if !status.status.success() || !tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "ffmpeg failed: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        ));
    }
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())
}

/// VR layout tags in a file name, e.g. `Clip_180_LR.mp4`, `Clip 3dh.mp4`, `Clip_FISHEYE190.mp4`.
/// Phase 4 uses the same tags to flatten the video; here they only mark it as VR.
pub fn looks_vr(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    let stem = lower.rsplit_once('.').map(|(s, _)| s).unwrap_or(&lower);
    stem.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| {
        matches!(
            t,
            "vr" | "180"
                | "360"
                | "lr"
                | "rl"
                | "sbs"
                | "tb"
                | "ou"
                | "3dh"
                | "3dv"
                | "mkx200"
                | "mkx220"
                | "rf52"
                | "vrca220"
        ) || t.starts_with("fisheye")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffprobe_json() {
        let p = parse_probe(
            r#"{"streams":[{"width":1920,"height":1080}],"format":{"duration":"61.5"}}"#,
        )
        .unwrap();
        assert_eq!(
            p,
            Probe {
                duration_ms: 61500.0,
                width: 1920,
                height: 1080
            }
        );
        let none = parse_probe(r#"{"streams":[],"format":{}}"#).unwrap();
        assert_eq!(none, Probe::default());
    }

    #[test]
    fn spots_vr_names() {
        assert!(looks_vr("SLR_Studio_Title_3840p_37911_LR_180.mp4"));
        assert!(looks_vr("clip 3dh.mp4"));
        assert!(looks_vr("Clip_FISHEYE190.mp4"));
        assert!(looks_vr("My VR Video.mkv"));
        assert!(!looks_vr("Holiday 2019.mp4"));
        assert!(!looks_vr("Velvet.mp4"));
        assert!(!looks_vr("[1080p] Title.mp4"));
    }
}
