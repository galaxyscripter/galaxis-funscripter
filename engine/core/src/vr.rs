//! VR video layouts, guessed from the file name (and the picture's shape when the name says
//! nothing). The player flattens them to a normal 2D view; the user can override the guess.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    /// Half sphere, the usual "180" VR video.
    Equirect180,
    /// Full sphere.
    Equirect360,
    /// Circular fisheye lens image (MKX200, Canon RF52, …).
    Fisheye,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stereo {
    Mono,
    /// Left and right eye side by side (LR / SBS / 3DH).
    SideBySide,
    /// Eyes stacked (TB / OU / 3DV).
    TopBottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VrFormat {
    pub projection: Projection,
    pub stereo: Stereo,
    /// Lens field of view in degrees (fisheye only; 180 / 360 for the others).
    pub lens_fov: f64,
}

impl Projection {
    pub fn name(self) -> &'static str {
        match self {
            Projection::Equirect180 => "180",
            Projection::Equirect360 => "360",
            Projection::Fisheye => "fisheye",
        }
    }
}

impl Stereo {
    pub fn name(self) -> &'static str {
        match self {
            Stereo::Mono => "mono",
            Stereo::SideBySide => "sbs",
            Stereo::TopBottom => "tb",
        }
    }
}

/// The layout of `file_name` (a `width`×`height` video), or None for a normal 2D video.
pub fn detect(file_name: &str, width: u32, height: u32) -> Option<VrFormat> {
    let lower = file_name.to_lowercase();
    let stem = lower.rsplit_once('.').map(|(s, _)| s).unwrap_or(&lower);
    let tags: Vec<&str> = stem
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let has = |t: &str| tags.contains(&t);

    let mut projection = None;
    let mut lens_fov = 180.0;
    for t in &tags {
        let fish = match *t {
            "mkx200" => Some(200.0),
            "mkx220" | "vrca220" => Some(220.0),
            "rf52" => Some(190.0),
            _ => t.strip_prefix("fisheye").map(|n| {
                n.parse::<f64>()
                    .ok()
                    .filter(|f| (120.0..=270.0).contains(f))
                    .unwrap_or(180.0)
            }),
        };
        if let Some(f) = fish {
            projection = Some(Projection::Fisheye);
            lens_fov = f;
        }
    }
    if projection.is_none() {
        if has("360") {
            projection = Some(Projection::Equirect360);
            lens_fov = 360.0;
        } else if has("180") || has("vr") {
            projection = Some(Projection::Equirect180);
        }
    }

    let mut stereo = if has("lr") || has("rl") || has("sbs") || has("3dh") {
        Some(Stereo::SideBySide)
    } else if has("tb") || has("bt") || has("ou") || has("3dv") {
        Some(Stereo::TopBottom)
    } else {
        None
    };

    // A stereo tag alone still means VR (e.g. "Title_LR.mp4"): the usual 180.
    if projection.is_none() && stereo.is_some() {
        projection = Some(Projection::Equirect180);
    }
    // Nothing in the name: a very wide, very large picture is almost always 180 side by side.
    let ratio = if height > 0 {
        width as f64 / height as f64
    } else {
        0.0
    };
    if projection.is_none() {
        if width >= 2880 && (1.95..=2.05).contains(&ratio) {
            projection = Some(Projection::Equirect180);
            stereo = Some(Stereo::SideBySide);
        } else {
            return None;
        }
    }
    let projection = projection.unwrap();
    let stereo = stereo.unwrap_or(match projection {
        // 360 is usually one picture (2:1), or top-bottom when square.
        Projection::Equirect360 if (0.95..=1.05).contains(&ratio) => Stereo::TopBottom,
        Projection::Equirect360 => Stereo::Mono,
        // 180 and fisheye: side by side when twice as wide as tall, else one eye.
        _ if ratio >= 1.9 => Stereo::SideBySide,
        _ if ratio > 0.0 && ratio <= 0.55 => Stereo::TopBottom,
        _ if ratio > 0.0 => Stereo::Mono,
        _ => Stereo::SideBySide,
    });
    Some(VrFormat {
        projection,
        stereo,
        lens_fov,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(p: Projection, s: Stereo, fov: f64) -> Option<VrFormat> {
        Some(VrFormat {
            projection: p,
            stereo: s,
            lens_fov: fov,
        })
    }

    #[test]
    fn reads_common_name_tags() {
        use Projection::*;
        use Stereo::*;
        assert_eq!(
            detect("SLR_Studio_Title_3840p_37911_LR_180.mp4", 7680, 3840),
            f(Equirect180, SideBySide, 180.0)
        );
        assert_eq!(
            detect("Clip_180_TB.mp4", 4096, 4096),
            f(Equirect180, TopBottom, 180.0)
        );
        assert_eq!(
            detect("Clip 3dh.mp4", 0, 0),
            f(Equirect180, SideBySide, 180.0)
        );
        assert_eq!(
            detect("Tour_360.mp4", 3840, 1920),
            f(Equirect360, Mono, 360.0)
        );
        assert_eq!(
            detect("Tour_360_TB.mp4", 3840, 3840),
            f(Equirect360, TopBottom, 360.0)
        );
        assert_eq!(
            detect("Lens_FISHEYE190.mp4", 3840, 1920),
            f(Fisheye, SideBySide, 190.0)
        );
        assert_eq!(
            detect("x_MKX200.mp4", 5760, 2880),
            f(Fisheye, SideBySide, 200.0)
        );
        assert_eq!(
            detect("x_RF52.mp4", 8192, 4096),
            f(Fisheye, SideBySide, 190.0)
        );
    }

    #[test]
    fn falls_back_to_shape_and_leaves_2d_alone() {
        assert_eq!(
            detect("Untitled.mp4", 5760, 2880),
            f(Projection::Equirect180, Stereo::SideBySide, 180.0)
        );
        assert_eq!(detect("Holiday 2019.mp4", 1920, 1080), None);
        assert_eq!(detect("[1080p] Title.mp4", 1920, 1080), None);
        assert_eq!(detect("Velvet.mp4", 3840, 2160), None);
        // A wide but small video isn't VR.
        assert_eq!(detect("Wide.mp4", 1920, 960), None);
    }
}
