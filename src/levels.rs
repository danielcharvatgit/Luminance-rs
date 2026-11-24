//! How a slider level maps to hardware brightness and software dimming.
//! Shared, unchanged, by the desktop app and the Android library
//! (android/rust includes this file), so it uses nothing but `core`.
//!
//! Every display has a single "level" (0-100) shown on its slider. With extra
//! dimming enabled, the bottom [`DIM_ZONE`] of the slider is software dimming
//! while the hardware stays at its minimum; the rest maps to the full hardware
//! range:
//!
//! ```text
//!  0 ............ DIM_ZONE ........................ 100
//!  |  software dim floor..1 | hardware 0%..100%       |
//! ```

/// Size of the software-dimming part of the slider, in level units.
pub const DIM_ZONE: f64 = 25.0;

/// Never dim below this factor: a fully black screen would be unusable and
/// impossible to recover from without knowing where the slider is.
pub const MIN_FACTOR: f64 = 0.05;

/// Darkest allowed dim floor (5 % to 50 %, as offered in the menu).
pub const MAX_DIM_FLOOR: f64 = 0.50;

/// Maps a slider level to (hardware percent, software dim factor).
pub fn split(zone: f64, floor: f64, level: f64) -> (f64, f64) {
    if zone <= 0.0 || level >= zone {
        let hw = if zone >= 100.0 { 100.0 } else { (level - zone) / (100.0 - zone) * 100.0 };
        (hw, 1.0)
    } else {
        (0.0, floor + (1.0 - floor) * level / zone)
    }
}

/// Inverse of [`split`].
pub fn join(zone: f64, floor: f64, hw: f64, dim: f64) -> f64 {
    if zone <= 0.0 {
        hw
    } else if dim < 0.999 || zone >= 100.0 {
        (zone * (dim - floor) / (1.0 - floor)).clamp(0.0, zone)
    } else {
        zone + hw * (100.0 - zone) / 100.0
    }
}

/// Most one press may change a slider. A press far from the handle moves it only
/// this far, so a stray click or tap cannot blind or black out the screen.
pub const MAX_JUMP: f64 = 30.0;

/// `to`, but at most [`MAX_JUMP`] away from `from`, in whole points.
pub fn limit_jump(from: f64, to: f64) -> f64 {
    to.clamp((from - MAX_JUMP).ceil(), (from + MAX_JUMP).floor()).clamp(0.0, 100.0)
}

/// The level while a slider is pressed (`offset` is `None`) or dragged. A press
/// moves the handle from `last` by at most [`MAX_JUMP`]; from then on it follows
/// the pointer at the distance `offset`, always the previous result minus the
/// previous `pointer`, however fast the pointer moves.
pub fn slide(last: f64, offset: Option<f64>, pointer: f64) -> f64 {
    match offset {
        None => limit_jump(last, pointer),
        Some(offset) => (pointer + offset).clamp(0.0, 100.0),
    }
}

