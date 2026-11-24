package io.github.luminance_rs.luminance

import android.app.Activity
import android.provider.Settings

/** Applies a slider level: system brightness plus the dimming overlay. */
class Brightness(private val activity: Activity, private val prefs: Prefs) {
    private val resolver = activity.contentResolver

    fun canWriteSystem(): Boolean = Settings.System.canWrite(activity)

    fun canOverlay(): Boolean = Settings.canDrawOverlays(activity)

    /** The current slider level, from the system brightness and our dim factor. */
    fun currentLevel(): Double {
        val raw = Settings.System.getInt(resolver, Settings.System.SCREEN_BRIGHTNESS, 128)
        val hardware = Native.percentFromSystem(raw)
        return Native.level(prefs.extraDimming, prefs.floor, hardware, prefs.dim)
    }

    fun apply(level: Double) {
        val hardware = Native.hardwarePercent(prefs.extraDimming, prefs.floor, level)
        val dim = Native.dimFactor(prefs.extraDimming, prefs.floor, level)
        if (canWriteSystem()) {
            Settings.System.putInt(
                resolver,
                Settings.System.SCREEN_BRIGHTNESS_MODE,
                Settings.System.SCREEN_BRIGHTNESS_MODE_MANUAL,
            )
            Settings.System.putInt(resolver, Settings.System.SCREEN_BRIGHTNESS, Native.systemBrightness(hardware))
        } else {
            // Without the permission only this window follows the slider.
            val attrs = activity.window.attributes
            attrs.screenBrightness = (hardware / 100.0).toFloat().coerceIn(0.01f, 1f)
            activity.window.attributes = attrs
        }
        val dimNow = if (canOverlay()) dim else 1.0
        prefs.dim = dimNow
        DimOverlayService.update(activity, Native.overlayAlpha(dimNow))
    }
}
