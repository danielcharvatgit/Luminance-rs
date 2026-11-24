package io.github.luminance_rs.luminance

/**
 * The Rust core (android/rust, sharing src/levels.rs with the desktop app):
 * how the slider level maps to hardware brightness and software dimming.
 */
object Native {
    init {
        System.loadLibrary("luminance_android")
    }

    /** Hardware brightness (0-100) for a slider level (0-100). */
    @JvmStatic external fun hardwarePercent(extraDimming: Boolean, floor: Double, level: Double): Double

    /** Software dim factor (1 = none) for a slider level. */
    @JvmStatic external fun dimFactor(extraDimming: Boolean, floor: Double, level: Double): Double

    /** Slider level for a hardware brightness and dim factor. */
    @JvmStatic external fun level(extraDimming: Boolean, floor: Double, hardware: Double, dim: Double): Double

    /** Slider level that keeps the brightness of [level] when extra dimming becomes [extraDimming]. */
    @JvmStatic external fun levelAfterToggle(extraDimming: Boolean, floor: Double, level: Double): Double

    /** Opacity of the black overlay for a dim factor (at most 0.8: touches must pass through). */
    @JvmStatic external fun overlayAlpha(factor: Double): Double

    /**
     * The level while the slider is touched (levels::slide). A new touch, [offset] NaN,
     * moves it from [last] towards [pointer] by at most 30 points; then it is [pointer]
     * plus [offset], the previous result minus the previous pointer.
     */
    @JvmStatic external fun slide(last: Double, offset: Double, pointer: Double): Double

    /** Size of the software-dimming part of the slider. */
    @JvmStatic external fun dimZone(): Double

    /** Android brightness setting (1-255) for a hardware percentage. */
    @JvmStatic external fun systemBrightness(percent: Double): Int

    /** Hardware percentage of an Android brightness setting. */
    @JvmStatic external fun percentFromSystem(value: Int): Double
}
