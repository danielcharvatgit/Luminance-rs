//! JNI entry points of `io.github.luminance_rs.luminance.Native`.
//!
//! Only primitive arguments and results are used, so no JNIEnv calls (and no
//! `jni` crate) are needed: a `jdouble` is an `f64`, a `jint` an `i32`.

use std::ffi::c_void;

#[path = "../../../src/levels.rs"]
pub mod levels;

/// Android 12+ lets touches pass through an overlay of another app only
/// while its opacity is at most 0.8, so the dimming overlay never goes darker.
pub const MAX_OVERLAY_ALPHA: f64 = 0.8;

/// Opacity of the black dimming overlay for a software dim factor.
pub fn overlay_alpha(factor: f64) -> f64 {
    if !factor.is_finite() {
        return 0.0;
    }
    (1.0 - factor).clamp(0.0, MAX_OVERLAY_ALPHA)
}

/// The darkest factor the overlay can reach on Android.
pub fn min_overlay_factor() -> f64 {
    1.0 - MAX_OVERLAY_ALPHA
}

/// Hardware brightness (0-100) for a slider level.
pub fn hardware_percent(extra_dimming: bool, floor: f64, level: f64) -> f64 {
    levels::split(zone(extra_dimming), effective_floor(floor), level.clamp(0.0, 100.0)).0
}

/// Software dim factor (1 = none) for a slider level.
pub fn dim_factor(extra_dimming: bool, floor: f64, level: f64) -> f64 {
    levels::split(zone(extra_dimming), effective_floor(floor), level.clamp(0.0, 100.0)).1
}

/// Slider level for a hardware brightness and dim factor.
pub fn level(extra_dimming: bool, floor: f64, hardware: f64, dim: f64) -> f64 {
    levels::join(zone(extra_dimming), effective_floor(floor), hardware.clamp(0.0, 100.0), dim)
}

/// The slider level that keeps the brightness of `level` when extra dimming
/// is switched to `extra_dimming`. Levels dimmed in software have no
/// equivalent without extra dimming: they become 0, the hardware minimum.
pub fn level_after_toggle(extra_dimming: bool, floor: f64, level: f64) -> f64 {
    let before = !extra_dimming;
    self::level(extra_dimming, floor, hardware_percent(before, floor, level), dim_factor(before, floor, level))
}

fn zone(extra_dimming: bool) -> f64 {
    if extra_dimming {
        levels::DIM_ZONE
    } else {
        0.0
    }
}

/// The user's darkest level, validated, and no darker than the overlay allows.
pub fn effective_floor(floor: f64) -> f64 {
    levels::sanitize_dim_floor(floor).unwrap_or(0.2).max(min_overlay_factor())
}

/// Android brightness setting (0-255) for a hardware percentage; never 0,
/// which turns some panels off.
pub fn system_brightness(percent: f64) -> i32 {
    (1.0 + 254.0 * percent.clamp(0.0, 100.0) / 100.0).round() as i32
}

/// Inverse of [`system_brightness`].
pub fn percent_from_system(value: i32) -> f64 {
    ((f64::from(value.clamp(1, 255)) - 1.0) / 254.0 * 100.0).clamp(0.0, 100.0)
}

