package io.github.luminance_rs.luminance

import android.app.Activity
import android.content.Context
import android.provider.Settings
import android.view.WindowManager
import kotlin.math.abs

/** Android's brightness setting (0-255) and its mode (manual or adaptive). */
data class SystemBrightness(val value: Int, val mode: Int) {
    /** The same setting, give or take the rounding some Android versions do. */
    fun isLike(other: SystemBrightness?): Boolean =
        other != null && mode == other.mode && abs(value - other.value) <= 2

    fun write(context: Context) {
        Settings.System.putInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS_MODE, mode)
        Settings.System.putInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS, value)
    }

    companion object {
        fun read(context: Context) = SystemBrightness(
            Settings.System.getInt(context.contentResolver, Settings.System.SCREEN_BRIGHTNESS, 128),
            Settings.System.getInt(
                context.contentResolver,
                Settings.System.SCREEN_BRIGHTNESS_MODE,
                Settings.System.SCREEN_BRIGHTNESS_MODE_MANUAL,
            ),
        )
    }
}

/** Applies a slider level: system brightness plus the dimming overlay. */
class Brightness(private val activity: Activity, private val prefs: Prefs) {
    fun canWriteSystem(): Boolean = Settings.System.canWrite(activity)

    fun canOverlay(): Boolean = Settings.canDrawOverlays(activity)

    /** The current slider level, from the system brightness and our dim factor. */
    fun currentLevel(): Double {
        val hardware = Native.percentFromSystem(SystemBrightness.read(activity).value)
        return Native.level(prefs.extraDimming, prefs.floor, hardware, prefs.dim)
    }

    fun apply(level: Double) {
        val hardware = Native.hardwarePercent(prefs.extraDimming, prefs.floor, level)
        val dim = Native.dimFactor(prefs.extraDimming, prefs.floor, level)
        if (canWriteSystem()) {
            val current = SystemBrightness.read(activity)
            // Not what Luminance set last: the user's own setting, to go back to on reset.
            if (!current.isLike(prefs.applied)) {
                // Manual mode may still be Luminance's doing, though.
                val ours = current.mode == prefs.applied?.mode
                prefs.original = current.copy(mode = prefs.original?.mode?.takeIf { ours } ?: current.mode)
            }
            val new = SystemBrightness(
                Native.systemBrightness(hardware), Settings.System.SCREEN_BRIGHTNESS_MODE_MANUAL,
            )
            new.write(activity)
            prefs.applied = new
        } else {
            // Without the permission only this window follows the slider.
            setWindow((hardware / 100.0).toFloat().coerceIn(0.01f, 1f))
        }
        prefs.dim = if (canOverlay()) dim else 1.0
        DimOverlayService.update(activity)
    }

    /** Removes the software dimming; the system brightness stays. */
    fun endDimming() {
        prefs.dim = 1.0
        DimOverlayService.update(activity)
    }

    /** The window follows the system brightness again. */
    fun resetWindow() = setWindow(WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE)

    private fun setWindow(brightness: Float) {
        val attrs = activity.window.attributes
        attrs.screenBrightness = brightness
        activity.window.attributes = attrs
    }

    companion object {
        /** Undoes Luminance's dimming and its change of the system brightness. */
        fun reset(context: Context, prefs: Prefs) {
            prefs.dim = 1.0
            val (original, applied) = prefs.original to prefs.applied
            if (Settings.System.canWrite(context) && original != null && applied != null) {
                val current = SystemBrightness.read(context)
                if (current.isLike(applied)) {
                    original.write(context)
                } else if (current.mode == applied.mode) {
                    // Changed elsewhere since (quick settings, ...): already the
                    // user's own brightness, but the mode was set by Luminance.
                    current.copy(mode = original.mode).write(context)
                }
            }
            prefs.original = null
            prefs.applied = null
        }
    }
}
