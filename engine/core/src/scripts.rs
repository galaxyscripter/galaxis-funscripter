//! Finding and loading the scripts that belong to a video.
//!
//! `My Video.mp4` → `My Video.funscript` (stroke), `My Video.twist.funscript`, `My Video.roll.funscript`, …
//! Matching ignores letter case.

use crate::funscript::{axis_suffix, Script};
use crate::tcode::Axis;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AxisScript {
    pub axis: Axis,
    pub path: PathBuf,
    pub script: Script,
}

/// Scripts loaded for one video. Files that fail to parse are listed in `errors`.
#[derive(Debug, Clone, Default)]
pub struct ScriptSet {
    pub scripts: Vec<AxisScript>,
    pub errors: Vec<String>,
}

impl ScriptSet {
    pub fn get(&self, axis: Axis) -> Option<&Script> {
        self.scripts
            .iter()
            .find(|s| s.axis == axis)
            .map(|s| &s.script)
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }
}

/// Which axis `file_name` scripts for a video whose lower-case file stem is `video_stem`, if any.
/// `video.funscript` → stroke, `video.twist.funscript` → twist; "video.part2.funscript" → none.
pub fn match_axis(video_stem: &str, file_name: &str) -> Option<Axis> {
    let lower = file_name.to_lowercase();
    let script_stem = lower.strip_suffix(".funscript")?;
    // "video.max.funscript" and "video.multi.funscript" are common names for combined files.
    let combined = [".max", ".multi", ".multiaxis", ".combined"];
    if script_stem == video_stem
        || combined
            .iter()
            .any(|c| script_stem.strip_suffix(c) == Some(video_stem))
    {
        return Some(Axis::Stroke);
    }
    let rest = script_stem.strip_prefix(video_stem)?.strip_prefix('.')?;
    // Only a single known suffix counts.
    if rest.contains('.') {
        return None;
    }
    match axis_suffix(file_name).and_then(Axis::from_name) {
        Some(a) if a != Axis::Stroke => Some(a),
        _ => None,
    }
}

/// Matches a video against the file names of its folder: one script per axis, sorted by axis.
pub fn match_in_listing<'a>(
    video: &Path,
    names: impl IntoIterator<Item = &'a str>,
) -> Vec<(Axis, String)> {
    let Some(stem) = video
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
    else {
        return Vec::new();
    };
    let mut found: Vec<(Axis, String)> = Vec::new();
    for name in names {
        if let Some(axis) = match_axis(&stem, name) {
            // Beside a plain "video.funscript", a combined file is the fuller one.
            if axis == Axis::Stroke {
                if let Some(old) = found.iter_mut().find(|(a, _)| *a == axis) {
                    if name.len() > old.1.len() {
                        old.1 = name.to_string();
                    }
                    continue;
                }
            }
            if !found.iter().any(|(a, _)| *a == axis) {
                found.push((axis, name.to_string()));
            }
        }
    }
    found.sort_by_key(|(a, _)| *a as usize);
    found
}

/// Script files beside `video`, one per axis.
pub fn find_scripts(video: &Path) -> Vec<(Axis, PathBuf)> {
    let Some(dir) = video.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    match_in_listing(video, names.iter().map(String::as_str))
        .into_iter()
        .map(|(a, n)| (a, dir.join(n)))
        .collect()
}

/// Finds and parses every script for `video`.
pub fn load_for_video(video: &Path) -> ScriptSet {
    let mut set = ScriptSet::default();
    let mut bundled: Vec<AxisScript> = Vec::new();
    for (axis, path) in find_scripts(video) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                if axis == Axis::Stroke {
                    bundled.extend(
                        bundled_axes(&text)
                            .into_iter()
                            .map(|(a, script)| AxisScript {
                                axis: a,
                                path: path.clone(),
                                script,
                            }),
                    );
                }
                match Script::parse(&text) {
                    Ok(script) => set.scripts.push(AxisScript { axis, path, script }),
                    // A bundle may keep even the stroke among its axes, or have none.
                    Err(_) if !bundled.is_empty() => {}
                    Err(e) => set.errors.push(format!("{name}: {e}")),
                }
            }
            Err(e) => set.errors.push(format!("{name}: {e}")),
        }
    }
    // Separate per-axis files win over the same axis inside a bundle.
    for b in bundled {
        if set.get(b.axis).is_none() {
            set.scripts.push(b);
        }
    }
    set
}