type Env = *mut c_void;
type Class = *mut c_void;

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_hardwarePercent(
    _env: Env,
    _class: Class,
    extra_dimming: u8,
    floor: f64,
    level: f64,
) -> f64 {
    hardware_percent(extra_dimming != 0, floor, level)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_dimFactor(
    _env: Env,
    _class: Class,
    extra_dimming: u8,
    floor: f64,
    level: f64,
) -> f64 {
    dim_factor(extra_dimming != 0, floor, level)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_level(
    _env: Env,
    _class: Class,
    extra_dimming: u8,
    floor: f64,
    hardware: f64,
    dim: f64,
) -> f64 {
    level(extra_dimming != 0, floor, hardware, dim)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_levelAfterToggle(
    _env: Env,
    _class: Class,
    extra_dimming: u8,
    floor: f64,
    level: f64,
) -> f64 {
    level_after_toggle(extra_dimming != 0, floor, level)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_slide(
    _env: Env,
    _class: Class,
    last: f64,
    offset: f64,
    pointer: f64,
) -> f64 {
    // NaN: a new touch.
    levels::slide(last, Some(offset).filter(|o| !o.is_nan()), pointer)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_overlayAlpha(
    _env: Env,
    _class: Class,
    factor: f64,
) -> f64 {
    overlay_alpha(factor)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_dimZone(_env: Env, _class: Class) -> f64 {
    levels::DIM_ZONE
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_systemBrightness(
    _env: Env,
    _class: Class,
    percent: f64,
) -> i32 {
    system_brightness(percent)
}

#[no_mangle]
pub extern "system" fn Java_io_github_luminance_1rs_luminance_Native_percentFromSystem(
    _env: Env,
    _class: Class,
    value: i32,
) -> f64 {
    percent_from_system(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_never_blocks_touches() {
        assert_eq!(overlay_alpha(1.0), 0.0);
        assert!((overlay_alpha(0.5) - 0.5).abs() < 1e-12);
        assert_eq!(overlay_alpha(0.05), MAX_OVERLAY_ALPHA);
        assert_eq!(overlay_alpha(f64::NAN), 0.0);
        assert_eq!(overlay_alpha(2.0), 0.0);
        for i in 0..=100 {
            let f = dim_factor(true, 0.05, f64::from(i));
            assert!(overlay_alpha(f) <= MAX_OVERLAY_ALPHA);
        }
    }

    #[test]
    fn levels_like_the_desktop() {
        // Extra dimming: the bottom 25 % of the slider dims in software.
        assert_eq!(hardware_percent(true, 0.3, 100.0), 100.0);
        assert_eq!(hardware_percent(true, 0.3, 25.0), 0.0);
        assert_eq!(dim_factor(true, 0.3, 25.0), 1.0);
        assert!((dim_factor(true, 0.3, 0.0) - 0.3).abs() < 1e-12);
        // Floors darker than the overlay allows are raised to it.
        assert!((dim_factor(true, 0.05, 0.0) - 0.2).abs() < 1e-12);
        // Without extra dimming the slider is the hardware range.
        assert_eq!(hardware_percent(false, 0.3, 40.0), 40.0);
        assert_eq!(dim_factor(false, 0.3, 0.0), 1.0);
        for l in [0.0, 5.0, 24.0, 25.0, 50.0, 100.0] {
            let (hw, dim) = (hardware_percent(true, 0.3, l), dim_factor(true, 0.3, l));
            assert!((level(true, 0.3, hw, dim) - l).abs() < 1e-9, "level {l}");
        }
        assert_eq!(hardware_percent(true, f64::NAN, 200.0), 100.0, "input clamped");
    }

    #[test]
    fn toggling_extra_dimming_keeps_the_brightness() {
        // On: 0 % (the hardware minimum) is the mark of the new range.
        assert_eq!(level_after_toggle(true, 0.3, 0.0), 25.0);
        assert_eq!(level_after_toggle(true, 0.3, 100.0), 100.0);
        assert_eq!(level_after_toggle(true, 0.3, 50.0), 62.5);
        for l in [0.0, 1.0, 40.0, 99.0] {
            let new = level_after_toggle(true, 0.3, l);
            assert!((hardware_percent(true, 0.3, new) - l).abs() < 1e-9, "level {l}");
            assert_eq!(dim_factor(true, 0.3, new), 1.0, "level {l}");
        }
        // Off: the same hardware brightness; dimmed levels become the minimum.
        assert_eq!(level_after_toggle(false, 0.3, 62.5), 50.0);
        for l in [0.0, 10.0, 25.0] {
            assert_eq!(level_after_toggle(false, 0.3, l), 0.0);
        }
    }

    #[test]
    fn system_brightness_range() {
        assert_eq!(system_brightness(0.0), 1);
        assert_eq!(system_brightness(100.0), 255);
        assert_eq!(system_brightness(-5.0), 1);
        for v in [1, 2, 64, 128, 200, 255] {
            assert_eq!(system_brightness(percent_from_system(v)), v);
        }
    }
}