/// Validates a darkest-level value: non-finite values are rejected, others
/// clamped to the allowed range.
pub fn sanitize_dim_floor(value: f64) -> Option<f64> {
    value.is_finite().then(|| value.clamp(MIN_FACTOR, MAX_DIM_FLOOR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_mapping() {
        assert_eq!(split(DIM_ZONE, 0.1, 100.0), (100.0, 1.0));
        assert_eq!(split(DIM_ZONE, 0.1, DIM_ZONE), (0.0, 1.0));
        assert_eq!(split(DIM_ZONE, 0.1, 0.0), (0.0, 0.1));
        assert_eq!(split(0.0, 0.1, 40.0), (40.0, 1.0));
        for level in [0.0, 10.0, 24.0, 25.0, 60.0, 100.0] {
            let (hw, dim) = split(DIM_ZONE, 0.1, level);
            assert!((join(DIM_ZONE, 0.1, hw, dim) - level).abs() < 1e-9, "level {level}");
        }
    }

    #[test]
    fn software_only_displays_use_the_whole_slider() {
        // zone 100: no hardware control, the slider is all software dimming.
        assert_eq!(split(100.0, 0.1, 100.0), (100.0, 1.0));
        assert_eq!(split(100.0, 0.1, 0.0), (0.0, 0.1));
        let (hw, dim) = split(100.0, 0.2, 60.0);
        assert_eq!(hw, 0.0);
        assert!((dim - (0.2 + 0.8 * 0.6)).abs() < 1e-12);
        assert!((join(100.0, 0.2, 0.0, dim) - 60.0).abs() < 1e-9);
        // Undimmed: the top of the slider, whatever the hardware says.
        assert_eq!(join(100.0, 0.2, 37.0, 1.0), 100.0);
    }

    #[test]
    fn without_extra_dimming_the_hardware_decides() {
        // A dim factor left over from before extra dimming was turned off is ignored.
        assert_eq!(join(0.0, 0.1, 40.0, 0.5), 40.0);
        assert_eq!(join(0.0, 0.1, 40.0, 1.0), 40.0);
        assert_eq!(join(DIM_ZONE, 0.1, 40.0, 1.0), DIM_ZONE + 40.0 * 0.75);
        // Halfway into the software zone.
        let (hw, dim) = split(DIM_ZONE, 0.1, 12.5);
        assert_eq!(hw, 0.0);
        assert!((dim - 0.55).abs() < 1e-12);
        assert!((split(DIM_ZONE, 0.1, 62.5).0 - 50.0).abs() < 1e-12);
    }

    /// Presses the slider at the first position and drags along the others.
    fn gesture(start: f64, pointer: &[f64]) -> f64 {
        let (mut level, mut offset) = (start, None);
        for &p in pointer {
            let new = slide(level, offset, p);
            assert!((0.0..=100.0).contains(&new));
            assert!(offset.is_some() || (new - level).abs() <= MAX_JUMP);
            (level, offset) = (new, Some(new - p));
        }
        level
    }

    #[test]
    fn one_press_moves_at_most_thirty_points() {
        assert_eq!(gesture(50.0, &[100.0]), 80.0);
        assert_eq!(gesture(50.0, &[0.0]), 20.0);
        assert_eq!(gesture(50.0, &[75.0]), 75.0);
        assert_eq!(gesture(50.0, &[80.0]), 80.0);
        assert_eq!(gesture(90.0, &[100.0]), 100.0);
        // Holding the button does not creep on.
        assert_eq!(gesture(0.0, &[100.0; 50]), 30.0);
        // Not even by rounding the level afterwards.
        assert_eq!(gesture(40.5, &[100.0]), 70.0);
        assert_eq!(gesture(40.5, &[0.0]), 11.0);
        // Several presses reach the other end.
        let mut level = 0.0;
        for expected in [30.0, 60.0, 90.0, 100.0] {
            level = gesture(level, &[100.0]);
            assert_eq!(level, expected);
        }
    }

    #[test]
    fn dragging_the_handle_reaches_the_whole_range() {
        let up: Vec<f64> = (0..=100).map(f64::from).collect();
        let down: Vec<f64> = up.iter().rev().copied().collect();
        assert_eq!(gesture(0.0, &up), 100.0);
        assert_eq!(gesture(100.0, &down), 0.0);
        // However few steps a quick drag arrives in.
        assert_eq!(gesture(0.0, &[0.0, 100.0]), 100.0);
        assert_eq!(gesture(100.0, &[100.0, 45.0, 0.0]), 0.0);
        // After a limited press the handle follows the pointer's movement.
        assert_eq!(gesture(50.0, &[100.0, 90.0]), 70.0);
        // It meets the pointer again at the end of the slider.
        assert_eq!(gesture(50.0, &[100.0, 80.0, 60.0, 40.0, 20.0, 0.0, 15.0]), 15.0);
    }

    #[test]
    fn dim_floor_is_validated() {
        assert_eq!(sanitize_dim_floor(0.10), Some(0.10));
        assert_eq!(sanitize_dim_floor(0.5), Some(0.5));
        assert_eq!(sanitize_dim_floor(1.0), Some(MAX_DIM_FLOOR));
        assert_eq!(sanitize_dim_floor(0.01), Some(MIN_FACTOR));
        assert_eq!(sanitize_dim_floor(-3.0), Some(MIN_FACTOR));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(sanitize_dim_floor(bad), None, "accepted {bad:?}");
        }
    }
}