/// Axis from a bundle's axis id: a TCode channel ("R0", "l1", "L0-up") or a name ("twist",
/// "Roll axis", "vib").
fn bundle_axis(id: &str) -> Option<Axis> {
    let lower = id.trim().to_ascii_lowercase();
    let head = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or("");
    let named = |s: &str| {
        Axis::ALL
            .into_iter()
            .find(|a| a.code().eq_ignore_ascii_case(s))
            .or_else(|| match s {
                "vib" | "vibrate" | "vibration" | "vibe" => Some(Axis::Vibe),
                "suck" | "valve" | "suction" => Some(Axis::Suction),
                "up" | "updown" | "main" | "default" | "stroke" | "strokes" => Some(Axis::Stroke),
                "forward" | "fwd" => Some(Axis::Surge),
                "left" | "lateral" => Some(Axis::Sway),
                "yaw" | "rotate" | "rotation" => Some(Axis::Twist),
                other => Axis::from_name(other),
            })
    };
    named(&lower).or_else(|| named(head))
}

/// The points of an axis entry, wherever it keeps them.
fn bundle_points(body: &serde_json::Value) -> Option<&serde_json::Value> {
    if body.is_array() {
        return Some(body);
    }
    ["actions", "points", "data", "script"]
        .iter()
        .find_map(|k| body.get(k).filter(|v| v.is_array()))
        .or_else(|| {
            body.get("script")
                .and_then(|s| s.get("actions"))
                .filter(|v| v.is_array())
        })
}

