//! Flick direction detection (pure). Owner: worker X. Signatures are fixed.

/// Direction of a finished (or in-progress) flick gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlickDir {
    Center,
    Left,
    Top,
    Right,
    Bottom,
}

/// Classifies a pointer movement. `dx`/`dy` are in pixels from the press
/// point (y grows downward). Returns `Center` while the distance is below
/// `threshold`, otherwise the dominant axis direction.
pub fn direction(dx: f32, dy: f32, threshold: f32) -> FlickDir {
    let dist = dx.hypot(dy);
    if dist < threshold {
        return FlickDir::Center;
    }
    if dx.abs() >= dy.abs() {
        if dx < 0.0 {
            FlickDir::Left
        } else {
            FlickDir::Right
        }
    } else if dy < 0.0 {
        FlickDir::Top
    } else {
        FlickDir::Bottom
    }
}

/// Converts a physical length in millimetres to pixels for the given DPI.
pub fn mm_to_px(mm: f32, dpi: u32) -> f32 {
    mm * dpi as f32 / 25.4
}

#[cfg(test)]
mod tests {
    use super::*;

    const THRESHOLD: f32 = 10.0;

    #[test]
    fn below_threshold_is_center() {
        assert_eq!(direction(3.0, 4.0, THRESHOLD), FlickDir::Center);
    }

    #[test]
    fn at_threshold_is_not_center() {
        // dist == threshold exactly: 8-6-10 triple, horizontal dominant.
        assert_eq!(direction(8.0, 6.0, THRESHOLD), FlickDir::Right);
        assert_eq!(direction(6.0, 8.0, THRESHOLD), FlickDir::Bottom);
    }

    #[test]
    fn four_directions() {
        assert_eq!(direction(-20.0, 0.0, THRESHOLD), FlickDir::Left);
        assert_eq!(direction(20.0, 0.0, THRESHOLD), FlickDir::Right);
        assert_eq!(direction(0.0, -20.0, THRESHOLD), FlickDir::Top);
        assert_eq!(direction(0.0, 20.0, THRESHOLD), FlickDir::Bottom);
    }

    #[test]
    fn diagonal_tie_prefers_horizontal() {
        assert_eq!(direction(20.0, 20.0, THRESHOLD), FlickDir::Right);
        assert_eq!(direction(-20.0, 20.0, THRESHOLD), FlickDir::Left);
    }

    #[test]
    fn mm_to_px_conversion() {
        let px = mm_to_px(25.4, 96);
        assert!((px - 96.0).abs() < 1e-3, "expected ~96, got {px}");
    }
}
