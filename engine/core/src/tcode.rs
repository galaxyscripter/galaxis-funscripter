//! TCode v0.3 command formatting for the SR6.
//!
//! A command is the axis code followed by a magnitude, e.g. `L05000` = stroke at 50%.
//! Magnitudes are written as 4 digits (0000–9999, read by the device as 0.0000–0.9999).
//! An optional `I<ms>` suffix asks the device to take that long to get there.
//! Several axis commands go on one line separated by spaces, ending in `\n`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    Stroke,
    Surge,
    Sway,
    Twist,
    Roll,
    Pitch,
    Vibe,
    Suction,
}

impl Axis {
    pub const ALL: [Axis; 8] = [
        Axis::Stroke,
        Axis::Surge,
        Axis::Sway,
        Axis::Twist,
        Axis::Roll,
        Axis::Pitch,
        Axis::Vibe,
        Axis::Suction,
    ];

    /// TCode channel for this axis on the SR6.
    /// Suction's channel can vary by firmware; the handshake (`D2`) will confirm it in Phase 1.
    pub fn code(self) -> &'static str {
        match self {
            Axis::Stroke => "L0",
            Axis::Surge => "L1",
            Axis::Sway => "L2",
            Axis::Twist => "R0",
            Axis::Roll => "R1",
            Axis::Pitch => "R2",
            Axis::Vibe => "V0",
            Axis::Suction => "A1",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Axis::Stroke => "stroke",
            Axis::Surge => "surge",
            Axis::Sway => "sway",
            Axis::Twist => "twist",
            Axis::Roll => "roll",
            Axis::Pitch => "pitch",
            Axis::Vibe => "vibe",
            Axis::Suction => "suction",
        }
    }

    pub fn from_name(name: &str) -> Option<Axis> {
        Axis::ALL.into_iter().find(|a| a.name() == name)
    }
}

/// 4-digit TCode magnitude for a position 0..=100 (clamped; NaN → 50).
pub fn magnitude(position: f64) -> u32 {
    let p = if position.is_finite() {
        position.clamp(0.0, 100.0)
    } else {
        50.0
    };
    // 100% maps to 9999, the largest 4-digit magnitude.
    ((p / 100.0) * 9999.0).round() as u32
}

/// One axis command. `position` is 0..=100; values outside are clamped.
pub fn command(axis: Axis, position: f64, interval_ms: Option<u32>) -> String {
    let magnitude = magnitude(position);
    match interval_ms {
        Some(ms) if ms > 0 => format!("{}{:04}I{}", axis.code(), magnitude, ms),
        _ => format!("{}{:04}", axis.code(), magnitude),
    }
}

/// A full line for several axes, ready to write to the serial port.
pub fn line(positions: &[(Axis, f64)], interval_ms: Option<u32>) -> String {
    let mut parts: Vec<String> = positions
        .iter()
        .map(|(a, p)| command(*a, *p, interval_ms))
        .collect();
    parts.dedup();
    format!("{}\n", parts.join(" "))
}

/// Device info requests sent during the handshake.
pub const HANDSHAKE: [&str; 3] = ["D0\n", "D1\n", "D2\n"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_single_commands() {
        assert_eq!(command(Axis::Stroke, 50.0, None), "L05000");
        assert_eq!(command(Axis::Stroke, 0.0, None), "L00000");
        assert_eq!(command(Axis::Stroke, 100.0, None), "L09999");
        assert_eq!(command(Axis::Twist, 25.0, None), "R02500");
        assert_eq!(command(Axis::Pitch, 75.0, Some(20)), "R27499I20");
    }

    #[test]
    fn clamps_and_handles_bad_input() {
        assert_eq!(command(Axis::Roll, 140.0, None), "R19999");
        assert_eq!(command(Axis::Roll, -5.0, None), "R10000");
        assert_eq!(command(Axis::Roll, f64::NAN, None), "R15000");
    }

    #[test]
    fn zero_interval_is_omitted() {
        assert_eq!(command(Axis::Sway, 50.0, Some(0)), "L25000");
    }

    #[test]
    fn builds_multi_axis_lines() {
        let l = line(
            &[
                (Axis::Stroke, 65.0),
                (Axis::Twist, 48.0),
                (Axis::Roll, 52.0),
            ],
            Some(16),
        );
        assert_eq!(l, "L06499I16 R04800I16 R15199I16\n");
    }

    #[test]
    fn every_axis_has_a_unique_code() {
        let mut codes: Vec<&str> = Axis::ALL.iter().map(|a| a.code()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), Axis::ALL.len());
    }

    #[test]
    fn axis_names_round_trip() {
        for a in Axis::ALL {
            assert_eq!(Axis::from_name(a.name()), Some(a));
        }
    }
}