/// Every axis kept inside one funscript file. Files in the wild use `axes`, `channels`,
/// `tracks`, `scripts` or `multiaxis`, as a list of `{id | axis | name | channel, actions}` or
/// as `{twist: {actions}}`; some put the axes at the top level.
pub fn bundled_axes(json: &str) -> Vec<(Axis, Script)> {
    let json = json.trim_start_matches('\u{feff}');
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let flag = |x: &serde_json::Value| x.get("inverted").and_then(|b| b.as_bool());
    let range = |x: &serde_json::Value| x.get("range").and_then(|r| r.as_f64());
    let mut out: Vec<(Axis, Script)> = Vec::new();
    let mut add = |id: &str, body: &serde_json::Value| {
        let Some(axis) = bundle_axis(id) else { return };
        if out.iter().any(|(a, _)| *a == axis) {
            return;
        }
        let Some(points) = bundle_points(body) else {
            return;
        };
        let text = serde_json::json!({
            "actions": points,
            "inverted": flag(body).unwrap_or(false),
            "range": range(body).or(range(&v)).unwrap_or(100.0),
        })
        .to_string();
        if let Ok(script) = Script::parse(&text) {
            out.push((axis, script));
        }
    };
    for key in [
        "axes",
        "channels",
        "tracks",
        "scripts",
        "multiaxis",
        "multiAxis",
    ] {
        match v.get(key) {
            Some(serde_json::Value::Array(list)) => {
                for a in list {
                    let id = ["id", "axis", "channel", "name", "type"]
                        .iter()
                        .find_map(|k| {
                            a.get(k)
                                .and_then(|i| i.as_str())
                                .filter(|i| bundle_axis(i).is_some())
                        });
                    if let Some(id) = id {
                        add(id, a);
                    }
                }
            }
            Some(serde_json::Value::Object(map)) => {
                for (id, body) in map {
                    add(id, body);
                }
            }
            _ => {}
        }
    }
    // Axes straight at the top level: {"actions": […], "twist": {"actions": […]}, "R1": […]}.
    if let Some(map) = v.as_object() {
        for (id, body) in map {
            let plain = ["actions", "range", "inverted", "version", "metadata"];
            if !plain.contains(&id.as_str()) && bundle_axis(id).is_some() {
                add(id, body);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "galaxy-scripts-{}-{}",
            std::process::id(),
            files.len()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for f in files {
            fs::write(
                dir.join(f),
                r#"{"actions":[{"at":0,"pos":10},{"at":1000,"pos":90}]}"#,
            )
            .unwrap();
        }
        dir
    }

    #[test]
    fn finds_every_axis_for_a_video() {
        let dir = folder(&[
            "Clip.mp4",
            "Clip.funscript",
            "clip.TWIST.funscript",
            "Clip.roll.funscript",
            "Clip.pitch.funscript",
            "Clip.surge.funscript",
            "Clip.sway.funscript",
            "Clip.vib.funscript",
            "Other.funscript",
            "Clip.part2.funscript",
        ]);
        let axes: Vec<Axis> = find_scripts(&dir.join("Clip.mp4"))
            .into_iter()
            .map(|(a, _)| a)
            .collect();
        assert_eq!(
            axes,
            vec![
                Axis::Stroke,
                Axis::Surge,
                Axis::Sway,
                Axis::Twist,
                Axis::Roll,
                Axis::Pitch,
                Axis::Vibe
            ]
        );
    }

    #[test]
    fn handles_dots_and_brackets_in_names() {
        let dir = folder(&[
            "[Tag] My.Video – Name.mp4",
            "[Tag] My.Video – Name.funscript",
            "[Tag] My.Video – Name.pitch.funscript",
        ]);
        let set = load_for_video(&dir.join("[Tag] My.Video – Name.mp4"));
        assert_eq!(set.scripts.len(), 2);
        assert!(set.get(Axis::Stroke).is_some());
        assert!(set.get(Axis::Pitch).is_some());
        assert!(set.errors.is_empty());
    }

    #[test]
    fn video_without_scripts_gets_none() {
        let dir = folder(&["Lonely.mp4", "Someone Else.funscript"]);
        assert!(load_for_video(&dir.join("Lonely.mp4")).is_empty());
    }

    #[test]
    fn bad_script_is_reported_not_fatal() {
        let dir = folder(&["Bad.mp4"]);
        fs::write(dir.join("Bad.funscript"), "not json").unwrap();
        let set = load_for_video(&dir.join("Bad.mp4"));
        assert!(set.is_empty());
        assert_eq!(set.errors.len(), 1);
    }

    #[test]
    fn reads_bundled_axes_and_prefers_separate_files() {
        let dir = std::env::temp_dir().join(format!("galaxy-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("clip.funscript"),
            r#"{"actions":[{"at":0,"pos":0},{"at":500,"pos":100}],
                "axes":[{"id":"R0","actions":[{"at":0,"pos":20},{"at":500,"pos":80}]},
                        {"id":"L1","actions":[{"at":0,"pos":40}]},
                        {"id":"zz","actions":[{"at":0,"pos":40}]}],
                "channels":{"pitch":{"actions":[{"at":0,"pos":60}]}}}"#,
        )
        .unwrap();
        fs::write(
            dir.join("clip.surge.funscript"),
            r#"{"actions":[{"at":0,"pos":99}]}"#,
        )
        .unwrap();
        let set = load_for_video(&dir.join("clip.mp4"));
        let mut axes: Vec<Axis> = set.scripts.iter().map(|s| s.axis).collect();
        axes.sort_by_key(|a| *a as usize);
        assert_eq!(
            axes,
            vec![Axis::Stroke, Axis::Surge, Axis::Twist, Axis::Pitch]
        );
        assert_eq!(set.get(Axis::Surge).unwrap().actions[0].pos, 99.0);
        assert_eq!(set.get(Axis::Twist).unwrap().position_at(250.0), 50.0);
        assert!(set.errors.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_every_way_axes_get_combined() {
        let a = r#"[{"at":0,"pos":10},{"at":500,"pos":90}]"#;
        let cases = [
            format!(
                r#"{{"actions":{a},"axes":[{{"id":"R0","actions":{a}}},{{"id":"L0","actions":{a}}}]}}"#
            ),
            format!(
                r#"{{"axes":[{{"axis":"stroke","actions":{a}}},{{"name":"Twist","actions":{a}}}]}}"#
            ),
            format!(r#"{{"actions":[],"axes":{{"L0":{{"actions":{a}}},"R0-twist":{a}}}}}"#),
            format!(
                r#"{{"channels":[{{"name":"R0","actions":{a}}},{{"name":"main","actions":{a}}}]}}"#
            ),
            format!(r#"{{"tracks":{{"stroke":{{"points":{a}}},"yaw":{{"points":{a}}}}}}}"#),
            format!(
                r#"{{"scripts":[{{"channel":"L0","script":{{"actions":{a}}}}},{{"channel":"R0","script":{{"actions":{a}}}}}]}}"#
            ),
            format!(r#"{{"actions":{a},"twist":{{"actions":{a}}}}}"#),
            format!("\u{feff}{{\"actions\":{a},\"R0\":{a}}}"),
        ];
        let dir = std::env::temp_dir().join(format!("galaxy-combined-{}", std::process::id()));
        for (i, json) in cases.iter().enumerate() {
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("clip.funscript"), json).unwrap();
            let set = load_for_video(&dir.join("clip.mp4"));
            assert!(set.errors.is_empty(), "{i}: {:?}", set.errors);
            for axis in [Axis::Stroke, Axis::Twist] {
                let s = set
                    .get(axis)
                    .unwrap_or_else(|| panic!("case {i}: no {axis:?}"));
                assert_eq!(s.position_at(250.0), 50.0, "case {i}");
            }
        }
        // A combined file beside a plain one is the fuller of the two.
        fs::write(dir.join("clip.funscript"), format!(r#"{{"actions":{a}}}"#)).unwrap();
        fs::write(dir.join("clip.max.funscript"), &cases[0]).unwrap();
        assert!(load_for_video(&dir.join("clip.mp4"))
            .get(Axis::Twist)
            .is_some());
        // Range and inversion of an axis are respected; nonsense is ignored.
        let b = bundled_axes(
            r#"{"axes":[{"id":"R1","range":50,"inverted":true,"actions":[{"at":0,"pos":50}]},{"id":"hello"},7]}"#,
        );
        assert_eq!(b.len(), 1);
        assert_eq!((b[0].0, b[0].1.actions[0].pos), (Axis::Roll, 0.0));
        let _ = fs::remove_dir_all(&dir);
    }
}
