//! Funscript files: parsing and position lookup.
//!
//! A funscript is JSON with an `actions` list of `{ "at": ms, "pos": 0..100 }`.
//! Per-axis files share the video's name with a suffix, e.g. `video.twist.funscript`.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Action {
    /// Time in milliseconds from the start of the video.
    pub at: i64,
    /// Position, 0 (bottom) to 100 (top).
    pub pos: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct RawScript {
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    inverted: bool,
    #[serde(default)]
    range: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Script {
    /// Actions sorted by time, duplicates removed, positions clamped to 0..=100.
    pub actions: Vec<Action>,
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    Json(String),
    Empty,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Json(e) => write!(f, "not a valid funscript: {e}"),
            ParseError::Empty => write!(f, "funscript has no actions"),
        }
    }
}

impl Script {
    pub fn parse(json: &str) -> Result<Script, ParseError> {
        // Some scripts start with a UTF-8 byte-order mark.
        let json = json.trim_start_matches('\u{feff}');
        let raw: RawScript =
            serde_json::from_str(json).map_err(|e| ParseError::Json(e.to_string()))?;
        let range = raw.range.filter(|r| *r > 0.0).unwrap_or(100.0);
        let mut actions: Vec<Action> = raw
            .actions
            .into_iter()
            .filter(|a| a.pos.is_finite())
            .map(|a| {
                let mut pos = (a.pos / range * 100.0).clamp(0.0, 100.0);
                if raw.inverted {
                    pos = 100.0 - pos;
                }
                Action { at: a.at, pos }
            })
            .collect();
        actions.sort_by_key(|a| a.at);
        // Keep the last action when two share the same timestamp.
        actions.dedup_by(|later, earlier| {
            if later.at == earlier.at {
                *earlier = *later;
                true
            } else {
                false
            }
        });
        if actions.is_empty() {
            return Err(ParseError::Empty);
        }
        Ok(Script { actions })
    }

    /// Position (0..100) at `time_ms`, linear between actions.
    /// Before the first action and after the last, the nearest action's position is held.
    pub fn position_at(&self, time_ms: f64) -> f64 {
        let a = &self.actions;
        let first = a[0];
        let last = a[a.len() - 1];
        if time_ms <= first.at as f64 {
            return first.pos;
        }
        if time_ms >= last.at as f64 {
            return last.pos;
        }
        // Index of the first action strictly after `time_ms`.
        let i = a.partition_point(|x| (x.at as f64) <= time_ms);
        let (p, n) = (a[i - 1], a[i]);
        let span = (n.at - p.at) as f64;
        let t = (time_ms - p.at as f64) / span;
        p.pos + (n.pos - p.pos) * t
    }

    pub fn duration_ms(&self) -> i64 {
        self.actions.last().map(|a| a.at).unwrap_or(0)
    }
}

/// The axis a script file drives, from its filename suffix.
/// `video.funscript` → Stroke, `video.twist.funscript` → Twist, etc.
pub fn axis_suffix(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".funscript")?;
    let suffix = stem.rsplit_once('.').map(|(_, s)| s).unwrap_or("");
    Some(match suffix {
        "surge" => "surge",
        "sway" => "sway",
        "twist" => "twist",
        "roll" => "roll",
        "pitch" => "pitch",
        "vib" | "vibe" => "vibe",
        "suck" | "suction" => "suction",
        "valve" => "valve",
        "lube" => "lube",
        _ => "stroke",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(points: &[(i64, f64)]) -> Script {
        let actions: Vec<String> = points
            .iter()
            .map(|(at, pos)| format!("{{\"at\":{at},\"pos\":{pos}}}"))
            .collect();
        Script::parse(&format!("{{\"actions\":[{}]}}", actions.join(","))).unwrap()
    }

    #[test]
    fn interpolates_linearly_between_actions() {
        let s = script(&[(0, 0.0), (1000, 100.0)]);
        assert_eq!(s.position_at(0.0), 0.0);
        assert_eq!(s.position_at(250.0), 25.0);
        assert_eq!(s.position_at(500.0), 50.0);
        assert_eq!(s.position_at(1000.0), 100.0);
    }

    #[test]
    fn holds_before_first_and_after_last() {
        let s = script(&[(1000, 30.0), (2000, 70.0)]);
        assert_eq!(s.position_at(0.0), 30.0);
        assert_eq!(s.position_at(-50.0), 30.0);
        assert_eq!(s.position_at(5000.0), 70.0);
    }

    #[test]
    fn sorts_unsorted_actions_and_keeps_last_duplicate() {
        let s = script(&[(2000, 10.0), (0, 0.0), (1000, 40.0), (1000, 60.0)]);
        assert_eq!(s.actions.len(), 3);
        assert_eq!(s.position_at(1000.0), 60.0);
    }

    #[test]
    fn clamps_out_of_range_positions() {
        let s = script(&[(0, -20.0), (1000, 150.0)]);
        assert_eq!(s.position_at(0.0), 0.0);
        assert_eq!(s.position_at(1000.0), 100.0);
    }

    #[test]
    fn honours_inverted_and_range_fields() {
        let s = Script::parse(
            r#"{"inverted":true,"range":90,"actions":[{"at":0,"pos":0},{"at":10,"pos":90}]}"#,
        )
        .unwrap();
        assert_eq!(s.position_at(0.0), 100.0);
        assert_eq!(s.position_at(10.0), 0.0);
    }

    #[test]
    fn rejects_empty_and_invalid_scripts() {
        assert_eq!(
            Script::parse(r#"{"actions":[]}"#).unwrap_err(),
            ParseError::Empty
        );
        assert!(matches!(
            Script::parse("not json"),
            Err(ParseError::Json(_))
        ));
    }

    #[test]
    fn accepts_byte_order_mark() {
        assert!(Script::parse("\u{feff}{\"actions\":[{\"at\":0,\"pos\":50}]}").is_ok());
    }

    #[test]
    fn detects_axis_from_filename() {
        assert_eq!(axis_suffix("My Video.funscript"), Some("stroke"));
        assert_eq!(axis_suffix("My.Video.twist.funscript"), Some("twist"));
        assert_eq!(
            axis_suffix("[Tag] Video – Name.pitch.funscript"),
            Some("pitch")
        );
        assert_eq!(axis_suffix("video.ROLL.Funscript"), Some("roll"));
        assert_eq!(axis_suffix("video.mp4"), None);
    }
}
